// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The receive path: one handler per opcode, and the parsers they use.
//!
//! A handler mutates the registry and appends to the event queue. It never
//! dispatches: the queue is drained once the caller has released the state
//! lock.

mod amp;
mod audio;
mod commands;
mod content;
mod handlers;
mod mesh;
mod multiviewer;
mod network;
mod osd;
mod own_unit;
mod privacy;
mod proxy;
mod sdp;
mod stats;
mod svd;
mod third_party;
mod unit;

#[cfg(test)]
mod tests;

pub(crate) use audio::WRITE_GUARD as AUDIO_WRITE_GUARD;

use std::net::Ipv4Addr;
use std::time::Instant;

use crate::event::Event;
use crate::state::{Device, State};
use crate::types::MacAddress;
use crate::wire::{
    op, udp_in_ethernet, DeviceFeature, DeviceUid, Frame, Opcode, Path, HEADER_LEN,
    PROTOCOL_VERSION,
};

pub(crate) use mesh::replace_list_kept;
pub use svd::{lookup_svd, Svd};

/// One received frame, with what the socket knew about it.
pub(crate) struct Rx<'a> {
    pub(crate) frame: Frame<'a>,
    /// Where the datagram came from, when the caller knew.
    pub(crate) address: Option<Ipv4Addr>,
    pub(crate) timestamp: Instant,
    /// Its tag verified under a mesh key this client holds.
    #[cfg_attr(not(feature = "auth"), allow(dead_code))]
    pub(crate) verified: bool,
}

impl Rx<'_> {
    /// The device that sent this frame.
    pub(crate) fn sender(&self) -> DeviceUid {
        self.frame.remote_id()
    }

    /// A uid field, reading an absent or truncated one as the zero uid.
    ///
    /// Zero is the marker several payloads use for "not carried", so a
    /// truncated frame reaching the same conclusion is the intended reading.
    pub(crate) fn uid_or_zero(&self, idx: usize) -> DeviceUid {
        self.frame.uid(idx).unwrap_or(DeviceUid::ZERO)
    }
}

/// The header protocol a broken revision of one layout was stamped with, which
/// a unit drops.
const BROKEN_PROTOCOL: u16 = 2;

/// Decodes one datagram that arrived by no known endpoint into events.
#[cfg(test)]
pub(crate) fn process_frame(
    state: &mut State,
    data: &[u8],
    address: Option<Ipv4Addr>,
    timestamp: Instant,
) -> Vec<Event> {
    process_frame_on(state, data, address, None, timestamp)
}

/// The frame a datagram carries, if a unit would take it at all.
///
/// A unit drops a datagram whose length is not the header's exactly, and a
/// frame stamped with a layout newer than the one it knows, or with the
/// version a broken revision once stamped.
pub(crate) fn accepted(data: &[u8]) -> Option<Frame<'_>> {
    accepted_under(data, PROTOCOL_VERSION)
}

/// [`accepted`], for a receiver whose newest stamp is `ceiling`.
fn accepted_under(data: &[u8], ceiling: u16) -> Option<Frame<'_>> {
    let frame = Frame::parse(data).ok()?;
    let whole = data.len() == HEADER_LEN + usize::from(frame.payload_len());
    let readable = frame.protocol() <= ceiling && frame.protocol() != BROKEN_PROTOCOL;
    (whole && readable).then_some(frame)
}

/// The first opcode past a unit's table (`MX_OP_NB`). A frame at or above it
/// has no valid header to a unit, which drops it before either timer is
/// touched.
const OPCODE_LIMIT: u16 = 0x59;

/// The shortest hello a unit takes. A shorter one is ignored whole, and a
/// longer one read by its first this many bytes.
pub(crate) const HELLO_LEN: usize = 54;

/// Whether a frame is a hello a unit takes.
pub(super) fn is_hello(frame: &Frame<'_>) -> bool {
    frame.opcode() == op::SYS_HELLO && frame.payload().len() >= HELLO_LEN
}

