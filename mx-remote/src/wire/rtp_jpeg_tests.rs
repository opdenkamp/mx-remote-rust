// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! RFC 2435 reassembly against vectors that libjpeg's standard tables pin:
//! its quantization tables at each quality, its Annex K Huffman tables, and
//! the Appendix B header those make for a 320x256 type 1 picture.

use super::*;

fn unhex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// libjpeg's tables at a quality, luma then chroma.
const TABLES: [(u8, &str, &str); 5] = [
    (
        50,
        "100b0c0e0c0a100e0d0e1211101318281a181616183123251d283a333d3c3933383740485c4e404457453738506d51575f626768673e4d71797064785c656763",
        "1112121815182f1a1a2f634238426363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363",
    ),
    (
        80,
        "06040506050406060506070706080a100a0a09090a140e0f0c1017141818171416161a1d251f1a1b231c1616202c20232627292a29191f2d302d283025282928",
        "0707070a080a130a0a13281a161a2828282828282828282828282828282828282828282828282828282828282828282828282828282828282828282828282828",
    ),
    (
        49,
        "100b0c0e0c0a100e0d0e1211101318291b181616183224261e293b343e3d3a34393841495e50414559463839526f53596164696a693f4f737b72667a5e676965",
        "111212181518301b1b30654339436565656565656565656565656565656565656565656565656565656565656565656565656565656565656565656565656565",
    ),
    (
        20,
        "281c1e231e19282321232d2b28303c64413c37373c7b585d4964918099968f808c8aa0b4e6c3a0aadaad8a8cc8ffcbdaeef5ffffff9bc1fffffffaffe6fdfff8",
        "2b2d2d3c353c76414176f8a58ca5f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8f8",
    ),
    (
        5,
        "a06e788c7864a08c828cb4aaa0bef0fffff0dcdcf0ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        "aab4b4f0d2f0ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    ),
];

/// The header of a type 1 picture at quality 50, 320 by 256 pixels.
const HDR: &str = "ffd8ffdb004300100b0c0e0c0a100e0d0e1211101318281a181616183123251d283a333d3c3933383740485c4e404457453738506d51575f626768673e4d71797064785c656763ffdb0043011112121815182f1a1a2f634238426363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363636363ffc00011080100014003002200011101021101ffc4001f0000010501010101010100000000000000000102030405060708090a0bffc400b5100002010303020403050504040000017d01020300041105122131410613516107227114328191a1082342b1c11552d1f02433627282090a161718191a25262728292a3435363738393a434445464748494a535455565758595a636465666768696a737475767778797a838485868788898a92939495969798999aa2a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae1e2e3e4e5e6e7e8e9eaf1f2f3f4f5f6f7f8f9faffc4001f0100030101010101010101010000000000000102030405060708090a0bffc400b51100020102040403040705040400010277000102031104052131061241510761711322328108144291a1b1c109233352f0156272d10a162434e125f11718191a262728292a35363738393a434445464748494a535455565758595a636465666768696a737475767778797a82838485868788898a92939495969798999aa2a3a4a5a6a7a8a9aab2b3b4b5b6b7b8b9bac2c3c4c5c6c7c8c9cad2d3d4d5d6d7d8d9dae2e3e4e5e6e7e8e9eaf2f3f4f5f6f7f8f9faffda000c03000001110211003f00";

const T: u32 = 0x0102_0304;

/// A type 1 packet at quality 50, 40 by 32 blocks.
fn packet(seq: u16, ts: u32, offset: u32, marker: bool, scan: &[u8]) -> Vec<u8> {
    let mut p = vec![0x80, if marker { 0x9A } else { 0x1A }];
    p.extend_from_slice(&seq.to_be_bytes());
    p.extend_from_slice(&ts.to_be_bytes());
    p.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x00]);
    p.extend_from_slice(&offset.to_be_bytes()[1..]);
    p.extend_from_slice(&[0x01, 0x32, 0x28, 0x20]);
    p.extend_from_slice(scan);
    p
}

/// The picture a type 1, quality 50, 320x256 scan makes.
fn jpeg(scan: &[u8]) -> Vec<u8> {
    let mut j = unhex(HDR);
    j.extend_from_slice(scan);
    j.extend_from_slice(&EOI);
    j
}

fn pictures(packets: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut a = RtpJpegAssembler::new();
    packets
        .iter()
        .filter_map(|p| a.push(p))
        .map(|f| f.jpeg)
        .collect()
}

