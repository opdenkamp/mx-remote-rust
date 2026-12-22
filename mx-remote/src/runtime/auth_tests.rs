// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Frame authentication on running clients: a controller of the keys and a
//! member, each frame one sends handed to the other's receive entry point.

use std::io;
use std::sync::{Arc, Mutex};

use crate::auth::frame::Signed;
use crate::auth::msg::{self, auth_op, AUTH_OPCODE, AUTH_PROTOCOL};
use crate::testing::{fixed_str, uid_n};
use crate::wire::{op, DeviceUid, HEADER_LEN};
use crate::{AuthEvent, AuthMode, AuthStore, KeyControllerState};

use super::tests::Tap;
use super::*;

const FROM: Ipv4Addr = Ipv4Addr::new(10, 8, 8, 9);

#[derive(Debug, Default)]
pub(super) struct MemStore(Mutex<Option<Vec<u8>>>);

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

#[derive(Default)]
struct Events(
    Mutex<Vec<AuthEvent>>,
    Mutex<u32>,
    Mutex<Vec<(Vec<u8>, bool)>>,
);

impl EventHandler for Events {
    fn on_auth(&self, event: AuthEvent) {
        self.0.lock().expect("lock").push(event);
    }

    fn on_reboot_requested(&self, _device: DeviceUid, _request: crate::types::RebootRequest) {
        *self.1.lock().expect("lock") += 1;
    }

    fn on_mesh_frame_auth(
        &self,
        frame: &[u8],
        direction: crate::raw::Direction,
        _endpoint: crate::raw::Endpoint,
        signed: bool,
    ) {
        if direction == crate::raw::Direction::Received {
            self.2.lock().expect("lock").push((frame.to_vec(), signed));
        }
    }
}

impl Events {
    fn take(&self) -> Vec<AuthEvent> {
        std::mem::take(&mut *self.0.lock().expect("lock"))
    }
}

struct Unit {
    remote: Remote,
    tap: Arc<Tap>,
    events: Arc<Events>,
}

impl Unit {
    fn new(n: u8) -> Self {
        Self::with_store(n, Arc::new(MemStore::default()))
    }

    /// A client keeping its record in `store`: a restart, given the store of
    /// one before it.
    fn with_store(n: u8, store: Arc<MemStore>) -> Self {
        Self::with_config(
            n,
            Config {
                auth: Some(store),
                ..Config::default()
            },
        )
    }

    /// A client of `config`, authenticating frames.
    fn with_config(n: u8, config: Config) -> Self {
        let events = Arc::new(Events::default());
        let store = || Arc::new(MemStore::default()) as Arc<dyn AuthStore>;
        let remote = Remote::new(
            Config {
                uid: Some(uid_n(n)),
                auth: Some(config.auth.clone().unwrap_or_else(store)),
                ..config
            },
            Arc::clone(&events) as Arc<dyn EventHandler>,
        )
        .expect("a client");
        let tap = Arc::new(Tap::default());
        let sink = Arc::clone(&tap);
        lock(&remote.shared.tx).set_tap(Arc::new(move |frame: &[u8]| sink.push(frame)));
        Self {
            remote,
            tap,
            events,
        }
    }

    fn uid(&self) -> DeviceUid {
        self.remote.uid()
    }

    /// Hands every frame `from` sent since the last call to this unit.
    fn hear(&self, from: &Unit) -> Vec<Vec<u8>> {
        let frames = from.tap.frames();
        from.tap.clear();
        for f in &frames {
            self.remote.shared.process_datagram(f, FROM);
        }
        frames
    }

    /// Knows `other` from a hello announcing the version that pairs.
    fn knows(&self, other: &Unit) {
        self.knows_with(other, 0);
    }

    /// [`Unit::knows`], from a hello reporting the status bits `features`.
    fn knows_with(&self, other: &Unit, features: u32) {
        self.knows_uid(other.uid(), features);
    }

    /// [`Unit::knows_with`], for a unit only its uid stands for.
    fn knows_uid(&self, other: DeviceUid, features: u32) {
        let mut payload = Vec::new();
        payload.extend_from_slice(&AUTH_PROTOCOL.to_le_bytes());
        fixed_str(&mut payload, "Unit", 16);
        fixed_str(&mut payload, "P9SN12345678", 16);
        fixed_str(&mut payload, "1.0", 16);
        payload.extend_from_slice(&features.to_le_bytes());
        let mut f = b"P8".to_vec();
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(other.as_bytes());
        f.extend_from_slice(&op::SYS_HELLO.0.to_le_bytes());
        f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        f.extend_from_slice(&payload);
        self.remote.shared.process_datagram(&f, FROM);
        // Hearing a new device asks it for its state; that is not under test.
        self.tap.clear();
    }
}

fn auth_op_of(frame: &[u8]) -> Option<(u8, bool)> {
    let signed = Signed::parse(frame);
    let stamp = u16::from_le_bytes([frame[2], frame[3]]) & 0x3FFF;
    let opcode = u16::from_le_bytes([frame[20], frame[21]]);
    (opcode == AUTH_OPCODE && stamp == AUTH_PROTOCOL).then(|| (frame[HEADER_LEN], signed.is_some()))
}

#[test]
fn a_member_pairs_with_a_controller_of_the_keys() {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    ctrl.knows(&member);
    member.knows(&ctrl);
    member.remote.set_mesh_controller(ctrl.uid());

    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC0; 32];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Off,
            vec![(ctrl.uid(), ctrl_public)],
        ))
        .expect("auth");
    ctrl.events.take();

    // PAIR, answered with PUBKEY.
    let _ = ctrl.remote.auth_send_pair(member.uid());
    assert_eq!(
        auth_op_of(&ctrl.tap.frames()[0]),
        Some((auth_op::PAIR, false))
    );
    let sent = member.hear(&ctrl);
    assert_eq!(sent.len(), 1);
    ctrl.hear(&member);
    let events = ctrl.events.take();
    let Some(AuthEvent::Pubkey { from, public, .. }) = events.first().cloned() else {
        panic!("no PUBKEY: {events:?}");
    };
    assert_eq!(from, member.uid());

    // KEY, answered with a signed KEY_ACK, which the controller cannot yet
    // verify: an unknown session is challenged first.
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    let acks = member.tap.frames();
    assert_eq!(
        acks.iter().map(|f| auth_op_of(f)).collect::<Vec<_>>(),
        [Some((auth_op::KEY_ACK, true))]
    );
    let status = member.remote.auth_status().expect("status");
    assert_eq!((status.epoch, status.mode), (1, AuthMode::Signing));
    assert_eq!(status.key_id, Some(crate::auth_key_id(&mesh_key)));
    assert_eq!(status.controller.map(|c| c.uid), Some(ctrl.uid()));

    ctrl.hear(&member);
    assert_eq!(ctrl.events.take(), vec![]);
    let challenge = ctrl.tap.frames();
    assert_eq!(auth_op_of(&challenge[0]), Some((auth_op::CHALLENGE, false)));

    // The member answers the challenge; the controller learns its session and
    // asks for its state with a discover naming it.
    member.hear(&ctrl);
    assert_eq!(
        member
            .tap
            .frames()
            .iter()
            .map(|f| auth_op_of(f))
            .collect::<Vec<_>>(),
        [Some((auth_op::RESPONSE, true))]
    );
    ctrl.hear(&member);
    let discover = ctrl.tap.frames();
    assert_eq!(
        u16::from_le_bytes([discover[0][20], discover[0][21]]),
        op::SYS_DISCOVER.0
    );
    assert_eq!(&discover[0][HEADER_LEN..], member.uid().as_bytes());
    assert_eq!(
        ctrl.events.take(),
        [AuthEvent::Learnt { peer: member.uid() }]
    );
    ctrl.tap.clear();

    // The KEY again, byte for byte: re-acked, and this ack verifies.
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    ctrl.hear(&member);
    assert_eq!(
        ctrl.events.take(),
        vec![AuthEvent::KeyAck {
            from: member.uid(),
            epoch: 1,
            seq: 1
        }]
    );
}

#[test]
fn a_keyed_client_announces_the_pairing_version_and_signs_its_hello() {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    member.knows(&ctrl);
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let member_public = member.remote.auth_public_key().expect("auth");

    member.remote.shared.announce();
    let hello = member.tap.frames();
    assert_eq!(hello.len(), 1, "{:?}", member.tap.opcodes());
    assert_eq!(
        u16::from_le_bytes([hello[0][24], hello[0][25]]),
        AUTH_PROTOCOL
    );
    member.tap.clear();

    // Keyed by hand: the controller pins itself, and the member is told it.
    let mesh_key = [0xC0; 32];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)],
        ))
        .expect("auth");
    member.remote.set_mesh_controller(ctrl.uid());
    ctrl.knows(&member);
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(&ctrl);
    member.tap.clear();
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &member_public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    member.tap.clear();

    member.remote.shared.announce();
    let hello = member.tap.frames();
    assert_eq!(hello.len(), 2, "a signed hello and its plain copy");
    assert!(Signed::parse(&hello[0]).is_some());
    assert!(Signed::parse(&hello[1]).is_none());
    assert_eq!(&hello[0][..2], b"P8");
}