/// The sender of the hello an Ethernet frame carries to one of `ports`, and
/// the frame's source address, when it carries one a unit would take.
///
/// A unit stores that address with every hello it takes, from any sender.
pub(crate) fn hello_source(frame: &[u8], ports: &[u16]) -> Option<(DeviceUid, MacAddress)> {
    let link = udp_in_ethernet(frame)?;
    let hello = accepted(link.payload)?;
    let taken = ports.contains(&link.port) && is_hello(&hello);
    taken.then(|| (hello.remote_id(), MacAddress(link.source)))
}

/// Decodes one datagram into events, updating the registry.
///
/// `timestamp` is when the datagram arrived, which is what the sending device
/// is recorded as last heard from. A frame that does not parse, or that this
/// client sent itself under either of its identifiers, produces nothing.
///
/// `path` is the endpoint it arrived by, when two are bound. A device that
/// sent it is then recorded as heard by that path, which is what decides
/// whether frames must reach it by broadcast too, and that happens before the
/// duplicate check, so the copy that loses the race still proves its path. A
/// datagram repeating one received within the duplicate window is dropped.
pub(crate) fn process_frame_on(
    state: &mut State,
    data: &[u8],
    address: Option<Ipv4Addr>,
    path: Option<Path>,
    timestamp: Instant,
) -> Vec<Event> {
    // A signed frame is checked, and handled as it would have arrived
    // unsigned; a frame authentication drops goes no further. Without
    // authentication, a signed frame is read as a member without its key
    // reads it: unchecked when not sealed, dropped when sealed.
    let unsigned: std::borrow::Cow<'_, [u8]>;
    #[cfg(feature = "auth")]
    let (data, verified, authority) = match state.auth.clone() {
        Some(auth) => {
            let ceiling = state.ceiling();
            let verdict =
                crate::auth::lock(&auth).inbound(data, ceiling, timestamp, &mut state.auth_outbox);
            match verdict {
                crate::auth::engine::Verdict::Drop => return Vec::new(),
                crate::auth::engine::Verdict::Pass {
                    frame,
                    verified,
                    authority,
                } => {
                    state.auth_passed = Some((frame.clone(), verified));
                    unsigned = std::borrow::Cow::Owned(frame);
                    (&unsigned[..], verified, authority)
                }
            }
        }
        None => {
            let Some(frame) = crate::wire::unsigned(data) else {
                return Vec::new();
            };
            unsigned = frame;
            (&unsigned[..], false, true)
        }
    };
    #[cfg(not(feature = "auth"))]
    let (data, verified, authority) = {
        let Some(frame) = crate::wire::unsigned(data) else {
            return Vec::new();
        };
        unsigned = frame;
        (&unsigned[..], false, true)
    };
    let Some(frame) = accepted_under(data, state.ceiling()) else {
        return Vec::new();
    };
    let sender = frame.remote_id();
    if sender == state.uid || Some(sender) == state.announce_uid {
        return Vec::new();
    }
    // Counted before the opcode is looked at, and only for frames some other
    // sender put on the wire. This client's own multicast is looped back by
    // the host whichever interface was selected, so counting that would answer
    // "did anything reach this interface" with yes on every interface.
    // A frame from a known sender proves its path whether or not the sender
    // is alive, and keeps an alive one so whatever it carries: a second copy
    // and an opcode no handler takes included. Once a sender has gone
    // silent, only a hello brings it back.
    // An opcode past a unit's table is no valid header to it, so it touches
    // neither timer.
    let in_table = frame.opcode().0 < OPCODE_LIMIT;
    if let Some(device) = state.device_mut(sender).filter(|_| in_table) {
        if let Some(path) = path {
            device.heard_on(path, timestamp);
        }
        if device.is_online(timestamp) {
            device.last_ping = timestamp;
        }
    }
    if path.is_some() && state.is_duplicate(data, timestamp) {
        return Vec::new();
    }
    state.frames_received = state.frames_received.saturating_add(1);
    // A device drops every frame from a uid it has no record of, so acting on
    // one would put this client ahead of the mesh: it would hold a route, a
    // name or a setting that the frame's own addressee never applied. The
    // window is a device's announcement interval at worst, and this client
    // shortens it by soliciting on connect.
    //
    // Hello and discover are exempt because they are what closes the window:
    // a hello is how a sender stops being unknown, and a discover is how a
    // stranger asks to be told. A unit drops a stranger's ping.
    let known = state.device(sender).is_some();
    let opcode = frame.opcode();
    if !known
        && opcode != op::SYS_HELLO
        && opcode != op::SYS_DISCOVER
        && !reaches_a_stranger(&frame)
    {
        return Vec::new();
    }
    let before = state.device(sender).map(|d| Heard::of(d, timestamp));
    let rx = Rx {
        frame,
        address,
        timestamp,
        verified,
    };
    let mut ev = Vec::new();
    state.authority_withheld = !authority;
    dispatch(state, &rx, &mut ev);
    state.authority_withheld = false;
    // A source unit's video processor picks a new key generator every boot,
    // and the reports it sent while this client could not hear it are lost,
    // so what it reported before would decrypt its new streams as noise.
    #[cfg(feature = "auth")]
    if is_hello(&frame) && before.as_ref().map_or(true, |b| b.away) {
        if let Some(auth) = &state.auth {
            crate::auth::lock(auth).heard(sender);
        }
    }
    if is_hello(&frame) {
        if let (Some(b), Some(device)) = (&before, state.device_mut(sender)) {
            if b.may_have_restarted(device) {
                device.set_v2ip_privacy(None, None, &mut ev);
                device.drop_aes67(&mut ev);
                device.drop_clip_levels(&mut ev);
            }
        }
    }
    // Any frame from a device still counted alive keeps it so, as a unit
    // keeps it: online detection must not rest on hello frames alone. Once
    // it has gone silent long enough to count as offline, only a hello brings
    // it back.
    let revives = in_table && (is_hello(&frame) || !before.as_ref().is_some_and(|b| b.away));
    if let Some(device) = state.device_mut(sender).filter(|_| revives) {
        device.touch(timestamp, Instant::now(), &mut ev);
        if Heard::missed_state(before, device) {
            state.state_requests.push(sender);
        }
    }
    state.mirror_mesh_events(&mut ev);
    ev
}

