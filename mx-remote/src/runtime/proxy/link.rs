// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! A driver's link to a OneIP controller's proxy: pairing, the join, the
//! session it makes, and following the controller to a new address.
//!
//! Nothing here touches a socket or a clock. It takes what arrived and the
//! time, and says what to send and what to report, so every step of the
//! exchange is testable on its own.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use crate::raw::FrameHeader;
use crate::wire::{DeviceUid, SendError};

/// The longest payload the controller relays to its mesh, which drops a
/// longer frame unannounced: a frame carries 1448 bytes, and every member
/// keeps 28 of them free for the trailer a signed frame adds.
pub(crate) const RELAY_PAYLOAD_MAX: usize = 1420;

use super::crypto::{
    controller_proof, driver_proof, open, paired_proof, pairing_key, proofs_match, seal,
    session_key, JoinNonce, Key, Proof, Replay, TAG_LEN, X25519,
};
use super::{
    ProxyAes67Output, ProxyAes67OutputState, ProxyJoinStatus, ProxyMeshPreset, ProxyPairStatus,
    ProxyPresetStatus, ProxyResult,
};

/// The `PROXY` opcode.
const OP_PROXY: u16 = 0x59;
/// What every `PROXY` frame is stamped with.
const PROXY_STAMP: u16 = 0x36;
/// The opcode of a hello.
const OP_HELLO: u16 = 0x00;
/// The proxy's protocol version this client speaks.
pub(super) const VERSION: u8 = 2;
/// The version the live preview's sub-ops carry; a controller that speaks
/// only [`VERSION`] drops them.
pub(super) const PREVIEW_VERSION: u8 = 3;

/// The version the mesh preset's sub-ops carry.
pub(super) const PRESET_VERSION: u8 = 4;
/// How long after a join a controller that knows the mesh preset has to
/// report it.
pub(super) const PRESET_WAIT: Duration = Duration::from_secs(5);

/// The `PROXY` sub-ops this client sends or takes.
pub(super) mod sub {
    pub(super) const ANNOUNCE: u8 = 0;
    pub(super) const JOIN: u8 = 1;
    pub(super) const CHALLENGE: u8 = 2;
    pub(super) const PROOF: u8 = 3;
    pub(super) const RESULT: u8 = 4;
    pub(super) const LEAVE: u8 = 5;
    pub(super) const DATA: u8 = 6;
    pub(super) const INFO: u8 = 7;
    pub(in super::super) const PAIR_REQUEST: u8 = 8;
    pub(super) const PAIR_STATUS: u8 = 9;
    pub(super) const PREVIEW_OPEN: u8 = 10;
    pub(super) const PREVIEW_KEY: u8 = 11;
    pub(super) const PREVIEW_CLOSE: u8 = 12;
    pub(super) const PRESET_SET: u8 = 13;
    pub(super) const PRESET_RESULT: u8 = 14;
    pub(super) const PRESET: u8 = 15;
}

/// The stream key part of a `PREVIEW_KEY` that says the preview is
/// encrypted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewKey {
    pub(crate) key_id: [u8; 8],
    pub(crate) key_generator: [u8; 16],
    pub(crate) key_version: u32,
    pub(crate) iv: [u8; 8],
    pub(crate) full_id: u8,
    pub(crate) stream_key: [u8; 16],
}

/// A controller's `PREVIEW_KEY`: how it serves a unit's live preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewAnswer {
    pub(crate) unit: DeviceUid,
    /// 0 encrypted, 1 in the clear, 2 an unknown unit, 3 no key yet,
    /// 4 refused, 5 full.
    pub(crate) status: u8,
    /// Whether the controller sends the packets on to the port named in
    /// `PREVIEW_OPEN`, as they arrive, from its own address.
    pub(crate) relayed: bool,
    /// The group and port, `None` for a unit with none.
    pub(crate) group: Option<SocketAddrV4>,
    /// Present with status 0 alone.
    pub(crate) key: Option<PreviewKey>,
}

