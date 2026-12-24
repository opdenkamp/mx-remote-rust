// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The OneIP unit this client announces itself as: the bytes it reports,
//! when they go out, what a peer makes of them, and what is refused.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{lock, Config, ControlError, Remote};
use super::{V2ipUnit, V2ipUnitInput, V2ipUnitOutput};
use crate::types::V2ipRouteTarget;
use crate::wire::{op, BayFeatures, BayUid, Conn, DeviceFeature, DeviceUid, HEADER_LEN};

pub(super) const ME: DeviceUid = DeviceUid::from_array([0x10; 16]);
pub(super) const PEER: DeviceUid = DeviceUid::from_array([0x20; 16]);
/// Loopback only, and a port nothing else here uses.
const SCRATCH_PORT: u16 = 18840;
pub(super) const FROM: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 9);

struct Rig {
    remote: Remote,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
}

pub(super) fn config(unit: V2ipUnit) -> Config {
    Config {
        uid: Some(ME),
        serial: Some("APP0123456789".to_owned()),
        mesh_device: true,
        v2ip_unit: Some(unit),
        ..Config::default()
    }
}

pub(super) fn input() -> V2ipUnitInput {
    let mut input = V2ipUnitInput::new("Laptop é");
    input.video = V2ipRouteTarget::new(Ipv4Addr::new(234, 1, 2, 3));
    input.audio = V2ipRouteTarget {
        ip: Ipv4Addr::new(234, 1, 2, 4),
        port: 0x1234,
    };
    input.anc = V2ipRouteTarget::new(Ipv4Addr::new(234, 1, 2, 5));
    input
}

pub(super) fn transceiver() -> V2ipUnit {
    V2ipUnit::new(Some(input()), Some(V2ipUnitOutput::new("Player")))
}

fn unconnected(unit: V2ipUnit) -> Rig {
    let remote = Remote::new(config(unit), Arc::new(())).expect("a client");
    let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let sink = Arc::clone(&sent);
    lock(&remote.shared.tx).set_tap(Arc::new(move |f: &[u8]| lock(&sink).push(f.to_vec())));
    Rig { remote, sent }
}

fn rig(unit: V2ipUnit) -> Rig {
    let rig = unconnected(unit);
    let conn = Conn::open(
        Ipv4Addr::LOCALHOST,
        SCRATCH_PORT,
        Some(Ipv4Addr::LOCALHOST),
        None,
    )
    .expect("a loopback socket could not be opened");
    lock(&rig.remote.shared.tx).set_conn(Some(conn));
    rig
}

impl Rig {
    fn frames(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut *lock(&self.sent))
    }

    /// The opcodes sent since the last call that describe the unit.
    fn described(&self) -> Vec<u16> {
        self.frames()
            .iter()
            .map(|f| u16::from_le_bytes([f[20], f[21]]))
            .filter(|o| *o != op::SYS_HELLO.0)
            .collect()
    }

    fn due_in(&self, now: Instant) -> Duration {
        let own = self.remote.shared.own_unit.as_ref().expect("a unit");
        let due = lock(&own.description).due.expect("described once");
        due.saturating_duration_since(now)
    }

    fn hears_discover(&self, payload: &[u8]) {
        let d = crate::testing::datagram(PEER, op::SYS_DISCOVER, 1, payload);
        self.remote.shared.process_datagram(&d, FROM);
    }
}

/// All a transceiver reports of itself, in order.
pub(super) const WHOLE: [u16; 8] = [0x02, 0x26, 0x3C, 0x20, 0x3B, 0x39, 0x31, 0x31];

fn field(text: &[u8], len: usize) -> Vec<u8> {
    let mut f = text.to_vec();
    f.resize(len, 0);
    f
}

