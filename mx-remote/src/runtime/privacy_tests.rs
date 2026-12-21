// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! This client's own privacy report: its bytes, and when it goes out.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{lock, Config, ControlError, Remote};
use crate::types::{V2ipPrivacy, V2ipPrivacyStream};
use crate::wire::{build_privacy_request, op, Conn, DeviceUid, HEADER_LEN};

const PEER: DeviceUid = DeviceUid::from_array([0x20; 16]);
const ME: DeviceUid = DeviceUid::from_array([0x10; 16]);
/// Loopback only, and a port nothing else here uses.
const SCRATCH_PORT: u16 = 18838;
const FROM: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 9);

struct Quiet;
impl crate::EventHandler for Quiet {}

struct Rig {
    remote: Remote,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
}

fn rig() -> Rig {
    let rig = unconnected();
    rig.connect();
    rig
}

fn unconnected() -> Rig {
    let remote = Remote::new(
        Config {
            uid: Some(ME),
            ..Config::default()
        },
        Arc::new(Quiet),
    )
    .expect("a client");
    let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let sink = Arc::clone(&sent);
    lock(&remote.shared.tx).set_tap(Arc::new(move |f: &[u8]| {
        lock(&sink).push(f.to_vec());
    }));
    Rig { remote, sent }
}

impl Rig {
    fn connect(&self) {
        let conn = Conn::open(
            Ipv4Addr::LOCALHOST,
            SCRATCH_PORT,
            Some(Ipv4Addr::LOCALHOST),
            None,
        )
        .expect("a loopback socket could not be opened");
        lock(&self.remote.shared.tx).set_conn(Some(conn));
    }

    /// The payloads of the privacy frames sent since the last call.
    fn reports(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut *lock(&self.sent))
            .into_iter()
            .filter(|f| f[20..22] == op::V2IP_PRIVACY.0.to_le_bytes())
            .map(|f| {
                assert_eq!(f[2..4], [0x30, 0], "the protocol stamp");
                f[HEADER_LEN..].to_vec()
            })
            .collect()
    }

    fn asks(&self, to: DeviceUid) {
        let d = crate::testing::datagram(PEER, op::V2IP_PRIVACY, 0x30, &build_privacy_request(to));
        self.remote.shared.process_datagram(&d, FROM);
    }

    fn meets_peer(&self) {
        let hello = crate::testing::hello_payload(
            0x30,
            "Unit",
            "P9SN00000032",
            "5.1.9",
            crate::wire::DeviceFeature::V2IP_SOURCE,
        );
        let d = crate::testing::datagram(PEER, op::SYS_HELLO, 0x30, &hello);
        self.remote.shared.process_datagram(&d, FROM);
    }
}

fn stream(n: u8) -> V2ipPrivacyStream {
    V2ipPrivacyStream {
        group: Ipv4Addr::new(239, 1, 2, n),
        port: 0x1234,
        version: 5,
        on: true,
        full_id: 3,
        short_id: 4,
        iv: [n; 8],
        key_generator: [0xA0; 16],
        key_id: [0xB0; 8],
        key_version: 0x0102_0304,
    }
}

fn report() -> V2ipPrivacy {
    V2ipPrivacy {
        video: stream(1),
        audio: stream(2),
        anc: stream(3),
    }
}

#[test]
fn a_report_is_built_byte_for_byte() {
    let rig = rig();
    rig.remote
        .announce_v2ip_privacy(Some(report()))
        .expect("sent");
    let mut expected = vec![0x10; 16];
    expected.extend_from_slice(&[0, 3, 0, 0]);
    for n in 1..=3 {
        expected.extend_from_slice(&[239, 1, 2, n, 0x34, 0x12, 5, 0, 1, 3, 4]);
        expected.extend_from_slice(&[n; 8]);
        expected.extend_from_slice(&[0xA0; 16]);
        expected.extend_from_slice(&[0xB0; 8]);
        expected.extend_from_slice(&[4, 3, 2, 1, 0]);
    }
    assert_eq!(rig.reports(), [expected]);
}

