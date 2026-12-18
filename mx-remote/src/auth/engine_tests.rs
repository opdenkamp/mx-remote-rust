// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The engine's rules, driven frame by frame: a member engine under test, and
//! a controller of the keys played by hand with the payload builders.

use std::cell::Cell;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::claim::{ClaimCode, PairFlags, PairKey, PairingCode};
use super::cpace;
use super::crypto::{pake_tag, EpochKeys, Key, KeyPair, Public};
use super::engine::{
    pake_ci, AuthEvent, Engine, JoinFrom, MoveGrant, Outbound, Verdict, CONTROLLER_SILENT,
    JOINS_MAX, JOIN_LISTED, JOIN_REJECTED, KEYS_LOST_CLEARS, MOVE_LIFE, PAIRING_ATTEMPTS,
    PAIRING_LOCK, PAKE_RUNS_MAX, PAKE_RUN_LIFE, PINNED_JOIN_AFTER_REGISTER, PRESENCE_AFTER,
    RELEASE_WITHIN, SUCCESSION_AFTER,
};
use super::frame::{sign, Signed};
use super::msg::{self, auth_op, AuthMsg, KeyFields, KEY_FLAG_ACTIVATE};
use super::store::{AuthMode, AuthStore, Epoch, Pin, Record};
use crate::wire::DeviceUid;

thread_local! {
    static NEXT: Cell<u8> = const { Cell::new(1) };
}

/// Deterministic, and never the same twice within a test.
fn counting(buf: &mut [u8]) {
    for b in buf {
        *b = NEXT.with(|n| {
            let v = n.get();
            n.set(v.wrapping_add(1).max(1));
            v
        });
    }
}

#[derive(Debug, Default)]
struct MemStore(Mutex<Option<Vec<u8>>>);

impl AuthStore for MemStore {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.lock().expect("lock").clone())
    }
    fn save(&self, record: &[u8]) -> io::Result<()> {
        *self.0.lock().expect("lock") = Some(record.to_vec());
        Ok(())
    }
    fn clear(&self) -> io::Result<()> {
        *self.0.lock().expect("lock") = None;
        Ok(())
    }
}

const CEILING: u16 = 0x37;
const ME: DeviceUid = DeviceUid::from_array([0x30; 16]);
const CTRL: DeviceUid = DeviceUid::from_array([0x10; 16]);
const OTHER: DeviceUid = DeviceUid::from_array([0x50; 16]);
const STRANGER: DeviceUid = DeviceUid::from_array([0x70; 16]);
const MESH_KEY: Key = [0xC0; 32];
const MESH_KEY_2: Key = [0xE0; 32];

fn frame(sender: DeviceUid, opcode: u16, stamp: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = b"P8".to_vec();
    f.extend_from_slice(&stamp.to_le_bytes());
    f.extend_from_slice(sender.as_bytes());
    f.extend_from_slice(&opcode.to_le_bytes());
    f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    f.extend_from_slice(payload);
    f
}

fn auth(sender: DeviceUid, payload: &[u8]) -> Vec<u8> {
    frame(sender, msg::AUTH_OPCODE, msg::AUTH_PROTOCOL, payload)
}

fn hello(sender: DeviceUid) -> Vec<u8> {
    frame(sender, 0x00, 0x01, &[0; 54])
}

fn ping(sender: DeviceUid) -> Vec<u8> {
    frame(sender, 0x4A, 0x2A, &[1, 2, 3])
}

/// The controller of the keys, played by hand.
struct Controller {
    keys: KeyPair,
    seq: u32,
    session: u32,
    counter: u32,
    /// The member's claim code, as the installer entered it.
    code: Option<ClaimCode>,
}

impl Controller {
    fn new() -> Self {
        Self {
            code: None,
            keys: KeyPair::from_secret([0x51; 32]),
            seq: 0,
            session: 0xC0FFEE,
            counter: 0,
        }
    }

    fn pair_key(&self, member_public: &Public) -> Key {
        self.keys
            .pair_key(
                CTRL,
                self.keys.public(),
                ME,
                member_public,
                self.code.as_ref(),
            )
            .expect("pair key")
    }

    fn key(
        &mut self,
        member_public: &Public,
        epoch: u32,
        key: &Key,
        mode: u8,
        flags: u8,
    ) -> Vec<u8> {
        self.seq += 1;
        let f = KeyFields {
            target: ME,
            controller_public: self.keys.public(),
            epoch,
            seq: self.seq,
            mode,
            flags,
            mesh_key: key,
        };
        auth(
            CTRL,
            &msg::key(
                CTRL,
                &f,
                &[self.seq as u8; 24],
                &self.pair_key(member_public),
            ),
        )
    }

    fn members(&mut self, member_public: &Public, list: &[(DeviceUid, Public)]) -> Vec<Vec<u8>> {
        let pages: Vec<_> = list.chunks(msg::MEMBERS_PER_PAGE).collect();
        let first = self.seq + 1;
        self.seq += pages.len() as u32;
        pages
            .iter()
            .enumerate()
            .map(|(i, entries)| {
                auth(
                    CTRL,
                    &msg::members(
                        CTRL,
                        ME,
                        i as u8,
                        pages.len() as u8,
                        first + i as u32,
                        entries,
                        &[0x40 + i as u8; 24],
                        &self.pair_key(member_public),
                    ),
                )
            })
            .collect()
    }

    fn signed(&mut self, frame: &[u8], key: &Key) -> Vec<u8> {
        self.counter += 1;
        sign(
            frame,
            &EpochKeys::derive(key),
            self.session,
            self.counter,
            false,
        )
    }
}

struct Member {
    engine: Engine,
    now: Instant,
    out: Vec<Outbound>,
}

impl Member {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            engine: Engine::new(Arc::new(MemStore::default()), ME, counting, now),
            now,
            out: Vec::new(),
        }
    }

    fn later(&mut self, d: Duration) {
        self.now += d;
    }

    fn receive(&mut self, data: &[u8]) -> Verdict {
        self.engine.inbound(data, CEILING, self.now, &mut self.out)
    }

    /// Receives a 0x5A frame and hands it on as the receive path would.
    fn auth(&mut self, data: &[u8]) {
        if let Verdict::Pass {
            frame, verified, ..
        } = self.receive(data)
        {
            self.engine.on_auth(
                &frame,
                verified,
                CTRL,
                JoinFrom::Ignored,
                self.now,
                &mut self.out,
            );
        }
    }

    fn sent(&mut self) -> Vec<(u16, Option<AuthMsg>, DeviceUid)> {
        self.out
            .drain(..)
            .map(|o| {
                let m = (o.opcode == msg::AUTH_OPCODE)
                    .then(|| AuthMsg::parse(&o.payload))
                    .flatten();
                (o.opcode, m, o.to)
            })
            .collect()
    }

    fn public(&self) -> Public {
        *self.engine.public().expect("a key pair")
    }

    /// Pairs with the controller and takes epoch 1 in `mode`, with the
    /// member list `[controller, me, other]`.
    fn paired(c: &mut Controller, mode: AuthMode) -> Self {
        let mut m = Self::new();
        m.auth(&auth(CTRL, &msg::pair(ME)));
        let pubkey = m.sent();
        assert!(
            matches!(pubkey[..], [(_, Some(AuthMsg::Pubkey { .. }), CTRL)]),
            "{pubkey:?}"
        );
        let public = m.public();
        c.code = m.engine.claim_code_held();
        let key = c.key(&public, 1, &MESH_KEY, mode.to_wire(), KEY_FLAG_ACTIVATE);
        m.auth(&key);
        m.sent();
        let list = [
            (CTRL, *c.keys.public()),
            (ME, public),
            (OTHER, *KeyPair::from_secret([0x52; 32]).public()),
        ];
        for page in c.members(&public, &list) {
            m.auth(&page);
        }
        m.sent();
        assert_eq!(m.engine.record().members.len(), 3);
        m.engine.take_events();
        m
    }
}

fn passed(v: &Verdict) -> Option<(bool, bool)> {
    match v {
        Verdict::Pass {
            verified,
            authority,
            ..
        } => Some((*verified, *authority)),
        Verdict::Drop => None,
    }
}

// ---- pairing -----------------------------------------------------------

#[test]
fn pairing_pins_the_controller_and_takes_its_key() {
    let mut c = Controller::new();
    let mut m = Member::new();
    m.auth(&auth(CTRL, &msg::pair(ME)));
    let public = m.public();
    assert_eq!(
        m.sent(),
        vec![(
            msg::AUTH_OPCODE,
            Some(AuthMsg::Pubkey {
                target: CTRL,
                flags: PairFlags {
                    claim: true,
                    ..PairFlags::default()
                },
                public
            }),
            CTRL
        )]
    );

    c.code = m.engine.claim_code_held();
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    let rec = m.engine.record();
    assert!(
        rec.pin
            == Some(Pin {
                uid: CTRL,
                public: *c.keys.public(),
                pair_key: c.pair_key(&public)
            })
    );
    assert!(
        rec.current
            == Some(Epoch {
                number: 1,
                key: MESH_KEY
            })
    );
    assert_eq!(rec.mode, AuthMode::Signing);
    assert_eq!(
        m.sent(),
        vec![(
            msg::AUTH_OPCODE,
            Some(AuthMsg::KeyAck {
                target: CTRL,
                epoch: 1,
                seq: 1
            }),
            CTRL
        )]
    );
    assert_eq!(m.engine.take_events().last(), Some(&AuthEvent::Changed));
}

/// PAIR counts only from the stored mesh controller or the controller a
/// management application was told to pair with, and only while unpinned.
#[test]
fn pair_is_answered_only_from_the_expected_controller() {
    let mut m = Member::new();
    let mut from_other = auth(OTHER, &msg::pair(ME));
    m.auth(&from_other);
    assert_eq!(m.sent(), vec![]);

    m.engine.expect_pairing(Some(OTHER));
    if let Verdict::Pass {
        frame, verified, ..
    } = m.receive(&from_other)
    {
        m.engine
            .on_auth(&frame, verified, CTRL, JoinFrom::Ignored, m.now, &mut m.out);
    }
    assert_eq!(m.sent().len(), 1);

    let mut c = Controller::new();
    let mut paired = Member::paired(&mut c, AuthMode::Off);
    paired.auth(&auth(CTRL, &msg::pair(ME)));
    assert_eq!(paired.sent(), vec![]);

    // A PAIR addressed to another unit is not this one's.
    from_other = auth(CTRL, &msg::pair(OTHER));
    let mut fresh = Member::new();
    fresh.auth(&from_other);
    assert_eq!(fresh.sent(), vec![]);
}

/// While unpinned, a KEY is taken only from the controller whose PAIR this
/// unit answered.
///
/// Which key pair that controller holds is not checked: the claimed pair key
/// is what tells the controller the installer gave this unit's code from one
/// sending under its uid.
#[test]
fn an_unpinned_unit_takes_a_key_only_from_the_controller_it_answered() {
    let mut c = Controller::new();
    let mut m = Member::new();
    m.auth(&auth(CTRL, &msg::pair(ME)));
    m.sent();
    let public = m.public();
    c.code = m.engine.claim_code_held();
    let key = c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    let mut from_other = key.clone();
    from_other[4..20].copy_from_slice(OTHER.as_bytes());
    m.auth(&from_other);
    assert!(m.engine.record().pin.is_none());
    assert_eq!(m.sent(), vec![]);
    m.auth(&key);
    assert!(m.engine.record().pin.is_some());

    let mut unasked = Member::new();
    unasked.auth(&key);
    assert!(unasked.engine.record().pin.is_none());
}

