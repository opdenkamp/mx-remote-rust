// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Sending an overlay sync, and answering the units that take it.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;

use crate::testing::{datagram, hello_payload, uid_n};
use crate::types::{
    OsdCaption, OsdLogo, OsdSyncContent, OsdSyncEntry, OsdSyncImage, OsdSyncValue,
    OSD_MESSAGE_TEXT_MAX, OSD_SYNC_IMAGE_MAX,
};
use crate::wire::{
    crc32, op, Conn, DeviceFeature, DeviceUid, OsdCaptionAlign, OsdCaptionFormat,
    OsdMessagePriority, OsdSyncSize, OsdSyncWhat, HEADER_LEN, PROTOCOL_VERSION,
};

use super::super::tests::{client_with, Tap};
use super::*;

const FROM: Ipv4Addr = Ipv4Addr::new(10, 8, 8, 9);

/// Where the socket points. Deliberately not the MX Remote port, so nothing
/// here can reach a live AV network.
const SCRATCH_PORT: u16 = 18819;

/// This client, and two units that have announced themselves.
struct Mesh {
    remote: Remote,
    tap: Arc<Tap>,
    a: DeviceUid,
    b: DeviceUid,
}

fn mesh() -> Mesh {
    let (remote, tap) = client_with(0xFE, Arc::new(()));
    let conn = Conn::open(
        Ipv4Addr::LOCALHOST,
        SCRATCH_PORT,
        Some(Ipv4Addr::LOCALHOST),
        None,
    )
    .expect("a loopback socket could not be opened");
    lock(&remote.shared.tx).set_conn(Some(conn));
    let m = Mesh {
        remote,
        tap,
        a: uid_n(0x21),
        b: uid_n(0x22),
    };
    for (uid, serial) in [(m.a, "OI0021"), (m.b, "OI0022")] {
        m.feed(
            uid,
            op::SYS_HELLO,
            &hello_payload(
                0x2F,
                "OneIP",
                serial,
                "4.8.0",
                DeviceFeature::V2IP_SINK | DeviceFeature::OSD_SYNC,
            ),
        );
    }
    m.tap.clear();
    m
}

impl Mesh {
    fn feed(&self, sender: DeviceUid, opcode: crate::wire::Opcode, payload: &[u8]) {
        self.remote
            .shared
            .process_datagram(&datagram(sender, opcode, PROTOCOL_VERSION, payload), FROM);
    }

    /// `unit` asking for the settings of `seq` set in `missing`, naming
    /// `source` as who sent the sync.
    fn request(&self, unit: DeviceUid, seq: u16, what: u8, missing: &[u16], source: DeviceUid) {
        let mut p = vec![2, 1];
        p.extend_from_slice(&seq.to_le_bytes());
        p.extend_from_slice(unit.as_bytes());
        p.extend_from_slice(&[what, 0]);
        let mut bits = [0u8; 16];
        for &i in missing {
            bits[usize::from(i / 8)] |= 1 << (i % 8);
        }
        p.extend_from_slice(&bits);
        p.extend_from_slice(source.as_bytes());
        self.feed(unit, op::V2IP_OSD_SYNC, &p);
    }

    /// The overlay sync payloads sent since the tap was last cleared.
    fn sent(&self) -> Vec<Vec<u8>> {
        self.tap
            .frames()
            .into_iter()
            .filter(|f| f[20..22] == op::V2IP_OSD_SYNC.0.to_le_bytes())
            .map(|f| f[HEADER_LEN..].to_vec())
            .collect()
    }

    /// The feature bits of the hellos sent since the tap was last cleared.
    fn hellos(&self) -> Vec<u32> {
        self.tap
            .frames()
            .into_iter()
            .filter(|f| f[20..22] == op::SYS_HELLO.0.to_le_bytes())
            .map(|f| u32_at(&f[HEADER_LEN..], 50))
            .collect()
    }

    fn uid(&self) -> DeviceUid {
        self.remote.uid()
    }
}

fn u16_at(p: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([p[at], p[at + 1]])
}

fn u32_at(p: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]])
}

fn target(p: &[u8]) -> DeviceUid {
    DeviceUid::from_array(p[4..20].try_into().expect("16 bytes"))
}

fn caption(text: &str) -> OsdSyncEntry {
    OsdSyncEntry {
        size: OsdSyncSize::LARGE,
        layers: 1 << 4,
        set: 0x0100,
        value: OsdSyncValue::Caption(OsdCaption {
            font: String::new(),
            size: 0,
            x: i16::MIN,
            y: i16::MIN,
            wrap: -2,
            align: OsdCaptionAlign::DEFAULT,
            format: OsdCaptionFormat::PLAIN,
            colour: u32::MAX,
            text: text.to_owned(),
        }),
    }
}

/// Captions and backgrounds, with `n` settings.
fn content(n: usize) -> OsdSyncContent {
    OsdSyncContent {
        what: OsdSyncWhat::CAPTIONS | OsdSyncWhat::BACKGROUNDS,
        entries: (0..n).map(|i| caption(&format!("caption {i}"))).collect(),
        images: None,
    }
}

/// A PNG's signature and header, for an image of `width` by `height`.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    p.extend_from_slice(&width.to_be_bytes());
    p.extend_from_slice(&height.to_be_bytes());
    p.extend_from_slice(&[8, 6, 0, 0, 0]);
    p
}

fn images() -> [OsdSyncImage; 4] {
    [
        OsdSyncImage {
            png: png(200, 100),
            percent: 25,
        },
        OsdSyncImage::default(),
        OsdSyncImage {
            png: png(1920, 1080),
            percent: 0,
        },
        OsdSyncImage {
            png: png(64, 64),
            percent: 100,
        },
    ]
}

