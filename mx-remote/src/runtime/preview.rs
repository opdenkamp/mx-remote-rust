// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Receiving a OneIP unit's live preview.
//!
//! A unit's video processor sends its output's preview all the time, unasked,
//! as RFC 2435 RTP/JPEG to the group the unit reports on
//! [`V2IP_PREVIEW_PORT`]. One receiver per unit takes it for every handle
//! open on that unit: it joins the group when the first handle opens,
//! follows the group the unit reports, and leaves when the last handle
//! closes.
//!
//! Each receiver has a thread of its own, which opens the socket, so a
//! handle opens and the unit's reports apply without waiting on the network.

use std::collections::HashMap;
#[cfg(feature = "proxy")]
use std::net::SocketAddr;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

#[cfg(any(feature = "auth", feature = "proxy"))]
use crate::preview_cipher::PreviewCipher;
#[cfg(feature = "proxy")]
use crate::wire::open_relay;
use crate::wire::{
    build_privacy_request, is_timeout, op, open_preview, Addressee, DeviceUid, RtpJpegAssembler,
    V2IP_PREVIEW_PORT,
};

#[cfg(feature = "proxy")]
use super::proxy::{preview_close, preview_open, Peer, PreviewAnswer};
use super::{lock, ControlError, Remote, Shared};

/// How long the thread waits on its socket, or for a change while it has
/// none, before looking again whether it is wanted.
const POLL: Duration = Duration::from_millis(250);

/// How long a join that failed waits before it is tried again.
const JOIN_RETRY: Duration = Duration::from_secs(1);

/// The largest datagram read whole, well above any packet a unit sends.
const DATAGRAM_MAX: usize = 65_536;

/// The RTP header's extension bit.
const EXTENSION: u8 = 0x10;

/// How often a preview through a driver proxy is asked for again: the
/// controller stops relaying 15 s after the last ask.
#[cfg(feature = "proxy")]
const PULL: Duration = Duration::from_secs(5);

/// How long a preview through a driver proxy waits for the controller's
/// first answer before it counts as refused.
#[cfg(feature = "proxy")]
const NO_ANSWER: Duration = Duration::from_secs(2);

/// Why a preview through a driver proxy that the controller never answered
/// is not taken.
#[cfg(feature = "proxy")]
const NOT_ANSWERED: &str = "the controller did not answer";

/// The longest a [`V2ipPreview::frames`] iteration waits by default.
pub const V2IP_PREVIEW_IDLE: Duration = Duration::from_secs(3);

/// One picture of a unit's live preview.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipPreviewFrame {
    /// The JPEG file.
    pub jpeg: Arc<[u8]>,
    /// Its width in pixels.
    pub width: u16,
    /// Its height in pixels.
    pub height: u16,
    /// Its number among the pictures this unit's receiver put together,
    /// from 1, counting on across a change of group.
    pub count: u64,
    /// The RTP timestamp its packets carried, on the unit's 90 kHz clock.
    pub rtp_timestamp: u32,
    /// When its last packet arrived.
    pub received: Instant,
}

/// Where a [`V2ipPreview`] stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum V2ipPreviewState {
    /// The unit reports no preview group.
    NoGroup,
    /// The unit has not reported how its preview is encrypted since it may
    /// have restarted, and no picture in the clear arrived since the group
    /// was joined. Packets that may be encrypted are not taken meanwhile.
    ///
    /// Through a driver proxy: the controller has not answered yet, or has
    /// no key for the preview yet.
    Pending,
    /// Joined to the group, with no whole picture since it was joined.
    Waiting,
    /// A whole picture arrived since the group was joined.
    Receiving,
    /// The preview is encrypted under no mesh key this client holds, or
    /// this client was built without frame authentication, so its packets
    /// are not taken. Through a driver proxy: the controller serves no
    /// preview of the unit, or never answered.
    /// [`V2ipPreview::undecryptable_reason`] says which.
    Undecryptable,
    /// The handle, or the client, was closed.
    Closed,
}

