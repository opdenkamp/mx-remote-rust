// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The payloads of opcode 0x5A, stamped 0x37.
//!
//! Every op starts with the same 20 bytes, and every op has an exact length:
//!
//! ```text
//! 0   u8 op | 1 u8 flags | 2 pad[2] | 4 uid[16] target (all zero = every unit)
//! ```
//!
//! Only PUBKEY, JOIN and PAKE_REPLY carry flags ([`PairFlags`]); every other
//! op sends 0.
//!
//! KEY, MEMBERS, HANDOVER and SUCCESSION are locked with XChaCha20-Poly1305
//! under the pair key. Their associated data is the 24-byte header as sent
//! followed by every payload byte before the nonce; the ciphertext follows the
//! nonce, then the 16-byte mac.

use super::claim::PairFlags;
use super::crypto::{grant_key, lock, unlock, Key, Nonce24, Public, AEAD_MAC_LEN};
use crate::wire::{DeviceUid, HEADER_LEN, MAGIC, UID_LEN};

/// The stamp every 0x5A frame carries, and the protocol version that announces
/// a unit verifies signed frames and pairs.
pub(crate) const AUTH_PROTOCOL: u16 = 0x37;

/// The 0x5A opcode itself.
pub(crate) const AUTH_OPCODE: u16 = 0x5A;

/// The ops of 0x5A. 7 is unassigned.
pub(crate) mod auth_op {
    pub(crate) const CHALLENGE: u8 = 0;
    pub(crate) const RESPONSE: u8 = 1;
    pub(crate) const PUBKEY: u8 = 2;
    pub(crate) const KEY: u8 = 3;
    pub(crate) const KEY_ACK: u8 = 4;
    pub(crate) const MEMBERS: u8 = 5;
    pub(crate) const HANDOVER: u8 = 6;
    pub(crate) const PAIR: u8 = 8;
    pub(crate) const SUCCESSION: u8 = 9;
    pub(crate) const JOIN: u8 = 10;
    pub(crate) const SHOW_CODE: u8 = 11;
    pub(crate) const PAKE: u8 = 12;
    pub(crate) const PAKE_REPLY: u8 = 13;
    pub(crate) const CANCEL: u8 = 14;
    pub(crate) const MOVE_REQUEST: u8 = 15;
    pub(crate) const MOVE_REPLY: u8 = 16;
    pub(crate) const MOVE_GRANT: u8 = 17;
    pub(crate) const CARRY: u8 = 18;
    pub(crate) const SALT: u8 = 19;
}

/// Set in MOVE_REPLY's flags: the old controller approved the move.
pub(crate) const MOVE_FLAG_APPROVED: u8 = 1;

/// Set in PAKE's flags: the run is under the unit's login verifier.
pub(crate) const PAKE_FLAG_PASSWORD: u8 = 1;

/// Set in KEY's flags: the key becomes current on receipt.
pub(crate) const KEY_FLAG_ACTIVATE: u8 = 1;

/// The most keyed peers one MEMBERS page carries.
pub(crate) const MEMBERS_PER_PAGE: usize = 28;

/// The most pages one CARRY batch has.
pub(crate) const CARRY_PAGES_MAX: u8 = 4;

/// One MEMBERS entry: a keyed peer's uid and public key.
const MEMBER_ENTRY_LEN: usize = UID_LEN + 32;

const COMMON_LEN: usize = 20;
const CHALLENGE_LEN: usize = 36;
const PUBKEY_LEN: usize = 52;
/// A JOIN with [`PairFlags::pinned`]: the plain one, then the uid of the
/// controller whose keys the sender holds.
const JOIN_PINNED_LEN: usize = 68;
const KEY_LEN: usize = 136;
const KEY_ACK_LEN: usize = 28;
const MEMBERS_FIXED_LEN: usize = 72;
const HANDOVER_LEN: usize = 120;
const SUCCESSION_LEN: usize = 108;
const PAKE_LEN: usize = 100;
const PAKE_REPLY_LEN: usize = 116;
const MOVE_REQUEST_LEN: usize = 68;
const SALT_LEN: usize = 40;
/// MOVE_REPLY and MOVE_GRANT: the common part, then a grant.
const MOVE_GRANT_LEN: usize = COMMON_LEN + GRANT_LEN;