/// Whether a stranger's 0x5A frame is still handled: a CHALLENGE needs only
/// an address to answer, and a KEY_ACK counts only once it verified.
///
/// A peer that restarted signs its hello under a session this client has not
/// learnt, so its hello is not handled until the sessions are learnt both
/// ways, and that takes a CHALLENGE answered in each direction. A RESPONSE
/// is learnt before this gate.
#[cfg(feature = "auth")]
fn reaches_a_stranger(frame: &Frame<'_>) -> bool {
    use crate::auth::msg::{auth_op, AUTH_OPCODE};
    frame.opcode() == Opcode(AUTH_OPCODE)
        && matches!(
            frame.payload().first().copied(),
            Some(auth_op::CHALLENGE | auth_op::KEY_ACK)
        )
}

#[cfg(not(feature = "auth"))]
fn reaches_a_stranger(_: &Frame<'_>) -> bool {
    false
}

/// What this client had heard of a device before the frame being handled.
struct Heard {
    /// Whether it had been silent long enough to count as offline.
    away: bool,
    /// Its reboot toggle, as last announced.
    boot_bit: bool,
}

impl Heard {
    fn of(device: &Device, timestamp: Instant) -> Self {
        Self {
            away: !device.is_online(timestamp),
            boot_bit: device.hello.features.has(DeviceFeature::BOOT_BIT),
        }
    }

    /// Whether a device's hello shows it may have restarted since this client
    /// last heard it: it was offline, its reboot toggle flipped, or it is
    /// about to reboot.
    fn may_have_restarted(&self, device: &Device) -> bool {
        let features = device.hello.features;
        self.away
            || self.boot_bit != features.has(DeviceFeature::BOOT_BIT)
            || features.has(DeviceFeature::STATUS_REBOOT)
    }