#[test]
fn a_payload_too_long_to_sign_is_refused() {
    let unit = Unit::new(10);
    let err = unit
        .remote
        .shared
        .send(&Addressee::Broadcast, op::THIRD_PARTY, &[0; 1421]);
    assert!(
        matches!(
            err,
            Err(SendError::PayloadTooLong {
                len: 1421,
                max: 1420
            })
        ),
        "{err:?}"
    );
    assert!(unit.tap.frames().is_empty());
    let _ = unit
        .remote
        .shared
        .send(&Addressee::Broadcast, op::THIRD_PARTY, &[0; 1420]);
    assert_eq!(unit.tap.frames().len(), 1);
}

/// In enforced mode a plain frame carries no management or controller
/// authority: the mesh controller's plain reboot of this client is not taken.
/// In signing mode it is, as it always was.
#[test]
fn enforced_mode_withholds_authority_from_a_plain_frame() {
    for (mode, taken) in [(AuthMode::Signing, 1), (AuthMode::Enforced, 0)] {
        let ctrl = Unit::new(10);
        let member = Unit::new(30);
        let stranger = Unit::new(50);
        member.knows(&ctrl);
        member.knows(&stranger);
        ctrl.knows(&member);
        member.remote.set_mesh_controller(ctrl.uid());
        let member_public = member.remote.auth_public_key().expect("auth");
        let mesh_key = [0xC0; 32];
        ctrl.remote
            .auth_set_key_controller(&KeyControllerState::new((1, mesh_key), mode, vec![]))
            .expect("auth");
        let _ = ctrl.remote.auth_send_pair(member.uid());
        member.hear(&ctrl);
        let key = ctrl
            .remote
            .auth_build_key(
                member.uid(),
                &member_public,
                claimed(&ctrl, &member).as_ref(),
                1,
                &mesh_key,
                mode,
                true,
                1,
            )
            .expect("key");
        let _ = ctrl.remote.auth_send(&key);
        member.hear(&ctrl);
        assert_eq!(member.remote.auth_status().map(|s| s.mode), Some(mode));

        // The stranger, not keyed, is the mesh controller this client follows.
        member.remote.set_mesh_controller(stranger.uid());
        let _ = stranger.remote.shared.send(
            &Addressee::Broadcast,
            op::SYS_REBOOT,
            member.uid().as_bytes(),
        );
        member.hear(&stranger);
        assert_eq!(*member.events.1.lock().expect("lock"), taken, "{mode:?}");
    }
}

/// The mesh tap hands a relaying caller each frame as it would have arrived
/// unsigned, with whether it verified, and never one that failed.
#[test]
fn the_mesh_tap_hands_on_frames_unsigned() {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    member.knows(&ctrl);
    ctrl.knows(&member);
    member.remote.set_mesh_controller(ctrl.uid());
    let member_public = member.remote.auth_public_key().expect("auth");
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC0; 32];
    let members = vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            members,
        ))
        .expect("auth");
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(&ctrl);
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &member_public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    member.tap.clear();

    // Learn the controller's session: its first signed frame is challenged.
    let deliver = |f: &[u8]| {
        member
            .remote
            .shared
            .receive_on(f, FROM, Path::Multicast, Some(Path::Multicast))
    };
    let ping = |unit: &Unit| {
        let _ = unit
            .remote
            .shared
            .send(&Addressee::Broadcast, op::SYS_PING, &[]);
        let f = unit.tap.frames();
        unit.tap.clear();
        f
    };
    for f in ping(&ctrl) {
        deliver(&f);
    }
    for f in member.tap.frames() {
        ctrl.remote.shared.process_datagram(&f, FROM);
    }
    member.tap.clear();
    for f in ctrl.tap.frames() {
        deliver(&f);
    }
    ctrl.tap.clear();
    member.events.2.lock().expect("lock").clear();

    let signed = ping(&ctrl);
    assert!(Signed::parse(&signed[0]).is_some());
    deliver(&signed[0]);
    let tapped = std::mem::take(&mut *member.events.2.lock().expect("lock"));
    assert_eq!(tapped.len(), 1, "{tapped:?}");
    assert!(tapped[0].1, "verified");
    assert!(Signed::parse(&tapped[0].0).is_none(), "handed on unsigned");
    assert_eq!(
        tapped[0].0.len(),
        signed[0].len() - crate::auth::frame::TRAILER_LEN
    );

    let mut forged = ping(&ctrl).remove(0);
    let last = forged.len() - 1;
    forged[last] ^= 1;
    deliver(&forged);
    assert!(
        member.events.2.lock().expect("lock").is_empty(),
        "a forged frame was tapped"
    );

    let stranger = Unit::new(50);
    member.knows(&stranger);
    member.events.2.lock().expect("lock").clear();
    for f in ping(&stranger) {
        deliver(&f);
    }
    let tapped = std::mem::take(&mut *member.events.2.lock().expect("lock"));
    assert_eq!(tapped.iter().map(|t| t.1).collect::<Vec<_>>(), [false]);
}

/// A frame the controller relays for an authenticated driver is challenged
/// under the driver's uid, answered by the controller, and verifies after.
#[test]
fn a_relayed_driver_frame_verifies_once_its_session_is_learnt() {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    let driver = uid_n(90);
    member.knows(&ctrl);
    ctrl.knows(&member);
    member.remote.set_mesh_controller(ctrl.uid());
    let member_public = member.remote.auth_public_key().expect("auth");
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC0; 32];
    let members = vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            members,
        ))
        .expect("auth");
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(&ctrl);
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &member_public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    member.tap.clear();

    let mut ping = b"P8".to_vec();
    ping.extend_from_slice(&0x2Au16.to_le_bytes());
    ping.extend_from_slice(driver.as_bytes());
    ping.extend_from_slice(&op::SYS_PING.0.to_le_bytes());
    ping.extend_from_slice(&0u16.to_le_bytes());

    assert!(matches!(
        ctrl.remote
            .auth_send_raw(&ping, crate::raw::RawEndpoints::Both),
        Err(SendError::InvalidFrame)
    ));
    ctrl.remote.auth_sign_for(driver, true);
    let _ = ctrl
        .remote
        .auth_send_raw(&ping, crate::raw::RawEndpoints::Both);
    let relayed = ctrl.tap.frames();
    assert_eq!(relayed.len(), 1);
    assert_eq!(Signed::parse(&relayed[0]).map(|s| s.sender()), Some(driver));

    // Unknown session: the member challenges the driver's uid.
    member.hear(&ctrl);
    let challenge = member.tap.frames();
    assert_eq!(auth_op_of(&challenge[0]), Some((auth_op::CHALLENGE, false)));
    assert_eq!(&challenge[0][24 + 4..24 + 20], driver.as_bytes());
    assert_eq!(member.remote.auth_last_verified(driver), None);

    // The controller answers for the driver, under its uid.
    ctrl.hear(&member);
    let response = ctrl.tap.frames();
    assert_eq!(auth_op_of(&response[0]), Some((auth_op::RESPONSE, true)));
    assert_eq!(&response[0][4..20], driver.as_bytes());
    member.hear(&ctrl);
    assert!(member.remote.auth_last_verified(driver).is_some());
}

/// A frame the controller relays under its own uid is signed in its own
/// session, next in its own counter, and verifies at a member as the
/// controller's own frames do.
#[test]
fn an_own_raw_frame_is_signed_in_this_clients_session() {
    let ctrl = Unit::new(11);
    let member = Unit::new(31);
    member.knows(&ctrl);
    ctrl.knows(&member);
    member.remote.set_mesh_controller(ctrl.uid());
    let member_public = member.remote.auth_public_key().expect("auth");
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC1; 32];
    let members = vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            members,
        ))
        .expect("auth");
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(&ctrl);
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &member_public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    member.tap.clear();
    ctrl.tap.clear();

    let _ = ctrl.remote.ping(member.uid());
    let own = ctrl.tap.frames();
    let own = Signed::parse(&own[0]).expect("the controller's ping is signed");
    ctrl.tap.clear();

    let mut ping = b"P8".to_vec();
    ping.extend_from_slice(&0x2Au16.to_le_bytes());
    ping.extend_from_slice(ctrl.uid().as_bytes());
    ping.extend_from_slice(&op::SYS_PING.0.to_le_bytes());
    ping.extend_from_slice(&16u16.to_le_bytes());
    ping.extend_from_slice(member.uid().as_bytes());
    let _ = ctrl
        .remote
        .send_own_raw(&ping, crate::raw::RawEndpoints::Both);
    let relayed = ctrl.tap.frames();
    assert_eq!(relayed.len(), 1, "a signed frame goes without a plain copy");
    let signed = Signed::parse(&relayed[0]).expect("the relayed ping is signed");
    assert_eq!(signed.sender(), ctrl.uid());
    assert_eq!(signed.session(), own.session());
    assert_eq!(signed.counter(), own.counter() + 1);
}