/// What the unit's packets need before they are put together.
#[derive(Clone)]
pub(super) enum Mode {
    /// Not reported: those without an RTP header extension are in the
    /// clear, and those with one are not taken.
    ///
    /// A unit with no encoder that sends its preview in the clear never
    /// reports, while an encrypted packet always carries its IV counter in
    /// an extension. That a clear packet never carries one is the
    /// firmware's documented size of it, 12 + 8 + 1400 bytes, not a rule
    /// it states.
    Unreported,
    /// Nothing: they are sent in the clear.
    Clear,
    /// A key this client does not have, for this reason: they are not
    /// taken.
    Undecryptable(&'static str),
    /// Decrypting.
    #[cfg(any(feature = "auth", feature = "proxy"))]
    Encrypted(Box<PreviewCipher>),
    /// Through a driver proxy, not answered yet, or answered with no key
    /// yet: they are not taken.
    #[cfg(feature = "proxy")]
    Asking,
    /// Through a driver proxy, served by the controller not at all, for
    /// this reason: they are not taken.
    #[cfg(feature = "proxy")]
    Refused(&'static str),
}

/// The group a receiver is to be joined to, and the interface it joins on;
/// or, through a driver proxy that relays the preview, the controller it
/// comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Wanted {
    pub(super) group: Option<Ipv4Addr>,
    pub(super) port: u16,
    pub(super) local_ip: Option<Ipv4Addr>,
    pub(super) interface: Option<String>,
    pub(super) relayed_by: Option<Ipv4Addr>,
}

/// A preview asked for through a driver proxy.
#[cfg(feature = "proxy")]
struct Ask {
    /// The socket the controller relays the preview to, `None` when none
    /// could be opened: the controller is then asked for the key alone.
    relay: Option<Arc<UdpSocket>>,
    /// When the next `PREVIEW_OPEN` goes.
    next: Instant,
    /// When the oldest `PREVIEW_OPEN` still unanswered went.
    asked: Option<Instant>,
    /// The controller's answer, and its address.
    answer: Option<(Ipv4Addr, PreviewAnswer)>,
}

type Callback = Arc<dyn Fn(&V2ipPreviewFrame) + Send + Sync>;

struct Inner {
    wanted: Wanted,
    /// Counts every change of `wanted`, so a socket opened for an earlier
    /// one, or a datagram read from it, is told apart.
    generation: u64,
    /// The socket, and the generation it was opened for.
    socket: Option<(u64, Arc<UdpSocket>)>,
    mode: Mode,
    assembler: RtpJpegAssembler,
    frame: Option<V2ipPreviewFrame>,
    count: u64,
    joined_at: Option<Instant>,
    last_datagram: Option<Instant>,
    /// Whether a whole picture arrived since the group was joined.
    received: bool,
    handles: usize,
    next_handle: u64,
    callbacks: Vec<(u64, Callback)>,
    stopped: bool,
    #[cfg(feature = "proxy")]
    ask: Option<Ask>,
}

/// The receiver of one unit's preview.
pub(super) struct Receiver {
    device: DeviceUid,
    inner: Mutex<Inner>,
    /// Woken by a new picture, a change of what is wanted, and a close.
    changed: Condvar,
    /// Called when the last handle closes.
    on_last_close: Option<Box<dyn Fn() + Send + Sync>>,
}

/// The receivers, by unit. One no handle holds is stopped, and its entry
/// dead.
pub(super) type Receivers = Mutex<HashMap<DeviceUid, Weak<Receiver>>>;

impl Receiver {
    fn new(device: DeviceUid) -> Self {
        Self {
            device,
            inner: Mutex::new(Inner {
                wanted: Wanted::default(),
                generation: 0,
                socket: None,
                mode: Mode::Unreported,
                assembler: RtpJpegAssembler::new(),
                frame: None,
                count: 0,
                joined_at: None,
                last_datagram: None,
                received: false,
                handles: 0,
                next_handle: 0,
                callbacks: Vec::new(),
                stopped: false,
                #[cfg(feature = "proxy")]
                ask: None,
            }),
            changed: Condvar::new(),
            on_last_close: None,
        }
    }