impl PreviewAnswer {
    /// Reads a `PREVIEW_KEY` after its sub-op and version: the unit, the
    /// status, the relay flag, the group and its port, and with status 0
    /// the stream key and what it was derived from.
    fn parse(p: &[u8]) -> Option<Self> {
        let unit = DeviceUid::from_array(p.get(..16)?.try_into().ok()?);
        let (status, relayed) = (*p.get(16)?, *p.get(17)? != 0);
        let ip = Ipv4Addr::from(<[u8; 4]>::try_from(p.get(18..22)?).ok()?);
        let port = u16::from_be_bytes(p.get(22..24)?.try_into().ok()?);
        let key = if status == 0 {
            let k = p.get(24..77)?;
            Some(PreviewKey {
                key_id: k[..8].try_into().ok()?,
                key_generator: k[8..24].try_into().ok()?,
                key_version: u32::from_be_bytes(k[24..28].try_into().ok()?),
                iv: k[28..36].try_into().ok()?,
                full_id: k[36],
                stream_key: k[37..53].try_into().ok()?,
            })
        } else {
            None
        };
        Some(Self {
            unit,
            status,
            relayed,
            group: (!ip.is_unspecified()).then_some(SocketAddrV4::new(ip, port)),
            key,
        })
    }
}

/// A `PREVIEW_OPEN` for `unit`'s preview, sent on to `port` when the
/// controller relays it; port 0 asks for the key alone.
pub(crate) fn preview_open(unit: DeviceUid, port: u16) -> Vec<u8> {
    let mut p = vec![sub::PREVIEW_OPEN, PREVIEW_VERSION];
    p.extend_from_slice(unit.as_bytes());
    p.extend_from_slice(&port.to_be_bytes());
    p
}

/// A `PREVIEW_CLOSE` for `unit`'s preview.
pub(crate) fn preview_close(unit: DeviceUid) -> Vec<u8> {
    let mut p = vec![sub::PREVIEW_CLOSE, PREVIEW_VERSION];
    p.extend_from_slice(unit.as_bytes());
    p
}

/// A `PRESET_SET` asking the controller to put its mesh on `preset`.
pub(super) fn preset_set(preset: ProxyMeshPreset) -> Vec<u8> {
    vec![sub::PRESET_SET, PRESET_VERSION, preset.0]
}

/// What the controller last said of its mesh's network preset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PresetReport {
    /// The preset, `None` before a report.
    pub(super) preset: Option<ProxyMeshPreset>,
    pub(super) outputs: Vec<ProxyAes67Output>,
    /// Whether the controller reports presets, `None` before that is known.
    pub(super) supported: Option<bool>,
}

impl PresetReport {
    /// Reads a `PRESET` after its sub-op and version: the preset, a count,
    /// and that many outputs of a uid, a bay and a state. `None` when it is
    /// shorter than its count.
    fn parse(p: &[u8]) -> Option<Self> {
        let (preset, count) = (*p.first()?, usize::from(*p.get(1)?));
        let outputs = p
            .get(2..2 + count * PRESET_OUTPUT_LEN)?
            .chunks_exact(PRESET_OUTPUT_LEN)
            .map(|o| {
                Some(ProxyAes67Output {
                    unit: DeviceUid::from_array(o[..16].try_into().ok()?),
                    bay: u16::from_be_bytes([o[16], o[17]]),
                    state: ProxyAes67OutputState(o[18]),
                })
            })
            .collect::<Option<_>>()?;
        Some(Self {
            preset: Some(ProxyMeshPreset(preset)),
            outputs,
            supported: Some(true),
        })
    }
}

/// Width of one output in a `PRESET`.
const PRESET_OUTPUT_LEN: usize = 19;

/// How long a join waits for the controller's answer, from `JOIN` to
/// `RESULT`: as long as the controller holds its nonce.
pub(crate) const JOIN_TIMEOUT: Duration = Duration::from_secs(10);

/// The waits before joining an address again after a join there failed:
/// the first failure, the second, the third, and every one after.
const BACKOFF: [Duration; 4] = [
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
    Duration::from_secs(60),
];