/// Every 0x5A op among `frames`, and whether each was signed.
fn auth_ops(frames: &[Vec<u8>]) -> Vec<(u8, bool)> {
    frames.iter().filter_map(|f| auth_op_of(f)).collect()
}

/// A controller of the keys restarts and resends a KEY before it has heard
/// the member's hello. The member signs under a session the controller has
/// not learnt, and drops the controller's signed frames until it has learnt
/// the controller's: each side's CHALLENGE has to be answered by a side that
/// holds no hello of the other, and then the KEY's next resend is acked.
#[test]
fn a_restarted_controller_is_reacked_before_it_hears_the_members_hello() {
    let store = Arc::new(MemStore::default());
    let ctrl = Unit::with_store(10, Arc::clone(&store));
    let member = Unit::new(30);
    ctrl.knows(&member);
    member.knows(&ctrl);
    member.remote.set_mesh_controller(ctrl.uid());
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC0; 32];
    let state = KeyControllerState::new(
        (1, mesh_key),
        AuthMode::Signing,
        vec![(ctrl.uid(), ctrl_public)],
    );
    ctrl.remote.auth_set_key_controller(&state).expect("auth");
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(&ctrl);
    ctrl.hear(&member);
    let Some(AuthEvent::Pubkey { public, .. }) = ctrl.events.take().last().cloned() else {
        panic!("no PUBKEY");
    };
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &public,
            claimed(&ctrl, &member).as_ref(),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    assert_eq!(member.remote.auth_status().expect("status").epoch, 1);
    member.tap.clear();
    drop(ctrl);

    // The restart: the same record, no device known.
    let ctrl = Unit::with_store(10, store);
    assert_eq!(ctrl.remote.auth_status().expect("status").epoch, 1);
    ctrl.tap.clear();

    // The KEY again: acked under the member's session, which is challenged.
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    ctrl.hear(&member);
    assert_eq!(auth_ops(&ctrl.tap.frames()), [(auth_op::CHALLENGE, false)]);
    member.hear(&ctrl);
    assert_eq!(auth_ops(&member.tap.frames()), [(auth_op::RESPONSE, true)]);
    ctrl.hear(&member);
    assert_eq!(
        ctrl.events.take(),
        [AuthEvent::Learnt { peer: member.uid() }]
    );

    // Its signed discover is from a session the member has not learnt: the
    // member challenges, and the controller, which holds no hello of it,
    // answers.
    member.hear(&ctrl);
    assert_eq!(
        auth_ops(&member.tap.frames()),
        [(auth_op::CHALLENGE, false)]
    );
    ctrl.hear(&member);
    assert_eq!(auth_ops(&ctrl.tap.frames()), [(auth_op::RESPONSE, true)]);
    member.hear(&ctrl);
    assert_eq!(
        member.events.take().last(),
        Some(&AuthEvent::Learnt { peer: ctrl.uid() })
    );
    member.tap.clear();

    // The next resend is acked, and the ack counts.
    let _ = ctrl.remote.auth_send(&key);
    member.hear(&ctrl);
    ctrl.hear(&member);
    assert_eq!(
        ctrl.events.take(),
        [AuthEvent::KeyAck {
            from: member.uid(),
            epoch: 1,
            seq: 1
        }]
    );
    assert!(ctrl.remote.device(member.uid()).is_none(), "no hello yet");
}

/// A first hello from a peer, and one after it went offline, are reported;
/// a hello from a peer heard all along is not.
#[test]
fn a_peers_hello_is_reported_when_it_is_first_heard() {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    ctrl.knows(&member);
    assert_eq!(
        ctrl.events.take(),
        [AuthEvent::Heard { peer: member.uid() }]
    );
    ctrl.knows(&member);
    assert_eq!(ctrl.events.take(), []);
    ctrl.remote.shared.mutate(|state, _| {
        let device = state.device_mut(member.uid()).expect("known");
        device.last_ping -= std::time::Duration::from_secs(3600);
    });
    ctrl.knows(&member);
    assert_eq!(
        ctrl.events.take(),
        [AuthEvent::Heard { peer: member.uid() }]
    );
}

// ---- admission ---------------------------------------------------------------

/// A controller of the keys and an unpinned member it knows, ready for a PAIR.
fn admission() -> (Unit, Unit, [u8; 32]) {
    let ctrl = Unit::new(10);
    let member = Unit::new(30);
    member.knows(&ctrl);
    ctrl.knows(&member);
    member.remote.set_mesh_controller(ctrl.uid());
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mesh_key = [0xC0; 32];
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            vec![(ctrl.uid(), ctrl_public)],
        ))
        .expect("auth");
    ctrl.events.take();
    (ctrl, member, mesh_key)
}

/// A KEY heard on both endpoints reaches the member's engine once: the
/// copy is dropped before it is handled, so it is acked once.
#[test]
fn a_key_heard_on_both_endpoints_is_acked_once() {
    let (ctrl, member, mesh_key) = admission();
    let code = member
        .remote
        .auth_claim_code()
        .expect("auth")
        .expect("code");
    let (_, public) = pubkey(&ctrl, &member);
    let claimed = ctrl
        .remote
        .auth_claimed_pair_key(member.uid(), &public, &code)
        .expect("pair key");
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            &public,
            Some(&claimed),
            1,
            &mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    let frames = ctrl.tap.frames();
    ctrl.tap.clear();
    for path in [crate::wire::Path::Multicast, crate::wire::Path::Broadcast] {
        for f in &frames {
            member
                .remote
                .shared
                .process_datagram_on(f, FROM, Some(path));
        }
    }
    let acks = auth_ops(&member.tap.frames())
        .into_iter()
        .filter(|op| *op == (auth_op::KEY_ACK, true))
        .count();
    assert_eq!(acks, 1);
}

/// A 0x5A frame to a unit whose hello reports a multicast fault goes by both
/// endpoints, as every frame for one unit alone does.
#[test]
fn an_auth_frame_to_a_multicast_fault_goes_both_ways() {
    let (ctrl, member, _) = admission();
    let sent_on = |ctrl: &Unit| {
        let request = ctrl
            .remote
            .auth_build_move_request(member.uid(), uid_n(31))
            .expect("request");
        let _ = ctrl.remote.auth_send(&request);
        *lock(&ctrl.remote.shared.tx).sent_on.last().expect("sent")
    };
    assert_eq!(sent_on(&ctrl), crate::wire::Endpoints::Broadcast);
    let fault = crate::wire::DeviceFeature::STATUS_MCAST_FAULT.bits();
    ctrl.knows_with(&member, fault);
    assert_eq!(sent_on(&ctrl), crate::wire::Endpoints::Both);
}

/// The PUBKEY `member` answers the controller's PAIR with.
fn pubkey(ctrl: &Unit, member: &Unit) -> (crate::PairFlags, [u8; 32]) {
    let _ = ctrl.remote.auth_send_pair(member.uid());
    member.hear(ctrl);
    ctrl.hear(member);
    match ctrl.events.take()[..] {
        [AuthEvent::Pubkey { flags, public, .. }] => (flags, public),
        ref other => panic!("no PUBKEY: {other:?}"),
    }
}

/// A KEY under the pair key `pairing` gives, sent to `member`; whether it
/// was acked.
fn keyed(
    ctrl: &Unit,
    member: &Unit,
    public: &[u8; 32],
    mesh_key: &[u8; 32],
    pairing: crate::Pairing,
) -> bool {
    let claimed = pairing.code().map(|code| {
        ctrl.remote
            .auth_claimed_pair_key(member.uid(), public, code)
            .expect("pair key")
    });
    let key = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            public,
            claimed.as_ref(),
            1,
            mesh_key,
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let _ = ctrl.remote.auth_send(&key);
    member.hear(ctrl);
    member
        .tap
        .frames()
        .iter()
        .any(|f| auth_op_of(f) == Some((auth_op::KEY_ACK, true)))
}

