// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Frame authentication on a running client ([`Config::auth`](crate::Config::auth)).

use std::time::{Duration, Instant};

use super::{ControlError, Remote, Shared};
use crate::auth::crypto::{content_key, content_key_id, fingerprint, Key, Nonce24};
use crate::auth::engine::Outbound;
use crate::auth::msg;
use crate::auth::store::{Epoch, Pin, Record};
use crate::auth::{
    lock, AuthEvent, AuthMode, CarryFrame, ClaimCode, KeysLost, MeshLogin, MoveGrant, PairFlags,
    PairKey, PairingCode, PasswordSalt, PreviewCipher, PreviewStreamKey, StreamKey,
};
use crate::types::V2ipPrivacyStream;
use crate::wire::{op, Addressee, DeviceUid};

/// A keyed peer: a unit that holds the mesh keys.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthPeer {
    /// Its identifier.
    pub uid: DeviceUid,
    /// Its X25519 public key.
    pub public: [u8; 32],
    /// The first 8 bytes of the SHA-256 of its public key, as 16 hex digits:
    /// what an installer compares against what the unit itself shows.
    pub fingerprint: String,
}

impl AuthPeer {
    fn new(uid: DeviceUid, public: [u8; 32]) -> Self {
        Self {
            uid,
            public,
            fingerprint: fingerprint(&public),
        }
    }
}

/// The mesh key held, current or next, whose content key id is `key_id`.
fn held_key(record: &Record, key_id: [u8; 8]) -> Option<Key> {
    [&record.current, &record.next]
        .into_iter()
        .flatten()
        .map(|epoch| epoch.key)
        .find(|key| content_key_id(key) == key_id)
}

/// Where this client's frame authentication stands.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthStatus {
    /// The mesh's mode, as the last KEY set it.
    pub mode: AuthMode,
    /// The current epoch, 0 while no mesh key is held.
    pub epoch: u32,
    /// The current epoch's key id ([`auth_key_id`](crate::auth_key_id) of
    /// its mesh key), `None` while no mesh key is held.
    pub key_id: Option<u32>,
    /// The epoch held as next, 0 for none.
    pub next_epoch: u32,
    /// This client's own fingerprint, `None` before its first pairing made a
    /// key pair.
    pub fingerprint: Option<String>,
    /// The controller of the keys this client takes key management from,
    /// `None` while nothing is pinned.
    pub controller: Option<AuthPeer>,
    /// Whether this client is the controller of the keys.
    pub key_controller: bool,
    /// Every keyed peer, this client and the controller included.
    pub peers: Vec<AuthPeer>,
    /// How many received frames verified since this client started.
    pub verified_frames: u64,
    /// This client's claim code, while it has a key pair and is not the
    /// controller of the keys ([`Remote::auth_claim_code`]).
    pub claim_code: Option<ClaimCode>,
    /// What is left of the lock on pairing with another controller
    /// ([`Remote::auth_unlock_pairing`]), `None` while pairing is open.
    pub pairing_lock_left: Option<Duration>,
}

/// A unit's request to join the mesh this client controls: what its last JOIN
/// carried.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthJoin {
    /// The unit asking. Anyone can send a JOIN for any uid.
    pub uid: DeviceUid,
    /// How it can be paired.
    pub flags: PairFlags,
    /// Its public key, which the PUBKEY that pairs it must carry.
    pub public: [u8; 32],
    /// The controller whose keys it holds, with [`PairFlags::pinned`]: it is
    /// moving from that controller's mesh.
    pub other_mesh: Option<DeviceUid>,
    /// The fingerprint of `public`.
    pub fingerprint: String,
    /// When its last JOIN arrived.
    pub heard: Instant,
    /// How it derives its login verifier, with [`PairFlags::password`]: what
    /// its latest SALT carried.
    pub salt: Option<PasswordSalt>,
}

impl Shared {
    /// Sends what frame authentication asked for: a 0x5A op to the unit it
    /// names alone when that unit is known, else to every unit; a discover
    /// naming a unit as any other.
    pub(super) fn send_auth_outbox(&self, outbox: Vec<Outbound>) {
        for o in outbox {
            if o.opcode == crate::auth::msg::AUTH_OPCODE {
                let to = self.addressee(o.to).unwrap_or(Addressee::Broadcast);
                let _ = self.send_auth_as(o.from.unwrap_or(self.uid), &to, &o.payload);
            } else {
                let _ = self.send(&Addressee::Broadcast, op::SYS_DISCOVER, &o.payload);
            }
        }
    }

    pub(super) fn send_auth(
        &self,
        to: &Addressee,
        payload: &[u8],
    ) -> Result<usize, crate::SendError> {
        self.send_auth_as(self.uid, to, payload)
    }

    /// Sends a 0x5A op under `uid`: this client's, or a driver's it signs for.
    fn send_auth_as(
        &self,
        uid: DeviceUid,
        to: &Addressee,
        payload: &[u8],
    ) -> Result<usize, crate::SendError> {
        let both = self
            .broadcast_needed
            .load(std::sync::atomic::Ordering::SeqCst);
        let sent = super::lock(&self.tx).send_auth(to, uid, payload, both)?;
        self.tap_sent(&sent);
        Ok(sent.bytes)
    }