    /// A receiver for a preview asked for through a driver proxy, relayed
    /// to `relay` when the controller relays it, calling `on_last_close`
    /// when its last handle closes.
    #[cfg(feature = "proxy")]
    fn asking(
        device: DeviceUid,
        relay: Option<UdpSocket>,
        on_last_close: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        let mut receiver = Self::new(device);
        let g = receiver.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        g.mode = Mode::Asking;
        g.ask = Some(Ask {
            relay: relay.map(Arc::new),
            next: Instant::now(),
            asked: None,
            answer: None,
        });
        receiver.on_last_close = Some(on_last_close);
        receiver
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    fn wait<'g>(&self, guard: MutexGuard<'g, Inner>, timeout: Duration) -> MutexGuard<'g, Inner> {
        self.changed
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|e| e.into_inner())
            .0
    }

    /// Applies what the unit last reported and the interface to join on;
    /// `reported` when the unit's privacy report changed.
    ///
    /// A different group or interface is a new join: the socket is dropped
    /// at once, and the pictures held go on being offered until a newer one
    /// arrives. A changed privacy report, and a new join, wait for a whole
    /// picture under it before the preview counts as receiving again.
    pub(super) fn apply(&self, wanted: Wanted, mode: Mode, reported: bool) {
        let mut g = self.lock();
        if g.wanted != wanted {
            // A relayed preview needs no join: its socket is open already.
            let relayed = wanted.relayed_by.is_some();
            g.wanted = wanted;
            g.generation += 1;
            g.socket = None;
            g.assembler = RtpJpegAssembler::new();
            g.joined_at = relayed.then(Instant::now);
            g.last_datagram = None;
            g.received = false;
        }
        if reported {
            g.received = false;
        }
        g.mode = mode;
        drop(g);
        self.changed.notify_all();
    }

    /// Stops the receiver, for the client closing.
    pub(super) fn stop(&self) {
        let mut g = self.lock();
        g.stopped = true;
        g.socket = None;
        drop(g);
        self.changed.notify_all();
    }

    /// Keeps the socket in step with what is wanted and reads it, until
    /// the receiver stops.
    fn run(&self) {
        let mut buf = vec![0u8; DATAGRAM_MAX];
        loop {
            let g = self.lock();
            if g.stopped {
                return;
            }
            let generation = g.generation;
            #[cfg(feature = "proxy")]
            if let (Some(from), Some(relay)) = (
                g.wanted.relayed_by,
                g.ask.as_ref().and_then(|a| a.relay.clone()),
            ) {
                drop(g);
                match relay.recv_from(&mut buf) {
                    Ok((n, SocketAddr::V4(src))) if *src.ip() == from => {
                        self.take(&buf[..n], generation);
                    }
                    Ok(_) => {}
                    Err(e) if is_timeout(&e) => {}
                    Err(_) => std::thread::sleep(POLL),
                }
                continue;
            }
            match (&g.socket, &g.wanted.group) {
                (Some((opened, socket)), _) if *opened == generation => {
                    let socket = Arc::clone(socket);
                    drop(g);
                    match socket.recv(&mut buf) {
                        Ok(n) => self.take(&buf[..n], generation),
                        Err(e) if is_timeout(&e) => {}
                        Err(_) => std::thread::sleep(POLL),
                    }
                }
                (_, Some(group)) => {
                    let (group, wanted) = (*group, g.wanted.clone());
                    drop(g);
                    let opened = open_preview(
                        group,
                        wanted.port,
                        wanted.local_ip,
                        wanted.interface.as_deref(),
                        POLL,
                    );
                    let mut g = self.lock();
                    match opened {
                        Ok(socket) if g.generation == generation && !g.stopped => {
                            g.socket = Some((generation, Arc::new(socket)));
                            g.joined_at = Some(Instant::now());
                        }
                        Ok(_) => {}
                        Err(_) => drop(self.wait(g, JOIN_RETRY)),
                    }
                }
                (_, None) => drop(self.wait(g, POLL)),
            }
        }
    }

    /// Takes one datagram read from the socket of `generation`.
    fn take(&self, data: &[u8], generation: u64) {
        let mut g = self.lock();
        if g.stopped || g.generation != generation {
            return;
        }
        let now = Instant::now();
        let inner = &mut *g;
        inner.last_datagram = Some(now);
        let jpeg = match &inner.mode {
            Mode::Undecryptable(_) => None,
            #[cfg(feature = "proxy")]
            Mode::Asking | Mode::Refused(_) => None,
            Mode::Unreported if data.first().is_some_and(|b| b & EXTENSION != 0) => None,
            Mode::Unreported | Mode::Clear => inner.assembler.push(data),
            #[cfg(any(feature = "auth", feature = "proxy"))]
            Mode::Encrypted(cipher) => {
                let mut packet = data.to_vec();
                if cipher.decrypt_packet(&mut packet) {
                    inner.assembler.push(&packet)
                } else {
                    None
                }
            }
        };
        let Some(jpeg) = jpeg else {
            return;
        };
        inner.count += 1;
        let frame = V2ipPreviewFrame {
            jpeg: jpeg.jpeg.into(),
            width: jpeg.width,
            height: jpeg.height,
            count: inner.count,
            rtp_timestamp: jpeg.rtp_timestamp,
            received: now,
        };
        inner.frame = Some(frame.clone());
        inner.received = true;
        let callbacks: Vec<_> = inner.callbacks.iter().map(|(_, c)| Arc::clone(c)).collect();
        drop(g);
        self.changed.notify_all();
        for callback in callbacks {
            callback(&frame);
        }
    }
}