/// A move grant.
///
/// ```text
/// 0 unit[16] | 16 old_controller[16] | 32 new_controller[16]
/// 48 new_controller_public[32] | 80 u32 seq | 84 nonce[24] | 108 code[4]
/// 112 mac[16]
/// ```
///
/// The code is the u32 0..=999999 the new controller pairs by, locked under
/// [`grant_key`] of the unit's pair key with the old controller, with
/// `[0..84)` as associated data.
pub(crate) const GRANT_LEN: usize = 128;
const GRANT_SIGNED_LEN: usize = 84;
const GRANT_NONCE_AT: usize = 84;
const GRANT_CODE_AT: usize = 108;
const GRANT_MAC_AT: usize = 112;

/// The most a move grant's code is.
#[cfg(test)]
pub(crate) const GRANT_CODE_MAX: u32 = 999_999;

/// A move grant as it goes on the wire.
pub(crate) type Grant = [u8; GRANT_LEN];

const KEY_NONCE_AT: usize = 64;
const MEMBERS_NONCE_AT: usize = 32;
const HANDOVER_NONCE_AT: usize = 80;
const SUCCESSION_NONCE_AT: usize = 68;

/// A challenge or response nonce.
pub(crate) type ChallengeNonce = [u8; 16];

/// A CPace run's session id.
pub(crate) type Sid = [u8; 16];

/// PAKE_REPLY's confirmation tag.
pub(crate) type PakeTag = [u8; 16];

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn array<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&b[at..at + N]);
    out
}

fn uid_at(b: &[u8], at: usize) -> DeviceUid {
    DeviceUid::from_array(array(b, at))
}

/// The header a key-management frame is sent with, which its associated data
/// starts with.
pub(crate) fn plain_header(sender: DeviceUid, len: usize) -> [u8; HEADER_LEN] {
    let mut h = [0u8; HEADER_LEN];
    h[..2].copy_from_slice(&MAGIC);
    h[2..4].copy_from_slice(&AUTH_PROTOCOL.to_le_bytes());
    h[4..20].copy_from_slice(sender.as_bytes());
    h[20..22].copy_from_slice(&AUTH_OPCODE.to_le_bytes());
    h[22..24].copy_from_slice(&(len as u16).to_le_bytes());
    h
}

fn common(op: u8, target: DeviceUid, len: usize) -> Vec<u8> {
    let mut p = Vec::with_capacity(len);
    p.extend_from_slice(&[op, 0, 0, 0]);
    p.extend_from_slice(target.as_bytes());
    p
}

/// Locks the tail of `payload` (everything after the nonce, mac excluded,
/// which `payload` does not yet carry) and appends the mac.
fn lock_tail(payload: &mut Vec<u8>, nonce_at: usize, sender: DeviceUid, key: &Key) {
    let total = payload.len() + AEAD_MAC_LEN;
    let mut ad = Vec::with_capacity(HEADER_LEN + nonce_at);
    ad.extend_from_slice(&plain_header(sender, total));
    ad.extend_from_slice(&payload[..nonce_at]);
    let nonce: Nonce24 = array(payload, nonce_at);
    let mac = lock(key, &nonce, &ad, &mut payload[nonce_at + 24..]);
    payload.extend_from_slice(&mac);
}

/// Unlocks a locked op whose nonce is at `nonce_at`, given the header it
/// arrived with, and returns its plaintext.
fn unlock_tail(header: &[u8], payload: &[u8], nonce_at: usize, key: &Key) -> Option<Vec<u8>> {
    let mac_at = payload.len() - AEAD_MAC_LEN;
    let mut ad = Vec::with_capacity(HEADER_LEN + nonce_at);
    ad.extend_from_slice(header.get(..HEADER_LEN)?);
    ad.extend_from_slice(&payload[..nonce_at]);
    let nonce: Nonce24 = array(payload, nonce_at);
    let mac: [u8; AEAD_MAC_LEN] = array(payload, mac_at);
    let mut text = payload[nonce_at + 24..mac_at].to_vec();
    unlock(key, &nonce, &ad, &mut text, &mac).then_some(text)
}

