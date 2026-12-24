// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What a mesh asks of the OneIP unit this client is, and what it answers:
//! routes, stream groups, membership, signals and leaving.
//!
//! The frames are composed from their layouts rather than captured, so they
//! show what this client does with them, not what a unit sends.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::own_unit_tests::{config, input, transceiver, FROM, ME, PEER, WHOLE};
use super::{lock, Config, ControlError, Remote, V2ipUnit, V2ipUnitInput, V2ipUnitOutput};
use crate::testing::{datagram, hello_payload, poisoned, Cfg};
use crate::types::{
    BayNameChange, BayVideoDetails, MeshMembership, MeshOperation, StreamKind, V2ipAudioFormat,
    V2ipRouteTarget, V2ipStreamSource, V2ipStreamSources, V2ipStreamsRequest, V2ipUnitRoute,
    V2ipUnitSignal,
};
use crate::wire::{
    build_mesh_operation, op, BayStatus, BayUid, Conn, DeviceFeature, DeviceUid, MeshOperationFlag,
    Opcode, BAY_CONFIG_SIZE, HEADER_LEN,
};
use crate::EventHandler;

/// The controller, a stranger and two units that send streams.
const CTRL: DeviceUid = PEER;
const STRANGER: DeviceUid = DeviceUid::from_array([0x30; 16]);
const SOURCE: DeviceUid = DeviceUid::from_array([0x51; 16]);
const OTHER: DeviceUid = DeviceUid::from_array([0x52; 16]);
/// Loopback only, and a port nothing else here uses.
const PORT: u16 = 18842;
const NONE: Ipv4Addr = Ipv4Addr::UNSPECIFIED;

#[derive(Default)]
struct Heard {
    routes: Mutex<Vec<Option<V2ipUnitRoute>>>,
    streams: Mutex<Vec<V2ipStreamsRequest>>,
    memberships: Mutex<Vec<MeshMembership>>,
    renames: Mutex<Vec<(DeviceUid, u16, String)>>,
    hides: Mutex<Vec<(u16, bool)>>,
}

impl EventHandler for Heard {
    fn on_v2ip_unit_route(&self, route: Option<V2ipUnitRoute>) {
        lock(&self.routes).push(route);
    }
    fn on_v2ip_unit_streams(&self, request: V2ipStreamsRequest) {
        lock(&self.streams).push(request);
    }
    fn on_mesh_membership(&self, membership: MeshMembership) {
        lock(&self.memberships).push(membership);
    }
    fn on_v2ip_unit_hide(&self, port: u16, hidden: bool) {
        lock(&self.hides).push((port, hidden));
    }
    fn on_bay_name_change_requested(&self, _: DeviceUid, change: BayNameChange) {
        lock(&self.renames).push((change.target, change.port, change.name));
    }
}

struct Rig {
    remote: Remote,
    heard: Arc<Heard>,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
}

fn drain<T>(m: &Mutex<Vec<T>>) -> Vec<T> {
    std::mem::take(&mut *lock(m))
}

fn connected() -> Conn {
    Conn::open(Ipv4Addr::LOCALHOST, PORT, Some(Ipv4Addr::LOCALHOST), None)
        .expect("a loopback socket could not be opened")
}

fn rig_of(config: Config) -> Rig {
    let heard = Arc::new(Heard::default());
    let remote =
        Remote::new(config, Arc::clone(&heard) as Arc<dyn EventHandler>).expect("a client");
    let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let sink = Arc::clone(&sent);
    lock(&remote.shared.tx).set_tap(Arc::new(move |f: &[u8]| lock(&sink).push(f.to_vec())));
    lock(&remote.shared.tx).set_conn(Some(connected()));
    Rig {
        remote,
        heard,
        sent,
    }
}

/// A transceiver that knows everyone here, following [`CTRL`] with token 7.
fn member() -> Rig {
    let rig = rig_of(Config {
        mesh_membership: following(CTRL, 7),
        ..config(transceiver())
    });
    rig.meets_all();
    rig
}

/// The same, in no mesh.
fn alone() -> Rig {
    let rig = rig_of(config(transceiver()));
    rig.meets_all();
    rig
}

fn following(controller: DeviceUid, token: u32) -> MeshMembership {
    MeshMembership { controller, token }
}

impl Rig {
    fn meets(&self, uid: DeviceUid, features: DeviceFeature) {
        let hello = hello_payload(0x30, "Unit", "P9SN00000032", "5.1.9", features);
        self.hears(uid, op::SYS_HELLO, &hello);
    }

    fn meets_all(&self) {
        for uid in [CTRL, STRANGER, SOURCE, OTHER] {
            self.meets(uid, DeviceFeature::V2IP_SOURCE);
        }
        self.frames();
    }

    fn hears(&self, from: DeviceUid, opcode: Opcode, payload: &[u8]) {
        let d = datagram(from, opcode, 0x30, payload);
        self.remote.shared.process_datagram(&d, FROM);
    }

    fn told(&self, from: DeviceUid, operation: MeshOperation) {
        self.hears(from, op::MESH_OPERATION, &build_mesh_operation(&operation));
    }

    /// Learns the unit `uid` sending to 234.9.`n`.1 to 3 for video, audio
    /// and ancillary data, from that unit's own frames.
    fn learns_source(&self, uid: DeviceUid, n: u8) -> V2ipStreamSources {
        let mut sender = V2ipUnitInput::new("Source");
        sender.video = V2ipRouteTarget::new(Ipv4Addr::new(234, 9, n, 1));
        sender.audio = V2ipRouteTarget::new(Ipv4Addr::new(234, 9, n, 2));
        sender.anc = V2ipRouteTarget::new(Ipv4Addr::new(234, 9, n, 3));
        let unit = rig_of(Config {
            uid: Some(uid),
            ..config(V2ipUnit::new(Some(sender), None))
        });
        unit.remote.shared.announce();
        unit.remote.shared.describe_own_unit(Instant::now(), true);
        for frame in unit.frames() {
            self.remote.shared.process_datagram(&frame, FROM);
        }
        self.frames();
        let stream = |kind, last, port| V2ipStreamSource {
            kind,
            ip: Ipv4Addr::new(234, 9, n, last),
            port,
        };
        V2ipStreamSources {
            uid,
            video: stream(StreamKind::Video, 1, 50020),
            audio: stream(StreamKind::Audio, 2, 50022),
            anc: stream(StreamKind::Anc, 3, 50021),
            arc: None,
        }
    }