/// An open live preview of one OneIP unit, from
/// [`Remote::open_v2ip_preview`].
///
/// It holds the unit's newest picture, however old, and offers the ones
/// after it as they arrive. Closing it, or dropping it, leaves the group
/// once no other handle on the unit is open.
pub struct V2ipPreview {
    receiver: Arc<Receiver>,
    id: u64,
    closed: AtomicBool,
}

impl V2ipPreview {
    /// The unit.
    pub fn device(&self) -> DeviceUid {
        self.receiver.device
    }

    /// The group the unit reports its preview on, `None` while it reports
    /// none, and through a driver proxy that relays it.
    pub fn group(&self) -> Option<Ipv4Addr> {
        self.receiver.lock().wanted.group
    }

    /// Where the handle stands.
    pub fn state(&self) -> V2ipPreviewState {
        let g = self.receiver.lock();
        if self.closed.load(Ordering::SeqCst) || g.stopped {
            return V2ipPreviewState::Closed;
        }
        #[cfg(feature = "proxy")]
        match g.mode {
            Mode::Refused(_) => return V2ipPreviewState::Undecryptable,
            Mode::Asking => return V2ipPreviewState::Pending,
            _ => {}
        }
        if g.wanted.group.is_none() && g.wanted.relayed_by.is_none() {
            return V2ipPreviewState::NoGroup;
        }
        match g.mode {
            Mode::Undecryptable(_) => V2ipPreviewState::Undecryptable,
            _ if g.received => V2ipPreviewState::Receiving,
            Mode::Unreported => V2ipPreviewState::Pending,
            _ => V2ipPreviewState::Waiting,
        }
    }