/// How often a pairing request goes while the controller has not refused
/// one, and how often once it has.
const PAIR_FAST: Duration = Duration::from_secs(5);
const PAIR_SLOW: Duration = Duration::from_secs(60);
/// How long pairing asks before it stops unapproved: a driver left
/// unattended does not ask forever.
const PAIR_FOR: Duration = Duration::from_secs(600);
/// How long a join waits after the controller said it is full.
const FULL_WAIT: Duration = Duration::from_secs(60);

/// Where the `DATA` counter sits in a `PROXY` frame, after the header and
/// the sub-op, and where the sealed part starts.
const COUNTER_AT: usize = FrameHeader::LEN + 1;
const SEALED_AT: usize = COUNTER_AT + 8;

/// What the link asks of its owner.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Out {
    /// Send this datagram to the controller at this address.
    Send(Ipv4Addr, Vec<u8>),
    /// Report the join's state.
    Status(ProxyJoinStatus),
    /// A frame from the mesh, relayed by the controller at this address.
    Frame(Ipv4Addr, Vec<u8>),
    /// The controller at this address answered a preview's `PREVIEW_OPEN`.
    Preview(Ipv4Addr, PreviewAnswer),
    /// What the controller says of the mesh preset changed.
    Preset(PresetReport),
    /// The controller answered a `PRESET_SET` for this preset.
    PresetResult(ProxyMeshPreset, ProxyPresetStatus),
}

/// A join under way.
#[derive(Debug)]
struct Pending {
    address: Ipv4Addr,
    nd: JoinNonce,
    /// The controller's nonce, once its challenge arrived.
    nc: Option<JoinNonce>,
    sent: Instant,
}

/// A join that succeeded.
#[derive(Debug)]
struct Session {
    address: Ipv4Addr,
    d2c: Key,
    c2d: Key,
    /// The last counter sent.
    sent: u64,
    received: Replay,
    lease: Duration,
    /// When a valid `DATA` from the controller last arrived, or the join
    /// succeeded.
    heard: Instant,
}

/// Pairing under way: asking the controller to approve this driver's key.
#[derive(Debug)]
struct Pairing {
    started: Instant,
    /// When the next request goes.
    next: Instant,
    /// The controller's last answer, reported once each time it changes.
    answer: Option<ProxyPairStatus>,
    /// Whether no answer was reported.
    silence_reported: bool,
    /// Whether pairing stopped unapproved, until asked to start again.
    stopped: bool,
}

/// Failed joins to one address, and when the next may go.
#[derive(Clone, Copy, Debug)]
struct Backoff {
    failures: usize,
    next: Instant,
}

/// The link.
#[derive(Debug)]
pub(crate) struct Link {
    /// This driver's X25519 secret.
    secret: X25519,
    /// The `PAIR_REQUEST` payload this driver sends.
    request: Vec<u8>,
    /// The controller's public key, pinned once paired.
    pinned: Option<X25519>,
    /// The pairing key, while one is pinned.
    key: Option<Key>,
    /// The controller's public key as its announcement last gave it.
    announced: Option<X25519>,
    /// The last key under the controller's uid that was not the pinned
    /// one, reported once.
    mismatch: Option<X25519>,
    /// Whether the controller announced a proxy version this client does
    /// not speak, reported once.
    outdated: bool,
    pairing: Option<Pairing>,
    /// This client's uid, the driver's.
    driver: DeviceUid,
    /// The controller's uplink uid, pinned.
    controller: DeviceUid,
    /// The address the controller is joined at, or last known at.
    address: Ipv4Addr,
    session: Option<Session>,
    pending: Option<Pending>,
    backoff: HashMap<Ipv4Addr, Backoff>,
    /// The controller's uid on its mesh, from its last `INFO`.
    mesh_uid: Option<DeviceUid>,
    preset: PresetReport,
    /// Until when this session's first `PRESET` may take, `None` once it
    /// came or that was judged.
    preset_due: Option<Instant>,
}

/// A `PROXY` frame from `sender`.
fn proxy_frame(sender: DeviceUid, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; FrameHeader::LEN];
    FrameHeader {
        protocol: PROXY_STAMP,
        sender,
        opcode: OP_PROXY,
        payload_len: u16::try_from(payload.len()).unwrap_or(u16::MAX),
    }
    .write_into(&mut frame);
    frame.extend_from_slice(payload);
    frame
}

