// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Sending an overlay sync, and answering the units that take it.
//!
//! A sync announces what it copies and how many settings it has. Each unit
//! fetches the logo images, then asks the source for the settings it lacks,
//! once a second until it has them all, and takes none it did not ask for.
//! So the settings go out only in answer to a request, a few at a time: a
//! unit drops one that arrives while it is still writing earlier ones, and
//! asks for it again.
//!
//! While this client holds a sync it also announces itself as the mesh's
//! overlay sync manager. A unit that wakes from power save, or that is told
//! to pull, then asks this client for a new sync instead of the controller.
//!
//! A preview is a sync to one unit that the unit shows without storing,
//! until it is committed or reverted. Each previewing unit is answered from
//! its own content, beside the held sync, and fetches its images from a
//! server of its own, as the path a unit fetches from names no sync.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std::net::Ipv4Addr;

use crate::types::{
    OsdSyncContent, OsdSyncEntry, OsdSyncImage, OsdSyncReport, OsdSyncRequest, OsdSyncSlot,
    OsdSyncValue, OSD_PREVIEW_TIMEOUT_MAX, OSD_SETTINGS_ASKED, OSD_SYNC_FONT_MAX,
    OSD_SYNC_IMAGE_HEIGHT_MAX, OSD_SYNC_IMAGE_MAX, OSD_SYNC_IMAGE_WIDTH_MAX, OSD_SYNC_PERCENT_MAX,
    OSD_SYNC_RECORDS_MAX, OSD_SYNC_SLOTS, OSD_SYNC_TEXT_MAX,
};
use crate::wire::{
    build_osd_preview, build_osd_preview_sync, build_osd_report, build_osd_request,
    build_osd_setting, build_osd_sync, crc32, op, osd_preview, Addressee, DeviceFeature, DeviceUid,
    OsdSyncState, OsdSyncWhat,
};

use super::control::ControlError;
use super::logo_server::{Images, LogoServer};
use super::{lock, Remote, Shared, SHUTDOWN_POLL};

/// How many syncs of the held content a request may still name. Each unit
/// that asks for a new sync is sent one of its own; a request naming one
/// that has aged out is answered with another.
const SEQS_KEPT: usize = 64;

/// How many settings go out together, and the gap after them, which a unit
/// keeps up with.
const SETTINGS_PER_PASS: usize = 4;
const PASS_GAP: Duration = Duration::from_millis(14);

/// The bytes every PNG opens with, and where its header gives the size.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_IHDR_AT: usize = 12;

/// What this client sends and answers.
pub(super) struct OsdSender {
    held: Option<Held>,
    /// Each previewing unit's preview, until the unit reports it ended or
    /// this client commits, reverts or replaces it.
    previews: HashMap<DeviceUid, Preview>,
    next_seq: u16,
    queue: VecDeque<Pending>,
    server: Option<LogoServer>,
}

/// The sync this client holds.
struct Held {
    /// What it copies, with [`OsdSyncWhat::LOGO_SLOTS`] when it has images.
    what: OsdSyncWhat,
    entries: Arc<[OsdSyncEntry]>,
    slots: [OsdSyncSlot; OSD_SYNC_SLOTS],
    http_port: u16,
    /// The syncs sent of it, oldest first.
    seqs: VecDeque<u16>,
}

/// The preview one unit is sent.
struct Preview {
    seq: u16,
    entries: Arc<[OsdSyncEntry]>,
    /// The server of its images, when it has any.
    server: Option<LogoServer>,
}

/// A setting a unit asked for, not yet sent.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Pending {
    unit: DeviceUid,
    seq: u16,
    index: u16,
}

impl OsdSender {
    /// A sender numbering from the wall clock, so a restarted client does not
    /// reuse a recent number: requests and reports name a sync by its number,
    /// and a unit drops a sync repeating the last one's within two seconds.
    pub(super) fn new() -> Self {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        Self {
            held: None,
            previews: HashMap::new(),
            next_seq: (ms as u16).max(1),
            queue: VecDeque::new(),
            server: None,
        }
    }