    /// Why the preview is [`V2ipPreviewState::Undecryptable`], `None` while
    /// it is not.
    pub fn undecryptable_reason(&self) -> Option<&'static str> {
        match self.receiver.lock().mode {
            Mode::Undecryptable(why) => Some(why),
            #[cfg(feature = "proxy")]
            Mode::Refused(why) => Some(why),
            _ => None,
        }
    }

    /// The newest picture, however old; whether it is recent enough is the
    /// caller's to judge from its [`received`](V2ipPreviewFrame::received).
    pub fn frame(&self) -> Option<V2ipPreviewFrame> {
        self.receiver.lock().frame.clone()
    }

    /// When the group was last joined, `None` while it is not. Through a
    /// driver proxy that relays the preview, when the controller said it
    /// relays it.
    pub fn joined_at(&self) -> Option<Instant> {
        self.receiver.lock().joined_at
    }

    /// When a datagram last arrived on the group since it was joined,
    /// whether or not it made a picture. A group joined long ago with none
    /// is one the network does not deliver.
    pub fn last_datagram(&self) -> Option<Instant> {
        self.receiver.lock().last_datagram
    }

    /// Waits up to `timeout` for a picture whose
    /// [`count`](V2ipPreviewFrame::count) is above `after`, and gives the
    /// newest such. `None` once the time is up, or the handle is closed.
    pub fn next_frame(&self, after: u64, timeout: Duration) -> Option<V2ipPreviewFrame> {
        let deadline = Instant::now() + timeout;
        let mut g = self.receiver.lock();
        loop {
            if self.closed.load(Ordering::SeqCst) || g.stopped {
                return None;
            }
            if let Some(frame) = g.frame.as_ref().filter(|f| f.count > after) {
                return Some(frame.clone());
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            g = self.receiver.wait(g, left);
        }
    }

    /// The pictures from here on, each newer than the one before it,
    /// starting with the one held. A reader slower than the unit skips to
    /// the newest. It ends once `idle` passes with no new picture, and when
    /// the handle is closed.
    pub fn frames(&self, idle: Duration) -> V2ipPreviewFrames<'_> {
        V2ipPreviewFrames {
            preview: self,
            idle,
            after: 0,
        }
    }

    /// Closes the handle. Closing it again does nothing.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut g = self.receiver.lock();
        g.callbacks.retain(|(id, _)| *id != self.id);
        g.handles -= 1;
        let last = g.handles == 0;
        if last {
            g.stopped = true;
            g.socket = None;
        }
        drop(g);
        self.receiver.changed.notify_all();
        if let Some(on_last_close) = self.receiver.on_last_close.as_ref().filter(|_| last) {
            on_last_close();
        }
    }
}

impl Drop for V2ipPreview {
    fn drop(&mut self) {
        self.close();
    }
}

impl core::fmt::Debug for V2ipPreview {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("V2ipPreview")
            .field("device", &self.receiver.device)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

/// The pictures of a [`V2ipPreview`], from [`V2ipPreview::frames`].
pub struct V2ipPreviewFrames<'a> {
    preview: &'a V2ipPreview,
    idle: Duration,
    after: u64,
}

impl Iterator for V2ipPreviewFrames<'_> {
    type Item = V2ipPreviewFrame;

    fn next(&mut self) -> Option<V2ipPreviewFrame> {
        let frame = self.preview.next_frame(self.after, self.idle)?;
        self.after = frame.count;
        Some(frame)
    }
}

impl Remote {
    /// Opens `unit`'s live preview: joins the group the unit reports and
    /// puts its pictures together, decrypting them under the mesh key the
    /// unit names when it encrypts them.
    ///
    /// A unit that has not reported how it encrypts its preview is asked.
    ///
    /// On Unix the socket takes only the unit's group. Elsewhere, as on
    /// Windows, it takes every group joined on the port, and nothing checks
    /// a packet's RTP SSRC, so two units open at once mix their packets.
    ///
    /// Every handle open on a unit shares one receiver. Refused for a
    /// device that is not a OneIP unit.
    ///
    /// In peer mode (`Config::proxy`, with the `proxy` feature) the
    /// controller is asked for the preview instead, every 5 s while a handle
    /// is open: it answers with the key, and with the group to join or with
    /// the preview relayed to this client. A controller that does not answer
    /// within 2 s serves no preview.
    pub fn open_v2ip_preview(&self, unit: DeviceUid) -> Result<V2ipPreview, ControlError> {
        self.open_preview(unit, None)
    }

    /// [`Remote::open_v2ip_preview`], calling `on_frame` with each picture
    /// as it arrives, on the receiver's thread. It holds up the receiver
    /// while it runs.
    pub fn open_v2ip_preview_with(
        &self,
        unit: DeviceUid,
        on_frame: impl Fn(&V2ipPreviewFrame) + Send + Sync + 'static,
    ) -> Result<V2ipPreview, ControlError> {
        self.open_preview(unit, Some(Arc::new(on_frame)))
    }

