// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Frame authentication (the `auth` feature).
//!
//! A mesh whose controller holds the keys signs every frame with a key all its
//! members share, and hands that key out under a pair key it agreed with each
//! member alone. This module is the wire side of that: the cryptography, the
//! signed frame, and the payloads of opcode 0x5A.

pub(crate) mod claim;
pub(crate) mod cpace;
pub(crate) mod crypto;
pub(crate) mod engine;
pub(crate) mod frame;
pub(crate) mod login;
pub(crate) mod msg;
pub(crate) mod replay;
pub(crate) mod store;

pub use crate::preview_cipher::{PreviewCipher, PreviewStreamKey, StreamKey};
pub use claim::{
    ClaimCode, InvalidClaimCode, InvalidPairingCode, PairFlags, PairKey, Pairing, PairingCode,
    PasswordSalt,
};
pub(crate) use engine::JoinFrom;
pub use engine::{AuthEvent, CarryFrame, KeysLost, MoveGrant};
pub use login::MeshLogin;

/// The key id an epoch's mesh key gives: what a signed frame's trailer
/// names it by, and what [`AuthEvent::StaleEpoch`] reports.
pub fn auth_key_id(mesh_key: &[u8; 32]) -> u32 {
    crypto::EpochKeys::derive(mesh_key).key_id
}

/// The engine, shared by the receive path and the transmit path.
pub(crate) type Shared = std::sync::Arc<std::sync::Mutex<engine::Engine>>;

/// Locks the engine. A panic while it was held leaves nothing half-written
/// that a later frame could trip over: every change it makes is one
/// assignment of a record, so the lock is taken as it stands.
pub(crate) fn lock(auth: &Shared) -> std::sync::MutexGuard<'_, engine::Engine> {
    auth.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
pub use store::{AuthMode, AuthStore, FileAuthStore};

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
pub(crate) mod vectors;