    /// Delivers what frame authentication reported.
    pub(super) fn deliver_auth_events(&self) {
        let Some(auth) = &self.auth else {
            return;
        };
        let events = lock(auth).take_events();
        // The mesh keys may have arrived after a unit's report named one.
        if events.contains(&AuthEvent::Changed) {
            self.refresh_previews();
        }
        for event in events {
            self.handler.on_auth(event);
        }
    }

    /// The cipher of a preview the unit encrypts as `stream` says, under
    /// whichever mesh key this client holds that it names.
    pub(super) fn preview_cipher(
        &self,
        stream: &V2ipPrivacyStream,
    ) -> Result<PreviewCipher, ControlError> {
        self.preview_stream_key(stream)
            .map(|key| PreviewCipher::from_stream_key(&key))
    }

    fn preview_stream_key(
        &self,
        stream: &V2ipPrivacyStream,
    ) -> Result<PreviewStreamKey, ControlError> {
        let auth = self.auth.as_ref().ok_or(ControlError::Unsupported(
            "frame authentication is not configured",
        ))?;
        let content_key = held_key(&lock(auth).record().clone(), stream.key_id)
            .map(|key| content_key(&key))
            .ok_or(ControlError::Unsupported(
                "no mesh key held matches the preview's",
            ))?;
        Ok(PreviewStreamKey::derive(&content_key, stream))
    }

    /// The protocol version this client's hello announces.
    pub(super) fn announced_protocol(&self) -> u16 {
        if self.auth.is_some() {
            crate::auth::msg::AUTH_PROTOCOL
        } else {
            crate::wire::PROTOCOL_VERSION
        }
    }
}

impl Remote {
    /// Where frame authentication stands, or `None` when this client does
    /// not run it ([`Config::auth`](crate::Config::auth) unset).
    pub fn auth_status(&self) -> Option<AuthStatus> {
        let auth = self.shared.auth.as_ref()?;
        let e = lock(auth);
        let rec = e.record();
        let controller = rec.pin.map(|p| AuthPeer::new(p.uid, p.public));
        Some(AuthStatus {
            mode: rec.mode,
            epoch: e.epoch(),
            key_id: e.key_id(),
            next_epoch: rec.next.map_or(0, |n| n.number),
            fingerprint: e.public().map(fingerprint),
            key_controller: rec.pin.is_some_and(|p| p.uid == self.shared.uid),
            controller,
            peers: rec
                .members
                .iter()
                .map(|(uid, public)| AuthPeer::new(*uid, *public))
                .collect(),
            verified_frames: e.verified_frames(),
            claim_code: e.claim_code_held(),
            pairing_lock_left: e.pairing_lock_left(Instant::now()),
        })
    }

    /// This client's claim code, which an installer enters on a controller
    /// to pair it, making its key pair now if it has none. A pinned client
    /// keeps it: entered on another mesh's controller, it moves this client
    /// there. `None` on the controller of the keys, which never moves.
    pub fn auth_claim_code(&self) -> Result<Option<ClaimCode>, ControlError> {
        let auth = self.auth_engine()?;
        let code = lock(auth).claim_code();
        self.shared.deliver_auth_events();
        Ok(code)
    }

    /// Sends a JOIN to every unit: this client asks a mesh controller to
    /// pair it. A unit sends one every 30 s unless it is a mesh controller
    /// itself: while it has pinned no controller, and with PINNED, naming its
    /// controller, for two minutes after it dropped a plain REGISTER from
    /// outside its mesh and while its controller has been silent for ten
    /// minutes. An error when none is due.
    pub fn auth_send_join(&self) -> Result<(), ControlError> {
        let auth = self.auth_engine()?;
        let Some(payload) = lock(auth).join(Instant::now()) else {
            return Err(ControlError::InvalidRequest("already paired"));
        };
        self.shared.deliver_auth_events();
        self.shared.send_auth(&Addressee::Broadcast, &payload)?;
        Ok(())
    }

    /// The join requests this client holds as a mesh controller: each heard
    /// within two minutes, not rejected, and from a unit that is neither a
    /// member nor a keyed peer.
    pub fn auth_joins(&self) -> Vec<AuthJoin> {
        let Some(auth) = &self.shared.auth else {
            return Vec::new();
        };
        let state = super::lock(&self.shared.state);
        let e = lock(auth);
        e.joins(Instant::now())
            .into_iter()
            .filter(|(uid, _)| !state.is_member(*uid))
            .map(|(uid, j)| AuthJoin {
                uid,
                flags: j.flags,
                public: j.public,
                other_mesh: j.other_mesh,
                fingerprint: fingerprint(&j.public),
                heard: j.heard,
                salt: e.password_salt(uid),
            })
            .collect()
    }

    /// Rejects `uid`'s join request: its JOINs are ignored for an hour.
    /// Nothing changes on the unit.
    pub fn auth_reject_join(&self, uid: DeviceUid) -> Result<(), ControlError> {
        if lock(self.auth_engine()?).reject_join(uid, Instant::now()) {
            Ok(())
        } else {
            Err(ControlError::InvalidRequest(
                "no join request from that unit",
            ))
        }
    }