    fn open_preview(
        &self,
        unit: DeviceUid,
        on_frame: Option<Callback>,
    ) -> Result<V2ipPreview, ControlError> {
        self.shared.read(|state| {
            let device = state
                .device(unit)
                .ok_or(ControlError::UnknownDevice(unit))?;
            if device.is_v2ip() {
                Ok(())
            } else {
                Err(ControlError::Unsupported("the device is not a OneIP unit"))
            }
        })?;
        let (receiver, id) = {
            let mut receivers = lock(&self.shared.previews);
            let live = receivers
                .get(&unit)
                .and_then(Weak::upgrade)
                .filter(|r| !r.lock().stopped);
            let receiver = match live {
                Some(receiver) => receiver,
                None => {
                    let receiver = Arc::new(self.receiver_for(unit));
                    let running = Arc::clone(&receiver);
                    std::thread::Builder::new()
                        .name("mxr-preview".to_owned())
                        .spawn(move || running.run())
                        .map_err(|_| {
                            ControlError::Unsupported("no thread could be started to receive it")
                        })?;
                    receivers.insert(unit, Arc::downgrade(&receiver));
                    receiver
                }
            };
            let mut g = receiver.lock();
            g.handles += 1;
            g.next_handle += 1;
            let id = g.next_handle;
            if let Some(on_frame) = on_frame {
                g.callbacks.push((id, on_frame));
            }
            drop(g);
            (receiver, id)
        };
        #[cfg(feature = "proxy")]
        if self.shared.through_proxy {
            if let Some(peer) = self.shared.peer() {
                self.shared
                    .pull_preview(&peer, &receiver, Instant::now(), true);
            }
            return Ok(V2ipPreview {
                receiver,
                id,
                closed: AtomicBool::new(false),
            });
        }
        self.shared.refresh_preview(unit, false);
        if self.v2ip_privacy(unit).is_none() {
            // An encrypting unit answers at once, where its next report
            // could be a minute away. A send that fails leaves the next
            // report to settle it.
            let _ = self.shared.command(|state| {
                let d = super::control::device_of(state, unit)?;
                Ok(super::control::Command::new(
                    Addressee::device(d),
                    op::V2IP_PRIVACY,
                    build_privacy_request(unit),
                ))
            });
        }
        Ok(V2ipPreview {
            receiver,
            id,
            closed: AtomicBool::new(false),
        })
    }
}

impl Remote {
    /// A new receiver for `unit`: in peer mode one that asks the controller,
    /// with a socket of its own for the controller to relay to where one
    /// opens.
    fn receiver_for(&self, unit: DeviceUid) -> Receiver {
        #[cfg(feature = "proxy")]
        if self.shared.through_proxy {
            // The controller is reached by the host's routes, not by the
            // interface selected.
            let address = lock(&self.shared.network)
                .selected_address()
                .unwrap_or(Ipv4Addr::UNSPECIFIED);
            let relay = open_relay(address, POLL).ok();
            let shared = Arc::downgrade(&self.shared);
            let on_last_close = Box::new(move || {
                let peer = shared.upgrade().and_then(|s| s.peer());
                if let Some(peer) = peer {
                    peer.send_proxy(&preview_close(unit));
                }
            });
            return Receiver::asking(unit, relay, on_last_close);
        }
        Receiver::new(unit)
    }
}