#[test]
fn a_sync_goes_to_every_unit_and_names_its_settings() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(&p[..2], &[2, 0]);
    assert_eq!(u16_at(p, 2), seq);
    assert_eq!(target(p), DeviceUid::ZERO);
    assert_eq!(p[20], 0x05);
    assert_eq!(u16_at(p, 22), 0, "no images, so no server");
    assert_eq!(u16_at(p, 28), 3);
}

#[test]
fn holding_a_sync_announces_the_manager_part() {
    let m = mesh();
    m.remote.send_osd_sync(content(1)).expect("sent");
    let manager = (DeviceFeature::MANAGER | DeviceFeature::CONFIG_INITIALISED).bits();
    let osd = DeviceFeature::OSD_SYNC.bits();
    assert_eq!(m.hellos(), vec![manager | osd]);
    m.tap.clear();
    m.remote.send_osd_sync(content(2)).expect("sent");
    assert_eq!(
        m.hellos(),
        vec![],
        "replacing it changes nothing to announce"
    );
    m.remote.clear_osd_sync();
    assert_eq!(m.hellos(), vec![manager]);
    m.tap.clear();
    m.remote.clear_osd_sync();
    assert_eq!(m.hellos(), vec![]);
}

#[test]
fn settings_go_only_to_the_unit_that_asked_and_only_what_it_lacks() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(10)).expect("sent");
    m.tap.clear();
    m.request(m.a, seq, 0x05, &[1, 4, 6, 7, 9], m.uid());
    assert!(m.sent().is_empty(), "nothing is sent until the pacer runs");
    assert_eq!(m.remote.shared.osd_pass(), 4, "four to a pass");
    assert_eq!(m.remote.shared.osd_pass(), 1);
    assert_eq!(m.remote.shared.osd_pass(), 0);
    let sent = m.sent();
    let indexes: Vec<u16> = sent.iter().map(|p| u16_at(p, 20)).collect();
    assert_eq!(indexes, vec![1, 4, 6, 7, 9]);
    for p in &sent {
        assert_eq!(&p[..2], &[2, 2]);
        assert_eq!(u16_at(p, 2), seq);
        assert_eq!(target(p), m.a);
        assert_eq!(u16_at(p, 22), 10);
    }
    let text = |p: &Vec<u8>| String::from_utf8(p[30 + 48..].to_vec()).expect("utf-8");
    assert_eq!(text(&sent[2]), "caption 6");
}

#[test]
fn a_repeated_request_queues_nothing_twice() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.tap.clear();
    m.request(m.a, seq, 0x05, &[0, 2], m.uid());
    m.request(m.a, seq, 0x05, &[0, 2], m.uid());
    m.request(m.b, seq, 0x05, &[2], m.uid());
    assert_eq!(m.remote.shared.osd_pass(), 3);
    assert_eq!(m.remote.shared.osd_pass(), 0);
}

/// A request for settings is answered by the source it names, and one
/// naming none by nobody.
#[test]
fn a_request_for_another_source_is_left_to_it() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.tap.clear();
    m.request(m.a, seq, 0x05, &[0], m.b);
    m.request(m.a, seq, 0x05, &[0], DeviceUid::ZERO);
    assert_eq!(m.remote.shared.osd_pass(), 0);
    assert!(m.sent().is_empty());
}

#[test]
fn a_request_for_a_sync_no_longer_held_gets_a_new_one() {
    let m = mesh();
    let old = m.remote.send_osd_sync(content(3)).expect("sent");
    let held = m.remote.send_osd_sync(content(2)).expect("sent");
    m.tap.clear();
    m.request(m.a, old, 0x01, &[0, 1, 2], m.uid());
    assert_eq!(m.remote.shared.osd_pass(), 0, "no settings of the old one");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p[1], 0, "a sync");
    assert_ne!(u16_at(p, 2), old);
    assert_ne!(
        u16_at(p, 2),
        held,
        "a unit takes no sync numbered as its last"
    );
    assert_eq!(target(p), m.a);
    assert_eq!(p[20], 0x01, "what it asked, of what is held");
    assert_eq!(u16_at(p, 28), 2);

    // The new one is answered like the first.
    let new = u16_at(p, 2);
    m.tap.clear();
    m.request(m.a, new, 0x05, &[1], m.uid());
    assert_eq!(m.remote.shared.osd_pass(), 1);

    // Asking for nothing held gets nothing.
    m.tap.clear();
    m.request(m.a, old, 0x02, &[0], m.uid());
    assert!(m.sent().is_empty(), "a sync copying nothing");
}

#[test]
fn a_unit_asking_for_a_new_sync_gets_what_it_asks_of_what_is_held() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(2)).expect("sent");
    m.tap.clear();
    m.request(m.b, 0, 0x0F, &[], DeviceUid::ZERO);
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p[1], 0);
    assert_ne!(u16_at(p, 2), seq);
    assert_eq!(target(p), m.b);
    assert_eq!(p[20], 0x05);

    m.tap.clear();
    m.request(m.b, 0, 0x01, &[], DeviceUid::ZERO);
    assert_eq!(m.sent()[0][20], 0x01);

    m.tap.clear();
    m.request(m.b, 0, 0x02, &[], DeviceUid::ZERO);
    assert!(m.sent().is_empty(), "it asks for nothing this client holds");
}

