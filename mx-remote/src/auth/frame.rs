// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! A signed frame: the protocol flags and the 28-byte trailer.
//!
//! ```text
//! header   'P8' | u16 protocol | uid[16] | u16 opcode | u16 len
//!          protocol = stamp | AUTH (0x8000) [| SEALED (0x4000)]
//! payload  len bytes, ciphertext when sealed
//! trailer  u32 key_id | u32 session | u32 counter | tag[16]
//! tag      HMAC(mac key, header ‖ payload ‖ trailer[0..12))[0..16]
//! ```
//!
//! `len` stays the payload length, so a signed datagram is `24 + len + 28`.

use super::crypto::{ct_eq, EpochKeys, FRAME_TAG_LEN};
use crate::wire::{DeviceUid, HEADER_LEN, UID_LEN};

/// Set in a signed frame's protocol field.
pub(crate) const FLAG_AUTH: u16 = 0x8000;
/// Set, besides [`FLAG_AUTH`], in a sealed frame's protocol field.
pub(crate) const FLAG_SEALED: u16 = 0x4000;
/// The bits of the protocol field that carry the opcode's stamp.
pub(crate) const STAMP_MASK: u16 = 0x3FFF;

/// Width of the trailer that follows a signed frame's payload.
pub(crate) const TRAILER_LEN: usize = 28;

/// The largest payload any frame carries while authentication is on, signed or
/// not: frames are built before it is known whether they will be signed.
pub(crate) const MAX_PAYLOAD: usize = 1448 - TRAILER_LEN;

/// The trailer's fields before the tag, which the tag covers.
const TRAILER_SIGNED_LEN: usize = TRAILER_LEN - FRAME_TAG_LEN;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Signs `frame`, a complete unflagged frame, and returns the datagram:
/// the flags set, the payload sealed if asked, the trailer appended.
pub(crate) fn sign(
    frame: &[u8],
    keys: &EpochKeys,
    session: u32,
    counter: u32,
    seal: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(frame.len() + TRAILER_LEN);
    out.extend_from_slice(frame);
    let flags = FLAG_AUTH | if seal { FLAG_SEALED } else { 0 };
    let protocol = (u16_at(&out, 2) & STAMP_MASK) | flags;
    out[2..4].copy_from_slice(&protocol.to_le_bytes());
    if seal {
        let sender = sender_of(&out);
        keys.seal(sender, session, counter, &mut out[HEADER_LEN..]);
    }
    out.extend_from_slice(&keys.key_id.to_le_bytes());
    out.extend_from_slice(&session.to_le_bytes());
    out.extend_from_slice(&counter.to_le_bytes());
    let tag = keys.tag(&out);
    out.extend_from_slice(&tag);
    out
}

fn sender_of(frame: &[u8]) -> DeviceUid {
    let mut uid = [0u8; UID_LEN];
    uid.copy_from_slice(&frame[4..4 + UID_LEN]);
    DeviceUid::from_array(uid)
}

/// A received datagram whose protocol field carries [`FLAG_AUTH`] and whose
/// length is exactly `24 + len + 28`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Signed<'a> {
    data: &'a [u8],
}

impl<'a> Signed<'a> {
    /// Reads `data` as a signed frame, or `None` when it is not flagged or its
    /// length is not exactly the header's payload length plus the trailer.
    /// The magic is the caller's check.
    pub(crate) fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < HEADER_LEN + TRAILER_LEN || u16_at(data, 2) & FLAG_AUTH == 0 {
            return None;
        }
        let len = usize::from(u16_at(data, 22));
        (data.len() == HEADER_LEN + len + TRAILER_LEN).then_some(Self { data })
    }

    pub(crate) fn sealed(&self) -> bool {
        u16_at(self.data, 2) & FLAG_SEALED != 0
    }

    /// The opcode's stamp, flags cleared.
    pub(crate) fn stamp(&self) -> u16 {
        u16_at(self.data, 2) & STAMP_MASK
    }

    pub(crate) fn sender(&self) -> DeviceUid {
        sender_of(self.data)
    }

    fn trailer_at(&self) -> usize {
        self.data.len() - TRAILER_LEN
    }

    pub(crate) fn key_id(&self) -> u32 {
        u32_at(self.data, self.trailer_at())
    }

    pub(crate) fn session(&self) -> u32 {
        u32_at(self.data, self.trailer_at() + 4)
    }

    pub(crate) fn counter(&self) -> u32 {
        u32_at(self.data, self.trailer_at() + 8)
    }

    pub(crate) fn tag(&self) -> &'a [u8] {
        &self.data[self.trailer_at() + TRAILER_SIGNED_LEN..]
    }

    /// Whether the tag is the one `keys` gives for this frame.
    pub(crate) fn verify(&self, keys: &EpochKeys) -> bool {
        let signed = &self.data[..self.trailer_at() + TRAILER_SIGNED_LEN];
        ct_eq(&keys.tag(signed), self.tag())
    }

    /// The frame as it would have arrived unsigned: flags cleared, trailer
    /// dropped, payload unsealed under `keys` when it was sealed.
    pub(crate) fn strip(&self, keys: &EpochKeys) -> Vec<u8> {
        let mut out = self.data[..self.trailer_at()].to_vec();
        out[2..4].copy_from_slice(&self.stamp().to_le_bytes());
        if self.sealed() {
            keys.seal(
                self.sender(),
                self.session(),
                self.counter(),
                &mut out[HEADER_LEN..],
            );
        }
        out
    }

    /// The frame unsigned without unsealing: for a frame under a key this unit
    /// does not hold, which is taken as plain only when it is not sealed.
    pub(crate) fn strip_unsealed(&self) -> Option<Vec<u8>> {
        if self.sealed() {
            return None;
        }
        let mut out = self.data[..self.trailer_at()].to_vec();
        out[2..4].copy_from_slice(&self.stamp().to_le_bytes());
        Some(out)
    }
}