/// A decoded 0x5A payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AuthMsg {
    Challenge {
        target: DeviceUid,
        nonce: ChallengeNonce,
    },
    Response {
        target: DeviceUid,
        nonce: ChallengeNonce,
    },
    Pubkey {
        target: DeviceUid,
        flags: PairFlags,
        public: Public,
    },
    Key(LockedKey),
    KeyAck {
        target: DeviceUid,
        epoch: u32,
        seq: u32,
    },
    Members(LockedMembers),
    /// A controller moving to this one with its units lists them: the
    /// layout and lock of MEMBERS, page `page` carrying seq `page + 1`.
    Carry(LockedMembers),
    Handover(LockedHandover),
    Pair {
        target: DeviceUid,
    },
    Succession(LockedSuccession),
    /// ```text
    /// 20 public[32] | 52 other_mesh[16], with PINNED only
    /// ```
    Join {
        flags: PairFlags,
        public: Public,
        /// The controller whose keys the sender holds.
        other_mesh: Option<DeviceUid>,
    },
    ShowCode {
        target: DeviceUid,
    },
    /// ```text
    /// 20 sid[16] | 36 controller_public[32] | 68 Ya[32]
    /// ```
    Pake {
        target: DeviceUid,
        sid: Sid,
        public: Public,
        share: Public,
    },
    /// ```text
    /// 20 unit_public[32] | 52 Yb[32] | 84 sid[16] | 100 Tb[16]
    /// ```
    PakeReply {
        target: DeviceUid,
        /// As sent: CPace binds the whole byte, bits [`PairFlags`] does not
        /// know included.
        flags: u8,
        public: Public,
        share: Public,
        sid: Sid,
        tag: PakeTag,
    },
    Cancel {
        target: DeviceUid,
    },
    /// ```text
    /// 20 unit[16] | 36 requester_public[32]
    /// ```
    MoveRequest {
        target: DeviceUid,
        unit: DeviceUid,
        public: Public,
    },
    /// ```text
    /// 1 flags | 20 grant[128]
    /// ```
    MoveReply {
        target: DeviceUid,
        flags: u8,
        grant: Box<Grant>,
    },
    /// ```text
    /// 20 grant[128]
    /// ```
    MoveGrant {
        target: DeviceUid,
        grant: Box<Grant>,
    },
    /// ```text
    /// 20 salt[16] | 36 u32 iterations
    /// ```
    Salt {
        target: DeviceUid,
        salt: [u8; 16],
        iterations: u32,
    },
}

