// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! CPace, as draft-irtf-cfrg-cpace-21 specifies it for the suite
//! CPACE-X25519-SHA512, with the initiator-responder transcript.
//!
//! The Elligator 2 map runs on fiat-crypto's verified field arithmetic, in
//! time independent of its input: that input hashes the password.

use fiat_crypto::curve25519_64 as fiat;
use sha2::{Digest, Sha512};

const DSI: &[u8] = b"CPace255";
const DSI_ISK: &[u8] = b"CPace255_ISK";

/// The input block size of SHA-512.
const SHA512_BLOCK: usize = 128;

/// The intermediate session key.
pub(crate) type Isk = [u8; 64];

/// Appends `data` with its length in front, as LEB128.
fn prepend_len(out: &mut Vec<u8>, data: &[u8]) {
    let mut len = data.len();
    loop {
        let low = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(low);
            break;
        }
        out.push(low | 0x80);
    }
    out.extend_from_slice(data);
}

fn lv_cat(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        prepend_len(&mut out, part);
    }
    out
}

/// `lv_cat(DSI, PRS, zero padding, CI, sid)`, the padding filling the first
/// SHA-512 block after DSI and PRS.
fn generator_string(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8> {
    let mut len_prs = Vec::new();
    prepend_len(&mut len_prs, prs);
    let zpad = SHA512_BLOCK.saturating_sub(1 + len_prs.len() + DSI.len() + 1);
    lv_cat(&[DSI, prs, &vec![0u8; zpad], ci, sid])
}

/// The generator for one run: SHA-512 of the generator string, its first 32
/// bytes read as a u-coordinate, mapped onto Curve25519 by Elligator 2.
pub(crate) fn calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> [u8; 32] {
    let hash = Sha512::digest(generator_string(prs, ci, sid));
    let mut u = [0u8; 32];
    u.copy_from_slice(&hash[..32]);
    u[31] &= 0x7f;
    elligator2(&Fe::from_bytes(&u)).to_bytes()
}

/// `X25519(scalar, point)`: a share when `point` is the generator, K when it
/// is the other side's share.
pub(crate) fn scalar_mult(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    x25519_dalek::x25519(*scalar, *point)
}

/// K from this side's scalar and the other side's share, or `None` when it is
/// the neutral element: the share was a low-order point, and the run aborts.
pub(crate) fn secret_point(scalar: &[u8; 32], share: &[u8; 32]) -> Option<[u8; 32]> {
    let k = scalar_mult(scalar, share);
    let zero = k.iter().fold(0u8, |acc, b| acc | b) == 0;
    (!zero).then_some(k)
}

/// `ISK = SHA-512(lv_cat(DSI_ISK, sid, K) ‖ lv_cat(Ya, ADa) ‖ lv_cat(Yb, ADb))`.
pub(crate) fn isk(
    sid: &[u8],
    k: &[u8; 32],
    ya: &[u8; 32],
    ad_a: &[u8],
    yb: &[u8; 32],
    ad_b: &[u8],
) -> Isk {
    let mut h = Sha512::new();
    h.update(lv_cat(&[DSI_ISK, sid, k]));
    h.update(lv_cat(&[ya, ad_a]));
    h.update(lv_cat(&[yb, ad_b]));
    h.finalize().into()
}

/// A field element mod 2^255 - 19.
#[derive(Clone, Copy)]
struct Fe(fiat::fiat_25519_tight_field_element);

impl Fe {
    const ZERO: Self = Self(fiat::fiat_25519_tight_field_element([0; 5]));
    const ONE: Self = Self(fiat::fiat_25519_tight_field_element([1, 0, 0, 0, 0]));
    /// Curve25519's A.
    const J: Self = Self(fiat::fiat_25519_tight_field_element([486_662, 0, 0, 0, 0]));

    /// Reads 32 little-endian bytes whose top bit is clear.
    fn from_bytes(b: &[u8; 32]) -> Self {
        let mut out = Self::ZERO;
        fiat::fiat_25519_from_bytes(&mut out.0, b);
        out
    }

    /// The canonical 32 little-endian bytes.
    fn to_bytes(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        fiat::fiat_25519_to_bytes(&mut out, &self.0);
        out
    }

    fn loose(self) -> fiat::fiat_25519_loose_field_element {
        let mut out = fiat::fiat_25519_loose_field_element([0; 5]);
        fiat::fiat_25519_relax(&mut out, &self.0);
        out
    }

    fn carry(l: &fiat::fiat_25519_loose_field_element) -> Self {
        let mut out = Self::ZERO;
        fiat::fiat_25519_carry(&mut out.0, l);
        out
    }

    fn add(self, o: Self) -> Self {
        let mut l = fiat::fiat_25519_loose_field_element([0; 5]);
        fiat::fiat_25519_add(&mut l, &self.0, &o.0);
        Self::carry(&l)
    }

    fn neg(self) -> Self {
        let mut l = fiat::fiat_25519_loose_field_element([0; 5]);
        fiat::fiat_25519_opp(&mut l, &self.0);
        Self::carry(&l)
    }

    fn mul(self, o: Self) -> Self {
        let mut out = Self::ZERO;
        fiat::fiat_25519_carry_mul(&mut out.0, &self.loose(), &o.loose());
        out
    }

    fn square(self) -> Self {
        let mut out = Self::ZERO;
        fiat::fiat_25519_carry_square(&mut out.0, &self.loose());
        out
    }

    /// `self ^ exp`, `exp` little-endian. The branches follow the exponent,
    /// which is a public constant, never `self`.
    fn pow(self, exp: &[u8; 32]) -> Self {
        let mut acc = Self::ONE;
        for byte in exp.iter().rev() {
            for bit in (0..8).rev() {
                acc = acc.square();
                if byte >> bit & 1 == 1 {
                    acc = acc.mul(self);
                }
            }
        }
        acc
    }

    /// 1 when equal, else 0, in time independent of either.
    fn ct_eq(self, o: Self) -> u8 {
        let diff = self
            .to_bytes()
            .iter()
            .zip(o.to_bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        (((u16::from(diff)).wrapping_sub(1) >> 8) & 1) as u8
    }

    /// `if_one` when `choice` is 1, else `if_zero`.
    fn select(choice: u8, if_zero: Self, if_one: Self) -> Self {
        let mut out = Self::ZERO;
        fiat::fiat_25519_selectznz(&mut out.0 .0, choice, &if_zero.0 .0, &if_one.0 .0);
        out
    }
}

/// p - 2, little-endian: the exponent of inversion, which maps 0 to 0.
const P_MINUS_2: [u8; 32] = {
    let mut e = [0xff; 32];
    e[0] = 0xeb;
    e[31] = 0x7f;
    e
};

/// (p - 1) / 2, little-endian: the exponent of the Legendre symbol.
const HALF_P_MINUS_1: [u8; 32] = {
    let mut e = [0xff; 32];
    e[0] = 0xf6;
    e[31] = 0x3f;
    e
};

/// RFC 9380's map_to_curve_elligator2 for Curve25519 (Z = 2), keeping the
/// u-coordinate alone.
///
/// Two of the RFC's general cases cannot arise in this field, so the map
/// leaves them out:
/// - `1 + 2u² = 0` would need `u² = -1/2`, a non-square;
/// - `gx1 = x1 (x1² + J x1 + 1)` is never 0: `x1 = -J / (1 + 2u²)` is not,
///   and the quadratic has no root, as `J² - 4` is a non-square.
fn elligator2(u: &Fe) -> Fe {
    let tv1 = u.square();
    let tv1 = tv1.add(tv1);
    let x1 = tv1.add(Fe::ONE).pow(&P_MINUS_2);
    let x1 = Fe::J.neg().mul(x1);
    let gx1 = x1.add(Fe::J).mul(x1).add(Fe::ONE).mul(x1);
    let x2 = x1.neg().add(Fe::J.neg());
    let e2 = gx1.pow(&HALF_P_MINUS_1).ct_eq(Fe::ONE);
    Fe::select(e2, x2, x1)
}

#[cfg(test)]
mod tests {
    //! The draft's Appendix A and B.1 vectors.

    use super::*;

    fn hex<const N: usize>(s: &str) -> [u8; N] {
        let s: String = s.split_whitespace().collect();
        let mut out = [0u8; N];
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex");
        }
        assert_eq!(s.len(), 2 * N, "{s}");
        out
    }

    const PRS: &[u8] = b"Password";
    const CI: &[u8] = b"\x0bA_initiator\x0bB_responder";
    const SID: &str = "7e4b4791d6a8ef019b936c79fb7f2c57";
    const YA_SCALAR: &str = "21b4f4bd9e64ed355c3eb676a28ebedaf6d8f17bdc365995b319097153044080";
    const YB_SCALAR: &str = "848b0779ff415f0af4ea14df9dd1d3c29ac41d836c7808896c4eba19c51ac40a";

    #[test]
    fn lengths_prepend_as_leb128() {
        assert_eq!(
            lv_cat(&[b"1234", b"5", b"", b"678"]),
            hex::<12>("043132333401350003363738")
        );
        let long = vec![0u8; 300];
        assert_eq!(lv_cat(&[&long])[..2], [0xac, 0x02]);
    }

    #[test]
    fn the_generator_string_pads_the_first_block() {
        let sid = hex::<16>(SID);
        let s = generator_string(PRS, CI, &sid);
        assert_eq!(s.len(), 170);
        assert_eq!(
            s[..20],
            hex::<20>("0843506163653235350850617373776f72646d00")
        );
        assert_eq!(
            s[127..],
            hex::<43>(
                "00180b415f696e69746961746f720b425f726573706f6e646572107e4b4791d6a8ef019b936c79fb7f2c57"
            )
        );
    }

    #[test]
    fn the_generator_matches_b_1_1() {
        let sid = hex::<16>(SID);
        assert_eq!(
            calculate_generator(PRS, CI, &sid),
            hex::<32>("d04bf6d41f6a289632a2e929fa29bebd51092512a7829fdde7d314b62f05a73f")
        );
    }

    #[test]
    fn a_run_matches_b_1_2_to_b_1_5() {
        let sid = hex::<16>(SID);
        let g = calculate_generator(PRS, CI, &sid);
        let ya = scalar_mult(&hex(YA_SCALAR), &g);
        let yb = scalar_mult(&hex(YB_SCALAR), &g);
        assert_eq!(
            ya,
            hex::<32>("1d13c89278cdadd826f6d8d7f887701430f8380ddc17611cdd6dc989ce0c9f32")
        );
        assert_eq!(
            yb,
            hex::<32>("248cccf6d5cdc3646f0ad593f9e6cef4e69d4945f8372e623512ecea32185623")
        );
        let k = hex::<32>("5b067effbdc0b2a0e1d907b21ebb25cfedb96a852179a847c37e43ee71322c6b");
        assert_eq!(secret_point(&hex(YA_SCALAR), &yb), Some(k));
        assert_eq!(secret_point(&hex(YB_SCALAR), &ya), Some(k));
        assert_eq!(
            isk(&sid, &k, &ya, b"ADa", &yb, b"ADb"),
            hex::<64>(
                "6e19b875f7a561d6b3ca3dbb9ef42ac55de3e717881018204b8922b4d5e53bb2\
                 aa82c300bea7b65d2b671da71922ddf6472301b79bc270adfa8bf413285f2263"
            )
        );
    }

    #[test]
    fn low_order_shares_abort_and_others_match_b_1_10() {
        let s = hex::<32>("af46e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449aff");
        let aborts = [
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0100000000000000000000000000000000000000000000000000000000000000",
            "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
            "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
            "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
            "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
            "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
        ];
        for u in aborts {
            assert_eq!(secret_point(&s, &hex(u)), None, "{u}");
        }
        let results = [
            (
                "daffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                "d8e2c776bbacd510d09fd9278b7edcd25fc5ae9adfba3b6e040e8d3b71b21806",
            ),
            (
                "dbffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                "c85c655ebe8be44ba9c0ffde69f2fe10194458d137f09bbff725ce58803cdb38",
            ),
            (
                "d9ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                "db64dafa9b8fdd136914e61461935fe92aa372cb056314e1231bc4ec12417456",
            ),
            (
                "cdeb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b880",
                "e062dcd5376d58297be2618c7498f55baa07d7e03184e8aada20bca28888bf7a",
            ),
            (
                "4c9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f11d7",
                "993c6ad11c4c29da9a56f7691fd0ff8d732e49de6250b6c2e80003ff4629a175",
            ),
        ];
        for (u, q) in results {
            assert_eq!(secret_point(&s, &hex(u)), Some(hex(q)), "{u}");
        }
    }

    #[test]
    fn field_helpers_select_and_compare() {
        let two = Fe::ONE.add(Fe::ONE);
        assert_eq!(two.ct_eq(two), 1);
        assert_eq!(two.ct_eq(Fe::ONE), 0);
        assert_eq!(Fe::select(0, two, Fe::ONE).to_bytes(), two.to_bytes());
        assert_eq!(Fe::select(1, two, Fe::ONE).to_bytes(), Fe::ONE.to_bytes());
        assert_eq!(two.pow(&P_MINUS_2).mul(two).to_bytes(), Fe::ONE.to_bytes());
        assert_eq!(Fe::ZERO.pow(&P_MINUS_2).to_bytes(), Fe::ZERO.to_bytes());
    }

    /// The non-squares the map's left-out cases rest on.
    #[test]
    fn the_left_out_cases_cannot_arise() {
        let two = Fe::ONE.add(Fe::ONE);
        let minus_one = Fe::ONE.neg();
        let legendre = |a: Fe| a.pow(&HALF_P_MINUS_1).to_bytes();
        let non_square = minus_one.to_bytes();
        assert_eq!(legendre(minus_one.mul(two.pow(&P_MINUS_2))), non_square);
        let four = two.add(two);
        assert_eq!(legendre(Fe::J.square().add(four.neg())), non_square);
    }

    #[test]
    fn the_map_takes_both_branches() {
        // u = 0 gives x1 = -J, whose gx1 = -J ≠ 0: Curve25519's A is a
        // non-square, so the map takes x2 = 0.
        assert_eq!(elligator2(&Fe::ZERO).to_bytes(), [0u8; 32]);
        // u = 1 gives x1 = -J / 3, whose gx1 is a square.
        let x1 = Fe::J
            .neg()
            .mul(Fe::ONE.add(Fe::ONE).add(Fe::ONE).pow(&P_MINUS_2));
        assert_eq!(elligator2(&Fe::ONE).to_bytes(), x1.to_bytes());
    }
}