impl Shared {
    /// The receivers running.
    fn preview_receivers(&self) -> Vec<Arc<Receiver>> {
        lock(&self.previews)
            .values()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// Brings `unit`'s receiver, if one runs, in step with what the unit
    /// reports; `reported` when its privacy report changed.
    pub(super) fn refresh_preview(&self, unit: DeviceUid, reported: bool) {
        let receiver = lock(&self.previews).get(&unit).and_then(Weak::upgrade);
        #[cfg(feature = "proxy")]
        if self.through_proxy {
            if let Some(receiver) = receiver {
                self.reask_preview(&receiver, reported);
            }
            return;
        }
        if let Some(receiver) = receiver {
            let (wanted, mode) = self.preview_wanted(unit);
            receiver.apply(wanted, mode, reported);
        }
    }

    /// Brings every receiver in step, for a change that may touch any.
    pub(super) fn refresh_previews(&self) {
        for receiver in self.preview_receivers() {
            #[cfg(feature = "proxy")]
            if self.through_proxy {
                self.reapply_answer(&receiver);
                continue;
            }
            let (wanted, mode) = self.preview_wanted(receiver.device);
            receiver.apply(wanted, mode, false);
        }
    }

    /// Stops every receiver, for the client closing.
    pub(super) fn stop_previews(&self) {
        for receiver in self.preview_receivers() {
            receiver.stop();
        }
    }

    /// The group `unit` reports, the interface to join it on, and what its
    /// packets need.
    fn preview_wanted(&self, unit: DeviceUid) -> (Wanted, Mode) {
        let (group, privacy) = self.read(|state| {
            state.device(unit).map_or((None, None), |d| {
                (
                    d.v2ip_preview,
                    d.v2ip_privacy.map(|_| d.v2ip_preview_privacy),
                )
            })
        });
        let mode = match privacy {
            None => Mode::Unreported,
            Some(Some(stream)) if stream.on => self.preview_mode(&stream),
            Some(_) => Mode::Clear,
        };
        let network = lock(&self.network);
        let wanted = Wanted {
            group,
            port: V2IP_PREVIEW_PORT,
            local_ip: network.local_ip,
            interface: network.interface.clone(),
            relayed_by: None,
        };
        (wanted, mode)
    }

    #[cfg(feature = "auth")]
    fn preview_mode(&self, stream: &crate::types::V2ipPrivacyStream) -> Mode {
        match self.preview_cipher(stream) {
            Ok(cipher) => Mode::Encrypted(Box::new(cipher)),
            Err(ControlError::Unsupported(why)) => Mode::Undecryptable(why),
            Err(_) => Mode::Undecryptable("no cipher could be made"),
        }
    }

    #[cfg(not(feature = "auth"))]
    fn preview_mode(&self, _stream: &crate::types::V2ipPrivacyStream) -> Mode {
        Mode::Undecryptable("this client is built without frame authentication")
    }
}

/// A preview through a driver proxy: asking the controller, and taking its
/// answers.
#[cfg(feature = "proxy")]
impl Shared {
    /// Asks for every open preview whose ask is due at `now`, or for every
    /// one with `all`, as when a session is joined.
    pub(super) fn pull_previews(&self, peer: &Peer, now: Instant, all: bool) {
        for receiver in self.preview_receivers() {
            self.pull_preview(peer, &receiver, now, all);
        }
    }

    /// Sends `receiver`'s `PREVIEW_OPEN` if it is due at `now`, or with
    /// `force`; and counts a preview the controller never answered within
    /// [`NO_ANSWER`] as refused, while it goes on asking.
    fn pull_preview(&self, peer: &Peer, receiver: &Receiver, now: Instant, force: bool) {
        let port = {
            let mut g = receiver.lock();
            if g.stopped {
                return;
            }
            let Some(ask) = g.ask.as_ref() else {
                return;
            };
            let unanswered = ask.answer.is_none()
                && ask
                    .asked
                    .is_some_and(|at| now.saturating_duration_since(at) >= NO_ANSWER);
            let due = force || now >= ask.next;
            let port = ask
                .relay
                .as_ref()
                .and_then(|r| r.local_addr().ok())
                .map_or(0, |a| a.port());
            if unanswered && !matches!(g.mode, Mode::Refused(NOT_ANSWERED)) {
                g.mode = Mode::Refused(NOT_ANSWERED);
                drop(g);
                receiver.changed.notify_all();
            }
            if !due {
                return;
            }
            port
        };
        let sent = peer.send_proxy(&preview_open(receiver.device, port));
        let mut g = receiver.lock();
        if let Some(ask) = g.ask.as_mut().filter(|_| sent) {
            ask.next = now + PULL;
            ask.asked.get_or_insert(now);
        }
    }