    /// Whether a device just heard may hold state this client never received.
    ///
    /// A device repeats a frame only for a short while after it changes, so
    /// whatever it sent before this client first heard it, or while it was
    /// out of earshot, may not come again. `before` is `None` for a device
    /// this frame registered.
    ///
    /// Not asked: a device whose reboot toggle flipped, or that is about to
    /// reboot, because a booting device sends everything it holds; and a
    /// management client, which holds nothing to send.
    fn missed_state(before: Option<Self>, device: &Device) -> bool {
        let features = device.hello.features;
        if features.has(DeviceFeature::MANAGER) || features.has(DeviceFeature::STATUS_REBOOT) {
            return false;
        }
        match before {
            None => true,
            Some(b) => b.away && b.boot_bit == features.has(DeviceFeature::BOOT_BIT),
        }
    }
}

/// Routes a frame to the handler for its opcode.
/// Hands a 0x5A frame to frame authentication, which a frame only reaches
/// from a sender whose hello this client has.
#[cfg(feature = "auth")]
fn auth_frame(state: &mut State, rx: &Rx<'_>) {
    if let Some(auth) = state.auth.clone() {
        let join_from = if !state.controls_mesh() {
            crate::auth::JoinFrom::Ignored
        } else if state.is_member(rx.frame.remote_id()) {
            crate::auth::JoinFrom::Member
        } else {
            crate::auth::JoinFrom::Stranger
        };
        crate::auth::lock(&auth).on_auth(
            rx.frame.bytes(),
            rx.verified,
            state.mesh_controller,
            join_from,
            rx.timestamp,
            &mut state.auth_outbox,
        );
    }
}