impl AuthMsg {
    /// Decodes a 0x5A payload, or `None` for an unknown op or a length that is
    /// not exactly the op's.
    pub(crate) fn parse(p: &[u8]) -> Option<Self> {
        if p.len() < COMMON_LEN {
            return None;
        }
        let target = uid_at(p, 4);
        let exact = |n: usize| (p.len() == n).then_some(());
        Some(match p[0] {
            auth_op::CHALLENGE => {
                exact(CHALLENGE_LEN)?;
                Self::Challenge {
                    target,
                    nonce: array(p, 20),
                }
            }
            auth_op::RESPONSE => {
                exact(CHALLENGE_LEN)?;
                Self::Response {
                    target,
                    nonce: array(p, 20),
                }
            }
            auth_op::PUBKEY => {
                exact(PUBKEY_LEN)?;
                Self::Pubkey {
                    target,
                    flags: PairFlags::from_wire(p[1]),
                    public: array(p, 20),
                }
            }
            auth_op::KEY => {
                exact(KEY_LEN)?;
                Self::Key(LockedKey {
                    target,
                    controller_public: array(p, 20),
                    epoch: u32_at(p, 52),
                    seq: u32_at(p, 56),
                    mode: p[60],
                    flags: p[61],
                    payload: p.to_vec(),
                })
            }
            auth_op::KEY_ACK => {
                exact(KEY_ACK_LEN)?;
                Self::KeyAck {
                    target,
                    epoch: u32_at(p, 20),
                    seq: u32_at(p, 24),
                }
            }
            auth_op::MEMBERS => Self::Members(LockedMembers::parse(p)?),
            auth_op::CARRY => Self::Carry(LockedMembers::parse(p)?),
            auth_op::HANDOVER => {
                exact(HANDOVER_LEN)?;
                Self::Handover(LockedHandover {
                    target,
                    controller: uid_at(p, 20),
                    controller_public: array(p, 36),
                    seq: u32_at(p, 68),
                    payload: p.to_vec(),
                })
            }
            auth_op::PAIR => {
                exact(COMMON_LEN)?;
                Self::Pair { target }
            }
            auth_op::SUCCESSION => {
                exact(SUCCESSION_LEN)?;
                Self::Succession(LockedSuccession {
                    target,
                    controller_public: array(p, 20),
                    seq: u32_at(p, 52),
                    payload: p.to_vec(),
                })
            }
            auth_op::JOIN => {
                if !target.is_zero() {
                    return None;
                }
                let mut flags = PairFlags::from_wire(p[1]);
                let other_mesh = match p.len() {
                    PUBKEY_LEN => {
                        flags.pinned = false;
                        None
                    }
                    JOIN_PINNED_LEN if flags.pinned => Some(DeviceUid::from_array(array(p, 52))),
                    _ => return None,
                };
                Self::Join {
                    flags,
                    public: array(p, 20),
                    other_mesh,
                }
            }
            auth_op::SHOW_CODE => {
                exact(COMMON_LEN)?;
                Self::ShowCode { target }
            }
            auth_op::PAKE => {
                exact(PAKE_LEN)?;
                Self::Pake {
                    target,
                    sid: array(p, 20),
                    public: array(p, 36),
                    share: array(p, 68),
                }
            }
            auth_op::PAKE_REPLY => {
                exact(PAKE_REPLY_LEN)?;
                Self::PakeReply {
                    target,
                    flags: p[1],
                    public: array(p, 20),
                    share: array(p, 52),
                    sid: array(p, 84),
                    tag: array(p, 100),
                }
            }
            auth_op::CANCEL => {
                exact(COMMON_LEN)?;
                Self::Cancel { target }
            }
            auth_op::MOVE_REQUEST => {
                exact(MOVE_REQUEST_LEN)?;
                Self::MoveRequest {
                    target,
                    unit: uid_at(p, 20),
                    public: array(p, 36),
                }
            }
            auth_op::MOVE_REPLY => {
                exact(MOVE_GRANT_LEN)?;
                Self::MoveReply {
                    target,
                    flags: p[1],
                    grant: Box::new(array(p, COMMON_LEN)),
                }
            }
            auth_op::MOVE_GRANT => {
                exact(MOVE_GRANT_LEN)?;
                Self::MoveGrant {
                    target,
                    grant: Box::new(array(p, COMMON_LEN)),
                }
            }
            auth_op::SALT => {
                exact(SALT_LEN)?;
                Self::Salt {
                    target,
                    salt: array(p, 20),
                    iterations: u32_at(p, 36),
                }
            }
            _ => return None,
        })
    }

    /// The unit this op is addressed to; all zero for every unit.
    pub(crate) fn target(&self) -> DeviceUid {
        match self {
            Self::Challenge { target, .. }
            | Self::Response { target, .. }
            | Self::Pubkey { target, .. }
            | Self::KeyAck { target, .. }
            | Self::Pair { target }
            | Self::ShowCode { target }
            | Self::Pake { target, .. }
            | Self::PakeReply { target, .. }
            | Self::Cancel { target }
            | Self::MoveRequest { target, .. }
            | Self::MoveReply { target, .. }
            | Self::MoveGrant { target, .. }
            | Self::Salt { target, .. } => *target,
            Self::Join { .. } => DeviceUid::ZERO,
            Self::Key(k) => k.target,
            Self::Members(m) | Self::Carry(m) => m.target,
            Self::Handover(h) => h.target,
            Self::Succession(s) => s.target,
        }
    }
}