/// The installer reads the code off the member and enters it on the
/// controller: the member requires it, and pairs under the claimed key.
#[test]
fn a_member_pairs_with_its_claim_code() {
    let (ctrl, member, mesh_key) = admission();
    let code = member
        .remote
        .auth_claim_code()
        .expect("auth")
        .expect("unpinned");
    assert_eq!(
        member.remote.auth_status().and_then(|s| s.claim_code),
        Some(code)
    );
    let (flags, public) = pubkey(&ctrl, &member);
    assert!(flags.claim && !flags.open);
    assert_eq!(flags.pairing(None), crate::Pairing::NeedsCode);

    let wrong: crate::ClaimCode = "0000-0000-0000-0000".parse().expect("a code");
    assert!(!keyed(
        &ctrl,
        &member,
        &public,
        &mesh_key,
        flags.pairing(Some(wrong))
    ));
    assert!(!keyed(
        &ctrl,
        &member,
        &public,
        &mesh_key,
        crate::Pairing::Unclaimed
    ));
    assert!(keyed(
        &ctrl,
        &member,
        &public,
        &mesh_key,
        flags.pairing(Some(code))
    ));
    let status = member.remote.auth_status().expect("status");
    assert_eq!(status.epoch, 1);

    // MEMBERS and HANDOVER go under the same claimed key, stored.
    let claimed = ctrl
        .remote
        .auth_claimed_pair_key(member.uid(), &public, &code)
        .expect("pair key");
    let claimed = crate::PairKey::from_bytes(*claimed.as_bytes());
    let successor = Unit::new(50);
    let successor_public = successor.remote.auth_public_key().expect("auth");
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let list = [
        (ctrl.uid(), ctrl_public),
        (member.uid(), public),
        (successor.uid(), successor_public),
    ];
    for page in ctrl
        .remote
        .auth_build_members(member.uid(), &public, Some(&claimed), 2, &list)
        .expect("members")
    {
        let _ = ctrl.remote.auth_send(&page);
    }
    member.hear(&ctrl);
    assert_eq!(member.remote.auth_status().expect("status").peers.len(), 3);
    let handover = ctrl
        .remote
        .auth_build_handover(
            member.uid(),
            &public,
            Some(&claimed),
            successor.uid(),
            &successor_public,
            3,
        )
        .expect("handover");
    let _ = ctrl.remote.auth_send(&handover);
    member.hear(&ctrl);
    let status = member.remote.auth_status().expect("status");
    assert_eq!(status.controller.map(|c| c.uid), Some(successor.uid()));
    assert!(status.claim_code.is_some(), "kept, to move");
    assert!(matches!(
        member.remote.auth_send_join(),
        Err(ControlError::InvalidRequest(_))
    ));
}

/// A unit sends JOIN; the mesh controller lists it until rejected, and sends
/// SHOW_CODE on request.
#[test]
fn a_mesh_controller_lists_join_requests() {
    let (ctrl, member, _) = admission();
    let _ = member.remote.auth_send_join();
    ctrl.hear(&member);
    assert_eq!(
        ctrl.remote.auth_joins(),
        vec![],
        "not yet a mesh controller"
    );

    ctrl.remote.set_mesh_controller(ctrl.uid());
    let _ = member.remote.auth_send_join();
    let join = member.tap.frames();
    assert_eq!(auth_ops(&join), vec![(auth_op::JOIN, false)]);
    ctrl.hear(&member);
    let public = member.remote.auth_public_key().expect("auth");
    let joins = ctrl.remote.auth_joins();
    assert_eq!(joins.len(), 1);
    assert_eq!((joins[0].uid, joins[0].public), (member.uid(), public));
    assert!(joins[0].flags.claim);
    assert_eq!(
        ctrl.events.take(),
        vec![
            AuthEvent::Join {
                peer: member.uid(),
                flags: joins[0].flags,
                public,
                other_mesh: None,
            },
            AuthEvent::JoinHeard {
                peer: member.uid(),
                flags: joins[0].flags,
                public,
                other_mesh: None,
            }
        ]
    );

    // A mesh member's request is not listed, nor taken.
    lock(&ctrl.remote.shared.state)
        .device_mut(member.uid())
        .expect("known")
        .set_mesh_master(ctrl.uid(), false, 0, &mut Vec::new());
    assert_eq!(ctrl.remote.auth_joins(), vec![]);
    let _ = ctrl.remote.auth_reject_join(member.uid());
    let _ = ctrl.remote.auth_send_show_code(member.uid());
    assert_eq!(
        auth_ops(&ctrl.tap.frames()),
        vec![(auth_op::SHOW_CODE, false)]
    );
    assert!(matches!(
        ctrl.remote.auth_reject_join(uid_n(99)),
        Err(ControlError::InvalidRequest(_))
    ));
}

/// A pinned JOIN lists the unit with the controller whose keys it holds.
#[test]
fn a_pinned_join_names_the_other_mesh() {
    let (ctrl, member, _) = admission();
    ctrl.remote.set_mesh_controller(ctrl.uid());
    let public = member.remote.auth_public_key().expect("auth");
    let join = crate::auth::msg::join(crate::PairFlags::from_wire(0x0D), &public, Some(uid_n(42)));
    let mut datagram = crate::auth::msg::plain_header(member.uid(), join.len()).to_vec();
    datagram.extend_from_slice(&join);
    ctrl.remote.shared.process_datagram(&datagram, FROM);

    let joins = ctrl.remote.auth_joins();
    assert_eq!(joins.len(), 1);
    assert_eq!(joins[0].other_mesh, Some(uid_n(42)));
    assert!(joins[0].flags.pinned);
    let events = ctrl.events.take();
    assert!(
        matches!(
            events[..],
            [
                AuthEvent::Join { other_mesh: Some(a), .. },
                AuthEvent::JoinHeard { other_mesh: Some(b), .. },
            ] if a == uid_n(42) && b == uid_n(42)
        ),
        "{events:?}"
    );
}

/// A mesh controller hears a JOIN from its member but does not list it.
#[test]
fn a_join_from_a_mesh_member_is_heard_not_listed() {
    let (ctrl, member, _) = admission();
    ctrl.remote.set_mesh_controller(ctrl.uid());
    lock(&ctrl.remote.shared.state)
        .device_mut(member.uid())
        .expect("known")
        .set_mesh_master(ctrl.uid(), false, 0, &mut Vec::new());
    let _ = member.remote.auth_send_join();
    ctrl.hear(&member);
    let events = ctrl.events.take();
    assert!(
        matches!(events[..], [AuthEvent::JoinHeard { peer, .. }] if peer == member.uid()),
        "{events:?}"
    );
    assert_eq!(ctrl.remote.auth_joins(), vec![]);
    lock(&ctrl.remote.shared.state)
        .device_mut(member.uid())
        .expect("known")
        .set_mesh_master(uid_n(99), false, 0, &mut Vec::new());
    assert_eq!(ctrl.remote.auth_joins(), vec![]);
}

/// The claimed pair key `ctrl` stores for `member`, from the code the
/// installer read off it.
fn claimed(ctrl: &Unit, member: &Unit) -> Option<crate::PairKey> {
    let code = member.remote.auth_claim_code().expect("auth")?;
    let public = member.remote.auth_public_key().expect("auth");
    Some(
        ctrl.remote
            .auth_claimed_pair_key(member.uid(), &public, &code)
            .expect("pair key"),
    )
}

/// A unit showing pairing codes, played by hand: its answer to `pake` under
/// the code it shows, as the datagram it sends, and the pair key it agreed.
fn otp_answer(
    ctrl: &Unit,
    unit_uid: DeviceUid,
    unit: &crate::auth::crypto::KeyPair,
    pake: &[u8],
    shown: &[u8],
) -> (Vec<u8>, [u8; 32]) {
    let ci = crate::auth::engine::pake_ci(ctrl.uid(), unit_uid);
    pake_answer(ctrl, unit_uid, unit, pake, (shown, &ci), 0x0D)
}

/// A unit's answer to `pake` under the run's PRS and CI, `run`, with its
/// `flags`, as the datagram it sends, and the pair key it agreed.
fn pake_answer(
    ctrl: &Unit,
    unit_uid: DeviceUid,
    unit: &crate::auth::crypto::KeyPair,
    pake: &[u8],
    (prs, ci): (&[u8], &[u8]),
    flags: u8,
) -> (Vec<u8>, [u8; 32]) {
    use crate::auth::cpace;
    use crate::auth::msg::{self, AuthMsg};
    let Some(AuthMsg::Pake {
        sid, public, share, ..
    }) = AuthMsg::parse(pake)
    else {
        panic!("a PAKE");
    };
    let flags = crate::PairFlags::from_wire(flags);
    let scalar = [0x62; 32];
    let g = cpace::calculate_generator(prs, ci, &sid);
    let yb = cpace::scalar_mult(&scalar, &g);
    let k = cpace::secret_point(&scalar, &share).expect("not low order");
    let mut ad_b = unit.public().to_vec();
    ad_b.push(flags.to_wire());
    let isk = cpace::isk(&sid, &k, &share, &public, &yb, &ad_b);
    let tag = crate::auth::crypto::pake_tag(&isk);
    let reply = msg::pake_reply(ctrl.uid(), flags.to_wire(), unit.public(), &yb, &sid, &tag);
    let mut datagram = msg::plain_header(unit_uid, reply.len()).to_vec();
    datagram.extend_from_slice(&reply);
    let key = unit.pake_pair_key(&public, &isk).expect("pair key");
    (datagram, key)
}