fn nonce_at(payload: &[u8], at: usize) -> Option<JoinNonce> {
    payload.get(at..at + 16)?.try_into().ok()
}

impl Link {
    /// A link to the controller `controller` at `address`, as `driver`
    /// holding `secret`, paired with the controller key `pinned` or pairing
    /// with `request`. `None` for a pinned key that makes no pairing key.
    pub(crate) fn new(
        secret: X25519,
        pinned: Option<X25519>,
        request: Vec<u8>,
        driver: DeviceUid,
        controller: DeviceUid,
        address: Ipv4Addr,
    ) -> Option<Self> {
        let key = match pinned {
            Some(pc) => Some(pairing_key(&secret, &pc, driver, controller)?),
            None => None,
        };
        Some(Self {
            secret,
            request,
            pinned,
            key,
            announced: None,
            mismatch: None,
            outdated: false,
            pairing: None,
            driver,
            controller,
            address,
            session: None,
            pending: None,
            backoff: HashMap::new(),
            mesh_uid: None,
            preset: PresetReport::default(),
            preset_due: None,
        })
    }

    /// The controller's public key: the pinned one, or else the one its
    /// announcement gave.
    pub(crate) fn controller_key(&self) -> Option<X25519> {
        self.pinned.or(self.announced)
    }

    /// Whether a session is up.
    pub(crate) fn joined(&self) -> bool {
        self.session.is_some()
    }

    /// The controller's uid on its mesh, once its `INFO` has said.
    pub(crate) fn mesh_uid(&self) -> Option<DeviceUid> {
        self.mesh_uid
    }

    /// What the controller last said of the mesh preset. Kept across a
    /// session's end and the next join.
    pub(super) fn preset(&self) -> &PresetReport {
        &self.preset
    }

    /// Keeps `report`, reporting it when it differs from the one held.
    fn take_preset(&mut self, report: PresetReport, out: &mut Vec<Out>) {
        self.preset_due = None;
        if self.preset != report {
            self.preset = report.clone();
            out.push(Out::Preset(report));
        }
    }

    /// Whether a join to `address` may go at `now`.
    fn may_join(&self, address: Ipv4Addr, now: Instant) -> bool {
        self.paired()
            && self.pending.is_none()
            && self.backoff.get(&address).map_or(true, |b| now >= b.next)
    }

    /// Whether a key is pinned and the controller has not revoked it.
    fn paired(&self) -> bool {
        self.key.is_some() && self.pairing.is_none()
    }

    /// Starts pairing at `now`, keeping any key pinned.
    fn start_pairing(&mut self, now: Instant) {
        self.pairing = Some(Pairing {
            started: now,
            next: now,
            answer: None,
            silence_reported: false,
            stopped: false,
        });
    }

    /// Starts pairing again after it stopped unapproved. Nothing while
    /// paired or while pairing still asks.
    pub(crate) fn pair_again(&mut self, now: Instant) {
        if self.pairing.as_ref().is_some_and(|p| p.stopped) {
            self.start_pairing(now);
        }
    }

    /// Sends a pairing request if one is due, and reports a controller
    /// silent for [`JOIN_TIMEOUT`] since pairing started.
    fn pair(&mut self, now: Instant, out: &mut Vec<Out>) {
        let Some(p) = self.pairing.as_mut().filter(|p| !p.stopped) else {
            return;
        };
        if now.saturating_duration_since(p.started) >= PAIR_FOR {
            p.stopped = true;
            out.push(Out::Status(ProxyJoinStatus::PairingExpired));
            return;
        }
        if p.answer.is_none()
            && !p.silence_reported
            && now.saturating_duration_since(p.started) >= JOIN_TIMEOUT
        {
            p.silence_reported = true;
            out.push(Out::Status(ProxyJoinStatus::NoAnswer));
        }
        if now < p.next {
            return;
        }
        let fast = matches!(p.answer, None | Some(ProxyPairStatus::WAITING));
        p.next = now + if fast { PAIR_FAST } else { PAIR_SLOW };
        out.push(Out::Send(
            self.address,
            proxy_frame(self.driver, &self.request),
        ));
    }