/// While pinned, a KEY is taken only under the pinned controller's public key.
#[test]
fn a_pinned_unit_refuses_a_key_under_another_public_key() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    let mut imposter = Controller::new();
    imposter.keys = KeyPair::from_secret([0x99; 32]);
    imposter.seq = c.seq;
    m.auth(&imposter.key(&public, 2, &MESH_KEY_2, 1, KEY_FLAG_ACTIVATE));
    assert_eq!(m.engine.epoch(), 1);
    assert_eq!(m.sent(), vec![]);
}

// ---- KEY sequence and epochs ---------------------------------------------

#[test]
fn key_sequence_and_epoch_rules() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();

    // Without ACTIVATE a newer epoch is held as next.
    m.auth(&c.key(&public, 2, &MESH_KEY_2, 1, 0));
    assert_eq!(m.engine.epoch(), 1);
    assert!(
        m.engine.record().next
            == Some(Epoch {
                number: 2,
                key: MESH_KEY_2
            })
    );
    let ack = m.sent();
    assert!(
        matches!(ack[..], [(_, Some(AuthMsg::KeyAck { epoch: 2, .. }), CTRL)]),
        "{ack:?}"
    );

    // A resend of the last KEY is re-acked and changes nothing.
    let resend = c.key(&public, 2, &MESH_KEY_2, 2, KEY_FLAG_ACTIVATE);
    m.auth(&resend);
    m.sent();
    m.auth(&resend);
    assert_eq!(m.sent().len(), 1);
    assert_eq!(m.engine.epoch(), 2);
    assert_eq!(m.engine.mode(), AuthMode::Enforced);
    assert!(m.engine.record().next.is_none());

    // An older seq is refused unacked.
    let seq = c.seq;
    c.seq = seq - 2;
    m.auth(&c.key(&public, 2, &MESH_KEY_2, 0, 0));
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.mode(), AuthMode::Enforced);
    c.seq = seq;

    // An epoch below the current one: the key is ignored, the mode and seq taken.
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    assert_eq!(m.engine.epoch(), 2);
    assert_eq!(m.engine.mode(), AuthMode::Signing);
    assert_eq!(m.engine.record().last_key_seq, c.seq);
    assert_eq!(m.sent().len(), 1);

    // A mode this unit does not know is refused unacked.
    m.auth(&c.key(&public, 2, &MESH_KEY_2, 3, 0));
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.mode(), AuthMode::Signing);
}

// ---- MEMBERS ----------------------------------------------------------------

#[test]
fn members_pages_assemble_in_any_order() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let public = m.public();
    let list: Vec<_> = (0..40u8)
        .map(|i| (DeviceUid::from_array([i; 16]), [i; 32]))
        .collect();
    let pages = c.members(&public, &list);
    assert_eq!(pages.len(), 2);
    m.auth(&pages[1]);
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.record().members.len(), 3);
    m.auth(&pages[0]);
    let ack = m.sent();
    assert!(
        matches!(ack[..], [(_, Some(AuthMsg::KeyAck { seq, .. }), CTRL)] if seq == c.seq),
        "{ack:?}"
    );
    assert_eq!(m.engine.record().members, list);

    // The same batch again is re-acked; an older one is ignored.
    m.auth(&pages[0]);
    assert_eq!(m.sent().len(), 1);
}

#[test]
fn a_page_of_another_batch_starts_over() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let public = m.public();
    let list: Vec<_> = (0..30u8)
        .map(|i| (DeviceUid::from_array([i; 16]), [i; 32]))
        .collect();
    let first = c.members(&public, &list);
    let second = c.members(&public, &list[..29]);
    m.auth(&first[0]);
    m.auth(&second[1]);
    m.auth(&first[1]);
    assert_eq!(m.sent(), vec![], "first[0] was dropped for second[1]");
    m.auth(&second[0]);
    assert_eq!(m.sent(), vec![], "second[1] was dropped for first[1]");
    m.auth(&second[1]);
    assert_eq!(m.sent().len(), 1);
    assert_eq!(m.engine.record().members, list[..29].to_vec());

    // The older batch completing now is below what was taken: ignored.
    m.auth(&first[0]);
    m.auth(&first[1]);
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.record().members, list[..29].to_vec());
}

// ---- receive rules ------------------------------------------------------------

#[test]
fn an_unknown_session_is_challenged_then_learnt() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let signed = c.signed(&ping(CTRL), &MESH_KEY);
    assert_eq!(m.receive(&signed), Verdict::Drop);
    let sent = m.sent();
    let Some((_, Some(AuthMsg::Challenge { target, nonce }), to)) = sent.first().cloned() else {
        panic!("no challenge: {sent:?}");
    };
    assert_eq!((target, to), (CTRL, CTRL));

    // Another frame while the challenge stands is dropped, no second one.
    assert_eq!(m.receive(&c.signed(&ping(CTRL), &MESH_KEY)), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);

    let response = c.signed(
        &auth(CTRL, &msg::challenge(auth_op::RESPONSE, ME, &nonce)),
        &MESH_KEY,
    );
    assert_eq!(m.receive(&response), Verdict::Drop);
    assert_eq!(m.sent(), vec![(0x01, None, CTRL)]);

    assert_eq!(m.engine.verified_frames(), 1, "the RESPONSE");
    let v = m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    assert_eq!(passed(&v), Some((true, true)));
    assert_eq!(m.engine.verified_frames(), 2);
    let Verdict::Pass { frame, .. } = v else {
        unreachable!()
    };
    assert_eq!(frame, ping(CTRL));
}

/// A hello that verifies under a session still being learnt makes its sender
/// known at once, unverified and without authority; nothing else passes.
#[test]
fn a_hello_from_an_unknown_session_passes_for_presence() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Enforced);
    let v = m.receive(&c.signed(&hello(CTRL), &MESH_KEY));
    assert_eq!(passed(&v), Some((false, false)));
    let Verdict::Pass { frame, .. } = v else {
        unreachable!()
    };
    assert_eq!(frame, hello(CTRL));
    let sent = m.sent();
    assert!(
        matches!(sent[..], [(_, Some(AuthMsg::Challenge { .. }), CTRL)]),
        "{sent:?}"
    );
    assert_eq!(m.engine.verified_frames(), 0);

    // While the challenge stands: another hello passes, a ping does not.
    let again = m.receive(&c.signed(&hello(CTRL), &MESH_KEY));
    assert_eq!(passed(&again), Some((false, false)));
    assert_eq!(m.receive(&c.signed(&ping(CTRL), &MESH_KEY)), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);

    // A hello whose tag fails is dropped.
    let mut bad = c.signed(&hello(CTRL), &MESH_KEY);
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert_eq!(m.receive(&bad), Verdict::Drop);
}

/// A tag that does not verify is dropped and answered with nothing.
#[test]
fn a_bad_tag_is_dropped_silently() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let mut signed = c.signed(&ping(CTRL), &MESH_KEY);
    let last = signed.len() - 1;
    signed[last] ^= 1;
    assert_eq!(m.receive(&signed), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);
}

/// A bad tag is dropped in mode off too: checking a signed frame under a held
/// key does not depend on the mode.
#[test]
fn verification_does_not_depend_on_the_mode() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let mut signed = c.signed(&ping(OTHER), &MESH_KEY);
    signed[25] ^= 1;
    assert_eq!(m.receive(&signed), Verdict::Drop);
    assert_eq!(passed(&m.receive(&ping(OTHER))), Some((false, true)));
}

#[test]
fn a_plain_frame_from_a_keyed_member() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    assert_eq!(m.receive(&ping(OTHER)), Verdict::Drop);
    assert_eq!(m.receive(&hello(OTHER)), Verdict::Drop);
    let by_design =
        (0..=auth_op::CARRY).filter(|op| ![auth_op::RESPONSE, auth_op::KEY_ACK].contains(op));
    for op in by_design.clone() {
        let f = auth(OTHER, &[op, 0, 0, 0]);
        assert_eq!(passed(&m.receive(&f)), Some((false, false)), "op {op}");
    }
    for op in [auth_op::RESPONSE, auth_op::KEY_ACK] {
        assert_eq!(
            m.receive(&auth(OTHER, &[op, 0, 0, 0])),
            Verdict::Drop,
            "op {op}"
        );
    }

    m.later(PRESENCE_AFTER);
    assert_eq!(passed(&m.receive(&hello(OTHER))), Some((false, false)));
    for op in by_design {
        let f = auth(OTHER, &[op, 0, 0, 0]);
        assert_eq!(passed(&m.receive(&f)), Some((false, false)), "op {op}");
    }
    assert_eq!(m.receive(&ping(OTHER)), Verdict::Drop);
    assert_eq!(m.engine.plain_frames(OTHER, m.now), (1, 0));
}

fn mesh_op(op: u8, target: DeviceUid) -> Vec<u8> {
    let mut p = vec![op, 0, 0, 0];
    p.extend_from_slice(target.as_bytes());
    p.resize(40, 0);
    frame(STRANGER, 0x3B, 0x1D, &p)
}

#[test]
fn a_plain_frame_from_a_stranger() {
    let mut c = Controller::new();
    for (mode, authority) in [(AuthMode::Signing, true), (AuthMode::Enforced, false)] {
        let mut m = Member::paired(&mut c, mode);
        assert_eq!(
            passed(&m.receive(&ping(STRANGER))),
            Some((false, authority))
        );
        for f in [
            mesh_op(0, ME),
            mesh_op(1, ME),
            mesh_op(2, OTHER),
            mesh_op(5, OTHER),
        ] {
            assert_eq!(m.receive(&f), Verdict::Drop, "{mode:?}");
        }
        for f in [mesh_op(0, OTHER), mesh_op(1, OTHER), mesh_op(3, ME)] {
            assert_eq!(passed(&m.receive(&f)), Some((false, authority)), "{mode:?}");
        }
        let mut short = mesh_op(5, OTHER);
        short.truncate(24 + 39);
        short[22] = 39;
        assert_eq!(passed(&m.receive(&short)), Some((false, authority)));
    }
}

#[test]
fn mode_off_takes_everything_plain() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    for f in [ping(OTHER), hello(OTHER), mesh_op(5, OTHER)] {
        assert_eq!(passed(&m.receive(&f)), Some((false, true)));
    }
}

/// A signed frame under a key id this unit does not hold is taken as plain
/// when it is not sealed, and dropped when it is.
#[test]
fn a_foreign_key_id() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let foreign = [0x77; 32];
    let signed = c.signed(&ping(STRANGER), &foreign);
    let v = m.receive(&signed);
    assert_eq!(passed(&v), Some((false, true)));
    let sealed = sign(&ping(STRANGER), &EpochKeys::derive(&foreign), 9, 1, true);
    assert_eq!(m.receive(&sealed), Verdict::Drop);
    assert_eq!(m.engine.take_events(), vec![]);

    // From a keyed member, it is reported with the key id it named, at most
    // once a minute per key id.
    let stale = AuthEvent::StaleEpoch {
        peer: OTHER,
        key_id: crate::auth_key_id(&foreign),
    };
    m.receive(&c.signed(&ping(OTHER), &foreign));
    m.receive(&c.signed(&ping(OTHER), &foreign));
    assert_eq!(m.engine.take_events(), vec![stale.clone()]);
    let other = [0x78; 32];
    m.receive(&c.signed(&ping(OTHER), &other));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::StaleEpoch {
            peer: OTHER,
            key_id: crate::auth_key_id(&other),
        }]
    );
    m.later(Duration::from_secs(60));
    m.receive(&c.signed(&ping(OTHER), &foreign));
    assert_eq!(m.engine.take_events(), vec![stale]);
}

