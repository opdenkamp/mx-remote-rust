// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The cryptography of frame authentication: key derivation, the frame tag,
//! the sealing stream, the pair key and the key-management AEAD.
//!
//! Every function here is pure: bytes in, bytes out. Labels are ASCII with no
//! terminator.

use chacha20::cipher::{KeyIvInit, StreamCipher};
use chacha20::XChaCha20;
use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use super::claim::{ClaimCode, CLAIM_CODE_LEN};
use super::cpace::Isk;
use super::msg::PakeTag;
use crate::wire::DeviceUid;

/// A 32-byte symmetric key: a mesh key, a key derived from one, or a pair key.
pub(crate) type Key = [u8; 32];

/// An X25519 public key.
pub(crate) type Public = [u8; 32];

/// The nonce of a key-management frame, and of the sealing stream.
pub(crate) type Nonce24 = [u8; 24];

/// Width of the tag that ends a signed frame's trailer.
pub(crate) const FRAME_TAG_LEN: usize = 16;

/// Width of the Poly1305 mac that ends a key-management frame.
pub(crate) const AEAD_MAC_LEN: usize = 16;

const LABEL_MAC: &[u8] = b"P8 mx_remote mac";
const LABEL_SEAL: &[u8] = b"P8 mx_remote seal";
const LABEL_KEY_ID: &[u8] = b"P8 mx_remote key id";
const LABEL_PAIR: &[u8] = b"P8 mx_remote pair";
const LABEL_CLAIM: &[u8] = b"P8 mx_remote claim";
const LABEL_CLAIM_CODE: &[u8] = b"P8 mx_remote claim code";
const LABEL_PAKE: &[u8] = b"P8 mx_remote pake";
const LABEL_PAKE_CONFIRM: &[u8] = b"P8 mx_remote pake confirm";
const LABEL_MOVE_GRANT: &[u8] = b"P8 mx_remote move grant";
const LABEL_CONTENT_KEY: &[u8] = b"P8 content key";
const LABEL_CONTENT_KEY_ID: &[u8] = b"P8 content key id";
const LABEL_LOGIN: &[u8] = b"P8 mx_remote login";
const LABEL_LOGIN_CONTROLLER: &[u8] = b"P8 ctrl";
const LABEL_LOGIN_UNIT: &[u8] = b"P8 unit";

/// The content key a mesh key gives, which keys every unit's stream keys:
/// the first 16 bytes of `HMAC(mesh key, "P8 content key")`.
pub(crate) fn content_key(mesh_key: &Key) -> [u8; 16] {
    let mut key = [0; 16];
    key.copy_from_slice(&hmac(mesh_key, &[LABEL_CONTENT_KEY])[..16]);
    key
}

/// The id a stream names its content key by: the first 8 bytes of
/// `HMAC(mesh key, "P8 content key id")`.
pub(crate) fn content_key_id(mesh_key: &Key) -> [u8; 8] {
    let mut id = [0; 8];
    id.copy_from_slice(&hmac(mesh_key, &[LABEL_CONTENT_KEY_ID])[..8]);
    id
}

/// The login key a pair key gives for a unit's HTTP API:
/// `HMAC(pair key, "P8 mx_remote login")`.
pub(crate) fn login_key(pair_key: &Key) -> Key {
    hmac(pair_key, &[LABEL_LOGIN])
}

/// A mesh login's proofs, `HMAC(login key, label ‖ nonce ‖ cnonce)`: the
/// controller's under `"P8 ctrl"` when `controller` is set, the unit's under
/// `"P8 unit"` otherwise.
pub(crate) fn login_proof(
    login: &Key,
    controller: bool,
    nonce: &[u8; 16],
    cnonce: &[u8; 16],
) -> [u8; 32] {
    let label = if controller {
        LABEL_LOGIN_CONTROLLER
    } else {
        LABEL_LOGIN_UNIT
    };
    hmac(login, &[label, nonce, cnonce])
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// Compares two byte strings in time independent of where they differ. Unequal
/// lengths compare unequal.
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// The keys one epoch's mesh key gives.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct EpochKeys {
    /// Keys the frame tag.
    pub(crate) mac: Key,
    /// Keys the sealing stream.
    pub(crate) seal: Key,
    /// Names the epoch in a trailer without revealing its key.
    pub(crate) key_id: u32,
}

impl core::fmt::Debug for EpochKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EpochKeys")
            .field("key_id", &format_args!("{:#010x}", self.key_id))
            .finish_non_exhaustive()
    }
}