#[test]
fn nothing_is_answered_while_no_sync_is_held() {
    let m = mesh();
    m.request(m.a, 0, 0x0F, &[], DeviceUid::ZERO);
    assert!(m.sent().is_empty());
    let seq = m.remote.send_osd_sync(content(2)).expect("sent");
    m.remote.clear_osd_sync();
    m.tap.clear();
    m.request(m.a, 0, 0x0F, &[], DeviceUid::ZERO);
    m.request(m.a, seq, 0x05, &[0], m.uid());
    assert_eq!(m.remote.shared.osd_pass(), 0);
    assert!(m.sent().is_empty());
}

#[test]
fn settings_queued_for_a_replaced_sync_are_not_sent() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.request(m.a, seq, 0x05, &[0, 1, 2], m.uid());
    m.remote.send_osd_sync(content(3)).expect("sent");
    assert_eq!(m.remote.shared.osd_pass(), 0);
}

#[test]
fn settings_queued_for_a_sync_aged_out_are_not_sent() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.request(m.a, seq, 0x05, &[0], m.uid());
    for _ in 0..SEQS_KEPT - 1 {
        m.remote.resend_osd_sync(m.b).expect("sent");
    }
    m.request(m.a, seq, 0x05, &[0, 1], m.uid());
    assert_eq!(m.remote.shared.osd_pass(), 2, "still the last {SEQS_KEPT}");
    m.request(m.a, seq, 0x05, &[0], m.uid());
    m.remote.resend_osd_sync(m.b).expect("sent");
    assert_eq!(m.remote.shared.osd_pass(), 0);
}

#[test]
fn clearing_drops_settings_already_queued() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(2)).expect("sent");
    m.request(m.a, seq, 0x05, &[0, 1], m.uid());
    m.remote.clear_osd_sync();
    assert_eq!(m.remote.shared.osd_pass(), 0);
}

#[test]
fn a_resend_goes_to_one_unit_under_a_new_number() {
    let m = mesh();
    assert!(matches!(
        m.remote.resend_osd_sync(m.a),
        Err(ControlError::InvalidRequest(_))
    ));
    let seq = m.remote.send_osd_sync(content(2)).expect("sent");
    m.tap.clear();
    let again = m.remote.resend_osd_sync(m.a).expect("sent");
    assert_ne!(again, seq);
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(u16_at(&sent[0], 2), again);
    assert_eq!(target(&sent[0]), m.a);
    assert_eq!(sent[0][20], 0x05);
    assert!(matches!(
        m.remote.resend_osd_sync(uid_n(0x7F)),
        Err(ControlError::UnknownDevice(_))
    ));
}

#[test]
fn kept_content_goes_to_no_unit_until_one_is_sent_it() {
    let m = mesh();
    m.remote.keep_osd_sync(content(2)).expect("kept");
    assert!(m.sent().is_empty(), "no unit is sent a sync");
    let seq = m.remote.resend_osd_sync(m.a).expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(u16_at(&sent[0], 2), seq);
    assert_eq!(target(&sent[0]), m.a);
    assert_eq!(u16_at(&sent[0], 28), 2);
    m.tap.clear();
    m.request(m.a, seq, 0x05, &[0, 1], m.uid());
    while m.remote.shared.osd_pass() > 0 {}
    assert_eq!(m.sent().len(), 2, "its settings are answered");
}

#[test]
fn kept_content_a_unit_would_refuse_is_refused() {
    let m = mesh();
    let mut bad = content(1);
    bad.entries.clear();
    bad.what = OsdSyncWhat::from_bits(0);
    assert!(m.remote.keep_osd_sync(bad).is_err());
    assert!(matches!(
        m.remote.resend_osd_sync(m.a),
        Err(ControlError::InvalidRequest(_))
    ));
}

#[test]
fn the_number_skips_zero() {
    let m = mesh();
    lock(&m.remote.shared.osd).next_seq = u16::MAX;
    assert_eq!(m.remote.send_osd_sync(content(1)).expect("sent"), u16::MAX);
    assert_eq!(m.remote.resend_osd_sync(m.a).expect("sent"), 1);
}

#[test]
fn a_sync_that_cannot_be_sent_is_not_held() {
    let (remote, tap) = client_with(0xFE, Arc::new(()));
    assert!(matches!(
        remote.send_osd_sync(content(1)),
        Err(ControlError::Send(crate::wire::SendError::NotConnected))
    ));
    assert!(!lock(&remote.shared.osd).holds());
    let _ = tap;
}

