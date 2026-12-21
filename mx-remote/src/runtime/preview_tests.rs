// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The live preview receiver over real UDP multicast on the loopback
//! interface, each test on a group of its own.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use super::super::{lock, Config, ControlError, Remote};
use super::*;
use crate::event::Event;
use crate::testing::{datagram, hello_payload, uid_n};
use crate::types::{V2ipPrivacy, V2ipPrivacyStream};
use crate::wire::{op, rtp_jpeg_headers, DeviceFeature};

const FROM: Ipv4Addr = Ipv4Addr::new(10, 8, 8, 9);
const LOOPBACK: Ipv4Addr = Ipv4Addr::LOCALHOST;
const SETTLE: Duration = Duration::from_secs(3);

/// A client on the loopback interface that knows one OneIP unit.
struct Rig {
    remote: Remote,
    unit: DeviceUid,
    tap: Arc<super::super::tests::Tap>,
}

impl Rig {
    fn new() -> Self {
        Self::with(Config::default())
    }

    fn with(config: Config) -> Self {
        let remote = Remote::new(
            Config {
                uid: Some(uid_n(0xFE)),
                local_ip: Some(LOOPBACK),
                ..config
            },
            Arc::new(()),
        )
        .expect("a client given its own uid reads nothing from disk");
        let unit = uid_n(0x31);
        let hello = hello_payload(
            0x30,
            "Unit",
            "P9SN00000031",
            "5.1.9",
            DeviceFeature::V2IP_SOURCE,
        );
        remote
            .shared
            .process_datagram(&datagram(unit, op::SYS_HELLO, 0x30, &hello), FROM);
        let tap = Arc::new(super::super::tests::Tap::default());
        let sink = Arc::clone(&tap);
        lock(&remote.shared.tx).set_tap(Arc::new(move |frame: &[u8]| {
            sink.0.lock().expect("tap").push(frame.to_vec())
        }));
        Self { remote, unit, tap }
    }

    /// The unit reports `group` as its preview group.
    fn group(&self, group: Option<Ipv4Addr>) {
        let shared = &self.remote.shared;
        lock(&shared.state)
            .device_mut(self.unit)
            .expect("known")
            .v2ip_preview = group;
        shared.dispatch(vec![Event::V2ipPreviewChanged {
            device: self.unit,
            preview: group,
        }]);
    }

    /// The unit reports how it encrypts: `None` for not reported, then the
    /// preview entry or none.
    fn privacy(&self, report: Option<Option<V2ipPrivacyStream>>) {
        let shared = &self.remote.shared;
        let privacy = report.map(|_| V2ipPrivacy {
            video: clear(),
            audio: clear(),
            anc: clear(),
        });
        {
            let mut state = lock(&shared.state);
            let d = state.device_mut(self.unit).expect("known");
            d.v2ip_privacy = privacy;
            d.v2ip_preview_privacy = report.flatten();
        }
        shared.dispatch(vec![Event::V2ipPrivacyChanged {
            device: self.unit,
            privacy,
        }]);
    }
}

fn clear() -> V2ipPrivacyStream {
    V2ipPrivacyStream {
        group: Ipv4Addr::UNSPECIFIED,
        port: 0,
        version: 0,
        on: false,
        full_id: 0,
        short_id: 0,
        iv: [0; 8],
        key_generator: [0; 16],
        key_id: [0; 8],
        key_version: 0,
    }
}

/// A sender on the loopback interface.
fn sender() -> UdpSocket {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).expect("a socket");
    s.set_multicast_if_v4(&LOOPBACK).expect("loopback");
    s.set_multicast_loop_v4(true).expect("loop");
    s.bind(&SocketAddrV4::new(LOOPBACK, 0).into())
        .expect("bound");
    s.into()
}