impl EpochKeys {
    /// `mac = HMAC(mesh, "P8 mx_remote mac")`,
    /// `seal = HMAC(mesh, "P8 mx_remote seal")`,
    /// `key_id = u32le(HMAC(mac, "P8 mx_remote key id")[0..4])`.
    pub(crate) fn derive(mesh_key: &Key) -> Self {
        let mac = hmac(mesh_key, &[LABEL_MAC]);
        let seal = hmac(mesh_key, &[LABEL_SEAL]);
        let id = hmac(&mac, &[LABEL_KEY_ID]);
        Self {
            mac,
            seal,
            key_id: u32::from_le_bytes([id[0], id[1], id[2], id[3]]),
        }
    }

    /// The tag of a signed frame: the first 16 bytes of
    /// `HMAC(mac, header ‖ payload ‖ trailer[0..12])`, with the flags already
    /// in the header and a sealed payload as ciphertext.
    pub(crate) fn tag(&self, signed: &[u8]) -> [u8; FRAME_TAG_LEN] {
        let full = hmac(&self.mac, &[signed]);
        let mut tag = [0u8; FRAME_TAG_LEN];
        tag.copy_from_slice(&full[..FRAME_TAG_LEN]);
        tag
    }

    /// Seals or unseals a payload in place: XChaCha20 under the seal key from
    /// block 0, with nonce `sender uid ‖ u32le(session) ‖ u32le(counter)`.
    /// The stream is its own inverse.
    pub(crate) fn seal(&self, sender: DeviceUid, session: u32, counter: u32, payload: &mut [u8]) {
        let nonce = seal_nonce(sender, session, counter);
        XChaCha20::new(&self.seal.into(), &nonce.into()).apply_keystream(payload);
    }
}

fn seal_nonce(sender: DeviceUid, session: u32, counter: u32) -> Nonce24 {
    let mut n = [0u8; 24];
    n[..16].copy_from_slice(sender.as_bytes());
    n[16..20].copy_from_slice(&session.to_le_bytes());
    n[20..].copy_from_slice(&counter.to_le_bytes());
    n
}

/// A unit's X25519 key pair.
#[derive(Clone)]
pub(crate) struct KeyPair {
    secret: StaticSecret,
    public: Public,
}

impl core::fmt::Debug for KeyPair {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeyPair")
            .field("fingerprint", &fingerprint(&self.public))
            .finish_non_exhaustive()
    }
}

impl KeyPair {
    /// The key pair whose secret is `secret`.
    pub(crate) fn from_secret(secret: [u8; 32]) -> Self {
        let secret = StaticSecret::from(secret);
        let public = PublicKey::from(&secret).to_bytes();
        Self { secret, public }
    }

    pub(crate) fn public(&self) -> &Public {
        &self.public
    }

    /// The X25519 shared secret with `peer`, or `None` when it is all zero: a
    /// low-order peer key, which refuses the pairing.
    fn shared(&self, peer: &Public) -> Option<[u8; 32]> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(*peer));
        shared.was_contributory().then(|| shared.to_bytes())
    }

    /// This unit's claim code: the first 10 bytes of
    /// `HMAC(secret, "P8 mx_remote claim code")`, keyed with the secret as
    /// stored, unclamped.
    pub(crate) fn claim_code(&self) -> ClaimCode {
        let full = hmac(self.secret.as_bytes(), &[LABEL_CLAIM_CODE]);
        let mut code = [0u8; CLAIM_CODE_LEN];
        code.copy_from_slice(&full[..CLAIM_CODE_LEN]);
        ClaimCode::from_bytes(code)
    }

    /// The pair key between a controller and one member, claimed when `code`
    /// is the member's claim code:
    ///
    /// ```text
    /// unclaimed = HMAC(X25519, "P8 mx_remote pair"  ‖ controller uid ‖ member uid
    ///                          ‖ controller public ‖ member public)
    /// claimed   = HMAC(X25519, "P8 mx_remote claim" ‖ controller uid ‖ member uid
    ///                          ‖ controller public ‖ member public ‖ code)
    /// ```
    ///
    /// The message order is the same on both sides; `self` is whichever side
    /// is computing.
    pub(crate) fn pair_key(
        &self,
        controller: DeviceUid,
        controller_public: &Public,
        member: DeviceUid,
        member_public: &Public,
        code: Option<&ClaimCode>,
    ) -> Option<Key> {
        let pair = PairParts {
            controller,
            controller_public,
            member,
            member_public,
        };
        let shared = self.shared(pair.peer_of(&self.public))?;
        Some(match code {
            Some(code) => pair.claimed(&shared, code),
            None => pair.unclaimed(&shared),
        })
    }

    /// The pair key a CPace run agreed with `peer`:
    /// `HMAC(X25519, "P8 mx_remote pake" ‖ ISK)`. The ISK binds both uids,
    /// both public keys and the unit's flags; the X25519 proves both secret
    /// keys. `None` for a low-order peer key.
    pub(crate) fn pake_pair_key(&self, peer: &Public, isk: &Isk) -> Option<Key> {
        let shared = self.shared(peer)?;
        Some(hmac(&shared, &[LABEL_PAKE, isk]))
    }

    /// Whether `peer` is a public key this unit can pair with.
    pub(crate) fn pairs_with(&self, peer: &Public) -> bool {
        self.shared(peer).is_some()
    }

    /// The member side's claimed and unclaimed pair keys with `controller`,
    /// from one X25519: the claimed key under this unit's own claim code.
    pub(crate) fn member_pair_keys(
        &self,
        controller: DeviceUid,
        controller_public: &Public,
        member: DeviceUid,
    ) -> Option<(Key, Key)> {
        let pair = PairParts {
            controller,
            controller_public,
            member,
            member_public: &self.public,
        };
        let shared = self.shared(controller_public)?;
        Some((
            pair.claimed(&shared, &self.claim_code()),
            pair.unclaimed(&shared),
        ))
    }
}