#[test]
fn content_a_unit_would_refuse_is_refused() {
    let m = mesh();
    let with = |f: &dyn Fn(&mut OsdSyncContent)| {
        let mut c = content(1);
        f(&mut c);
        c
    };
    let caption_with = |f: &dyn Fn(&mut OsdCaption)| {
        with(&|c: &mut OsdSyncContent| {
            if let OsdSyncValue::Caption(cap) = &mut c.entries[0].value {
                f(cap);
            }
        })
    };
    let logo = |logo: i8| {
        with(&|c: &mut OsdSyncContent| {
            c.entries[0].value = OsdSyncValue::Logo(OsdLogo { logo, x: 0, y: 0 });
        })
    };
    let image = |png: Vec<u8>, percent: u8| {
        with(&|c: &mut OsdSyncContent| {
            let mut i = images();
            i[1] = OsdSyncImage {
                png: png.clone(),
                percent,
            };
            c.images = Some(i);
        })
    };
    // Each is a PNG of an accepted size but for the one part named.
    let mut not_png = png(16, 16);
    not_png[1] = b'G';
    let mut no_ihdr = png(16, 16);
    no_ihdr[12..16].copy_from_slice(b"IDAT");
    let mut oversized = png(16, 16);
    oversized.resize(OSD_SYNC_IMAGE_MAX + 1, 0);
    let refused = [
        ("nothing", OsdSyncContent::default()),
        ("129 settings", content(129)),
        ("font", caption_with(&|c| c.font = "f".repeat(32))),
        ("text", caption_with(&|c| c.text = "t".repeat(361))),
        ("logo 5", logo(5)),
        ("logo -2", logo(-2)),
        ("percent", image(png(16, 16), 101)),
        (
            "only slots, no images",
            OsdSyncContent {
                what: OsdSyncWhat::LOGO_SLOTS,
                ..OsdSyncContent::default()
            },
        ),
        ("not a png", image(not_png.clone(), 0)),
        ("no header", image(no_ihdr.clone(), 0)),
        ("too wide", image(png(1921, 16), 0)),
        ("too tall", image(png(16, 1081), 0)),
        ("no width", image(png(0, 16), 0)),
        ("too big", image(oversized, 0)),
    ];
    for (why, c) in refused {
        assert!(
            matches!(
                m.remote.send_osd_sync(c),
                Err(ControlError::InvalidRequest(_))
            ),
            "{why}"
        );
    }
    assert!(m.sent().is_empty());
    assert!(m.hellos().is_empty());

    let accepted = [
        content(128),
        caption_with(&|c| c.font = "f".repeat(31)),
        caption_with(&|c| c.text = "\u{e9}".repeat(360)),
        logo(-1),
        logo(4),
        image(Vec::new(), 100),
    ];
    for c in accepted {
        m.remote.send_osd_sync(c).expect("accepted");
    }
}

#[test]
fn images_are_described_in_the_sync_and_served_as_described() {
    let m = mesh();
    let mut c = content(1);
    c.images = Some(images());
    let seq = m.remote.send_osd_sync(c).expect("sent");
    let p = m.sent().remove(0);
    assert_eq!(u16_at(&p, 2), seq);
    assert_eq!(p[20], 0x0D, "the slots follow from the images");
    let port = u16_at(&p, 22);
    assert_ne!(port, 0);
    for (i, image) in images().iter().enumerate() {
        let at = 32 + i * 12;
        assert_eq!(u32_at(&p, at), image.png.len() as u32, "slot {i}");
        assert_eq!(u32_at(&p, at + 4), crc32(&image.png), "slot {i}");
        assert_eq!(p[at + 8], image.percent, "slot {i}");

        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect");
        write!(s, "GET /osd-sync/slot{}.png HTTP/1.1\r\n\r\n", i + 1).expect("send");
        let mut response = Vec::new();
        s.read_to_end(&mut response).expect("read");
        if image.png.is_empty() {
            assert!(response.starts_with(b"HTTP/1.1 404 "), "slot {i}");
        } else {
            assert!(response.ends_with(&image.png), "slot {i}");
        }
    }

    // Content without images stops describing them, and asking for a
    // LOGO_SLOTS sync without any does not bring them back.
    m.tap.clear();
    let mut c = content(1);
    c.what |= OsdSyncWhat::LOGO_SLOTS;
    m.remote.send_osd_sync(c).expect("sent");
    let p = m.sent().remove(0);
    assert_eq!(p[20], 0x05);
    assert!(p[32..].iter().all(|&b| b == 0));
}

#[test]
fn closing_drops_the_sync() {
    let m = mesh();
    let mut c = content(1);
    c.images = Some(images());
    m.remote.send_osd_sync(c).expect("sent");
    m.remote.close();
    let osd = lock(&m.remote.shared.osd);
    assert!(!osd.holds());
    assert!(osd.server.is_none());
}

#[test]
fn a_new_ask_replaces_what_was_still_queued_for_the_unit() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.request(m.a, seq, 0x05, &[0, 1, 2], m.uid());
    m.request(m.b, seq, 0x05, &[0], m.uid());
    m.request(m.a, seq, 0x05, &[2], m.uid());
    m.tap.clear();
    assert_eq!(m.remote.shared.osd_pass(), 2, "one for each unit");
    let sent: Vec<_> = m
        .sent()
        .iter()
        .map(|p| (target(p), u16_at(p, 20)))
        .collect();
    assert_eq!(sent, [(m.b, 0), (m.a, 2)]);
}

#[test]
fn the_units_take_turns() {
    let m = mesh();
    let seq = m.remote.send_osd_sync(content(3)).expect("sent");
    m.request(m.a, seq, 0x05, &[0, 1, 2], m.uid());
    m.request(m.b, seq, 0x05, &[0, 1, 2], m.uid());
    m.tap.clear();
    assert_eq!(m.remote.shared.osd_pass(), SETTINGS_PER_PASS);
    assert_eq!(m.remote.shared.osd_pass(), 2);
    let order: Vec<_> = m
        .sent()
        .iter()
        .map(|p| (target(p), u16_at(p, 20)))
        .collect();
    let (a, b) = (m.a, m.b);
    assert_eq!(order, [(a, 0), (b, 0), (a, 1), (b, 1), (a, 2), (b, 2)]);
}