    /// Whether a sync is held, which is when this client is the manager.
    pub(super) fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// The next sync's number. Zero means "no sync", so the count skips it.
    fn take_seq(&mut self) -> u16 {
        let seq = self.next_seq;
        self.next_seq = seq.wrapping_add(1).max(1);
        seq
    }

    /// The settings of `unit`'s sync `seq`: its preview's, or the held
    /// content's while a request may still name that sync.
    fn entries(&self, unit: DeviceUid, seq: u16) -> Option<&Arc<[OsdSyncEntry]>> {
        if let Some(preview) = self.previews.get(&unit).filter(|p| p.seq == seq) {
            return Some(&preview.entries);
        }
        self.held
            .as_ref()
            .filter(|h| h.seqs.contains(&seq))
            .map(|h| &h.entries)
    }

    /// Numbers a new sync of the held content, copying `what`, which is
    /// some of what the content copies.
    fn sync_frame(&mut self, target: DeviceUid, what: OsdSyncWhat) -> Option<(u16, Vec<u8>)> {
        let seq = self.take_seq();
        let held = self.held.as_mut()?;
        if held.seqs.len() == SEQS_KEPT {
            held.seqs.pop_front();
        }
        held.seqs.push_back(seq);
        let records = held.entries.len() as u16;
        let frame = build_osd_sync(seq, target, what, held.http_port, records, &held.slots);
        Some((seq, frame))
    }

    /// Replaces what is still to be sent to `unit` with the settings it
    /// lacks of sync `seq`.
    fn queue_missing(&mut self, unit: DeviceUid, request: &OsdSyncRequest) {
        let Some(records) = self.entries(unit, request.seq).map(|e| e.len() as u16) else {
            return;
        };
        self.queue.retain(|p| p.unit != unit);
        for index in 0..records {
            if request.is_missing(index) {
                self.queue.push_back(Pending {
                    unit,
                    seq: request.seq,
                    index,
                });
            }
        }
    }

    /// The next few settings to send, as their unit and frame.
    ///
    /// The units take turns: a unit's other settings go behind everyone
    /// else's each time one of its own is taken, so one asking for many does
    /// not hold the rest past the time a unit allows a sync.
    fn next_pass(&mut self) -> Vec<(DeviceUid, Vec<u8>)> {
        let mut pass = Vec::new();
        while pass.len() < SETTINGS_PER_PASS {
            let Some(p) = self.queue.pop_front() else {
                break;
            };
            let (theirs, others): (VecDeque<_>, VecDeque<_>) =
                self.queue.drain(..).partition(|q| q.unit == p.unit);
            self.queue = others;
            self.queue.extend(theirs);
            // A request for a sync since replaced, or aged out, is answered
            // no further: the unit asks again and gets a new sync.
            let Some(entries) = self.entries(p.unit, p.seq) else {
                continue;
            };
            let Some(entry) = entries.get(usize::from(p.index)) else {
                continue;
            };
            let records = entries.len() as u16;
            pass.push((
                p.unit,
                build_osd_setting(p.seq, p.unit, p.index, records, entry),
            ));
        }
        pass
    }
}

impl Shared {
    /// A unit addressed alone, by the endpoint it is heard by, as a unit
    /// sends an overlay frame meant for one unit.
    pub(super) fn addressee(&self, unit: DeviceUid) -> Option<Addressee> {
        let now = Instant::now();
        self.read(|state| {
            state
                .device(unit)
                .map(|d| Addressee::direct(d, d.direct_endpoints(now)))
        })
    }