    /// Sends SHOW_CODE to `uid`: a unit that has pinned no controller and has
    /// an output shows its claim code there for two minutes, or with
    /// [`PairFlags::otp`] its pairing codes until it pairs, is sent CANCEL, or
    /// hears neither SHOW_CODE nor PAKE for ten minutes.
    pub fn auth_send_show_code(&self, uid: DeviceUid) -> Result<(), ControlError> {
        self.auth_send(&AuthFrame {
            to: uid,
            seq: 0,
            payload: msg::show_code(uid),
        })
    }

    /// Sends CANCEL to `uid`: it stops showing pairing codes.
    pub fn auth_send_cancel(&self, uid: DeviceUid) -> Result<(), ControlError> {
        self.auth_send(&AuthFrame {
            to: uid,
            seq: 0,
            payload: msg::cancel(uid),
        })
    }

    /// Lets the controller of the keys `controller` pair this client, as a
    /// management application: its PAIR is answered while nothing is pinned.
    /// `None` stops that. The mesh controller this client follows
    /// ([`Remote::set_mesh_controller`]) may pair it either way.
    pub fn auth_expect_pairing(&self, controller: Option<DeviceUid>) {
        if let Some(auth) = &self.shared.auth {
            lock(auth).expect_pairing(controller);
        }
    }

    /// Ends a lock on pairing with another controller, which ten wrong codes
    /// set for ten minutes, and clears the wrong codes counted.
    pub fn auth_unlock_pairing(&self) -> Result<(), ControlError> {
        lock(self.auth_engine()?).unlock_pairing();
        self.shared.deliver_auth_events();
        Ok(())
    }

    /// Deletes this client's key pair, mesh keys, pin and member list. It
    /// signs nothing afterwards, and pairs again as a new unit.
    pub fn auth_forget(&self) {
        if let Some(auth) = &self.shared.auth {
            lock(auth).forget();
        }
        self.shared.deliver_auth_events();
    }

    /// When `peer` last sent a frame that verified, `None` when none has since
    /// this client started.
    pub fn auth_last_verified(&self, peer: DeviceUid) -> Option<Instant> {
        self.shared
            .auth
            .as_ref()
            .and_then(|auth| lock(auth).last_verified(peer))
    }

    /// When the pinned controller of the keys was last heard as succession
    /// counts it: a frame that verified, or in mode off any frame. `None`
    /// when it has not been since this client started; a successor then
    /// counts its silence from the start.
    pub fn auth_controller_heard(&self) -> Option<Instant> {
        self.shared
            .auth
            .as_ref()
            .and_then(|auth| lock(auth).controller_heard())
    }

    /// Signs, or stops signing, the frames this client relays for the driver
    /// `uid`, which authenticated to it: the mesh then takes them as signed
    /// by this client's session under the driver's uid. While signing for
    /// it, this client also answers a CHALLENGE addressed to it.
    pub fn auth_sign_for(&self, uid: DeviceUid, on: bool) {
        if let Some(auth) = &self.shared.auth {
            lock(auth).sign_for(uid, on);
        }
    }

    /// [`Remote::send_raw`] for a frame from a driver this client signs for
    /// ([`Remote::auth_sign_for`]): it goes out as the mode says, signed with
    /// this client's session and counter, a hello with its plain copy. A
    /// frame from any other sender is refused with
    /// [`SendError::InvalidFrame`](crate::SendError::InvalidFrame); one too
    /// long to sign with
    /// [`SendError::PayloadTooLong`](crate::SendError::PayloadTooLong).
    pub fn auth_send_raw(
        &self,
        frame: &[u8],
        to: crate::raw::RawEndpoints,
    ) -> Result<usize, crate::SendError> {
        use crate::wire::Endpoints;
        let header =
            crate::raw::FrameHeader::parse_accepted(frame).ok_or(crate::SendError::InvalidFrame)?;
        let signs = self
            .shared
            .auth
            .as_ref()
            .is_some_and(|auth| lock(auth).signs_for(header.sender));
        if !signs || header.sender == self.shared.uid || self.shared.through_proxy {
            return Err(crate::SendError::InvalidFrame);
        }
        let endpoints = match to {
            crate::raw::RawEndpoints::Both => Endpoints::Both,
            crate::raw::RawEndpoints::Group => Endpoints::Multicast,
        };
        let sent = super::lock(&self.shared.tx).send_raw_signed(frame, endpoints)?;
        Ok(sent.bytes)
    }

    /// The plain frames a keyed peer sent while it had sent no verified frame
    /// for a minute, this hour and the hour before: a peer that keeps sending
    /// plain has lost its key.
    pub fn auth_plain_frames(&self, peer: DeviceUid) -> (u32, u32) {
        self.shared
            .auth
            .as_ref()
            .map_or((0, 0), |auth| lock(auth).plain_frames(peer, Instant::now()))
    }

