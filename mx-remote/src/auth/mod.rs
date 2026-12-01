// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Frame authentication (the `auth` feature).
//!
//! A mesh whose controller holds the keys signs every frame with a key all its
//! members share, and hands that key out under a pair key it agreed with each
//! member alone. This module is the wire side of that: the cryptography, the
//! signed frame, and the payloads of opcode 0x5A.

pub(crate) mod crypto;
pub(crate) mod frame;
pub(crate) mod msg;
pub(crate) mod replay;

#[cfg(test)]
mod vectors;