#[test]
fn the_tables_are_libjpegs_at_each_quality() {
    for (q, luma, chroma) in TABLES {
        let (l, c) = rtp_jpeg_quant_tables(q);
        assert_eq!(l.to_vec(), unhex(luma), "luma at {q}");
        assert_eq!(c.to_vec(), unhex(chroma), "chroma at {q}");
    }
}

#[test]
fn the_tables_clamp_the_quality_and_their_values() {
    for q in 100..=127 {
        assert_eq!(rtp_jpeg_quant_tables(q), rtp_jpeg_quant_tables(99));
    }
    let (luma, chroma) = rtp_jpeg_quant_tables(99);
    assert_eq!((luma[0], luma[1], luma[63]), (1, 1, 2));
    assert!(luma.iter().chain(&chroma).all(|&v| v >= 1));
    let (luma, chroma) = rtp_jpeg_quant_tables(1);
    assert!(luma.iter().chain(&chroma).all(|&v| v == 0xFF));
}

#[test]
fn the_headers_are_appendix_bs() {
    assert_eq!(rtp_jpeg_headers(1, 50, 320, 256), unhex(HDR));
    let mut type0 = unhex(HDR);
    type0[151] = 0x21;
    assert_eq!(rtp_jpeg_headers(0, 50, 320, 256), type0);
}

#[test]
fn a_whole_picture_is_given_across_a_wrapping_sequence() {
    let mut a = RtpJpegAssembler::new();
    assert_eq!(a.push(&packet(0xFFFE, T, 0, false, &[0xA1, 0xA2])), None);
    assert_eq!(a.push(&packet(0xFFFF, T, 2, false, &[0xA3])), None);
    let frame = a
        .push(&packet(0, T, 3, true, &[0xA4, 0xFF, 0x00]))
        .expect("a picture");
    assert_eq!(frame.jpeg, jpeg(&[0xA1, 0xA2, 0xA3, 0xA4, 0xFF, 0x00]));
    assert_eq!(
        (frame.width, frame.height, frame.rtp_timestamp),
        (320, 256, T)
    );
    // A scan that ends in an end-of-image marker gets no second one.
    let frame = a
        .push(&packet(1, T + 1, 0, true, &[0xB1, 0xFF, 0xD9]))
        .expect("a picture");
    let mut whole = unhex(HDR);
    whole.extend_from_slice(&[0xB1, 0xFF, 0xD9]);
    assert_eq!(frame.jpeg, whole);
}

#[test]
fn a_damaged_picture_is_dropped_and_the_next_one_taken() {
    let got = pictures(&[
        // A lost packet.
        packet(0x10, T, 0, false, &[0xA1, 0xA2]),
        packet(0x12, T, 3, true, &[0xA4]),
        // A hole in the offsets.
        packet(0x13, T + 1, 0, false, &[0xB1]),
        packet(0x14, T + 1, 2, true, &[0xB3]),
        // The first packet lost.
        packet(0x16, T + 2, 1, true, &[0xC2]),
        // A picture cut short by the next one.
        packet(0x17, T + 3, 0, false, &[0xD1]),
        packet(0x18, T + 4, 0, true, &[0xE1]),
        // Nothing left to finish.
        packet(0x19, T + 4, 1, true, &[0xE2]),
        packet(0x20, T + 5, 0, false, &[0xF1]),
        packet(0x21, T + 5, 1, true, &[0xF2]),
    ]);
    assert_eq!(got, [jpeg(&[0xE1]), jpeg(&[0xF1, 0xF2])]);
}

#[test]
fn a_sequence_gap_drops_the_picture_though_the_offsets_meet() {
    let got = pictures(&[
        packet(1, T, 0, false, &[0xA1]),
        packet(3, T, 1, true, &[0xA2]),
    ]);
    assert!(got.is_empty());
}

#[test]
fn a_scan_past_the_cap_is_dropped() {
    for (n, kept) in [(RTP_JPEG_SCAN_MAX, true), (RTP_JPEG_SCAN_MAX + 1, false)] {
        let got = pictures(&[
            packet(1, T, 0, false, &vec![0xA1; n - 1]),
            packet(2, T, (n - 1) as u32, true, &[0xA2]),
        ]);
        assert_eq!(got.len(), usize::from(kept), "a scan of {n}");
    }
}

#[test]
fn a_packet_of_the_next_picture_never_finishes_this_one() {
    let got = pictures(&[
        packet(1, T, 0, false, &[0xA1]),
        packet(2, T + 1, 1, true, &[0xB2]),
    ]);
    assert!(got.is_empty());
}