fn dispatch(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    own_unit::request(state, rx);
    match rx.frame.opcode() {
        op::SYS_HELLO => handlers::hello(state, rx, ev),
        op::SYS_DISCOVER => commands::discover_request(state, rx, ev),
        op::SYS_PING => commands::ping(state, rx, ev),
        op::SYS_BAY_CONFIG | op::SYS_BAY_CONFIG_SECONDARY => handlers::bay_config(state, rx, ev),
        op::SYS_LINKS => handlers::links(state, rx, ev),
        op::DEV_CONNECT => handlers::connect_status(state, rx, ev),
        op::DEV_POWER_CHANGE => handlers::power_change(state, rx, ev),
        op::DEV_SIGNAL_OLD => handlers::signal_old(state, rx, ev),
        op::DEV_EDID => commands::edid(state, rx, ev),
        op::MX_ROUTE => handlers::routing_change(state, rx, ev),
        op::MX_SET_ROUTE => commands::set_route(state, rx, ev),
        op::RC_IR => commands::ir_capture(state, rx, ev),
        op::RC_KEY => handlers::rc_key(state, rx, ev),
        op::RC_TX_KEY => commands::tx_key(state, rx, ev),
        op::RC_ACTION => handlers::rc_action(state, rx, ev),
        op::RC_TX_ACTION => commands::tx_action(state, rx, ev),
        op::AUDIO_VOLUME_UP => commands::volume_step(state, rx, ev, true),
        op::AUDIO_VOLUME_DOWN => commands::volume_step(state, rx, ev, false),
        op::AUDIO_CLIP => commands::audio_clip(state, rx, ev),
        op::AUDIO_VOLUME_MUTE => commands::volume_mute(state, rx, ev),
        op::AUDIO_SET_ROUTE => commands::audio_set_route(state, rx, ev),
        op::AUDIO_SET_VOLUME => handlers::volume_set(state, rx, ev),
        op::SYS_TEMPERATURE => handlers::temperature(state, rx, ev),
        op::V2IP_SOURCE_SWITCH => handlers::v2ip_source_switch(state, rx, ev),
        op::V2IP_LINK_REMOTE => commands::v2ip_link_remote(state, rx, ev),
        op::V2IP_DETECT_BAYS => commands::detect_bays(state, rx, ev),
        op::CHANGE_BAY_NAME => commands::change_bay_name(state, rx, ev),
        op::V2IP_MANUAL_SRC_SWITCH => handlers::v2ip_manual_source_switch(state, rx, ev),
        op::SYS_BAY_V2IP_SOURCES => handlers::v2ip_sources(state, rx, ev),
        op::BAY_HIDE => handlers::bay_hide(state, rx, ev),
        op::SYS_REBOOT => commands::reboot(state, rx, ev),
        op::NET_LINK_STATUS => network::network_status(state, rx, ev),
        op::FIRMWARE_VERSION => handlers::firmware_version(state, rx, ev),
        op::SYS_MONITORING_PULSE => commands::monitoring_pulse(state, rx, ev),
        op::V2IP_UPGRADE_FPGA => commands::upgrade_fpga(state, rx, ev),
        op::V2IP_BLIST_REGISTER => commands::blacklist(state, rx, ev, true),
        op::V2IP_BLIST_UNREGISTER => commands::blacklist(state, rx, ev, false),
        op::TOPOLOGY => handlers::topology(state, rx, ev),
        op::BAY_SIGNAL_STATUS => svd::signal_status(state, rx, ev),
        op::BAY_MIRROR_STATUS => handlers::mirror_status(state, rx, ev),
        op::BAY_EDID_PROFILE => commands::edid_profile(state, rx, ev),
        op::SETUP_STATUS => commands::setup_status(state, rx, ev),
        op::SET_INSTALLER => commands::set_installer(state, rx, ev),
        op::BAY_FILTER_STATUS => commands::filter_status(state, rx, ev),
        op::BAY_STATUS => handlers::bay_status(state, rx, ev),
        op::SYS_UNIT_STATUS => unit::unit_status(state, rx, ev),
        op::SYS_UNIT_COMMAND => unit::unit_command(state, rx, ev),
        op::BAY_CONTENT => content::bay_content(state, rx, ev),
        op::V2IP_SINK_SDP => sdp::sink_sdp(state, rx, ev),
        op::V2IP_PRIVACY => privacy::privacy(state, rx, ev),
        op::V2IP_OSD_SYNC => osd::osd_sync(state, rx, ev),
        op::SYS_FACTORY_RESET => commands::factory_reset(state, rx, ev),
        op::MESH_OPERATION => handlers::mesh_operation(state, rx, ev),
        op::V2IP_DEVICE_CFG => handlers::v2ip_device_configuration(state, rx, ev),
        op::AMP_ZONE_SETTINGS => amp::zone_settings(state, rx, ev),
        op::AMP_DOLBY_STATE => amp::dolby_settings(state, rx, ev),
        op::V2IP_STATS => stats::v2ip_stats(state, rx, ev),
        op::V2IP_TILING => commands::v2ip_tiling(state, rx, ev),
        op::V2IP_POWER_SAVE => commands::v2ip_power_save(state, rx, ev),
        op::V2IP_MULTIVIEWER => multiviewer::multiviewer(state, rx, ev),
        op::V2IP_AUDIO => audio::audio(state, rx, ev),
        op::V2IP_BAY_MAPPINGS => handlers::v2ip_bay_mapping(state, rx, ev),
        op::RC_SETTINGS => commands::rc_settings(state, rx, ev),
        op::SYS_STATUS => handlers::system_status(state, rx, ev),
        op::RC_IR_TX => commands::ir_transmit(state, rx, ev),
        op::V2IP_VIDEO_WALL => commands::video_wall(state, rx, ev),
        op::TIME_ZONE => handlers::time_zone(state, rx, ev),
        op::TIME => handlers::time(state, rx, ev),
        op::V2IP_TESTCARD => handlers::v2ip_testcard(state, rx, ev),
        op::THIRD_PARTY => third_party::third_party(rx, ev),
        op::MESH_REPLACE => mesh::mesh_replace(state, rx, ev),
        op::MESH_CONFIG => mesh::mesh_config(state, rx, ev),
        op::CONTROLLER_STATE => mesh::controller_state(state, rx, ev),
        op::PROXY => proxy::announce(state, rx, ev),
        #[cfg(feature = "auth")]
        Opcode(crate::auth::msg::AUTH_OPCODE) => auth_frame(state, rx),
        Opcode(_) => {}
    }
}