    /// Starts a join to `address` with the fresh nonce `nd`.
    fn join(&mut self, address: Ipv4Addr, nd: JoinNonce, now: Instant, out: &mut Vec<Out>) {
        let mut payload = vec![sub::JOIN, VERSION];
        payload.extend_from_slice(&nd);
        out.push(Out::Send(address, proxy_frame(self.driver, &payload)));
        self.pending = Some(Pending {
            address,
            nd,
            nc: None,
            sent: now,
        });
    }

    /// Ends the join under way as failed, holding off the next one to its
    /// address for at least `wait`.
    fn fail_join(&mut self, now: Instant, wait: Duration) {
        if let Some(p) = self.pending.take() {
            let b = self.backoff.entry(p.address).or_insert(Backoff {
                failures: 0,
                next: now,
            });
            b.next = now + BACKOFF[b.failures.min(BACKOFF.len() - 1)].max(wait);
            b.failures += 1;
        }
    }

    /// Reports a join that failed, unless a session still holds: a hello
    /// from anyone can start a join to another address, and its failure
    /// says nothing about the session.
    fn report_failed_join(&self, why: ProxyJoinStatus, out: &mut Vec<Out>) {
        if self.session.is_none() {
            out.push(Out::Status(why));
        }
    }

    /// Ends the session, reporting why.
    fn drop_session(&mut self, why: ProxyJoinStatus, out: &mut Vec<Out>) {
        if self.session.take().is_some() {
            out.push(Out::Status(why));
        }
    }

    /// What is due at `now`: a join that went unanswered fails, a lease
    /// with nothing from the controller expires, a link with no key pinned
    /// or its key revoked asks to pair, and one paired with no session joins
    /// again, as the backoff allows; and a controller that reported no mesh
    /// preset within [`PRESET_WAIT`] of the join has none. `nd` makes a fresh nonce, or
    /// none when the host has no entropy to give, and then no join goes.
    pub(crate) fn tick(
        &mut self,
        now: Instant,
        nd: impl FnOnce() -> Option<JoinNonce>,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        if self
            .pending
            .as_ref()
            .is_some_and(|p| now.saturating_duration_since(p.sent) >= JOIN_TIMEOUT)
        {
            self.fail_join(now, Duration::ZERO);
            self.report_failed_join(ProxyJoinStatus::NoAnswer, &mut out);
        }
        if self
            .session
            .as_ref()
            .is_some_and(|s| now.saturating_duration_since(s.heard) >= s.lease)
        {
            self.drop_session(ProxyJoinStatus::LeaseExpired, &mut out);
        }
        if self.session.is_some() && self.preset_due.is_some_and(|due| now >= due) {
            let none = PresetReport {
                supported: Some(false),
                ..PresetReport::default()
            };
            self.take_preset(none, &mut out);
        }
        if self.key.is_none() && self.pairing.is_none() {
            self.start_pairing(now);
        }
        if self.session.is_none() {
            self.pair(now, &mut out);
        }
        if self.session.is_none() && self.may_join(self.address, now) {
            if let Some(nd) = nd() {
                self.join(self.address, nd, now, &mut out);
            }
        }
        out
    }

    /// Takes a datagram that arrived on the proxy port from `from`.
    pub(crate) fn receive(&mut self, from: Ipv4Addr, data: &[u8], now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(header) = FrameHeader::parse_accepted(data) else {
            return out;
        };
        if header.opcode != OP_PROXY || header.sender != self.controller {
            return out;
        }
        let payload = &data[FrameHeader::LEN..];
        match payload.first().copied() {
            Some(sub::CHALLENGE) => self.challenge(from, payload, &mut out),
            Some(sub::RESULT) => self.result(from, payload, now, &mut out),
            Some(sub::DATA) => self.data(from, data, now, &mut out),
            Some(sub::PAIR_STATUS) => self.pair_status(from, payload, now, &mut out),
            _ => {}
        }
        out
    }

