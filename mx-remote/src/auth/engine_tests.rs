// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The engine's rules, driven frame by frame: a member engine under test, and
//! a controller of the keys played by hand with the payload builders.

use std::cell::Cell;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::crypto::{EpochKeys, Key, KeyPair, Public};
use super::engine::{AuthEvent, Engine, Outbound, Verdict, PRESENCE_AFTER, SUCCESSION_AFTER};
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
}

impl Controller {
    fn new() -> Self {
        Self {
            keys: KeyPair::from_secret([0x51; 32]),
            seq: 0,
            session: 0xC0FFEE,
            counter: 0,
        }
    }

    fn pair_key(&self, member_public: &Public) -> Key {
        self.keys
            .pair_key(CTRL, self.keys.public(), ME, member_public)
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
            self.engine
                .on_auth(&frame, verified, CTRL, self.now, &mut self.out);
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
                public
            }),
            CTRL
        )]
    );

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
        m.engine.on_auth(&frame, verified, CTRL, m.now, &mut m.out);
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
/// Which key pair that controller holds is not checked: pairing is trust on
/// first use, and the installer comparing fingerprints is what tells the real
/// controller from one sending under its uid.
#[test]
fn an_unpinned_unit_takes_a_key_only_from_the_controller_it_answered() {
    let mut c = Controller::new();
    let mut m = Member::new();
    m.auth(&auth(CTRL, &msg::pair(ME)));
    m.sent();
    let public = m.public();
    let key = c.key(&public, 1, &MESH_KEY, 1, KEY_FLAG_ACTIVATE);
    let mut from_other = key.clone();
    from_other[4..20].copy_from_slice(OTHER.as_bytes());
    m.auth(&from_other);
    assert!(m.engine.record().pin.is_none());
    assert_eq!(m.sent(), vec![]);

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
    for op in [
        auth_op::CHALLENGE,
        auth_op::PUBKEY,
        auth_op::KEY,
        auth_op::MEMBERS,
        auth_op::HANDOVER,
        auth_op::PAIR,
        auth_op::SUCCESSION,
    ] {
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
        new.pair_key(OTHER, new.public(), ME, &public)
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
        .pair_key(OTHER, successor.public(), ME, &public)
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
        .pair_key(OTHER, successor.public(), ME, &public)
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
        .pair_key(OTHER, successor.public(), ME, &public)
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
    m.engine.on_auth(&challenge, false, CTRL, m.now, &mut m.out);
    assert_eq!(m.out, vec![]);

    m.engine.sign_for(DRIVER, true);
    m.engine.on_auth(&challenge, false, CTRL, m.now, &mut m.out);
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
    m.engine.on_auth(&challenge, false, CTRL, m.now, &mut m.out);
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
        m.engine.on_auth(&challenge, false, CTRL, m.now, &mut m.out);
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
    m.engine.on_auth(&ack, true, OTHER, m.now, &mut m.out);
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
        .pair_key(OTHER, &new_public, ME, &public)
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