    /// Answers the overlay sync requests a frame raised.
    ///
    /// One asking for a new sync is sent one of its own, copying what it
    /// asks for of what this client holds. One naming its preview, or a sync
    /// of the held content, has the settings it lacks queued, in place of
    /// what was still queued for it. One naming any other sync of this
    /// client's is sent a new sync the same way, since the unit can take no
    /// other.
    pub(super) fn answer_osd_requests(&self, requests: Vec<OsdSyncRequest>) {
        for request in requests {
            let unit = request.target;
            let Some(to) = self.addressee(unit) else {
                continue;
            };
            let sync = {
                let mut osd = lock(&self.osd);
                if request.seq != 0 && osd.entries(unit, request.seq).is_some() {
                    osd.queue_missing(unit, &request);
                    self.osd_queued.notify_one();
                    continue;
                }
                let Some(held) = &osd.held else {
                    continue;
                };
                let (held_what, current) = (held.what, held.seqs.contains(&request.seq));
                if request.seq != 0 && current {
                    osd.queue_missing(unit, &request);
                    self.osd_queued.notify_one();
                    None
                } else {
                    // A new sync copies what the request asks for, of what
                    // is held; a request asking for none of it gets none.
                    let what = request.what & held_what;
                    if what.is_empty() {
                        continue;
                    }
                    osd.sync_frame(unit, what)
                }
            };
            if let Some((_, frame)) = sync {
                let _ = self.send(&to, op::V2IP_OSD_SYNC, &frame);
            }
        }
    }

    /// Sends the next few settings units asked for, returning how many.
    pub(super) fn osd_pass(&self) -> usize {
        let pass = lock(&self.osd).next_pass();
        for (unit, frame) in &pass {
            if let Some(to) = self.addressee(*unit) {
                let _ = self.send(&to, op::V2IP_OSD_SYNC, frame);
            }
        }
        pass.len()
    }

    /// Sends settings as units ask for them, until the client is closing.
    pub(super) fn osd_loop(&self) {
        while !self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            if self.osd_pass() > 0 {
                std::thread::sleep(PASS_GAP);
                continue;
            }
            let osd = lock(&self.osd);
            if osd.queue.is_empty() {
                let _ = self.osd_queued.wait_timeout(osd, SHUTDOWN_POLL);
            }
        }
    }

    /// Drops each preview whose unit reported it ended: stored, failed or
    /// put back.
    pub(super) fn end_osd_previews(&self, reports: &[(DeviceUid, OsdSyncReport)]) {
        let ended = [
            OsdSyncState::DONE,
            OsdSyncState::FAILED,
            OsdSyncState::REVERTED,
        ];
        for (unit, report) in reports {
            if ended.contains(&report.state) {
                self.drop_osd_preview(*unit, Some(report.seq));
            }
        }
    }

    /// Drops `unit`'s preview, only that of sync `seq` when one is given,
    /// and stops serving its images.
    fn drop_osd_preview(&self, unit: DeviceUid, seq: Option<u16>) {
        let preview = {
            let mut osd = lock(&self.osd);
            match osd.previews.get(&unit) {
                Some(p) if seq.map_or(true, |seq| seq == p.seq) => osd.previews.remove(&unit),
                _ => None,
            }
        };
        // Its server is joined outside the lock.
        drop(preview);
    }

    /// Drops the held sync and stops serving its images.
    pub(super) fn drop_osd_sync(&self) -> bool {
        let (held, server) = {
            let mut osd = lock(&self.osd);
            (osd.held.take().is_some(), osd.server.take())
        };
        // Joined outside the lock: the server thread never takes it, but a
        // join is no place to hold one.
        drop(server);
        held
    }

    /// Has a running image server listen on `address`, on the port it has.
    ///
    /// When it cannot, the server is stopped and the error returned; the next
    /// sync with images starts a new one.
    pub(super) fn move_logo_server(&self, address: Ipv4Addr) -> std::io::Result<()> {
        self.move_preview_servers(address);
        let Some(server) = lock(&self.osd).server.take() else {
            return Ok(());
        };
        // Moved outside the lock, as the old server's thread is joined.
        let server = if server.address() == address {
            server
        } else {
            server.moved_to(address)?
        };
        let mut osd = lock(&self.osd);
        // A sync stored meanwhile started a server of its own, on the new
        // address since the network was changed first.
        if osd.server.is_none() {
            osd.server = Some(server);
        }
        Ok(())
    }

    /// Has each preview's image server listen on `address`. A preview whose
    /// server cannot is left without one, so its unit's fetch fails and it
    /// reports the preview failed.
    fn move_preview_servers(&self, address: Ipv4Addr) {
        let servers: Vec<_> = lock(&self.osd)
            .previews
            .iter_mut()
            .filter_map(|(unit, p)| Some((*unit, p.seq, p.server.take()?)))
            .collect();
        for (unit, seq, server) in servers {
            let moved = if server.address() == address {
                Some(server)
            } else {
                server.moved_to(address).ok()
            };
            let mut osd = lock(&self.osd);
            // A preview replaced meanwhile has a server of its own.
            if let Some(p) = osd.previews.get_mut(&unit).filter(|p| p.seq == seq) {
                p.server = moved;
            }
        }
    }
}