    fn switched(&self, from: DeviceUid, sink: DeviceUid, video: Ipv4Addr, audio: Ipv4Addr) {
        let mut p = sink.as_bytes().to_vec();
        p.extend(video.octets());
        p.extend(audio.octets());
        p.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        self.hears(from, op::V2IP_SOURCE_SWITCH, &p);
    }

    fn frames(&self) -> Vec<Vec<u8>> {
        drain(&self.sent)
    }

    /// The payloads sent under `opcode` since the last call, and forgets the
    /// rest.
    fn payloads(&self, opcode: Opcode) -> Vec<Vec<u8>> {
        payloads(&self.frames(), opcode)
    }

    fn membership_reports(&self) -> Vec<MeshMembership> {
        reports(&self.frames())
    }
}

fn payloads(frames: &[Vec<u8>], opcode: Opcode) -> Vec<Vec<u8>> {
    frames
        .iter()
        .filter(|f| f[20..22] == opcode.0.to_le_bytes())
        .map(|f| f[HEADER_LEN..].to_vec())
        .collect()
}

fn reports(frames: &[Vec<u8>]) -> Vec<MeshMembership> {
    payloads(frames, op::MESH_OPERATION)
        .iter()
        .filter(|p| p[0] == 0xFF)
        .map(|p| {
            let uid = |at: usize| DeviceUid::from_array(p[at..at + 16].try_into().expect("a uid"));
            assert_eq!(p[20..24], [0; 4], "flagged as lost");
            following(uid(4), u32::from_le_bytes([p[24], p[25], p[26], p[27]]))
        })
        .collect()
}

// ---- routes ----

#[test]
fn a_switch_is_reported_at_once_and_handed_on() {
    let rig = member();
    let streams = rig.learns_source(SOURCE, 1);
    rig.switched(CTRL, ME, streams.video.ip, NONE);

    assert_eq!(
        drain(&rig.heard.routes),
        [Some(V2ipUnitRoute::new(streams))]
    );
    assert_eq!(
        rig.remote.v2ip_unit_route(),
        Some(V2ipUnitRoute::new(streams))
    );

    let frames = rig.frames();
    let order: Vec<u8> = frames.iter().map(|f| f[20]).collect();
    assert_eq!(
        order,
        [0x02, 0x26, 0x44, 0x3C, 0x20, 0x3B, 0x39, 0x31, 0x31, 0x08]
    );
    let one = |opcode| payloads(&frames, opcode).remove(0);
    let bays = one(op::SYS_BAY_CONFIG);
    assert_eq!(bays[61..66], [127, 1, 0, 1, 1], "the output's record");

    // One input, bit 0 for inputs, from port 1.
    let mut mapping = vec![3, 0, 1, 0, 0, 0, 0, 0];
    mapping.extend([0x51; 16]);
    assert_eq!(one(op::V2IP_BAY_MAPPINGS), mapping);

    let played = one(op::V2IP_DEVICE_CFG);
    assert_eq!(played.len(), 256);
    let mut sink = vec![234, 9, 1, 1, 0x64, 0xC3, 0, 0];
    sink.extend([234, 9, 1, 2, 0x66, 0xC3, 0, 0]);
    sink.extend([234, 9, 1, 3, 0x65, 0xC3, 0, 0]);
    sink.extend([0; 8]);
    assert_eq!(played[88..120], sink);
    assert_eq!(one(op::V2IP_LINK_REMOTE), [0x51; 16]);
    // Output 127, selected and played port 1, not scrambled, audio port 1,
    // and not this unit's own choice.
    assert_eq!(one(op::MX_ROUTE), [127, 0, 1, 0, 1, 0, 0, 1, 0, 0]);
}

/// The route as another client of this library reads it, once the unit
/// played something and once it stopped.
#[test]
fn a_peer_reads_the_route() {
    let rig = member();
    let streams = rig.learns_source(SOURCE, 1);
    let peer = rig_of(Config {
        uid: Some(STRANGER),
        ..Config::default()
    });
    let relay = |rig: &Rig| {
        for f in rig.frames() {
            peer.remote.shared.process_datagram(&f, FROM);
        }
    };
    let video = || {
        let bay = BayUid::new(ME, 127);
        peer.remote.bay(bay).expect("the output").video_source
    };
    rig.remote.shared.announce();
    rig.switched(CTRL, ME, streams.video.ip, NONE);
    relay(&rig);
    assert_eq!(video(), Some(BayUid::new(ME, 1)));

    rig.switched(CTRL, ME, NONE, NONE);
    assert_eq!(drain(&rig.heard.routes).last(), Some(&None));
    relay(&rig);
    assert_eq!(video(), None);
}

#[test]
fn a_cleared_route_names_no_ports() {
    let rig = member();
    let streams = rig.learns_source(SOURCE, 1);
    rig.switched(CTRL, ME, streams.video.ip, NONE);
    rig.frames();
    rig.switched(CTRL, ME, NONE, NONE);
    let frames = rig.frames();
    let one = |opcode| payloads(&frames, opcode).remove(0);
    assert_eq!(
        one(op::MX_ROUTE),
        [127, 0, 0xFE, 0xFF, 0xFE, 0xFF, 0, 0xFF, 0xFF, 0]
    );
    assert_eq!(one(op::SYS_BAY_CONFIG)[64..66], [0xFF, 0xFF]);
    assert_eq!(one(op::V2IP_DEVICE_CFG)[88..120], [0; 32]);
    assert_eq!(one(op::V2IP_LINK_REMOTE), [0; 16]);
}

