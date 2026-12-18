// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What the source on an input is showing.

use crate::event::Event;
use crate::state::State;
use crate::types::{BayContentField, BAY_CONTENT_KEY_MAX, BAY_CONTENT_VALUE_MAX};
use crate::wire::{latin1, BayUid};

use super::handlers::u16_at;
use super::Rx;

/// The ports a unit reports content for are below this.
const CONTENT_PORTS: u16 = 12;

/// Applies the content a unit reports for one of its inputs.
///
/// The input's port is a `u16` at 0, and every field behind it is a key and a
/// value, each NUL terminated, packed back to back up to the end of the
/// payload. A report with no fields says the input shows nothing now.
///
/// Each field is cleaned as a receiving unit cleans it, so this client shows
/// what a unit's own API would. A field that is empty once cleaned, or whose
/// key an earlier field already gave, is dropped.
pub(super) fn bay_content(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    if p.len() < 2 {
        return;
    }
    let port = u16_at(p, 0);
    if port >= CONTENT_PORTS {
        return;
    }
    let mut content: Vec<BayContentField> = Vec::new();
    let mut strings = p[2..].split(|&b| b == 0);
    // `split` yields what follows the last NUL as one more piece, so a value
    // is terminated only when another piece comes after it.
    while let (Some(key), Some(value)) = (strings.next(), strings.next()) {
        if strings.clone().next().is_none() {
            break;
        }
        let key: String = key
            .iter()
            .copied()
            .filter(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            .take(BAY_CONTENT_KEY_MAX)
            .map(char::from)
            .collect();
        let value = clean_value(value);
        if key.is_empty() || value.is_empty() || content.iter().any(|f| f.key == key) {
            continue;
        }
        content.push(BayContentField { key, value });
    }
    if let Some(bay) = state.bay_mut(BayUid::new(rx.sender(), port)) {
        bay.set_content(content, ev);
    }
}

/// Cleans a value as a unit does, into printable Latin-1 (U+0020 to
/// U+007E, U+00A0 to U+00FF). A valid UTF-8 character up to U+00FF is that
/// character and any other one `?`; a byte that starts no valid UTF-8
/// character is Latin-1. Then every control character is dropped, and the
/// rest cut to [`BAY_CONTENT_VALUE_MAX`] characters.
fn clean_value(raw: &[u8]) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(&b) = rest.first() {
        let (c, used) = match utf8_char(rest) {
            Some((c, n)) if u32::from(c) <= 0xFF => (c, n),
            Some((_, n)) => ('?', n),
            None => (char::from(b), 1),
        };
        rest = &rest[used..];
        if latin1(c).is_some() {
            out.push(c);
        }
    }
    out.chars().take(BAY_CONTENT_VALUE_MAX).collect()
}

/// The valid UTF-8 character `b` starts with, and its length in bytes.
fn utf8_char(b: &[u8]) -> Option<(char, usize)> {
    let len = match b.first()? {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let c = std::str::from_utf8(b.get(..len)?).ok()?.chars().next()?;
    Some((c, len))
}