#[test]
fn a_signed_frame_stamped_too_new_or_from_myself_is_dropped() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let too_new = frame(OTHER, 0x4A, CEILING + 1, &[1]);
    assert_eq!(m.receive(&c.signed(&too_new, &MESH_KEY)), Verdict::Drop);
    assert_eq!(m.receive(&c.signed(&ping(ME), &MESH_KEY)), Verdict::Drop);
    let mut long = c.signed(&ping(OTHER), &MESH_KEY);
    long.push(0);
    assert_eq!(m.receive(&long), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);
}

// ---- send rules ------------------------------------------------------------

fn signed_by(datagram: &[u8]) -> Option<u32> {
    Signed::parse(datagram).map(|s| s.key_id())
}

#[test]
fn what_a_unit_signs() {
    let mut c = Controller::new();
    let key_id = EpochKeys::derive(&MESH_KEY).key_id;
    let mut m = Member::paired(&mut c, AuthMode::Signing);

    let out = m.engine.outbound(ping(ME), None);
    assert_eq!(
        out.iter().map(|d| signed_by(d)).collect::<Vec<_>>(),
        [Some(key_id)]
    );

    let out = m.engine.outbound(hello(ME), None);
    assert_eq!(
        out.iter().map(|d| signed_by(d)).collect::<Vec<_>>(),
        [Some(key_id), None]
    );
    assert_eq!(out[1], hello(ME));

    assert_eq!(m.engine.outbound(ping(ME), Some(STRANGER)), vec![ping(ME)]);
    assert_eq!(
        signed_by(&m.engine.outbound(ping(ME), Some(OTHER))[0]),
        Some(key_id)
    );

    for op in [
        auth_op::CHALLENGE,
        auth_op::PUBKEY,
        auth_op::KEY,
        auth_op::MEMBERS,
        auth_op::HANDOVER,
        auth_op::PAIR,
        auth_op::SUCCESSION,
    ] {
        let f = auth(ME, &[op, 0, 0, 0]);
        assert_eq!(m.engine.outbound(f.clone(), None), vec![f], "op {op}");
    }
}

#[test]
fn response_and_key_ack_are_signed_in_every_mode() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    assert_eq!(m.engine.outbound(ping(ME), None), vec![ping(ME)]);
    for op in [auth_op::RESPONSE, auth_op::KEY_ACK] {
        let f = auth(ME, &[op, 0, 0, 0]);
        let out = m.engine.outbound(f, Some(STRANGER));
        assert!(signed_by(&out[0]).is_some(), "op {op}");
    }

    // With no key at all, nothing is signed.
    let mut fresh = Member::new();
    let f = auth(ME, &[auth_op::KEY_ACK, 0, 0, 0]);
    assert_eq!(fresh.engine.outbound(f.clone(), None), vec![f]);
}

#[test]
fn counters_run_from_one_and_roll_to_a_new_session() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let mut next = || {
        let out = m.engine.outbound(ping(ME), None);
        let s = Signed::parse(&out[0]).expect("signed");
        (s.session(), s.counter())
    };
    let (session, counter) = next();
    assert_ne!(session, 0);
    assert_eq!(counter, 1);
    assert_eq!(next(), (session, 2));

    m.engine.set_counter(u32::MAX - 1);
    let mut next = || {
        let out = m.engine.outbound(ping(ME), None);
        let s = Signed::parse(&out[0]).expect("signed");
        (s.session(), s.counter())
    };
    assert_eq!(next(), (session, u32::MAX));
    let (rolled, counter) = next();
    assert_ne!(rolled, session);
    assert_ne!(rolled, 0);
    assert_eq!(counter, 1);
}

#[test]
fn a_challenge_is_answered_within_the_limits() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let challenge = auth(CTRL, &msg::challenge(auth_op::CHALLENGE, ME, &[5; 16]));
    for _ in 0..3 {
        m.auth(&challenge);
    }
    let sent = m.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[0],
        (
            msg::AUTH_OPCODE,
            Some(AuthMsg::Response {
                target: CTRL,
                nonce: [5; 16]
            }),
            CTRL
        )
    );
    let mut fresh = Member::new();
    fresh.auth(&challenge);
    assert_eq!(fresh.sent(), vec![]);
}

// ---- HANDOVER and SUCCESSION -------------------------------------------------

fn new_controller_keys() -> KeyPair {
    KeyPair::from_secret([0x52; 32])
}

#[test]
fn handover_repins_to_the_new_controller() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    let new = new_controller_keys();
    c.seq += 1;
    let h = auth(
        CTRL,
        &msg::handover(
            CTRL,
            ME,
            OTHER,
            new.public(),
            c.seq,
            &[0x61; 24],
            &c.pair_key(&public),
        ),
    );
    m.auth(&h);
    let pin = m.engine.record().pin.expect("pinned");
    assert_eq!((pin.uid, pin.public), (OTHER, *new.public()));
    assert_eq!(
        Some(pin.pair_key),
        new.pair_key(OTHER, new.public(), ME, &public, None)
    );
    let ack = m.sent();
    assert!(
        matches!(ack[..], [(_, Some(AuthMsg::KeyAck { seq, .. }), CTRL)] if seq == c.seq),
        "{ack:?}"
    );
    // Repeated by the old controller after the re-pin: re-acked.
    m.auth(&h);
    assert_eq!(m.sent().len(), 1);

    // A HANDOVER naming a public key the member list does not hold is refused.
    let mut c2 = Controller::new();
    let mut m2 = Member::paired(&mut c2, AuthMode::Signing);
    let public2 = m2.public();
    c2.seq += 1;
    let wrong = auth(
        CTRL,
        &msg::handover(
            CTRL,
            ME,
            OTHER,
            &[9; 32],
            c2.seq,
            &[0x61; 24],
            &c2.pair_key(&public2),
        ),
    );
    m2.auth(&wrong);
    assert_eq!(m2.engine.record().pin.map(|p| p.uid), Some(CTRL));
    assert_eq!(m2.sent(), vec![]);
}

#[test]
fn succession_waits_for_the_controller_to_go_quiet() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    let successor = new_controller_keys();
    let seq = m.engine.record().last_key_seq + 65536;
    let pk = successor
        .pair_key(OTHER, successor.public(), ME, &public, None)
        .expect("pair key");
    let s = auth(
        OTHER,
        &msg::succession(OTHER, ME, successor.public(), seq, &[0x81; 24], &pk),
    );

    m.auth(&s);
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(CTRL));
    assert_eq!(m.sent(), vec![]);

    m.later(SUCCESSION_AFTER);
    m.auth(&s);
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(OTHER));
    let ack = m.sent();
    assert!(
        matches!(ack[..], [(_, Some(AuthMsg::KeyAck { seq: s, .. }), OTHER)] if s == seq),
        "{ack:?}"
    );
}

#[test]
fn a_verified_frame_from_the_controller_holds_off_succession() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    m.later(SUCCESSION_AFTER - Duration::from_secs(1));
    // Learn the controller's session, then hear from it.
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    let Some((_, Some(AuthMsg::Challenge { nonce, .. }), _)) = m.sent().first().cloned() else {
        panic!("no challenge");
    };
    m.receive(&c.signed(
        &auth(CTRL, &msg::challenge(auth_op::RESPONSE, ME, &nonce)),
        &MESH_KEY,
    ));
    m.later(Duration::from_secs(2));

    let successor = new_controller_keys();
    let pk = successor
        .pair_key(OTHER, successor.public(), ME, &public, None)
        .expect("pair key");
    let seq = m.engine.record().last_key_seq + 65536;
    m.auth(&auth(
        OTHER,
        &msg::succession(OTHER, ME, successor.public(), seq, &[0x81; 24], &pk),
    ));
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(CTRL));
}

#[test]
fn forget_signs_nothing_afterwards() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.forget();
    assert_eq!(m.engine.outbound(ping(ME), None), vec![ping(ME)]);
    assert!(m.engine.record() == &Record::default());
    assert_eq!(passed(&m.receive(&ping(OTHER))), Some((false, true)));
}

#[test]
fn a_restart_keeps_the_record() {
    let store: Arc<MemStore> = Arc::default();
    let now = Instant::now();
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    store.save(&m.engine.record().encode()).expect("save");
    let again = Engine::new(store, ME, counting, now);
    assert!(again.record() == m.engine.record());
    assert_eq!(again.epoch(), 1);
    let _ = m.sent();
}

/// The other endpoint's copy of a verified frame passes, as verified, within
/// 100 ms of the first; later it is a replay.
#[test]
fn the_other_endpoints_copy_passes() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    let Some((_, Some(AuthMsg::Challenge { nonce, .. }), _)) = m.sent().first().cloned() else {
        panic!("no challenge");
    };
    m.receive(&c.signed(
        &auth(CTRL, &msg::challenge(auth_op::RESPONSE, ME, &nonce)),
        &MESH_KEY,
    ));
    let frame = c.signed(&ping(CTRL), &MESH_KEY);
    assert_eq!(passed(&m.receive(&frame)), Some((true, true)));
    m.later(Duration::from_millis(100));
    assert_eq!(passed(&m.receive(&frame)), Some((true, true)));
    m.later(Duration::from_millis(1));
    assert_eq!(m.receive(&frame), Verdict::Drop);
}

/// A frame with a verified frame's counter and tag but other bytes is no copy
/// of it: its tag is checked, and it is dropped.
#[test]
fn a_forged_copy_is_dropped() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.learn_from(&mut c, CTRL);
    let frame = c.signed(&mesh_operation(CTRL, 1, OTHER), &MESH_KEY);
    assert_eq!(passed(&m.receive(&frame)), Some((true, true)));
    let mut forged = frame.clone();
    forged[crate::wire::HEADER_LEN + 4] ^= 1;
    assert_eq!(m.receive(&forged), Verdict::Drop);
    assert_eq!(passed(&m.receive(&frame)), Some((true, true)), "the copy");
}

#[test]
fn a_signed_frame_stamped_2_is_dropped() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let broken = frame(OTHER, 0x4A, 2, &[1]);
    assert_eq!(m.receive(&c.signed(&broken, &MESH_KEY)), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);
}

#[test]
fn succession_needs_a_newer_seq() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    let successor = new_controller_keys();
    let pk = successor
        .pair_key(OTHER, successor.public(), ME, &public, None)
        .expect("pair key");
    m.later(SUCCESSION_AFTER);
    let seq = m.engine.record().last_key_seq;
    m.auth(&auth(
        OTHER,
        &msg::succession(OTHER, ME, successor.public(), seq, &[0x81; 24], &pk),
    ));
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(CTRL));
    assert_eq!(m.sent(), vec![]);
}

/// A MEMBERS page carries at most 28 entries.
#[test]
fn a_members_page_of_29_is_refused() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    let public = m.public();
    let list: Vec<_> = (0..29u8)
        .map(|i| (DeviceUid::from_array([i; 16]), [i; 32]))
        .collect();
    c.seq += 1;
    let page = auth(
        CTRL,
        &msg::members(
            CTRL,
            ME,
            0,
            1,
            c.seq,
            &list,
            &[0x40; 24],
            &c.pair_key(&public),
        ),
    );
    m.auth(&page);
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.record().members.len(), 3);
}

/// A HANDOVER naming this unit pins it to itself and says so.
#[test]
fn a_handover_to_this_unit_is_reported() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    // The member list must hold this unit's key for the HANDOVER to name it.
    let mut rec = m.engine.record().clone();
    for (uid, p) in &mut rec.members {
        if *uid == ME {
            *p = public;
        }
    }
    m.engine.set_record(rec);
    m.engine.take_events();
    c.seq += 1;
    m.auth(&auth(
        CTRL,
        &msg::handover(
            CTRL,
            ME,
            ME,
            &public,
            c.seq,
            &[0x61; 24],
            &c.pair_key(&public),
        ),
    ));
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(ME));
    let events = m.engine.take_events();
    assert!(
        events.contains(&AuthEvent::HandedOver {
            from: CTRL,
            seq: c.seq
        }),
        "{events:?}"
    );
    assert!(m.engine.last_verified(CTRL).is_none());
}