/// KEY as received: the cleartext fields, and the payload to unlock.
///
/// ```text
/// 20 controller_public[32] | 52 u32 epoch | 56 u32 seq | 60 u8 mode
/// 61 u8 flags | 62 pad[2] | 64 nonce[24] | 88 mesh_key[32] | 120 mac[16]
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LockedKey {
    pub(crate) target: DeviceUid,
    pub(crate) controller_public: Public,
    pub(crate) epoch: u32,
    pub(crate) seq: u32,
    pub(crate) mode: u8,
    pub(crate) flags: u8,
    payload: Vec<u8>,
}

impl LockedKey {
    pub(crate) fn activate(&self) -> bool {
        self.flags & KEY_FLAG_ACTIVATE != 0
    }

    /// The mesh key, or `None` when the mac does not verify under `pair_key`.
    pub(crate) fn unlock(&self, header: &[u8], pair_key: &Key) -> Option<Key> {
        unlock_tail(header, &self.payload, KEY_NONCE_AT, pair_key).map(|text| array(&text, 0))
    }
}

/// MEMBERS as received.
///
/// ```text
/// 20 u8 page | 21 u8 pages | 22 u16 count | 24 u32 seq | 28 pad[4]
/// 32 nonce[24] | 56 (uid[16] ‖ public[32]) × count | mac[16]
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LockedMembers {
    pub(crate) target: DeviceUid,
    pub(crate) page: u8,
    pub(crate) pages: u8,
    pub(crate) count: u16,
    /// This page's own seq: the batch's first seq plus `page`.
    pub(crate) seq: u32,
    payload: Vec<u8>,
}

impl LockedMembers {
    fn parse(p: &[u8]) -> Option<Self> {
        let count = usize::from(*p.get(22)?) | usize::from(*p.get(23)?) << 8;
        (p.len() == MEMBERS_FIXED_LEN + MEMBER_ENTRY_LEN * count).then(|| Self {
            target: uid_at(p, 4),
            page: p[20],
            pages: p[21],
            count: u16_at(p, 22),
            seq: u32_at(p, 24),
            payload: p.to_vec(),
        })
    }

    /// The page's entries, or `None` when the mac does not verify.
    pub(crate) fn unlock(&self, header: &[u8], pair_key: &Key) -> Option<Vec<(DeviceUid, Public)>> {
        let text = unlock_tail(header, &self.payload, MEMBERS_NONCE_AT, pair_key)?;
        Some(
            text.chunks_exact(MEMBER_ENTRY_LEN)
                .map(|e| (uid_at(e, 0), array(e, UID_LEN)))
                .collect(),
        )
    }
}

/// HANDOVER as received. It locks no text: the mac authenticates the fields.
///
/// ```text
/// 20 controller uid[16] | 36 controller_public[32] | 68 u32 seq
/// 72 pad[8] | 80 nonce[24] | 104 mac[16]
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LockedHandover {
    pub(crate) target: DeviceUid,
    pub(crate) controller: DeviceUid,
    pub(crate) controller_public: Public,
    pub(crate) seq: u32,
    payload: Vec<u8>,
}

impl LockedHandover {
    pub(crate) fn verify(&self, header: &[u8], pair_key: &Key) -> bool {
        unlock_tail(header, &self.payload, HANDOVER_NONCE_AT, pair_key).is_some()
    }
}

/// SUCCESSION as received. It locks no text.
///
/// ```text
/// 20 controller_public[32] | 52 u32 seq | 56 pad[12] | 68 nonce[24] | 92 mac[16]
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LockedSuccession {
    pub(crate) target: DeviceUid,
    pub(crate) controller_public: Public,
    pub(crate) seq: u32,
    payload: Vec<u8>,
}