impl Remote {
    /// Has every unit copy `content`, and keeps it in place, returning the
    /// sync's number.
    ///
    /// Units take a sync from the mesh controller or a management
    /// application, which this client announces itself as. Each unit
    /// fetches the images from a server this client runs, then asks for the
    /// settings, which this client answers until the content is replaced or
    /// [`Remote::clear_osd_sync`]. Meanwhile it announces itself as the
    /// mesh's overlay sync manager, so a unit waking from power save takes
    /// this content too, rather than the controller's. The controller can
    /// still send its own over it; the last sync a unit took is what it
    /// shows. Each unit's
    /// [`Remote::osd_sync_report`] says how it went.
    ///
    /// Refused for content copying nothing, with more than
    /// [`OSD_SYNC_RECORDS_MAX`] settings, a caption font over
    /// [`OSD_SYNC_FONT_MAX`] bytes or text over [`OSD_SYNC_TEXT_MAX`]
    /// characters, a logo other than -1 to 4, or an image that is not a PNG within
    /// [`OSD_SYNC_IMAGE_MAX`] bytes and [`OSD_SYNC_IMAGE_WIDTH_MAX`] by
    /// [`OSD_SYNC_IMAGE_HEIGHT_MAX`] pixels, shown at over
    /// [`OSD_SYNC_PERCENT_MAX`] percent. Refused content leaves the held sync
    /// as it was; content that fails to go out leaves none held.
    pub fn send_osd_sync(&self, content: OsdSyncContent) -> Result<u16, ControlError> {
        self.shared.refuse_through_proxy()?;
        validate(&content)?;
        self.hold_osd_sync(content)
            .inspect_err(|_| self.clear_osd_sync())
    }