const DRIVER: DeviceUid = DeviceUid::from_array([0x90; 16]);

/// A driver's relayed frame goes out signed with this unit's own session and
/// counter, under the driver's uid.
#[test]
fn a_driver_frame_is_signed_with_this_units_session() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.sign_for(DRIVER, true);
    let own = m.engine.outbound(ping(ME), None);
    let relayed = m.engine.outbound(ping(DRIVER), None);
    let (a, b) = (
        Signed::parse(&own[0]).expect("signed"),
        Signed::parse(&relayed[0]).expect("signed"),
    );
    assert_eq!(b.sender(), DRIVER);
    assert_eq!(b.session(), a.session());
    assert_eq!(b.counter(), a.counter() + 1);
}

/// A CHALLENGE addressed to a driver this unit signs for is answered under
/// the driver's uid; one to any other driver is not.
#[test]
fn a_challenge_to_a_driver_is_answered_for_it() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let challenge = auth(OTHER, &msg::challenge(auth_op::CHALLENGE, DRIVER, &[7; 16]));
    m.engine.on_auth(
        &challenge,
        false,
        CTRL,
        JoinFrom::Ignored,
        m.now,
        &mut m.out,
    );
    assert_eq!(m.out, vec![]);

    m.engine.sign_for(DRIVER, true);
    m.engine.on_auth(
        &challenge,
        false,
        CTRL,
        JoinFrom::Ignored,
        m.now,
        &mut m.out,
    );
    assert_eq!(
        std::mem::take(&mut m.out),
        vec![Outbound {
            from: Some(DRIVER),
            opcode: msg::AUTH_OPCODE,
            payload: msg::challenge(auth_op::RESPONSE, OTHER, &[7; 16]),
            to: OTHER,
        }]
    );

    m.engine.sign_for(DRIVER, false);
    m.engine.on_auth(
        &challenge,
        false,
        CTRL,
        JoinFrom::Ignored,
        m.now,
        &mut m.out,
    );
    assert_eq!(m.out, vec![]);
}

/// This unit's own signed copy of a driver's frame, looped back, is dropped
/// as its own frames are, and not challenged.
#[test]
fn a_driver_frame_coming_back_is_dropped() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.sign_for(DRIVER, true);
    let relayed = m.engine.outbound(ping(DRIVER), None);
    assert_eq!(m.receive(&relayed[0]), Verdict::Drop);
    assert_eq!(m.sent(), vec![]);
}

/// Answers for a driver count against the same limit as this unit's own.
#[test]
fn answers_for_a_driver_are_limited() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.sign_for(DRIVER, true);
    let challenge = auth(OTHER, &msg::challenge(auth_op::CHALLENGE, DRIVER, &[7; 16]));
    for _ in 0..3 {
        m.engine.on_auth(
            &challenge,
            false,
            CTRL,
            JoinFrom::Ignored,
            m.now,
            &mut m.out,
        );
    }
    assert_eq!(m.out.len(), 2);
}

/// A unit re-pinned to another controller takes that controller's KEY under
/// the pair key with it, and keeps the keys it holds until then.
#[test]
fn a_unit_repinned_to_a_new_controller_takes_its_key() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let public = m.public();
    let mut new = Controller::new();
    new.keys = new_controller_keys();
    new.seq = c.seq + 65536;
    let new_public = *new.keys.public();

    assert!(!m.engine.pin_to(OTHER, &[0; 32], m.now));
    assert_eq!(m.engine.record().pin.map(|p| p.uid), Some(CTRL));

    m.engine.take_events();
    assert!(m.engine.pin_to(OTHER, &new_public, m.now));
    assert_eq!(m.engine.take_events(), vec![AuthEvent::Changed]);
    let pin = m.engine.record().pin.expect("pinned");
    assert_eq!((pin.uid, pin.public), (OTHER, new_public));
    assert_eq!(
        m.engine.controller_heard(),
        Some(m.now),
        "succession counts from the re-pin"
    );
    assert_eq!(m.engine.key_id(), Some(crate::auth_key_id(&MESH_KEY)));

    // A verified KEY_ACK to this unit is still reported: peers ack the
    // HANDOVER it sent to it as the old controller.
    m.engine.take_events();
    let ack = auth(CTRL, &msg::key_ack(ME, 1, 99));
    m.engine
        .on_auth(&ack, true, OTHER, JoinFrom::Ignored, m.now, &mut m.out);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::KeyAck {
            from: CTRL,
            epoch: 1,
            seq: 99
        }]
    );
    assert_eq!(m.engine.epoch(), 1);
    assert_eq!(m.engine.record().members.len(), 3);

    // The new controller's KEY, from its uid under its pair key, is taken.
    let pair_key = new
        .keys
        .pair_key(OTHER, &new_public, ME, &public, None)
        .expect("pair key");
    new.seq += 1;
    let f = KeyFields {
        target: ME,
        controller_public: &new_public,
        epoch: 2,
        seq: new.seq,
        mode: 1,
        flags: KEY_FLAG_ACTIVATE,
        mesh_key: &MESH_KEY_2,
    };
    m.auth(&auth(OTHER, &msg::key(OTHER, &f, &[3; 24], &pair_key)));
    assert_eq!(m.engine.epoch(), 2);
    let ack = m.sent();
    assert!(
        matches!(
            ack[..],
            [(_, Some(AuthMsg::KeyAck { epoch: 2, .. }), OTHER)]
        ),
        "{ack:?}"
    );
}

// ---- admission ---------------------------------------------------------------

fn claim_only() -> PairFlags {
    PairFlags {
        claim: true,
        ..PairFlags::default()
    }
}

fn claim_open() -> PairFlags {
    PairFlags {
        claim: true,
        open: true,
        ..PairFlags::default()
    }
}

/// The flags of the PUBKEY `m` answers a PAIR with.
fn pubkey_flags(m: &mut Member) -> PairFlags {
    m.auth(&auth(CTRL, &msg::pair(ME)));
    match m.sent()[..] {
        [(_, Some(AuthMsg::Pubkey { flags, .. }), CTRL)] => flags,
        ref other => panic!("no PUBKEY: {other:?}"),
    }
}

/// An unpinned unit takes a KEY under the claimed pair key only, and its
/// PUBKEY never offers the unclaimed one.
#[test]
fn an_unpinned_unit_takes_only_the_claimed_key() {
    let mut c = Controller::new();
    let mut m = Member::new();
    assert_eq!(pubkey_flags(&mut m), claim_only());
    let public = m.public();
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    assert!(m.engine.record().pin.is_none());
    assert_eq!(m.sent(), vec![]);

    c.code = m.engine.claim_code_held();
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    assert_eq!(
        m.engine.record().pin.map(|p| p.pair_key),
        Some(c.pair_key(&public))
    );
}

/// A key under another code is refused: the installer entered a wrong one.
#[test]
fn a_key_under_a_wrong_code_is_refused() {
    let mut c = Controller::new();
    let mut m = Member::new();
    pubkey_flags(&mut m);
    let public = m.public();
    c.code = Some(ClaimCode::from_bytes([0x11; 10]));
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    assert!(m.engine.record().pin.is_none());
    assert_eq!(m.sent(), vec![]);
}

/// Pinning keeps the code, to move. Forgetting the record makes a new key
/// pair, and a new code.
#[test]
fn a_pinned_unit_keeps_its_code() {
    let mut c = Controller::new();
    let mut fresh = Member::new();
    assert_eq!(fresh.engine.claim_code_held(), None, "no key pair yet");
    let code = fresh.engine.claim_code();
    assert!(code.is_some());
    assert_eq!(fresh.engine.claim_code_held(), code);

    let mut m = Member::paired(&mut c, AuthMode::Signing);
    assert!(c.code.is_some());
    assert_eq!(m.engine.claim_code(), c.code, "kept, to move");
    assert_eq!(m.engine.claim_code_held(), c.code);

    let mut rec = m.engine.record().clone();
    let pin = rec.pin.as_mut().expect("pinned");
    pin.uid = ME;
    m.engine.set_record(rec);
    assert_eq!(m.engine.claim_code(), None, "the controller of the keys");
    assert_eq!(m.engine.claim_code_held(), None);

    let before = c.code;
    m.engine.forget();
    let after = m.engine.claim_code();
    assert!(after.is_some() && after != before);
}

fn join(sender: DeviceUid, flags: PairFlags, public: &Public) -> Vec<u8> {
    auth(sender, &msg::join(flags, public, None))
}

impl Member {
    /// Receives a 0x5A frame as a mesh controller would from a unit that is
    /// not its member.
    fn auth_as_mesh_controller(&mut self, data: &[u8]) {
        self.auth_joining(data, JoinFrom::Stranger);
    }

    fn auth_joining(&mut self, data: &[u8], join_from: JoinFrom) {
        if let Verdict::Pass {
            frame, verified, ..
        } = self.receive(data)
        {
            self.engine
                .on_auth(&frame, verified, ME, join_from, self.now, &mut self.out);
        }
    }

    fn joins(&self) -> Vec<(DeviceUid, PairFlags, Public)> {
        self.engine
            .joins(self.now)
            .into_iter()
            .map(|(uid, j)| (uid, j.flags, j.public))
            .collect()
    }
}

fn uid(n: u8) -> DeviceUid {
    DeviceUid::from_array([n; 16])
}

/// A mesh controller lists a JOIN for two minutes after the last one, and
/// reports it when it is new or changes.
#[test]
fn a_join_is_listed_for_two_minutes() {
    let mut m = Member::new();
    let public = [0x77; 32];
    m.auth(&join(STRANGER, claim_only(), &public));
    assert_eq!(m.joins(), vec![], "only a mesh controller takes it");
    assert_eq!(m.engine.take_events(), vec![]);

    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    assert_eq!(m.joins(), vec![(STRANGER, claim_only(), public)]);
    let join_event = |flags, public| {
        vec![
            AuthEvent::Join {
                peer: STRANGER,
                flags,
                public,
                other_mesh: None,
            },
            AuthEvent::JoinHeard {
                peer: STRANGER,
                flags,
                public,
                other_mesh: None,
            },
        ]
    };
    assert_eq!(m.engine.take_events(), join_event(claim_only(), public));

    m.later(Duration::from_secs(30));
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::JoinHeard {
            peer: STRANGER,
            flags: claim_only(),
            public,
            other_mesh: None,
        }],
        "a repeat is heard, not a new request"
    );
    m.auth_as_mesh_controller(&join(STRANGER, claim_open(), &public));
    assert_eq!(m.engine.take_events(), join_event(claim_open(), public));
    let other = [0x78; 32];
    m.auth_as_mesh_controller(&join(STRANGER, claim_open(), &other));
    assert_eq!(m.engine.take_events(), join_event(claim_open(), other));
    assert_eq!(m.joins(), vec![(STRANGER, claim_open(), other)]);

    m.later(JOIN_LISTED - Duration::from_secs(1));
    assert_eq!(m.joins().len(), 1);
    m.later(Duration::from_secs(1));
    assert_eq!(m.joins(), vec![]);
    m.auth_as_mesh_controller(&join(STRANGER, claim_open(), &other));
    assert_eq!(
        m.engine.take_events(),
        join_event(claim_open(), other),
        "listed again, so reported again"
    );
}

