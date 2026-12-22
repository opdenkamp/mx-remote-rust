// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Peer mode: reaching a mesh through a OneIP controller's driver proxy.
//!
//! The controller relays its mesh to drivers on the customer network over
//! unicast UDP on [`PROXY_PORT`](crate::PROXY_PORT). A driver pairs once:
//! it sends its X25519 public key, an installer approves it on the
//! controller, and both derive a pairing key from the two keys. The driver
//! then joins by proving that key, the controller proves it back, and every
//! frame after that is sealed with ChaCha20-Poly1305, a key per direction.
//! The controller relays each frame unchanged, by an allow-list towards the
//! mesh.

mod crypto;
mod link;
mod preset;
mod socket;

use std::io;
use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::raw::FrameHeader;
use crate::wire::{latin1, DeviceUid, SendError, Wrap, PROXY_PORT};

#[cfg(all(test, target_os = "linux"))]
pub(super) use self::link::PreviewKey;
pub(super) use self::link::{preview_close, preview_open, PreviewAnswer};
use self::link::{Link, Out};
use self::preset::Asks;
pub use self::preset::{
    ProxyAes67Output, ProxyAes67OutputState, ProxyMeshPreset, ProxyPresetStatus,
};
use self::socket::{Datagram, ProxySocket};
use super::{lock, Shared};

/// How a client reaches a mesh through a OneIP controller's driver proxy
/// ([`Config::proxy`](crate::Config::proxy)).
///
/// The four texts of the pairing request, [`name`](Self::name) to
/// [`host`](Self::host), go out in Latin-1, one byte per character, and
/// hold only its printable characters: U+0020 to U+007E and U+00A0 to
/// U+00FF. Their bounds count characters.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProxyConfig {
    /// The controller's address on the customer network. A hello from
    /// [`uplink_uid`](Self::uplink_uid) at another address makes this
    /// client join there, keeping the session it has until that succeeds.
    pub controller: Ipv4Addr,
    /// The controller's uid on the customer network, which its hello and
    /// announcement carry: the one
    /// [`on_proxy_controller_changed`](crate::EventHandler::on_proxy_controller_changed)
    /// named. It is pinned, and frames under any other are not taken.
    pub uplink_uid: DeviceUid,
    /// This driver's X25519 secret key, from
    /// [`generate_secret`](Self::generate_secret). Keep it: the controller
    /// approves its public key, and a new one has to be approved again.
    pub secret: [u8; 32],
    /// The controller's public key this driver is paired with, as
    /// [`ProxyJoinStatus::Paired`] gave it, or `None` to pair. Keep it with
    /// the controller's uplink uid: a controller showing another key under
    /// that uid is refused.
    pub controller_key: Option<[u8; 32]>,
    /// The name the installer sees in the pairing request: 1 to 32
    /// characters.
    pub name: String,
    /// The application asking to pair: up to 32 characters.
    pub application: String,
    /// The application's version: up to 16 characters.
    pub version: String,
    /// The host the application runs on: up to 32 characters.
    pub host: String,
    /// The port of the proxy, on both sides:
    /// [`PROXY_PORT`](crate::PROXY_PORT) but for tests and development.
    pub port: u16,
}

impl ProxyConfig {
    /// The proxy of the controller `uplink_uid` at `controller`, paired
    /// with `secret` under `name`, on [`PROXY_PORT`](crate::PROXY_PORT).
    /// No controller key is pinned yet, and the request names no
    /// application, version or host.
    pub fn new(
        controller: Ipv4Addr,
        uplink_uid: DeviceUid,
        secret: [u8; 32],
        name: impl Into<String>,
    ) -> Self {
        Self {
            controller,
            uplink_uid,
            secret,
            controller_key: None,
            name: name.into(),
            application: String::new(),
            version: String::new(),
            host: String::new(),
            port: PROXY_PORT,
        }
    }

    /// A fresh X25519 secret key for [`secret`](Self::secret), from the
    /// host's entropy source.
    pub fn generate_secret() -> io::Result<[u8; 32]> {
        let mut secret = [0u8; 32];
        getrandom::getrandom(&mut secret).map_err(|e| io::Error::other(e.to_string()))?;
        Ok(secret)
    }

    /// This driver's public key, which the controller approves.
    pub fn public_key(&self) -> [u8; 32] {
        crypto::public_key(&self.secret)
    }

    /// A public key's fingerprint, as both sides show it for an installer
    /// to compare: the first 8 bytes of its SHA-256 as four groups of four
    /// lowercase hex digits, such as `"67ca 2ffd 6fe9 efab"`.
    pub fn fingerprint(key: &[u8; 32]) -> String {
        crypto::fingerprint(key)
    }