#[test]
fn management_may_ask_a_sync_for_another_unit() {
    let m = mesh();
    m.remote.send_osd_sync(content(2)).expect("sent");
    let manager = uid_n(0x23);
    m.feed(
        manager,
        op::SYS_HELLO,
        &hello_payload(0x2F, "Mgr", "MG0023", "4.8.0", DeviceFeature::MANAGER),
    );
    let ask_for = |from: DeviceUid, unit: DeviceUid| {
        let mut p = vec![2, 1, 0, 0];
        p.extend_from_slice(unit.as_bytes());
        p.extend_from_slice(&[0x01, 0]);
        p.extend_from_slice(&[0; 32]);
        m.feed(from, op::V2IP_OSD_SYNC, &p);
    };
    let ask = |from: DeviceUid| ask_for(from, m.b);
    m.tap.clear();
    ask_for(manager, DeviceUid::ZERO);
    ask_for(manager, m.uid());
    assert!(
        m.sent().is_empty(),
        "a sync for no unit, or for this client"
    );
    ask(m.a);
    assert!(m.sent().is_empty(), "a unit asked for another");
    ask(manager);
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0][1], target(&sent[0])), (0, m.b));
}

#[test]
fn a_resend_goes_only_to_a_unit_taking_overlay_syncs() {
    let m = mesh();
    m.remote.send_osd_sync(content(2)).expect("sent");
    let c = uid_n(0x24);
    m.feed(
        c,
        op::SYS_HELLO,
        &hello_payload(0x2F, "OneIP", "OI0024", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    m.tap.clear();
    assert!(matches!(
        m.remote.resend_osd_sync(c),
        Err(ControlError::Unsupported(_))
    ));
    assert!(m.sent().is_empty());
}

/// The message frames go to the unit they name, the text counted and not
/// terminated, and a request and a take-down carry nothing else.
#[test]
fn a_message_names_the_unit_it_is_for() {
    let m = mesh();
    let text = "\u{e9}".repeat(OSD_MESSAGE_TEXT_MAX);
    m.remote
        .show_osd_message(m.a, 5, OsdMessagePriority::NORMAL, &text)
        .expect("a message the unit takes");
    m.remote
        .clear_osd_message(m.b)
        .expect("a unit with an output");
    m.remote
        .request_osd_message(m.a)
        .expect("a unit with an output");

    let sent = m.sent();
    assert_eq!(sent.len(), 3);
    let head = |kind: u8, unit: DeviceUid| {
        let mut p = vec![2, kind, 0, 0];
        p.extend_from_slice(unit.as_bytes());
        p
    };
    let mut show = head(5, m.a);
    show.extend_from_slice(&[1, 5, 1, 0, 255, 0]);
    show.extend_from_slice(&[0xE9; OSD_MESSAGE_TEXT_MAX]);
    assert_eq!(sent[0], show);
    let mut clear = head(5, m.b);
    clear.extend_from_slice(&[0; 6]);
    assert_eq!(sent[1], clear);
    let mut request = head(4, m.a);
    request.extend_from_slice(&[0; 6]);
    assert_eq!(sent[2], request);
}

/// What a unit would refuse, or has no output to show, is not sent.
#[test]
fn a_message_a_unit_would_refuse_is_not_sent() {
    let m = mesh();
    let source = uid_n(0x23);
    m.feed(
        source,
        op::SYS_HELLO,
        &hello_payload(0x2F, "OneIP", "OI0023", "4.8.0", DeviceFeature::V2IP_SOURCE),
    );
    m.tap.clear();
    let normal = OsdMessagePriority::NORMAL;
    let show =
        |unit, logo, priority, text: &str| m.remote.show_osd_message(unit, logo, priority, text);
    let long = "x".repeat(OSD_MESSAGE_TEXT_MAX + 1);
    for (what, result) in [
        ("logo 6", show(m.a, 6, normal, "")),
        ("logo -2", show(m.a, -2, normal, "")),
        (
            "priority 3",
            show(m.a, 0, OsdMessagePriority::from_wire(3), ""),
        ),
        ("a long text", show(m.a, 0, normal, &long)),
        ("a line break", show(m.a, 0, normal, "two\nlines")),
    ] {
        assert!(
            matches!(result, Err(ControlError::InvalidRequest(_))),
            "{what}: {result:?}"
        );
    }
    for result in [
        show(source, 0, normal, "hi"),
        m.remote.clear_osd_message(source),
        m.remote.request_osd_message(source),
    ] {
        assert!(
            matches!(result, Err(ControlError::Unsupported(_))),
            "{result:?}"
        );
    }
    assert!(matches!(
        m.remote.request_osd_message(uid_n(0x24)),
        Err(ControlError::UnknownDevice(_))
    ));
    assert!(m.sent().is_empty());
}

// ---- taking a sync as a unit ----

#[test]
fn a_request_for_a_sync_of_its_own_goes_to_every_unit() {
    let m = mesh();
    m.remote
        .request_osd_sync(OsdSyncWhat::from_bits(0x0F))
        .expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p.len(), 54);
    assert_eq!(&p[..4], &[2, 1, 0, 0], "a REQUEST with seq 0");
    assert_eq!(target(p), m.uid());
    assert_eq!(p[20], 0x0F);
    assert!(p[22..54].iter().all(|&b| b == 0), "no settings, no source");
    assert!(m.remote.shared.read(|s| s.osd_sync_asked.is_some()));
}

#[test]
fn a_report_goes_to_the_source_naming_this_client() {
    let m = mesh();
    m.remote
        .send_osd_report(
            m.a,
            &crate::types::OsdSyncReport {
                seq: 0x0102,
                state: crate::wire::OsdSyncState::FAILED,
                written: 3,
                refused: 1,
                reason: format!("{}é€zw", "x".repeat(60)),
            },
        )
        .expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p.len(), 90);
    assert_eq!(&p[..2], &[2, 3]);
    assert_eq!(u16_at(p, 2), 0x0102);
    assert_eq!(target(p), m.uid(), "the reporting unit");
    assert_eq!(p[20], 2);
    assert_eq!((u16_at(p, 22), u16_at(p, 24)), (3, 1));
    assert_eq!(&p[26..86], "x".repeat(60).as_bytes());
    assert_eq!(&p[86..89], b"\xE9?z", "Latin-1, cut to 63 characters");
    assert_eq!(p[89..], [0]);
    assert!(matches!(
        m.remote.send_osd_report(
            uid_n(0x7F),
            &crate::types::OsdSyncReport {
                seq: 1,
                state: crate::wire::OsdSyncState::DONE,
                written: 0,
                refused: 0,
                reason: String::new(),
            }
        ),
        Err(ControlError::UnknownDevice(_))
    ));
}