/// The installer types the code the unit shows: the controller's PAKE agrees
/// the pair key, and the KEY it builds under that key unlocks on the unit. A
/// mistyped code is reported at once.
#[test]
fn a_unit_pairs_by_its_pairing_code() {
    let (ctrl, member, _) = admission();
    let unit = crate::auth::crypto::KeyPair::from_secret([0x61; 32]);
    let typed: crate::PairingCode = "042917".parse().expect("a code");

    let pake = ctrl
        .remote
        .auth_build_pake(member.uid(), unit.public(), &typed)
        .expect("a run");
    assert_eq!(pake.to, member.uid());
    let _ = ctrl.remote.auth_send(&pake);
    assert_eq!(auth_ops(&ctrl.tap.frames()), vec![(auth_op::PAKE, false)]);
    ctrl.tap.clear();

    let (reply, unit_key) = otp_answer(&ctrl, member.uid(), &unit, &pake.payload, b"042917");
    ctrl.remote.shared.process_datagram(&reply, FROM);
    let key = match ctrl.events.take()[..] {
        [AuthEvent::PakeAgreed { from, key, flags }] => {
            assert_eq!(from, member.uid());
            assert!(flags.otp && flags.claim && flags.screen);
            key
        }
        ref other => panic!("no agreement: {other:?}"),
    };
    assert_eq!(key.as_bytes(), &unit_key);

    let frame = ctrl
        .remote
        .auth_build_key(
            member.uid(),
            unit.public(),
            Some(&key),
            1,
            &[0xC0; 32],
            AuthMode::Signing,
            true,
            1,
        )
        .expect("key");
    let Some(crate::auth::msg::AuthMsg::Key(k)) = crate::auth::msg::AuthMsg::parse(&frame.payload)
    else {
        panic!("a KEY");
    };
    let header = crate::auth::msg::plain_header(ctrl.uid(), frame.payload.len());
    assert_eq!(k.unlock(&header, &unit_key), Some([0xC0; 32]));

    let pake = ctrl
        .remote
        .auth_build_pake(member.uid(), unit.public(), &typed)
        .expect("a run");
    let (reply, _) = otp_answer(&ctrl, member.uid(), &unit, &pake.payload, b"042918");
    ctrl.remote.shared.process_datagram(&reply, FROM);
    assert_eq!(
        ctrl.events.take(),
        vec![AuthEvent::WrongCode { from: member.uid() }]
    );

    assert!(matches!(
        ctrl.remote.auth_build_pake(member.uid(), &[0; 32], &typed),
        Err(ControlError::InvalidRequest(_))
    ));
    let _ = ctrl.remote.auth_send_cancel(member.uid());
    assert_eq!(auth_ops(&ctrl.tap.frames()), vec![(auth_op::CANCEL, false)]);
}

/// A paired member and the controller of another mesh, which knows it.
fn moving() -> (Unit, Unit, Unit, crate::ClaimCode) {
    let (ctrl, member, mesh_key) = admission();
    let code = member
        .remote
        .auth_claim_code()
        .expect("auth")
        .expect("a code");
    let (flags, public) = pubkey(&ctrl, &member);
    assert!(keyed(
        &ctrl,
        &member,
        &public,
        &mesh_key,
        flags.pairing(Some(code))
    ));
    let other = Unit::new(60);
    other.knows(&member);
    member.knows(&other);
    let other_public = other.remote.auth_public_key().expect("auth");
    other
        .remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, [0xD0; 32]),
            AuthMode::Signing,
            vec![(other.uid(), other_public)],
        ))
        .expect("auth");
    other.events.take();
    member.events.take();
    (ctrl, member, other, code)
}

/// The installer enters a pinned unit's claim code on another mesh's
/// controller: it answers that PAIR with PINNED, and its KEY moves it.
#[test]
fn a_pinned_unit_moves_with_its_claim_code() {
    let (ctrl, member, other, code) = moving();
    let (flags, public) = pubkey(&other, &member);
    assert!(flags.pinned && flags.claim);
    assert_eq!(flags.pairing(None), crate::Pairing::NeedsCode);
    assert!(!keyed(
        &other,
        &member,
        &public,
        &[0xD0; 32],
        crate::Pairing::Unclaimed
    ));
    assert!(keyed(
        &other,
        &member,
        &public,
        &[0xD0; 32],
        flags.pairing(Some(code))
    ));
    let status = member.remote.auth_status().expect("status");
    let pinned = status.controller.map(|c| c.uid);
    assert_eq!(pinned, Some(other.uid()));
    assert_ne!(pinned, Some(ctrl.uid()));
}

/// Ten wrong codes lock pairing with another controller; the installer ends
/// the lock.
#[test]
fn wrong_codes_lock_moving_until_unlocked() {
    let (_ctrl, member, other, code) = moving();
    let wrong: crate::ClaimCode = "0000-0000-0000-0000".parse().expect("a code");
    for _ in 0..10 {
        let (flags, public) = pubkey(&other, &member);
        assert!(!keyed(
            &other,
            &member,
            &public,
            &[0xD0; 32],
            flags.pairing(Some(wrong))
        ));
    }
    let lock = member
        .remote
        .auth_status()
        .expect("status")
        .pairing_lock_left;
    assert!(
        lock.is_some_and(|l| l > Duration::from_secs(590)),
        "{lock:?}"
    );
    let _ = other.remote.auth_send_pair(member.uid());
    member.hear(&other);
    assert!(member.tap.frames().is_empty(), "locked: no PUBKEY");

    member.remote.auth_unlock_pairing().expect("auth");
    assert_eq!(
        member
            .remote
            .auth_status()
            .expect("status")
            .pairing_lock_left,
        None
    );
    let (flags, public) = pubkey(&other, &member);
    assert!(keyed(
        &other,
        &member,
        &public,
        &[0xD0; 32],
        flags.pairing(Some(code))
    ));
}

/// The controller's UNREGISTER, then following no mesh controller, releases
/// the member's keys: it asks to join again as a new unit.
#[test]
fn an_unregistered_member_releases_its_keys() {
    let (ctrl, member, _other, _code) = moving();
    member.remote.set_mesh_controller(DeviceUid::ZERO);
    assert!(
        member
            .remote
            .auth_status()
            .expect("status")
            .controller
            .is_some(),
        "no UNREGISTER"
    );
    member.remote.set_mesh_controller(ctrl.uid());

    let unregister = crate::MeshOperation::unregister(member.uid(), ctrl.uid());
    for _ in 0..3 {
        let _ = ctrl.remote.send_mesh_operation(unregister);
        member.hear(&ctrl);
        ctrl.hear(&member);
    }
    member.remote.set_mesh_controller(DeviceUid::ZERO);
    let status = member.remote.auth_status().expect("status");
    assert_eq!(status.controller, None);
    assert_eq!(status.epoch, 0);
    member.tap.clear();
    let _ = member.remote.auth_send_join();
    let join = member.tap.frames();
    assert_eq!(
        auth_ops(&join),
        vec![(auth_op::JOIN, false)],
        "a plain JOIN"
    );
    assert_eq!(join[0].len(), HEADER_LEN + 52);
}

/// Gives `member` the mesh key of `ctrl`, with signing on, by its claim code.
fn pair_in_signing(ctrl: &Unit, member: &Unit) {
    let mesh_key = [0xC0; 32];
    let own = ctrl.remote.auth_public_key().expect("auth");
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, mesh_key),
            AuthMode::Signing,
            vec![(ctrl.uid(), own)],
        ))
        .expect("auth");
    ctrl.events.take();
    let code = member.remote.auth_claim_code().expect("auth");
    let (flags, public) = pubkey(ctrl, member);
    let pairing = flags.pairing(code);
    assert!(keyed(ctrl, member, &public, &mesh_key, pairing));
}

