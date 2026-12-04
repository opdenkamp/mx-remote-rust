// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What a unit keeps of frame authentication across restarts, and where.
//!
//! The record is opaque bytes to the [`AuthStore`] holding it: this crate
//! writes and reads its format, the store only keeps it. Replay state is not
//! in it; a restart relearns every sender.

use std::io;
use std::path::PathBuf;

use super::crypto::{Key, Public};
use crate::wire::DeviceUid;

/// Keeps this client's frame-authentication record.
///
/// The record holds the client's secret key and the mesh keys, so whatever
/// keeps it should be readable by this client alone. [`FileAuthStore`] keeps
/// it in a file only its owner can read.
pub trait AuthStore: Send + Sync + std::fmt::Debug {
    /// The record last saved, or `None` when none has been.
    fn load(&self) -> io::Result<Option<Vec<u8>>>;
    /// Replaces the record. Called on the receive thread whenever it changes.
    fn save(&self, record: &[u8]) -> io::Result<()>;
    /// Deletes the record.
    fn clear(&self) -> io::Result<()>;
}

/// An [`AuthStore`] in one file, created readable by its owner alone where the
/// platform has such permissions.
#[derive(Clone, Debug)]
pub struct FileAuthStore {
    path: PathBuf,
}

impl FileAuthStore {
    /// A store kept at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl AuthStore for FileAuthStore {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(&self.path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save(&self, record: &[u8]) -> io::Result<()> {
        use std::io::Write as _;
        let tmp = self.path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut f = options.open(&tmp)?;
        f.write_all(record)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &self.path)
    }

    fn clear(&self) -> io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// The mesh's authentication mode, which the controller of the keys sets and
/// every KEY carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AuthMode {
    /// Frames are taken as they always were; only signed frames under a held
    /// key are checked.
    #[default]
    Off,
    /// Keyed members sign every frame, and a plain frame from one is dropped.
    Signing,
    /// As signing, and a plain frame carries no management or controller
    /// authority.
    Enforced,
}

impl AuthMode {
    pub(crate) fn from_wire(b: u8) -> Option<Self> {
        Some(match b {
            0 => Self::Off,
            1 => Self::Signing,
            2 => Self::Enforced,
            _ => return None,
        })
    }

    pub(crate) fn to_wire(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Signing => 1,
            Self::Enforced => 2,
        }
    }
}

/// One epoch's mesh key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Epoch {
    pub(crate) number: u32,
    pub(crate) key: Key,
}

/// The controller of the keys this unit takes key management from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pin {
    pub(crate) uid: DeviceUid,
    pub(crate) public: Public,
    pub(crate) pair_key: Key,
}

/// Everything persisted.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Record {
    /// This unit's X25519 secret, made at its first pairing.
    pub(crate) secret: Option<[u8; 32]>,
    pub(crate) pin: Option<Pin>,
    pub(crate) current: Option<Epoch>,
    pub(crate) next: Option<Epoch>,
    pub(crate) mode: AuthMode,
    /// The last KEY, HANDOVER or SUCCESSION seq taken.
    pub(crate) last_key_seq: u32,
    /// The last seq of the last MEMBERS batch taken.
    pub(crate) last_members_seq: u32,
    /// Every keyed peer, this unit and the controller of the keys included.
    pub(crate) members: Vec<(DeviceUid, Public)>,
    /// Wrong codes counted towards locking pairing with another controller.
    pub(crate) pairing_attempts: u8,
    /// Pairing with another controller is locked. A restart starts the lock
    /// over.
    pub(crate) pairing_locked: bool,
}

/// The format [`Record::encode`] writes. Format 1 is format 2 without the
/// pairing attempts and lock.
const FORMAT: u8 = 2;
const HAS_SECRET: u8 = 1 << 0;
const HAS_PIN: u8 = 1 << 1;
const HAS_CURRENT: u8 = 1 << 2;
const HAS_NEXT: u8 = 1 << 3;