    /// Keeps `content` in place as [`Remote::send_osd_sync`] does, serving
    /// its images and answering units' requests for its settings, without
    /// having any unit copy it now: a mesh controller holding the sync its
    /// units already took from another source, to send a unit that joins
    /// with [`Remote::resend_osd_sync`]. Refused as `send_osd_sync` is.
    pub fn keep_osd_sync(&self, content: OsdSyncContent) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        validate(&content)?;
        let was_held = self
            .store_osd_sync(content)
            .inspect_err(|_| self.clear_osd_sync())?;
        if !was_held {
            self.shared.announce();
        }
        Ok(())
    }

    /// Holds `content` and serves its images. Whether a sync was held before.
    fn store_osd_sync(&self, content: OsdSyncContent) -> Result<bool, ControlError> {
        let images = content.images.as_ref();
        let (what, slots) = slots_of(&content);
        let address = lock(&self.shared.network).listen_address();
        let mut osd = lock(&self.shared.osd);
        let http_port = match images {
            Some(images) => serve(&mut osd.server, address, self.shared.logo_port, images)?,
            None => 0,
        };
        let was_held = osd.held.is_some();
        osd.held = Some(Held {
            what,
            entries: content.entries.into(),
            slots,
            http_port,
            seqs: VecDeque::new(),
        });
        Ok(was_held)
    }

    fn hold_osd_sync(&self, content: OsdSyncContent) -> Result<u16, ControlError> {
        let was_held = self.store_osd_sync(content)?;
        let sync = {
            let mut osd = lock(&self.shared.osd);
            let what = osd.held.as_ref().map(|h| h.what);
            what.and_then(|what| osd.sync_frame(DeviceUid::ZERO, what))
        };
        let (seq, frame) = sync.ok_or(ControlError::InvalidRequest("no overlay sync is held"))?;
        // Announced first, so the controller has stood back by the time a
        // unit deferring this sync wakes and asks for it.
        if !was_held {
            self.shared.announce();
        }
        self.shared
            .send(&Addressee::Broadcast, op::V2IP_OSD_SYNC, &frame)?;
        Ok(seq)
    }

    /// Has one unit copy the sync this client holds again, returning the
    /// new sync's number. As [`Remote::send_osd_sync`].
    ///
    /// Refused while no sync is held, and for a unit that does not announce
    /// [`OSD_SYNC`](DeviceFeature::OSD_SYNC), as one that does not take
    /// overlay syncs.
    pub fn resend_osd_sync(&self, device: DeviceUid) -> Result<u16, ControlError> {
        self.shared.refuse_through_proxy()?;
        let to = self.sync_taker(device)?;
        let (seq, frame) = {
            let mut osd = lock(&self.shared.osd);
            let what = osd.held.as_ref().map(|h| h.what);
            what.and_then(|what| osd.sync_frame(device, what))
                .ok_or(ControlError::InvalidRequest("no overlay sync is held"))?
        };
        self.shared.send(&to, op::V2IP_OSD_SYNC, &frame)?;
        Ok(seq)
    }

    /// A unit addressed alone, refused when not heard, or when it does not
    /// announce [`OSD_SYNC`](DeviceFeature::OSD_SYNC), as one that does not
    /// take overlay syncs.
    fn sync_taker(&self, device: DeviceUid) -> Result<Addressee, ControlError> {
        let to = self
            .shared
            .addressee(device)
            .ok_or(ControlError::UnknownDevice(device))?;
        let takes = self.shared.read(|state| {
            state
                .device(device)
                .is_some_and(|d| d.hello.features.has(DeviceFeature::OSD_SYNC))
        });
        if !takes {
            return Err(ControlError::Unsupported("the unit takes no overlay sync"));
        }
        Ok(to)
    }

    /// Has one unit show `content` in a preview, without storing it,
    /// returning the preview sync's number.
    ///
    /// The unit takes it as it takes [`Remote::send_osd_sync`]: it fetches
    /// the images, from a server of the preview's own on a free port, and
    /// asks for the settings, which this client answers from `content`. The
    /// sync held for the mesh, and what other units fetch, stay as they
    /// are. The unit shows overlay `layer` in place of video from the start,
    /// 0 leaving its output alone, and once it has every setting it reports
    /// [`PREVIEWING`](OsdSyncState::PREVIEWING) in
    /// [`Remote::osd_sync_report`]. It reverts on its own after `timeout_s`
    /// seconds, 0 standing for 300, unless
    /// [`Remote::hold_osd_preview`] restarts that.
    /// [`Remote::commit_osd_preview`] stores the settings and
    /// [`Remote::revert_osd_preview`] puts the stored ones back. A logo is
    /// stored as it is uploaded, so a revert does not take it back.
    ///
    /// A unit whose overlay module predates previews drops the sync and
    /// answers nothing, so it never stores content no one approved: a
    /// [`TAKING`](OsdSyncState::TAKING) report is the sign the unit
    /// previews. One whose video processor is off reports
    /// [`FAILED`](OsdSyncState::FAILED) rather than deferring, as does one
    /// that cannot compose `layer`.
    ///
    /// The unit's preview is answered until it reports it stored, failed or
    /// put back, or until this client commits, reverts or replaces it.
    ///
    /// Refused as [`Remote::send_osd_sync`] is, for a timeout over
    /// [`OSD_PREVIEW_TIMEOUT_MAX`], and as [`Remote::resend_osd_sync`] is
    /// for the unit. Content that fails to go out leaves no preview.
    pub fn send_osd_preview(
        &self,
        device: DeviceUid,
        content: OsdSyncContent,
        layer: u8,
        timeout_s: u16,
    ) -> Result<u16, ControlError> {
        self.shared.refuse_through_proxy()?;
        validate(&content)?;
        check_timeout(timeout_s)?;
        let to = self.sync_taker(device)?;
        let (what, slots) = slots_of(&content);
        let server = match &content.images {
            Some(images) => {
                let address = lock(&self.shared.network).listen_address();
                let mut server = None;
                serve(&mut server, address, None, images)?;
                server
            }
            None => None,
        };
        let http_port = server.as_ref().map_or(0, LogoServer::port);
        let records = content.entries.len() as u16;
        let (seq, replaced) = {
            let mut osd = lock(&self.shared.osd);
            let seq = osd.take_seq();
            let preview = Preview {
                seq,
                entries: content.entries.into(),
                server,
            };
            (seq, osd.previews.insert(device, preview))
        };
        // The replaced preview's server is joined outside the lock.
        drop(replaced);
        let frame = build_osd_preview_sync(
            seq, device, what, http_port, records, &slots, layer, timeout_s,
        );
        self.shared
            .send(&to, op::V2IP_OSD_SYNC, &frame)
            .inspect_err(|_| self.shared.drop_osd_preview(device, Some(seq)))?;
        Ok(seq)
    }

    /// Has a unit previewing sync `seq` show overlay `layer`, 0 leaving its
    /// output alone, and restarts its timeout at `timeout_s` seconds from
    /// now, 0 standing for 300. A unit still taking the sync does so once
    /// it holds the preview. Its next report, previewing again, answers it.
    ///
    /// Refused for a timeout over [`OSD_PREVIEW_TIMEOUT_MAX`], and as
    /// [`Remote::resend_osd_sync`] is for the unit.
    pub fn hold_osd_preview(
        &self,
        device: DeviceUid,
        seq: u16,
        layer: u8,
        timeout_s: u16,
    ) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        check_timeout(timeout_s)?;
        let to = self.sync_taker(device)?;
        let frame = build_osd_preview(seq, device, osd_preview::HOLD, layer, timeout_s);
        self.shared.send(&to, op::V2IP_OSD_SYNC, &frame)?;
        Ok(())
    }

    /// Has a unit store the settings of preview sync `seq`, which it takes
    /// only while it holds the preview; it reports
    /// [`DONE`](OsdSyncState::DONE). The preview is answered no further.
    ///
    /// Refused as [`Remote::resend_osd_sync`] is for the unit.
    pub fn commit_osd_preview(&self, device: DeviceUid, seq: u16) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        self.end_osd_preview(device, seq, osd_preview::COMMIT)
    }

    /// Has a unit put its stored settings back in place of preview sync
    /// `seq`, at any time during that sync: one that has not begun the
    /// preview yet ends the sync without writing a setting. It reports
    /// [`REVERTED`](OsdSyncState::REVERTED). The preview is answered no
    /// further.
    ///
    /// Refused as [`Remote::resend_osd_sync`] is for the unit.
    pub fn revert_osd_preview(&self, device: DeviceUid, seq: u16) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        self.end_osd_preview(device, seq, osd_preview::REVERT)
    }

    fn end_osd_preview(&self, device: DeviceUid, seq: u16, action: u8) -> Result<(), ControlError> {
        let to = self.sync_taker(device)?;
        let frame = build_osd_preview(seq, device, action, 0, 0);
        self.shared.send(&to, op::V2IP_OSD_SYNC, &frame)?;
        self.shared.drop_osd_preview(device, Some(seq));
        Ok(())
    }

    /// Asks for an overlay sync of this client's own, copying `what`, as a
    /// unit does once it can take one: the controller, or a management
    /// application standing in for it, answers with a sync naming this
    /// client, which arrives at
    /// [`crate::EventHandler::on_osd_sync_changed`] under its sender. For
    /// 10 s after, a sync naming this client is read from any device, as the
    /// one answering may be a controller its units no longer follow.
    ///
    /// The request goes to every unit, as a unit's does; only the controller
    /// acts on it. A controller without a decoder runs no overlays and
    /// answers nothing.
    pub fn request_osd_sync(&self, what: OsdSyncWhat) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        let me = self.shared.uid;
        let frame = build_osd_request(0, me, what, &[0; 16], DeviceUid::ZERO);
        self.shared.mutate(|state, _| {
            state.osd_sync_asked = Some(Instant::now());
        });
        self.shared
            .send(&Addressee::Broadcast, op::V2IP_OSD_SYNC, &frame)?;
        Ok(())
    }

    /// Asks `source` for settings `missing`, each below the sync's `records`,
    /// of its sync `seq`, as a unit taking that sync does. The source answers
    /// each one with a setting naming this client, which arrives at
    /// [`crate::EventHandler::on_osd_sync_setting_received`] under `source`,
    /// and is read for the last [`OSD_SETTINGS_ASKED`] syncs asked about.
    ///
    /// A source sends at most a few settings at a time and drops nothing it
    /// was asked for, but a frame can be lost: a unit asks again for those
    /// still missing a second after the last one came. One whose `seq` is no
    /// longer its latest answers with a new sync copying `what`; a `what` of
    /// none asks for nothing new.
    ///
    /// Refused for a setting index of [`OSD_SYNC_RECORDS_MAX`] or more, and
    /// for a source this client has not heard.
    pub fn request_osd_settings(
        &self,
        source: DeviceUid,
        seq: u16,
        what: OsdSyncWhat,
        missing: &[u16],
    ) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        let mut bits = [0u8; 16];
        for &index in missing {
            if usize::from(index) >= OSD_SYNC_RECORDS_MAX {
                return Err(ControlError::InvalidRequest(
                    "an overlay setting index below 128",
                ));
            }
            bits[usize::from(index / 8)] |= 1 << (index % 8);
        }
        let to = self
            .shared
            .addressee(source)
            .ok_or(ControlError::UnknownDevice(source))?;
        let frame = build_osd_request(seq, self.shared.uid, what, &bits, source);
        self.shared.mutate(|state, _| {
            let asked = &mut state.osd_settings_asked;
            asked.retain(|&a| a != (source, seq));
            if asked.len() == OSD_SETTINGS_ASKED {
                asked.pop_front();
            }
            asked.push_back((source, seq));
        });
        self.shared.send(&to, op::V2IP_OSD_SYNC, &frame)?;
        Ok(())
    }

    /// Reports to `source` how this client gets on with taking its sync
    /// `report.seq`, as a unit does at each stage: taking, done or failed.
    /// The source lists it among the units that took the sync. The reason is
    /// cut to 63 bytes.
    ///
    /// Refused for a source not heard.
    pub fn send_osd_report(
        &self,
        source: DeviceUid,
        report: &OsdSyncReport,
    ) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        let to = self
            .shared
            .addressee(source)
            .ok_or(ControlError::UnknownDevice(source))?;
        let frame = build_osd_report(self.shared.uid, report);
        self.shared.send(&to, op::V2IP_OSD_SYNC, &frame)?;
        Ok(())
    }

    /// Stops holding the sync this client sent, and hands the overlay sync
    /// manager's part back to the controller.
    ///
    /// Units keep what they took. One still taking it fails, as its
    /// requests go unanswered.
    pub fn clear_osd_sync(&self) {
        if self.shared.drop_osd_sync() {
            self.shared.announce();
        }
    }
}