    /// Since when `peer`, a keyed peer of this controller of the keys, has
    /// lost its keys, `None` when it is not marked.
    ///
    /// A keyed peer is marked by a plain frame, a hello included, sent after
    /// a minute without a verified frame of it; a 0x5A op that goes unsigned
    /// by design does not mark it. Nothing of any peer has verified in this
    /// client's first minute, so none is marked before. The mark clears when
    /// a frame of it verifies, after 2 minutes without a frame that marks
    /// it, and once it is no longer keyed or is keyed under another public
    /// key. Whether it is still a member of the mesh is the caller's to
    /// check: the member list of the mesh is kept outside this client.
    /// [`AuthEvent::KeysLost`](crate::AuthEvent::KeysLost) and
    /// [`AuthEvent::KeysFound`](crate::AuthEvent::KeysFound) report each
    /// change.
    pub fn auth_keys_lost(&self, peer: DeviceUid) -> Option<KeysLost> {
        lock(self.shared.auth.as_ref()?).keys_lost(peer)
    }

    /// Every keyed peer marked as having lost its keys
    /// ([`Remote::auth_keys_lost`]), ordered by uid.
    pub fn auth_keys_lost_peers(&self) -> Vec<(DeviceUid, KeysLost)> {
        self.shared
            .auth
            .as_ref()
            .map_or_else(Vec::new, |auth| lock(auth).keys_lost_peers())
    }

    /// Since when this client is unkeyed, `None` when it is not: pinned to
    /// no controller of the keys, it hears its mesh controller
    /// ([`Remote::set_mesh_controller`]) sign under keys it does not hold.
    /// That controller refuses what this client sends.
    ///
    /// It ends once this client pins a controller of the keys, follows
    /// another mesh controller or none, or hears no such frame for 2 minutes.
    /// [`AuthEvent::Unkeyed`](crate::AuthEvent::Unkeyed) and
    /// [`AuthEvent::Keyed`](crate::AuthEvent::Keyed) report each change.
    pub fn auth_unkeyed(&self) -> Option<KeysLost> {
        lock(self.shared.auth.as_ref()?).unkeyed()
    }
}

/// A key-management frame built for one unit, kept to be sent again byte for
/// byte until that unit acks it ([`Remote::auth_send`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthFrame {
    /// The unit it is for.
    pub to: DeviceUid,
    /// The seq it carries, which the unit's KEY_ACK names.
    pub seq: u32,
    /// The 0x5A payload.
    pub payload: Vec<u8>,
}

/// One CARRY page, opened
/// ([`Remote::auth_open_carry`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CarryPage {
    /// Its number, from 0.
    pub page: u8,
    /// The pages of the batch.
    pub pages: u8,
    /// Its seq, which the KEY_ACK for it names: `page + 1`.
    pub seq: u32,
    /// Its share of the units the controller brings along, with their
    /// public keys.
    pub entries: Vec<(DeviceUid, [u8; 32])>,
}

/// When an unacked key-management frame goes again: every 2 s four times,
/// then once a minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthResend {
    sent: Instant,
    times: u32,
}

impl AuthResend {
    const FAST: std::time::Duration = std::time::Duration::from_secs(2);
    const FAST_TIMES: u32 = 4;
    const SLOW: std::time::Duration = std::time::Duration::from_secs(60);

    /// A frame first sent at `now`.
    pub fn new(now: Instant) -> Self {
        Self {
            sent: now,
            times: 0,
        }
    }

    /// Whether the frame is due again at `now`; counts the resend if so.
    pub fn due(&mut self, now: Instant) -> bool {
        let wait = if self.times < Self::FAST_TIMES {
            Self::FAST
        } else {
            Self::SLOW
        };
        if now.saturating_duration_since(self.sent) < wait {
            return false;
        }
        self.sent = now;
        self.times += 1;
        true
    }
}

/// What the controller of the keys holds itself.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyControllerState {
    /// The current epoch and its mesh key.
    pub current: (u32, [u8; 32]),
    /// An epoch held as next during a routine rekey, and its key.
    pub next: Option<(u32, [u8; 32])>,
    /// The mesh's mode.
    pub mode: AuthMode,
    /// Every keyed peer, the controller included.
    pub members: Vec<(DeviceUid, [u8; 32])>,
}

impl KeyControllerState {
    /// The state of a controller at epoch `current` in `mode`, with `members`.
    pub fn new(
        current: (u32, [u8; 32]),
        mode: AuthMode,
        members: Vec<(DeviceUid, [u8; 32])>,
    ) -> Self {
        Self {
            current,
            next: None,
            mode,
            members,
        }
    }
}

impl Remote {
    pub(super) fn auth_engine(&self) -> Result<&crate::auth::Shared, ControlError> {
        self.shared.auth.as_ref().ok_or(ControlError::Unsupported(
            "frame authentication is not configured",
        ))
    }

    /// This client's X25519 public key, making its key pair now if it has
    /// none.
    pub fn auth_public_key(&self) -> Result<[u8; 32], ControlError> {
        let auth = self.auth_engine()?;
        let public = *lock(auth).key_pair().public();
        self.shared.deliver_auth_events();
        Ok(public)
    }

    /// Makes this client the controller of the keys, holding `state`: it pins
    /// itself and signs with `state.current`, as the mode says. The seqs it
    /// took as a member are kept.
    pub fn auth_set_key_controller(&self, state: &KeyControllerState) -> Result<(), ControlError> {
        let auth = self.auth_engine()?;
        {
            let mut e = lock(auth);
            let keys = e.key_pair();
            let mut rec = e.record().clone();
            rec.pin = Some(Pin {
                uid: self.shared.uid,
                public: *keys.public(),
                pair_key: [0; 32],
            });
            rec.current = Some(Epoch {
                number: state.current.0,
                key: state.current.1,
            });
            rec.next = state.next.map(|(number, key)| Epoch { number, key });
            rec.mode = state.mode;
            rec.members.clone_from(&state.members);
            e.set_record(rec);
        }
        self.shared.deliver_auth_events();
        Ok(())
    }

