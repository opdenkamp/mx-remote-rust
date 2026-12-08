// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Claim codes, pairing codes and the pairing flags of PUBKEY and JOIN.
//!
//! A unit's claim code comes from its secret key alone: the controller learns
//! it from the installer, never from the wire. A KEY locked under the claimed
//! pair key proves the controller was given it.
//!
//! A pairing code is the short code a unit shows on its output, a new one
//! every minute. It never reaches a key directly: CPace turns it into the pair
//! key, so a recorded pairing gives nothing to guess codes against.

/// The 32 symbols of a claim code's text: Crockford base32.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Bytes in a claim code.
pub(crate) const CLAIM_CODE_LEN: usize = 10;

/// A unit's claim code: the first 10 bytes of
/// `HMAC-SHA256(secret key, "P8 mx_remote claim code")`.
///
/// It prints as 16 characters of Crockford base32, most significant bit
/// first, in four groups: `XXXX-XXXX-XXXX-XXXX`. It parses from that text with
/// case, spaces and dashes ignored, and O, I and L read as 0, 1 and 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClaimCode([u8; CLAIM_CODE_LEN]);

impl ClaimCode {
    /// The code whose bytes are `bytes`.
    pub const fn from_bytes(bytes: [u8; CLAIM_CODE_LEN]) -> Self {
        Self(bytes)
    }

    /// Its 10 bytes, as the claimed pair key takes them.
    pub const fn as_bytes(&self) -> &[u8; CLAIM_CODE_LEN] {
        &self.0
    }

    fn value(&self) -> u128 {
        self.0.iter().fold(0, |v, b| (v << 8) | u128::from(*b))
    }
}

/// The code is a secret until the unit is paired: its debug form hides it.
impl core::fmt::Debug for ClaimCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ClaimCode(..)")
    }
}

impl core::fmt::Display for ClaimCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let value = self.value();
        for i in 0..16 {
            if i > 0 && i % 4 == 0 {
                f.write_str("-")?;
            }
            let symbol = (value >> (75 - 5 * i)) & 31;
            write!(f, "{}", char::from(CROCKFORD[symbol as usize]))?;
        }
        Ok(())
    }
}

/// The text is not 16 base32 symbols, once case, spaces and dashes are set
/// aside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidClaimCode;

impl core::fmt::Display for InvalidClaimCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a claim code is 16 characters of Crockford base32")
    }
}

impl std::error::Error for InvalidClaimCode {}

impl core::str::FromStr for ClaimCode {
    type Err = InvalidClaimCode;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut value: u128 = 0;
        let mut symbols = 0;
        for c in text.chars().filter(|c| !matches!(c, '-' | ' ')) {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let symbol = CROCKFORD
                .iter()
                .position(|s| char::from(*s) == c)
                .ok_or(InvalidClaimCode)?;
            symbols += 1;
            value = (value << 5) | symbol as u128;
        }
        if symbols != 16 {
            return Err(InvalidClaimCode);
        }
        let mut bytes = [0u8; CLAIM_CODE_LEN];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (value >> (8 * (CLAIM_CODE_LEN - 1 - i))) as u8;
        }
        Ok(Self(bytes))
    }
}

/// The 6 digits a unit with [`PairFlags::otp`] shows on its output, as the
/// installer typed them ([`Remote::auth_build_pake`](crate::Remote::auth_build_pake)).
///
/// It parses from exactly 6 ASCII digits, spaces and dashes ignored.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PairingCode([u8; PAIRING_CODE_LEN]);

/// Digits in a pairing code.
const PAIRING_CODE_LEN: usize = 6;

impl PairingCode {
    /// The digits as ASCII: CPace's password.
    pub(crate) fn as_ascii(&self) -> &[u8; PAIRING_CODE_LEN] {
        &self.0
    }

    /// The code for `n`, zero-padded to 6 digits; `None` above 999999.
    pub(crate) fn from_number(n: u32) -> Option<Self> {
        if n > 999_999 {
            return None;
        }
        let mut digits = [0u8; PAIRING_CODE_LEN];
        let mut rest = n;
        for d in digits.iter_mut().rev() {
            *d = b'0' + (rest % 10) as u8;
            rest /= 10;
        }
        Some(Self(digits))
    }