/// A client that is a OneIP unit takes only a signed operation once it holds
/// mesh keys, and leaves by itself on one, its last words still signed.
#[test]
fn a_keyed_unit_moves_only_on_a_signed_operation() {
    let ctrl = Unit::new(10);
    let member = Unit::with_config(
        20,
        Config {
            serial: Some("APP0123456789".to_owned()),
            mesh_device: true,
            v2ip_unit: Some(V2ipUnit::new(None, Some(V2ipUnitOutput::new("Player")))),
            ..Config::default()
        },
    );
    ctrl.knows(&member);
    member.knows(&ctrl);
    let stranger = uid_n(77);
    member.knows_uid(stranger, 0);
    let plain = |operation: &crate::MeshOperation, from| {
        let p = crate::wire::build_mesh_operation(operation);
        let d = crate::testing::datagram(from, op::MESH_OPERATION, 0x1D, &p);
        member.remote.shared.process_datagram(&d, FROM);
    };

    // Without keys it joins whoever takes it in.
    plain(
        &crate::MeshOperation::register(member.uid(), ctrl.uid()),
        ctrl.uid(),
    );
    assert_eq!(member.remote.mesh_controller(), ctrl.uid());
    pair_in_signing(&ctrl, &member);

    plain(
        &crate::MeshOperation::register(member.uid(), stranger),
        stranger,
    );
    let unregister = crate::MeshOperation::unregister(member.uid(), ctrl.uid());
    plain(&unregister, ctrl.uid());
    assert_eq!(member.remote.mesh_controller(), ctrl.uid(), "unsigned");

    for _ in 0..3 {
        member.tap.clear();
        let _ = ctrl.remote.send_mesh_operation(unregister);
        member.hear(&ctrl);
        if member.remote.mesh_controller().is_zero() {
            break;
        }
        ctrl.hear(&member);
    }
    assert!(member.remote.mesh_controller().is_zero(), "signed");
    let said: Vec<bool> = member
        .tap
        .frames()
        .iter()
        .filter(|f| f[20..22] == op::MESH_OPERATION.0.to_le_bytes())
        .map(|f| f[3] & 0x80 != 0)
        .collect();
    assert_eq!(said[..2], [true, true], "its mesh drops the unsigned");
    assert_eq!(member.remote.auth_status().expect("status").epoch, 0);
}

/// The new controller asks the old one; the installer approves there; the
/// grant reaches the new controller naming it, carrying the code the old
/// controller shows locked for the unit alone, and goes on to the unit.
#[test]
fn a_move_is_approved_on_the_old_controller() {
    let (ctrl, member, other, code) = moving();
    let member_public = member.remote.auth_public_key().expect("auth");
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, [0xC0; 32]),
            AuthMode::Signing,
            vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)],
        ))
        .expect("auth");
    ctrl.knows(&other);
    other.knows(&ctrl);
    ctrl.events.take();

    let request = other
        .remote
        .auth_build_move_request(ctrl.uid(), member.uid())
        .expect("auth");
    let _ = other.remote.auth_send(&request);
    ctrl.hear(&other);
    let other_public = other.remote.auth_public_key().expect("auth");
    assert_eq!(
        ctrl.events.take(),
        vec![AuthEvent::MoveRequest {
            from: other.uid(),
            unit: member.uid(),
            public: other_public,
        }]
    );

    let claimed = ctrl
        .remote
        .auth_claimed_pair_key(member.uid(), &member_public, &code)
        .expect("pair key");
    let move_code = ctrl.remote.auth_new_move_code();
    let approval = ctrl
        .remote
        .auth_build_move_approval(
            member.uid(),
            &member_public,
            Some(&claimed),
            other.uid(),
            &other_public,
            5,
            &move_code,
        )
        .expect("auth");
    assert_eq!((approval.to, approval.seq), (other.uid(), 5));
    let _ = ctrl.remote.auth_send(&approval);
    other.hear(&ctrl);
    let replies: Vec<_> = other
        .events
        .take()
        .into_iter()
        .filter(|e| !matches!(e, AuthEvent::Heard { .. }))
        .collect();
    let grant = match replies[..] {
        [AuthEvent::MoveReply {
            from,
            unit,
            grant: Some(ref grant),
        }] if from == ctrl.uid() && unit == member.uid() => grant.clone(),
        ref events => panic!("no approval: {events:?}"),
    };
    assert_eq!((grant.unit(), grant.seq()), (member.uid(), 5));
    assert_eq!(
        crate::auth::msg::grant_code(&grant.0, claimed.as_bytes()),
        Some(move_code.number())
    );

    let forward = other.remote.auth_build_move_grant(&grant).expect("auth");
    assert_eq!(forward.to, member.uid());
    assert_eq!(forward.payload[20..], grant.0[..]);
    let _ = other.remote.auth_send(&forward);
    member.hear(&other);
    assert!(member.tap.frames().is_empty(), "no PAKE responder here");

    let rejection = ctrl
        .remote
        .auth_build_move_rejection(other.uid(), member.uid())
        .expect("auth");
    let _ = ctrl.remote.auth_send(&rejection);
    other.hear(&ctrl);
    assert_eq!(
        other.events.take(),
        vec![AuthEvent::MoveReply {
            from: ctrl.uid(),
            unit: member.uid(),
            grant: None,
        }]
    );
}

/// One CARRY page from `from` to `to`, locked under `pair_key`.
fn carry(
    from: &Unit,
    to: &Unit,
    (page, pages, seq): (u8, u8, u32),
    entries: &[(DeviceUid, [u8; 32])],
    pair_key: &[u8; 32],
) -> AuthFrame {
    AuthFrame {
        to: to.uid(),
        seq,
        payload: msg::paged(
            auth_op::CARRY,
            from.uid(),
            to.uid(),
            page,
            pages,
            seq,
            entries,
            &[0x5C; 24],
            pair_key,
        ),
    }
}

/// A controller moving here with its units lists them in CARRY pages: each
/// well-formed page is reported locked, opens under the pair key the
/// controller was paired with, and is acked under this client's epoch.
#[test]
fn a_carried_list_opens_under_the_movers_pair_key() {
    let (ctrl, mover, _) = admission();
    mover.knows(&ctrl);
    let code = mover.remote.auth_claim_code().expect("auth").expect("code");
    let (_, public) = pubkey(&ctrl, &mover);
    let claimed = ctrl
        .remote
        .auth_claimed_pair_key(mover.uid(), &public, &code)
        .expect("pair key");
    let units: Vec<_> = (40..42).map(|n| (uid_n(n), [n; 32])).collect();

    let sent = |frame: &AuthFrame| {
        let _ = mover.remote.auth_send(frame);
        ctrl.hear(&mover);
        ctrl.events.take()
    };
    let page = carry(&mover, &ctrl, (1, 2, 2), &units, claimed.as_bytes());
    let frame = match &sent(&page)[..] {
        [AuthEvent::Carry { from, frame }] if *from == mover.uid() => frame.clone(),
        other => panic!("no CARRY: {other:?}"),
    };
    assert_eq!(frame.seq(), 2);
    let opened = ctrl
        .remote
        .auth_open_carry(&frame, &public, Some(&claimed))
        .expect("opens");
    assert_eq!(
        (opened.page, opened.pages, opened.seq, opened.entries),
        (1, 2, 2, units.clone())
    );
    assert!(ctrl.remote.auth_open_carry(&frame, &public, None).is_err());

    let ack = ctrl
        .remote
        .auth_build_key_ack(mover.uid(), opened.seq)
        .expect("auth");
    assert_eq!(ack.payload, msg::key_ack(mover.uid(), 1, 2));

    for misshaped in [(0, 2, 2), (2, 2, 3), (4, 5, 5), (0, 0, 1)] {
        let page = carry(&mover, &ctrl, misshaped, &units, claimed.as_bytes());
        assert_eq!(sent(&page), vec![], "{misshaped:?}");
    }
    let full: Vec<_> = (0..29).map(|n| (uid_n(100 + n), [n; 32])).collect();
    let page = carry(&mover, &ctrl, (0, 1, 1), &full, claimed.as_bytes()).payload;
    let mut frame = msg::plain_header(mover.uid(), page.len()).to_vec();
    frame.extend_from_slice(&page);
    ctrl.remote.shared.process_datagram(&frame, FROM);
    assert_eq!(ctrl.events.take(), vec![]);
    for target in [uid_n(50), DeviceUid::ZERO] {
        let mut page = carry(&mover, &ctrl, (0, 1, 1), &units, claimed.as_bytes());
        page.payload[4..20].copy_from_slice(target.as_bytes());
        assert_eq!(sent(&page), vec![], "{target:?}");
    }
}

/// The controller that carries its units is a keyed peer by then, as this
/// client just paired it; CARRY goes unsigned by design, so it is reported
/// all the same.
#[test]
fn a_carry_from_a_keyed_peer_is_reported() {
    let (ctrl, mover, _) = admission();
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let mover_public = mover.remote.auth_public_key().expect("auth");
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, [0xC0; 32]),
            AuthMode::Enforced,
            vec![(ctrl.uid(), ctrl_public), (mover.uid(), mover_public)],
        ))
        .expect("auth");
    ctrl.events.take();
    let page = carry(&mover, &ctrl, (0, 1, 1), &[], &[0x11; 32]);
    let _ = mover.remote.auth_send(&page);
    ctrl.hear(&mover);
    assert!(matches!(
        ctrl.events.take()[..],
        [AuthEvent::Carry { from, .. }] if from == mover.uid()
    ));
}