/// Starts the image server on `address` if it is not running, and serves
/// `images`, returning its port.
fn serve(
    server: &mut Option<LogoServer>,
    address: Ipv4Addr,
    port: Option<u16>,
    images: &[OsdSyncImage; OSD_SYNC_SLOTS],
) -> Result<u16, ControlError> {
    let running = match server.take() {
        Some(running) => running,
        None => LogoServer::start(address, port.unwrap_or(0))
            .map_err(|e| ControlError::Send(crate::wire::SendError::Io(e)))?,
    };
    let images: Images = core::array::from_fn(|i| Arc::from(images[i].png.as_slice()));
    running.set_images(images);
    let port = running.port();
    *server = Some(running);
    Ok(port)
}

/// What a sync of `content` copies, with
/// [`OsdSyncWhat::LOGO_SLOTS`] when it has images, and its slots.
fn slots_of(content: &OsdSyncContent) -> (OsdSyncWhat, [OsdSyncSlot; OSD_SYNC_SLOTS]) {
    let images = content.images.as_ref();
    let mut what = OsdSyncWhat::from_bits(content.what.bits() & !OsdSyncWhat::LOGO_SLOTS.bits());
    if images.is_some() {
        what |= OsdSyncWhat::LOGO_SLOTS;
    }
    let slots = images.map_or_else(Default::default, |images| {
        core::array::from_fn(|i| OsdSyncSlot {
            bytes: images[i].png.len() as u32,
            crc32: crc32(&images[i].png),
            percent: images[i].percent,
        })
    });
    (what, slots)
}

