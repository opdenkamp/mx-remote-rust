// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The driver proxy's cryptography: the pairing key, the join proofs, the
//! session keys and the sealing of `DATA`. Integers are big endian
//! throughout.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::wire::DeviceUid;

/// A symmetric key: the pairing key or a session key.
pub(crate) type Key = [u8; 32];

/// An X25519 key, secret or public.
pub(crate) type X25519 = [u8; 32];

/// A join nonce.
pub(crate) type JoinNonce = [u8; 16];

/// A proof: an HMAC-SHA256.
pub(crate) type Proof = [u8; 32];

/// The tag sealing a `DATA` frame.
pub(crate) const TAG_LEN: usize = 16;

fn hmac(key: &Key, parts: &[&[u8]]) -> Proof {
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// The public key of the X25519 secret `secret`.
pub(crate) fn public_key(secret: &X25519) -> X25519 {
    PublicKey::from(&StaticSecret::from(*secret)).to_bytes()
}

/// The pairing key `Kp` of the driver `driver` holding `secret`, whose
/// public key is `pd`, with the controller `controller` whose public key is
/// `pc`: HKDF-SHA256 of their X25519 shared secret, salted with `Pd ‖ Pc`,
/// for `"mxr-proxy-pair" ‖ Ud ‖ Uc`. `None` for an all-zero shared secret,
/// which a low-order `pc` forces whatever `secret` is.
pub(crate) fn pairing_key(
    secret: &X25519,
    pc: &X25519,
    driver: DeviceUid,
    controller: DeviceUid,
) -> Option<Key> {
    let shared = StaticSecret::from(*secret).diffie_hellman(&PublicKey::from(*pc));
    if shared.as_bytes().iter().all(|&b| b == 0) {
        return None;
    }
    let pd = public_key(secret);
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(&pd);
    salt[32..].copy_from_slice(pc);
    let mut info = Vec::with_capacity(14 + 32);
    info.extend_from_slice(b"mxr-proxy-pair");
    info.extend_from_slice(driver.as_bytes());
    info.extend_from_slice(controller.as_bytes());
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&salt), shared.as_bytes())
        .expand(&info, &mut out)
        .expect("32 bytes is within what HKDF-SHA256 gives");
    Some(out)
}

/// The controller's proof, in an approving `PAIR_STATUS`, that it derived
/// the same pairing key: `HMAC-SHA256(Kp, "paired" ‖ Ud ‖ Uc)`.
pub(crate) fn paired_proof(key: &Key, driver: DeviceUid, controller: DeviceUid) -> Proof {
    hmac(key, &[b"paired", driver.as_bytes(), controller.as_bytes()])
}

/// A public key's fingerprint: the first 8 bytes of its SHA-256, as four
/// groups of four lowercase hex digits.
pub(crate) fn fingerprint(key: &X25519) -> String {
    let digest = Sha256::digest(key);
    let hex: Vec<String> = digest[..8]
        .chunks(2)
        .map(|pair| format!("{:02x}{:02x}", pair[0], pair[1]))
        .collect();
    hex.join(" ")
}

/// The driver's proof that it holds the pairing key:
/// `HMAC-SHA256(Kp, "drv" ‖ Nd ‖ Nc ‖ Ud ‖ Uc)`.
pub(crate) fn driver_proof(
    key: &Key,
    nd: &JoinNonce,
    nc: &JoinNonce,
    driver: DeviceUid,
    controller: DeviceUid,
) -> Proof {
    hmac(
        key,
        &[b"drv", nd, nc, driver.as_bytes(), controller.as_bytes()],
    )
}

/// The controller's proof that it holds the pairing key, binding the lease it
/// grants: `HMAC-SHA256(Kp, "ctl" ‖ Nd ‖ Nc ‖ Ud ‖ Uc ‖ lease)`.
pub(crate) fn controller_proof(
    key: &Key,
    nd: &JoinNonce,
    nc: &JoinNonce,
    driver: DeviceUid,
    controller: DeviceUid,
    lease: u16,
) -> Proof {
    hmac(
        key,
        &[
            b"ctl",
            nd,
            nc,
            driver.as_bytes(),
            controller.as_bytes(),
            &lease.to_be_bytes(),
        ],
    )
}

