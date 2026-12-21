// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! RFC 2435 RTP/JPEG: putting a OneIP unit's live preview back together.
//!
//! A unit sends each picture as one burst of RTP packets carrying the JPEG
//! scan and an 8-byte header that names its type, quality and size; the
//! JPEG headers themselves are not sent. A unit sends type 0 or 1 at a
//! quality below 128, so the quantization tables are RFC 2435's Appendix A
//! tables at that quality, and no restart markers. The headers rebuilt here
//! are Appendix B's, with no JFIF APP0.

/// The largest scan a picture may carry before it is dropped.
pub const RTP_JPEG_SCAN_MAX: usize = 1 << 20;

/// The RTP payload type of JPEG.
const PAYLOAD_TYPE: u8 = 26;

/// Width of the RTP fixed header.
const RTP_HEADER_LEN: usize = 12;

/// Width of the RFC 2435 main JPEG header.
const JPEG_HEADER_LEN: usize = 8;

/// The JPEG end-of-image marker.
const EOI: [u8; 2] = [0xFF, 0xD9];

/// The luminance and chrominance tables at quality 50, in zigzag order.
const LUMA: [u8; 64] = [
    16, 11, 12, 14, 12, 10, 16, 14, 13, 14, 18, 17, 16, 19, 24, 40, 26, 24, 22, 22, 24, 49, 35, 37,
    29, 40, 58, 51, 61, 60, 57, 51, 56, 55, 64, 72, 92, 78, 64, 68, 87, 69, 55, 56, 80, 109, 81,
    87, 95, 98, 103, 104, 103, 62, 77, 113, 121, 112, 100, 120, 92, 101, 103, 99,
];
const CHROMA: [u8; 64] = [
    17, 18, 18, 24, 21, 24, 47, 26, 26, 47, 99, 66, 56, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// The standard Huffman tables of JPEG's Annex K: the code counts per
/// length, then the symbols.
const LUMA_DC_LENS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const CHROMA_DC_LENS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_SYMBOLS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const LUMA_AC_LENS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D];
const LUMA_AC_SYMBOLS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];
const CHROMA_AC_LENS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const CHROMA_AC_SYMBOLS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
    0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
    0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
    0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
    0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

/// The luminance and chrominance quantization tables RFC 2435 gives a
/// quality `q` below 128, in zigzag order.
///
/// The scale takes `q` as 1 to 99, so 0 counts as 1 and 100 to 127 as 99,
/// and every value is kept within 1 to 255.
pub fn rtp_jpeg_quant_tables(q: u8) -> ([u8; 64], [u8; 64]) {
    let factor = u32::from(q.clamp(1, 99));
    let scale = if factor < 50 {
        5000 / factor
    } else {
        200 - factor * 2
    };
    let at = |base: u8| ((u32::from(base) * scale + 50) / 100).clamp(1, 255) as u8;
    (LUMA.map(at), CHROMA.map(at))
}

/// The JPEG headers RFC 2435's Appendix B rebuilds for a picture of type
/// `kind` and quality `q`, `width` by `height` pixels: everything a scan
/// needs before it, from the start-of-image marker to the start of scan.
///
/// Type 0 is 4:2:2 and type 1 4:2:0; RFC 2435 samples every other type as
/// type 1 does. There is no restart interval and no JFIF APP0.
pub fn rtp_jpeg_headers(kind: u8, q: u8, width: u16, height: u16) -> Vec<u8> {
    let (luma, chroma) = rtp_jpeg_quant_tables(q);
    let mut h = Vec::with_capacity(605);
    h.extend_from_slice(&[0xFF, 0xD8]);
    for (id, table) in [(0, &luma), (1, &chroma)] {
        h.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, id]);
        h.extend_from_slice(table);
    }
    h.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
    h.extend_from_slice(&height.to_be_bytes());
    h.extend_from_slice(&width.to_be_bytes());
    let luma_sampling = if kind == 0 { 0x21 } else { 0x22 };
    h.extend_from_slice(&[3, 0, luma_sampling, 0, 1, 0x11, 1, 2, 0x11, 1]);
    for (class_id, lens, symbols) in [
        (0x00, &LUMA_DC_LENS, &DC_SYMBOLS[..]),
        (0x10, &LUMA_AC_LENS, &LUMA_AC_SYMBOLS[..]),
        (0x01, &CHROMA_DC_LENS, &DC_SYMBOLS[..]),
        (0x11, &CHROMA_AC_LENS, &CHROMA_AC_SYMBOLS[..]),
    ] {
        let len = (3 + lens.len() + symbols.len()) as u16;
        h.extend_from_slice(&[0xFF, 0xC4]);
        h.extend_from_slice(&len.to_be_bytes());
        h.push(class_id);
        h.extend_from_slice(lens);
        h.extend_from_slice(symbols);
    }
    h.extend_from_slice(&[
        0xFF, 0xDA, 0x00, 0x0C, 3, 0, 0x00, 1, 0x11, 2, 0x11, 0, 63, 0,
    ]);
    h
}