    /// The `PAIR_REQUEST` payload, `None` when a field is out of its
    /// bounds or holds a character outside printable Latin-1.
    fn pair_request(&self) -> Option<Vec<u8>> {
        let fields = [
            (&self.name, 1, 32),
            (&self.application, 0, 32),
            (&self.version, 0, 16),
            (&self.host, 0, 32),
        ];
        let mut payload = vec![link::sub::PAIR_REQUEST, link::VERSION];
        payload.extend_from_slice(&self.public_key());
        for (field, min, max) in fields {
            let latin1 = field.chars().map(latin1).collect::<Option<Vec<u8>>>()?;
            if !(min..=max).contains(&latin1.len()) {
                return None;
            }
            payload.push(latin1.len() as u8);
            payload.extend_from_slice(&latin1);
        }
        Some(payload)
    }

    /// The link this configuration makes for `driver`, `None` when the
    /// pairing request is invalid or the pinned key makes no pairing key.
    fn link(&self, driver: DeviceUid) -> Option<Link> {
        Link::new(
            self.secret,
            self.controller_key,
            self.pair_request()?,
            driver,
            self.uplink_uid,
            self.controller,
        )
    }

    /// Whether this configuration makes a link for `driver`.
    pub(crate) fn valid_for(&self, driver: DeviceUid) -> bool {
        self.link(driver).is_some()
    }
}

/// How a controller answered a pairing request (`PAIR_STATUS`), short of
/// approving it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProxyPairStatus(pub u8);

impl ProxyPairStatus {
    /// Waiting for an installer to approve it on the controller.
    pub const WAITING: Self = Self(1);
    /// An installer rejected it. The controller ignores this key for an
    /// hour.
    pub const REJECTED: Self = Self(2);
    /// The controller's proxy is switched off.
    pub const PROXY_OFF: Self = Self(3);
    /// The controller holds as many pairings as it can.
    pub const FULL: Self = Self(4);
    /// The controller speaks another version of the proxy. Pairing stops.
    pub const UNKNOWN_VERSION: Self = Self(5);
}

/// How a controller answered a join (`RESULT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProxyResult(pub u8);

impl ProxyResult {
    /// Joined.
    pub const JOINED: Self = Self(0);
    /// The proof was wrong: the pairing key is not the controller's.
    pub const BAD_PROOF: Self = Self(1);
    /// The controller's proxy is switched off.
    pub const PROXY_OFF: Self = Self(2);
    /// The controller refuses this client's uid: it is one of the
    /// controller's own, a unit's on its mesh, or another driver's joined
    /// from elsewhere.
    pub const UID_REFUSED: Self = Self(3);
    /// The controller has no session for this client, as after it
    /// restarted.
    pub const NOT_JOINED: Self = Self(4);
    /// The controller speaks another version of the proxy.
    pub const UNKNOWN_VERSION: Self = Self(5);
    /// The controller has no pairing with this driver's key, or revoked
    /// it. The client asks to pair again with the same key.
    pub const NOT_PAIRED: Self = Self(6);
    /// The controller holds as many drivers joined as it can. The client
    /// joins again after 60 s.
    pub const FULL: Self = Self(7);
}

/// Where a client's join to a controller's driver proxy stands
/// ([`EventHandler::on_proxy_join_status`](crate::EventHandler::on_proxy_join_status)).
///
/// Until a controller key is pinned, or after the controller revoked the
/// pairing, the client asks to pair: every 5 s, every 60 s once the
/// controller refused, and for 10 minutes at most
/// ([`Remote::proxy_pair`](crate::Remote::proxy_pair) asks again).
///
/// Paired but not joined, the client joins again: at once after a session
/// ends, and 10, 20, 40 and then every 60 s after a join to the same
/// address failed. A join to the controller's new address, started by its
/// hello while a session holds, reports only its success: anyone can send
/// that hello.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProxyJoinStatus {
    /// Joined, the controller having proven the key. The session lasts while
    /// frames keep coming within `lease` each way.
    Joined {
        /// How long the session lasts without a frame.
        lease: Duration,
    },
    /// The controller refused the join, or ended the session.
    Refused(ProxyResult),
    /// The controller did not answer a join, or a first pairing request,
    /// within 10 s.
    NoAnswer,
    /// Nothing came from the controller for the lease: the session is over.
    LeaseExpired,
    /// The controller ended the session (`LEAVE`).
    Left,
    /// The controller answered a pairing request without approving it.
    Pairing(ProxyPairStatus),
    /// The controller approved this driver's key. Keep `controller_key` as
    /// [`ProxyConfig::controller_key`]: the client joins with it now, and
    /// from then on.
    Paired {
        /// The controller's public key.
        controller_key: [u8; 32],
    },
    /// Pairing stopped unapproved: after 10 minutes, or on
    /// [`ProxyPairStatus::UNKNOWN_VERSION`].
    PairingExpired,
    /// A key under the controller's uplink uid that is not the pinned one,
    /// in its announcement or in an approval, which is not taken. A
    /// controller reset to its factory settings has a new key, and pairing
    /// with it needs the pinned one cleared.
    KeyMismatch {
        /// The key the controller showed.
        controller_key: [u8; 32],
    },
    /// The controller announced a version of the proxy this client does not
    /// speak: it needs an update.
    Outdated,
}