/// A JOIN from a keyed peer is heard, not listed; one from this unit itself
/// is ignored.
#[test]
fn a_join_from_a_keyed_peer_is_heard_not_listed() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Off);
    m.auth_as_mesh_controller(&join(OTHER, claim_only(), &[0x77; 32]));
    m.auth_as_mesh_controller(&join(ME, claim_only(), &[0x77; 32]));
    assert_eq!(m.joins(), vec![]);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::JoinHeard {
            peer: OTHER,
            flags: claim_only(),
            public: [0x77; 32],
            other_mesh: None,
        }]
    );

    // A request taken before the unit was keyed is listed no longer.
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &[0x77; 32]));
    assert_eq!(m.joins().len(), 1);
    let mut rec = m.engine.record().clone();
    rec.members.push((STRANGER, [0x77; 32]));
    m.engine.set_record(rec);
    assert_eq!(m.joins(), vec![]);
}

/// A pinned JOIN is listed and reported with the controller whose keys the
/// unit holds; another controller there is a changed request.
#[test]
fn a_pinned_join_names_the_other_mesh() {
    let mut m = Member::new();
    let public = [0x77; 32];
    let pinned = PairFlags::from_wire(0x2D);
    let pinned_join = |other| auth(STRANGER, &msg::join(pinned, &public, Some(other)));
    m.auth_as_mesh_controller(&pinned_join(OTHER));
    let mut listed = m.engine.joins(m.now);
    assert_eq!(listed.len(), 1);
    let (_, j) = listed.remove(0);
    assert_eq!((j.flags, j.other_mesh), (pinned, Some(OTHER)));
    let events = |other| {
        vec![
            AuthEvent::Join {
                peer: STRANGER,
                flags: pinned,
                public,
                other_mesh: Some(other),
            },
            AuthEvent::JoinHeard {
                peer: STRANGER,
                flags: pinned,
                public,
                other_mesh: Some(other),
            },
        ]
    };
    assert_eq!(m.engine.take_events(), events(OTHER));
    m.auth_as_mesh_controller(&pinned_join(OTHER));
    assert_eq!(m.engine.take_events().len(), 1, "heard, not changed");
    m.auth_as_mesh_controller(&pinned_join(CTRL));
    assert_eq!(m.engine.take_events(), events(CTRL));
}

/// A mesh member's JOIN is heard every time it is sent, and never listed.
#[test]
fn a_join_from_a_mesh_member_is_heard_every_time() {
    let mut m = Member::new();
    let flags = PairFlags::from_wire(0x11);
    let heard = vec![AuthEvent::JoinHeard {
        peer: STRANGER,
        flags,
        public: [0x77; 32],
        other_mesh: None,
    }];
    m.auth_joining(&join(STRANGER, flags, &[0x77; 32]), JoinFrom::Member);
    assert_eq!(m.engine.take_events(), heard);
    m.later(Duration::from_secs(30));
    m.auth_joining(&join(STRANGER, flags, &[0x77; 32]), JoinFrom::Member);
    assert_eq!(m.engine.take_events(), heard);
    assert_eq!(m.joins(), vec![]);
}

/// At most 16 requests are held: a new unit takes the place of the one
/// heard longest ago.
#[test]
fn a_seventeenth_join_replaces_the_oldest() {
    let mut m = Member::new();
    for n in 0..JOINS_MAX as u8 {
        m.auth_as_mesh_controller(&join(uid(0x80 + n), claim_only(), &[n; 32]));
        m.later(Duration::from_secs(1));
    }
    m.auth_as_mesh_controller(&join(uid(0x80), claim_only(), &[0; 32]));
    m.later(Duration::from_secs(1));
    m.auth_as_mesh_controller(&join(uid(0xA0), claim_only(), &[0xA0; 32]));
    let listed: Vec<_> = m.joins().into_iter().map(|(u, ..)| u).collect();
    assert_eq!(listed.len(), JOINS_MAX);
    assert!(listed.contains(&uid(0xA0)));
    assert!(listed.contains(&uid(0x80)), "refreshed, so not the oldest");
    assert!(!listed.contains(&uid(0x81)));
}

/// A rejected unit's JOINs are ignored for an hour, then taken again.
#[test]
fn a_rejected_join_is_ignored_for_an_hour() {
    let mut m = Member::new();
    let public = [0x77; 32];
    assert!(!m.engine.reject_join(STRANGER, m.now), "nothing to reject");
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    m.engine.take_events();
    assert!(m.engine.reject_join(STRANGER, m.now));
    assert_eq!(m.joins(), vec![]);

    m.later(JOIN_REJECTED - Duration::from_secs(1));
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    assert_eq!(m.joins(), vec![]);
    assert_eq!(m.engine.take_events(), vec![]);

    m.later(Duration::from_secs(1));
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    assert_eq!(m.joins(), vec![(STRANGER, claim_only(), public)]);
}

/// A PUBKEY must carry the key the unit's JOIN did; a verified KEY_ACK from
/// the unit clears its request.
#[test]
fn a_pubkey_must_carry_the_joined_key() {
    let mut m = Member::new();
    let public = [0x77; 32];
    m.auth_as_mesh_controller(&join(STRANGER, claim_only(), &public));
    m.engine.take_events();

    m.auth(&auth(STRANGER, &msg::pubkey(ME, claim_only(), &[0x78; 32])));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::PubkeyNotJoined { from: STRANGER }]
    );
    m.auth(&auth(STRANGER, &msg::pubkey(ME, claim_open(), &public)));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::Pubkey {
            from: STRANGER,
            flags: claim_open(),
            public
        }]
    );

    let ack = auth(STRANGER, &msg::key_ack(ME, 1, 1));
    m.engine
        .on_auth(&ack, false, CTRL, JoinFrom::Stranger, m.now, &mut m.out);
    assert_eq!(m.joins().len(), 1, "an unverified ack changes nothing");
    m.engine
        .on_auth(&ack, true, CTRL, JoinFrom::Stranger, m.now, &mut m.out);
    assert_eq!(m.joins(), vec![]);
    m.auth(&auth(STRANGER, &msg::pubkey(ME, claim_only(), &[0x78; 32])));
    assert!(matches!(
        m.engine.take_events()[..],
        [AuthEvent::KeyAck { .. }, AuthEvent::Pubkey { .. }]
    ));
}

// ---- pairing codes -------------------------------------------------------

/// A unit with pairing codes, played by hand: it answers a PAKE under the
/// code it shows.
struct OtpUnit {
    uid: DeviceUid,
    keys: KeyPair,
    /// The flags byte it binds into the run, as sent.
    flags: u8,
}

impl OtpUnit {
    fn new(uid: DeviceUid) -> Self {
        Self {
            uid,
            keys: KeyPair::from_secret([0x61; 32]),
            flags: 0x0D,
        }
    }

    fn public(&self) -> Public {
        *self.keys.public()
    }

    /// Its PAKE_REPLY to `pake` under `shown`, carrying `wire_flags`, and
    /// the pair key it agreed.
    fn answer(&self, pake: &[u8], shown: &[u8], wire_flags: u8) -> (Vec<u8>, PairKey) {
        let Some(AuthMsg::Pake {
            target,
            sid,
            public,
            share,
        }) = AuthMsg::parse(pake)
        else {
            panic!("a PAKE: {pake:?}");
        };
        assert_eq!(target, self.uid);
        let scalar = [0x62; 32];
        let g = cpace::calculate_generator(shown, &pake_ci(ME, self.uid), &sid);
        let yb = cpace::scalar_mult(&scalar, &g);
        let k = cpace::secret_point(&scalar, &share).expect("not low order");
        let mut ad_b = self.public().to_vec();
        ad_b.push(self.flags);
        let isk = cpace::isk(&sid, &k, &share, &public, &yb, &ad_b);
        let reply = msg::pake_reply(ME, wire_flags, &self.public(), &yb, &sid, &pake_tag(&isk));
        let key = self.keys.pake_pair_key(&public, &isk).expect("pair key");
        (auth(self.uid, &reply), PairKey::from_bytes(key))
    }
}

fn code() -> PairingCode {
    "042917".parse().expect("a code")
}

impl Member {
    fn pake(&mut self, unit: &OtpUnit) -> Vec<u8> {
        let pake = self
            .engine
            .start_pake(unit.uid, &unit.public(), &code(), self.now)
            .expect("a run");
        self.engine.take_events();
        pake
    }
}

/// The right code agrees the pair key the unit holds; a resent reply after
/// that changes nothing.
#[test]
fn a_pake_under_the_shown_code_agrees_the_pair_key() {
    let mut m = Member::new();
    let unit = OtpUnit::new(STRANGER);
    let pake = m.pake(&unit);
    let (reply, key) = unit.answer(&pake, b"042917", unit.flags);
    m.auth(&reply);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::PakeAgreed {
            from: STRANGER,
            flags: PairFlags::from_wire(unit.flags),
            key
        }]
    );
    assert_eq!(m.sent(), vec![], "the KEY is the application's to send");
    m.auth(&reply);
    assert_eq!(m.engine.take_events(), vec![], "the run is over");
}

/// A flag bit this crate does not know is still bound as the unit sent it.
#[test]
fn a_pake_reply_binds_flag_bits_this_crate_does_not_know() {
    let mut m = Member::new();
    let unit = OtpUnit {
        flags: 0x8D,
        ..OtpUnit::new(STRANGER)
    };
    let pake = m.pake(&unit);
    let (reply, key) = unit.answer(&pake, b"042917", unit.flags);
    m.auth(&reply);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::PakeAgreed {
            from: STRANGER,
            flags: PairFlags::from_wire(0x8D),
            key
        }]
    );
}

/// A reply under another code ends the run with WrongCode, as does a
/// low-order share or flags other than the ones the unit bound.
#[test]
fn a_pake_under_another_code_is_a_wrong_code() {
    let mut m = Member::new();
    let unit = OtpUnit::new(STRANGER);
    let wrong = vec![AuthEvent::WrongCode { from: STRANGER }];

    let pake = m.pake(&unit);
    let (reply, _) = unit.answer(&pake, b"042918", unit.flags);
    m.auth(&reply);
    assert_eq!(m.engine.take_events(), wrong);
    let (right, _) = unit.answer(&pake, b"042917", unit.flags);
    m.auth(&right);
    assert_eq!(m.engine.take_events(), vec![], "the run is over");

    let pake = m.pake(&unit);
    let (mut reply, _) = unit.answer(&pake, b"042917", unit.flags);
    reply[24 + 52..24 + 84].fill(0);
    m.auth(&reply);
    assert_eq!(m.engine.take_events(), wrong, "a low-order share");

    let pake = m.pake(&unit);
    let (reply, _) = unit.answer(&pake, b"042917", 0x0F);
    m.auth(&reply);
    assert_eq!(m.engine.take_events(), wrong, "flags the unit did not bind");
}

/// A reply for another sid, from another key or to another controller is not
/// the unit's answer: the run keeps waiting for it.
#[test]
fn a_reply_that_is_not_the_runs_leaves_it_waiting() {
    let mut m = Member::new();
    let unit = OtpUnit::new(STRANGER);
    let first = m.pake(&unit);
    let pake = m.pake(&unit);

    let (stale, _) = unit.answer(&first, b"042917", unit.flags);
    m.auth(&stale);
    let impostor = OtpUnit {
        keys: KeyPair::from_secret([0x63; 32]),
        ..OtpUnit::new(STRANGER)
    };
    let (other_key, _) = impostor.answer(&pake, b"042917", unit.flags);
    m.auth(&other_key);
    let (mut to_everyone, _) = unit.answer(&pake, b"042917", unit.flags);
    to_everyone[24 + 4..24 + 20].fill(0);
    m.auth(&to_everyone);
    let (from_other_uid, _) = unit.answer(&pake, b"042917", unit.flags);
    let mut from_other_uid = from_other_uid;
    from_other_uid[4..20].copy_from_slice(OTHER.as_bytes());
    m.auth(&from_other_uid);
    assert_eq!(m.engine.take_events(), vec![]);

    let (reply, key) = unit.answer(&pake, b"042917", unit.flags);
    m.auth(&reply);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::PakeAgreed {
            from: STRANGER,
            flags: PairFlags::from_wire(unit.flags),
            key
        }]
    );
}