fn check_timeout(timeout_s: u16) -> Result<(), ControlError> {
    if timeout_s > OSD_PREVIEW_TIMEOUT_MAX {
        return Err(ControlError::InvalidRequest(
            "an overlay preview of at most 3600 s",
        ));
    }
    Ok(())
}

fn validate(content: &OsdSyncContent) -> Result<(), ControlError> {
    let invalid = |what| Err(ControlError::InvalidRequest(what));
    let copies = OsdSyncWhat::from_bits(content.what.bits() & !OsdSyncWhat::LOGO_SLOTS.bits());
    if copies.is_empty() && content.images.is_none() {
        return invalid("an overlay sync copying something");
    }
    if content.entries.len() > OSD_SYNC_RECORDS_MAX {
        return invalid("an overlay sync of at most 128 settings");
    }
    for entry in &content.entries {
        match &entry.value {
            OsdSyncValue::Caption(c) if c.font.len() > OSD_SYNC_FONT_MAX => {
                return invalid("a caption font of at most 31 bytes");
            }
            OsdSyncValue::Caption(c) if c.text.chars().count() > OSD_SYNC_TEXT_MAX => {
                return invalid("a caption text of at most 360 characters");
            }
            OsdSyncValue::Logo(l) if !(-1..=4).contains(&l.logo) => {
                return invalid("a logo of -1 to 4");
            }
            _ => {}
        }
    }
    for image in content.images.iter().flatten() {
        if image.percent > OSD_SYNC_PERCENT_MAX {
            return invalid("a logo size of 0 to 100 percent");
        }
        if !image.png.is_empty() && !fits(&image.png) {
            return invalid("a PNG of at most 512 KB and 1920 by 1080 pixels");
        }
    }
    Ok(())
}

/// Whether `png` is a PNG a unit takes, by its size and the header's.
fn fits(png: &[u8]) -> bool {
    let be32 = |at: usize| {
        png.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let (Some(width), Some(height)) = (be32(PNG_IHDR_AT + 4), be32(PNG_IHDR_AT + 8)) else {
        return false;
    };
    png.len() <= OSD_SYNC_IMAGE_MAX
        && png.starts_with(PNG_SIGNATURE)
        && png.get(PNG_IHDR_AT..PNG_IHDR_AT + 4) == Some(b"IHDR")
        && (1..=OSD_SYNC_IMAGE_WIDTH_MAX).contains(&width)
        && (1..=OSD_SYNC_IMAGE_HEIGHT_MAX).contains(&height)
}

#[cfg(test)]
#[path = "osd_tests.rs"]
mod tests;