    /// Pins `controller` as the controller of the keys, under the pair key
    /// with its public key: a controller that handed the keys over goes on as
    /// a member of the new one. The epoch keys, mode, member list and seqs
    /// stay as they are, so this client keeps signing and takes the new
    /// controller's KEY and MEMBERS from the next seq on.
    pub fn auth_pin_to(
        &self,
        controller: DeviceUid,
        controller_public: &[u8; 32],
    ) -> Result<(), ControlError> {
        let auth = self.auth_engine()?;
        let pinned = lock(auth).pin_to(controller, controller_public, Instant::now());
        self.shared.deliver_auth_events();
        if pinned {
            Ok(())
        } else {
            Err(ControlError::InvalidRequest(
                "a low-order public key refuses pairing",
            ))
        }
    }

    /// The seq a successor continues at: 65536 above the newest KEY-kind or
    /// MEMBERS seq this client took, which is above every seq the controller
    /// it succeeds gave any peer.
    pub fn auth_succession_seq(&self) -> Result<u32, ControlError> {
        let auth = self.auth_engine()?;
        let e = lock(auth);
        let rec = e.record();
        Ok(rec
            .last_key_seq
            .max(rec.last_members_seq)
            .wrapping_add(65536))
    }

    /// The pair key with `member`: `claimed` as stored, else the unclaimed
    /// key derived now.
    fn pair_key_with(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        claimed: Option<&PairKey>,
    ) -> Result<Key, ControlError> {
        if let Some(claimed) = claimed {
            return Ok(*claimed.as_bytes());
        }
        self.derive_pair_key(member, member_public, None)
    }

    fn derive_pair_key(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        code: Option<&ClaimCode>,
    ) -> Result<Key, ControlError> {
        let auth = self.auth_engine()?;
        let keys = lock(auth).key_pair();
        keys.pair_key(self.shared.uid, keys.public(), member, member_public, code)
            .ok_or(ControlError::InvalidRequest(
                "a low-order public key refuses pairing",
            ))
    }

    /// The claimed pair key with `member`, for the claim code the installer
    /// entered ([`Pairing::Claimed`](crate::Pairing::Claimed)). Derive it once
    /// at pairing and store it: every KEY, MEMBERS and HANDOVER to that peer
    /// takes it, and the code is not needed again.
    pub fn auth_claimed_pair_key(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        code: &ClaimCode,
    ) -> Result<PairKey, ControlError> {
        self.derive_pair_key(member, member_public, Some(code))
            .map(PairKey::from_bytes)
    }

    /// The login to `unit`'s HTTP API under the pair key with it: the claimed
    /// pair key stored for it, or, with `claimed` unset, the unclaimed one
    /// derived from the two public keys, as KEY takes them.
    ///
    /// The unit trusts the controller of its keys this way; the returned
    /// [`MeshLogin`] proves the pair key and checks the unit's answer
    /// without handing the key out. Refused for a low-order public key.
    pub fn auth_mesh_login(
        &self,
        unit: DeviceUid,
        unit_public: &[u8; 32],
        claimed: Option<&PairKey>,
    ) -> Result<MeshLogin, ControlError> {
        let pair_key = self.pair_key_with(unit, unit_public, claimed)?;
        Ok(MeshLogin::new(&pair_key))
    }

    /// The cipher that decrypts `unit`'s live preview, under whichever mesh
    /// key this client holds that the unit's report names.
    ///
    /// The unit names its key by the content key id of the mesh key it
    /// encrypts under, so during a rekey either the current or the next
    /// epoch may match. Refused until the unit has reported its preview, for
    /// a preview sent in the clear, and when no held mesh key matches.
    pub fn auth_preview_cipher(&self, unit: DeviceUid) -> Result<PreviewCipher, ControlError> {
        self.auth_preview_stream_key(unit)
            .map(|key| PreviewCipher::from_stream_key(&key))
    }

    /// `unit`'s preview stream key, with the report it was derived from: what
    /// [`Remote::auth_preview_cipher`] decrypts under, for a controller to
    /// hand a driver behind its proxy without handing out the mesh key.
    /// Chosen and refused as [`Remote::auth_preview_cipher`] is.
    pub fn auth_preview_stream_key(
        &self,
        unit: DeviceUid,
    ) -> Result<PreviewStreamKey, ControlError> {
        let stream = self
            .v2ip_preview_privacy(unit)
            .ok_or(ControlError::NotReported("the unit's preview encryption"))?;
        if !stream.on {
            return Err(ControlError::Unsupported(
                "the unit sends its preview in the clear",
            ));
        }
        self.shared.preview_stream_key(&stream)
    }