/// Composed from the layout rather than captured, so it shows what this
/// client sends, not that a unit takes it.
#[test]
fn a_transceiver_is_described_byte_for_byte() {
    let rig = rig(transceiver());
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    let frames = rig.frames();
    let sent: Vec<(u16, u16, &[u8])> = frames
        .iter()
        .map(|f| {
            (
                u16::from_le_bytes([f[20], f[21]]),
                u16::from_le_bytes([f[2], f[3]]),
                &f[HEADER_LEN..],
            )
        })
        .collect();

    let mut bays = vec![0, 0, 0, 0, 0];
    bays.extend(field(b"Input 1", 16));
    bays.extend(field(b"Laptop \xE9", 16));
    bays.extend(field(b"no signal", 14));
    bays.extend([0; 6]);
    bays.extend([0x02, 0x80, 0, 0]);
    bays.extend([127, 1, 0, 0xFF, 0xFF]);
    bays.extend(field(b"Output 1", 16));
    bays.extend(field(b"Player", 16));
    bays.extend(field(b"no signal", 14));
    // No signal type, then a status of a decoder that is off.
    bays.extend([0, 0, 0, 0x40, 0, 0]);
    bays.extend([0x01, 0, 0x01, 0]);
    assert_eq!(bays.len(), 2 * 61);

    let mut streams = vec![0x10; 16];
    streams.extend([234, 1, 2, 3, 0x64, 0xC3, 0, 0]);
    streams.extend([234, 1, 2, 4, 0x34, 0x12, 0, 0]);
    streams.extend([234, 1, 2, 5, 0x65, 0xC3, 0, 0]);

    let mut own = streams.clone();
    own.push(0xFF);
    own.resize(256, 0);

    let mut membership = vec![0xFF];
    membership.resize(40, 0);

    let mut status = vec![0, 0];
    status.extend(field(b"no signal", 14));
    status.extend([0; 2 + 2 + 4]);
    status.extend([0x02, 0x80, 0, 0, 0, 0, 0, 0]);
    status.extend([127, 0]);
    status.extend(field(b"no signal", 14));
    status.extend([0, 0, 0, 0, 0, 0x40, 0, 0]);
    status.extend([0x01, 0, 0x01, 0, 0, 0, 0, 0]);

    let nothing_in = [0; 112];
    let mut nothing_out = [0; 112];
    nothing_out[100] = 127;
    nothing_out[103] = 0x40;

    assert_eq!(
        sent,
        [
            (0x02, 0x01, &bays[..]),
            (0x26, 0x09, &streams[..]),
            (0x3C, 0x11, &own[..]),
            (0x20, 0x06, &[0; 16][..]),
            (0x3B, 0x1D, &membership[..]),
            (0x39, 0x0F, &status[..]),
            (0x31, 0x06, &nothing_in[..]),
            (0x31, 0x06, &nothing_out[..]),
        ]
    );
}