#[test]
fn audio_and_video_switch_apart() {
    let rig = member();
    let first = rig.learns_source(SOURCE, 1);
    let second = rig.learns_source(OTHER, 2);
    let ports = |rig: &Rig| rig.payloads(op::MX_ROUTE).remove(0)[4..9].to_vec();
    let mixed = Some(V2ipUnitRoute {
        streams: V2ipStreamSources {
            audio: second.audio,
            ..first
        },
        audio_source: OTHER,
        audio_format: None,
    });

    rig.switched(CTRL, ME, first.video.ip, second.audio.ip);
    assert_eq!(rig.remote.v2ip_unit_route(), mixed);
    assert_eq!(ports(&rig), [1, 0, 0, 2, 0]);

    // The audio follows the picture again.
    rig.switched(CTRL, ME, first.video.ip, NONE);
    assert_eq!(
        rig.remote.v2ip_unit_route(),
        Some(V2ipUnitRoute::new(first))
    );
    assert_eq!(ports(&rig), [1, 0, 0, 1, 0]);

    // The picture stays.
    rig.switched(CTRL, ME, NONE, second.audio.ip);
    assert_eq!(rig.remote.v2ip_unit_route(), mixed);
    assert_eq!(ports(&rig), [1, 0, 0, 2, 0]);
}

/// A switch names no ports, so an address nobody reports plays at the
/// standard ones, with the video's group for the ancillary data.
#[test]
fn an_unknown_address_plays_at_the_standard_ports() {
    let rig = member();
    let video = Ipv4Addr::new(234, 8, 8, 8);
    let audio = Ipv4Addr::new(234, 8, 8, 9);
    let returns = Cfg {
        arc_ip: "234.7.7.7",
        arc_port: 50023,
        ..Cfg::addresses(OTHER, "234.6.6")
    };
    rig.hears(OTHER, op::V2IP_DEVICE_CFG, &returns.bytes());
    rig.switched(CTRL, ME, video, audio);
    let route = rig.remote.v2ip_unit_route().expect("a route");
    let is = |s: V2ipStreamSource| (s.kind, s.ip, s.port);
    assert_eq!(is(route.streams.video), (StreamKind::Video, video, 50020));
    assert_eq!(is(route.streams.audio), (StreamKind::Audio, audio, 50022));
    assert_eq!(is(route.streams.anc), (StreamKind::Anc, video, 50021));
    assert!(route.streams.uid.is_zero() && route.audio_source.is_zero());
    let frames = rig.frames();
    assert!(payloads(&frames, op::V2IP_BAY_MAPPINGS).is_empty());
    assert_eq!(
        payloads(&frames, op::MX_ROUTE)[0][4..9],
        [0xFE, 0xFF, 0, 0xFF, 0xFF]
    );
}

#[test]
fn an_audio_return_plays_at_its_own_port() {
    let rig = member();
    let streams = rig.learns_source(SOURCE, 1);
    let returned = Ipv4Addr::new(234, 7, 7, 7);
    let report = Cfg {
        arc_ip: "234.7.7.7",
        arc_port: 50023,
        ..Cfg::addresses(OTHER, "234.6.6")
    };
    rig.hears(OTHER, op::V2IP_DEVICE_CFG, &report.bytes());
    rig.switched(CTRL, ME, streams.video.ip, returned);
    let route = rig.remote.v2ip_unit_route().expect("a route");
    assert_eq!(route.streams.video, streams.video);
    let audio = route.streams.audio;
    assert_eq!(
        (audio.kind, audio.ip, audio.port),
        (StreamKind::Audio, returned, 50023)
    );
    assert!(route.audio_source.is_zero());
}

#[test]
fn its_own_input_is_port_0() {
    let rig = member();
    rig.switched(CTRL, ME, input().video.ip, NONE);
    let route = rig.remote.v2ip_unit_route().expect("a route");
    assert_eq!(route.streams.uid, ME);
    let frames = rig.frames();
    assert_eq!(payloads(&frames, op::MX_ROUTE)[0][4..9], [0, 0, 0, 0, 0]);
    assert!(payloads(&frames, op::V2IP_BAY_MAPPINGS).is_empty());
}

#[test]
fn a_manual_switch_keeps_its_ports_and_format() {
    let rig = member();
    let known = rig.learns_source(SOURCE, 1);
    let mut p = ME.as_bytes().to_vec();
    p.extend([234, 9, 1, 1, 0x01, 0x10, 0, 0]);
    p.extend([234, 5, 5, 2, 0x02, 0x10, 0, 0]);
    p.extend([234, 5, 5, 3, 0x03, 0x10, 0, 0]);
    p.extend([0x00, 0x77, 0x01, 0x00, 6, 0, 0, 0]);
    rig.hears(CTRL, op::V2IP_MANUAL_SRC_SWITCH, &p);
    let route = drain(&rig.heard.routes).remove(0).expect("a route");
    assert_eq!(route.streams.video.ip, known.video.ip);
    assert_eq!(route.streams.video.port, 0x1001);
    assert_eq!(route.streams.audio.port, 0x1002);
    assert_eq!(route.streams.anc.port, 0x1003);
    assert_eq!(route.streams.uid, SOURCE, "found by its address");
    assert!(route.audio_source.is_zero());
    assert_eq!(
        route.audio_format,
        Some(V2ipAudioFormat {
            sample_rate: 96000,
            channels: 6
        })
    );
    let sink = rig.payloads(op::V2IP_DEVICE_CFG).remove(0);
    assert_eq!(sink[88..117], p[16..45]);

    rig.hears(CTRL, op::V2IP_MANUAL_SRC_SWITCH, &p[..39]);
    assert!(drain(&rig.heard.routes).is_empty(), "cut short");
    p[16..40].fill(0);
    rig.hears(CTRL, op::V2IP_MANUAL_SRC_SWITCH, &p);
    assert_eq!(drain(&rig.heard.routes), [None]);
}

#[test]
fn only_management_routes_this_unit() {
    let rig = member();
    let video = rig.learns_source(SOURCE, 1).video.ip;
    rig.switched(STRANGER, ME, video, NONE);
    rig.switched(CTRL, OTHER, video, NONE);
    let mut manual = ME.as_bytes().to_vec();
    manual.extend([234, 5, 5, 1, 1, 1, 0, 0].repeat(3));
    rig.hears(STRANGER, op::V2IP_MANUAL_SRC_SWITCH, &manual);
    assert!(drain(&rig.heard.routes).is_empty());
    assert!(rig.frames().is_empty());

    rig.meets(STRANGER, DeviceFeature::MANAGER);
    rig.switched(STRANGER, ME, video, NONE);
    assert_eq!(
        drain(&rig.heard.routes).len(),
        1,
        "a management application"
    );

    let sender = rig_of(Config {
        mesh_membership: following(CTRL, 7),
        ..config(V2ipUnit::new(Some(input()), None))
    });
    sender.meets_all();
    sender.switched(CTRL, ME, video, NONE);
    assert!(drain(&sender.heard.routes).is_empty(), "it has no output");
}

