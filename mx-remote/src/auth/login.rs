// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Logging in to a paired unit's HTTP API with the pair key.

use super::crypto::{ct_eq, login_key, login_proof, Key};

/// What a controller needs to log in to a paired unit's HTTP API, without
/// the HTTP side holding the pair key.
///
/// The unit hands out a 16-byte `nonce` from `GET /account/challenge`; the
/// controller picks a random 16-byte `cnonce`, posts both with
/// [`proof`](Self::proof) to `POST /account/meshlogin`, and checks the
/// `server_proof` it gets back with [`verify`](Self::verify) before it
/// trusts the token.
#[derive(Clone)]
pub struct MeshLogin {
    login: Key,
}

impl MeshLogin {
    pub(crate) fn new(pair_key: &Key) -> Self {
        Self {
            login: login_key(pair_key),
        }
    }

    /// The controller's proof for `nonce` and `cnonce`.
    pub fn proof(&self, nonce: &[u8; 16], cnonce: &[u8; 16]) -> [u8; 32] {
        login_proof(&self.login, true, nonce, cnonce)
    }

    /// Whether `server_proof` is the unit's proof for `nonce` and `cnonce`,
    /// which only a unit holding the same pair key can give. Compared in
    /// constant time.
    pub fn verify(&self, nonce: &[u8; 16], cnonce: &[u8; 16], server_proof: &[u8; 32]) -> bool {
        ct_eq(
            &login_proof(&self.login, false, nonce, cnonce),
            server_proof,
        )
    }
}

impl core::fmt::Debug for MeshLogin {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MeshLogin(..)")
    }
}