#[test]
fn packets_that_disagree_on_the_picture_drop_it() {
    let mut second = packet(2, T, 1, true, &[0xA2]);
    second[17] = 51;
    let got = pictures(&[packet(1, T, 0, false, &[0xA1]), second]);
    assert!(got.is_empty());
}

#[test]
fn a_refused_packet_gives_nothing() {
    let pair = || {
        [
            packet(1, T, 0, false, &[0xA1]),
            packet(2, T, 1, true, &[0xA2]),
        ]
    };
    assert_eq!(pictures(&pair()), [jpeg(&[0xA1, 0xA2])]);
    type Edit = fn(&mut Vec<u8>);
    let edits: [(&str, Edit); 8] = [
        ("RTP version 1", |p| p[0] = 0x40),
        ("payload type 96", |p| p[1] = (p[1] & 0x80) | 0x60),
        ("type 2", |p| p[16] = 0x02),
        ("type 65, with restart markers", |p| p[16] = 0x41),
        ("quality 0", |p| p[17] = 0x00),
        ("quality 128, with its own tables", |p| p[17] = 0x80),
        ("no width", |p| p[18] = 0x00),
        ("no height", |p| p[19] = 0x00),
    ];
    for (what, edit) in edits {
        let mut packets = pair();
        packets.iter_mut().for_each(edit);
        assert!(pictures(&packets).is_empty(), "{what}");
    }
    let mut a = RtpJpegAssembler::new();
    for short in [
        &[][..],
        &[0x80],
        &[0x80, 0x9A, 0x00, 0x01],
        &packet(1, T, 0, true, &[])[..19],
    ] {
        assert_eq!(a.push(short), None, "{short:02x?}");
    }
}

#[test]
fn csrcs_an_extension_and_padding_are_skipped() {
    let plain = packet(1, T, 0, true, &[0xA1]);
    let mut p = vec![0xB1];
    p.extend_from_slice(&plain[1..12]);
    p.extend_from_slice(&[0x09, 0x09, 0x09, 0x09]);
    p.extend_from_slice(&[0xBE, 0xDE, 0x00, 0x01, 0x07, 0x07, 0x07, 0x07]);
    p.extend_from_slice(&plain[12..]);
    p.extend_from_slice(&[0x00, 0x00, 0x03]);
    assert_eq!(pictures(&[p]), [jpeg(&[0xA1])]);
}

/// A picture laid out as a unit sends its preview: type 1 at quality 75,
/// 40 by 22 blocks, its 9800-byte scan in 1400-byte packets of 1440 bytes,
/// each behind a 20-byte RFC 8285 extension of one 15-byte element. The
/// scan is made up.
#[test]
fn a_picture_in_a_units_layout_is_put_together() {
    let scan: Vec<u8> = (0..9800u32).map(|i| (i * 31 % 251) as u8).collect();
    let mut a = RtpJpegAssembler::new();
    let mut got = None;
    for (n, chunk) in scan.chunks(1400).enumerate() {
        let last = (n + 1) * 1400 == scan.len();
        let mut p = vec![0x90, if last { 0x9A } else { 0x1A }];
        p.extend_from_slice(&(0x4000 + n as u16).to_be_bytes());
        p.extend_from_slice(&T.to_be_bytes());
        p.extend_from_slice(&[0x11, 0x22, 0x33, 0x44]);
        p.extend_from_slice(&[0xBE, 0xDE, 0x00, 0x04, 0x1E]);
        p.extend_from_slice(&[0xC5; 15]);
        p.push(0x00);
        p.extend_from_slice(&((n * 1400) as u32).to_be_bytes()[1..]);
        p.extend_from_slice(&[0x01, 75, 40, 22]);
        p.extend_from_slice(chunk);
        assert_eq!(p.len(), 1440);
        assert!(got.is_none(), "nothing before the last packet");
        got = a.push(&p);
    }
    let frame = got.expect("a picture");
    assert_eq!((frame.width, frame.height), (320, 176));
    let header = rtp_jpeg_headers(1, 75, 320, 176);
    assert_eq!(header[7..11], [0x08, 0x06, 0x06, 0x07], "the tables at 75");
    let mut whole = header;
    whole.extend_from_slice(&scan);
    whole.extend_from_slice(&EOI);
    assert_eq!(frame.jpeg, whole);
}