    /// The key of `stream`, one of those [`Remote::v2ip_privacy`] reports,
    /// under whichever mesh key this client holds that the stream names:
    /// during a rekey either the current or the next epoch may match.
    ///
    /// Refused as [`ControlError::Unsupported`] without frame authentication
    /// and for a stream sent in the clear, and as
    /// [`ControlError::NotReported`] when no held mesh key matches: this
    /// client is not paired, or has yet to take the key of a rekey.
    pub fn auth_stream_key(&self, stream: &V2ipPrivacyStream) -> Result<StreamKey, ControlError> {
        let auth = self.auth_engine()?;
        if !stream.on {
            return Err(ControlError::Unsupported("the stream is sent in the clear"));
        }
        let key = held_key(&lock(auth).record().clone(), stream.key_id)
            .ok_or(ControlError::NotReported("the mesh key the stream names"))?;
        Ok(StreamKey::derive(
            &key,
            &stream.key_generator,
            stream.key_version,
        ))
    }

    /// The key to encrypt streams of this client's own under, for a key
    /// generator and version the caller picks, with the key id to report
    /// beside them ([`Remote::announce_v2ip_privacy`]).
    ///
    /// It comes from the current epoch, which every member encrypts under
    /// until the controller activates the next. A mesh key change raises
    /// [`AuthEvent::Changed`], as other changes do: ask again then, and when
    /// [`StreamKey::key_id`] differs, step the key version, encrypt under
    /// the key for that version and report it.
    ///
    /// Pick a random key generator at each start and use it for every
    /// stream, each with an IV of its own: two streams with the same key, IV
    /// and counter give their contents away.
    ///
    /// Refused as [`ControlError::Unsupported`] without frame authentication,
    /// and as [`ControlError::NotReported`] while no mesh key is held.
    pub fn auth_own_stream_key(
        &self,
        key_generator: &[u8; 16],
        key_version: u32,
    ) -> Result<StreamKey, ControlError> {
        let current = lock(self.auth_engine()?).record().current;
        let epoch = current.ok_or(ControlError::NotReported("a mesh key"))?;
        Ok(StreamKey::derive(&epoch.key, key_generator, key_version))
    }

    fn nonce() -> Nonce24 {
        let mut n = [0u8; 24];
        crate::auth::engine::os_random(&mut n);
        n
    }

    /// Asks `member` for its public key (PAIR). A unit that pinned nothing
    /// answers the mesh controller it follows, the controller it was told to
    /// pair with, or any controller while it follows none. A unit pinned to
    /// another controller answers with [`PairFlags::pinned`], and then takes
    /// a KEY under its claimed pair key only. The answer arrives as
    /// [`AuthEvent::Pubkey`](crate::AuthEvent::Pubkey).
    pub fn auth_send_pair(&self, member: DeviceUid) -> Result<(), ControlError> {
        self.auth_send(&AuthFrame {
            to: member,
            seq: 0,
            payload: msg::pair(member),
        })
    }

    /// Starts pairing `member` by the pairing code the installer read off its
    /// output: a CPace run, whose PAKE this returns. `member_public` is the
    /// key its PUBKEY or JOIN carried, with [`PairFlags::otp`]; a reply from
    /// any other key is ignored. Send the PAKE with [`Remote::auth_send`],
    /// and again as [`AuthResend`] says, four times at most: the unit answers
    /// every copy alike. The answer arrives as
    /// [`AuthEvent::PakeAgreed`](crate::AuthEvent::PakeAgreed), whose key
    /// every builder then takes as `claimed`, or as
    /// [`AuthEvent::WrongCode`](crate::AuthEvent::WrongCode). Building another
    /// PAKE for `member` starts a new run and ends this one; a run unanswered
    /// for a minute ends by itself.
    pub fn auth_build_pake(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        code: &PairingCode,
    ) -> Result<AuthFrame, ControlError> {
        let auth = self.auth_engine()?;
        let payload = lock(auth).start_pake(member, member_public, code, Instant::now());
        self.shared.deliver_auth_events();
        Ok(AuthFrame {
            to: member,
            seq: 0,
            payload: payload.ok_or(ControlError::InvalidRequest(
                "a low-order public key refuses pairing",
            ))?,
        })
    }

    /// Starts pairing `member` by its login password, as
    /// [`Remote::auth_build_pake`] does by a pairing code. Send it only to a
    /// unit whose latest PUBKEY or JOIN carried [`PairFlags::password`].
    /// `verifier` is its login verifier, derived from the password the
    /// installer typed with `salt`, the unit's
    /// ([`AuthEvent::PasswordSalt`](crate::AuthEvent::PasswordSalt),
    /// [`Remote::auth_password_salt`]). The answer arrives as
    /// [`AuthEvent::PakeAgreed`](crate::AuthEvent::PakeAgreed) or
    /// [`AuthEvent::WrongCode`](crate::AuthEvent::WrongCode).
    pub fn auth_build_pake_password(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        verifier: &[u8; 32],
        salt: &PasswordSalt,
    ) -> Result<AuthFrame, ControlError> {
        let auth = self.auth_engine()?;
        let payload =
            lock(auth).start_pake_password(member, member_public, verifier, salt, Instant::now());
        self.shared.deliver_auth_events();
        Ok(AuthFrame {
            to: member,
            seq: 0,
            payload: payload.ok_or(ControlError::InvalidRequest(
                "a low-order public key refuses pairing",
            ))?,
        })
    }