/// Compares two proofs in time independent of where they differ.
pub(crate) fn proofs_match(a: &Proof, b: &Proof) -> bool {
    a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// One direction's session key: HKDF-SHA256 of the pairing key, salted with
/// `Nd ‖ Nc`, for `"mxr-proxy" ‖ Ud ‖ Uc ‖ direction`.
pub(crate) fn session_key(
    key: &Key,
    nd: &JoinNonce,
    nc: &JoinNonce,
    driver: DeviceUid,
    controller: DeviceUid,
    direction: &[u8; 3],
) -> Key {
    let mut salt = [0u8; 32];
    salt[..16].copy_from_slice(nd);
    salt[16..].copy_from_slice(nc);
    let mut info = Vec::with_capacity(9 + 32 + 3);
    info.extend_from_slice(b"mxr-proxy");
    info.extend_from_slice(driver.as_bytes());
    info.extend_from_slice(controller.as_bytes());
    info.extend_from_slice(direction);
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&salt), key)
        .expand(&info, &mut out)
        .expect("32 bytes is within what HKDF-SHA256 gives");
    out
}

fn nonce(counter: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    n
}

/// Seals `inner` under `key` at `counter`, authenticating `aad` with it:
/// the ciphertext followed by its tag.
pub(crate) fn seal(key: &Key, counter: u64, aad: &[u8], inner: &[u8]) -> Vec<u8> {
    ChaCha20Poly1305::new(key.into())
        .encrypt(
            Nonce::from_slice(&nonce(counter)),
            Payload { msg: inner, aad },
        )
        .expect("ChaCha20-Poly1305 seals any frame a datagram holds")
}

/// Opens what [`seal`] made, `None` when it fails its check.
pub(crate) fn open(key: &Key, counter: u64, aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    ChaCha20Poly1305::new(key.into())
        .decrypt(
            Nonce::from_slice(&nonce(counter)),
            Payload { msg: sealed, aad },
        )
        .ok()
}

/// The counters of one direction a receiver has taken: each once, and none
/// older than the 64 below the highest.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Replay {
    highest: u64,
    /// Bit `i` stands for `highest - i`.
    seen: u64,
}

impl Replay {
    const WINDOW: u64 = 64;

    /// Whether `counter` may be taken: never zero, not taken before, and
    /// within the window.
    pub(crate) fn fresh(&self, counter: u64) -> bool {
        if counter == 0 {
            return false;
        }
        if counter > self.highest {
            return true;
        }
        let behind = self.highest - counter;
        behind < Self::WINDOW && self.seen & (1 << behind) == 0
    }

