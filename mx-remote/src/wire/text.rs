//! Text on the wire.
//!
//! Names (a hello's, a bay's, a port's) are Latin-1, one byte per
//! character, so a field's width in bytes is its width in characters.
//! Identifiers such as serials and versions are ASCII, which Latin-1
//! decodes unchanged.

/// `c` as its Latin-1 byte, `None` unless printable: C0 and C1 controls,
/// DEL and anything past U+00FF have none.
pub(crate) fn latin1(c: char) -> Option<u8> {
    let b = u8::try_from(u32::from(c)).ok()?;
    matches!(b, 0x20..=0x7E | 0xA0..=0xFF).then_some(b)
}

/// `s` as Latin-1 bytes, a character with no printable Latin-1 byte sent
/// as `?`, as the firmware writes one.
pub(crate) fn to_latin1(s: &str) -> impl Iterator<Item = u8> + '_ {
    s.chars().map(|c| latin1(c).unwrap_or(b'?'))
}

/// The bytes of a fixed-width field up to the first NUL, or all of `b`
/// when the value fills the field and leaves no room for one.
fn until_nul(b: &[u8]) -> &[u8] {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    &b[..end]
}

/// Decodes Latin-1: every byte is one character, a control character
/// included, as a unit stores text as it was sent.
pub(crate) fn from_latin1(b: &[u8]) -> String {
    b.iter().map(|&c| char::from(c)).collect()
}

/// Decodes a fixed-width Latin-1 wire field, cut at the first NUL.
pub(crate) fn cstr(b: &[u8]) -> String {
    from_latin1(until_nul(b))
}

/// Decodes a fixed-width field that holds Latin-1 or UTF-8, cut at the
/// first NUL. A pair C2 or C3 then 0x80 to 0xBF is UTF-8 for one character
/// up to U+00FF; every other byte is Latin-1. Latin-1 text has such a pair
/// only as "Â" or "Ã" right before a C1 control or a symbol from U+00A0 to
/// U+00BF, which no name holds.
pub(crate) fn cstr_mixed(b: &[u8]) -> String {
    let b = until_nul(b);
    let mut out = String::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        match (c, b.get(i + 1)) {
            (0xC2 | 0xC3, Some(&next)) if (0x80..=0xBF).contains(&next) => {
                out.push(char::from(((c & 0x03) << 6) | (next & 0x3F)));
                i += 2;
            }
            _ => {
                out.push(char::from(c));
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_latin1_up_to_its_nul() {
        assert_eq!(cstr(b"Caf\xE9\0junk"), "Caf\u{e9}");
        assert_eq!(
            cstr(b"\x7F\x80\x9F\xA0\xFF"),
            "\u{7f}\u{80}\u{9f}\u{a0}\u{ff}"
        );
        assert_eq!(cstr(b"full"), "full");
    }

    #[test]
    fn a_mixed_field_reads_a_utf8_pair_as_one_character() {
        assert_eq!(cstr_mixed(b"Caf\xC3\xA9 \xC2\xA0x"), "Caf\u{e9} \u{a0}x");
        assert_eq!(
            cstr_mixed(b"Caf\xE9\0\xC3\xA9"),
            "Caf\u{e9}",
            "Latin-1, cut"
        );
        assert_eq!(cstr_mixed(b"\xC3\xC0"), "\u{c3}\u{c0}", "no continuation");
        assert_eq!(cstr_mixed(b"\xC3\x7F"), "\u{c3}\u{7f}", "below the range");
        assert_eq!(cstr_mixed(b"\xC4\x80"), "\u{c4}\u{80}", "past U+00FF");
        assert_eq!(cstr_mixed(b"x\xC3"), "x\u{c3}", "a lone lead byte");
        assert_eq!(cstr_mixed(b"\xC3\x80\xC3\xBF"), "\u{c0}\u{ff}", "the ends");
        assert_eq!(cstr_mixed(b"\xC2\x80"), "\u{80}");
    }

    #[test]
    fn a_linked_bay_name_goes_out_in_latin1() {
        let target = crate::wire::DeviceUid::from_array([1; 16]);
        let link = crate::wire::build_unit_link(target, false, 1, "", "Sortie \u{e9}t\u{e9}");
        assert_eq!(&link[39..56], b"Sortie \xE9t\xE9\0\0\0\0\0\0\0");
    }

    #[test]
    fn text_goes_out_as_printable_latin1() {
        let sent: Vec<u8> =
            to_latin1("Caf\u{e9} \u{20ac}\n~\u{7f}\u{9f}\u{a0}\u{ff}\u{100}").collect();
        assert_eq!(sent, b"Caf\xE9 ??~??\xA0\xFF?");
    }
}