#[test]
fn a_route_picked_here_is_reported_as_its_own() {
    let rig = member();
    let mut streams = rig.learns_source(SOURCE, 1);
    streams.uid = DeviceUid::ZERO;
    let picked = V2ipUnitRoute::new(streams);
    rig.remote.set_v2ip_unit_route(Some(picked)).expect("set");
    let frames = rig.frames();
    assert_eq!(
        payloads(&frames, op::MX_ROUTE),
        [[127, 0, 1, 0, 1, 0, 0, 1, 0, 1]]
    );
    assert_eq!(payloads(&frames, op::V2IP_LINK_REMOTE), [[0x51; 16]]);
    let held = rig.remote.v2ip_unit_route().expect("held");
    assert_eq!((held.streams.uid, held.audio_source), (SOURCE, SOURCE));
    assert!(drain(&rig.heard.routes).is_empty(), "the caller knows");

    streams.uid = SOURCE;
    streams.audio = V2ipStreamSource::default();
    let silent = V2ipUnitRoute::new(streams);
    rig.remote.set_v2ip_unit_route(Some(silent)).expect("set");
    let route = rig.payloads(op::MX_ROUTE).remove(0);
    assert_eq!(
        route[4..9],
        [1, 0, 0, 0xFF, 0xFF],
        "no audio to have a source"
    );

    let sender = rig_of(config(V2ipUnit::new(Some(input()), None)));
    sender.remote.shared.describe_own_unit(Instant::now(), true);
    assert!(sender.payloads(op::V2IP_LINK_REMOTE).is_empty());
    assert!(matches!(
        sender.remote.set_v2ip_unit_route(None),
        Err(ControlError::Unsupported(_))
    ));
}

/// A unit keeps the port it got, and one frame names 88 of them: signed, a
/// frame has no room for more.
#[test]
fn sources_keep_their_ports_until_there_are_none_left() {
    let rig = member();
    let plays = |n: u8| {
        let mut route = V2ipUnitRoute::default();
        route.streams.uid = DeviceUid::from_array([n; 16]);
        route.streams.video.ip = Ipv4Addr::new(234, 0, 0, n);
        rig.remote.set_v2ip_unit_route(Some(route)).expect("set");
        let frames = rig.frames();
        let port = payloads(&frames, op::MX_ROUTE)[0][4];
        (port, payloads(&frames, op::V2IP_BAY_MAPPINGS))
    };
    for n in 101..=226 {
        assert_eq!(plays(n).0, n - 100);
    }
    let (port, mapping) = plays(103);
    assert_eq!(port, 3);
    let pages: Vec<_> = mapping.iter().map(|p| (p[..4].to_vec(), p.len())).collect();
    assert_eq!(
        pages,
        [
            (vec![177, 0, 1, 0], 8 + 88 * 16),
            (vec![77, 0, 89, 0], 8 + 38 * 16)
        ]
    );
    assert_eq!(mapping[1][8..24], [189; 16]);
    let (port, mapping) = plays(230);
    assert_eq!((port, mapping[0].len()), (1, 24), "it starts over");
}

// ---- the groups the input sends to ----

fn assigned(uid: DeviceUid, video: [u8; 4]) -> Vec<u8> {
    let mut p = uid.as_bytes().to_vec();
    p.extend(video);
    p.extend([0x64, 0xC3, 0, 0, 234, 4, 4, 2, 0x66, 0xC3, 0, 0]);
    p.extend([234, 4, 4, 3, 0x65, 0xC3, 0, 0]);
    p.resize(256, 0);
    p
}

#[test]
fn assigned_groups_are_handed_on() {
    let rig = member();
    let group = |last, port| V2ipRouteTarget {
        ip: Ipv4Addr::new(234, 4, 4, last),
        port,
    };
    let (video, audio, anc) = (group(1, 50020), group(2, 50022), group(3, 50021));
    let p = assigned(ME, [234, 4, 4, 1]);
    rig.hears(CTRL, op::V2IP_DEVICE_CFG, &p);
    let asked = V2ipStreamsRequest::Use { video, audio, anc };
    assert_eq!(drain(&rig.heard.streams), [asked]);
    assert!(rig.frames().is_empty(), "it does not send there yet");

    // Sending there, it confirms a repeat by itself.
    let mut unit = transceiver();
    let mine = unit.input.as_mut().expect("an input");
    (mine.video, mine.audio, mine.anc) = (video, audio, anc);
    rig.remote.set_v2ip_unit(unit).expect("changed");
    rig.frames();
    rig.hears(CTRL, op::V2IP_DEVICE_CFG, &p);
    assert!(drain(&rig.heard.streams).is_empty());
    assert_eq!(rig.payloads(op::V2IP_DEVICE_CFG)[0][16..40], p[16..40]);

    for (from, p) in [
        (STRANGER, assigned(ME, [234, 4, 4, 9])),
        (CTRL, assigned(OTHER, [234, 4, 4, 9])),
        // A settings write.
        (CTRL, assigned(ME, [0; 4])),
        (CTRL, assigned(ME, [234, 4, 4, 9])[..63].to_vec()),
    ] {
        rig.hears(from, op::V2IP_DEVICE_CFG, &p);
    }
    assert!(drain(&rig.heard.streams).is_empty());
}

#[test]
fn a_unit_is_asked_to_pick_its_groups() {
    let rig = member();
    let regenerate = MeshOperation::regenerate_addresses;
    let automatic = MeshOperation::auto_addresses;
    rig.told(STRANGER, regenerate(ME));
    rig.told(CTRL, regenerate(OTHER));
    rig.told(STRANGER, automatic(ME));
    assert!(drain(&rig.heard.streams).is_empty());
    rig.told(CTRL, regenerate(ME));
    rig.told(CTRL, automatic(ME));
    assert_eq!(
        drain(&rig.heard.streams),
        [
            V2ipStreamsRequest::Regenerate,
            V2ipStreamsRequest::Automatic
        ]
    );

    let player = rig_of(Config {
        mesh_membership: following(CTRL, 7),
        ..config(V2ipUnit::new(None, Some(V2ipUnitOutput::new("Player"))))
    });
    player.meets_all();
    player.told(CTRL, regenerate(ME));
    player.hears(CTRL, op::V2IP_DEVICE_CFG, &assigned(ME, [234, 4, 4, 1]));
    assert!(drain(&player.heard.streams).is_empty(), "it has no input");
}