/// A run ends unanswered after a minute, and the oldest of too many runs is
/// dropped.
#[test]
fn runs_expire_and_are_bounded() {
    let unit = OtpUnit::new(STRANGER);
    for (after, answered) in [
        (PAKE_RUN_LIFE - Duration::from_secs(1), true),
        (PAKE_RUN_LIFE, false),
    ] {
        let mut m = Member::new();
        let pake = m.pake(&unit);
        let (reply, _) = unit.answer(&pake, b"042917", unit.flags);
        m.later(after);
        m.auth(&reply);
        assert_eq!(
            m.engine.take_events().len(),
            usize::from(answered),
            "{after:?}"
        );
    }

    let mut m = Member::new();
    let units: Vec<_> = (0..=PAKE_RUNS_MAX as u8)
        .map(|n| OtpUnit::new(uid(0x80 + n)))
        .collect();
    let pakes: Vec<_> = units
        .iter()
        .map(|u| {
            m.later(Duration::from_millis(1));
            m.pake(u)
        })
        .collect();
    for (u, pake) in units.iter().zip(&pakes) {
        let (reply, _) = u.answer(pake, b"042917", u.flags);
        m.auth(&reply);
    }
    let agreed: Vec<_> = m
        .engine
        .take_events()
        .into_iter()
        .map(|e| match e {
            AuthEvent::PakeAgreed { from, .. } => from,
            e => panic!("{e:?}"),
        })
        .collect();
    let expected: Vec<_> = units[1..].iter().map(|u| u.uid).collect();
    assert_eq!(agreed, expected, "the oldest run was dropped");

    // A new run with a unit already held replaces its run alone.
    let mut m = Member::new();
    let held = &units[..PAKE_RUNS_MAX];
    let pakes: Vec<_> = held
        .iter()
        .map(|u| {
            m.later(Duration::from_millis(1));
            m.pake(u)
        })
        .collect();
    let again = m.pake(&held[PAKE_RUNS_MAX - 1]);
    let (reply, _) = held[0].answer(&pakes[0], b"042917", held[0].flags);
    m.auth(&reply);
    let (reply, _) = held[PAKE_RUNS_MAX - 1].answer(&again, b"042917", held[0].flags);
    m.auth(&reply);
    assert_eq!(m.engine.take_events().len(), 2);
}

/// A low-order public key starts no run, and forgetting ends every run.
#[test]
fn a_low_order_key_starts_no_run_and_forget_ends_them() {
    let mut m = Member::new();
    assert_eq!(
        m.engine.start_pake(STRANGER, &[0; 32], &code(), m.now),
        None
    );

    let unit = OtpUnit::new(STRANGER);
    let pake = m.pake(&unit);
    let (reply, _) = unit.answer(&pake, b"042917", unit.flags);
    m.engine.forget();
    m.engine.take_events();
    m.auth(&reply);
    assert_eq!(m.engine.take_events(), vec![]);
}

/// This crate shows no pairing codes: a unit built on it ignores PAKE and
/// CANCEL.
#[test]
fn a_unit_ignores_pake_and_cancel() {
    let mut m = Member::new();
    let ctrl = KeyPair::from_secret([0x51; 32]);
    m.auth(&auth(
        CTRL,
        &msg::pake(ME, 0, &[1; 16], ctrl.public(), &[9; 32]),
    ));
    m.auth(&auth(CTRL, &msg::cancel(ME)));
    assert_eq!(m.sent(), vec![]);
    assert_eq!(m.engine.take_events(), vec![]);
    assert!(!m.engine.pair_flags().otp);
}

// ---- moving to another mesh ----------------------------------------------

const NEW: DeviceUid = DeviceUid::from_array([0x60; 16]);

/// The key pair of the controller `from`, which this unit may move to.
fn mover_keys(from: DeviceUid) -> KeyPair {
    KeyPair::from_secret([from.as_bytes()[0] ^ 0x01; 32])
}

/// A KEY of `from` for this unit, under the pair key `code` gives, carrying
/// epoch 1 of [`MESH_KEY_2`].
fn move_key(
    from: DeviceUid,
    member_public: &Public,
    code: Option<&ClaimCode>,
    seq: u32,
) -> Vec<u8> {
    let keys = mover_keys(from);
    let pair_key = keys
        .pair_key(from, keys.public(), ME, member_public, code)
        .expect("pair key");
    let f = KeyFields {
        target: ME,
        controller_public: keys.public(),
        epoch: 1,
        seq,
        mode: AuthMode::Signing.to_wire(),
        flags: KEY_FLAG_ACTIVATE,
        mesh_key: &MESH_KEY_2,
    };
    auth(from, &msg::key(from, &f, &[seq as u8; 24], &pair_key))
}

/// A 0x3B mesh operation of `kind` on `target`.
fn mesh_operation(sender: DeviceUid, kind: u8, target: DeviceUid) -> Vec<u8> {
    let mut p = vec![0u8; 40];
    p[0] = kind;
    p[4..20].copy_from_slice(target.as_bytes());
    p[20..36].copy_from_slice(sender.as_bytes());
    frame(sender, 0x3B, 0x2A, &p)
}

impl Member {
    /// Sends a PAIR from `from`: the flags of the PUBKEY that answered it.
    fn paired_by(&mut self, from: DeviceUid) -> Option<PairFlags> {
        self.auth(&auth(from, &msg::pair(ME)));
        match self.sent()[..] {
            [(_, Some(AuthMsg::Pubkey { flags, .. }), to)] if to == from => Some(flags),
            [] => None,
            ref other => panic!("not a PUBKEY: {other:?}"),
        }
    }

    fn code(&mut self) -> ClaimCode {
        self.engine.claim_code().expect("a claim code")
    }

    fn pinned_to(&self) -> Option<DeviceUid> {
        self.engine.record().pin.map(|p| p.uid)
    }

    fn become_key_controller(&mut self) {
        let mut rec = self.engine.record().clone();
        rec.pin.as_mut().expect("pinned").uid = ME;
        self.engine.set_record(rec);
    }

    /// Lets `c`'s signed frames verify, as a challenge and its response do.
    fn learn(&mut self, c: &mut Controller) {
        self.learn_from(c, CTRL);
    }

    /// Lets the frames `c` signs as `sender` verify.
    fn learn_from(&mut self, c: &mut Controller, sender: DeviceUid) {
        let _ = self.receive(&c.signed(&ping(sender), &MESH_KEY));
        let Some((_, Some(AuthMsg::Challenge { nonce, .. }), _)) = self.sent().first().cloned()
        else {
            panic!("no challenge");
        };
        let response = c.signed(
            &auth(sender, &msg::challenge(auth_op::RESPONSE, ME, &nonce)),
            &MESH_KEY,
        );
        let _ = self.receive(&response);
        self.sent();
    }
}

fn moving_flags() -> PairFlags {
    PairFlags {
        claim: true,
        pinned: true,
        ..PairFlags::default()
    }
}

/// A pinned unit answers another controller's PAIR with PINNED, and its own
/// controller's only once that has been silent for ten minutes; the
/// controller of the keys never moves.
#[test]
fn a_pinned_unit_answers_another_controllers_pair() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    assert_eq!(m.paired_by(NEW), Some(moving_flags()));
    assert_eq!(m.paired_by(CTRL), None, "its own controller, heard");
    m.later(CONTROLLER_SILENT - Duration::from_secs(1));
    assert_eq!(m.paired_by(CTRL), None);
    m.later(Duration::from_secs(1));
    assert_eq!(m.paired_by(CTRL), Some(moving_flags()), "silent");

    m.become_key_controller();
    assert_eq!(m.paired_by(NEW), None);
}

/// A KEY of its own controller that opens counts as hearing from it: its PAIR
/// is not taken as of one the unit moves to.
#[test]
fn its_own_controllers_key_keeps_it_heard() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.later(CONTROLLER_SILENT - Duration::from_secs(60));
    let own = c.key(&m.public(), 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    m.auth(&own);
    m.sent();
    m.later(Duration::from_secs(120));
    assert_eq!(m.paired_by(CTRL), None);
}

/// A KEY of a controller the unit moves to, under its claimed pair key,
/// drops the old mesh's keys and pins that controller.
#[test]
fn a_move_key_under_the_claim_code_pins_the_new_controller() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let secret = m.engine.record().secret;
    let code = m.code();
    let next = c.key(&m.public(), 2, &MESH_KEY, 1, 0);
    m.auth(&next);
    m.sent();
    assert_eq!(m.engine.record().next.map(|e| e.number), Some(2));
    m.paired_by(NEW);
    m.auth(&move_key(NEW, &m.public(), Some(&code), 1));
    assert!(
        matches!(
            m.sent()[..],
            [(
                _,
                Some(AuthMsg::KeyAck {
                    epoch: 1,
                    seq: 1,
                    ..
                }),
                NEW
            )]
        ),
        "acked"
    );
    let rec = m.engine.record();
    assert_eq!(m.pinned_to(), Some(NEW));
    assert!(rec.secret == secret, "the same key pair");
    assert!(rec.members.is_empty(), "the old mesh's members are gone");
    assert_eq!(
        rec.current.map(|e| (e.number, e.key)),
        Some((1, MESH_KEY_2))
    );
    assert_eq!(rec.next.map(|e| e.number), None);
    assert_eq!(rec.mode, AuthMode::Signing);
    assert!(m.engine.take_events().contains(&AuthEvent::Changed));

    let old = c.key(&m.public(), 9, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    m.auth(&old);
    assert_eq!(m.sent(), vec![], "the old controller's key opens no more");
    assert_eq!(m.pinned_to(), Some(NEW));
}

/// A move KEY needs that controller's PAIR within ten minutes, and the
/// claimed pair key: the unclaimed one is never taken.
#[test]
fn a_move_key_needs_a_pair_and_the_code() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let code = m.code();
    m.auth(&move_key(NEW, &m.public(), Some(&code), 1));
    assert_eq!((m.sent(), m.pinned_to()), (vec![], Some(CTRL)), "no PAIR");

    m.paired_by(NEW);
    m.auth(&move_key(NEW, &m.public(), None, 1));
    assert_eq!((m.sent(), m.pinned_to()), (vec![], Some(CTRL)), "unclaimed");

    m.later(MOVE_LIFE);
    m.auth(&move_key(NEW, &m.public(), Some(&code), 2));
    assert_eq!((m.sent(), m.pinned_to()), (vec![], Some(CTRL)), "expired");
}