impl LockedSuccession {
    pub(crate) fn verify(&self, header: &[u8], pair_key: &Key) -> bool {
        unlock_tail(header, &self.payload, SUCCESSION_NONCE_AT, pair_key).is_some()
    }
}

/// CHALLENGE or RESPONSE: the nonce after the common bytes.
pub(crate) fn challenge(op: u8, target: DeviceUid, nonce: &ChallengeNonce) -> Vec<u8> {
    let mut p = common(op, target, CHALLENGE_LEN);
    p.extend_from_slice(nonce);
    p
}

pub(crate) fn pubkey(target: DeviceUid, flags: PairFlags, public: &Public) -> Vec<u8> {
    let mut p = common(auth_op::PUBKEY, target, PUBKEY_LEN);
    p[1] = flags.to_wire();
    p.extend_from_slice(public);
    p
}

/// JOIN: sent to every unit, so its target is all zero. With `other_mesh`,
/// the controller whose keys the sender holds, it is pinned.
pub(crate) fn join(flags: PairFlags, public: &Public, other_mesh: Option<DeviceUid>) -> Vec<u8> {
    let flags = PairFlags {
        pinned: other_mesh.is_some(),
        ..flags
    };
    let len = if flags.pinned {
        JOIN_PINNED_LEN
    } else {
        PUBKEY_LEN
    };
    let mut p = common(auth_op::JOIN, DeviceUid::ZERO, len);
    p[1] = flags.to_wire();
    p.extend_from_slice(public);
    if let Some(uid) = other_mesh {
        p.extend_from_slice(uid.as_bytes());
    }
    p
}

pub(crate) fn show_code(target: DeviceUid) -> Vec<u8> {
    common(auth_op::SHOW_CODE, target, COMMON_LEN)
}

/// PAKE: the controller's half of a CPace run with `target`.
pub(crate) fn pake(
    target: DeviceUid,
    flags: u8,
    sid: &Sid,
    public: &Public,
    share: &Public,
) -> Vec<u8> {
    let mut p = common(auth_op::PAKE, target, PAKE_LEN);
    p[1] = flags;
    p.extend_from_slice(sid);
    p.extend_from_slice(public);
    p.extend_from_slice(share);
    p
}

/// SALT: how a unit derives its login verifier, to `target` or every unit.
#[cfg(test)]
pub(crate) fn salt(target: DeviceUid, salt: &[u8; 16], iterations: u32) -> Vec<u8> {
    let mut p = common(auth_op::SALT, target, SALT_LEN);
    p.extend_from_slice(salt);
    p.extend_from_slice(&iterations.to_le_bytes());
    p
}

/// PAKE_REPLY: a unit's half of the run, to the controller `target`.
#[cfg(test)]
pub(crate) fn pake_reply(
    target: DeviceUid,
    flags: u8,
    public: &Public,
    share: &Public,
    sid: &Sid,
    tag: &PakeTag,
) -> Vec<u8> {
    let mut p = common(auth_op::PAKE_REPLY, target, PAKE_REPLY_LEN);
    p[1] = flags;
    p.extend_from_slice(public);
    p.extend_from_slice(share);
    p.extend_from_slice(sid);
    p.extend_from_slice(tag);
    p
}

/// MOVE_REQUEST: the new controller asks the old one, `target`, to let
/// `unit` move to it, whose key is `public`.
pub(crate) fn move_request(target: DeviceUid, unit: DeviceUid, public: &Public) -> Vec<u8> {
    let mut p = common(auth_op::MOVE_REQUEST, target, MOVE_REQUEST_LEN);
    p.extend_from_slice(unit.as_bytes());
    p.extend_from_slice(public);
    p
}

/// MOVE_REPLY: the old controller's answer to the new one, `target`.
pub(crate) fn move_reply(target: DeviceUid, approved: bool, grant: &Grant) -> Vec<u8> {
    let mut p = common(auth_op::MOVE_REPLY, target, MOVE_GRANT_LEN);
    p[1] = if approved { MOVE_FLAG_APPROVED } else { 0 };
    p.extend_from_slice(grant);
    p
}