// ---- names ----

/// A rename is asked of the caller, an empty one included, and reported once
/// it sets the name.
#[test]
fn a_bay_is_renamed_by_management_alone() {
    let rig = member();
    let renamed = |from, port: u16, name: &[u8]| {
        let mut p = ME.as_bytes().to_vec();
        p.extend(port.to_le_bytes());
        p.extend(name);
        p.resize(40, 0);
        rig.hears(from, op::CHANGE_BAY_NAME, &p);
        drain(&rig.heard.renames)
    };
    assert!(renamed(STRANGER, 0, b"Theirs").is_empty());
    assert_eq!(renamed(CTRL, 127, b""), [(ME, 127, String::new())]);
    // Units keep 15 characters.
    let asked = renamed(CTRL, 0, b"Caf\xE9 downstairs");
    let name = "Café downstairs";
    assert_eq!(asked, [(ME, 0, name.to_owned())]);
    assert!(rig.frames().is_empty(), "the caller has not set it");

    let mut unit = transceiver();
    unit.input.as_mut().expect("an input").name = name.into();
    rig.remote.set_v2ip_unit(unit).expect("a name a unit takes");
    let bays = rig.payloads(op::SYS_BAY_CONFIG).remove(0);
    assert_eq!(bays[21..37], *b"Caf\xE9 downstairs\0");
}

// ---- hiding ----

fn hide(target: DeviceUid, port: u16, flag: u8) -> Vec<u8> {
    let mut p = target.as_bytes().to_vec();
    p.extend(port.to_le_bytes());
    p.push(flag);
    p.extend(poisoned(5));
    p
}

/// A hide is asked of the caller, and reported once it sets it.
#[test]
fn a_bay_is_hidden_by_management_alone() {
    let rig = member();
    let asked = |from, p: &[u8]| {
        rig.hears(from, op::BAY_HIDE, p);
        drain(&rig.heard.hides)
    };
    assert_eq!(asked(CTRL, &hide(ME, 127, 1)), [(127, true)]);
    assert_eq!(asked(CTRL, &hide(ME, 0, 1)), [(0, true)]);
    assert_eq!(asked(CTRL, &hide(ME, 127, 0)), [(127, false)]);
    assert_eq!(asked(CTRL, &hide(ME, 127, 2)), [(127, true)]);
    for (from, p) in [
        (STRANGER, hide(ME, 127, 1)),
        (CTRL, hide(OTHER, 127, 1)),
        // Another unit's input, and a port whose low byte alone is the output.
        (CTRL, hide(ME, 1, 1)),
        (CTRL, hide(ME, 0x017F, 1)),
        (CTRL, hide(ME, 127, 1)[..23].to_vec()),
    ] {
        assert!(asked(from, &p).is_empty(), "{p:?}");
    }
    assert!(rig.frames().is_empty(), "the caller has not set it");

    for (unit, own, other) in [
        (V2ipUnit::new(Some(input()), None), 0, 127),
        (
            V2ipUnit::new(None, Some(V2ipUnitOutput::new("Player"))),
            127,
            0,
        ),
    ] {
        let rig = rig_of(Config {
            mesh_membership: following(CTRL, 7),
            ..config(unit)
        });
        rig.meets_all();
        rig.hears(CTRL, op::BAY_HIDE, &hide(ME, other, 1));
        rig.hears(CTRL, op::BAY_HIDE, &hide(ME, own, 1));
        assert_eq!(drain(&rig.heard.hides), [(own, true)]);
    }
}

/// Every frame with a bay's status says it is hidden, for that bay alone.
#[test]
fn a_hidden_bay_is_reported_as_such() {
    for (input, output) in [(true, false), (false, true)] {
        let rig = member();
        let mut unit = with_signal(Some(signal()));
        unit.input.as_mut().expect("an input").hidden = input;
        unit.output.as_mut().expect("an output").hidden = output;
        rig.remote.set_v2ip_unit(unit).expect("changed");
        let frames = rig.frames();
        let expected = [8 | u8::from(input) << 1, u8::from(output) << 1];
        let bays = payloads(&frames, op::SYS_BAY_CONFIG).remove(0);
        assert_eq!([bays[53], bays[BAY_CONFIG_SIZE + 53]], expected);
        let status = payloads(&frames, op::BAY_STATUS).remove(0);
        assert_eq!([status[20], status[32 + 20]], expected);
        let signals = payloads(&frames, op::BAY_SIGNAL_STATUS);
        assert_eq!([signals[0][102], signals[1][102]], expected);
    }
}

// ---- membership ----

#[test]
fn it_joins_and_leaves_with_its_controller() {
    let rig = alone();
    rig.told(CTRL, MeshOperation::register_with_token(ME, CTRL, 7));
    assert_eq!(drain(&rig.heard.memberships), [following(CTRL, 7)]);
    assert_eq!(rig.remote.mesh_membership(), following(CTRL, 7));
    assert_eq!(rig.remote.mesh_controller(), CTRL);
    let frames = rig.frames();
    assert_eq!(frames[0][20], 0, "the hello");
    let order: Vec<u16> = frames[1..].iter().map(|f| u16::from(f[20])).collect();
    assert_eq!(order, WHOLE);
    assert_eq!(reports(&frames), [following(CTRL, 7)]);

    // A repeat is acknowledged, and is no news.
    rig.told(CTRL, MeshOperation::register_with_token(ME, CTRL, 7));
    let frames = rig.frames();
    assert_eq!(
        (frames.len(), reports(&frames)),
        (1, vec![following(CTRL, 7)])
    );
    assert!(drain(&rig.heard.memberships).is_empty());

    rig.told(STRANGER, MeshOperation::unregister(ME, CTRL));
    rig.told(CTRL, MeshOperation::unregister(OTHER, CTRL));
    assert!(rig.frames().is_empty());
    rig.told(CTRL, MeshOperation::unregister(ME, CTRL));
    assert_eq!(drain(&rig.heard.memberships), [MeshMembership::default()]);
    let frames = rig.frames();
    let left = build_mesh_operation(&MeshOperation::unregister(ME, CTRL));
    assert_eq!(payloads(&frames, op::MESH_OPERATION)[0], left);
    assert_eq!(reports(&frames)[0], MeshMembership::default());
    assert!(!rig.remote.features().has(DeviceFeature::MESH));

    // Asked again, it says it left, whoever asks.
    rig.told(STRANGER, MeshOperation::unregister(ME, CTRL));
    assert_eq!(rig.membership_reports(), [MeshMembership::default()]);
}