/// Another client reads the report as it was given.
#[test]
fn a_report_reads_back() {
    let (me, other) = (rig(), rig());
    other.meets_peer();
    me.remote
        .announce_v2ip_privacy(Some(report()))
        .expect("sent");
    let payload = me.reports().remove(0);
    let d = crate::testing::datagram(PEER, op::V2IP_PRIVACY, 0x30, &payload);
    other.remote.shared.process_datagram(&d, FROM);
    assert_eq!(other.remote.v2ip_privacy(PEER), Some(report()));
}

#[test]
fn a_report_repeats_until_it_ends() {
    let rig = rig();
    rig.remote
        .announce_v2ip_privacy(Some(report()))
        .expect("sent");
    let start = Instant::now();
    assert_eq!(rig.reports().len(), 1);
    let at = |secs| {
        rig.remote
            .shared
            .probe_once(start + Duration::from_secs(secs));
        rig.reports().len()
    };
    assert_eq!([at(20), at(31), at(50), at(62)], [0, 1, 0, 1]);

    rig.remote.announce_v2ip_privacy(None).expect("sent");
    let last = rig.reports().remove(0);
    for n in 0..3 {
        let s = &last[20 + n * 48..];
        assert_eq!((s[3], s[6], s[8]), (n as u8 + 1, 6, 0), "stream {n}");
    }
    assert_eq!(at(200), 0);
    rig.remote
        .announce_v2ip_privacy(None)
        .expect("nothing to end");
    assert_eq!(rig.reports().len(), 0);
}

#[test]
fn a_request_for_this_client_or_every_source_is_answered() {
    let rig = rig();
    rig.meets_peer();
    rig.asks(ME);
    assert_eq!(rig.reports().len(), 0, "nothing to report");
    rig.remote
        .announce_v2ip_privacy(Some(report()))
        .expect("sent");
    rig.reports();
    rig.asks(ME);
    assert_eq!(rig.reports().len(), 1, "by its uid");
    rig.asks(DeviceUid::ZERO);
    assert_eq!(rig.reports().len(), 1, "every source");
    rig.asks(PEER);
    assert_eq!(rig.reports().len(), 0, "another source");
}

#[test]
fn an_encrypted_stream_takes_two_usable_extension_ids() {
    let rig = rig();
    for (full_id, short_id) in [(0, 4), (15, 4), (3, 0), (3, 15), (3, 3)] {
        for lane in 0..3 {
            let mut r = report();
            let s = [&mut r.video, &mut r.audio, &mut r.anc];
            for (i, s) in s.into_iter().enumerate() {
                if i == lane {
                    (s.full_id, s.short_id) = (full_id, short_id);
                }
            }
            assert!(matches!(
                rig.remote.announce_v2ip_privacy(Some(r)),
                Err(ControlError::InvalidRequest(_))
            ));
        }
    }
    let mut clear = report();
    clear.anc = V2ipPrivacyStream {
        on: false,
        full_id: 0,
        short_id: 0,
        ..stream(3)
    };
    assert_eq!(rig.reports().len(), 0);
    rig.remote.announce_v2ip_privacy(Some(clear)).expect("sent");
}

/// A report that could not go out is kept, and goes at the next tick.
#[test]
fn a_report_not_sent_is_tried_again() {
    let rig = unconnected();
    assert!(matches!(
        rig.remote.announce_v2ip_privacy(Some(report())),
        Err(ControlError::Send(_))
    ));
    rig.connect();
    rig.reports();
    rig.remote.shared.probe_once(Instant::now());
    assert_eq!(rig.reports().len(), 1);
    rig.remote.shared.probe_once(Instant::now());
    assert_eq!(rig.reports().len(), 0);

    // One replacing a report just sent is no less due.
    lock(&rig.remote.shared.tx).set_conn(None);
    assert!(rig.remote.announce_v2ip_privacy(Some(report())).is_err());
    rig.connect();
    rig.reports();
    rig.remote.shared.probe_once(Instant::now());
    assert_eq!(rig.reports().len(), 1);
}