/// A whole picture an [`RtpJpegAssembler`] put together.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct JpegFrame {
    /// The JPEG file: the rebuilt headers, the scan, and an end-of-image
    /// marker unless the scan ends in one.
    pub jpeg: Vec<u8>,
    /// Its width in pixels.
    pub width: u16,
    /// Its height in pixels.
    pub height: u16,
    /// The RTP timestamp its packets carried.
    pub rtp_timestamp: u32,
}

/// What one RTP/JPEG packet says about its picture.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Picture {
    kind: u8,
    q: u8,
    width: u8,
    height: u8,
}

/// One packet, parsed.
struct Packet<'a> {
    marker: bool,
    seq: u16,
    timestamp: u32,
    offset: usize,
    picture: Picture,
    scan: &'a [u8],
}

/// The picture being put together.
struct Partial {
    timestamp: u32,
    picture: Picture,
    last_seq: u16,
    scan: Vec<u8>,
    broken: bool,
}

/// Puts RFC 2435 RTP/JPEG packets, already decrypted, back together into
/// whole pictures.
///
/// It holds one picture at a time, from the packet at offset 0 to the one
/// with the marker bit, and gives it only when every packet in between
/// arrived in order. The picture is dropped when:
///
/// - a packet's sequence number does not follow the one before it;
/// - its offset is not the number of scan bytes so far;
/// - its type, quality or size differ from the first packet's;
/// - the scan grows past [`RTP_JPEG_SCAN_MAX`];
/// - a packet with another timestamp arrives first, which starts afresh;
/// - a packet is refused: not RTP version 2 with payload type 26, cut
///   short, of a type other than 0 or 1, of quality 0 or 128 and up, or of
///   zero width or height.
#[derive(Default)]
pub struct RtpJpegAssembler {
    partial: Option<Partial>,
}

impl RtpJpegAssembler {
    /// An assembler holding nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one packet, and gives the picture it completes.
    pub fn push(&mut self, packet: &[u8]) -> Option<JpegFrame> {
        let p = parse(packet)?;
        if self
            .partial
            .as_ref()
            .is_some_and(|part| part.timestamp != p.timestamp)
        {
            self.partial = None;
        }
        if p.offset == 0 {
            self.partial = Some(Partial {
                timestamp: p.timestamp,
                picture: p.picture,
                last_seq: p.seq,
                scan: Vec::new(),
                broken: false,
            });
        } else {
            let part = self.partial.as_mut()?;
            part.broken |= p.seq != part.last_seq.wrapping_add(1)
                || p.offset != part.scan.len()
                || p.picture != part.picture;
            part.last_seq = p.seq;
        }
        let part = self.partial.as_mut()?;
        if !part.broken {
            if part.scan.len() + p.scan.len() > RTP_JPEG_SCAN_MAX {
                part.broken = true;
                part.scan = Vec::new();
            } else {
                part.scan.extend_from_slice(p.scan);
            }
        }
        if !p.marker {
            return None;
        }
        let part = self.partial.take()?;
        if part.broken {
            return None;
        }
        let Picture {
            kind,
            q,
            width,
            height,
        } = part.picture;
        let (width, height) = (u16::from(width) * 8, u16::from(height) * 8);
        let mut jpeg = rtp_jpeg_headers(kind, q, width, height);
        jpeg.extend_from_slice(&part.scan);
        if !part.scan.ends_with(&EOI) {
            jpeg.extend_from_slice(&EOI);
        }
        Some(JpegFrame {
            jpeg,
            width,
            height,
            rtp_timestamp: part.timestamp,
        })
    }
}

/// Parses one packet, `None` for one refused.
fn parse(p: &[u8]) -> Option<Packet<'_>> {
    let first = *p.first()?;
    let second = *p.get(1)?;
    if first >> 6 != 2 || second & 0x7F != PAYLOAD_TYPE {
        return None;
    }
    let mut start = RTP_HEADER_LEN + 4 * usize::from(first & 0x0F);
    if first & 0x10 != 0 {
        let words = u16::from_be_bytes([*p.get(start + 2)?, *p.get(start + 3)?]);
        start += 4 + 4 * usize::from(words);
    }
    let end = if first & 0x20 != 0 {
        p.len().checked_sub(usize::from(*p.last()?))?
    } else {
        p.len()
    };
    let header = p.get(start..start + JPEG_HEADER_LEN)?;
    let scan = p.get(start + JPEG_HEADER_LEN..end)?;
    let picture = Picture {
        kind: header[4],
        q: header[5],
        width: header[6],
        height: header[7],
    };
    if picture.kind > 1 || picture.q == 0 || picture.q >= 128 {
        return None;
    }
    if picture.width == 0 || picture.height == 0 {
        return None;
    }
    Some(Packet {
        marker: second & 0x80 != 0,
        seq: u16::from_be_bytes([p[2], p[3]]),
        timestamp: u32::from_be_bytes([p[4], p[5], p[6], p[7]]),
        offset: usize::from(header[1]) << 16 | usize::from(header[2]) << 8 | usize::from(header[3]),
        picture,
        scan,
    })
}

#[cfg(test)]
#[path = "rtp_jpeg_tests.rs"]
mod tests;