/// Each operation, who sends it to a member of [`CTRL`] holding token 7, and
/// what that member follows after.
#[test]
fn who_may_move_a_member() {
    let corrective = MeshOperationFlag::PROMOTE_CORRECTIVE;
    let none = MeshOperationFlag::default();
    let register = MeshOperation::register_with_token;
    let promote = MeshOperation::promote_controller_with_token;
    let invalid = DeviceUid::from_array([0xFF; 16]);
    let stays = following(CTRL, 7);
    let out = MeshMembership::default();
    let cases = [
        // The controller named in it may take it in, and another may not.
        (OTHER, register(ME, OTHER, 9), following(OTHER, 9)),
        (STRANGER, register(ME, OTHER, 9), stays),
        (CTRL, register(ME, OTHER, 9), following(OTHER, 9)),
        (OTHER, register(SOURCE, OTHER, 9), stays),
        (CTRL, register(ME, ME, 9), stays),
        (CTRL, register(ME, DeviceUid::ZERO, 9), stays),
        (CTRL, register(ME, invalid, 9), stays),
        (CTRL, register(ME, CTRL, 9), following(CTRL, 9)),
        (CTRL, MeshOperation::replace(ME, OTHER), out),
        (STRANGER, MeshOperation::replace(ME, OTHER), stays),
        (
            CTRL,
            MeshOperation::replace(CTRL, OTHER),
            following(OTHER, 7),
        ),
        (OTHER, MeshOperation::replace(CTRL, OTHER), stays),
        (CTRL, MeshOperation::replace(CTRL, ME), stays),
        (CTRL, MeshOperation::replace(SOURCE, OTHER), stays),
        // Every member of the old controller moves with its own token.
        (CTRL, promote(OTHER, CTRL, 0, none), following(OTHER, 7)),
        (OTHER, promote(OTHER, CTRL, 0, none), following(OTHER, 7)),
        (STRANGER, promote(OTHER, CTRL, 0, none), stays),
        (OTHER, promote(OTHER, SOURCE, 0, none), stays),
        (OTHER, promote(OTHER, DeviceUid::ZERO, 0, none), stays),
        (CTRL, promote(ME, CTRL, 0, none), stays),
        // Naming this unit, it moves alone.
        (OTHER, promote(OTHER, ME, 9, none), following(OTHER, 9)),
        (OTHER, promote(OTHER, ME, 9, corrective), stays),
        (
            OTHER,
            promote(OTHER, ME, 7, corrective),
            following(OTHER, 7),
        ),
        (
            OTHER,
            promote(OTHER, ME, 0, corrective),
            following(OTHER, 7),
        ),
        (CTRL, MeshOperation::unregister(ME, CTRL), out),
    ];
    for (from, operation, after) in cases {
        let rig = member();
        rig.told(from, operation);
        assert_eq!(
            rig.remote.mesh_membership(),
            after,
            "{from} sent {operation:?}"
        );
        let news = drain(&rig.heard.memberships);
        assert_eq!(news.is_empty(), after == stays, "{operation:?}");
    }
}

#[test]
fn a_unit_alone_takes_a_token_and_a_controller() {
    let rig = alone();
    rig.told(CTRL, MeshOperation::promote_controller(CTRL, OTHER));
    assert!(rig.remote.mesh_controller().is_zero(), "another's members");
    let promote = MeshOperation::promote_controller(CTRL, DeviceUid::ZERO);
    rig.told(CTRL, promote);
    assert_eq!(rig.remote.mesh_membership(), following(CTRL, 0));
    rig.frames();
    // From another manager: only one without a token takes the frame's.
    rig.meets(STRANGER, DeviceFeature::MANAGER);
    rig.told(STRANGER, MeshOperation::register_with_token(ME, CTRL, 5));
    assert_eq!(rig.remote.mesh_membership(), following(CTRL, 5));
    assert_eq!(rig.membership_reports().last(), Some(&following(CTRL, 5)));
    rig.told(STRANGER, MeshOperation::register_with_token(ME, CTRL, 6));
    assert_eq!(rig.remote.mesh_membership(), following(CTRL, 5));
    assert_eq!(rig.membership_reports(), [following(CTRL, 5)]);
    rig.told(CTRL, MeshOperation::promote_controller(CTRL, OTHER));
    assert_eq!(rig.membership_reports(), [following(CTRL, 5)], "a repeat");

    let rig = alone();
    let corrects = MeshOperationFlag::PROMOTE_CORRECTIVE;
    let corrected = MeshOperation::promote_controller_with_token(CTRL, ME, 8, corrects);
    rig.told(CTRL, corrected);
    assert_eq!(rig.remote.mesh_membership(), following(CTRL, 8));
}

/// While a dedicated controller is online, a promotion takes a member over
/// only for another dedicated one.
#[test]
fn a_dedicated_controller_keeps_its_members() {
    let promote = MeshOperation::promote_controller(OTHER, CTRL);
    let dedicated = |rig: &Rig, uid| {
        let mut state = lock(&rig.remote.shared.state);
        let hello = crate::types::ControllerHello::default();
        state.device_mut(uid).expect("known").controller_hello = Some(hello);
    };
    let rig = member();
    dedicated(&rig, CTRL);
    rig.told(OTHER, promote);
    assert_eq!(rig.remote.mesh_controller(), CTRL);
    dedicated(&rig, OTHER);
    rig.told(OTHER, promote);
    assert_eq!(rig.remote.mesh_controller(), OTHER);

    let rig = member();
    dedicated(&rig, CTRL);
    let mut state = lock(&rig.remote.shared.state);
    state.device_mut(CTRL).expect("known").online = false;
    drop(state);
    rig.told(OTHER, promote);
    assert_eq!(rig.remote.mesh_controller(), OTHER, "it was offline");
}

