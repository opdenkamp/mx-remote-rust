// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Decrypting a OneIP unit's live preview.
//!
//! A unit in a mesh sends its output's preview as RFC 2435 RTP/JPEG with the
//! JPEG scan in AES-128-CTR. The stream key is
//! `AES-CMAC(content key, 0xAB ‖ key generator ‖ key version as u32 BE)`, and
//! keystream block `n` of a packet is
//! `AES(stream key, IV ‖ (counter + n) as u64 BE)`, where the counter is the
//! one the packet's full IV counter header extension carries. Every packet
//! decrypts on its own.

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
#[cfg(feature = "auth")]
use cmac::{Cmac, Mac};

#[cfg(feature = "auth")]
use crate::auth::crypto::{content_key, content_key_id, Key};
use crate::types::V2ipPrivacyStream;

/// The byte a stream key's CMAC input opens with.
#[cfg(feature = "auth")]
const STREAM_KEY_TAG: u8 = 0xAB;

/// Width of the RTP fixed header.
const RTP_HEADER_LEN: usize = 12;

/// The profile of an RFC 8285 one-byte header extension.
const ONE_BYTE_PROFILE: u16 = 0xBEDE;

/// The data length of the full IV counter element, whose last 8 bytes are
/// the counter.
const FULL_COUNTER_LEN: usize = 15;

/// Width of the RFC 2435 JPEG header, which goes in the clear.
const JPEG_HEADER_LEN: usize = 8;

/// The key of every stream a source sends under one key generator and version:
/// `AES-CMAC(content key, 0xAB ‖ key generator ‖ key version BE)`.
#[cfg(feature = "auth")]
fn stream_key(content_key: &[u8; 16], key_generator: &[u8; 16], key_version: u32) -> [u8; 16] {
    let mut mac =
        <Cmac<Aes128> as Mac>::new_from_slice(content_key).expect("AES-128 takes a 16-byte key");
    mac.update(&[STREAM_KEY_TAG]);
    mac.update(key_generator);
    mac.update(&key_version.to_be_bytes());
    mac.finalize().into_bytes().into()
}

/// The AES-128 key of a OneIP stream, and the id of the mesh key it comes
/// from. [`Debug`] leaves the key out.
///
/// It is derived from the mesh key, a key generator and a key version, so a
/// unit's streams share it wherever its report gives them the same three.
/// Only their IVs keep such streams apart.
#[cfg(feature = "auth")]
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StreamKey {
    /// Names the mesh key, as
    /// [`V2ipPrivacyStream::key_id`] reports it.
    pub key_id: [u8; 8],
    /// The key.
    pub key: [u8; 16],
}

#[cfg(feature = "auth")]
impl StreamKey {
    pub(crate) fn derive(mesh_key: &Key, key_generator: &[u8; 16], key_version: u32) -> Self {
        Self {
            key_id: content_key_id(mesh_key),
            key: stream_key(&content_key(mesh_key), key_generator, key_version),
        }
    }
}

#[cfg(feature = "auth")]
impl core::fmt::Debug for StreamKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StreamKey")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

/// A OneIP unit's preview stream key, with the report it was derived from.
///
/// What a controller hands a driver behind its proxy, which decrypts the
/// preview with it and never holds the mesh's content key. Where the unit
/// reports its video and audio with the preview's key generator and version,
/// it decrypts those too; a unit that gives the preview a generator of its
/// own keeps them apart. The key changes when the report does. [`Debug`]
/// leaves the key out.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PreviewStreamKey {
    /// The unit's report of its preview stream.
    pub stream: V2ipPrivacyStream,
    /// `AES-CMAC(content key, 0xAB ‖ key generator ‖ key version BE)`.
    pub key: [u8; 16],
}

impl PreviewStreamKey {
    #[cfg(feature = "auth")]
    pub(crate) fn derive(content_key: &[u8; 16], stream: &V2ipPrivacyStream) -> Self {
        Self {
            stream: *stream,
            key: stream_key(content_key, &stream.key_generator, stream.key_version),
        }
    }
}

impl core::fmt::Debug for PreviewStreamKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreviewStreamKey")
            .field("stream", &self.stream)
            .finish_non_exhaustive()
    }
}

/// Decrypts one OneIP unit's live preview, holding only that stream's key.
///
/// The key changes when the unit restarts or the mesh rekeys, and the unit's
/// privacy report says so: build a new one when
/// [`Event::V2ipPrivacyChanged`](crate::Event::V2ipPrivacyChanged) arrives
/// for the unit.
#[derive(Clone)]
pub struct PreviewCipher {
    cipher: Aes128,
    iv: [u8; 8],
    full_id: u8,
}