    /// The controller's announcement from `from`, which it sends only to the
    /// mesh ports: its proxy version, and in this version its public key,
    /// shown before pairing. A key other than
    /// the pinned one is reported and never taken; so is another version.
    fn announce(&mut self, from: Ipv4Addr, payload: &[u8], out: &mut Vec<Out>) {
        if from != self.address {
            return;
        }
        match payload {
            [sub::ANNOUNCE, VERSION, pc @ ..] => {
                let Ok(pc) = X25519::try_from(pc) else {
                    return;
                };
                self.announced = Some(pc);
                self.outdated = false;
                self.check_pinned(pc, out);
            }
            [sub::ANNOUNCE, _, ..] if !self.outdated => {
                self.outdated = true;
                out.push(Out::Status(ProxyJoinStatus::Outdated));
            }
            _ => {}
        }
    }

    /// Whether `pc` is the pinned key, or none is pinned. Another is reported
    /// once.
    fn check_pinned(&mut self, pc: X25519, out: &mut Vec<Out>) -> bool {
        match self.pinned {
            Some(pinned) if pinned != pc => {
                if self.mismatch != Some(pc) {
                    self.mismatch = Some(pc);
                    out.push(Out::Status(ProxyJoinStatus::KeyMismatch {
                        controller_key: pc,
                    }));
                }
                false
            }
            _ => true,
        }
    }

    /// The controller's answer to a pairing request, taken only while
    /// pairing and only from the address asked.
    fn pair_status(&mut self, from: Ipv4Addr, payload: &[u8], now: Instant, out: &mut Vec<Out>) {
        if from != self.address || !self.pairing.as_ref().is_some_and(|p| !p.stopped) {
            return;
        }
        match payload {
            [sub::PAIR_STATUS, 0, rest @ ..] => {
                self.approved(rest, out);
            }
            &[sub::PAIR_STATUS, status @ 1..=5] => {
                let status = ProxyPairStatus(status);
                let Some(p) = self.pairing.as_mut() else {
                    return;
                };
                // A controller that needs another version will not approve
                // this one however often it is asked.
                p.stopped = status == ProxyPairStatus::UNKNOWN_VERSION;
                p.next = if status == ProxyPairStatus::WAITING {
                    p.next.min(now + PAIR_FAST)
                } else {
                    p.next.max(now + PAIR_SLOW)
                };
                if p.answer != Some(status) {
                    p.answer = Some(status);
                    out.push(Out::Status(ProxyJoinStatus::Pairing(status)));
                }
            }
            _ => {}
        }
    }

    /// An approving `PAIR_STATUS`: the controller's key and its proof that
    /// it derived the same pairing key. Taken only with that proof, and
    /// only for the pinned key when one is.
    fn approved(&mut self, rest: &[u8], out: &mut Vec<Out>) {
        let pc = rest.get(..32).and_then(|b| X25519::try_from(b).ok());
        let proof = rest.get(32..).and_then(|b| Proof::try_from(b).ok());
        let (Some(pc), Some(proof)) = (pc, proof) else {
            return;
        };
        if !self.check_pinned(pc, out) {
            return;
        }
        let Some(key) = pairing_key(&self.secret, &pc, self.driver, self.controller) else {
            return;
        };
        if !proofs_match(&proof, &paired_proof(&key, self.driver, self.controller)) {
            return;
        }
        self.pinned = Some(pc);
        self.key = Some(key);
        self.pairing = None;
        self.backoff.remove(&self.address);
        out.push(Out::Status(ProxyJoinStatus::Paired { controller_key: pc }));
    }

    /// Takes a hello or announcement heard on the mesh ports from `from`. A
    /// hello from the controller at another address starts a join there,
    /// once paired and as the backoff allows, keeping the session until it
    /// succeeds. An announcement says the controller's key and version.
    pub(crate) fn overheard(
        &mut self,
        from: Ipv4Addr,
        data: &[u8],
        now: Instant,
        nd: impl FnOnce() -> Option<JoinNonce>,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(header) = FrameHeader::parse_accepted(data) else {
            return out;
        };
        if header.sender != self.controller {
            return out;
        }
        if header.opcode == OP_PROXY {
            self.announce(from, &data[FrameHeader::LEN..], &mut out);
            return out;
        }
        let moved = header.opcode == OP_HELLO && from != self.address;
        if moved && self.may_join(from, now) {
            if let Some(nd) = nd() {
                self.join(from, nd, now, &mut out);
            }
        }
        out
    }