#[test]
fn a_membership_is_kept_through_a_restart() {
    let rig = member();
    assert!(rig.remote.features().has(DeviceFeature::MESH));
    rig.remote.shared.describe_own_unit(Instant::now(), true);
    assert_eq!(rig.membership_reports(), [following(CTRL, 7)]);

    let refused = |config| Remote::new(config, Arc::new(())).is_err();
    let with = |mesh_membership, config| Config {
        mesh_membership,
        ..config
    };
    assert!(refused(with(following(ME, 7), config(transceiver()))));
    let no_controller = following(DeviceUid::ZERO, 7);
    assert!(refused(with(no_controller, config(transceiver()))));
    assert!(refused(with(following(CTRL, 7), Config::default())));
}

#[test]
fn leaving_from_here_tells_the_mesh() {
    let rig = member();
    rig.remote.set_mesh_controller(DeviceUid::ZERO);
    assert_eq!(rig.remote.mesh_membership(), MeshMembership::default());
    let frames = rig.frames();
    let left = build_mesh_operation(&MeshOperation::unregister(ME, CTRL));
    assert_eq!(payloads(&frames, op::MESH_OPERATION)[0], left);
    assert_eq!(reports(&frames)[0], MeshMembership::default());
    assert!(drain(&rig.heard.memberships).is_empty(), "the caller knows");

    // Any other client only changes its announcement.
    let plain = rig_of(Config {
        uid: Some(ME),
        ..Config::default()
    });
    plain.remote.set_mesh_controller(CTRL);
    plain.told(CTRL, MeshOperation::unregister(ME, CTRL));
    plain.remote.set_mesh_controller(DeviceUid::ZERO);
    assert!(plain.payloads(op::MESH_OPERATION).is_empty());
}

// ---- the signal ----

fn signal() -> V2ipUnitSignal {
    let video = BayVideoDetails {
        svd: 16,
        width: 1920,
        height: 1080,
        colour: 2,
        bpp: 10,
        interlaced: false,
        hdr: true,
    };
    let mut signal = V2ipUnitSignal::new(video, 60);
    signal.non_integer = true;
    signal.audio = Some(V2ipAudioFormat {
        sample_rate: 48000,
        channels: 2,
    });
    signal
}

fn with_signal(signal: Option<V2ipUnitSignal>) -> V2ipUnit {
    let mut unit = transceiver();
    unit.input.as_mut().expect("an input").signal = signal;
    unit
}

#[test]
fn the_signal_is_reported_byte_for_byte() {
    let rig = member();
    rig.remote
        .set_v2ip_unit(with_signal(Some(signal())))
        .expect("changed");
    let frames = rig.frames();
    let one = |opcode| payloads(&frames, opcode).remove(0);
    let mut text = b"1920x1080".to_vec();
    text.resize(14, 0);
    // The mode, then 4:2:2, a rate over 1.001 and 10 bits.
    text.extend([16, 0x02 | 0x10 | 2 << 5]);
    let bays = one(op::SYS_BAY_CONFIG);
    assert_eq!(bays[37..53], text);
    assert_eq!(bays[53..57], [8, 0, 0, 0]);
    let status = one(op::BAY_STATUS);
    assert_eq!(status[2..18], text);
    assert_eq!(status[20..24], [8, 0, 0, 0]);

    let mut details = [0; 112];
    details[2] = 0b0110_0111;
    details[3] = 0b0001_1000;
    details[4] = 10;
    details[34] = 1;
    details[35] = 2;
    details[36..40].copy_from_slice(&48000u32.to_le_bytes());
    details[40..43].copy_from_slice(&[16, 2, 10]);
    details[48] = 60;
    details[58..60].copy_from_slice(&1920u16.to_le_bytes());
    details[68..70].copy_from_slice(&1080u16.to_le_bytes());
    details[102] = 8;
    assert_eq!(one(op::BAY_SIGNAL_STATUS), details);
}

/// The status of the output in each frame that has one, and the rest of what
/// those say of its signal.
fn output_reports(frames: &[Vec<u8>]) -> ([Vec<u8>; 3], [Vec<u8>; 3]) {
    let bays = payloads(frames, op::SYS_BAY_CONFIG).remove(0);
    let status = payloads(frames, op::BAY_STATUS).remove(0);
    let details = payloads(frames, op::BAY_SIGNAL_STATUS).remove(1);
    let bay = &bays[BAY_CONFIG_SIZE..];
    let record = &status[32..];
    assert_eq!(details[100..102], [127, 0]);
    (
        [&bay[53..57], &record[20..24], &details[102..106]].map(<[u8]>::to_vec),
        [&bay[37..53], &record[2..18], &details[..100]].map(<[u8]>::to_vec),
    )
}

/// An output that plays reports its signal as an input does, with the flags
/// a controller shows it by.
#[test]
fn the_signal_of_an_output_is_reported() {
    let rig = member();
    rig.remote
        .set_v2ip_unit(with_signal(Some(signal())))
        .expect("changed");
    let frames = rig.frames();
    let as_input = [
        payloads(&frames, op::SYS_BAY_CONFIG)[0][37..53].to_vec(),
        payloads(&frames, op::BAY_STATUS)[0][2..18].to_vec(),
        payloads(&frames, op::BAY_SIGNAL_STATUS)[0][..100].to_vec(),
    ];
    let (_, silent) = output_reports(&frames);
    let mut unit = transceiver();
    unit.output.as_mut().expect("an output").signal = Some(signal());
    let playing = Some(V2ipUnitRoute::new(V2ipStreamSources {
        uid: SOURCE,
        ..V2ipStreamSources::default()
    }));

    // Without a route it is switched off, whatever signal the caller gave.
    rig.remote.set_v2ip_unit(unit).expect("changed");
    let frames = rig.frames();
    let off = [0, 0x40, 0, 0].to_vec();
    assert_eq!(
        output_reports(&frames),
        ([off.clone(), off.clone(), off], silent.clone())
    );
    assert_eq!(payloads(&frames, op::BAY_SIGNAL_STATUS)[1][106..], [0; 6]);

    // Detected, and a display that is there.
    rig.remote.set_v2ip_unit_route(playing).expect("set");
    let frames = rig.frames();
    let on = [0x18, 0, 0, 0].to_vec();
    assert_eq!(
        output_reports(&frames),
        ([on.clone(), on.clone(), on], as_input)
    );
    let scaled = payloads(&frames, op::BAY_SIGNAL_STATUS).remove(1);
    assert_eq!(scaled[106..], [0, 0xA0, 0, 0, 0, 0]);

    // Playing a source that sends nothing.
    rig.remote.set_v2ip_unit(transceiver()).expect("changed");
    let none = vec![0; 4];
    assert_eq!(
        output_reports(&rig.frames()),
        ([none.clone(), none.clone(), none], silent)
    );
}