/// A whole type 1 picture at quality 50, 320x256, in one packet.
fn picture(seq: u16, scan: u8) -> Vec<u8> {
    let mut p = vec![0x80, 0x9A];
    p.extend_from_slice(&seq.to_be_bytes());
    p.extend_from_slice(&u32::from(seq).to_be_bytes());
    p.extend_from_slice(&[
        0x11, 0x22, 0x33, 0x44, 0, 0, 0, 0, 0x01, 0x32, 0x28, 0x20, scan,
    ]);
    p
}

/// [`picture`] with an RTP header extension, as an encrypted one has.
fn extended(seq: u16, scan: u8) -> Vec<u8> {
    let plain = picture(seq, scan);
    let mut p = vec![0x90];
    p.extend_from_slice(&plain[1..12]);
    p.extend_from_slice(&[0xBE, 0xDE, 0, 1, 0, 0, 0, 0]);
    p.extend_from_slice(&plain[12..]);
    p
}

/// The JPEG [`picture`] makes.
fn jpeg_of(scan: u8) -> Vec<u8> {
    let mut j = rtp_jpeg_headers(1, 50, 320, 256);
    j.extend_from_slice(&[scan, 0xFF, 0xD9]);
    j
}

fn send(to: Ipv4Addr, packet: &[u8]) {
    sender()
        .send_to(packet, (to, V2IP_PREVIEW_PORT))
        .expect("sent");
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + SETTLE;
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Opens the preview and waits until the group is joined.
fn joined(rig: &Rig) -> V2ipPreview {
    let preview = rig
        .remote
        .open_v2ip_preview(rig.unit)
        .expect("a OneIP unit");
    until("joined", || preview.joined_at().is_some());
    preview
}

/// Sends `packet` until a datagram is seen, so the join has taken.
fn delivered(preview: &V2ipPreview, to: Ipv4Addr, packet: &[u8]) {
    let before = preview.last_datagram();
    let deadline = Instant::now() + SETTLE;
    while preview.last_datagram() == before {
        assert!(Instant::now() < deadline, "a datagram arrives");
        send(to, packet);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_unreported_preview_takes_only_packets_with_no_extension() {
    let rig = Rig::new();
    let group = Ipv4Addr::new(239, 77, 0, 1);
    rig.group(Some(group));
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let preview = rig
        .remote
        .open_v2ip_preview_with(rig.unit, move |f| {
            assert_eq!(f.jpeg[..], jpeg_of(0x07)[..]);
            counted.fetch_add(1, Ordering::SeqCst);
        })
        .expect("a OneIP unit");
    assert!(
        rig.tap.opcodes().contains(&op::V2IP_PRIVACY.0),
        "the unit is asked how it encrypts"
    );
    until("joined", || preview.joined_at().is_some());
    assert_eq!(preview.group(), Some(group));
    assert_eq!(preview.state(), V2ipPreviewState::Pending);
    delivered(&preview, group, &extended(1, 0x07));
    assert_eq!(preview.frame(), None, "one that may be encrypted");

    send(group, &picture(2, 0x07));
    let frame = preview.next_frame(0, SETTLE).expect("a picture");
    assert_eq!(frame.jpeg[..], jpeg_of(0x07)[..]);
    assert_eq!((frame.width, frame.height), (320, 256));
    assert_eq!((frame.count, frame.rtp_timestamp), (1, 2));
    assert_eq!(preview.state(), V2ipPreviewState::Receiving);
    until("called back", || calls.load(Ordering::SeqCst) == 1);
}

#[test]
fn a_new_privacy_report_waits_for_a_picture_under_it() {
    let rig = Rig::new();
    let group = Ipv4Addr::new(239, 77, 0, 14);
    rig.group(Some(group));
    rig.privacy(Some(None));
    let preview = joined(&rig);
    delivered(&preview, group, &picture(1, 0x07));
    until("a picture", || preview.frame().is_some());
    assert_eq!(preview.state(), V2ipPreviewState::Receiving);
    rig.privacy(None);
    assert_eq!(
        preview.state(),
        V2ipPreviewState::Pending,
        "a possible restart"
    );
    rig.privacy(Some(None));
    assert_eq!(preview.state(), V2ipPreviewState::Waiting, "reported again");
}

#[test]
fn a_reported_clear_preview_takes_every_packet() {
    let rig = Rig::new();
    let group = Ipv4Addr::new(239, 77, 0, 13);
    rig.group(Some(group));
    for (n, report) in [(1, None), (2, Some(clear()))] {
        rig.privacy(Some(report));
        let preview = joined(&rig);
        assert_eq!(preview.state(), V2ipPreviewState::Waiting, "report {n}");
        delivered(&preview, group, &extended(n, 0x07));
        assert_eq!(preview.next_frame(0, SETTLE).map(|f| f.count), Some(1));
        assert_eq!(preview.state(), V2ipPreviewState::Receiving);
        preview.close();
    }
    let opened = rig.tap.opcodes();
    rig.privacy(None);
    let preview = joined(&rig);
    assert_eq!(
        preview.state(),
        V2ipPreviewState::Pending,
        "a possible restart"
    );
    assert_eq!(rig.tap.opcodes().len(), opened.len() + 1, "asked again");
    delivered(&preview, group, &extended(3, 0x07));
    assert_eq!(preview.frame(), None);
}

#[test]
fn the_receiver_follows_the_units_group() {
    let rig = Rig::new();
    let (first, second) = (Ipv4Addr::new(239, 77, 0, 2), Ipv4Addr::new(239, 77, 0, 3));
    rig.group(Some(first));
    rig.privacy(Some(None));
    let preview = joined(&rig);
    delivered(&preview, first, &picture(1, 0x01));
    assert_eq!(preview.next_frame(0, SETTLE).map(|f| f.count), Some(1));

    rig.group(Some(second));
    assert_eq!(preview.group(), Some(second));
    assert_eq!(preview.state(), V2ipPreviewState::Waiting);
    assert_eq!((preview.joined_at(), preview.last_datagram()), (None, None));
    assert_eq!(
        preview.frame().map(|f| f.count),
        Some(1),
        "the picture held"
    );
    until("joined again", || preview.joined_at().is_some());
    delivered(&preview, second, &picture(3, 0x03));
    let frame = preview.next_frame(1, SETTLE).expect("a picture");
    assert_eq!(frame.jpeg[..], jpeg_of(0x03)[..]);
    send(first, &picture(2, 0x02));
    std::thread::sleep(Duration::from_millis(300));
    let frame = preview.frame().expect("a picture");
    assert_eq!(
        frame.jpeg[..],
        jpeg_of(0x03)[..],
        "nothing from the old group"
    );

    rig.group(None);
    assert_eq!(preview.state(), V2ipPreviewState::NoGroup);
    assert!(
        preview.receiver.lock().socket.is_none(),
        "the group is left"
    );
}

/// The first packet of a picture: [`picture`] without the marker bit.
fn opening(seq: u16, ts: u32, scan: u8) -> Vec<u8> {
    let mut p = picture(seq, scan);
    p[1] = 0x1A;
    p[4..8].copy_from_slice(&ts.to_be_bytes());
    p
}

/// The rest of the picture [`opening`] began, at offset 1.
fn closing(seq: u16, ts: u32, scan: u8) -> Vec<u8> {
    let mut p = picture(seq, scan);
    p[4..8].copy_from_slice(&ts.to_be_bytes());
    p[15] = 1;
    p
}

#[test]
fn a_new_group_starts_no_picture_from_the_old_ones_packets() {
    let rig = Rig::new();
    let (first, second) = (Ipv4Addr::new(239, 77, 0, 10), Ipv4Addr::new(239, 77, 0, 11));
    rig.group(Some(first));
    rig.privacy(Some(None));
    let preview = joined(&rig);
    delivered(&preview, first, &opening(1, 9, 0x01));
    rig.group(Some(second));
    until("joined again", || preview.joined_at().is_some());
    delivered(&preview, second, &closing(2, 9, 0x02));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(preview.frame(), None);
}

#[test]
fn a_datagram_read_for_an_earlier_join_is_not_taken() {
    let rig = Rig::new();
    rig.privacy(Some(None));
    let preview = rig
        .remote
        .open_v2ip_preview(rig.unit)
        .expect("a OneIP unit");
    let generation = preview.receiver.lock().generation;
    rig.group(Some(Ipv4Addr::new(239, 77, 0, 12)));
    preview.receiver.take(&picture(1, 0x01), generation);
    assert_eq!(preview.frame(), None);
    preview.receiver.take(&picture(1, 0x01), generation + 1);
    assert!(preview.frame().is_some(), "taken for the join in hand");
    preview.receiver.stop();
    preview.receiver.take(&picture(2, 0x01), generation + 1);
    assert_eq!(
        preview.frame().map(|f| f.count),
        Some(1),
        "nor once stopped"
    );
}

#[test]
fn a_closed_handle_is_called_back_no_more() {
    let rig = Rig::new();
    rig.privacy(Some(None));
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let one = rig
        .remote
        .open_v2ip_preview_with(rig.unit, move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
        })
        .expect("a OneIP unit");
    let two = rig
        .remote
        .open_v2ip_preview(rig.unit)
        .expect("a OneIP unit");
    let generation = two.receiver.lock().generation;
    two.receiver.take(&picture(1, 0x01), generation);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    one.close();
    two.receiver.take(&picture(2, 0x01), generation);
    assert_eq!(two.frame().map(|f| f.count), Some(2));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn handles_share_a_receiver_until_the_last_closes() {
    let rig = Rig::new();
    let group = Ipv4Addr::new(239, 77, 0, 4);
    rig.group(Some(group));
    rig.privacy(Some(None));
    let one = joined(&rig);
    let two = rig
        .remote
        .open_v2ip_preview(rig.unit)
        .expect("a OneIP unit");
    assert!(Arc::ptr_eq(&one.receiver, &two.receiver));

    one.close();
    one.close();
    assert_eq!(one.state(), V2ipPreviewState::Closed);
    let started = Instant::now();
    assert_eq!(one.next_frame(0, SETTLE), None);
    assert!(started.elapsed() < SETTLE, "no wait once closed");
    delivered(&two, group, &picture(1, 0x01));
    assert!(two.next_frame(0, SETTLE).is_some(), "the other goes on");

    let held = two.frame().map_or(0, |f| f.count);
    let waiting = std::thread::scope(|s| {
        let waiter = s.spawn(|| {
            let started = Instant::now();
            (two.next_frame(held, SETTLE), started.elapsed())
        });
        std::thread::sleep(Duration::from_millis(100));
        two.close();
        waiter.join().expect("the waiter")
    });
    assert_eq!(waiting.0, None);
    assert!(waiting.1 < SETTLE, "a close wakes a waiter");
    assert!(two.receiver.lock().stopped);
    assert!(two.receiver.lock().socket.is_none());

    let three = rig
        .remote
        .open_v2ip_preview(rig.unit)
        .expect("a OneIP unit");
    assert!(
        !Arc::ptr_eq(&two.receiver, &three.receiver),
        "a new receiver"
    );
}

#[test]
fn frames_skip_to_the_newest_and_end_when_idle() {
    let rig = Rig::new();
    let group = Ipv4Addr::new(239, 77, 0, 5);
    rig.group(Some(group));
    rig.privacy(Some(None));
    let preview = joined(&rig);
    delivered(&preview, group, &picture(1, 0x01));
    until("three pictures", || {
        send(group, &picture(0, 0x02));
        preview.frame().is_some_and(|f| f.count >= 3)
    });
    // Whatever was still on its way.
    std::thread::sleep(Duration::from_millis(200));
    let newest = preview.frame().map(|f| f.count);
    let started = Instant::now();
    let counts: Vec<u64> = preview
        .frames(Duration::from_millis(200))
        .map(|f| f.count)
        .collect();
    assert_eq!(counts.first().copied(), newest);
    assert_eq!(counts.len(), 1, "only the newest: {counts:?}");
    assert!(started.elapsed() >= Duration::from_millis(200));
}

#[test]
fn closing_the_client_closes_its_previews() {
    let rig = Rig::new();
    rig.group(Some(Ipv4Addr::new(239, 77, 0, 6)));
    rig.privacy(Some(None));
    let preview = joined(&rig);
    rig.remote.close();
    assert_eq!(preview.state(), V2ipPreviewState::Closed);
    assert!(preview.receiver.lock().socket.is_none());
    let started = Instant::now();
    assert_eq!(preview.next_frame(0, SETTLE), None);
    assert!(started.elapsed() < SETTLE, "no wait once closed");
}

/// Linux-only: the endpoint is pinned to lo by its name, which the tests look
/// up on Linux alone.
#[test]
#[cfg(target_os = "linux")]
fn a_new_local_address_is_a_new_join() {
    // Named by interface, so the endpoint stays on lo whatever address is
    // selected, and to one unicast target, which needs no broadcast address.
    let rig = Rig::with(Config {
        interface: Some(crate::wire::name_holding(LOOPBACK).expect("lo has a name")),
        target_ip: Some(LOOPBACK),
        port: Some(MOVED_PORT),
        ..Config::default()
    });
    rig.group(Some(Ipv4Addr::new(239, 77, 0, 7)));
    let preview = joined(&rig);
    let generation = preview.receiver.lock().generation;
    // Another address on lo, which holds all of 127/8.
    let other = Ipv4Addr::new(127, 0, 0, 2);
    rig.remote.update_config(Some(other)).expect("moved");
    let g = preview.receiver.lock();
    assert_eq!(g.wanted.local_ip, Some(other));
    assert!(g.generation > generation);
}

/// The port [`a_new_local_address_is_a_new_join`] reopens its endpoint on,
/// which no other test sends to.
#[cfg(target_os = "linux")]
const MOVED_PORT: u16 = 18828;

#[test]
fn only_a_known_oneip_unit_has_a_preview() {
    let rig = Rig::new();
    assert!(matches!(
        rig.remote.open_v2ip_preview(uid_n(0x40)),
        Err(ControlError::UnknownDevice(_))
    ));
    let other = uid_n(0x41);
    let hello = hello_payload(
        0x30,
        "Amp",
        "P9SN00000041",
        "4.8.0",
        DeviceFeature::AUDIO_AMPLIFIER,
    );
    rig.remote
        .shared
        .process_datagram(&datagram(other, op::SYS_HELLO, 0x30, &hello), FROM);
    assert!(matches!(
        rig.remote.open_v2ip_preview(other),
        Err(ControlError::Unsupported(_))
    ));
}

/// A preview through a driver proxy, with the controller's answers handed
/// in directly and its relay stood in for from 127.0.0.2, which only Linux
/// gives.
#[cfg(all(feature = "proxy", target_os = "linux"))]
mod through_a_proxy {
    use super::super::super::proxy::{PreviewAnswer, PreviewKey};
    use super::*;

    const CONTROLLER: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

    fn rig() -> Rig {
        let config = crate::ProxyConfig::new(CONTROLLER, uid_n(0x50), [7; 32], "test");
        Rig::with(Config {
            proxy: Some(config),
            ..Config::default()
        })
    }

    fn answer(rig: &Rig, status: u8, relayed: bool, group: Option<SocketAddrV4>) -> PreviewAnswer {
        PreviewAnswer {
            unit: rig.unit,
            status,
            relayed,
            group,
            key: None,
        }
    }

    fn relayed(rig: &Rig) -> PreviewAnswer {
        let group = SocketAddrV4::new(Ipv4Addr::new(239, 1, 2, 3), 50024);
        answer(rig, 1, true, Some(group))
    }

    fn key(stream_key: u8) -> PreviewKey {
        PreviewKey {
            key_id: [0xA1; 8],
            key_generator: [0xB0; 16],
            key_version: 7,
            iv: [0xC1; 8],
            full_id: 1,
            stream_key: [stream_key; 16],
        }
    }

    fn relay_port(preview: &V2ipPreview) -> u16 {
        let g = preview.receiver.lock();
        let relay = g.ask.as_ref().expect("asking").relay.as_ref();
        relay
            .expect("a relay socket")
            .local_addr()
            .expect("bound")
            .port()
    }

    /// Sends `packet` to the preview's relay socket from `from`.
    fn relay(preview: &V2ipPreview, from: Ipv4Addr, packet: &[u8]) {
        let s = UdpSocket::bind((from, 0)).expect("bound");
        s.send_to(packet, (LOOPBACK, relay_port(preview)))
            .expect("sent");
    }

    fn open(rig: &Rig) -> V2ipPreview {
        rig.remote
            .open_v2ip_preview(rig.unit)
            .expect("a OneIP unit")
    }

    #[test]
    fn a_preview_waits_for_the_controller() {
        let rig = rig();
        let preview = open(&rig);
        assert_eq!(preview.state(), V2ipPreviewState::Pending);
        assert_eq!(preview.undecryptable_reason(), None);
        assert_ne!(relay_port(&preview), 0);
    }

    #[test]
    fn a_relayed_preview_takes_packets_from_the_controller_alone() {
        let rig = rig();
        let preview = open(&rig);
        rig.remote.shared.preview_answer(CONTROLLER, relayed(&rig));
        assert_eq!(preview.state(), V2ipPreviewState::Waiting);
        assert_eq!(preview.group(), None, "a relayed preview joins no group");
        assert!(preview.joined_at().is_some());

        relay(&preview, LOOPBACK, &picture(1, 0x11));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(preview.last_datagram(), None, "taken from another address");

        relay(&preview, CONTROLLER, &picture(2, 0x12));
        let frame = preview.next_frame(0, SETTLE).expect("a picture");
        assert_eq!(frame.jpeg[..], jpeg_of(0x12)[..]);
        assert_eq!(preview.state(), V2ipPreviewState::Receiving);
    }

    #[test]
    fn an_answer_with_a_group_is_joined() {
        let rig = rig();
        let preview = open(&rig);
        let group = Ipv4Addr::new(239, 77, 0, 20);
        let at = SocketAddrV4::new(group, V2IP_PREVIEW_PORT);
        rig.remote
            .shared
            .preview_answer(CONTROLLER, answer(&rig, 1, false, Some(at)));
        assert_eq!(preview.group(), Some(group));
        until("joined", || preview.joined_at().is_some());
        delivered(&preview, group, &picture(1, 0x21));
        let frame = preview.next_frame(0, SETTLE).expect("a picture");
        assert_eq!(frame.jpeg[..], jpeg_of(0x21)[..]);
    }

    #[test]
    fn an_answer_with_no_group_is_no_group() {
        let rig = rig();
        let preview = open(&rig);
        let mut a = answer(&rig, 0, false, None);
        a.key = Some(key(0xD0));
        rig.remote.shared.preview_answer(CONTROLLER, a);
        assert_eq!(preview.state(), V2ipPreviewState::NoGroup);
    }

    #[test]
    fn each_status_reads_as_its_state() {
        let group = Some(SocketAddrV4::new(Ipv4Addr::new(239, 1, 2, 3), 50024));
        for (status, state, reason) in [
            (2, V2ipPreviewState::Undecryptable, true),
            (3, V2ipPreviewState::Pending, false),
            (4, V2ipPreviewState::Undecryptable, true),
            (5, V2ipPreviewState::Undecryptable, true),
            (9, V2ipPreviewState::Pending, false),
        ] {
            let rig = rig();
            let preview = open(&rig);
            rig.remote
                .shared
                .preview_answer(CONTROLLER, answer(&rig, status, true, group));
            assert_eq!(preview.state(), state, "status {status}");
            assert_eq!(
                preview.undecryptable_reason().is_some(),
                reason,
                "status {status}"
            );
        }
        // Status 0 says it is encrypted, and is nothing without its key.
        let rig = rig();
        let preview = open(&rig);
        rig.remote
            .shared
            .preview_answer(CONTROLLER, answer(&rig, 0, true, group));
        assert_eq!(preview.state(), V2ipPreviewState::Pending);
    }

    /// [`picture`] with the full IV counter under id 1, its scan encrypted
    /// under `cipher`: CTR mode encrypts as it decrypts.
    fn encrypted(seq: u16, scan: u8, cipher: &PreviewCipher) -> Vec<u8> {
        let plain = picture(seq, scan);
        let mut p = vec![0x90];
        p.extend_from_slice(&plain[1..12]);
        p.extend_from_slice(&[0xBE, 0xDE, 0, 4, 0x1E]);
        p.extend_from_slice(&[0; 7]);
        p.extend_from_slice(&0x55u64.to_be_bytes());
        p.extend_from_slice(&plain[12..]);
        assert!(cipher.decrypt_packet(&mut p));
        p
    }

    #[test]
    fn an_encrypted_preview_decrypts_under_the_answers_key() {
        let rig = rig();
        let preview = open(&rig);
        let mut a = relayed(&rig);
        a.status = 0;
        a.key = Some(key(0xD0));
        rig.remote.shared.preview_answer(CONTROLLER, a);
        let k = key(0xD0);
        let cipher = PreviewCipher::from_parts(&k.stream_key, k.iv, k.full_id);
        let wrong = PreviewCipher::from_parts(&[0xD1; 16], k.iv, k.full_id);
        // Nothing tells a wrong key: its picture is noise.
        relay(&preview, CONTROLLER, &encrypted(1, 0x31, &wrong));
        let noise = preview.next_frame(0, SETTLE).expect("a picture");
        assert_ne!(noise.jpeg[..], jpeg_of(0x31)[..]);
        relay(&preview, CONTROLLER, &encrypted(2, 0x32, &cipher));
        let frame = preview.next_frame(noise.count, SETTLE).expect("a picture");
        assert_eq!(frame.jpeg[..], jpeg_of(0x32)[..], "not under its key");
    }

    /// A picture in two packets: the first, without the marker, and the
    /// rest at offset 1, both at timestamp `ts`.
    fn halves(ts: u16) -> (Vec<u8>, Vec<u8>) {
        let mut first = picture(ts, 0x41);
        first[1] = 0x1A;
        let mut rest = picture(ts + 1, 0x42);
        rest[4..8].copy_from_slice(&u32::from(ts).to_be_bytes());
        rest[13..16].copy_from_slice(&[0, 0, 1]);
        (first, rest)
    }

    /// A new key starts the picture again: a packet put together under the
    /// old one ends no picture under the new, where the same answer again
    /// lets it.
    #[test]
    fn a_new_key_starts_the_picture_again() {
        let rig = rig();
        let preview = open(&rig);
        rig.remote.shared.preview_answer(CONTROLLER, relayed(&rig));

        let (first, rest) = halves(1);
        relay(&preview, CONTROLLER, &first);
        until("the first half arrived", || {
            preview.last_datagram().is_some()
        });
        rig.remote.shared.preview_answer(CONTROLLER, relayed(&rig));
        relay(&preview, CONTROLLER, &rest);
        let whole = preview.next_frame(0, SETTLE).expect("the same key goes on");

        let (first, rest) = halves(3);
        let before = preview.last_datagram();
        relay(&preview, CONTROLLER, &first);
        until("the first half arrived", || {
            preview.last_datagram() != before
        });
        let mut a = relayed(&rig);
        a.status = 0;
        a.key = Some(key(0xE0));
        rig.remote.shared.preview_answer(CONTROLLER, a);
        rig.remote.shared.preview_answer(CONTROLLER, relayed(&rig));
        relay(&preview, CONTROLLER, &rest);
        assert_eq!(
            preview.next_frame(whole.count, Duration::from_millis(300)),
            None
        );
    }

    #[test]
    fn a_report_naming_another_key_drops_the_answer() {
        let rig = rig();
        let preview = open(&rig);
        let mut a = relayed(&rig);
        a.status = 0;
        a.key = Some(key(0xD0));
        rig.remote.shared.preview_answer(CONTROLLER, a);
        assert_eq!(preview.state(), V2ipPreviewState::Waiting);
        let k = key(0xD0);
        let same = V2ipPrivacyStream {
            on: true,
            key_id: k.key_id,
            key_generator: k.key_generator,
            key_version: k.key_version,
            iv: k.iv,
            ..clear()
        };
        rig.privacy(Some(Some(same)));
        assert_eq!(preview.state(), V2ipPreviewState::Waiting, "same key");
        rig.privacy(Some(Some(V2ipPrivacyStream {
            key_version: 8,
            ..same
        })));
        assert_eq!(preview.state(), V2ipPreviewState::Pending, "new key");
    }
}

#[cfg(not(feature = "auth"))]
#[test]
fn an_encrypted_preview_is_undecryptable_without_auth() {
    let rig = Rig::new();
    rig.group(Some(Ipv4Addr::new(239, 77, 0, 8)));
    rig.privacy(Some(Some(V2ipPrivacyStream {
        on: true,
        ..clear()
    })));
    let preview = joined(&rig);
    assert_eq!(preview.state(), V2ipPreviewState::Undecryptable);
    assert!(preview.undecryptable_reason().is_some());
}

#[cfg(feature = "auth")]
mod encrypted {
    use super::*;
    use crate::auth::crypto::content_key;
    use crate::auth::vectors::preview_stream;
    use crate::auth::{AuthMode, PreviewCipher};
    use crate::runtime::KeyControllerState;

    /// [`picture`] with the full IV counter the stream names, encrypted.
    fn sealed(seq: u16, scan: u8, mesh: &[u8; 32]) -> Vec<u8> {
        let stream = preview_stream();
        let plain = picture(seq, scan);
        let mut p = vec![0x90];
        p.extend_from_slice(&plain[1..12]);
        p.extend_from_slice(&[0xBE, 0xDE, 0, 4]);
        p.push(stream.full_id << 4 | 14);
        p.extend_from_slice(&[0xCC; 7]);
        p.extend_from_slice(&u64::from(seq).to_be_bytes());
        p.extend_from_slice(&plain[12..]);
        let cipher = PreviewCipher::new(&content_key(mesh), &stream);
        assert!(cipher.decrypt_packet(&mut p));
        p
    }

    #[test]
    fn an_encrypted_preview_decrypts_once_its_key_arrives() {
        let rig = Rig::with(Config {
            auth: Some(Arc::new(
                super::super::super::auth_tests::MemStore::default(),
            )),
            ..Config::default()
        });
        let group = Ipv4Addr::new(239, 77, 0, 9);
        let mesh: [u8; 32] = core::array::from_fn(|i| i as u8);
        rig.group(Some(group));
        rig.privacy(Some(Some(preview_stream())));
        let preview = joined(&rig);
        assert_eq!(preview.state(), V2ipPreviewState::Undecryptable);
        assert_eq!(
            preview.undecryptable_reason(),
            Some("no mesh key held matches the preview's")
        );
        delivered(&preview, group, &sealed(1, 0x07, &mesh));
        assert_eq!(preview.frame(), None);

        let state = KeyControllerState::new((2, mesh), AuthMode::Signing, Vec::new());
        rig.remote.auth_set_key_controller(&state).expect("auth");
        assert_eq!(preview.state(), V2ipPreviewState::Waiting);
        assert_eq!(preview.undecryptable_reason(), None);
        send(group, &sealed(2, 0x07, &mesh));
        let frame = preview.next_frame(0, SETTLE).expect("a picture");
        assert_eq!(frame.jpeg[..], jpeg_of(0x07)[..]);

        // A packet with no counter to decrypt from is not taken.
        delivered(&preview, group, &picture(3, 0x07));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(preview.frame().map(|f| f.count), Some(1));
    }
}