/// A unit's SALT, `to` this client or to every unit, as the datagram it
/// sends.
fn salt_from(unit: DeviceUid, to: DeviceUid, salt: [u8; 16], iterations: u32) -> Vec<u8> {
    let p = msg::salt(to, &salt, iterations);
    let mut datagram = msg::plain_header(unit, p.len()).to_vec();
    datagram.extend_from_slice(&p);
    datagram
}

/// A unit's SALT is kept: one to this client always, one to every unit only
/// after a JOIN this mesh controller lists, and neither with an iteration
/// count outside the bounds.
#[test]
fn a_units_salt_is_kept_from_its_pubkey_or_join() {
    let (ctrl, member, _) = admission();
    ctrl.remote.set_mesh_controller(ctrl.uid());
    let unit = member.uid();
    let salt = crate::PasswordSalt::new([0x5A; 16], 10_000).expect("in bounds");
    let heard = |datagram: &[u8]| {
        ctrl.remote.shared.process_datagram(datagram, FROM);
        ctrl.events.take()
    };
    let event = |salt| vec![AuthEvent::PasswordSalt { from: unit, salt }];

    for iterations in [4095, 65537] {
        assert_eq!(
            heard(&salt_from(unit, ctrl.uid(), [0x5A; 16], iterations)),
            vec![]
        );
    }
    assert_eq!(
        heard(&salt_from(unit, DeviceUid::ZERO, [0x5A; 16], 10_000)),
        vec![]
    );
    assert_eq!(ctrl.remote.auth_password_salt(unit), None);
    for _ in 0..2 {
        assert_eq!(
            heard(&salt_from(unit, ctrl.uid(), [0x5A; 16], 10_000)),
            event(salt)
        );
    }
    assert_eq!(ctrl.remote.auth_password_salt(unit), Some(salt));

    let joining = Unit::new(31);
    ctrl.knows(&joining);
    let _ = joining.remote.auth_send_join();
    ctrl.hear(&joining);
    ctrl.events.take();
    for iterations in [4096, 65536] {
        let next = crate::PasswordSalt::new([0x5B; 16], iterations).expect("in bounds");
        assert_eq!(
            heard(&salt_from(
                joining.uid(),
                DeviceUid::ZERO,
                [0x5B; 16],
                iterations
            )),
            vec![AuthEvent::PasswordSalt {
                from: joining.uid(),
                salt: next
            }],
            "{iterations}"
        );
    }
    let again = salt_from(joining.uid(), DeviceUid::ZERO, [0x5B; 16], 65536);
    assert_eq!(heard(&again), vec![], "an unchanged SALT after a JOIN");
    let listed = ctrl.remote.auth_joins();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].salt.map(|s| s.iterations()), Some(65536));

    // The oldest goes once SALTS_MAX units are held.
    for n in 0..crate::auth::engine::SALTS_MAX as u8 {
        ctrl.knows_uid(uid_n(100 + n), 0);
        heard(&salt_from(uid_n(100 + n), ctrl.uid(), [n; 16], 10_000));
    }
    assert_eq!(ctrl.remote.auth_password_salt(unit), None);
    assert!(ctrl.remote.auth_password_salt(uid_n(100)).is_some());
}

/// The installer types the unit's login password: the controller's PAKE
/// under the verifier agrees the pair key. A wrong password, or an answer
/// as a code run, is a wrong code.
#[test]
fn a_unit_pairs_by_its_password() {
    let (ctrl, member, _) = admission();
    let unit = crate::auth::crypto::KeyPair::from_secret([0x61; 32]);
    let salt = crate::PasswordSalt::new([0x5A; 16], 10_000).expect("in bounds");
    let verifier = [0x77; 32];
    let run = |answer: &[u8], ci: &[u8]| {
        let pake = ctrl
            .remote
            .auth_build_pake_password(member.uid(), unit.public(), &verifier, &salt)
            .expect("a run");
        assert_eq!(pake.payload[..2], [auth_op::PAKE, 1]);
        let (reply, key) = pake_answer(
            &ctrl,
            member.uid(),
            &unit,
            &pake.payload,
            (answer, ci),
            0x49,
        );
        ctrl.remote.shared.process_datagram(&reply, FROM);
        (ctrl.events.take(), key)
    };
    let ci = crate::auth::engine::pake_ci_password(ctrl.uid(), member.uid(), &salt);
    let (events, unit_key) = run(&verifier, &ci);
    match &events[..] {
        [AuthEvent::PakeAgreed { from, key, flags }] => {
            assert_eq!(*from, member.uid());
            assert!(flags.password && flags.claim && flags.otp);
            assert_eq!(key.as_bytes(), &unit_key);
        }
        other => panic!("no agreement: {other:?}"),
    }
    let wrong = vec![AuthEvent::WrongCode { from: member.uid() }];
    assert_eq!(run(&[0x78; 32], &ci).0, wrong);
    let code_ci = crate::auth::engine::pake_ci(ctrl.uid(), member.uid());
    assert_eq!(run(&verifier, &code_ci).0, wrong);
    let other = crate::PasswordSalt::new([0x5A; 16], 10_001).expect("in bounds");
    let other_ci = crate::auth::engine::pake_ci_password(ctrl.uid(), member.uid(), &other);
    assert_eq!(run(&verifier, &other_ci).0, wrong);
}

/// A mesh login is under the claimed pair key the controller stored, and
/// without one under the unclaimed key both ends derive.
#[test]
fn a_mesh_login_is_under_the_units_pair_key() {
    let (ctrl, member, _) = admission();
    let code = member
        .remote
        .auth_claim_code()
        .expect("auth")
        .expect("code");
    let (_, public) = pubkey(&ctrl, &member);
    let claimed = ctrl
        .remote
        .auth_claimed_pair_key(member.uid(), &public, &code)
        .expect("pair key");
    let (nonce, cnonce) = ([0x40; 16], [0x80; 16]);
    let proof = |claimed: Option<&crate::PairKey>| {
        ctrl.remote
            .auth_mesh_login(member.uid(), &public, claimed)
            .expect("login")
            .proof(&nonce, &cnonce)
    };
    let under = |key: &[u8; 32]| crate::MeshLogin::new(key).proof(&nonce, &cnonce);

    assert_eq!(proof(Some(&claimed)), under(claimed.as_bytes()));

    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let keys = crate::auth::lock(member.remote.auth_engine().expect("auth")).key_pair();
    let unclaimed = keys
        .pair_key(ctrl.uid(), &ctrl_public, member.uid(), keys.public(), None)
        .expect("not low order");
    assert_eq!(
        proof(None),
        under(&unclaimed),
        "the member's own derivation"
    );
    assert_ne!(proof(None), proof(Some(&claimed)));

    assert!(matches!(
        ctrl.remote.auth_mesh_login(member.uid(), &[0; 32], None),
        Err(ControlError::InvalidRequest(_))
    ));
}

/// A privacy report from `unit` with three streams in the clear, then
/// `preview` as its fourth entry.
fn privacy_report(unit: DeviceUid, preview: &crate::types::V2ipPrivacyStream) -> Vec<u8> {
    let mut p = unit.as_bytes().to_vec();
    p.extend_from_slice(&[0, 4, 0, 0]);
    p.extend_from_slice(&[0; 3 * 48]);
    p.extend_from_slice(&[239, 1, 2, 3]);
    p.extend_from_slice(&preview.port.to_le_bytes());
    p.extend_from_slice(&[preview.version, 0, u8::from(preview.on)]);
    p.extend_from_slice(&[preview.full_id, preview.short_id]);
    p.extend_from_slice(&preview.iv);
    p.extend_from_slice(&preview.key_generator);
    p.extend_from_slice(&preview.key_id);
    p.extend_from_slice(&preview.key_version.to_le_bytes());
    p.push(0);
    let mut f = b"P8".to_vec();
    f.extend_from_slice(&0x30u16.to_le_bytes());
    f.extend_from_slice(unit.as_bytes());
    f.extend_from_slice(&op::V2IP_PRIVACY.0.to_le_bytes());
    f.extend_from_slice(&(p.len() as u16).to_le_bytes());
    f.extend_from_slice(&p);
    f
}