/// What both pair keys bind.
struct PairParts<'a> {
    controller: DeviceUid,
    controller_public: &'a Public,
    member: DeviceUid,
    member_public: &'a Public,
}

impl PairParts<'_> {
    fn peer_of(&self, own: &Public) -> &Public {
        if ct_eq(own, self.controller_public) {
            self.member_public
        } else {
            self.controller_public
        }
    }

    fn unclaimed(&self, shared: &[u8; 32]) -> Key {
        hmac(
            shared,
            &[
                LABEL_PAIR,
                self.controller.as_bytes(),
                self.member.as_bytes(),
                self.controller_public,
                self.member_public,
            ],
        )
    }

    fn claimed(&self, shared: &[u8; 32], code: &ClaimCode) -> Key {
        hmac(
            shared,
            &[
                LABEL_CLAIM,
                self.controller.as_bytes(),
                self.member.as_bytes(),
                self.controller_public,
                self.member_public,
                code.as_bytes(),
            ],
        )
    }
}

/// The tag a unit proves its CPace run with:
/// `HMAC(ISK, "P8 mx_remote pake confirm")[0..16]`.
pub(crate) fn pake_tag(isk: &Isk) -> PakeTag {
    let full = hmac(isk, &[LABEL_PAKE_CONFIRM]);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&full[..16]);
    tag
}

/// The key a move grant is locked under: its own, from the pair key of the
/// unit and the controller that grants the move.
pub(crate) fn grant_key(pair_key: &Key) -> Key {
    hmac(pair_key, &[LABEL_MOVE_GRANT])
}

/// A public key's fingerprint: the first 8 bytes of its SHA-256, as 16
/// lowercase hex digits.
pub(crate) fn fingerprint(public: &Public) -> String {
    use core::fmt::Write as _;
    Sha256::digest(public)
        .iter()
        .take(8)
        .fold(String::with_capacity(16), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// Locks `text` in place under `key` with XChaCha20-Poly1305 (IETF), binding
/// `ad`, and returns the mac that follows the ciphertext.
pub(crate) fn lock(key: &Key, nonce: &Nonce24, ad: &[u8], text: &mut [u8]) -> [u8; AEAD_MAC_LEN] {
    XChaCha20Poly1305::new(key.into())
        .encrypt_in_place_detached(XNonce::from_slice(nonce), ad, text)
        .expect("XChaCha20-Poly1305 locks any frame a datagram holds")
        .into()
}

/// Unlocks `text` in place, or returns `false` and leaves it as it was when
/// the mac does not verify.
pub(crate) fn unlock(
    key: &Key,
    nonce: &Nonce24,
    ad: &[u8],
    text: &mut [u8],
    mac: &[u8; AEAD_MAC_LEN],
) -> bool {
    XChaCha20Poly1305::new(key.into())
        .decrypt_in_place_detached(XNonce::from_slice(nonce), ad, text, Tag::from_slice(mac))
        .is_ok()
}