/// The unit as another client of this library makes it out: a transceiver
/// that is online with both its bays and its streams.
#[test]
fn a_peer_lists_it_as_a_transceiver() {
    let rig = rig(transceiver());
    rig.remote.shared.announce();
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    let peer = Remote::new(
        Config {
            uid: Some(PEER),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client");
    for frame in rig.frames() {
        peer.shared.process_datagram(&frame, FROM);
    }
    let seen = peer.device(ME).expect("the unit");
    assert_eq!(seen.model, "OneIP Transceiver");
    assert_eq!(seen.serial, "APP0123456789");
    let bay = |port| peer.bay(BayUid::new(ME, port)).expect("a bay");
    assert_eq!(bay(0).user_name, "Laptop é");
    assert!(bay(0).features.has(BayFeatures::V2IP_SOURCE_LOCAL));
    assert_eq!(bay(127).user_name, "Player");
    assert!(bay(127).features.has(BayFeatures::V2IP_SINK_LOCAL));
}

#[test]
fn the_hello_tells_the_bays_and_the_mesh_it_follows() {
    let features = |unit| {
        let rig = unconnected(unit);
        let alone = rig.remote.shared.features();
        rig.remote.set_mesh_controller(PEER);
        (alone, rig.remote.shared.features())
    };
    let base = DeviceFeature::CONFIG_INITIALISED;
    let source = base | DeviceFeature::V2IP_SOURCE;
    let sink = base | DeviceFeature::V2IP_SINK | DeviceFeature::VIDEO_ROUTING;
    let member = DeviceFeature::MESH | DeviceFeature::MESH_MEMBER;
    let output = V2ipUnitOutput::new("Player");
    assert_eq!(
        features(transceiver()),
        (source | sink, source | sink | member)
    );
    assert_eq!(
        features(V2ipUnit::new(Some(input()), None)),
        (source, source | member)
    );
    assert_eq!(
        features(V2ipUnit::new(None, Some(output))),
        (sink, sink | member)
    );
}

/// A record's place says which input it is, and the first is the sender's
/// own, so an output alone lists none, yet still sends the frame that brings
/// it online.
#[test]
fn an_output_alone_lists_no_streams() {
    let rig = rig(V2ipUnit::new(None, Some(V2ipUnitOutput::new("Player"))));
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    let frames = rig.frames();
    assert_eq!(frames.len(), WHOLE.len() - 1, "the signal of one bay");
    assert_eq!(frames[0].len(), HEADER_LEN + 61);
    assert_eq!(frames[0][HEADER_LEN], 127);
    assert_eq!(frames[1][20..22], [0x26, 0]);
    assert_eq!(frames[1].len(), HEADER_LEN);
    assert_eq!(frames[2][HEADER_LEN..HEADER_LEN + 16], [0x10; 16]);
    assert_eq!(frames[2][HEADER_LEN + 16..HEADER_LEN + 40], [0; 24]);
}

#[test]
fn it_never_takes_the_controller_role() {
    let rig = unconnected(transceiver());
    rig.remote.set_mesh_controller(PEER);
    rig.remote.set_mesh_controller(ME);
    rig.remote.set_mesh_bays_mapped(true);
    assert_eq!(rig.remote.mesh_controller(), PEER);
    assert!(!rig.remote.shared.features().has(DeviceFeature::MESH_MASTER));
}

#[test]
fn it_repeats_every_45_to_60_seconds() {
    let rig = rig(transceiver());
    let start = Instant::now();
    rig.remote.shared.probe_once(start);
    let sent = rig.described();
    assert!(sent.windows(8).any(|w| w == WHOLE), "never described");
    let due = rig.due_in(start);
    assert!(
        (Duration::from_secs(45)..=Duration::from_secs(60)).contains(&due),
        "{due:?}"
    );
    let described = |at| {
        rig.remote.shared.probe_once(at);
        rig.described().contains(&0x26)
    };
    assert!(!described(start + due - Duration::from_millis(1)));
    assert!(described(start + due));
}

/// Beyond 32 units the periods stretch with the mesh, this one counted.
#[test]
fn a_large_mesh_spaces_the_reports_out() {
    let rig = rig(transceiver());
    let mut met = 0;
    let mut meet = |upto: u8| {
        while met < upto {
            met += 1;
            let hello = crate::testing::hello_payload(
                0x30,
                "Unit",
                "P9SN00000032",
                "5.1.9",
                DeviceFeature::V2IP_SOURCE,
            );
            let uid = DeviceUid::from_array([0x40 + met; 16]);
            let d = crate::testing::datagram(uid, op::SYS_HELLO, 0x30, &hello);
            rig.remote.shared.process_datagram(&d, FROM);
        }
    };
    let now = Instant::now();
    meet(31);
    rig.remote.shared.describe_own_unit(now, true);
    assert!(rig.due_in(now) <= Duration::from_secs(60));
    meet(32);
    rig.remote.shared.describe_own_unit(now, true);
    let due = rig.due_in(now);
    assert!(
        (Duration::from_secs(90)..=Duration::from_secs(120)).contains(&due),
        "{due:?}"
    );
}

#[test]
fn a_discover_is_answered_at_once_only_by_name() {
    let rig = rig(transceiver());
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    rig.frames();

    rig.hears_discover(&[0x77; 16]);
    assert!(rig.described().is_empty(), "another unit was asked");
    assert!(rig.due_in(Instant::now()) > Duration::from_secs(40));

    rig.hears_discover(&[]);
    assert!(rig.described().is_empty(), "every unit answered at once");
    let due = rig.due_in(Instant::now());
    assert!(due <= Duration::from_secs(5), "{due:?}");
    // One more puts a pending answer off no further.
    for _ in 0..50 {
        rig.hears_discover(&[]);
    }
    assert!(rig.due_in(Instant::now()) <= due);

    rig.frames();

    rig.hears_discover(ME.as_bytes());
    let frames = rig.frames();
    assert_eq!(frames[0][20..22], [0, 0], "the hello comes first");
    let rest: Vec<u8> = frames[1..].iter().map(|f| f[20]).collect();
    assert_eq!(rest, WHOLE.map(|o| o as u8));
    assert!(rig.due_in(Instant::now()) > Duration::from_secs(40));
}

#[test]
fn a_change_is_reported_at_once() {
    let rig = rig(transceiver());
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    rig.frames();

    rig.remote.set_v2ip_unit(transceiver()).expect("unchanged");
    assert!(rig.described().is_empty(), "nothing changed");

    let mut unit = transceiver();
    let input = unit.input.as_mut().expect("an input");
    input.video = V2ipRouteTarget::default();
    input.audio = V2ipRouteTarget::default();
    input.anc = V2ipRouteTarget::default();
    rig.remote.set_v2ip_unit(unit).expect("changed");
    let frames = rig.frames();
    assert_eq!(frames.len(), WHOLE.len());
    assert_eq!(frames[1][HEADER_LEN + 16..], [0; 24], "a cleared stream");
}

/// Nothing goes out before the client starts, and what was set by then is
/// what it starts with.
#[test]
fn a_change_before_the_start_waits_for_it() {
    let rig = unconnected(transceiver());
    let mut unit = transceiver();
    unit.output = Some(V2ipUnitOutput::new("Later"));
    rig.remote.set_v2ip_unit(unit.clone()).expect("kept");
    assert!(rig.frames().is_empty());
    let own = rig.remote.shared.own_unit.as_ref().expect("a unit");
    assert_eq!(lock(&own.description).unit, unit);
    assert!(lock(&own.description).due.is_none());
}

#[test]
fn a_unit_keeps_its_bays() {
    let rig = unconnected(transceiver());
    for unit in [
        V2ipUnit::new(Some(input()), None),
        V2ipUnit::new(None, Some(V2ipUnitOutput::new("Player"))),
    ] {
        assert!(matches!(
            rig.remote.set_v2ip_unit(unit),
            Err(ControlError::InvalidRequest(_))
        ));
    }
    let plain = Remote::new(
        Config {
            uid: Some(ME),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client");
    assert!(matches!(
        plain.set_v2ip_unit(transceiver()),
        Err(ControlError::Unsupported(_))
    ));
}

#[test]
fn what_no_mesh_takes_is_refused() {
    fn with(change: impl Fn(&mut V2ipUnitInput)) -> V2ipUnit {
        let mut unit = transceiver();
        change(unit.input.as_mut().expect("an input"));
        unit
    }
    let made = |config| {
        Remote::new(config, Arc::new(()))
            .map(drop)
            .map_err(|e| e.kind())
    };
    let refused = Err(std::io::ErrorKind::InvalidInput);

    let units = [
        V2ipUnit::default(),
        with(|i| i.name = String::new()),
        with(|i| i.name = "sixteen letters!".into()),
        with(|i| i.name = "tab\t".into()),
        with(|i| i.video.ip = Ipv4Addr::new(10, 1, 2, 3)),
        with(|i| i.audio.ip = Ipv4Addr::new(10, 1, 2, 4)),
        with(|i| {
            i.anc = V2ipRouteTarget {
                port: 50020,
                ..i.video
            }
        }),
        with(|i| i.video = V2ipRouteTarget::default()),
        with(|i| i.anc = V2ipRouteTarget::default()),
        V2ipUnit::new(None, Some(V2ipUnitOutput::new(""))),
    ];
    let rig = unconnected(transceiver());
    for unit in units {
        assert_eq!(made(config(unit.clone())), refused, "{unit:?}");
        assert!(rig.remote.set_v2ip_unit(unit.clone()).is_err(), "{unit:?}");
    }
    let longest = with(|i| i.name = "ééééééééééééééé".into());
    assert_eq!(made(config(longest)), Ok(()));
    let shared = with(|i| i.anc = i.video);
    assert_eq!(made(config(shared)), Ok(()), "one group, two ports");
    let silent = with(|i| i.audio = V2ipRouteTarget::default());
    assert_eq!(made(config(silent)), Ok(()), "no audio");

    let configs: [fn(&mut Config); 7] = [
        |c| c.mesh_device = false,
        |c| c.dedicated_controller = true,
        |c| c.serial = None,
        |c| c.serial = Some(String::new()),
        |c| c.serial = Some("APP01234567890".to_owned()),
        |c| c.serial = Some("P9SN00001234".to_owned()),
        |c| c.serial = Some("P9SNDEV-1".to_owned()),
    ];
    for (i, change) in configs.iter().enumerate() {
        let mut config = config(transceiver());
        change(&mut config);
        assert_eq!(made(config), refused, "case {i}");
    }
}

/// New sockets may reach units that never heard of this one, so it describes
/// itself when it starts and when it moves to another interface.
#[test]
fn it_describes_itself_on_every_new_socket() {
    let first = Ipv4Addr::LOCALHOST;
    let remote = Remote::new(
        Config {
            target_ip: Some(first),
            port: Some(SCRATCH_PORT + 1),
            local_ip: Some(first),
            ..config(transceiver())
        },
        Arc::new(()),
    )
    .expect("a client");
    let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let sink = Arc::clone(&sent);
    lock(&remote.shared.tx).set_tap(Arc::new(move |f: &[u8]| lock(&sink).push(f.to_vec())));
    let rig = Rig { remote, sent };

    rig.remote.start().expect("started on loopback");
    let sent = rig.described();
    assert!(sent.windows(8).any(|w| w == WHOLE), "at the start");
    // Has the move below open new sockets without needing a second address.
    lock(&rig.remote.shared.network).local_ip = None;
    rig.remote
        .update_config(Some(first))
        .expect("moved on loopback");
    let sent = rig.described();
    assert!(sent.windows(8).any(|w| w == WHOLE), "on the new socket");
    rig.remote.close();
}
