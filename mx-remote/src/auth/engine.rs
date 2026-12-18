// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Frame authentication as one unit runs it: what it takes, what it signs,
//! and the member side of key management.
//!
//! Time and randomness come in from the caller, so every rule here runs in a
//! test without a socket or a clock.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::claim::{ClaimCode, PairFlags, PairKey, PairingCode, PasswordSalt};
use super::cpace;
use super::crypto::{ct_eq, pake_tag, EpochKeys, KeyPair, Public};
use super::frame::{sign, Signed, STAMP_MASK};
use super::msg::{
    self, auth_op, AuthMsg, ChallengeNonce, PakeTag, Sid, AUTH_OPCODE, CARRY_PAGES_MAX,
    MEMBERS_PER_PAGE,
};
use super::replay::{Precheck, Replay, ResponseLimit, Unknown};
use super::store::{AuthMode, AuthStore, Epoch, Pin, Record};
use crate::wire::{DeviceUid, HEADER_LEN, MAGIC};

const OP_HELLO: u16 = 0x00;
const OP_DISCOVER: u16 = 0x01;
const OP_MESH_OPERATION: u16 = 0x3B;

/// How long a keyed member may go without a verified frame before its plain
/// hello is taken again, for presence only.
pub(crate) const PRESENCE_AFTER: Duration = Duration::from_secs(60);

/// How long the pinned controller must be silent before a member takes a
/// SUCCESSION.
pub(crate) const SUCCESSION_AFTER: Duration = Duration::from_secs(600);

/// How long a lost-keys mark or the unkeyed state outlives the last frame
/// that showed it.
pub(crate) const KEYS_LOST_CLEARS: Duration = Duration::from_secs(120);

/// How often a keyed peer heard on a dropped key id is reported.
const STALE_EPOCH_EVERY: Duration = Duration::from_secs(60);

const HOUR: Duration = Duration::from_secs(3600);

/// The join requests a mesh controller holds.
pub(crate) const JOINS_MAX: usize = 16;

/// The units whose [`PasswordSalt`] a mesh controller holds.
pub(crate) const SALTS_MAX: usize = 32;

/// How long a join request is listed after its last JOIN.
pub(crate) const JOIN_LISTED: Duration = Duration::from_secs(120);

/// How long a rejected unit's join requests are ignored.
pub(crate) const JOIN_REJECTED: Duration = HOUR;

/// The CPace runs a controller holds at once.
pub(crate) const PAKE_RUNS_MAX: usize = 16;

/// How long a CPace run waits for its PAKE_REPLY.
pub(crate) const PAKE_RUN_LIFE: Duration = Duration::from_secs(60);

/// The controllers a pinned unit may be moving to at once.
pub(crate) const MOVE_SLOTS: usize = 4;

/// How long a pinned unit takes a controller's KEY after its last PAIR.
pub(crate) const MOVE_LIFE: Duration = Duration::from_secs(600);

/// The wrong codes that lock pairing with another controller.
pub(crate) const PAIRING_ATTEMPTS: u8 = 10;

/// How long pairing with another controller stays locked.
pub(crate) const PAIRING_LOCK: Duration = Duration::from_secs(600);

/// How long after a verified UNREGISTER this unit drops its keys once it
/// follows no mesh controller.
pub(crate) const RELEASE_WITHIN: Duration = Duration::from_secs(30);

/// How long the pinned controller must be silent before it counts as gone:
/// this unit then asks to join with PINNED, and takes that controller's PAIR
/// as of one it moves to.
pub(crate) const CONTROLLER_SILENT: Duration = Duration::from_secs(600);

/// How long a unit asks to join with PINNED after it dropped a REGISTER of
/// itself: a plain one from outside its mesh, or one of its own controller
/// under an epoch it does not hold.
pub(crate) const PINNED_JOIN_AFTER_REGISTER: Duration = Duration::from_secs(120);

/// The shortest 0x3B payload that is a mesh operation.
const MESH_OPERATION_LEN: usize = 40;
const MESH_REGISTER: u8 = 0;
const MESH_UNREGISTER: u8 = 1;
const MESH_REPLACE: u8 = 2;
const MESH_PROMOTE: u8 = 5;

/// Something frame authentication tells the application.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AuthEvent {
    /// The pinned controller, the epoch keys, the mode or the member list
    /// changed.
    Changed,
    /// A verified KEY_ACK addressed to this client.
    KeyAck {
        /// The peer that acked.
        from: DeviceUid,
        /// The epoch it names.
        epoch: u32,
        /// The seq of the KEY, HANDOVER or SUCCESSION it answers, or the last
        /// page's seq of a MEMBERS batch.
        seq: u32,
    },
    /// A PUBKEY addressed to this client, in answer to its PAIR.
    /// [`PairFlags::pairing`] says how to pair the unit.
    Pubkey {
        /// The unit pairing.
        from: DeviceUid,
        /// How it can be paired.
        flags: PairFlags,
        /// Its public key.
        public: [u8; 32],
    },
    /// A PUBKEY addressed to this client carried another public key than the
    /// unit's last JOIN: the pairing fails, as someone else answered for the
    /// unit or it was reset since.
    PubkeyNotJoined {
        /// The unit pairing.
        from: DeviceUid,
    },
    /// A unit asked this mesh controller to join it, or asked again with
    /// other flags or another public key. A JOIN carries no authority: anyone
    /// can send one for any uid.
    Join {
        /// The unit asking.
        peer: DeviceUid,
        /// How it can be paired.
        flags: PairFlags,
        /// Its public key, which the PUBKEY that pairs it must carry.
        public: [u8; 32],
        /// The controller whose keys it holds, with [`PairFlags::pinned`]:
        /// it is moving from that controller's mesh.
        other_mesh: Option<DeviceUid>,
    },
    /// This mesh controller heard a JOIN, from its member or any other unit,
    /// other than one whose request it rejected. Reported on every JOIN; a
    /// member that may pair on upgrade repeats one every 30 seconds. A JOIN
    /// carries no authority: anyone can send one for any uid.
    JoinHeard {
        /// The unit that sent it.
        peer: DeviceUid,
        /// How it can be paired.
        flags: PairFlags,
        /// The public key it carried.
        public: Public,
        /// The controller whose keys it holds, with [`PairFlags::pinned`].
        other_mesh: Option<DeviceUid>,
    },
    /// A HANDOVER named this client the controller of the keys: it is now
    /// pinned to itself. It continues the seq at `seq + 65536`, pairs with
    /// every peer, and rekeys with ACTIVATE.
    HandedOver {
        /// The controller that handed the keys over.
        from: DeviceUid,
        /// The HANDOVER's seq.
        seq: u32,
    },
    /// A keyed peer signed under a key id this client does not hold: it lost
    /// or missed a rekey. Reported at most once a minute per peer and key id.
    StaleEpoch {
        /// The peer.
        peer: DeviceUid,
        /// The key id it signed under
        /// ([`auth_key_id`](crate::auth_key_id) of that epoch's mesh key).
        key_id: u32,
    },
    /// A unit answered this client's PAKE
    /// ([`Remote::auth_build_pake`](crate::Remote::auth_build_pake),
    /// [`Remote::auth_build_pake_password`](crate::Remote::auth_build_pake_password))
    /// with the code or password the installer typed: `key` is the pair key
    /// with it, to store and pass as `claimed` to every KEY, MEMBERS and
    /// HANDOVER for it.
    PakeAgreed {
        /// The unit pairing.
        from: DeviceUid,
        /// Its flags, as the run bound them.
        flags: PairFlags,
        /// The pair key with it.
        key: PairKey,
    },
    /// A unit answered this client's PAKE under another code or password
    /// than the one the installer typed, or its share was a low-order point.
    /// The run is over: the installer may type it again, which starts a new
    /// run. Wrong codes and wrong passwords count towards one lock on the
    /// unit.
    WrongCode {
        /// The unit pairing.
        from: DeviceUid,
    },
    /// A RESPONSE taught this client the peer's session: its signed frames
    /// verify from now on. A frame the peer owes an ack for can go again.
    Learnt {
        /// The peer.
        peer: DeviceUid,
    },
    /// The peer's hello was heard while this client held no record of it, or
    /// after it had gone offline. A frame the peer owes an ack for can go
    /// again.
    Heard {
        /// The peer.
        peer: DeviceUid,
    },
    /// Another controller asks this controller of the keys to let its keyed
    /// peer `unit` move to it. A request carries no authority: anyone can
    /// send one. The member list does not say which keyed peers are
    /// management applications: leave those out before listing a request.
    /// The installer approves it
    /// ([`Remote::auth_build_move_approval`](crate::Remote::auth_build_move_approval))
    /// or rejects it
    /// ([`Remote::auth_build_move_rejection`](crate::Remote::auth_build_move_rejection)).
    MoveRequest {
        /// The controller asking.
        from: DeviceUid,
        /// The unit it asks for.
        unit: DeviceUid,
        /// Its public key, which the grant names: the fingerprint the
        /// installer approves.
        public: [u8; 32],
    },
    /// The controller asked to let `unit` move
    /// ([`Remote::auth_build_move_request`](crate::Remote::auth_build_move_request))
    /// answered. Nothing authenticates it here: a forged approval gets no
    /// further than a pairing that fails, and a forged rejection only stops
    /// the move. Act on it only for a move this client started, from the
    /// controller it asked.
    MoveReply {
        /// The controller that answered.
        from: DeviceUid,
        /// The unit the answer is about.
        unit: DeviceUid,
        /// The grant when it approved, naming this client and its public key,
        /// to pass on to the unit before every PAKE for it
        /// ([`Remote::auth_build_move_grant`](crate::Remote::auth_build_move_grant));
        /// `None` when it rejected.
        grant: Option<MoveGrant>,
    },
    /// A controller of the keys this client paired, and gave its KEY, lists
    /// the units it brings along: one CARRY page, sent until acked. Nothing
    /// is checked but its shape: open it under the pair key with the sender
    /// ([`Remote::auth_open_carry`](crate::Remote::auth_open_carry)), then
    /// ack its seq
    /// ([`Remote::auth_build_key_ack`](crate::Remote::auth_build_key_ack)),
    /// every copy alike.
    Carry {
        /// The controller moving to this one.
        from: DeviceUid,
        /// The page, still locked.
        frame: CarryFrame,
    },
    /// A unit with [`PairFlags::password`] told how it derives its login
    /// verifier: after its PUBKEY to this client, or after a JOIN this mesh
    /// controller lists, when it changed. Nothing authenticates it: a wrong
    /// salt only makes the password run fail.
    /// [`Remote::auth_password_salt`](crate::Remote::auth_password_salt)
    /// keeps the latest.
    PasswordSalt {
        /// The unit.
        from: DeviceUid,
        /// Its salt and iteration count.
        salt: PasswordSalt,
    },
    /// This controller of the keys marked a keyed peer as having lost its
    /// keys ([`Remote::auth_keys_lost`](crate::Remote::auth_keys_lost)).
    KeysLost {
        /// The peer.
        peer: DeviceUid,
    },
    /// A keyed peer marked by [`AuthEvent::KeysLost`] is marked no longer.
    KeysFound {
        /// The peer.
        peer: DeviceUid,
    },
    /// This unit, pinned to no controller of the keys, is unkeyed: its mesh
    /// controller signs under keys it does not hold
    /// ([`Remote::auth_unkeyed`](crate::Remote::auth_unkeyed)).
    Unkeyed {
        /// The mesh controller.
        controller: DeviceUid,
    },
    /// This unit is no longer unkeyed.
    Keyed,
}