    /// The latest salt and iteration count `peer` sent
    /// ([`AuthEvent::PasswordSalt`](crate::AuthEvent::PasswordSalt)).
    pub fn auth_password_salt(&self, peer: DeviceUid) -> Option<PasswordSalt> {
        let auth = self.shared.auth.as_ref()?;
        let salt = lock(auth).password_salt(peer);
        salt
    }

    /// Builds a KEY for `member`, locked under the pair key with it: `claimed`
    /// when the unit was paired with its claim code
    /// ([`Remote::auth_claimed_pair_key`]) or a pairing code
    /// ([`Remote::auth_build_pake`]), else the unclaimed key. The KEY that
    /// pairs a unit must carry `activate`: a unit holding no current key
    /// cannot sign its ack.
    #[allow(clippy::too_many_arguments)]
    pub fn auth_build_key(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        claimed: Option<&PairKey>,
        epoch: u32,
        mesh_key: &[u8; 32],
        mode: AuthMode,
        activate: bool,
        seq: u32,
    ) -> Result<AuthFrame, ControlError> {
        let pair_key = self.pair_key_with(member, member_public, claimed)?;
        let public = self.auth_public_key()?;
        let fields = msg::KeyFields {
            target: member,
            controller_public: &public,
            epoch,
            seq,
            mode: mode.to_wire(),
            flags: if activate { msg::KEY_FLAG_ACTIVATE } else { 0 },
            mesh_key,
        };
        Ok(AuthFrame {
            to: member,
            seq,
            payload: msg::key(self.shared.uid, &fields, &Self::nonce(), &pair_key),
        })
    }

    /// Builds the MEMBERS pages of `list` for `member`, the first carrying
    /// `first_seq` and each next one the seq after, under the pair key as
    /// [`Remote::auth_build_key`] takes `claimed`. The unit acks the batch once
    /// with the last page's seq.
    pub fn auth_build_members(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        claimed: Option<&PairKey>,
        first_seq: u32,
        list: &[(DeviceUid, [u8; 32])],
    ) -> Result<Vec<AuthFrame>, ControlError> {
        let pair_key = self.pair_key_with(member, member_public, claimed)?;
        let chunks: Vec<_> = list.chunks(msg::MEMBERS_PER_PAGE).collect();
        let pages = u8::try_from(chunks.len().max(1))
            .map_err(|_| ControlError::InvalidRequest("more members than 255 pages carry"))?;
        let chunks = if chunks.is_empty() {
            vec![&list[..0]]
        } else {
            chunks
        };
        Ok(chunks
            .into_iter()
            .enumerate()
            .map(|(page, entries)| {
                let seq = first_seq.wrapping_add(page as u32);
                AuthFrame {
                    to: member,
                    seq,
                    payload: msg::members(
                        self.shared.uid,
                        member,
                        page as u8,
                        pages,
                        seq,
                        entries,
                        &Self::nonce(),
                        &pair_key,
                    ),
                }
            })
            .collect())
    }

    /// Builds a HANDOVER for `member`, naming `controller` and its public key
    /// as the new controller of the keys, under the pair key as
    /// [`Remote::auth_build_key`] takes `claimed`. The member pairs with the new
    /// controller under the unclaimed key: this client vouches for it.
    pub fn auth_build_handover(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        claimed: Option<&PairKey>,
        controller: DeviceUid,
        controller_public: &[u8; 32],
        seq: u32,
    ) -> Result<AuthFrame, ControlError> {
        let pair_key = self.pair_key_with(member, member_public, claimed)?;
        Ok(AuthFrame {
            to: member,
            seq,
            payload: msg::handover(
                self.shared.uid,
                member,
                controller,
                controller_public,
                seq,
                &Self::nonce(),
                &pair_key,
            ),
        })
    }

    /// Builds a SUCCESSION for `member`: this client takes the keys of a
    /// controller gone silent. `seq` is [`Remote::auth_succession_seq`] or
    /// above. It is locked under the unclaimed pair key: the member list
    /// vouches for both public keys.
    pub fn auth_build_succession(
        &self,
        member: DeviceUid,
        member_public: &[u8; 32],
        seq: u32,
    ) -> Result<AuthFrame, ControlError> {
        let pair_key = self.pair_key_with(member, member_public, None)?;
        let public = self.auth_public_key()?;
        Ok(AuthFrame {
            to: member,
            seq,
            payload: msg::succession(
                self.shared.uid,
                member,
                &public,
                seq,
                &Self::nonce(),
                &pair_key,
            ),
        })
    }

    /// Builds a MOVE_REQUEST to `old_controller`, the controller of the keys
    /// `unit` holds (the `other_mesh` of its JOIN): this client asks it to let
    /// the unit move here. Send it every 30 s for as long as the move is
    /// open, at most ten minutes while unanswered; the answer arrives as
    /// [`AuthEvent::MoveReply`](crate::AuthEvent::MoveReply), and every
    /// approved one carries the newest grant.
    pub fn auth_build_move_request(
        &self,
        old_controller: DeviceUid,
        unit: DeviceUid,
    ) -> Result<AuthFrame, ControlError> {
        let public = self.auth_public_key()?;
        Ok(AuthFrame {
            to: old_controller,
            seq: 0,
            payload: msg::move_request(old_controller, unit, &public),
        })
    }