/// A wrong code counts once per PAIR, as a controller re-sends its KEY until
/// acked; ten lock pairing with another controller for ten minutes.
#[test]
fn ten_wrong_codes_lock_pairing_with_another_controller() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let code = m.code();
    let attempts = |m: &Member| m.engine.record().pairing_attempts;
    m.paired_by(NEW);
    m.auth(&move_key(NEW, &m.public(), None, 1));
    m.auth(&move_key(NEW, &m.public(), None, 1));
    assert_eq!(attempts(&m), 1, "once per PAIR");
    for n in 2..PAIRING_ATTEMPTS {
        m.paired_by(NEW);
        m.auth(&move_key(NEW, &m.public(), None, 1));
        assert_eq!(attempts(&m), n);
        assert_eq!(m.engine.pairing_lock_left(m.now), None);
    }
    m.paired_by(NEW);
    m.auth(&move_key(NEW, &m.public(), None, 1));
    assert_eq!(attempts(&m), 0);
    assert!(m.engine.record().pairing_locked);
    assert_eq!(m.engine.pairing_lock_left(m.now), Some(PAIRING_LOCK));

    // A lock survives a restart, and starts over.
    let restarted = Engine::new(
        Arc::new(MemStore(Mutex::new(Some(m.engine.record().encode())))),
        ME,
        counting,
        m.now + Duration::from_secs(300),
    );
    assert_eq!(
        restarted.pairing_lock_left(m.now + Duration::from_secs(300)),
        Some(PAIRING_LOCK)
    );

    assert_eq!(m.paired_by(NEW), None, "locked");
    m.auth(&move_key(NEW, &m.public(), Some(&code), 2));
    assert_eq!((m.sent(), m.pinned_to()), (vec![], Some(CTRL)), "locked");
    let own = c.key(&m.public(), 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    m.auth(&own);
    assert_eq!(m.sent().len(), 1, "its own mesh keeps working");

    m.later(PAIRING_LOCK);
    assert_eq!(m.paired_by(NEW), Some(moving_flags()));
    assert!(!m.engine.record().pairing_locked);
    m.auth(&move_key(NEW, &m.public(), Some(&code), 2));
    assert_eq!(m.pinned_to(), Some(NEW));
}

/// The installer ends a lock at once.
#[test]
fn unlocking_ends_a_pairing_lock() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    for _ in 0..PAIRING_ATTEMPTS {
        m.paired_by(NEW);
        m.auth(&move_key(NEW, &m.public(), None, 1));
    }
    assert_eq!(m.paired_by(NEW), None);
    m.engine.unlock_pairing();
    assert_eq!(m.engine.pairing_lock_left(m.now), None);
    assert!(!m.engine.record().pairing_locked);
    assert_eq!(m.paired_by(NEW), Some(moving_flags()));
}

/// A KEY of its own controller leaves the wrong codes counted, so a rekey
/// gives no fresh guesses.
#[test]
fn its_own_controllers_key_leaves_the_count() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    for _ in 0..4 {
        m.paired_by(NEW);
        m.auth(&move_key(NEW, &m.public(), None, 1));
    }
    let own = c.key(&m.public(), 2, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    m.auth(&own);
    assert_eq!(m.sent().len(), 1, "taken");
    assert_eq!(m.engine.record().pairing_attempts, 4);
    for _ in 4..PAIRING_ATTEMPTS {
        m.paired_by(NEW);
        m.auth(&move_key(NEW, &m.public(), None, 1));
    }
    assert!(m.engine.record().pairing_locked);
}

/// Pinning its first controller clears the wrong codes counted and the lock.
#[test]
fn a_first_pin_clears_the_count() {
    let mut rec = Member::new().engine.record().clone();
    rec.pairing_attempts = PAIRING_ATTEMPTS - 1;
    rec.pairing_locked = true;
    let store = Arc::new(MemStore(Mutex::new(Some(rec.encode()))));
    let mut m = Member::new();
    m.engine = Engine::new(store, ME, counting, m.now);
    assert_eq!(m.engine.record().pairing_attempts, PAIRING_ATTEMPTS - 1);
    m.auth(&auth(CTRL, &msg::pair(ME)));
    m.sent();
    let mut c = Controller::new();
    c.code = m.engine.claim_code_held();
    m.auth(&c.key(&m.public(), 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    assert_eq!(m.pinned_to(), Some(CTRL));
    assert_eq!(m.engine.record().pairing_attempts, 0);
    assert!(!m.engine.record().pairing_locked);
    assert_eq!(m.engine.pairing_lock_left(m.now), None);
}

/// A fifth controller replaces the one heard from longest ago.
#[test]
fn a_fifth_mover_replaces_the_oldest() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    let code = m.code();
    let uids: Vec<_> = (0..5u8)
        .map(|n| DeviceUid::from_array([0x80 + 2 * n; 16]))
        .collect();
    for uid in &uids {
        m.paired_by(*uid);
        m.later(Duration::from_secs(1));
    }
    m.auth(&move_key(uids[0], &m.public(), Some(&code), 1));
    assert_eq!(m.pinned_to(), Some(CTRL), "replaced");
    m.auth(&move_key(uids[1], &m.public(), Some(&code), 1));
    assert_eq!(m.pinned_to(), Some(uids[1]));
}

/// A verified UNREGISTER from its controller releases the keys once the unit
/// follows no mesh controller, within 30 seconds; it keeps its key pair.
#[test]
fn a_verified_unregister_releases_the_keys() {
    let unregister =
        |c: &mut Controller, target| c.signed(&mesh_operation(CTRL, 1, target), &MESH_KEY);
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.learn(&mut c);
    let secret = m.engine.record().secret;

    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), Some(CTRL), "no UNREGISTER");
    let v = m.receive(&unregister(&mut c, OTHER));
    assert_eq!(passed(&v), Some((true, true)));
    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), Some(CTRL), "another unit's");

    let v = m.receive(&unregister(&mut c, ME));
    assert_eq!(passed(&v), Some((true, true)));
    m.later(RELEASE_WITHIN);
    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), Some(CTRL), "too late");

    let _ = m.receive(&unregister(&mut c, ME));
    m.later(RELEASE_WITHIN - Duration::from_secs(1));
    m.engine.take_events();
    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), None);
    let rec = m.engine.record();
    assert!(rec.secret == secret, "the same key pair");
    assert!(rec.current.is_none() && rec.members.is_empty());
    assert_eq!(m.engine.take_events(), vec![AuthEvent::Changed]);
}

/// A plain UNREGISTER, or one from another unit, releases nothing.
#[test]
fn only_its_controllers_verified_unregister_releases() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    assert_eq!(m.receive(&mesh_operation(CTRL, 1, ME)), Verdict::Drop);
    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), Some(CTRL), "plain");

    let mut other = Controller::new();
    m.learn_from(&mut other, OTHER);
    let from_other = other.signed(&mesh_operation(OTHER, 1, ME), &MESH_KEY);
    assert_eq!(passed(&m.receive(&from_other)), Some((true, true)));
    m.engine.left_mesh(m.now);
    assert_eq!(m.pinned_to(), Some(CTRL), "another unit's");
}

/// A pinned unit asks to join with PINNED for two minutes after it dropped a
/// plain REGISTER from outside its mesh, and while its controller is silent.
#[test]
fn a_pinned_join_is_due_after_a_register_or_silence() {
    let pinned_to = |join: Option<Vec<u8>>| match AuthMsg::parse(&join?) {
        Some(AuthMsg::Join {
            flags, other_mesh, ..
        }) => {
            assert_eq!(flags.pinned, other_mesh.is_some());
            Some(other_mesh)
        }
        other => panic!("not a JOIN: {other:?}"),
    };
    let mut fresh = Member::new();
    assert_eq!(pinned_to(fresh.engine.join(fresh.now)), Some(None), "plain");

    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    assert_eq!(pinned_to(m.engine.join(m.now)), None);
    assert_eq!(m.receive(&mesh_operation(NEW, 0, ME)), Verdict::Drop);
    assert_eq!(pinned_to(m.engine.join(m.now)), Some(Some(CTRL)));
    m.later(PINNED_JOIN_AFTER_REGISTER);
    assert_eq!(pinned_to(m.engine.join(m.now)), None);
    m.later(CONTROLLER_SILENT - PINNED_JOIN_AFTER_REGISTER);
    assert_eq!(pinned_to(m.engine.join(m.now)), Some(Some(CTRL)), "silent");

    m.become_key_controller();
    assert_eq!(pinned_to(m.engine.join(m.now)), None);
}

/// A REGISTER of this unit from its own controller under an epoch it does not
/// hold means that controller dropped it: it counts as gone at once, until
/// it is heard again. A plain one, or one of another unit, does not.
#[test]
fn its_own_controller_registering_it_under_another_epoch_is_gone() {
    let pinned = |m: &mut Member| {
        let join = m.engine.join(m.now).map(|j| AuthMsg::parse(&j));
        match join {
            None => false,
            Some(Some(AuthMsg::Join { other_mesh, .. })) => other_mesh == Some(CTRL),
            other => panic!("not a JOIN: {other:?}"),
        }
    };
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.learn_from(&mut c, CTRL);
    let foreign = [0x77; 32];
    m.receive(&mesh_operation(CTRL, 0, ME));
    m.receive(&c.signed(&mesh_operation(CTRL, 0, OTHER), &foreign));
    m.receive(&c.signed(&mesh_operation(NEW, 0, ME), &foreign));
    m.later(PINNED_JOIN_AFTER_REGISTER);
    assert!(!pinned(&mut m));
    assert_eq!(m.paired_by(CTRL), None);

    m.receive(&c.signed(&mesh_operation(CTRL, 0, ME), &foreign));
    assert!(pinned(&mut m));
    m.later(PINNED_JOIN_AFTER_REGISTER);
    assert!(pinned(&mut m), "for as long as it lasts");
    assert_eq!(m.paired_by(CTRL), Some(moving_flags()));

    assert_eq!(
        passed(&m.receive(&c.signed(&ping(CTRL), &MESH_KEY))),
        Some((true, true))
    );
    assert!(!pinned(&mut m), "heard");
    assert_eq!(m.paired_by(CTRL), None);

    // Heard at once, it still asks to join for the two minutes.
    m.receive(&c.signed(&mesh_operation(CTRL, 0, ME), &foreign));
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    assert!(pinned(&mut m));
    assert_eq!(m.paired_by(CTRL), None);
    m.later(PINNED_JOIN_AFTER_REGISTER);
    assert!(!pinned(&mut m));

    // Forgetting the record ends it too: pinned again, the unit has heard
    // nothing of its controller yet, and does not count it as gone.
    m.receive(&c.signed(&mesh_operation(CTRL, 0, ME), &foreign));
    assert!(pinned(&mut m));
    m.engine.forget();
    m.auth(&auth(CTRL, &msg::pair(ME)));
    m.sent();
    c.code = m.engine.claim_code_held();
    let public = m.public();
    m.auth(&c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE));
    m.sent();
    assert_eq!(m.pinned_to(), Some(CTRL));
    assert!(!pinned(&mut m), "pinned anew");
}

/// A unit that pinned nothing answers the PAIR of any controller while it
/// follows no mesh controller.
#[test]
fn a_unit_in_no_mesh_answers_any_pair() {
    let mut m = Member::new();
    let pair = auth(STRANGER, &msg::pair(ME));
    m.auth(&pair);
    assert_eq!(m.sent(), vec![], "it follows CTRL");
    if let Verdict::Pass {
        frame, verified, ..
    } = m.receive(&pair)
    {
        m.engine.on_auth(
            &frame,
            verified,
            DeviceUid::ZERO,
            JoinFrom::Ignored,
            m.now,
            &mut m.out,
        );
    }
    assert!(matches!(
        m.sent()[..],
        [(_, Some(AuthMsg::Pubkey { .. }), STRANGER)]
    ));
}

/// A controller a unit in no mesh answers only because it follows none
/// pairs it with its claim code.
#[test]
fn a_unit_in_no_mesh_takes_a_strangers_key_only_with_its_code() {
    let in_no_mesh = |m: &mut Member, data: &[u8]| {
        if let Verdict::Pass {
            frame, verified, ..
        } = m.receive(data)
        {
            m.engine.on_auth(
                &frame,
                verified,
                DeviceUid::ZERO,
                JoinFrom::Ignored,
                m.now,
                &mut m.out,
            );
        }
    };
    let mut m = Member::new();
    let code = m.code();
    let public = m.public();
    in_no_mesh(&mut m, &auth(STRANGER, &msg::pair(ME)));
    assert_eq!(m.sent().len(), 1, "a PUBKEY");
    in_no_mesh(&mut m, &move_key(STRANGER, &public, None, 1));
    assert_eq!((m.sent(), m.pinned_to()), (vec![], None), "unclaimed");
    in_no_mesh(&mut m, &move_key(STRANGER, &public, Some(&code), 2));
    assert_eq!(m.pinned_to(), Some(STRANGER));
}