impl Record {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = vec![FORMAT, 0];
        let mut flags = 0;
        if let Some(s) = &self.secret {
            flags |= HAS_SECRET;
            out.extend_from_slice(s);
        }
        if let Some(p) = &self.pin {
            flags |= HAS_PIN;
            out.extend_from_slice(p.uid.as_bytes());
            out.extend_from_slice(&p.public);
            out.extend_from_slice(&p.pair_key);
        }
        for (flag, epoch) in [(HAS_CURRENT, &self.current), (HAS_NEXT, &self.next)] {
            if let Some(e) = epoch {
                flags |= flag;
                out.extend_from_slice(&e.number.to_le_bytes());
                out.extend_from_slice(&e.key);
            }
        }
        out[1] = flags;
        out.push(self.mode.to_wire());
        out.extend_from_slice(&self.last_key_seq.to_le_bytes());
        out.extend_from_slice(&self.last_members_seq.to_le_bytes());
        out.extend_from_slice(&(self.members.len() as u32).to_le_bytes());
        for (uid, public) in &self.members {
            out.extend_from_slice(uid.as_bytes());
            out.extend_from_slice(public);
        }
        out.push(self.pairing_attempts);
        out.push(u8::from(self.pairing_locked));
        out
    }

    /// Reads a record [`Record::encode`] wrote, or `None` for any other bytes.
    pub(crate) fn decode(b: &[u8]) -> Option<Self> {
        let mut r = Reader(b);
        let format = r.u8()?;
        if !(1..=FORMAT).contains(&format) {
            return None;
        }
        let flags = r.u8()?;
        let mut rec = Self::default();
        if flags & HAS_SECRET != 0 {
            rec.secret = Some(r.array()?);
        }
        if flags & HAS_PIN != 0 {
            rec.pin = Some(Pin {
                uid: DeviceUid::from_array(r.array()?),
                public: r.array()?,
                pair_key: r.array()?,
            });
        }
        if flags & HAS_CURRENT != 0 {
            rec.current = Some(Epoch {
                number: r.u32()?,
                key: r.array()?,
            });
        }
        if flags & HAS_NEXT != 0 {
            rec.next = Some(Epoch {
                number: r.u32()?,
                key: r.array()?,
            });
        }
        rec.mode = AuthMode::from_wire(r.u8()?)?;
        rec.last_key_seq = r.u32()?;
        rec.last_members_seq = r.u32()?;
        let n = r.u32()?;
        for _ in 0..n {
            rec.members
                .push((DeviceUid::from_array(r.array()?), r.array()?));
        }
        if format >= 2 {
            rec.pairing_attempts = r.u8()?;
            rec.pairing_locked = match r.u8()? {
                0 => false,
                1 => true,
                _ => return None,
            };
        }
        r.0.is_empty().then_some(rec)
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = (self.0.get(..N)?, self.0.get(N..)?);
        self.0 = rest;
        head.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[b]| b)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_round_trips() {
        let full = Record {
            secret: Some([1; 32]),
            pin: Some(Pin {
                uid: DeviceUid::from_array([2; 16]),
                public: [3; 32],
                pair_key: [4; 32],
            }),
            current: Some(Epoch {
                number: 5,
                key: [6; 32],
            }),
            next: Some(Epoch {
                number: 7,
                key: [8; 32],
            }),
            mode: AuthMode::Enforced,
            last_key_seq: 9,
            last_members_seq: 10,
            members: vec![
                (DeviceUid::from_array([11; 16]), [12; 32]),
                (DeviceUid::from_array([13; 16]), [14; 32]),
            ],
            pairing_attempts: 15,
            pairing_locked: true,
        };
        for rec in [Record::default(), full] {
            let bytes = rec.encode();
            assert!(Record::decode(&bytes) == Some(rec.clone()));
            assert!(Record::decode(&bytes[..bytes.len() - 1]).is_none());
            let mut longer = bytes.clone();
            longer.push(0);
            assert!(Record::decode(&longer).is_none());
        }
    }

    /// A format 1 record reads as one with no pairing attempts.
    #[test]
    fn a_format_1_record_still_reads() {
        let rec = Record {
            secret: Some([1; 32]),
            pairing_attempts: 3,
            pairing_locked: true,
            ..Record::default()
        };
        let mut bytes = rec.encode();
        bytes.truncate(bytes.len() - 2);
        bytes[0] = 1;
        let old = Record::decode(&bytes).expect("format 1");
        assert!(old.secret == rec.secret);
        assert_eq!((old.pairing_attempts, old.pairing_locked), (0, false));
        bytes[0] = 3;
        assert!(Record::decode(&bytes).is_none(), "a later format");
        let mut bad_lock = rec.encode();
        *bad_lock.last_mut().expect("lock") = 2;
        assert!(Record::decode(&bad_lock).is_none());
    }

    #[test]
    fn a_file_store_keeps_the_record() {
        let dir = std::env::temp_dir().join(format!("mxr-auth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let store = FileAuthStore::new(dir.join("auth"));
        store.clear().expect("clear nothing");
        assert_eq!(store.load().expect("load"), None);
        store.save(b"abc").expect("save");
        assert_eq!(store.load().expect("load"), Some(b"abc".to_vec()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.join("auth"))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "{mode:o}");
        }
        store.clear().expect("clear");
        assert_eq!(store.load().expect("load"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