    /// Takes the controller's answer, from `from`, for a preview open on
    /// its unit.
    pub(super) fn preview_answer(&self, from: Ipv4Addr, answer: PreviewAnswer) {
        let receiver = lock(&self.previews)
            .get(&answer.unit)
            .and_then(Weak::upgrade);
        let Some(receiver) = receiver else {
            return;
        };
        let Some((wanted, mode)) = self.answer_view(from, &answer) else {
            return;
        };
        let mut g = receiver.lock();
        let Some(ask) = g.ask.as_mut() else {
            return;
        };
        let rekeyed = ask.answer.map(|(_, held)| held.key) != Some(answer.key);
        ask.answer = Some((from, answer));
        ask.asked = None;
        if rekeyed {
            g.assembler = RtpJpegAssembler::new();
        }
        drop(g);
        receiver.apply(wanted, mode, rekeyed);
    }

    /// Asks for `receiver`'s preview again at once, for a unit whose report
    /// changed; `reported` when it was its privacy report. An answer whose
    /// key the report no longer names is dropped, and the preview waits for
    /// the next.
    fn reask_preview(&self, receiver: &Receiver, reported: bool) {
        if reported {
            let reported_key = self.read(|state| {
                state.device(receiver.device).and_then(|d| {
                    d.v2ip_privacy.map(|_| {
                        d.v2ip_preview_privacy
                            .filter(|s| s.on)
                            .map(|s| (s.key_id, s.key_generator, s.key_version, s.iv))
                    })
                })
            });
            let mut g = receiver.lock();
            let stale = g
                .ask
                .as_ref()
                .and_then(|a| a.answer)
                .is_some_and(|(_, held)| {
                    let held = held
                        .key
                        .map(|k| (k.key_id, k.key_generator, k.key_version, k.iv));
                    reported_key.is_some_and(|key| key != held)
                });
            if stale {
                if let Some(ask) = g.ask.as_mut() {
                    ask.answer = None;
                }
                g.mode = Mode::Asking;
                g.assembler = RtpJpegAssembler::new();
                g.received = false;
                drop(g);
                receiver.changed.notify_all();
            }
        }
        if let Some(peer) = self.peer() {
            self.pull_preview(&peer, receiver, Instant::now(), true);
        }
    }

    /// Applies the answer `receiver` holds again, for a change of the
    /// interface to join on.
    fn reapply_answer(&self, receiver: &Receiver) {
        let held = receiver.lock().ask.as_ref().and_then(|a| a.answer);
        if let Some((from, answer)) = held {
            if let Some((wanted, mode)) = self.answer_view(from, &answer) {
                receiver.apply(wanted, mode, false);
            }
        }
    }

    /// What `answer`, from the controller at `from`, wants joined and how
    /// the packets are taken; `None` for a status this client does not
    /// know, or status 0 without its key.
    fn answer_view(&self, from: Ipv4Addr, answer: &PreviewAnswer) -> Option<(Wanted, Mode)> {
        let mode = match answer.status {
            0 => {
                let k = answer.key?;
                Mode::Encrypted(Box::new(PreviewCipher::from_parts(
                    &k.stream_key,
                    k.iv,
                    k.full_id,
                )))
            }
            1 => Mode::Clear,
            2 => Mode::Refused("the controller does not know the unit"),
            3 => Mode::Asking,
            4 => Mode::Refused("the controller refused the preview"),
            5 => Mode::Refused("the controller serves as many previews as it can"),
            _ => return None,
        };
        let network = lock(&self.network);
        let mut wanted = Wanted {
            local_ip: network.local_ip,
            interface: network.interface.clone(),
            ..Wanted::default()
        };
        match answer.group {
            Some(_) if answer.relayed => wanted.relayed_by = Some(from),
            Some(group) => {
                wanted.group = Some(*group.ip());
                wanted.port = group.port();
            }
            None => {}
        }
        Some((wanted, mode))
    }
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