/// MOVE_GRANT: the new controller passes the grant on to the unit, `target`.
pub(crate) fn move_grant(target: DeviceUid, grant: &Grant) -> Vec<u8> {
    let mut p = common(auth_op::MOVE_GRANT, target, MOVE_GRANT_LEN);
    p.extend_from_slice(grant);
    p
}

/// What a move grant names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GrantFields<'a> {
    pub(crate) unit: DeviceUid,
    pub(crate) old_controller: DeviceUid,
    pub(crate) new_controller: DeviceUid,
    pub(crate) new_controller_public: &'a Public,
    pub(crate) seq: u32,
}

/// Builds a move grant for `code`, locked under the old controller's pair
/// key with the unit.
pub(crate) fn grant(f: &GrantFields, code: u32, nonce: &Nonce24, pair_key: &Key) -> Grant {
    let mut g = [0u8; GRANT_LEN];
    g[0..16].copy_from_slice(f.unit.as_bytes());
    g[16..32].copy_from_slice(f.old_controller.as_bytes());
    g[32..48].copy_from_slice(f.new_controller.as_bytes());
    g[48..80].copy_from_slice(f.new_controller_public);
    g[80..84].copy_from_slice(&f.seq.to_le_bytes());
    g[GRANT_NONCE_AT..GRANT_CODE_AT].copy_from_slice(nonce);
    let mut code = code.to_le_bytes();
    let (signed, _) = g.split_at(GRANT_SIGNED_LEN);
    let mac = lock(&grant_key(pair_key), nonce, signed, &mut code);
    g[GRANT_CODE_AT..GRANT_MAC_AT].copy_from_slice(&code);
    g[GRANT_MAC_AT..].copy_from_slice(&mac);
    g
}

/// A rejected move's grant: the unit, then zeros.
pub(crate) fn rejected_grant(unit: DeviceUid) -> Grant {
    let mut g = [0u8; GRANT_LEN];
    g[0..16].copy_from_slice(unit.as_bytes());
    g
}

/// The grant's fields, as anyone can read them.
pub(crate) fn grant_fields(g: &Grant) -> GrantFields<'_> {
    GrantFields {
        unit: uid_at(g, 0),
        old_controller: uid_at(g, 16),
        new_controller: uid_at(g, 32),
        new_controller_public: g[48..80].try_into().expect("32 bytes"),
        seq: u32_at(g, 80),
    }
}

/// The code a grant carries, as the unit reads it under its pair key with
/// the old controller; `None` when the mac fails or the code is out of range.
#[cfg(test)]
pub(crate) fn grant_code(g: &Grant, pair_key: &Key) -> Option<u32> {
    let nonce: Nonce24 = array(g, GRANT_NONCE_AT);
    let mac: [u8; AEAD_MAC_LEN] = array(g, GRANT_MAC_AT);
    let mut code: [u8; 4] = array(g, GRANT_CODE_AT);
    if !unlock(
        &grant_key(pair_key),
        &nonce,
        &g[..GRANT_SIGNED_LEN],
        &mut code,
        &mac,
    ) {
        return None;
    }
    Some(u32::from_le_bytes(code)).filter(|c| *c <= GRANT_CODE_MAX)
}

pub(crate) fn cancel(target: DeviceUid) -> Vec<u8> {
    common(auth_op::CANCEL, target, COMMON_LEN)
}

pub(crate) fn pair(target: DeviceUid) -> Vec<u8> {
    common(auth_op::PAIR, target, COMMON_LEN)
}

pub(crate) fn key_ack(target: DeviceUid, epoch: u32, seq: u32) -> Vec<u8> {
    let mut p = common(auth_op::KEY_ACK, target, KEY_ACK_LEN);
    p.extend_from_slice(&epoch.to_le_bytes());
    p.extend_from_slice(&seq.to_le_bytes());
    p
}