    /// The code as a number, 0..=999999.
    pub(crate) fn number(&self) -> u32 {
        self.0.iter().fold(0, |n, d| n * 10 + u32::from(d - b'0'))
    }

    /// A code drawn uniformly from 000000..=999999 by the OS entropy source.
    pub(crate) fn random() -> Self {
        // The largest multiple of 10^6 a u32 holds: draws at or above it are
        // redrawn, so every code is equally likely.
        const LIMIT: u32 = u32::MAX - u32::MAX % 1_000_000;
        loop {
            let mut b = [0u8; 4];
            super::engine::os_random(&mut b);
            let n = u32::from_le_bytes(b);
            if n < LIMIT {
                return Self::from_number(n % 1_000_000).expect("below 10^6");
            }
        }
    }
}

/// The code is a secret while it shows: its debug form hides it.
impl core::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PairingCode(..)")
    }
}

impl core::fmt::Display for PairingCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0
            .iter()
            .try_for_each(|d| write!(f, "{}", char::from(*d)))
    }
}

/// The text is not 6 digits, once spaces and dashes are set aside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidPairingCode;

impl core::fmt::Display for InvalidPairingCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a pairing code is 6 digits")
    }
}

impl std::error::Error for InvalidPairingCode {}

impl core::str::FromStr for PairingCode {
    type Err = InvalidPairingCode;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut digits = [0u8; PAIRING_CODE_LEN];
        let mut n = 0;
        for c in text.chars().filter(|c| !matches!(c, '-' | ' ')) {
            if !c.is_ascii_digit() || n == PAIRING_CODE_LEN {
                return Err(InvalidPairingCode);
            }
            digits[n] = c as u8;
            n += 1;
        }
        if n != PAIRING_CODE_LEN {
            return Err(InvalidPairingCode);
        }
        Ok(Self(digits))
    }
}

/// A claimed pair key, as the controller of the keys stores it for one peer
/// ([`Remote::auth_claimed_pair_key`](crate::Remote::auth_claimed_pair_key)):
/// the claim code it binds is not needed again once the peer is paired.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PairKey([u8; 32]);

impl PairKey {
    /// The key whose bytes are `bytes`, as stored.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Its 32 bytes, to store.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// The key is a secret: its debug form hides it.
impl core::fmt::Debug for PairKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PairKey(..)")
    }
}

/// The flags a unit sends in PUBKEY and JOIN: how it can be paired.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct PairFlags {
    /// It takes a KEY under the claimed pair key, and requires that key
    /// unless `open`. A unit on firmware from before claim codes sets none of
    /// these flags.
    pub claim: bool,
    /// It also takes a KEY under the unclaimed pair key now: its no-code
    /// window is open. Only firmware from before moving units between meshes
    /// has such a window; later firmware and this crate never set it.
    pub open: bool,
    /// It shows its codes on an output too.
    pub screen: bool,
    /// It shows a pairing code when sent SHOW_CODE, and pairs by it through
    /// CPace ([`Remote::auth_build_pake`](crate::Remote::auth_build_pake)).
    /// It still takes a KEY under the claimed pair key. Firmware that moves
    /// units between meshes sets it on every unit; older firmware sets it
    /// only with `screen`.
    pub otp: bool,
    /// It is answering a PAIR from the controller it was a member of before
    /// frame authentication. It takes one KEY under the unclaimed pair key
    /// from that controller alone, within two minutes of the PAIR.
    /// [`PairFlags::pairing`] ignores this flag: the controller that sent the
    /// PAIR chooses the unclaimed key itself.
    pub upgrade: bool,
    /// It holds another mesh's keys: it takes a KEY only with a code,
    /// whatever the other flags say.
    pub pinned: bool,
    /// It pairs by CPace under its login password too
    /// ([`Remote::auth_build_pake_password`](crate::Remote::auth_build_pake_password)),
    /// default password included. It sends its [`PasswordSalt`] after every
    /// PUBKEY and JOIN.
    pub password: bool,
}

const FLAG_CLAIM: u8 = 1;
const FLAG_OPEN: u8 = 2;
const FLAG_SCREEN: u8 = 4;
const FLAG_OTP: u8 = 8;
const FLAG_UPGRADE: u8 = 0x10;
const FLAG_PINNED: u8 = 0x20;
const FLAG_PASSWORD: u8 = 0x40;