impl PreviewCipher {
    #[cfg(all(test, feature = "auth"))]
    pub(crate) fn new(content_key: &[u8; 16], stream: &V2ipPrivacyStream) -> Self {
        Self::from_stream_key(&PreviewStreamKey::derive(content_key, stream))
    }

    /// The cipher for the stream `key` names, under its key.
    pub fn from_stream_key(key: &PreviewStreamKey) -> Self {
        Self::from_parts(&key.key, key.stream.iv, key.stream.full_id)
    }

    /// The cipher under the stream key `key`, for the IV and full IV counter
    /// extension id the stream was reported with.
    #[cfg_attr(not(feature = "proxy"), allow(dead_code))]
    pub(crate) fn from_parts(key: &[u8; 16], iv: [u8; 8], full_id: u8) -> Self {
        Self {
            cipher: Aes128::new(&(*key).into()),
            iv,
            full_id,
        }
    }

    /// The RTP header extension id that carries the full IV counter.
    pub fn full_id(&self) -> u8 {
        self.full_id
    }

    /// Decrypts `data`, a packet's encrypted bytes, in place, from keystream
    /// block 0 at `counter`.
    pub fn decrypt(&self, counter: u64, data: &mut [u8]) {
        for (n, chunk) in data.chunks_mut(16).enumerate() {
            let mut block = [0u8; 16];
            block[..8].copy_from_slice(&self.iv);
            block[8..].copy_from_slice(&counter.wrapping_add(n as u64).to_be_bytes());
            let mut block = block.into();
            self.cipher.encrypt_block(&mut block);
            for (byte, key) in chunk.iter_mut().zip(block.iter()) {
                *byte ^= key;
            }
        }
    }

    /// Decrypts a whole RTP packet's JPEG scan in place: every payload byte
    /// after the 8-byte JPEG header, less any RTP padding. The RTP header,
    /// its extension and the JPEG header are left as they are.
    ///
    /// `false`, with nothing changed, for a packet that is not RTP version 2,
    /// is cut short, or carries no full IV counter under
    /// [`full_id`](Self::full_id) in a one-byte header extension.
    pub fn decrypt_packet(&self, packet: &mut [u8]) -> bool {
        let Some((counter, scan)) = self.scan_of(packet) else {
            return false;
        };
        self.decrypt(counter, &mut packet[scan]);
        true
    }

    /// The counter a packet carries and the range of its encrypted bytes.
    fn scan_of(&self, p: &[u8]) -> Option<(u64, core::ops::Range<usize>)> {
        let first = *p.first()?;
        if first >> 6 != 2 || first & 0x10 == 0 {
            return None;
        }
        let csrc = usize::from(first & 0x0F);
        let ext = RTP_HEADER_LEN + 4 * csrc;
        let profile = u16::from_be_bytes([*p.get(ext)?, *p.get(ext + 1)?]);
        let words = usize::from(u16::from_be_bytes([*p.get(ext + 2)?, *p.get(ext + 3)?]));
        let data = ext + 4..ext + 4 + 4 * words;
        let elements = p.get(data.clone())?;
        if profile != ONE_BYTE_PROFILE {
            return None;
        }
        let counter = self.counter_in(elements)?;
        let end = if first & 0x20 != 0 {
            p.len().checked_sub(usize::from(*p.last()?))?
        } else {
            p.len()
        };
        let start = data.end + JPEG_HEADER_LEN;
        (start <= end).then_some((counter, start..end))
    }

    /// The full IV counter among RFC 8285 one-byte elements: a u64 BE in the
    /// last 8 of its 15 data bytes.
    fn counter_in(&self, mut e: &[u8]) -> Option<u64> {
        while let Some(&head) = e.first() {
            let (id, len) = (head >> 4, usize::from(head & 0x0F) + 1);
            match id {
                0 => e = &e[1..],
                15 => return None,
                _ => {
                    let data = e.get(1..1 + len)?;
                    if id == self.full_id && len == FULL_COUNTER_LEN {
                        let mut counter = [0; 8];
                        counter.copy_from_slice(&data[7..]);
                        return Some(u64::from_be_bytes(counter));
                    }
                    e = &e[1 + len..];
                }
            }
        }
        None
    }
}

impl core::fmt::Debug for PreviewCipher {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreviewCipher")
            .field("full_id", &self.full_id)
            .finish_non_exhaustive()
    }
}