    fn challenge(&mut self, from: Ipv4Addr, payload: &[u8], out: &mut Vec<Out>) {
        let Some(p) = self.pending.as_mut() else {
            return;
        };
        if from != p.address || p.nc.is_some() || nonce_at(payload, 1) != Some(p.nd) {
            return;
        }
        let Some(nc) = nonce_at(payload, 17) else {
            return;
        };
        p.nc = Some(nc);
        let Some(key) = self.key else {
            return;
        };
        let proof = driver_proof(&key, &p.nd, &nc, self.driver, self.controller);
        let mut reply = vec![sub::PROOF];
        reply.extend_from_slice(&p.nd);
        reply.extend_from_slice(&nc);
        reply.extend_from_slice(&proof);
        out.push(Out::Send(p.address, proxy_frame(self.driver, &reply)));
    }

    fn result(&mut self, from: Ipv4Addr, payload: &[u8], now: Instant, out: &mut Vec<Out>) {
        let (Some(&status), Some(lease)) = (
            payload.get(1),
            payload
                .get(2..4)
                .and_then(|b| <[u8; 2]>::try_from(b).ok())
                .map(u16::from_be_bytes),
        ) else {
            return;
        };
        let status = ProxyResult(status);
        let pending_here = self.pending.as_ref().is_some_and(|p| p.address == from);
        if status == ProxyResult::JOINED {
            if pending_here {
                self.accept_join(payload, lease, now, out);
            }
            return;
        }
        let wait = if status == ProxyResult::FULL {
            FULL_WAIT
        } else {
            Duration::ZERO
        };
        if pending_here {
            self.fail_join(now, wait);
            self.report_failed_join(ProxyJoinStatus::Refused(status), out);
        } else if self.session.as_ref().is_some_and(|s| s.address == from) {
            self.drop_session(ProxyJoinStatus::Refused(status), out);
        } else {
            return;
        }
        // The controller revoked the pairing: ask again with the same key.
        if status == ProxyResult::NOT_PAIRED && self.session.is_none() {
            self.start_pairing(now);
        }
    }

    /// A `RESULT 0`: taken only with the controller's proof for this join.
    fn accept_join(&mut self, payload: &[u8], lease: u16, now: Instant, out: &mut Vec<Out>) {
        let Some(p) = self.pending.as_ref() else {
            return;
        };
        let (Some(nc), Some(key)) = (p.nc, self.key) else {
            return;
        };
        let proof: Option<Proof> = payload.get(36..68).and_then(|b| b.try_into().ok());
        let expected = controller_proof(&key, &p.nd, &nc, self.driver, self.controller, lease);
        let valid = nonce_at(payload, 4) == Some(p.nd)
            && nonce_at(payload, 20) == Some(nc)
            && proof.is_some_and(|proof| proofs_match(&proof, &expected));
        if !valid {
            return;
        }
        let (address, nd) = (p.address, p.nd);
        self.pending = None;
        self.backoff.remove(&address);
        let key = |direction| session_key(&key, &nd, &nc, self.driver, self.controller, direction);
        let lease = Duration::from_secs(u64::from(lease));
        self.session = Some(Session {
            address,
            d2c: key(b"d2c"),
            c2d: key(b"c2d"),
            sent: 0,
            received: Replay::default(),
            lease,
            heard: now,
        });
        self.address = address;
        self.preset_due = Some(now + PRESET_WAIT);
        out.push(Out::Status(ProxyJoinStatus::Joined { lease }));
    }