#[test]
fn a_request_for_settings_names_the_missing_ones_and_the_source() {
    let m = mesh();
    m.remote
        .request_osd_settings(m.a, 0x1234, OsdSyncWhat::from_bits(0x0F), &[0, 9, 127])
        .expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p.len(), 54);
    assert_eq!(&p[..2], &[2, 1]);
    assert_eq!(u16_at(p, 2), 0x1234);
    assert_eq!(target(p), m.uid(), "the asking unit");
    let mut bits = [0u8; 16];
    bits[0] = 0x01;
    bits[1] = 0x02;
    bits[15] = 0x80;
    assert_eq!(&p[22..38], &bits);
    assert_eq!(&p[38..54], m.a.as_bytes());
    let asked = m.remote.shared.read(|s| s.osd_settings_asked.clone());
    assert_eq!(asked, [(m.a, 0x1234)]);
}

#[test]
fn only_the_last_syncs_asked_about_are_remembered() {
    let m = mesh();
    for seq in 1..=(crate::types::OSD_SETTINGS_ASKED as u16 + 2) {
        m.remote
            .request_osd_settings(m.a, seq, OsdSyncWhat::CAPTIONS, &[0])
            .expect("sent");
    }
    m.remote
        .request_osd_settings(m.a, 5, OsdSyncWhat::CAPTIONS, &[0])
        .expect("sent");
    let asked = m.remote.shared.read(|s| s.osd_settings_asked.clone());
    assert_eq!(asked.len(), crate::types::OSD_SETTINGS_ASKED);
    assert_eq!(asked.front(), Some(&(m.a, 3)), "1 and 2 dropped");
    assert_eq!(asked.back(), Some(&(m.a, 5)), "asked again, newest");
}

#[test]
fn a_request_for_settings_past_the_most_or_of_an_unknown_source_is_refused() {
    let m = mesh();
    assert!(matches!(
        m.remote
            .request_osd_settings(m.a, 1, OsdSyncWhat::CAPTIONS, &[128]),
        Err(ControlError::InvalidRequest(_))
    ));
    assert!(matches!(
        m.remote
            .request_osd_settings(uid_n(0x40), 1, OsdSyncWhat::CAPTIONS, &[0]),
        Err(ControlError::UnknownDevice(_))
    ));
    assert!(m.sent().is_empty());
}