/// How long a lost-keys or unkeyed state has lasted: from the first frame
/// that showed it to the latest. A caller that reports it after 2 minutes
/// counts from `since`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeysLost {
    /// The first frame that showed it.
    pub since: Instant,
    /// The latest frame that showed it.
    pub last: Instant,
}

impl KeysLost {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            last: now,
        }
    }
}

/// The old controller's approval of a unit's move, which only the unit can
/// check: it carries the code the installer reads off the old controller,
/// locked for the unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveGrant(pub(crate) Box<msg::Grant>);

impl MoveGrant {
    /// The unit it lets move.
    pub fn unit(&self) -> DeviceUid {
        msg::grant_fields(&self.0).unit
    }

    /// The old controller's key-management seq it carries: a later grant for
    /// the same move carries a higher one.
    pub fn seq(&self) -> u32 {
        msg::grant_fields(&self.0).seq
    }
}

/// One CARRY page as received, still locked
/// ([`AuthEvent::Carry`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarryFrame {
    pub(crate) header: [u8; HEADER_LEN],
    pub(crate) page: Box<msg::LockedMembers>,
}

impl CarryFrame {
    /// The page's seq, which its KEY_ACK names: the page number plus one.
    pub fn seq(&self) -> u32 {
        self.page.seq
    }

    /// The controller that sent it.
    pub(crate) fn sender(&self) -> DeviceUid {
        sender_of(&self.header)
    }
}

/// A frame the engine wants sent: a 0x5A op, or a directed discover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outbound {
    /// The uid it goes out under: this unit's, or a driver's it signs for.
    pub(crate) from: Option<DeviceUid>,
    pub(crate) opcode: u16,
    pub(crate) payload: Vec<u8>,
    /// The unit it is for: sent to it alone when it is known, else to every
    /// unit.
    pub(crate) to: DeviceUid,
}

/// What to do with a received datagram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Drop,
    /// Handle this frame, which is the datagram as it would have arrived
    /// unsigned.
    Pass {
        frame: Vec<u8>,
        /// Its tag verified under a key this unit holds.
        verified: bool,
        /// It may act as management or as the mesh controller.
        authority: bool,
    },
}

#[derive(Debug, Default)]
struct MembersBatch {
    first: u32,
    pages: u8,
    got: Vec<Option<Vec<(DeviceUid, Public)>>>,
}

/// The controller's half of one CPace run with a unit.
struct PakeRun {
    sid: Sid,
    scalar: [u8; 32],
    share: Public,
    member_public: Public,
    started: Instant,
}

impl core::fmt::Debug for PakeRun {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PakeRun")
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

/// One unit's join request, as a mesh controller holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Joining {
    pub(crate) flags: PairFlags,
    pub(crate) public: Public,
    pub(crate) other_mesh: Option<DeviceUid>,
    pub(crate) heard: Instant,
    /// When the installer rejected it: its JOINs are ignored for an hour.
    pub(crate) rejected: Option<Instant>,
}

impl Joining {
    fn rejected_at(&self, now: Instant) -> bool {
        self.rejected
            .is_some_and(|t| now.saturating_duration_since(t) < JOIN_REJECTED)
    }