impl PairFlags {
    pub(crate) fn from_wire(b: u8) -> Self {
        Self {
            claim: b & FLAG_CLAIM != 0,
            open: b & FLAG_OPEN != 0,
            screen: b & FLAG_SCREEN != 0,
            otp: b & FLAG_OTP != 0,
            upgrade: b & FLAG_UPGRADE != 0,
            pinned: b & FLAG_PINNED != 0,
            password: b & FLAG_PASSWORD != 0,
        }
    }

    pub(crate) fn to_wire(self) -> u8 {
        [
            (self.claim, FLAG_CLAIM),
            (self.open, FLAG_OPEN),
            (self.screen, FLAG_SCREEN),
            (self.otp, FLAG_OTP),
            (self.upgrade, FLAG_UPGRADE),
            (self.pinned, FLAG_PINNED),
            (self.password, FLAG_PASSWORD),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .fold(0, |b, (_, flag)| b | flag)
    }

    /// How the controller of the keys pairs a unit that sent these flags,
    /// given the claim code the installer entered, if any. A `pinned` unit
    /// needs its code.
    pub fn pairing(self, code: Option<ClaimCode>) -> Pairing {
        match code {
            Some(code) if self.claim || self.pinned => Pairing::Claimed(code),
            None if self.pinned => Pairing::NeedsCode,
            None if self.claim && !self.open => Pairing::NeedsCode,
            _ => Pairing::Unclaimed,
        }
    }
}

/// How a unit derives its login verifier from its password:
/// PBKDF2-HMAC-SHA256 over the password's UTF-8 with this salt and iteration
/// count, 32 bytes long. That verifier is what a password run
/// ([`Remote::auth_build_pake_password`](crate::Remote::auth_build_pake_password))
/// takes, and as secret as the password.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PasswordSalt {
    salt: [u8; 16],
    iterations: u32,
}

impl PasswordSalt {
    /// The fewest iterations taken.
    pub const ITERATIONS_MIN: u32 = 4096;
    /// The most iterations taken: a unit cannot make its controller spend
    /// more.
    pub const ITERATIONS_MAX: u32 = 65536;

    /// `None` for an iteration count outside
    /// [`ITERATIONS_MIN`](Self::ITERATIONS_MIN)..=[`ITERATIONS_MAX`](Self::ITERATIONS_MAX).
    pub fn new(salt: [u8; 16], iterations: u32) -> Option<Self> {
        (Self::ITERATIONS_MIN..=Self::ITERATIONS_MAX)
            .contains(&iterations)
            .then_some(Self { salt, iterations })
    }

    /// The salt.
    pub const fn salt(&self) -> &[u8; 16] {
        &self.salt
    }

    /// The iteration count.
    pub const fn iterations(&self) -> u32 {
        self.iterations
    }
}

/// How the controller of the keys pairs one unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    /// Under the claimed pair key with this code. A wrong code shows only as
    /// a KEY that is never acked.
    Claimed(ClaimCode),
    /// Under the unclaimed pair key: the unit's no-code window is open, or
    /// its firmware predates claim codes. Only its fingerprint vouches for
    /// its public key.
    Unclaimed,
    /// Not yet: the unit requires its claim code, or with
    /// [`PairFlags::otp`] a pairing code, and none was entered. A
    /// [`PairFlags::pinned`] unit always does. No KEY goes out.
    NeedsCode,
}