/// A fresh join nonce, `None` when the host has no entropy to give.
fn nonce() -> Option<crypto::JoinNonce> {
    let mut n = [0u8; 16];
    getrandom::getrandom(&mut n).ok()?;
    Some(n)
}

/// The proxy side of a running client: its hold on the proxy socket, what
/// arrives there, and its link.
pub(super) struct Peer {
    socket: ProxySocket,
    inbox: Mutex<Receiver<Datagram>>,
    link: Mutex<Link>,
    /// The mesh preset changes waiting for the controller's answer.
    preset_asks: Asks,
}

impl Peer {
    /// Opens the proxy port for `config`, as `driver`, sharing it with the
    /// process's other peers on that port.
    pub(super) fn open(config: &ProxyConfig, driver: DeviceUid) -> io::Result<Self> {
        let link = config
            .link(driver)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let (socket, inbox) = ProxySocket::open(config.port)?;
        Ok(Self {
            socket,
            inbox: Mutex::new(inbox),
            link: Mutex::new(link),
            preset_asks: Asks::default(),
        })
    }

    /// The controller's public key: the pinned one, or else the one its
    /// announcement gave.
    pub(super) fn controller_key(&self) -> Option<[u8; 32]> {
        lock(&self.link).controller_key()
    }

    /// Starts pairing again after it stopped unapproved.
    pub(super) fn pair_again(&self) {
        lock(&self.link).pair_again(Instant::now());
    }

    /// The controller's uid on its mesh, once it has said.
    pub(super) fn mesh_uid(&self) -> Option<DeviceUid> {
        lock(&self.link).mesh_uid()
    }

    /// Whether a session is up.
    pub(super) fn joined(&self) -> bool {
        lock(&self.link).joined()
    }

    /// Sends the `PROXY` frame `payload` to the controller, sealed:
    /// whether a session was up to send it on and the send went.
    pub(super) fn send_proxy(&self, payload: &[u8]) -> bool {
        let sealed = lock(&self.link).seal_proxy(payload);
        sealed.is_ok_and(|(address, datagram)| self.socket.send_to(&datagram, address).is_ok())
    }

    /// Ends the session, telling the controller.
    pub(super) fn leave(&self) {
        let leave = lock(&self.link).leave();
        if let Some((address, datagram)) = leave {
            let _ = self.socket.send_to(&datagram, address);
        }
    }
}

impl Wrap for Peer {
    /// Seals a frame for the controller and sends it there.
    fn send(&self, frame: &[u8]) -> Result<usize, SendError> {
        let (address, datagram) = lock(&self.link).seal(frame)?;
        Ok(self.socket.send_to(&datagram, address)?)
    }
}

impl Shared {
    /// Carries out what the link asked.
    fn carry_out(&self, peer: &Peer, outs: Vec<Out>) {
        let mut joined = false;
        for out in outs {
            match out {
                Out::Send(address, datagram) => {
                    let _ = peer.socket.send_to(&datagram, address);
                }
                Out::Status(status) => {
                    joined |= matches!(status, ProxyJoinStatus::Joined { .. });
                    self.handler.on_proxy_join_status(status);
                }
                Out::Frame(from, frame) => {
                    let _ = self.process_datagram_on(&frame, from, None);
                }
                Out::Preview(from, answer) => self.preview_answer(from, answer),
                Out::Preset(report) => self
                    .handler
                    .on_proxy_mesh_preset(report.preset, &report.outputs),
                Out::PresetResult(asked, status) => peer.preset_asks.answer(asked, status),
            }
        }
        // A new session: the mesh learns of this client and is asked for
        // everything, as on a flat network at start, and the controller for
        // every preview open.
        if joined {
            self.announce();
            let _ = self.discover();
            self.pull_previews(peer, Instant::now(), true);
        }
    }

    /// Takes what arrives on the proxy socket until the client is closing.
    pub(super) fn proxy_loop(&self, peer: &Peer) {
        let inbox = lock(&peer.inbox);
        while !self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            match inbox.recv_timeout(Duration::from_millis(500)) {
                Ok((from, datagram)) => {
                    let outs = lock(&peer.link).receive(from, &datagram, Instant::now());
                    self.carry_out(peer, outs);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// What the link has due: timeouts, an expired lease, a join again.
    pub(super) fn proxy_tick(&self, peer: &Peer, now: Instant) {
        let outs = lock(&peer.link).tick(now, nonce);
        self.carry_out(peer, outs);
        self.pull_previews(peer, now, false);
    }

    /// Takes a datagram the mesh ports overheard: only a hello from the
    /// pinned controller, which may say it moved, and its announcement.
    pub(super) fn proxy_overheard(&self, peer: &Peer, data: &[u8], from: Ipv4Addr) {
        if FrameHeader::parse(data).is_none() {
            return;
        }
        let outs = lock(&peer.link).overheard(from, data, Instant::now(), nonce);
        self.carry_out(peer, outs);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod socket_tests;
#[cfg(test)]
mod tests;