/// A preview decrypts under the held mesh key whose content key id the
/// unit names, current or next, and under no other.
#[test]
fn a_preview_decrypts_under_the_mesh_key_it_names() {
    use crate::auth::vectors::{preview_plaintext, preview_stream, PREVIEW_CIPHERTEXT};
    let ctrl = Unit::new(10);
    let unit = uid_n(31);
    ctrl.knows_uid(unit, 0);
    let mesh: [u8; 32] = core::array::from_fn(|i| i as u8);
    let other = [0x77; 32];
    let set = |current: [u8; 32], next: Option<[u8; 32]>| {
        let mut state = KeyControllerState::new((2, current), AuthMode::Signing, Vec::new());
        state.next = next.map(|key| (3, key));
        ctrl.remote.auth_set_key_controller(&state).expect("auth");
    };
    let report = |preview: &crate::types::V2ipPrivacyStream| {
        ctrl.remote
            .shared
            .process_datagram(&privacy_report(unit, preview), FROM);
    };
    let decrypts = || {
        let cipher = ctrl.remote.auth_preview_cipher(unit).expect("a cipher");
        let mut scan: Vec<u8> = (0..PREVIEW_CIPHERTEXT.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&PREVIEW_CIPHERTEXT[i..i + 2], 16).expect("hex"))
            .collect();
        cipher.decrypt(0x1234, &mut scan);
        scan == preview_plaintext()
    };

    let stream_key = || ctrl.remote.auth_preview_stream_key(unit);
    let derived = crate::auth::PreviewStreamKey::derive(
        &crate::auth::crypto::content_key(&mesh),
        &preview_stream(),
    );

    set(mesh, None);
    assert!(matches!(
        ctrl.remote.auth_preview_cipher(unit),
        Err(ControlError::NotReported(_))
    ));
    assert!(matches!(stream_key(), Err(ControlError::NotReported(_))));
    report(&preview_stream());
    assert!(decrypts(), "under the current epoch");
    assert_eq!(stream_key().expect("a key"), derived);

    set(other, Some(mesh));
    assert!(decrypts(), "under the next epoch");
    assert_eq!(stream_key().expect("a key"), derived);

    set(other, None);
    assert!(matches!(
        ctrl.remote.auth_preview_cipher(unit),
        Err(ControlError::Unsupported(_))
    ));
    assert!(matches!(stream_key(), Err(ControlError::Unsupported(_))));

    set(mesh, None);
    report(&crate::types::V2ipPrivacyStream {
        on: false,
        ..preview_stream()
    });
    assert!(matches!(
        ctrl.remote.auth_preview_cipher(unit),
        Err(ControlError::Unsupported(_))
    ));
    assert!(matches!(stream_key(), Err(ControlError::Unsupported(_))));
}

/// A member that holds no keys sends its hello plain: once the controller
/// of the keys has run a minute, it marks the member, and clears the mark 2
/// minutes after its last plain frame.
#[test]
fn a_keyed_member_without_keys_is_marked_keys_lost() {
    let store = Arc::new(MemStore::default());
    let ctrl = Unit::with_store(10, Arc::clone(&store));
    let member = Unit::new(30);
    ctrl.knows(&member);
    let ctrl_public = ctrl.remote.auth_public_key().expect("auth");
    let member_public = member.remote.auth_public_key().expect("auth");
    ctrl.remote
        .auth_set_key_controller(&KeyControllerState::new(
            (1, [0xC0; 32]),
            AuthMode::Enforced,
            vec![(ctrl.uid(), ctrl_public), (member.uid(), member_public)],
        ))
        .expect("auth");
    // The controller's engine, started a minute ago from the same record.
    let started = Instant::now()
        .checked_sub(crate::auth::engine::PRESENCE_AFTER)
        .expect("a minute since boot");
    *crate::auth::lock(ctrl.remote.shared.auth.as_ref().expect("auth")) =
        crate::auth::engine::Engine::new(
            store,
            ctrl.uid(),
            crate::auth::engine::os_random,
            started,
        );
    ctrl.events.take();

    member.remote.shared.announce();
    ctrl.hear(&member);
    let lost = ctrl.remote.auth_keys_lost(member.uid()).expect("marked");
    assert_eq!(
        ctrl.remote.auth_keys_lost_peers(),
        vec![(member.uid(), lost)]
    );
    assert_eq!(
        ctrl.events.take(),
        vec![AuthEvent::KeysLost { peer: member.uid() }]
    );

    ctrl.remote
        .shared
        .probe_once(lost.last + crate::auth::engine::KEYS_LOST_CLEARS);
    assert_eq!(ctrl.remote.auth_keys_lost(member.uid()), None);
    assert!(ctrl
        .events
        .take()
        .contains(&AuthEvent::KeysFound { peer: member.uid() }));
}

/// A member pinned to no controller of the keys that hears its mesh
/// controller sign is unkeyed, until it follows none or 2 minutes pass.
#[test]
fn a_member_without_keys_is_unkeyed() {
    let (ctrl, member, _) = admission();
    member.events.take();
    ctrl.remote.shared.announce();
    member.hear(&ctrl);
    let unkeyed = member.remote.auth_unkeyed().expect("unkeyed");
    assert!(member.events.take().contains(&AuthEvent::Unkeyed {
        controller: ctrl.uid()
    }));

    member
        .remote
        .shared
        .probe_once(unkeyed.last + crate::auth::engine::KEYS_LOST_CLEARS);
    assert_eq!(member.remote.auth_unkeyed(), None);
    assert!(member.events.take().contains(&AuthEvent::Keyed));

    ctrl.remote.shared.announce();
    member.hear(&ctrl);
    assert!(member.remote.auth_unkeyed().is_some());
    member.events.take();
    member.remote.set_mesh_controller(DeviceUid::ZERO);
    assert_eq!(member.remote.auth_unkeyed(), None);
    assert_eq!(member.events.take(), vec![AuthEvent::Keyed]);
}

/// Any stream a unit reports has its key under the held epoch it names, and
/// a key not held is told apart from a stream in the clear. The stream key is
/// OpenSSL's CMAC, as for the preview.
#[test]
fn a_reported_stream_has_its_key_under_the_epoch_it_names() {
    use crate::auth::vectors::preview_stream;
    let ctrl = Unit::new(10);
    let mesh: [u8; 32] = core::array::from_fn(|i| i as u8);
    let set = |current: [u8; 32], next: Option<[u8; 32]>| {
        let mut state = KeyControllerState::new((2, current), AuthMode::Signing, Vec::new());
        state.next = next.map(|key| (3, key));
        ctrl.remote.auth_set_key_controller(&state).expect("auth");
    };
    let expected = [
        0xd7, 0x6e, 0xf4, 0x0e, 0xc9, 0x4f, 0xfc, 0x2c, 0xa9, 0xed, 0x99, 0x1a, 0xad, 0x71, 0xc1,
        0xdc,
    ];
    let stream = preview_stream();
    let get = || ctrl.remote.auth_stream_key(&stream);

    assert!(
        matches!(get(), Err(ControlError::NotReported(_))),
        "unpaired"
    );
    set(mesh, None);
    let key = get().expect("the current epoch");
    assert_eq!((key.key, key.key_id), (expected, stream.key_id));
    assert!(!format!("{key:?}").contains("215, 110"), "Debug shows it");
    set([0x77; 32], Some(mesh));
    assert_eq!(get().expect("the next epoch").key, expected);
    set([0x77; 32], None);
    assert!(matches!(get(), Err(ControlError::NotReported(_))));
    set(mesh, None);
    assert!(matches!(
        ctrl.remote.auth_stream_key(&V2ipPrivacyStream {
            on: false,
            ..stream
        }),
        Err(ControlError::Unsupported(_))
    ));
}

/// A sender's key comes from the current epoch while a next one is held, and
/// the switch to the next raises `Changed`. What it reports decrypts for a
/// receiver holding the same mesh key.
#[test]
fn a_sender_encrypts_under_the_current_epoch() {
    let ctrl = Unit::new(10);
    let own = || ctrl.remote.auth_own_stream_key(&[0x42; 16], 7);
    assert!(matches!(own(), Err(ControlError::NotReported(_))));
    let set = |number, current, next: Option<(u32, [u8; 32])>| {
        let mut state = KeyControllerState::new((number, current), AuthMode::Signing, Vec::new());
        state.next = next;
        ctrl.remote.auth_set_key_controller(&state).expect("auth");
    };
    set(2, [0x11; 32], None);
    let first = own().expect("a key");
    set(2, [0x11; 32], Some((3, [0x22; 32])));
    assert_eq!(own().expect("a key"), first, "still the current epoch");
    ctrl.events.take();
    set(3, [0x22; 32], None);
    assert!(ctrl.events.take().contains(&AuthEvent::Changed));
    let second = own().expect("a key");
    assert_ne!(second.key_id, first.key_id);
    assert_ne!(second.key, first.key);

    let reported = V2ipPrivacyStream {
        key_generator: [0x42; 16],
        key_version: 7,
        key_id: second.key_id,
        ..crate::auth::vectors::preview_stream()
    };
    assert_eq!(
        ctrl.remote.auth_stream_key(&reported).expect("a key"),
        second
    );
}
