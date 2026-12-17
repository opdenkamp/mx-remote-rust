// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What a signed frame looks like to a reader without its key.
//!
//! A mesh with frame authentication on stamps a signed frame's protocol
//! field with [`FLAG_AUTH`], and a sealed one with [`FLAG_SEALED`] too, and
//! appends a [`TRAILER_LEN`]-byte trailer after the payload. The header's
//! length stays the payload's.

use std::borrow::Cow;

use super::frame::HEADER_LEN;

/// Set in a signed frame's protocol field.
pub(crate) const FLAG_AUTH: u16 = 0x8000;
/// Set, besides [`FLAG_AUTH`], in a sealed frame's protocol field.
pub(crate) const FLAG_SEALED: u16 = 0x4000;
/// The bits of the protocol field that carry the opcode's stamp.
pub(crate) const STAMP_MASK: u16 = 0x3FFF;
/// Width of the trailer that follows a signed frame's payload.
pub(crate) const TRAILER_LEN: usize = 28;

/// `data` as a reader without keys takes it:
/// - unflagged, unchanged;
/// - signed and not sealed, with the flags cleared and the trailer dropped,
///   its signature unchecked;
/// - sealed, with or without [`FLAG_AUTH`], or flagged and too short for a
///   trailer, `None`.
///
/// Whether what is left is as long as its header says is the caller's check.
pub(crate) fn unsigned(data: &[u8]) -> Option<Cow<'_, [u8]>> {
    let protocol = u16::from_le_bytes([*data.get(2)?, *data.get(3)?]);
    if protocol & (FLAG_AUTH | FLAG_SEALED) == 0 {
        return Some(Cow::Borrowed(data));
    }
    if protocol & FLAG_SEALED != 0 || data.len() < HEADER_LEN + TRAILER_LEN {
        return None;
    }
    let mut out = data[..data.len() - TRAILER_LEN].to_vec();
    out[2..4].copy_from_slice(&(protocol & STAMP_MASK).to_le_bytes());
    Some(Cow::Owned(out))
}