/// What a KEY carries besides its lock.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyFields<'a> {
    pub(crate) target: DeviceUid,
    pub(crate) controller_public: &'a Public,
    pub(crate) epoch: u32,
    pub(crate) seq: u32,
    pub(crate) mode: u8,
    pub(crate) flags: u8,
    pub(crate) mesh_key: &'a Key,
}

/// Builds KEY, sent by `sender`, locked under `pair_key`.
pub(crate) fn key(
    sender: DeviceUid,
    f: &KeyFields<'_>,
    nonce: &Nonce24,
    pair_key: &Key,
) -> Vec<u8> {
    let mut p = common(auth_op::KEY, f.target, KEY_LEN);
    p.extend_from_slice(f.controller_public);
    p.extend_from_slice(&f.epoch.to_le_bytes());
    p.extend_from_slice(&f.seq.to_le_bytes());
    p.extend_from_slice(&[f.mode, f.flags, 0, 0]);
    p.extend_from_slice(nonce);
    p.extend_from_slice(f.mesh_key);
    lock_tail(&mut p, KEY_NONCE_AT, sender, pair_key);
    p
}

/// Builds one MEMBERS page, sent by `sender`, locked under `pair_key`.
/// `entries` is this page's share of the list, at most [`MEMBERS_PER_PAGE`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn members(
    sender: DeviceUid,
    target: DeviceUid,
    page: u8,
    pages: u8,
    seq: u32,
    entries: &[(DeviceUid, Public)],
    nonce: &Nonce24,
    pair_key: &Key,
) -> Vec<u8> {
    paged(
        auth_op::MEMBERS,
        sender,
        target,
        page,
        pages,
        seq,
        entries,
        nonce,
        pair_key,
    )
}

/// Builds one page of op `op`, MEMBERS or CARRY, which share a layout.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paged(
    op: u8,
    sender: DeviceUid,
    target: DeviceUid,
    page: u8,
    pages: u8,
    seq: u32,
    entries: &[(DeviceUid, Public)],
    nonce: &Nonce24,
    pair_key: &Key,
) -> Vec<u8> {
    let len = MEMBERS_FIXED_LEN + MEMBER_ENTRY_LEN * entries.len();
    let mut p = common(op, target, len);
    p.push(page);
    p.push(pages);
    p.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    p.extend_from_slice(&seq.to_le_bytes());
    p.extend_from_slice(&[0; 4]);
    p.extend_from_slice(nonce);
    for (uid, public) in entries {
        p.extend_from_slice(uid.as_bytes());
        p.extend_from_slice(public);
    }
    lock_tail(&mut p, MEMBERS_NONCE_AT, sender, pair_key);
    p
}

/// Builds HANDOVER, sent by `sender` (the old controller), locked under its
/// pair key with `target`.
pub(crate) fn handover(
    sender: DeviceUid,
    target: DeviceUid,
    controller: DeviceUid,
    controller_public: &Public,
    seq: u32,
    nonce: &Nonce24,
    pair_key: &Key,
) -> Vec<u8> {
    let mut p = common(auth_op::HANDOVER, target, HANDOVER_LEN);
    p.extend_from_slice(controller.as_bytes());
    p.extend_from_slice(controller_public);
    p.extend_from_slice(&seq.to_le_bytes());
    p.extend_from_slice(&[0; 8]);
    p.extend_from_slice(nonce);
    lock_tail(&mut p, HANDOVER_NONCE_AT, sender, pair_key);
    p
}

/// Builds SUCCESSION, sent by `sender` (the successor), locked under its pair
/// key with `target`.
pub(crate) fn succession(
    sender: DeviceUid,
    target: DeviceUid,
    controller_public: &Public,
    seq: u32,
    nonce: &Nonce24,
    pair_key: &Key,
) -> Vec<u8> {
    let mut p = common(auth_op::SUCCESSION, target, SUCCESSION_LEN);
    p.extend_from_slice(controller_public);
    p.extend_from_slice(&seq.to_le_bytes());
    p.extend_from_slice(&[0; 12]);
    p.extend_from_slice(nonce);
    lock_tail(&mut p, SUCCESSION_NONCE_AT, sender, pair_key);
    p
}