// ---- moving by approval ---------------------------------------------------

/// The controller of the keys reports a MOVE_REQUEST for its keyed peer,
/// addressed to it; it ignores one for any other unit, one addressed
/// elsewhere, and every one while it is not the controller of the keys.
#[test]
fn a_move_request_is_reported_to_the_controller_of_the_keys() {
    let request = |to, unit| auth(NEW, &msg::move_request(to, unit, &[0x77; 32]));
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.take_events();
    m.auth(&request(ME, OTHER));
    assert_eq!(
        m.engine.take_events(),
        vec![],
        "not the controller of the keys"
    );

    m.become_key_controller();
    m.engine.take_events();
    m.auth(&request(ME, OTHER));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::MoveRequest {
            from: NEW,
            unit: OTHER,
            public: [0x77; 32],
        }]
    );
    m.auth(&request(ME, STRANGER));
    m.auth(&request(ME, ME));
    m.auth(&request(OTHER, OTHER));
    m.auth(&request(DeviceUid::ZERO, OTHER));
    assert_eq!(m.engine.take_events(), vec![]);
    assert_eq!(m.sent(), vec![], "nothing answers by itself");
}

/// A MOVE_REPLY approving a move counts only when its grant names the
/// sender as the old controller and this client, with its key, as the new
/// one; a rejection is reported as it stands.
#[test]
fn a_move_reply_counts_only_when_its_grant_names_this_client() {
    let mut m = Member::new();
    m.code();
    m.engine.take_events();
    let public = m.public();
    let fields = msg::GrantFields {
        unit: OTHER,
        old_controller: CTRL,
        new_controller: ME,
        new_controller_public: &public,
        seq: 7,
    };
    let g = msg::grant(&fields, 42, &[1; 24], &[2; 32]);
    let reply = |from, g: &msg::Grant| auth(from, &msg::move_reply(ME, true, g));

    m.auth(&reply(CTRL, &g));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::MoveReply {
            from: CTRL,
            unit: OTHER,
            grant: Some(MoveGrant(Box::new(g))),
        }]
    );

    m.auth(&reply(STRANGER, &g));
    let other_public = [0x66; 32];
    for f in [
        msg::GrantFields {
            new_controller: OTHER,
            ..fields
        },
        msg::GrantFields {
            new_controller_public: &other_public,
            ..fields
        },
    ] {
        m.auth(&reply(CTRL, &msg::grant(&f, 42, &[1; 24], &[2; 32])));
    }
    m.auth(&auth(CTRL, &msg::move_reply(OTHER, true, &g)));
    m.auth(&auth(CTRL, &msg::move_reply(DeviceUid::ZERO, true, &g)));
    m.auth(&auth(
        CTRL,
        &msg::move_reply(DeviceUid::ZERO, false, &msg::rejected_grant(OTHER)),
    ));
    assert_eq!(m.engine.take_events(), vec![], "addressed to another");

    m.auth(&auth(
        CTRL,
        &msg::move_reply(ME, false, &msg::rejected_grant(OTHER)),
    ));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::MoveReply {
            from: CTRL,
            unit: OTHER,
            grant: None,
        }]
    );
}

/// This crate's unit has no PAKE responder, so it moves by code only: a
/// MOVE_GRANT changes nothing on it.
#[test]
fn a_unit_ignores_a_move_grant() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.take_events();
    let public = [0x77; 32];
    let fields = msg::GrantFields {
        unit: ME,
        old_controller: CTRL,
        new_controller: NEW,
        new_controller_public: &public,
        seq: 9,
    };
    let g = msg::grant(
        &fields,
        42,
        &[1; 24],
        &m.engine.record().pin.expect("pinned").pair_key,
    );
    m.auth(&auth(NEW, &msg::move_grant(ME, &g)));
    assert_eq!((m.sent(), m.engine.take_events()), (vec![], vec![]));
    assert_eq!(m.pinned_to(), Some(CTRL));
}

// ---- lost keys -----------------------------------------------------------

fn lost_since(m: &Member, peer: DeviceUid) -> Option<(Instant, Instant)> {
    m.engine.keys_lost(peer).map(|l| (l.since, l.last))
}

/// A keyed member that sends plain, a hello included, after a minute without
/// a verified frame is marked; a 0x5A op plain by design never marks it.
#[test]
fn a_keyed_member_sending_plain_is_marked_keys_lost() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Enforced);
    m.become_key_controller();
    m.engine.take_events();

    // The engine's first minute: nothing has verified yet.
    m.later(PRESENCE_AFTER - Duration::from_secs(1));
    m.receive(&hello(OTHER));
    m.receive(&ping(OTHER));
    assert_eq!(lost_since(&m, OTHER), None, "first minute");

    m.later(Duration::from_secs(1));
    for op in (0..=auth_op::CARRY).filter(|op| ![auth_op::RESPONSE, auth_op::KEY_ACK].contains(op))
    {
        m.receive(&auth(OTHER, &[op, 0, 0, 0]));
    }
    assert_eq!(lost_since(&m, OTHER), None, "plain by design");
    m.receive(&ping(STRANGER));
    assert_eq!(m.engine.keys_lost_peers(), vec![], "not keyed");

    m.receive(&hello(OTHER));
    let since = m.now;
    assert_eq!(lost_since(&m, OTHER), Some((since, since)));
    m.later(Duration::from_secs(30));
    m.receive(&ping(OTHER));
    assert_eq!(lost_since(&m, OTHER), Some((since, m.now)));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::KeysLost { peer: OTHER }]
    );
    assert_eq!(
        m.engine
            .keys_lost_peers()
            .iter()
            .map(|(p, _)| *p)
            .collect::<Vec<_>>(),
        vec![OTHER]
    );
}

/// Only the controller of the keys marks a peer.
#[test]
fn a_member_marks_no_peer_keys_lost() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Enforced);
    m.later(PRESENCE_AFTER);
    m.receive(&hello(OTHER));
    m.receive(&ping(OTHER));
    assert_eq!(lost_since(&m, OTHER), None);
}

fn marked(c: &mut Controller) -> Member {
    let mut m = Member::paired(c, AuthMode::Enforced);
    m.become_key_controller();
    m.later(PRESENCE_AFTER);
    m.receive(&hello(OTHER));
    assert!(lost_since(&m, OTHER).is_some());
    m.engine.take_events();
    m
}

#[test]
fn a_verified_frame_clears_keys_lost() {
    let mut c = Controller::new();
    let mut m = marked(&mut c);
    m.learn_from(&mut c, OTHER);
    assert_eq!(lost_since(&m, OTHER), None);
    assert_eq!(
        m.engine.take_events(),
        vec![
            AuthEvent::KeysFound { peer: OTHER },
            AuthEvent::Learnt { peer: OTHER }
        ]
    );
}

/// The mark clears 2 minutes after the last frame that set it.
#[test]
fn keys_lost_clears_two_minutes_after_the_last_plain_frame() {
    let mut c = Controller::new();
    let mut m = marked(&mut c);
    m.later(Duration::from_secs(60));
    m.receive(&ping(OTHER));
    m.later(KEYS_LOST_CLEARS - Duration::from_secs(1));
    m.engine.expire_keys_lost(m.now);
    assert!(lost_since(&m, OTHER).is_some());
    assert_eq!(m.engine.take_events(), vec![]);
    m.later(Duration::from_secs(1));
    m.engine.expire_keys_lost(m.now);
    assert_eq!(lost_since(&m, OTHER), None);
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::KeysFound { peer: OTHER }]
    );
}

/// A peer paired again, under a new public key, or no longer keyed is no
/// longer marked.
#[test]
fn keys_lost_clears_once_the_peer_is_keyed_anew() {
    let mut c = Controller::new();
    for new_public in [Some(*KeyPair::from_secret([0x53; 32]).public()), None] {
        let mut m = marked(&mut c);
        let mut rec = m.engine.record().clone();
        rec.members.retain(|(u, _)| *u != OTHER);
        if let Some(public) = new_public {
            rec.members.push((OTHER, public));
        }
        m.engine.set_record(rec);
        m.engine.take_events();
        m.engine.expire_keys_lost(m.now);
        assert_eq!(lost_since(&m, OTHER), None, "{new_public:?}");
        assert_eq!(
            m.engine.take_events(),
            vec![AuthEvent::KeysFound { peer: OTHER }]
        );
    }
}

fn unkeyed(m: &Member) -> Option<(Instant, Instant)> {
    m.engine.unkeyed().map(|l| (l.since, l.last))
}

/// An unpinned unit that hears its mesh controller sign under keys it does
/// not hold is unkeyed; another sender, or none followed, leaves it as is.
#[test]
fn an_unpinned_unit_is_unkeyed_by_its_mesh_controller() {
    let mut c = Controller::new();
    let mut m = Member::new();
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    assert_eq!(unkeyed(&m), None, "no mesh controller");

    m.engine.set_mesh_controller(CTRL);
    m.receive(&c.signed(&ping(OTHER), &MESH_KEY));
    assert_eq!(unkeyed(&m), None, "not the mesh controller");

    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    let since = m.now;
    m.later(Duration::from_secs(10));
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    assert_eq!(unkeyed(&m), Some((since, m.now)));
    assert_eq!(
        m.engine.take_events(),
        vec![AuthEvent::Unkeyed { controller: CTRL }]
    );

    m.engine.set_mesh_controller(CTRL);
    assert_eq!(m.engine.take_events(), vec![], "the same controller");
    m.engine.set_mesh_controller(OTHER);
    assert_eq!(unkeyed(&m), None, "another mesh controller");
    assert_eq!(m.engine.take_events(), vec![AuthEvent::Keyed]);
}

#[test]
fn unkeyed_ends_two_minutes_after_the_last_such_frame() {
    let mut c = Controller::new();
    let mut m = Member::new();
    m.engine.set_mesh_controller(CTRL);
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    m.later(Duration::from_secs(60));
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    m.engine.take_events();
    m.later(KEYS_LOST_CLEARS - Duration::from_secs(1));
    m.engine.expire_keys_lost(m.now);
    assert!(unkeyed(&m).is_some());
    m.later(Duration::from_secs(1));
    m.engine.expire_keys_lost(m.now);
    assert_eq!(unkeyed(&m), None);
    assert_eq!(m.engine.take_events(), vec![AuthEvent::Keyed]);
}

/// A unit pinned to a controller of the keys is never unkeyed, and pinning
/// one ends it.
#[test]
fn a_pinned_unit_is_not_unkeyed() {
    let mut c = Controller::new();
    let mut m = Member::paired(&mut c, AuthMode::Signing);
    m.engine.set_mesh_controller(CTRL);
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY_2));
    assert_eq!(unkeyed(&m), None);

    let mut m = Member::new();
    m.engine.set_mesh_controller(CTRL);
    m.receive(&c.signed(&ping(CTRL), &MESH_KEY));
    assert!(unkeyed(&m).is_some());
    let pinned = Member::paired(&mut c, AuthMode::Signing);
    m.engine.set_record(pinned.engine.record().clone());
    m.engine.take_events();
    m.engine.expire_keys_lost(m.now);
    assert_eq!(unkeyed(&m), None);
    assert_eq!(m.engine.take_events(), vec![AuthEvent::Keyed]);
}