    fn listed_at(&self, now: Instant) -> bool {
        !self.rejected_at(now) && now.saturating_duration_since(self.heard) < JOIN_LISTED
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct PlainCount {
    hour: u64,
    this: u32,
    last: u32,
}

/// Fills a buffer with random bytes.
pub(crate) type Random = fn(&mut [u8]);

pub(crate) fn os_random(buf: &mut [u8]) {
    getrandom::getrandom(buf).expect("the OS entropy source");
}

/// One unit's frame authentication.
pub(crate) struct Engine {
    store: Arc<dyn AuthStore>,
    me: DeviceUid,
    rec: Record,
    keys: Option<KeyPair>,
    current: Option<EpochKeys>,
    next: Option<EpochKeys>,
    replay: Replay,
    responses: ResponseLimit,
    session: u32,
    counter: u32,
    random: Random,
    started: Instant,
    /// The controller a management application was told to pair with.
    expect_pairing: Option<DeviceUid>,
    /// The controller whose PAIR this unit answered, while nothing is pinned.
    pair_asked_by: Option<DeviceUid>,
    members_rx: Option<MembersBatch>,
    /// The controller a HANDOVER moved the pin away from, and its seq.
    handed_over_from: Option<(DeviceUid, u32)>,
    last_verified: HashMap<DeviceUid, Instant>,
    pinned_heard: Option<Instant>,
    stale_reported: HashMap<(DeviceUid, u32), Instant>,
    plain: HashMap<DeviceUid, PlainCount>,
    /// The keyed peers marked as having lost their keys, with the public key
    /// each was keyed under.
    keys_lost: HashMap<DeviceUid, (Public, KeysLost)>,
    /// The mesh controller this unit follows, zero for none.
    mesh_controller: DeviceUid,
    /// The mesh controller that signs under keys this unpinned unit does not
    /// hold.
    unkeyed: Option<(DeviceUid, KeysLost)>,
    events: Vec<AuthEvent>,
    verified_frames: u64,
    /// Driver uids whose relayed frames this unit signs, and whose
    /// challenges it answers.
    signs_for: std::collections::HashSet<DeviceUid>,
    /// The controllers this pinned unit is moving to.
    moving: Vec<MoveSlot>,
    /// Until when pairing with another controller is locked.
    locked_until: Option<Instant>,
    /// Until when a verified UNREGISTER releases the keys, once this unit
    /// follows no mesh controller.
    release_until: Option<Instant>,
    /// When a REGISTER of this unit was dropped: a plain one from outside the
    /// mesh, or its own controller's under an epoch it does not hold.
    register_dropped: Option<Instant>,
    /// The pinned controller registered this unit under an epoch it does not
    /// hold: it dropped this unit, and counts as gone until heard. Nothing
    /// verifies that REGISTER, so this is a hint and never proof.
    dropped: bool,
    /// The join requests this unit took as a mesh controller.
    joins: HashMap<DeviceUid, Joining>,
    /// The CPace runs this unit started as the controller of the keys.
    pake_runs: HashMap<DeviceUid, PakeRun>,
    /// The latest SALT of each unit, and when it arrived.
    salts: HashMap<DeviceUid, (PasswordSalt, Instant)>,
}

impl core::fmt::Debug for Engine {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Engine")
            .field("me", &self.me)
            .field("mode", &self.rec.mode)
            .field("epoch", &self.epoch())
            .finish_non_exhaustive()
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

/// A controller a pinned unit is moving to: it answered its PAIR.
#[derive(Debug, Clone, Copy)]
struct MoveSlot {
    uid: DeviceUid,
    /// Its last PAIR.
    heard: Instant,
    /// A wrong code was counted since that PAIR.
    counted: bool,
}

/// What a PAKE_REPLY carries besides its target.
struct PakeReply {
    flags: u8,
    public: Public,
    share: Public,
    sid: Sid,
    tag: PakeTag,
}

/// What one JOIN carried.
#[derive(Clone, Copy)]
struct Heard {
    flags: PairFlags,
    public: Public,
    other_mesh: Option<DeviceUid>,
}

/// How a unit takes a JOIN, by its own role and the sender's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinFrom {
    /// It is not a mesh controller: it ignores JOINs.
    Ignored,
    /// From its mesh member: reported, not listed as a request.
    Member,
    /// From any other unit: reported, and listed as a request.
    Stranger,
}

/// CPace's channel identifier for a run between `controller` and `unit`:
/// both uids, the controller's first, as one string.
pub(crate) fn pake_ci(controller: DeviceUid, unit: DeviceUid) -> [u8; 32] {
    let mut ci = [0u8; 32];
    ci[..16].copy_from_slice(controller.as_bytes());
    ci[16..].copy_from_slice(unit.as_bytes());
    ci
}

/// CPace's channel identifier for a password run: [`pake_ci`], then the
/// unit's salt and iteration count.
pub(crate) fn pake_ci_password(
    controller: DeviceUid,
    unit: DeviceUid,
    salt: &PasswordSalt,
) -> [u8; 52] {
    let mut ci = [0u8; 52];
    ci[..32].copy_from_slice(&pake_ci(controller, unit));
    ci[32..48].copy_from_slice(salt.salt());
    ci[48..].copy_from_slice(&salt.iterations().to_le_bytes());
    ci
}

/// A CARRY page within its batch: at most four pages, each carrying seq
/// `page + 1`, and a page's share of the list.
fn carry_shaped(p: &msg::LockedMembers) -> bool {
    p.page < p.pages
        && p.pages <= CARRY_PAGES_MAX
        && p.seq == u32::from(p.page) + 1
        && usize::from(p.count) <= MEMBERS_PER_PAGE
}

fn header_of(frame: &[u8]) -> [u8; HEADER_LEN] {
    let mut h = [0u8; HEADER_LEN];
    h.copy_from_slice(&frame[..HEADER_LEN]);
    h
}

fn sender_of(frame: &[u8]) -> DeviceUid {
    let mut uid = [0u8; 16];
    uid.copy_from_slice(&frame[4..20]);
    DeviceUid::from_array(uid)
}

impl Engine {
    /// Loads the record `store` holds. A record that cannot be read is
    /// treated as none: the unit starts unpaired and signs nothing.
    pub(crate) fn new(
        store: Arc<dyn AuthStore>,
        me: DeviceUid,
        random: Random,
        now: Instant,
    ) -> Self {
        let rec = store
            .load()
            .ok()
            .flatten()
            .and_then(|b| Record::decode(&b))
            .unwrap_or_default();
        let mut e = Self {
            store,
            me,
            rec: Record::default(),
            keys: None,
            current: None,
            next: None,
            replay: Replay::default(),
            responses: ResponseLimit::default(),
            session: 0,
            counter: 0,
            random,
            started: now,
            expect_pairing: None,
            pair_asked_by: None,
            members_rx: None,
            handed_over_from: None,
            last_verified: HashMap::new(),
            pinned_heard: None,
            stale_reported: HashMap::new(),
            plain: HashMap::new(),
            keys_lost: HashMap::new(),
            mesh_controller: DeviceUid::ZERO,
            unkeyed: None,
            events: Vec::new(),
            verified_frames: 0,
            signs_for: std::collections::HashSet::new(),
            joins: HashMap::new(),
            salts: HashMap::new(),
            pake_runs: HashMap::new(),
            moving: Vec::new(),
            locked_until: None,
            release_until: None,
            register_dropped: None,
            dropped: false,
        };
        e.session = e.fresh_session();
        e.locked_until = rec.pairing_locked.then(|| now + PAIRING_LOCK);
        e.adopt(rec);
        e
    }

    fn fresh_session(&self) -> u32 {
        let mut b = [0u8; 4];
        loop {
            (self.random)(&mut b);
            let s = u32::from_le_bytes(b);
            if s != 0 {
                return s;
            }
        }
    }

    /// Makes `rec` the state, deriving the keys it implies. A controller that
    /// dropped this unit no longer counts as gone: the record pins another,
    /// none, or the same one by a KEY.
    fn adopt(&mut self, rec: Record) {
        self.dropped = false;
        self.keys = rec.secret.map(KeyPair::from_secret);
        self.current = rec.current.map(|e| EpochKeys::derive(&e.key));
        self.next = rec.next.map(|e| EpochKeys::derive(&e.key));
        self.rec = rec;
    }

    fn persist(&mut self) {
        let _ = self.store.save(&self.rec.encode());
        self.events.push(AuthEvent::Changed);
    }

    pub(crate) fn take_events(&mut self) -> Vec<AuthEvent> {
        core::mem::take(&mut self.events)
    }

    #[cfg(test)]
    pub(crate) fn mode(&self) -> AuthMode {
        self.rec.mode
    }

    /// The current epoch's key id, `None` while no key is held.
    pub(crate) fn key_id(&self) -> Option<u32> {
        self.current.as_ref().map(|k| k.key_id)
    }

    /// The current epoch, or 0 while no key is held.
    pub(crate) fn epoch(&self) -> u32 {
        self.rec.current.map_or(0, |e| e.number)
    }

    pub(crate) fn record(&self) -> &Record {
        &self.rec
    }

    pub(crate) fn public(&self) -> Option<&Public> {
        self.keys.as_ref().map(KeyPair::public)
    }

    /// This unit's key pair, made now if it has none.
    pub(crate) fn key_pair(&mut self) -> KeyPair {
        if let Some(k) = &self.keys {
            return k.clone();
        }
        let mut secret = [0u8; 32];
        (self.random)(&mut secret);
        self.rec.secret = Some(secret);
        let k = KeyPair::from_secret(secret);
        self.keys = Some(k.clone());
        self.persist();
        k
    }

    fn is_member(&self, uid: DeviceUid) -> bool {
        uid != self.me && self.rec.members.iter().any(|(u, _)| *u == uid)
    }

    fn member_public(&self, uid: DeviceUid) -> Option<Public> {
        self.rec
            .members
            .iter()
            .find(|(u, _)| *u == uid)
            .map(|(_, p)| *p)
    }

    fn keys_for(&self, key_id: u32) -> Option<&EpochKeys> {
        [&self.current, &self.next]
            .into_iter()
            .flatten()
            .find(|k| k.key_id == key_id)
    }

    fn signing(&self) -> bool {
        self.current.is_some() && self.rec.mode != AuthMode::Off
    }

    /// Signs, or stops signing, the frames this unit relays for `uid`.
    pub(crate) fn sign_for(&mut self, uid: DeviceUid, on: bool) {
        if on {
            self.signs_for.insert(uid);
        } else {
            self.signs_for.remove(&uid);
        }
    }

    pub(crate) fn signs_for(&self, uid: DeviceUid) -> bool {
        self.signs_for.contains(&uid)
    }

    pub(crate) fn expect_pairing(&mut self, controller: Option<DeviceUid>) {
        self.expect_pairing = controller;
    }

    /// Deletes the key pair, the keys, the pin and the member list.
    pub(crate) fn forget(&mut self) {
        let _ = self.store.clear();
        self.adopt(Record::default());
        self.replay.clear();
        self.pair_asked_by = None;
        self.members_rx = None;
        self.handed_over_from = None;
        self.pake_runs.clear();
        self.moving.clear();
        self.locked_until = None;
        self.release_until = None;
        self.register_dropped = None;
        self.events.push(AuthEvent::Changed);
    }

    // ---- admission -----------------------------------------------------

    /// This unit's claim code, making its key pair now if it has none. A
    /// pinned unit keeps it, to move to another mesh; `None` on the
    /// controller of the keys, which never moves.
    pub(crate) fn claim_code(&mut self) -> Option<ClaimCode> {
        if self.key_controller() {
            return None;
        }
        Some(self.key_pair().claim_code())
    }

    /// This unit's claim code while it has a key pair and is not the
    /// controller of the keys.
    pub(crate) fn claim_code_held(&self) -> Option<ClaimCode> {
        self.keys
            .as_ref()
            .filter(|_| !self.key_controller())
            .map(KeyPair::claim_code)
    }

    fn key_controller(&self) -> bool {
        self.rec.pin.is_some_and(|p| p.uid == self.me)
    }

    // ---- moving to another mesh ------------------------------------------

    /// What is left of the pairing lock, `None` while pairing is open.
    pub(crate) fn pairing_lock_left(&self, now: Instant) -> Option<Duration> {
        let left = self.locked_until?.saturating_duration_since(now);
        (!left.is_zero()).then_some(left)
    }

    /// Whether pairing with another controller is locked now. A lock that
    /// ran out is cleared.
    fn pairing_locked(&mut self, now: Instant) -> bool {
        if self.pairing_lock_left(now).is_some() {
            return true;
        }
        if self.locked_until.take().is_some() {
            self.rec.pairing_locked = false;
            self.persist();
        }
        false
    }

    /// Ends a pairing lock and clears the wrong codes counted.
    pub(crate) fn unlock_pairing(&mut self) {
        self.locked_until = None;
        if self.rec.pairing_locked || self.rec.pairing_attempts != 0 {
            self.rec.pairing_locked = false;
            self.rec.pairing_attempts = 0;
            self.persist();
        }
    }

    /// Counts a wrong code; the tenth locks pairing with another controller.
    /// Only pinning a controller, which also ends a lock, an unlock or a lock
    /// clears the count: a KEY of its own controller leaves it.
    fn count_wrong_code(&mut self, now: Instant) {
        self.rec.pairing_attempts = self.rec.pairing_attempts.saturating_add(1);
        if self.rec.pairing_attempts >= PAIRING_ATTEMPTS {
            self.rec.pairing_attempts = 0;
            self.rec.pairing_locked = true;
            self.locked_until = Some(now + PAIRING_LOCK);
        }
        self.persist();
    }

    /// Notes a frame of the pinned controller that counts as hearing it.
    fn hear_pinned(&mut self, now: Instant) {
        self.pinned_heard = Some(now);
        self.dropped = false;
    }

    /// Whether the pinned controller counts as gone: silent for
    /// [`CONTROLLER_SILENT`], or it dropped this unit and has not been heard
    /// since.
    fn controller_gone(&self, now: Instant) -> bool {
        let heard = self.pinned_heard.unwrap_or(self.started);
        self.dropped || now.saturating_duration_since(heard) >= CONTROLLER_SILENT
    }

    /// Whether this pinned unit answers `sender`'s PAIR as of a controller it
    /// moves to: one other than its own, or its own once gone.
    fn moves_to(&mut self, sender: DeviceUid, now: Instant) -> bool {
        let Some(pin) = self.rec.pin else {
            return false;
        };
        if pin.uid == self.me || sender == self.me {
            return false;
        }
        if sender == pin.uid && !self.controller_gone(now) {
            return false;
        }
        !self.pairing_locked(now)
    }

    /// Takes `sender`'s PAIR into the controllers this unit moves to. A fifth
    /// replaces the one heard from longest ago.
    fn hear_mover(&mut self, sender: DeviceUid, now: Instant) {
        self.moving
            .retain(|s| now.saturating_duration_since(s.heard) < MOVE_LIFE);
        self.moving.retain(|s| s.uid != sender);
        if self.moving.len() >= MOVE_SLOTS {
            if let Some(oldest) = (0..self.moving.len()).min_by_key(|i| self.moving[*i].heard) {
                self.moving.remove(oldest);
            }
        }
        self.moving.push(MoveSlot {
            uid: sender,
            heard: now,
            counted: false,
        });
    }

    fn mover(&mut self, sender: DeviceUid, now: Instant) -> Option<&mut MoveSlot> {
        self.moving
            .iter_mut()
            .find(|s| s.uid == sender && now.saturating_duration_since(s.heard) < MOVE_LIFE)
    }

    /// A verified UNREGISTER from the pinned controller: the keys go once
    /// this unit follows no mesh controller, within 30 seconds.
    fn note_unregister(&mut self, sender: DeviceUid, frame: &[u8], now: Instant) {
        if !self
            .rec
            .pin
            .is_some_and(|p| p.uid == sender && p.uid != self.me)
        {
            return;
        }
        if u16_at(frame, 20) != Some(OP_MESH_OPERATION) {
            return;
        }
        let p = &frame[HEADER_LEN.min(frame.len())..];
        if p.len() >= MESH_OPERATION_LEN
            && p[0] == MESH_UNREGISTER
            && &p[4..20] == self.me.as_bytes()
        {
            self.release_until = Some(now + RELEASE_WITHIN);
        }
    }

    /// This unit follows no mesh controller any more: within 30 seconds of a
    /// verified UNREGISTER, it drops its pin and keys and pairs as a new
    /// unit, keeping its key pair.
    pub(crate) fn left_mesh(&mut self, now: Instant) {
        let Some(until) = self.release_until.take() else {
            return;
        };
        if now >= until {
            return;
        }
        self.release();
    }

    fn release(&mut self) {
        let rec = Record {
            secret: self.rec.secret,
            pairing_attempts: self.rec.pairing_attempts,
            pairing_locked: self.rec.pairing_locked,
            ..Record::default()
        };
        self.adopt(rec);
        self.pair_asked_by = None;
        self.members_rx = None;
        self.handed_over_from = None;
        self.pinned_heard = None;
        self.moving.clear();
        self.register_dropped = None;
        self.persist();
    }

    /// The JOIN this unit sends now: plain while it has pinned no
    /// controller; with PINNED for two minutes after it dropped a REGISTER
    /// of itself, and while its controller counts as gone. `None` when none
    /// is due.
    pub(crate) fn join(&mut self, now: Instant) -> Option<Vec<u8>> {
        let public = *self.key_pair().public();
        let flags = self.pair_flags();
        let Some(pin) = self.rec.pin else {
            return Some(msg::join(flags, &public, None));
        };
        if pin.uid == self.me {
            return None;
        }
        let asked = self
            .register_dropped
            .is_some_and(|t| now.saturating_duration_since(t) < PINNED_JOIN_AFTER_REGISTER);
        (asked || self.controller_gone(now)).then(|| msg::join(flags, &public, Some(pin.uid)))
    }

    /// The flags this unit's PUBKEY and JOIN carry.
    pub(crate) fn pair_flags(&self) -> PairFlags {
        PairFlags {
            claim: true,
            open: false,
            screen: false,
            otp: false,
            upgrade: false,
            pinned: self.rec.pin.is_some(),
            password: false,
        }
    }

    /// The join requests listed: heard within two minutes, not rejected, and
    /// from a unit that is not a keyed peer.
    pub(crate) fn joins(&self, now: Instant) -> Vec<(DeviceUid, Joining)> {
        let mut list: Vec<_> = self
            .joins
            .iter()
            .filter(|(uid, j)| j.listed_at(now) && !self.is_member(**uid))
            .map(|(uid, j)| (*uid, *j))
            .collect();
        list.sort_by_key(|(uid, _)| *uid.as_bytes());
        list
    }

    /// Rejects `peer`'s join request: its JOINs are ignored for an hour.
    /// `false` when no request from it is held.
    pub(crate) fn reject_join(&mut self, peer: DeviceUid, now: Instant) -> bool {
        match self.joins.get_mut(&peer) {
            Some(j) => {
                j.rejected = Some(now);
                true
            }
            None => false,
        }
    }

    /// Starts a CPace run with `member`, whose public key is `member_public`,
    /// under the code the installer typed, and returns its PAKE. A run already
    /// held with `member` is dropped, as is the oldest when
    /// [`PAKE_RUNS_MAX`] are held. `None` for a low-order `member_public`.
    pub(crate) fn start_pake(
        &mut self,
        member: DeviceUid,
        member_public: &Public,
        code: &PairingCode,
        now: Instant,
    ) -> Option<Vec<u8>> {
        let ci = pake_ci(self.me, member);
        self.start_run(member, member_public, code.as_ascii(), &ci, 0, now)
    }

    /// [`Engine::start_pake`] under the unit's login verifier `verifier`,
    /// which it derives with `salt`.
    pub(crate) fn start_pake_password(
        &mut self,
        member: DeviceUid,
        member_public: &Public,
        verifier: &[u8; 32],
        salt: &PasswordSalt,
        now: Instant,
    ) -> Option<Vec<u8>> {
        let ci = pake_ci_password(self.me, member, salt);
        let flags = msg::PAKE_FLAG_PASSWORD;
        self.start_run(member, member_public, verifier, &ci, flags, now)
    }

    fn start_run(
        &mut self,
        member: DeviceUid,
        member_public: &Public,
        prs: &[u8],
        ci: &[u8],
        flags: u8,
        now: Instant,
    ) -> Option<Vec<u8>> {
        let keys = self.key_pair();
        if !keys.pairs_with(member_public) {
            return None;
        }
        let public = *keys.public();
        let mut sid: Sid = [0; 16];
        (self.random)(&mut sid);
        let mut scalar = [0u8; 32];
        (self.random)(&mut scalar);
        let g = cpace::calculate_generator(prs, ci, &sid);
        let share = cpace::scalar_mult(&scalar, &g);
        self.pake_runs.remove(&member);
        if self.pake_runs.len() >= PAKE_RUNS_MAX {
            let oldest = self
                .pake_runs
                .iter()
                .min_by_key(|(_, r)| r.started)
                .map(|(u, _)| *u);
            if let Some(oldest) = oldest {
                self.pake_runs.remove(&oldest);
            }
        }
        self.pake_runs.insert(
            member,
            PakeRun {
                sid,
                scalar,
                share,
                member_public: *member_public,
                started: now,
            },
        );
        Some(msg::pake(member, flags, &sid, &public, &share))
    }

    /// Takes a PAKE_REPLY to a run this unit holds with `sender`. A reply for
    /// another sid or from another public key leaves the run waiting; any
    /// other reply ends it.
    fn take_pake_reply(&mut self, sender: DeviceUid, reply: &PakeReply, now: Instant) {
        let Some(run) = self.pake_runs.get(&sender) else {
            return;
        };
        if now.saturating_duration_since(run.started) >= PAKE_RUN_LIFE {
            self.pake_runs.remove(&sender);
            return;
        }
        if run.sid != reply.sid || run.member_public != reply.public {
            return;
        }
        let Some(run) = self.pake_runs.remove(&sender) else {
            return;
        };
        let keys = self.key_pair();
        let agreed = cpace::secret_point(&run.scalar, &reply.share).and_then(|k| {
            let mut ad_b = [0u8; 33];
            ad_b[..32].copy_from_slice(&reply.public);
            ad_b[32] = reply.flags;
            let isk = cpace::isk(&run.sid, &k, &run.share, keys.public(), &reply.share, &ad_b);
            if !ct_eq(&pake_tag(&isk), &reply.tag) {
                return None;
            }
            keys.pake_pair_key(&reply.public, &isk)
        });
        self.events.push(match agreed {
            Some(key) => AuthEvent::PakeAgreed {
                from: sender,
                flags: PairFlags::from_wire(reply.flags),
                key: PairKey::from_bytes(key),
            },
            None => AuthEvent::WrongCode { from: sender },
        });
    }

    /// Keeps a unit's SALT: one to this client answers its PAIR, one to
    /// every unit follows a JOIN, kept only from a unit whose request this
    /// mesh controller holds.
    fn take_salt(&mut self, sender: DeviceUid, to_me: bool, salt: PasswordSalt, now: Instant) {
        if !to_me && !self.joins.contains_key(&sender) {
            return;
        }
        let changed = self.salts.get(&sender).map(|(s, _)| *s) != Some(salt);
        if !self.salts.contains_key(&sender) && self.salts.len() >= SALTS_MAX {
            let oldest = self
                .salts
                .iter()
                .min_by_key(|(_, (_, heard))| *heard)
                .map(|(u, _)| *u);
            if let Some(oldest) = oldest {
                self.salts.remove(&oldest);
            }
        }
        self.salts.insert(sender, (salt, now));
        if to_me || changed {
            self.events
                .push(AuthEvent::PasswordSalt { from: sender, salt });
        }
    }

    /// The latest SALT `peer` sent.
    pub(crate) fn password_salt(&self, peer: DeviceUid) -> Option<PasswordSalt> {
        self.salts.get(&peer).map(|(s, _)| *s)
    }

    fn hear_join(&mut self, sender: DeviceUid, join_from: JoinFrom, join: Heard, now: Instant) {
        if join_from == JoinFrom::Ignored || sender == self.me {
            return;
        }
        if self.joins.get(&sender).is_some_and(|j| j.rejected_at(now)) {
            return;
        }
        if join_from == JoinFrom::Stranger {
            self.take_join(sender, join, now);
        }
        self.events.push(AuthEvent::JoinHeard {
            peer: sender,
            flags: join.flags,
            public: join.public,
            other_mesh: join.other_mesh,
        });
    }

    fn take_join(&mut self, sender: DeviceUid, join: Heard, now: Instant) {
        let Heard {
            flags,
            public,
            other_mesh,
        } = join;
        if sender == self.me || self.is_member(sender) {
            return;
        }
        let held = self.joins.get(&sender).copied();
        if held.is_some_and(|j| j.rejected_at(now)) {
            return;
        }
        if held.is_none() && self.joins.len() >= JOINS_MAX {
            let oldest = self
                .joins
                .iter()
                .min_by_key(|(_, j)| j.heard)
                .map(|(u, _)| *u);
            if let Some(oldest) = oldest {
                self.joins.remove(&oldest);
            }
        }
        let unchanged = held.is_some_and(|j| {
            j.listed_at(now) && j.public == public && j.flags == flags && j.other_mesh == other_mesh
        });
        self.joins.insert(
            sender,
            Joining {
                flags,
                public,
                other_mesh,
                heard: now,
                rejected: None,
            },
        );
        if !unchanged {
            self.events.push(AuthEvent::Join {
                peer: sender,
                flags,
                public,
                other_mesh,
            });
        }
    }

    /// Pins `controller` as the controller of the keys, keeping the epoch
    /// keys, mode, member list and seqs: a controller that handed the keys
    /// over goes on as a member. `false`, changing nothing, for a low-order
    /// public key.
    pub(crate) fn pin_to(&mut self, controller: DeviceUid, public: &Public, now: Instant) -> bool {
        let me = self.me;
        let keys = self.key_pair();
        let Some(pair_key) = keys.pair_key(controller, public, me, keys.public(), None) else {
            return false;
        };
        self.rec.pin = Some(Pin {
            uid: controller,
            public: *public,
            pair_key,
        });
        self.hear_pinned(now);
        self.persist();
        true
    }

    /// Replaces the whole record: for the controller of the keys, which sets
    /// its own state.
    pub(crate) fn set_record(&mut self, rec: Record) {
        self.adopt(rec);
        self.persist();
    }

    // ---- receive -------------------------------------------------------

    /// Applies rules 1-9 to a received datagram. `ceiling` is the newest stamp
    /// this unit takes.
    pub(crate) fn inbound(
        &mut self,
        data: &[u8],
        ceiling: u16,
        now: Instant,
        out: &mut Vec<Outbound>,
    ) -> Verdict {
        if data.len() < HEADER_LEN || data[..2] != MAGIC {
            return Verdict::Drop;
        }
        let protocol = u16_at(data, 2).unwrap_or(0);
        if protocol & !STAMP_MASK == 0 {
            return self.plain(data.to_vec(), now);
        }
        let stamp = protocol & STAMP_MASK;
        let Some(signed) = Signed::parse(data) else {
            return Verdict::Drop;
        };
        let own = signed.sender() == self.me || self.signs_for.contains(&signed.sender());
        if stamp > ceiling || stamp == 2 || own {
            return Verdict::Drop;
        }
        let sender = signed.sender();
        let Some(keys) = self.keys_for(signed.key_id()).cloned() else {
            if self.is_member(sender) {
                self.report_stale(sender, signed.key_id(), now);
            }
            if self.rec.pin.is_none() && sender == self.mesh_controller {
                self.mark_unkeyed(sender, now);
            }
            let Some(frame) = signed.strip_unsealed() else {
                return Verdict::Drop;
            };
            self.note_dropped(sender, &frame, now);
            return self.plain(frame, now);
        };
        let (session, counter) = (signed.session(), signed.counter());
        match self
            .replay
            .precheck(sender, session, counter, signed.tag(), now)
        {
            Precheck::Copy => {
                // The same counter and tag are no proof of the same frame:
                // only the tag, checked, binds the bytes it came with.
                if !signed.verify(&keys) {
                    return Verdict::Drop;
                }
                self.verified(sender, signed.strip(&keys), now)
            }
            Precheck::Replay => Verdict::Drop,
            Precheck::Verify => {
                if !signed.verify(&keys) {
                    return Verdict::Drop;
                }
                self.replay.accept(sender, counter, signed.tag(), now);
                self.verified(sender, signed.strip(&keys), now)
            }
            Precheck::Unknown => {
                if !signed.verify(&keys) {
                    return Verdict::Drop;
                }
                let frame = signed.strip(&keys);
                let response = self.response_nonce(&frame);
                let random = self.random;
                let fresh = || {
                    let mut n = [0u8; 16];
                    random(&mut n);
                    n
                };
                match self
                    .replay
                    .unknown(sender, session, counter, response.as_ref(), now, fresh)
                {
                    Unknown::Learnt => {
                        self.heard_verified(sender, now);
                        self.events.push(AuthEvent::Learnt { peer: sender });
                        out.push(Outbound {
                            from: None,
                            opcode: OP_DISCOVER,
                            payload: sender.as_bytes().to_vec(),
                            to: sender,
                        });
                    }
                    Unknown::Challenge(nonce) => out.push(Outbound {
                        from: None,
                        opcode: AUTH_OPCODE,
                        payload: msg::challenge(auth_op::CHALLENGE, sender, &nonce),
                        to: sender,
                    }),
                    Unknown::Dropped => {}
                }
                // While its session is being learnt, a hello that
                // verifies makes its sender known, and carries nothing else.
                if u16_at(&frame, 20) == Some(OP_HELLO) {
                    Verdict::Pass {
                        frame,
                        verified: false,
                        authority: false,
                    }
                } else {
                    Verdict::Drop
                }
            }
        }
    }

    /// The nonce of a RESPONSE addressed to this unit.
    fn response_nonce(&self, frame: &[u8]) -> Option<ChallengeNonce> {
        if u16_at(frame, 20)? != AUTH_OPCODE {
            return None;
        }
        match AuthMsg::parse(frame.get(HEADER_LEN..)?)? {
            AuthMsg::Response { target, nonce } if target == self.me => Some(nonce),
            _ => None,
        }
    }

    /// Reports that `peer`'s hello was heard while this client held no record
    /// of it, or after it had gone offline.
    pub(crate) fn heard(&mut self, peer: DeviceUid) {
        self.events.push(AuthEvent::Heard { peer });
    }

    /// When `peer` last sent a frame that verified, since this client started.
    pub(crate) fn last_verified(&self, peer: DeviceUid) -> Option<Instant> {
        self.last_verified.get(&peer).copied()
    }

    /// When the pinned controller was last heard as the succession rule
    /// counts it: a verified frame, or in mode off any frame.
    pub(crate) fn controller_heard(&self) -> Option<Instant> {
        self.pinned_heard
    }

    /// How many received frames verified since this client started.
    pub(crate) fn verified_frames(&self) -> u64 {
        self.verified_frames
    }

    fn heard_verified(&mut self, sender: DeviceUid, now: Instant) {
        self.verified_frames += 1;
        self.last_verified.insert(sender, now);
        if self.keys_lost.remove(&sender).is_some() {
            self.events.push(AuthEvent::KeysFound { peer: sender });
        }
        if self.rec.pin.is_some_and(|p| p.uid == sender) {
            self.hear_pinned(now);
        }
    }

    fn verified(&mut self, sender: DeviceUid, frame: Vec<u8>, now: Instant) -> Verdict {
        self.heard_verified(sender, now);
        self.note_unregister(sender, &frame, now);
        Verdict::Pass {
            frame,
            verified: true,
            authority: true,
        }
    }

    fn report_stale(&mut self, peer: DeviceUid, key_id: u32, now: Instant) {
        let due = self.stale_reported.get(&(peer, key_id)).map_or(true, |t| {
            now.saturating_duration_since(*t) >= STALE_EPOCH_EVERY
        });
        if due {
            self.stale_reported.insert((peer, key_id), now);
            self.events.push(AuthEvent::StaleEpoch { peer, key_id });
        }
    }

    /// Rules 7-9, for a frame that carries no tag this unit verified.
    fn plain(&mut self, frame: Vec<u8>, now: Instant) -> Verdict {
        let pass = |authority| Verdict::Pass {
            frame: Vec::new(),
            verified: false,
            authority,
        };
        let sender = sender_of(&frame);
        if self.rec.pin.is_some_and(|p| p.uid == sender) && self.rec.mode == AuthMode::Off {
            self.hear_pinned(now);
        }
        let verdict = if self.current.is_none() || self.rec.mode == AuthMode::Off {
            pass(true)
        } else if self.is_member(sender) {
            self.plain_from_member(&frame, sender, now)
        } else if self.changes_my_membership(&frame) {
            if self.registers_me(&frame) {
                self.register_dropped = Some(now);
            }
            Verdict::Drop
        } else {
            pass(self.rec.mode == AuthMode::Signing)
        };
        match verdict {
            Verdict::Pass {
                verified,
                authority,
                ..
            } => Verdict::Pass {
                frame,
                verified,
                authority,
            },
            Verdict::Drop => Verdict::Drop,
        }
    }

    fn quiet_since(&self, sender: DeviceUid, now: Instant) -> Duration {
        let last = self
            .last_verified
            .get(&sender)
            .copied()
            .unwrap_or(self.started);
        now.saturating_duration_since(last)
    }

    fn plain_from_member(&mut self, frame: &[u8], sender: DeviceUid, now: Instant) -> Verdict {
        let opcode = u16_at(frame, 20).unwrap_or(u16::MAX);
        let quiet = self.quiet_since(sender, now) >= PRESENCE_AFTER;
        // Every 0x5A op but RESPONSE and KEY_ACK goes unsigned by design: a
        // lock under the pair key, or the op's own checks, authenticate it.
        let plain_by_design = opcode == AUTH_OPCODE
            && frame
                .get(HEADER_LEN)
                .is_some_and(|op| !matches!(*op, auth_op::RESPONSE | auth_op::KEY_ACK));
        if !plain_by_design && opcode != OP_HELLO && quiet {
            self.count_plain(sender, now);
        }
        // `quiet` counts from this engine's start for a peer not verified
        // since, so no peer is marked before this controller has run a
        // minute: until then nothing of any peer has verified.
        if !plain_by_design && quiet && self.key_controller() {
            self.mark_keys_lost(sender, now);
        }
        if plain_by_design || (opcode == OP_HELLO && quiet) {
            Verdict::Pass {
                frame: Vec::new(),
                verified: false,
                authority: false,
            }
        } else {
            Verdict::Drop
        }
    }

    fn count_plain(&mut self, sender: DeviceUid, now: Instant) {
        let hour = now.saturating_duration_since(self.started).as_secs() / HOUR.as_secs();
        let c = self.plain.entry(sender).or_default();
        if c.hour != hour {
            c.last = if c.hour + 1 == hour { c.this } else { 0 };
            c.this = 0;
            c.hour = hour;
        }
        c.this = c.this.saturating_add(1);
    }

    fn mark_keys_lost(&mut self, peer: DeviceUid, now: Instant) {
        let Some(public) = self.member_public(peer) else {
            return;
        };
        match self.keys_lost.get_mut(&peer) {
            Some((_, lost)) => lost.last = now,
            None => {
                self.keys_lost.insert(peer, (public, KeysLost::new(now)));
                self.events.push(AuthEvent::KeysLost { peer });
            }
        }
    }

    fn mark_unkeyed(&mut self, controller: DeviceUid, now: Instant) {
        match &mut self.unkeyed {
            Some((_, lost)) => lost.last = now,
            None => {
                self.unkeyed = Some((controller, KeysLost::new(now)));
                self.events.push(AuthEvent::Unkeyed { controller });
            }
        }
    }

    /// Sets the mesh controller this unit follows, zero for none. Another one
    /// ends being unkeyed.
    pub(crate) fn set_mesh_controller(&mut self, controller: DeviceUid) {
        self.mesh_controller = controller;
        if self.unkeyed.is_some_and(|(c, _)| c != controller) {
            self.unkeyed = None;
            self.events.push(AuthEvent::Keyed);
        }
    }

    /// Clears the lost-keys marks and the unkeyed state that ended by `now`:
    /// nothing that set one for [`KEYS_LOST_CLEARS`]; a peer no longer keyed,
    /// or keyed under another public key since it was marked; this unit
    /// pinned to a controller.
    pub(crate) fn expire_keys_lost(&mut self, now: Instant) {
        let ended = |lost: &KeysLost| now.saturating_duration_since(lost.last) >= KEYS_LOST_CLEARS;
        let mut found: Vec<DeviceUid> = self
            .keys_lost
            .iter()
            .filter(|(peer, (public, lost))| {
                ended(lost) || self.member_public(**peer) != Some(*public)
            })
            .map(|(peer, _)| *peer)
            .collect();
        found.sort();
        for peer in found {
            self.keys_lost.remove(&peer);
            self.events.push(AuthEvent::KeysFound { peer });
        }
        if self
            .unkeyed
            .is_some_and(|(_, lost)| ended(&lost) || self.rec.pin.is_some())
        {
            self.unkeyed = None;
            self.events.push(AuthEvent::Keyed);
        }
    }

    /// When `peer`, a keyed peer of this controller of the keys, was marked
    /// as having lost its keys.
    pub(crate) fn keys_lost(&self, peer: DeviceUid) -> Option<KeysLost> {
        self.keys_lost.get(&peer).map(|(_, lost)| *lost)
    }

    /// Every keyed peer marked as having lost its keys.
    pub(crate) fn keys_lost_peers(&self) -> Vec<(DeviceUid, KeysLost)> {
        let mut all: Vec<_> = self
            .keys_lost
            .iter()
            .map(|(peer, (_, lost))| (*peer, *lost))
            .collect();
        all.sort_by_key(|(peer, _)| *peer);
        all
    }

    /// Since when this unit is unkeyed.
    pub(crate) fn unkeyed(&self) -> Option<KeysLost> {
        self.unkeyed.map(|(_, lost)| lost)
    }

    /// The plain frames a keyed peer sent while it had sent no verified frame
    /// for a minute: this hour and the hour before.
    pub(crate) fn plain_frames(&self, peer: DeviceUid, now: Instant) -> (u32, u32) {
        let hour = now.saturating_duration_since(self.started).as_secs() / HOUR.as_secs();
        match self.plain.get(&peer) {
            Some(c) if c.hour == hour => (c.this, c.last),
            Some(c) if c.hour + 1 == hour => (0, c.this),
            _ => (0, 0),
        }
    }

    /// Rule 8: a plain mesh operation that would change this unit's membership
    /// or controller.
    fn changes_my_membership(&self, frame: &[u8]) -> bool {
        if u16_at(frame, 20) != Some(OP_MESH_OPERATION) {
            return false;
        }
        let p = &frame[HEADER_LEN.min(frame.len())..];
        if p.len() < MESH_OPERATION_LEN {
            return false;
        }
        let target = &p[4..20];
        match p[0] {
            MESH_REGISTER | MESH_UNREGISTER => target == self.me.as_bytes(),
            MESH_REPLACE | MESH_PROMOTE => true,
            _ => false,
        }
    }

    /// Notes a REGISTER of this pinned unit from its own controller under an
    /// epoch it does not hold: that controller dropped it.
    fn note_dropped(&mut self, sender: DeviceUid, frame: &[u8], now: Instant) {
        let own = self
            .rec
            .pin
            .is_some_and(|p| p.uid == sender && p.uid != self.me);
        if own && self.registers_me(frame) {
            self.dropped = true;
            self.register_dropped = Some(now);
        }
    }

    /// A REGISTER of this unit.
    fn registers_me(&self, frame: &[u8]) -> bool {
        let p = &frame[HEADER_LEN.min(frame.len())..];
        u16_at(frame, 20) == Some(OP_MESH_OPERATION)
            && p.len() >= MESH_OPERATION_LEN
            && p[0] == MESH_REGISTER
            && &p[4..20] == self.me.as_bytes()
    }

    // ---- send ----------------------------------------------------------

    /// The datagrams to write for `frame`, an unsigned frame this unit built.
    /// `direct_to` is the one unit it goes to alone, if any.
    pub(crate) fn outbound(
        &mut self,
        frame: Vec<u8>,
        direct_to: Option<DeviceUid>,
    ) -> Vec<Vec<u8>> {
        let opcode = u16_at(&frame, 20).unwrap_or(u16::MAX);
        let op = frame.get(HEADER_LEN).copied();
        let always_signed =
            opcode == AUTH_OPCODE && matches!(op, Some(auth_op::RESPONSE | auth_op::KEY_ACK));
        let never_signed = opcode == AUTH_OPCODE && !always_signed;
        if self.current.is_none() || never_signed {
            return vec![frame];
        }
        if always_signed {
            return vec![self.sign(&frame)];
        }
        if !self.signing() || direct_to.is_some_and(|u| !self.is_member(u)) {
            return vec![frame];
        }
        let signed = self.sign(&frame);
        if opcode == OP_HELLO {
            vec![signed, frame]
        } else {
            vec![signed]
        }
    }

    #[cfg(test)]
    pub(crate) fn set_counter(&mut self, counter: u32) {
        self.counter = counter;
    }

    fn sign(&mut self, frame: &[u8]) -> Vec<u8> {
        if self.counter == u32::MAX {
            self.session = self.fresh_session();
            self.counter = 0;
        }
        self.counter += 1;
        let keys = self.current.as_ref().expect("signing needs a current key");
        sign(frame, keys, self.session, self.counter, false)
    }

    // ---- key management, member side ------------------------------------

    /// Handles a 0x5A frame: from a sender whose hello this unit has, or a
    /// CHALLENGE or KEY_ACK from any sender.
    /// `frame` is the frame as handed on: unsigned, flags cleared.
    /// `mesh_controller` is the unit this one stores as its mesh controller.
    /// `join_from` says how this unit takes the sender's JOIN.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_auth(
        &mut self,
        frame: &[u8],
        verified: bool,
        mesh_controller: DeviceUid,
        join_from: JoinFrom,
        now: Instant,
        out: &mut Vec<Outbound>,
    ) {
        let Some(m) = frame.get(HEADER_LEN..).and_then(AuthMsg::parse) else {
            return;
        };
        let target = m.target();
        let sender = sender_of(frame);
        if let AuthMsg::Challenge { nonce, .. } = &m {
            if self.signs_for.contains(&target) {
                if self.current.is_some() && self.responses.allow(sender, now) {
                    out.push(Outbound {
                        from: Some(target),
                        opcode: AUTH_OPCODE,
                        payload: msg::challenge(auth_op::RESPONSE, sender, nonce),
                        to: sender,
                    });
                }
                return;
            }
        }
        if !(target.is_zero() || target == self.me) {
            return;
        }
        let header = &frame[..HEADER_LEN];
        match m {
            AuthMsg::Challenge { nonce, .. } => {
                if self.current.is_some() && self.responses.allow(sender, now) {
                    out.push(Outbound {
                        from: None,
                        opcode: AUTH_OPCODE,
                        payload: msg::challenge(auth_op::RESPONSE, sender, &nonce),
                        to: sender,
                    });
                }
            }
            AuthMsg::Pair { .. } => {
                let asked = if self.rec.pin.is_none() {
                    let in_no_mesh = mesh_controller.is_zero() && sender != self.me;
                    let asked = in_no_mesh
                        || sender == mesh_controller
                        || Some(sender) == self.expect_pairing;
                    if asked {
                        self.pair_asked_by = Some(sender);
                    }
                    asked
                } else {
                    let moves = self.moves_to(sender, now);
                    if moves {
                        self.hear_mover(sender, now);
                    }
                    moves
                };
                if asked {
                    let public = *self.key_pair().public();
                    out.push(Outbound {
                        from: None,
                        opcode: AUTH_OPCODE,
                        payload: msg::pubkey(sender, self.pair_flags(), &public),
                        to: sender,
                    });
                }
            }
            AuthMsg::Key(k) => self.take_key(sender, header, &k, now, out),
            AuthMsg::Members(p) => self.take_members(sender, header, &p, out),
            AuthMsg::Handover(h) => self.take_handover(sender, header, &h, out),
            AuthMsg::Succession(s) => self.take_succession(sender, header, &s, now, out),
            AuthMsg::KeyAck { epoch, seq, .. } if verified => {
                self.joins.remove(&sender);
                self.events.push(AuthEvent::KeyAck {
                    from: sender,
                    epoch,
                    seq,
                });
            }
            AuthMsg::Pubkey { flags, public, .. } => {
                let joined = self.joins.get(&sender).map(|j| j.public);
                self.events.push(match joined {
                    Some(joined) if joined != public => AuthEvent::PubkeyNotJoined { from: sender },
                    _ => AuthEvent::Pubkey {
                        from: sender,
                        flags,
                        public,
                    },
                });
            }
            AuthMsg::Join {
                flags,
                public,
                other_mesh,
            } => {
                let join = Heard {
                    flags,
                    public,
                    other_mesh,
                };
                self.hear_join(sender, join_from, join, now);
            }
            AuthMsg::PakeReply {
                target,
                flags,
                public,
                share,
                sid,
                tag,
            } if target == self.me => {
                let reply = PakeReply {
                    flags,
                    public,
                    share,
                    sid,
                    tag,
                };
                self.take_pake_reply(sender, &reply, now);
            }
            AuthMsg::MoveRequest { unit, public, .. }
                if target == self.me && self.key_controller() && self.is_member(unit) =>
            {
                self.events.push(AuthEvent::MoveRequest {
                    from: sender,
                    unit,
                    public,
                });
            }
            AuthMsg::MoveReply { flags, grant, .. } if target == self.me => {
                self.take_move_reply(sender, flags, grant);
            }
            AuthMsg::Salt {
                salt, iterations, ..
            } => {
                if let Some(salt) = PasswordSalt::new(salt, iterations) {
                    self.take_salt(sender, target == self.me, salt, now);
                }
            }
            AuthMsg::Carry(page) if target == self.me && carry_shaped(&page) => {
                self.events.push(AuthEvent::Carry {
                    from: sender,
                    frame: CarryFrame {
                        header: header_of(header),
                        page: Box::new(page),
                    },
                });
            }
            AuthMsg::KeyAck { .. }
            | AuthMsg::Response { .. }
            | AuthMsg::MoveRequest { .. }
            | AuthMsg::MoveReply { .. }
            | AuthMsg::MoveGrant { .. }
            | AuthMsg::Carry(_)
            | AuthMsg::ShowCode { .. }
            | AuthMsg::Pake { .. }
            | AuthMsg::PakeReply { .. }
            | AuthMsg::Cancel { .. } => {}
        }
    }

    /// A MOVE_REPLY to this client: an approval counts only when its grant
    /// names the sender as the old controller and this client, with its
    /// public key, as the new one.
    fn take_move_reply(&mut self, sender: DeviceUid, flags: u8, grant: Box<msg::Grant>) {
        let f = msg::grant_fields(&grant);
        let unit = f.unit;
        if flags & msg::MOVE_FLAG_APPROVED == 0 {
            self.events.push(AuthEvent::MoveReply {
                from: sender,
                unit,
                grant: None,
            });
            return;
        }
        let names_me = f.old_controller == sender
            && f.new_controller == self.me
            && self.public() == Some(f.new_controller_public);
        if names_me {
            self.events.push(AuthEvent::MoveReply {
                from: sender,
                unit,
                grant: Some(MoveGrant(grant)),
            });
        }
    }

    fn ack(&self, to: DeviceUid, epoch: u32, seq: u32, out: &mut Vec<Outbound>) {
        out.push(Outbound {
            from: None,
            opcode: AUTH_OPCODE,
            payload: msg::key_ack(to, epoch, seq),
            to,
        });
    }

    /// Takes a KEY. While nothing is pinned, the KEY must be locked under the
    /// claimed pair key. A pinned unit takes its controller's under the
    /// pinned pair key, and one of a controller it moves to under the claimed
    /// pair key.
    fn take_key(
        &mut self,
        sender: DeviceUid,
        header: &[u8],
        k: &msg::LockedKey,
        now: Instant,
        out: &mut Vec<Outbound>,
    ) {
        let Some(mode) = AuthMode::from_wire(k.mode) else {
            return;
        };
        let candidates = match self.rec.pin {
            Some(pin)
                if pin.uid == sender
                    && pin.public == k.controller_public
                    && k.unlock(header, &pin.pair_key).is_some() =>
            {
                self.hear_pinned(now);
                vec![pin.pair_key]
            }
            Some(_) => {
                self.take_moving_key(sender, header, k, mode, now, out);
                return;
            }
            None if self.pair_asked_by == Some(sender) => {
                let me = self.me;
                let keys = self.key_pair();
                match keys.member_pair_keys(sender, &k.controller_public, me) {
                    Some((claimed, _)) => vec![claimed],
                    None => return,
                }
            }
            None => return,
        };
        let Some((pair_key, mesh_key)) = candidates
            .into_iter()
            .find_map(|pk| k.unlock(header, &pk).map(|mesh_key| (pk, mesh_key)))
        else {
            return;
        };
        if self.rec.pin.is_some() {
            if k.seq < self.rec.last_key_seq {
                return;
            }
            if k.seq == self.rec.last_key_seq {
                self.ack(sender, k.epoch, k.seq, out);
                return;
            }
        }
        let mut rec = self.rec.clone();
        rec.pin = Some(Pin {
            uid: sender,
            public: k.controller_public,
            pair_key,
        });
        rec.mode = mode;
        rec.last_key_seq = k.seq;
        let epoch = Epoch {
            number: k.epoch,
            key: mesh_key,
        };
        let current = rec.current.map_or(0, |e| e.number);
        if k.epoch == current && current != 0 {
            rec.current = Some(epoch);
        } else if k.epoch > current {
            if k.activate() {
                rec.current = Some(epoch);
                rec.next = None;
            } else {
                rec.next = Some(epoch);
            }
        }
        if self.rec.pin.is_none() {
            rec.pairing_attempts = 0;
            rec.pairing_locked = false;
            self.locked_until = None;
        }
        self.pair_asked_by = None;
        self.adopt(rec);
        self.persist();
        self.ack(sender, k.epoch, k.seq, out);
    }

    /// A KEY of a controller this pinned unit moves to: under the claimed
    /// pair key it drops the old mesh's keys and pins that controller; under
    /// any other key it counts a wrong code, once per PAIR.
    fn take_moving_key(
        &mut self,
        sender: DeviceUid,
        header: &[u8],
        k: &msg::LockedKey,
        mode: AuthMode,
        now: Instant,
        out: &mut Vec<Outbound>,
    ) {
        if self.mover(sender, now).is_none() || self.pairing_locked(now) {
            return;
        }
        let me = self.me;
        let keys = self.key_pair();
        let Some((claimed, _)) = keys.member_pair_keys(sender, &k.controller_public, me) else {
            return;
        };
        let Some(mesh_key) = k.unlock(header, &claimed) else {
            let first = self
                .mover(sender, now)
                .is_some_and(|s| !std::mem::replace(&mut s.counted, true));
            if first {
                self.count_wrong_code(now);
            }
            return;
        };
        let epoch = Epoch {
            number: k.epoch,
            key: mesh_key,
        };
        let rec = Record {
            secret: self.rec.secret,
            pin: Some(Pin {
                uid: sender,
                public: k.controller_public,
                pair_key: claimed,
            }),
            current: Some(epoch),
            mode,
            last_key_seq: k.seq,
            ..Record::default()
        };
        self.adopt(rec);
        self.pair_asked_by = None;
        self.members_rx = None;
        self.handed_over_from = None;
        self.hear_pinned(now);
        self.moving.clear();
        self.release_until = None;
        self.register_dropped = None;
        self.locked_until = None;
        self.persist();
        self.ack(sender, k.epoch, k.seq, out);
    }

    fn take_members(
        &mut self,
        sender: DeviceUid,
        header: &[u8],
        p: &msg::LockedMembers,
        out: &mut Vec<Outbound>,
    ) {
        let Some(pin) = self.rec.pin.filter(|pin| pin.uid == sender) else {
            return;
        };
        if p.pages == 0 || p.page >= p.pages || usize::from(p.count) > MEMBERS_PER_PAGE {
            return;
        }
        let Some(entries) = p.unlock(header, &pin.pair_key) else {
            return;
        };
        let first = p.seq.wrapping_sub(u32::from(p.page));
        let last = first.wrapping_add(u32::from(p.pages) - 1);
        if last <= self.rec.last_members_seq {
            if last == self.rec.last_members_seq {
                self.ack(sender, self.epoch(), last, out);
            }
            return;
        }
        let batch = match &mut self.members_rx {
            Some(b) if b.first == first && b.pages == p.pages => b,
            slot => slot.insert(MembersBatch {
                first,
                pages: p.pages,
                got: vec![None; usize::from(p.pages)],
            }),
        };
        batch.got[usize::from(p.page)] = Some(entries);
        if batch.got.iter().any(Option::is_none) {
            return;
        }
        let members = batch.got.iter().flatten().flatten().copied().collect();
        self.members_rx = None;
        self.rec.members = members;
        self.rec.last_members_seq = last;
        self.persist();
        self.ack(sender, self.epoch(), last, out);
    }

    fn take_handover(
        &mut self,
        sender: DeviceUid,
        header: &[u8],
        h: &msg::LockedHandover,
        out: &mut Vec<Outbound>,
    ) {
        if self.handed_over_from == Some((sender, h.seq))
            && self.rec.pin.is_some_and(|p| p.uid == h.controller)
        {
            self.ack(sender, self.epoch(), h.seq, out);
            return;
        }
        let Some(pin) = self.rec.pin.filter(|pin| pin.uid == sender) else {
            return;
        };
        if !h.verify(header, &pin.pair_key)
            || h.seq <= self.rec.last_key_seq
            || self.member_public(h.controller) != Some(h.controller_public)
        {
            return;
        }
        let me = self.me;
        let keys = self.key_pair();
        let pair_key = if h.controller == me {
            [0u8; 32]
        } else {
            match keys.pair_key(h.controller, &h.controller_public, me, keys.public(), None) {
                Some(pk) => pk,
                None => return,
            }
        };
        self.rec.pin = Some(Pin {
            uid: h.controller,
            public: h.controller_public,
            pair_key,
        });
        self.rec.last_key_seq = h.seq;
        self.handed_over_from = Some((sender, h.seq));
        self.persist();
        if h.controller == me {
            self.events.push(AuthEvent::HandedOver {
                from: sender,
                seq: h.seq,
            });
        }
        self.ack(sender, self.epoch(), h.seq, out);
    }

    fn take_succession(
        &mut self,
        sender: DeviceUid,
        header: &[u8],
        s: &msg::LockedSuccession,
        now: Instant,
        out: &mut Vec<Outbound>,
    ) {
        let Some(pin) = self.rec.pin else {
            return;
        };
        let quiet = self
            .pinned_heard
            .map_or(now.saturating_duration_since(self.started), |t| {
                now.saturating_duration_since(t)
            });
        if pin.uid == self.me
            || quiet < SUCCESSION_AFTER
            || self.member_public(sender) != Some(s.controller_public)
            || s.seq <= self.rec.last_key_seq
        {
            return;
        }
        let me = self.me;
        let keys = self.key_pair();
        let Some(pair_key) = keys.pair_key(sender, &s.controller_public, me, keys.public(), None)
        else {
            return;
        };
        if !s.verify(header, &pair_key) {
            return;
        }
        self.rec.pin = Some(Pin {
            uid: sender,
            public: s.controller_public,
            pair_key,
        });
        self.rec.last_key_seq = s.seq;
        self.hear_pinned(now);
        self.persist();
        self.ack(sender, self.epoch(), s.seq, out);
    }
}