    /// Records `counter` as taken. Call only for one [`Self::fresh`] passed
    /// and whose frame opened.
    pub(crate) fn take(&mut self, counter: u64) {
        if counter > self.highest {
            let ahead = counter - self.highest;
            self.seen = if ahead >= Self::WINDOW {
                0
            } else {
                self.seen << ahead
            };
            self.seen |= 1;
            self.highest = counter;
        } else {
            self.seen |= 1 << (self.highest - counter);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Decodes a hex fixture.
    pub(crate) fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
            .collect()
    }

    fn array<const N: usize>(s: &str) -> [u8; N] {
        hex(s).try_into().expect("fixture length")
    }

    // The driver proxy contract's test vectors.
    pub(crate) const SD: &str = "606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f";
    pub(crate) const PC: &str = "79a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51a";
    pub(crate) const ND: &str = "101112131415161718191a1b1c1d1e1f";
    pub(crate) const NC: &str = "202122232425262728292a2b2c2d2e2f";
    pub(crate) const UD: DeviceUid = DeviceUid::from_array([0xD0; 16]);
    pub(crate) const UC: DeviceUid = DeviceUid::from_array([0xC0; 16]);
    const PD: &str = "675dd574ed7789310b3d2e7681f3790b466c773b1521fecf36577958371ea52f";
    const KP: &str = "afbb529a0d78ea1b3d4bf3225b64e121d190236d09c2b98a52decbb6ee88cee2";

    pub(crate) fn secret() -> X25519 {
        array(SD)
    }
    pub(crate) fn pc() -> X25519 {
        array(PC)
    }
    pub(crate) fn key() -> Key {
        array(KP)
    }
    pub(crate) fn nd() -> JoinNonce {
        array(ND)
    }
    pub(crate) fn nc() -> JoinNonce {
        array(NC)
    }

    #[test]
    fn the_contracts_pairing_key_holds() {
        assert_eq!(public_key(&secret()).to_vec(), hex(PD));
        assert_eq!(pairing_key(&secret(), &pc(), UD, UC), Some(key()));
        assert_eq!(
            paired_proof(&key(), UD, UC).to_vec(),
            hex("c276527dbfc9b4a6056d0fee05861570ee813946b50bc1826ab97c9e47ea0292")
        );
    }

    /// A low-order controller key gives every driver the all-zero shared
    /// secret, so it makes no pairing key.
    #[test]
    fn an_all_zero_shared_secret_makes_no_key() {
        for low in [[0u8; 32], {
            let mut one = [0u8; 32];
            one[0] = 1;
            one
        }] {
            assert_eq!(pairing_key(&secret(), &low, UD, UC), None);
        }
    }

    #[test]
    fn fingerprints_are_four_groups_of_four() {
        assert_eq!(fingerprint(&array(PD)), "1678 6d4e 5ef7 4411");
        assert_eq!(fingerprint(&pc()), "67ca 2ffd 6fe9 efab");
    }

    #[test]
    fn the_contracts_proofs_hold() {
        assert_eq!(
            driver_proof(&key(), &nd(), &nc(), UD, UC).to_vec(),
            hex("c741ea4219e28b61acf6d769170f85e4bbb917cc6037e4b143cacfdb79498964")
        );
        assert_eq!(
            controller_proof(&key(), &nd(), &nc(), UD, UC, 60).to_vec(),
            hex("5cc199dda79a3c1fe4f4035d99fb0750a80af5ff0c23b0700e562c1838d62c96")
        );
    }

    #[test]
    fn the_contracts_session_keys_hold() {
        assert_eq!(
            session_key(&key(), &nd(), &nc(), UD, UC, b"d2c").to_vec(),
            hex("63f953402ea21b8672af5c4979328b5e5e93cf596bc0fbbe2275282224434cf7")
        );
        assert_eq!(
            session_key(&key(), &nd(), &nc(), UD, UC, b"c2d").to_vec(),
            hex("8f9a8e09b113905f56692a629e4843af82274f9eb7c1a42e25d632d9521d31e3")
        );
    }

    #[test]
    fn proofs_match_only_when_equal() {
        let a = [7u8; 32];
        let mut b = a;
        assert!(proofs_match(&a, &b));
        b[31] ^= 1;
        assert!(!proofs_match(&a, &b));
        b = a;
        b[0] ^= 0x80;
        assert!(!proofs_match(&a, &b));
    }

    /// Each counter is taken once, in any order within the window, and none
    /// older than it.
    #[test]
    fn a_counter_is_taken_once_within_the_window() {
        let mut r = Replay::default();
        assert!(!r.fresh(0), "zero is no counter");
        for c in [1, 3, 2] {
            assert!(r.fresh(c), "{c}");
            r.take(c);
            assert!(!r.fresh(c), "{c} again");
        }
        r.take(100);
        assert!(r.fresh(37), "63 behind is in the window");
        assert!(!r.fresh(36), "64 behind is out of it");
        r.take(37);
        assert!(!r.fresh(37));
        assert!(r.fresh(99));
        r.take(300);
        assert!(
            !r.fresh(100),
            "a jump past the window forgets nothing it should"
        );
        assert!(r.fresh(299));
    }
}