#[test]
fn a_peer_reads_the_signal() {
    let rig = member();
    let peer = rig_of(Config {
        uid: Some(STRANGER),
        ..Config::default()
    });
    let mut plain = signal();
    // No mode of the table: the measured size counts.
    (plain.video.svd, plain.video.width, plain.video.height) = (0, 1366, 768);
    plain.video.interlaced = true;
    rig.remote.shared.announce();
    rig.remote
        .set_v2ip_unit(with_signal(Some(plain)))
        .expect("changed");
    for f in rig.frames() {
        peer.remote.shared.process_datagram(&f, FROM);
    }
    let bay = peer.remote.bay(BayUid::new(ME, 0)).expect("the input");
    let details = bay.signal_details.expect("details");
    assert_eq!(details.video, Some(plain.video));
    assert_eq!(details.frame_rate, 59.94);
    assert!(details.status.has(BayStatus::SIGNAL_DETECTED));
    let audio = details.audio.expect("audio");
    assert_eq!((audio.channels, audio.sample_rate), (2, 48000));
}

#[test]
fn a_request_for_the_signal_is_answered_from_the_timer() {
    let rig = member();
    let now = Instant::now();
    rig.remote.shared.describe_own_unit(now, true);
    rig.frames();
    let tick = || {
        rig.remote.shared.describe_own_unit(now, false);
        rig.frames().iter().map(|f| f[20]).collect::<Vec<_>>()
    };
    rig.hears(STRANGER, op::BAY_SIGNAL_STATUS, OTHER.as_bytes());
    assert!(tick().is_empty(), "another unit was asked");
    rig.hears(STRANGER, op::BAY_SIGNAL_STATUS, &[]);
    assert_eq!(tick(), [0x39, 0x31, 0x31], "every unit was asked");
    rig.hears(STRANGER, op::BAY_SIGNAL_STATUS, &[]);
    rig.hears(CTRL, op::BAY_SIGNAL_STATUS, ME.as_bytes());
    assert!(rig.frames().is_empty(), "each request answered by itself");
    assert_eq!(tick(), [0x39, 0x31, 0x31]);
    assert!(tick().is_empty(), "answered twice");
    rig.hears(CTRL, op::BAY_SIGNAL_STATUS, ME.as_bytes());
    assert_eq!(tick(), [0x39, 0x31, 0x31]);
}

#[test]
fn a_signal_no_unit_can_read_is_refused() {
    let rig = alone();
    let changes: [fn(&mut V2ipUnitSignal); 5] = [
        |s| s.video.width = 0,
        |s| s.video.height = 0,
        |s| s.frame_rate = 0,
        |s| s.video.colour = 4,
        |s| s.video.bpp = 9,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut signal = signal();
        change(&mut signal);
        let unit = with_signal(Some(signal));
        assert!(rig.remote.set_v2ip_unit(unit).is_err(), "case {i}");
        let mut unit = transceiver();
        unit.output.as_mut().expect("an output").signal = Some(signal);
        assert!(rig.remote.set_v2ip_unit(unit).is_err(), "output, case {i}");
    }
}

#[test]
fn a_depth_of_16_bits_has_its_own_code() {
    let rig = member();
    let mut deep = signal();
    deep.video.bpp = 16;
    let unit = with_signal(Some(deep));
    rig.remote.set_v2ip_unit(unit).expect("changed");
    assert_eq!(rig.payloads(op::SYS_BAY_CONFIG)[0][52] >> 5, 4);
}

/// What could not be sent is due again at once.
#[test]
fn a_failed_report_is_sent_again() {
    let rig = member();
    let now = Instant::now();
    rig.remote.shared.describe_own_unit(now, true);
    lock(&rig.remote.shared.tx).set_conn(None);
    rig.remote.shared.describe_own_unit(now, true);
    lock(&rig.remote.shared.tx).set_conn(Some(connected()));
    rig.frames();
    rig.remote.shared.describe_own_unit(now, false);
    assert_eq!(rig.payloads(op::SYS_BAY_CONFIG).len(), 1);
}

// ---- leaving ----

/// Only a unit says it goes, as the last thing it sends, and a new start
/// shows it as there again.
#[test]
fn closing_says_goodbye() {
    let quiet = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = quiet.local_addr().expect("bound").port();
    drop(quiet);
    let on_loopback = |config| Config {
        target_ip: Some(Ipv4Addr::LOCALHOST),
        local_ip: Some(Ipv4Addr::LOCALHOST),
        port: Some(port),
        ..config
    };
    let features = |f: &Vec<u8>| {
        assert_eq!(f[20..22], [0, 0], "not a hello");
        let at = f.len() - 4;
        DeviceFeature::from_bits(u32::from_le_bytes(f[at..].try_into().expect("4 bytes")))
    };
    let rig = rig_of(on_loopback(config(transceiver())));
    for _ in 0..2 {
        rig.remote.start().expect("started on loopback");
        let first = rig.frames().remove(0);
        assert!(!features(&first).has(DeviceFeature::STATUS_REBOOT));
        rig.remote.close();
        let last = rig.frames().pop().expect("a goodbye");
        assert!(features(&last).has(DeviceFeature::STATUS_REBOOT));
        rig.remote.close();
        assert!(rig.frames().is_empty(), "closed already");
    }

    let plain = rig_of(on_loopback(Config {
        uid: Some(ME),
        ..Config::default()
    }));
    plain.remote.start().expect("started on loopback");
    std::thread::sleep(Duration::from_millis(50));
    plain.frames();
    plain.remote.close();
    assert!(plain.frames().is_empty());
}