    /// Builds the MOVE_GRANT that passes `grant` on to its unit. In an
    /// approved move this client sends no PAIR: it pairs the unit by
    /// [`Remote::auth_build_pake`] with the code the installer read off the
    /// old controller and the public key of the unit's JOIN, and sends this
    /// right before every PAKE.
    pub fn auth_build_move_grant(&self, grant: &MoveGrant) -> Result<AuthFrame, ControlError> {
        self.auth_engine()?;
        let unit = grant.unit();
        Ok(AuthFrame {
            to: unit,
            seq: 0,
            payload: msg::move_grant(unit, &grant.0),
        })
    }

    /// A code for approving a move, drawn uniformly from 000000 to 999999 by
    /// the OS entropy source. Show it to the installer on this controller
    /// alone, and keep it for every grant of that move
    /// ([`Remote::auth_build_move_approval`]).
    pub fn auth_new_move_code(&self) -> PairingCode {
        PairingCode::random()
    }

    /// Builds the MOVE_REPLY that approves `requester`'s request to move
    /// `unit`, a keyed peer of this controller of the keys, to it. The grant
    /// names `requester` and `requester_public`, the key the installer
    /// approved by its fingerprint, and carries `code` locked under the pair
    /// key the unit holds with this controller: `claimed` as for
    /// [`Remote::auth_build_key`], which for a unit paired by a code is the
    /// key [`AuthEvent::PakeAgreed`](crate::AuthEvent::PakeAgreed) gave. A
    /// grant under any other key is one the unit drops.
    ///
    /// `seq` comes from the key-management counter, as a KEY's does, and is
    /// never also a KEY's: the unit takes key management only above it
    /// afterwards. Every build draws a new nonce, so answer the requester's
    /// repeated MOVE_REQUESTs by sending the frame already built, byte for
    /// byte. Build it again, with a new seq and the same code, only after
    /// sending the unit a KEY, HANDOVER or SUCCESSION above `seq`.
    #[allow(clippy::too_many_arguments)]
    pub fn auth_build_move_approval(
        &self,
        unit: DeviceUid,
        unit_public: &[u8; 32],
        claimed: Option<&PairKey>,
        requester: DeviceUid,
        requester_public: &[u8; 32],
        seq: u32,
        code: &PairingCode,
    ) -> Result<AuthFrame, ControlError> {
        let pair_key = self.pair_key_with(unit, unit_public, claimed)?;
        let fields = msg::GrantFields {
            unit,
            old_controller: self.shared.uid,
            new_controller: requester,
            new_controller_public: requester_public,
            seq,
        };
        let grant = msg::grant(&fields, code.number(), &Self::nonce(), &pair_key);
        Ok(AuthFrame {
            to: requester,
            seq,
            payload: msg::move_reply(requester, true, &grant),
        })
    }

    /// Builds the MOVE_REPLY that rejects `requester`'s request to move
    /// `unit`.
    pub fn auth_build_move_rejection(
        &self,
        requester: DeviceUid,
        unit: DeviceUid,
    ) -> Result<AuthFrame, ControlError> {
        self.auth_engine()?;
        Ok(AuthFrame {
            to: requester,
            seq: 0,
            payload: msg::move_reply(requester, false, &msg::rejected_grant(unit)),
        })
    }

    /// Opens a CARRY page ([`AuthEvent::Carry`](crate::AuthEvent::Carry))
    /// under the pair key with its sender, whose public key is
    /// `from_public`, as [`Remote::auth_build_key`] takes `claimed`: the key
    /// its KEY went under.
    pub fn auth_open_carry(
        &self,
        frame: &CarryFrame,
        from_public: &[u8; 32],
        claimed: Option<&PairKey>,
    ) -> Result<CarryPage, ControlError> {
        let pair_key = self.pair_key_with(frame.sender(), from_public, claimed)?;
        let entries =
            frame
                .page
                .unlock(&frame.header, &pair_key)
                .ok_or(ControlError::InvalidRequest(
                    "the CARRY does not open under this pair key",
                ))?;
        Ok(CarryPage {
            page: frame.page.page,
            pages: frame.page.pages,
            seq: frame.page.seq,
            entries,
        })
    }

    /// Builds the KEY_ACK of `seq` for `to`, naming this client's current
    /// epoch: the answer to a CARRY page, sent for every copy.
    pub fn auth_build_key_ack(&self, to: DeviceUid, seq: u32) -> Result<AuthFrame, ControlError> {
        let epoch = lock(self.auth_engine()?).epoch();
        Ok(AuthFrame {
            to,
            seq,
            payload: msg::key_ack(to, epoch, seq),
        })
    }

    /// Sends a key-management frame: to its unit alone when that unit is
    /// known, else to every unit. Sending the same [`AuthFrame`] again is a
    /// resend: same seq, same nonce.
    pub fn auth_send(&self, frame: &AuthFrame) -> Result<(), ControlError> {
        self.auth_engine()?;
        let to = self
            .shared
            .addressee(frame.to)
            .unwrap_or(Addressee::Broadcast);
        self.shared.send_auth(&to, &frame.payload)?;
        Ok(())
    }
}