impl Pairing {
    /// The code the pair key takes: `Some` for [`Pairing::Claimed`] only.
    pub fn code(&self) -> Option<&ClaimCode> {
        match self {
            Self::Claimed(code) => Some(code),
            Self::Unclaimed | Self::NeedsCode => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: [u8; 10] = [0x90, 0xe4, 0xf5, 0x9c, 0x54, 0x00, 0xd1, 0x4b, 0x5a, 0xe3];

    #[test]
    fn a_code_prints_as_four_groups_of_base32() {
        assert_eq!(
            ClaimCode::from_bytes(CODE).to_string(),
            "J3JF-B72M-038M-PPQ3"
        );
        assert_eq!(
            ClaimCode::from_bytes([0xFF; 10]).to_string(),
            "ZZZZ-ZZZZ-ZZZZ-ZZZZ"
        );
    }

    #[test]
    fn a_typed_code_ignores_case_spaces_and_dashes() {
        let parsed: ClaimCode = " j3jf b72m 038m ppq3 ".parse().expect("a code");
        assert_eq!(parsed.as_bytes(), &CODE);
        let parsed: ClaimCode = "oil0-OIL1-0000-0000".parse().expect("a code");
        assert_eq!(
            parsed.as_bytes(),
            &[0x00, 0x42, 0x00, 0x04, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn a_code_of_another_length_or_symbol_is_refused() {
        for text in [
            "J3JF-B72M-038M-PPQ",
            "J3JF-B72M-038M-PPQ33",
            "J3JF-B72M-038M-PPQU",
            "J3JF-B72M-038M-PPQ_",
            "",
        ] {
            assert_eq!(text.parse::<ClaimCode>(), Err(InvalidClaimCode), "{text}");
        }
    }

    #[test]
    fn flags_round_trip_bit_by_bit() {
        for b in 0..64u8 {
            assert_eq!(PairFlags::from_wire(b).to_wire(), b);
        }
        let f = PairFlags::from_wire(FLAG_OPEN);
        assert!(f.open && !f.claim && !f.screen && !f.otp);
        let f = PairFlags::from_wire(FLAG_OTP);
        assert!(f.otp && !f.claim && !f.open && !f.screen && !f.upgrade);
        let f = PairFlags::from_wire(FLAG_UPGRADE);
        assert!(f.upgrade && !f.claim && !f.open && !f.screen && !f.otp);
    }

    #[test]
    fn a_pairing_code_is_six_digits() {
        let code: PairingCode = " 042-917 ".parse().expect("a code");
        assert_eq!(code.as_ascii(), b"042917");
        assert_eq!(code.to_string(), "042917");
        assert_eq!(format!("{code:?}"), "PairingCode(..)");
        for text in ["04291", "0429170", "04291a", "", "０42917"] {
            assert_eq!(
                text.parse::<PairingCode>(),
                Err(InvalidPairingCode),
                "{text}"
            );
        }
    }

    #[test]
    fn a_unit_that_requires_its_code_is_not_paired_without_it() {
        let code = ClaimCode::from_bytes(CODE);
        let claim = PairFlags::from_wire(FLAG_CLAIM);
        let open = PairFlags::from_wire(FLAG_CLAIM | FLAG_OPEN);
        let old = PairFlags::default();
        assert_eq!(claim.pairing(None), Pairing::NeedsCode);
        assert_eq!(claim.pairing(Some(code)), Pairing::Claimed(code));
        assert_eq!(open.pairing(None), Pairing::Unclaimed);
        assert_eq!(open.pairing(Some(code)), Pairing::Claimed(code));
        assert_eq!(old.pairing(None), Pairing::Unclaimed);
        assert_eq!(old.pairing(Some(code)), Pairing::Unclaimed);
    }

    #[test]
    fn a_pairing_code_as_a_number() {
        for (n, text) in [(0, "000000"), (42, "000042"), (999_999, "999999")] {
            let code = PairingCode::from_number(n).expect("in range");
            assert_eq!(code.to_string(), text);
            assert_eq!(code.number(), n);
            assert_eq!(text.parse::<PairingCode>(), Ok(code));
        }
        assert_eq!(PairingCode::from_number(1_000_000), None);
        let drawn: std::collections::HashSet<_> =
            (0..64).map(|_| PairingCode::random().number()).collect();
        assert!(drawn.iter().all(|n| *n <= 999_999));
        assert!(drawn.len() > 60, "{drawn:?}");
    }

    #[test]
    fn a_pinned_unit_is_paired_only_with_its_code() {
        let code = ClaimCode::from_bytes(CODE);
        for b in [FLAG_PINNED, 0x3F] {
            let pinned = PairFlags::from_wire(b);
            assert_eq!(pinned.pairing(None), Pairing::NeedsCode, "{b:#x}");
            assert_eq!(pinned.pairing(Some(code)), Pairing::Claimed(code), "{b:#x}");
        }
    }
}