    fn data(&mut self, from: Ipv4Addr, data: &[u8], now: Instant, out: &mut Vec<Out>) {
        let Some(s) = self.session.as_mut().filter(|s| s.address == from) else {
            return;
        };
        let Some(counter) = data
            .get(COUNTER_AT..SEALED_AT)
            .and_then(|b| <[u8; 8]>::try_from(b).ok())
            .map(u64::from_be_bytes)
        else {
            return;
        };
        let sealed = &data[SEALED_AT.min(data.len())..];
        if sealed.len() < TAG_LEN || !s.received.fresh(counter) {
            return;
        }
        let Some(inner) = open(&s.c2d, counter, &data[..SEALED_AT], sealed) else {
            return;
        };
        s.received.take(counter);
        s.heard = now;
        let address = s.address;
        match FrameHeader::parse_accepted(&inner) {
            Some(h) if h.opcode == OP_PROXY => self.inner_proxy(address, h, &inner, out),
            Some(_) => out.push(Out::Frame(address, inner)),
            None => {}
        }
    }

    /// A `PROXY` frame inside `DATA`: the controller's `INFO`, `LEAVE`,
    /// `PREVIEW_KEY`, `PRESET_RESULT` and `PRESET` are taken, and any other
    /// is ignored.
    fn inner_proxy(
        &mut self,
        address: Ipv4Addr,
        header: FrameHeader,
        inner: &[u8],
        out: &mut Vec<Out>,
    ) {
        if header.sender != self.controller {
            return;
        }
        match inner.get(FrameHeader::LEN..) {
            Some([sub::INFO, VERSION, uid @ ..]) => {
                if let Some(uid) = uid.get(..16).and_then(|b| <[u8; 16]>::try_from(b).ok()) {
                    self.mesh_uid = Some(DeviceUid::from_array(uid));
                }
            }
            Some([sub::LEAVE, ..]) => self.drop_session(ProxyJoinStatus::Left, out),
            Some([sub::PREVIEW_KEY, PREVIEW_VERSION, rest @ ..]) => {
                if let Some(answer) = PreviewAnswer::parse(rest) {
                    out.push(Out::Preview(address, answer));
                }
            }
            Some([sub::PRESET_RESULT, PRESET_VERSION, asked, status, ..]) => {
                out.push(Out::PresetResult(
                    ProxyMeshPreset(*asked),
                    ProxyPresetStatus(*status),
                ));
            }
            Some([sub::PRESET, PRESET_VERSION, rest @ ..]) => {
                if let Some(report) = PresetReport::parse(rest) {
                    self.take_preset(report, out);
                }
            }
            _ => {}
        }
    }

    /// Seals `frame` for the controller. Refused while no session is up, and
    /// for a payload over [`RELAY_PAYLOAD_MAX`], before a counter is taken.
    pub(crate) fn seal(&mut self, frame: &[u8]) -> Result<(Ipv4Addr, Vec<u8>), SendError> {
        let len = frame.len().saturating_sub(FrameHeader::LEN);
        if len > RELAY_PAYLOAD_MAX {
            return Err(SendError::PayloadTooLong {
                len,
                max: RELAY_PAYLOAD_MAX,
            });
        }
        let driver = self.driver;
        let s = self.session.as_mut().ok_or(SendError::NotConnected)?;
        let declared =
            u16::try_from(9 + frame.len() + TAG_LEN).map_err(|_| SendError::InvalidFrame)?;
        s.sent += 1;
        let mut datagram = vec![0; FrameHeader::LEN];
        FrameHeader {
            protocol: PROXY_STAMP,
            sender: driver,
            opcode: OP_PROXY,
            payload_len: declared,
        }
        .write_into(&mut datagram);
        datagram.push(sub::DATA);
        datagram.extend_from_slice(&s.sent.to_be_bytes());
        let sealed = seal(&s.d2c, s.sent, &datagram, frame);
        datagram.extend_from_slice(&sealed);
        Ok((s.address, datagram))
    }

    /// The `PROXY` frame `payload` from this driver, sealed for the
    /// controller.
    pub(crate) fn seal_proxy(&mut self, payload: &[u8]) -> Result<(Ipv4Addr, Vec<u8>), SendError> {
        let frame = proxy_frame(self.driver, payload);
        self.seal(&frame)
    }

    /// The `LEAVE` that ends the session, sealed, and the session ended.
    pub(crate) fn leave(&mut self) -> Option<(Ipv4Addr, Vec<u8>)> {
        let leave = proxy_frame(self.driver, &[sub::LEAVE]);
        let sealed = self.seal(&leave).ok();
        self.session = None;
        sealed
    }
}