#[test]
fn a_client_taking_syncs_announces_it_in_every_hello() {
    let remote = Remote::new(
        crate::Config {
            uid: Some(uid_n(0xFD)),
            mesh_device: true,
            osd_sync: true,
            ..crate::Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    let features = remote.shared.features();
    assert!(features.has(DeviceFeature::OSD_SYNC));
    assert!(!features.has(DeviceFeature::MANAGER));
}

#[test]
fn a_sync_s_logos_are_fetched_from_its_source() {
    let sync = |source_ip, http_port| crate::types::OsdSync {
        seq: 1,
        target: DeviceUid::ZERO,
        what: OsdSyncWhat::LOGO_SLOTS,
        http_port,
        source_ip,
        records: 0,
        slots: None,
    };
    let sender = Ipv4Addr::new(10, 66, 0, 7);
    assert_eq!(
        sync(Ipv4Addr::UNSPECIFIED, 0)
            .logo_url(sender, 1)
            .as_deref(),
        Some("http://10.66.0.7:80/osd-sync/slot1.png")
    );
    assert_eq!(
        sync(Ipv4Addr::new(10, 66, 0, 2), 8080)
            .logo_url(sender, 4)
            .as_deref(),
        Some("http://10.66.0.2:8080/osd-sync/slot4.png")
    );
    assert_eq!(sync(Ipv4Addr::UNSPECIFIED, 0).logo_url(sender, 0), None);
    assert_eq!(sync(Ipv4Addr::UNSPECIFIED, 0).logo_url(sender, 5), None);
}

/// The images are served on the selected interface's address alone, and
/// follow it to another on the same port.
#[test]
fn images_are_served_on_the_selected_address_alone() {
    let Some(other) = crate::wire::valid_addresses().into_iter().next() else {
        eprintln!("skipped: the host has no interface besides loopback");
        return;
    };
    let m = mesh();
    {
        // A scratch endpoint of its own, for update_config to reopen.
        let mut network = lock(&m.remote.shared.network);
        network.target_ip = Some(Ipv4Addr::LOCALHOST);
        network.port = Some(SERVED_ADDRESS_PORT);
    }
    let mut c = content(1);
    c.images = Some(images());
    m.remote.send_osd_sync(c).expect("sent");
    let held = u16_at(&m.sent().remove(0), 22);
    // A preview's images come from a server of their own, which moves too.
    m.tap.clear();
    let mut c = content(1);
    c.images = Some(images());
    m.remote.send_osd_preview(m.a, c, 0, 0).expect("sent");
    let preview = u16_at(&m.sent().remove(0), 22);
    for port in [held, preview] {
        let served = |ip: Ipv4Addr| TcpStream::connect((ip, port)).is_ok();
        assert!(
            served(Ipv4Addr::LOCALHOST) && served(other),
            "not on every address"
        );
    }

    m.remote.update_config(Some(other)).expect("moved");
    for port in [held, preview] {
        let served = |ip: Ipv4Addr| TcpStream::connect((ip, port)).is_ok();
        assert!(served(other), "{port} not served on {other}");
        assert!(!served(Ipv4Addr::LOCALHOST), "{port} served on loopback");
    }

    m.remote
        .update_config(Some(Ipv4Addr::LOCALHOST))
        .expect("moved");
    for port in [held, preview] {
        let served = |ip: Ipv4Addr| TcpStream::connect((ip, port)).is_ok();
        assert!(served(Ipv4Addr::LOCALHOST), "{port} not served on loopback");
        assert!(!served(other), "{port} served on {other}");
    }
}

/// The port [`images_are_served_on_the_selected_address_alone`] reopens its
/// endpoint on, which no other test sends to.
const SERVED_ADDRESS_PORT: u16 = 18822;

// ---- a preview on one unit ----

impl Mesh {
    /// `unit` reporting `state` on sync `seq`.
    fn report(&self, unit: DeviceUid, seq: u16, state: u8) {
        let mut p = vec![2, 3];
        p.extend_from_slice(&seq.to_le_bytes());
        p.extend_from_slice(unit.as_bytes());
        p.extend_from_slice(&[state, 0, 1, 0, 0, 0]);
        p.resize(90, 0);
        self.feed(unit, op::V2IP_OSD_SYNC, &p);
    }

    /// The settings sent for `unit`'s request of `missing` of sync `seq`,
    /// as their index and caption text.
    fn answered(&self, unit: DeviceUid, seq: u16, missing: &[u16]) -> Vec<(u16, String)> {
        self.tap.clear();
        self.request(unit, seq, 0x05, missing, self.uid());
        while self.remote.shared.osd_pass() > 0 {}
        self.sent()
            .iter()
            .filter(|p| p[1] == 2)
            .map(|p| {
                let text = String::from_utf8(p[30 + 48..].to_vec()).expect("utf-8");
                (u16_at(p, 20), text)
            })
            .collect()
    }
}

/// Content of `n` captions, each text naming `name` and its index.
fn named(name: &str, n: usize) -> OsdSyncContent {
    OsdSyncContent {
        entries: (0..n).map(|i| caption(&format!("{name} {i}"))).collect(),
        ..content(0)
    }
}

/// A preview goes to its unit alone, at version 3 with PREVIEW set, then
/// its timeout and layer, and leaves the manager part as it was.
#[test]
fn a_preview_goes_to_one_unit_as_a_version_3_sync() {
    let m = mesh();
    let seq = m
        .remote
        .send_osd_preview(m.a, content(3), 0x20, 600)
        .expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 1);
    let p = &sent[0];
    assert_eq!(p.len(), 84);
    assert_eq!(&p[..2], &[3, 0], "version 3, kind 0 SYNC");
    assert_eq!(u16_at(p, 2), seq);
    assert_eq!(target(p), m.a, "one unit, never every unit");
    assert_eq!((p[20], p[21]), (0x05, 1), "what, and the PREVIEW flag");
    assert_eq!(u16_at(p, 22), 0, "no images, so no server");
    assert_eq!(u16_at(p, 28), 3);
    assert_eq!(u16_at(p, 80), 600);
    assert_eq!(&p[82..84], &[0x20, 0]);
    assert_eq!(m.hellos(), vec![], "a preview holds no sync for the mesh");
}

/// A previewing unit is answered from its preview, while every other
/// unit, and a sync of the held content, still get the held content.
#[test]
fn a_preview_is_answered_beside_the_held_sync() {
    let m = mesh();
    let held = m.remote.send_osd_sync(named("mesh", 3)).expect("sent");
    let preview = m
        .remote
        .send_osd_preview(m.a, named("preview", 3), 0, 0)
        .expect("sent");
    assert_eq!(
        m.answered(m.a, preview, &[0, 2]),
        vec![(0, "preview 0".to_owned()), (2, "preview 2".to_owned())]
    );
    assert_eq!(m.answered(m.b, held, &[1]), vec![(1, "mesh 1".to_owned())]);
    assert_eq!(
        m.answered(m.b, preview, &[1]),
        vec![],
        "another unit's preview is not this one's"
    );
}

/// A preview's images come from a server of its own, so the images units
/// fetch for the held sync stay as they are.
#[test]
fn a_preview_serves_its_images_on_a_port_of_its_own() {
    let m = mesh();
    let mut mesh_content = content(1);
    mesh_content.images = Some(images());
    m.remote.send_osd_sync(mesh_content).expect("sent");
    let held_port = u16_at(&m.sent()[0], 22);
    m.tap.clear();
    let mut c = content(1);
    let mut preview_images = images();
    preview_images[0].png = png(300, 150);
    c.images = Some(preview_images.clone());
    m.remote.send_osd_preview(m.a, c, 0, 0).expect("sent");
    let p = m.sent().remove(0);
    let port = u16_at(&p, 22);
    assert_ne!(port, 0);
    assert_ne!(port, held_port);
    assert_eq!(u32_at(&p, 32 + 4), crc32(&preview_images[0].png));
    let fetch = |port: u16| {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect");
        write!(s, "GET /osd-sync/slot1.png HTTP/1.1\r\n\r\n").expect("send");
        let mut response = Vec::new();
        s.read_to_end(&mut response).expect("read");
        response
    };
    assert!(fetch(port).ends_with(&preview_images[0].png));
    assert!(fetch(held_port).ends_with(&images()[0].png));
}

/// HOLD carries the layer and timeout; COMMIT and REVERT carry neither.
#[test]
fn the_preview_commands_name_the_unit_and_the_sync() {
    let m = mesh();
    let seq = m
        .remote
        .send_osd_preview(m.a, content(1), 0, 0)
        .expect("sent");
    m.tap.clear();
    m.remote
        .hold_osd_preview(m.a, seq, 0x40, 3600)
        .expect("sent");
    m.remote.commit_osd_preview(m.a, seq).expect("sent");
    m.remote.revert_osd_preview(m.a, seq).expect("sent");
    let sent = m.sent();
    assert_eq!(sent.len(), 3);
    for p in &sent {
        assert_eq!(p.len(), 24);
        assert_eq!(&p[..2], &[3, 7], "version 3, kind 7 PREVIEW");
        assert_eq!(u16_at(p, 2), seq);
        assert_eq!(target(p), m.a);
    }
    assert_eq!(&sent[0][20..], &[1, 0x40, 0x10, 0x0E]);
    assert_eq!(&sent[1][20..], &[2, 0, 0, 0]);
    assert_eq!(&sent[2][20..], &[3, 0, 0, 0]);
}

/// A committed or reverted preview is answered no further.
#[test]
fn committing_or_reverting_ends_the_preview() {
    let m = mesh();
    for end in [Remote::commit_osd_preview, Remote::revert_osd_preview] {
        let seq = m
            .remote
            .send_osd_preview(m.a, content(2), 0, 0)
            .expect("sent");
        assert_eq!(m.answered(m.a, seq, &[0]).len(), 1);
        end(&m.remote, m.a, seq).expect("sent");
        assert_eq!(m.answered(m.a, seq, &[0]), vec![]);
    }
}

/// A unit's report that the preview was stored, failed or put back ends
/// it; one that it previews, or one on another sync, does not.
#[test]
fn a_report_that_the_preview_ended_ends_it() {
    use crate::wire::OsdSyncState as S;
    let m = mesh();
    for state in [S::DONE, S::FAILED, S::REVERTED] {
        let seq = m
            .remote
            .send_osd_preview(m.a, content(2), 0, 0)
            .expect("sent");
        m.report(m.a, seq, S::TAKING.to_wire());
        m.report(m.a, seq, S::PREVIEWING.to_wire());
        m.report(m.a, seq.wrapping_add(100), state.to_wire());
        m.report(m.b, seq, state.to_wire());
        assert_eq!(m.answered(m.a, seq, &[1]).len(), 1, "{state:?}");
        m.report(m.a, seq, state.to_wire());
        assert_eq!(m.answered(m.a, seq, &[1]), vec![], "{state:?}");
    }
}

/// A new preview for a unit replaces its last one.
#[test]
fn a_new_preview_replaces_the_unit_s_last() {
    let m = mesh();
    let first = m
        .remote
        .send_osd_preview(m.a, named("first", 2), 0, 0)
        .expect("sent");
    let second = m
        .remote
        .send_osd_preview(m.a, named("second", 2), 0, 0)
        .expect("sent");
    assert_ne!(first, second);
    assert_eq!(m.answered(m.a, first, &[0]), vec![]);
    assert_eq!(
        m.answered(m.a, second, &[0]),
        vec![(0, "second 0".to_owned())]
    );
}

#[test]
fn a_preview_that_cannot_be_sent_is_not_kept() {
    let (remote, tap) = client_with(0xFE, Arc::new(()));
    let unit = uid_n(0x21);
    remote.shared.process_datagram(
        &datagram(
            unit,
            op::SYS_HELLO,
            PROTOCOL_VERSION,
            &hello_payload(0x2F, "OneIP", "OI0021", "4.8.0", DeviceFeature::OSD_SYNC),
        ),
        FROM,
    );
    let mut c = content(1);
    c.images = Some(images());
    assert!(matches!(
        remote.send_osd_preview(unit, c, 0, 0),
        Err(ControlError::Send(crate::wire::SendError::NotConnected))
    ));
    assert!(lock(&remote.shared.osd).previews.is_empty());
    let _ = tap;
}

#[test]
fn a_preview_a_unit_would_refuse_is_refused() {
    let m = mesh();
    let c = uid_n(0x24);
    m.feed(
        c,
        op::SYS_HELLO,
        &hello_payload(0x2F, "OneIP", "OI0024", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    m.tap.clear();
    fn invalid<T>(r: Result<T, ControlError>) -> bool {
        matches!(r, Err(ControlError::InvalidRequest(_)))
    }
    assert!(invalid(m.remote.send_osd_preview(m.a, content(1), 0, 3601)));
    assert!(invalid(m.remote.hold_osd_preview(m.a, 1, 0, 3601)));
    assert!(invalid(m.remote.send_osd_preview(
        m.a,
        OsdSyncContent::default(),
        0,
        0
    )));
    assert!(matches!(
        m.remote.send_osd_preview(c, content(1), 0, 0),
        Err(ControlError::Unsupported(_))
    ));
    assert!(matches!(
        m.remote.commit_osd_preview(uid_n(0x7F), 1),
        Err(ControlError::UnknownDevice(_))
    ));
    assert!(m.sent().is_empty());
    m.remote
        .send_osd_preview(m.a, content(1), 0, 3600)
        .expect("the longest timeout is taken");
}
