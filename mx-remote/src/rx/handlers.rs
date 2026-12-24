// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Handlers for the frames that report device and bay state.

use std::net::Ipv4Addr;

use crate::event::Event;
use crate::state::{Device, HelloInfo, MeshBayChange, State};
use crate::types::{
    BayMirrorStatus, ConnectStatus, DeviceV2ipDetails, DeviceV2ipSink, FirmwareVersion,
    HiddenStatus, MeshControllerReport, MeshOperation, MuteStatus, P8ModelInfo, PowerStatus,
    StreamKind, TimeZone, TopologyEntry, V2ipDeviceSettings, V2ipDownmix, V2ipDownmixStatus,
    V2ipDscpConfig, V2ipPowerSaveSchedule, V2ipPtpMessages, V2ipPtpState, V2ipScalingSettings,
    V2ipStreamSource, V2ipStreamSources, V2ipTestSync, V2ipTestTone, V2ipTestcard,
    V2ipTilingConfig, V2ipVlan, VolumeMuteStatus, SCALING_FLAGS_DEFINED,
    SCALING_FLAG_OPTIONS_VALID, VOLUME_UNCHANGED,
};
use crate::wire::{
    cstr, op, parse_bay_config, BayStatus, BayUid, DeviceFeature, DeviceUid, FirmwareType, Frame,
    MeshOperationFlag, MeshOperationKind, MxrSignalType, RcAction, RcKey, V2ipDeviceSetting,
    V2ipDownmixLevel, V2ipDownmixMode, V2ipFpgaFeature, V2ipPowerSaveLevel, V2ipPtpFlag,
    V2ipPtpLock, V2ipPtpMode, V2ipTestPattern, V2ipTestcardFlag, V2ipToneMode, V2ipVlanFlag,
    BAY_CONFIG_SIZE, FW_VERSION_LEN, MESH_OPERATION_SIZE, TIME_ZONE_NAME_LEN, TIME_ZONE_RULE_LEN,
    V2IP_LOCALE_MAX, V2IP_SETTING_EXT_DOWNMIX, V2IP_SETTING_EXT_LOCALE,
};

use super::Rx;

/// Payload length of a remote-control key or action frame with a one-byte bay
/// id, and of the one from protocol 6 that widened it to two.
///
/// The length is what tells the two apart, not the frame's stamp. These
/// opcodes' table entries were seeded after the widening had already happened
/// and were never raised for it, so both forms go out stamped 0x01 and the
/// stamp says nothing about which one arrived. A table entry is what a frame
/// is stamped with; it is not a record of when a layout changed.
const RC_NARROW_SIZE: usize = 3;
const RC_WIDE_SIZE: usize = 4;

/// The header protocol from which `AUDIO_SET_VOLUME` names its target by uid
/// and carries a two-byte bay. Below it the target is named by serial and the
/// bay takes one byte.
const SET_VOLUME_UID_SINCE: u16 = 0x11;

/// The shortest payload a unit takes in each `AUDIO_SET_VOLUME` layout. The uid
/// one is 24 with its tail padding, and a unit wants the padding too.
const SET_VOLUME_LEGACY_SIZE: usize = 20;
const SET_VOLUME_SIZE: usize = 24;

/// The bay and the value a remote-control key or action frame carries.
fn rc_bay_and_value(f: &Frame) -> Option<(u16, u16)> {
    match f.payload().len() {
        RC_NARROW_SIZE => Some((u16::from(f.u8(0)?), f.u16(1)?)),
        n if n >= RC_WIDE_SIZE => Some((f.u16(0)?, f.u16(2)?)),
        _ => None,
    }
}

pub(super) fn hello(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    if !super::is_hello(f) {
        return;
    }
    let hello = HelloInfo {
        supported_protocol: f.u16(0).unwrap_or(0),
        name: f.str(2, 16).unwrap_or_default(),
        serial: f.str(18, 16).unwrap_or_default(),
        version: f.str(34, 16).unwrap_or_default(),
        raw_name: f.raw_str(2, 16).unwrap_or_default(),
        raw_version: f.raw_str(34, 16).unwrap_or_default(),
        raw_serial: f.raw_str(18, 16).unwrap_or_default(),
        features: DeviceFeature::from_bits(f.u32(50).unwrap_or(0)),
        address: rx.address,
    };
    state.apply_hello(rx.sender(), hello, rx.timestamp, ev);
}

/// Merges one page of bay descriptors into the device's bay list.
///
/// A device pages its bays across several frames, sizing each page against the
/// payload it can send and shrinking it further under memory pressure, so the
/// record count varies from frame to frame and no single frame holds the whole
/// list. Merge records rather than replacing the list, and never read the
/// record count as the device's bay count.
pub(super) fn bay_config(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(device) = state.device_mut(rx.sender()) else {
        return;
    };
    // A unit takes only whole records, and none from a frame with a partial
    // one.
    let payload = rx.frame.payload();
    if payload.len() % BAY_CONFIG_SIZE != 0 {
        return;
    }
    for record in payload.chunks_exact(BAY_CONFIG_SIZE) {
        if let Some(cfg) = parse_bay_config(record) {
            device.apply_bay_config(&cfg, rx.timestamp, ev);
        }
    }
    // The primary list, specifically. Every unit sends that one whatever else
    // it sends, so requiring it strands nothing, and the secondary list does
    // not stand in for it: a device that has sent only the secondary one has
    // not yet described itself.
    if rx.frame.opcode() == op::SYS_BAY_CONFIG {
        device.note_bay_config(rx.timestamp, ev);
        // A unit takes a OneIP device's bays as arrived with its source list
        // instead, and no primary list without a record.
        if !device.is_v2ip() && !payload.is_empty() {
            device.bays_arrived = true;
        }
    }
}

pub(super) fn connect_status(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let (Some(port), Some(_)) = (rx.frame.u8(0), rx.frame.u8(1)) else {
        return;
    };
    let status = if rx.frame.boolean(1) {
        ConnectStatus::Connected
    } else {
        ConnectStatus::Disconnected
    };
    let p = rx.frame.payload();
    let device = p
        .get(P8_MODEL_INFO_AT..P8_MODEL_INFO_AT + P8_MODEL_INFO_SIZE)
        .filter(|_| status == ConnectStatus::Connected)
        .map(p8_model_info);
    if let Some(bay) = state.bay_mut(BayUid::new(rx.sender(), u16::from(port))) {
        bay.apply_connect_status(status, ev);
        bay.p8_device = device;
    }
}

/// The long form's `model_info`, behind the port, the flag and two bytes of padding.
const P8_MODEL_INFO_AT: usize = 4;
const P8_MODEL_INFO_SIZE: usize = 92;
const P8_TEXT_LEN: usize = 16;

/// Reads `model_info`: vendor, model, board revision, serial and version, then the bay's mode and number on the device (4 bytes each), the loopback and HDMI flags, and the device's address, mask and gateway.
fn p8_model_info(m: &[u8]) -> P8ModelInfo {
    let text = |at: usize| cstr(m.get(at..at + P8_TEXT_LEN).unwrap_or_default());
    let i32_at = |at: usize| i32::from_le_bytes(u32_at(m, at).to_le_bytes());
    P8ModelInfo {
        vendor: text(0),
        model: text(16),
        board_rev: byte(m, 32),
        serial: text(33),
        version: text(49),
        remote_mode: i32_at(68),
        remote_bay: i32_at(72),
        loopback: byte(m, 76) != 0,
        hdmi: byte(m, 77) != 0,
        ip: ipv4_at(m, 80),
        mask: ipv4_at(m, 84),
        gateway: ipv4_at(m, 88),
    }
}

/// Applies a `DEV_SIGNAL_OLD` report, which older matrices send where later
/// firmware sends `BAY_SIGNAL_STATUS`: the port, a flag, and the signal as
/// text. Without a text the one held stays.
///
/// The text runs to the end of the frame, or in a later form to a NUL with a
/// signal type behind it, which is not read. The flag is the signal on an
/// input. On an output it is a display being there in the later form; the other
/// is sent for inputs alone, so its flag is left out there.
pub(super) fn signal_old(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    let (Some(port), Some(_)) = (rx.frame.u8(0), rx.frame.u8(1)) else {
        return;
    };
    let status = if rx.frame.boolean(1) {
        ConnectStatus::Connected
    } else {
        ConnectStatus::Disconnected
    };
    let text = p.get(2..).unwrap_or_default();
    if let Some(bay) = state.bay_mut(BayUid::new(rx.sender(), u16::from(port))) {
        if bay.is_input() || text.contains(&0) {
            bay.apply_connect_status(status, ev);
        }
        let text = cstr(text);
        if !text.is_empty() {
            bay.set_signal_type(text, ev);
        }
    }
}

pub(super) fn power_change(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let (Some(port), Some(_)) = (rx.frame.u8(0), rx.frame.u8(1)) else {
        return;
    };
    let power = if rx.frame.boolean(1) {
        PowerStatus::On
    } else {
        PowerStatus::Off
    };
    if let Some(bay) = state.bay_mut(BayUid::new(rx.sender(), u16::from(port))) {
        bay.report_power(power, rx.timestamp, ev);
    }
}

/// Applies a routing change: which source a sink is now showing and hearing.
///
/// `mxr_routing_change` is packed and every bay in it is an `mbay_port_id`, so
/// each is two bytes: sink at 0, selected at 2, video at 4, scrambled at 6 and
/// audio at 7. Reading them a byte wide puts "selected" in video and "video" in
/// audio, which agrees with the wire only while the selected input is the one
/// actually being shown.
/// The port a OneIP reports for no source: an output that shows nothing, or
/// audio with no source of its own, which follows the video.
const ROUTE_NONE: u16 = 0xFFFE;

pub(super) fn routing_change(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    let Some(sink_port) = f.u16(0) else {
        return;
    };
    let sender = rx.sender();
    let Some(device) = state.device(sender) else {
        return;
    };
    if device.bay(sink_port).is_none() {
        return;
    }
    let unrouted = f.u16(4) == Some(ROUTE_NONE);
    let audio_follows = f.u16(7) == Some(ROUTE_NONE);
    let video = f.u16(4).and_then(|p| device.routed_source(p));
    let audio = f.u16(7).and_then(|p| device.routed_source(p));

    // Units from protocol 0x36 append a flags byte; earlier ones send 9 bytes.
    let own = f
        .u8(ROUTE_FLAGS_AT)
        .is_some_and(|b| b & ROUTE_FLAG_OWN != 0);
    if let Some(bay) = state.bay_mut(BayUid::new(sender, sink_port)) {
        if unrouted {
            bay.set_video_source(None, ev);
        } else if let Some(video) = video {
            bay.set_video_source(Some(video), ev);
        }
        if audio_follows {
            bay.set_audio_source(None, ev);
        } else if let Some(audio) = audio {
            bay.set_audio_source(Some(audio), ev);
        }
        // Raised for every such route, the same one again included: a unit
        // routes a linked output it holds already, and the outputs linked
        // to it follow it all the same.
        if own && bay.is_output() {
            ev.push(Event::OwnRouteReported { bay: bay.uid() });
        }
    }
}

/// Where a route's flags are, and the flag of a route made on the output's
/// own unit: by its API, IR, CEC or a unit other than the mesh controller.
const ROUTE_FLAGS_AT: usize = 9;
const ROUTE_FLAG_OWN: u8 = 1;

pub(super) fn rc_action(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(device) = state.device(rx.sender()) else {
        return;
    };
    let Some((port, action)) = rc_bay_and_value(&rx.frame) else {
        return;
    };
    if device.bay(port).is_some() {
        ev.push(Event::ActionReceived {
            bay: BayUid::new(rx.sender(), port),
            action: RcAction::from_wire(action),
        });
    }
}

/// Reports a remote-control key press.
pub(super) fn rc_key(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(device) = state.device(rx.sender()) else {
        return;
    };
    let Some((port, key)) = rc_bay_and_value(&rx.frame) else {
        return;
    };
    if device.bay(port).is_some() {
        ev.push(Event::KeyPressed {
            bay: BayUid::new(rx.sender(), port),
            key: RcKey::from_wire(key),
        });
    }
}

/// Applies an `AUDIO_SET_VOLUME` request: a volume per channel and a mute
/// bitmask, for the bay its payload names.
///
/// **The bay belongs to the device in the payload, not to the sender.** The two
/// differ for every such frame that does anything: a controller asking for a
/// volume owns no bay the request could be about, so reading the sender loses
/// the setting rather than misplacing it visibly. This matches the other
/// uid-addressed requests, `BAY_HIDE` and `V2IP_MANUAL_SRC_SWITCH`; the status
/// frames that do file under the sender are reports a device makes about
/// itself.
///
/// Two layouts, told apart by the header protocol as a unit tells them apart;
/// the length plays no part in the choice.
pub(super) fn volume_set(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    let len = f.payload().len();
    let (target, port, at) = if f.protocol() >= SET_VOLUME_UID_SINCE {
        if len < SET_VOLUME_SIZE {
            return;
        }
        (rx.uid_or_zero(0), f.u16(16), 18)
    } else {
        if len < SET_VOLUME_LEGACY_SIZE {
            return;
        }
        let serial = f.str(0, 16).unwrap_or_default();
        let Some(device) = state.device_by_serial(&serial) else {
            return;
        };
        (device.uid, f.u8(16).map(u16::from), 17)
    };
    let Some(port) = port else {
        return;
    };
    // A volume above 100 is not a percentage, which drops the "leave this
    // alone" value along with anything else out of range. The mute byte has
    // no such range to fall outside of, so it is checked for that value
    // directly: read as a bitmask it would say both channels are muted, which
    // is the opposite of the "do not change" it means.
    let muted = f.u8(at + 2).filter(|m| *m != VOLUME_UNCHANGED);
    let volume = VolumeMuteStatus {
        volume_left: f.u8(at).filter(|v| *v <= 100),
        volume_right: f.u8(at + 1).filter(|v| *v <= 100),
        muted_left: muted.map(|m| MuteStatus::from_wire(m).left()),
        muted_right: muted.map(|m| MuteStatus::from_wire(m).right()),
    };
    if let Some(device) = state.device_mut(target) {
        device.report_bay_volume(port, volume, rx.timestamp, ev);
    }
}

pub(super) fn temperature(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    let Some(count) = f.u8(0) else {
        return;
    };
    let temperatures = (1..=usize::from(count))
        .filter_map(|i| f.u8(i))
        .map(|t| i8::from_le_bytes([t]))
        .collect();
    if let Some(device) = state.device_mut(rx.sender()) {
        device.set_temperatures(temperatures, ev);
    }
}

/// Width of one record in the OneIP sources frame.
const V2IP_SOURCE_RECORD: usize = 40;

/// The header a paged source list puts in front of its records: where in the
/// sender's list this page starts, how many records the whole list held when
/// the page was built, and four reserved bytes.
const V2IP_SOURCE_PAGE_HEADER: usize = 8;

pub(super) fn v2ip_sources(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let payload = rx.frame.payload();
    // A list that fits one frame is sent as bare records from the first byte. A
    // longer one is split into pages, each carrying a header that says where in
    // the sender's list its records begin. That header is not a whole record,
    // so the remainder is what tells the two forms apart - and a payload that
    // is neither is refused rather than read from byte zero, which would shift
    // every record by the header's width and report a full set of plausible
    // addresses belonging to no bay.
    let (first, total, body) = match payload.len() % V2IP_SOURCE_RECORD {
        0 => (0, payload.len() / V2IP_SOURCE_RECORD, payload),
        V2IP_SOURCE_PAGE_HEADER => {
            let Some(body) = payload.get(V2IP_SOURCE_PAGE_HEADER..) else {
                return;
            };
            (
                usize::from(u16_at(payload, 0)),
                usize::from(u16_at(payload, 2)),
                body,
            )
        }
        _ => return,
    };
    let sources: Vec<V2ipStreamSources> = body
        .chunks_exact(V2IP_SOURCE_RECORD)
        .map(|record| V2ipStreamSources {
            uid: uid_at(record, 0),
            video: stream_source(StreamKind::Video, record, 16),
            audio: stream_source(StreamKind::Audio, record, 24),
            anc: stream_source(StreamKind::Anc, record, 32),
            arc: None,
        })
        .collect();
    if let Some(device) = state.device_mut(rx.sender()) {
        device.merge_v2ip_sources(first, total, &sources, ev);
        // Whatever it lists, as a unit takes it: a device that is not a OneIP
        // one is not brought online by this frame.
        if device.is_v2ip() {
            device.bays_arrived = true;
        }
    }
}

/// Applies the source switch a mesh master broadcasts, which names the sink by
/// uid and the streams it is now subscribed to by group address. A unit
/// takes it only from management.
pub(super) fn v2ip_source_switch(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let target = rx.uid_or_zero(0);
    if !takes_command(state, rx.sender(), target) {
        return;
    }
    let payload = rx.frame.payload();
    let Some(body) = payload.get(16..24) else {
        return;
    };
    let video = ipv4_at(body, 0);
    let audio = ipv4_at(body, 4);
    let Some(sink) = state
        .device(target)
        .and_then(|d| d.first_output_port())
        .map(|port| BayUid::new(target, port))
    else {
        return;
    };
    let audio_follows = audio.is_unspecified();
    apply_stream_route(state, sink, video, audio, ev);
    // A sink told no audio address takes its audio from its video again.
    if audio_follows {
        if let Some(bay) = state.bay_mut(sink) {
            bay.set_audio_source(None, ev);
        }
    }
}

/// Applies a manual source switch, which carries the full stream triple and
/// optionally the audio format the sink should expect.
///
/// The frame is a route request addressed to the sink, and is applied to the
/// sink here rather than only announced as a request: every device on the mesh
/// writes an observed switch into its own record of the addressee, so leaving
/// the registry alone would make this client the only participant that does not
/// know where a sink was pointed. What the sink did about it is not
/// acknowledged - see `DeviceV2ipSink`. A unit takes it only from management,
/// and only at 40 bytes or more.
/// The shortest manual source switch a unit takes: the sink and three
/// streams of an address and a four-byte port each.
pub(super) const MANUAL_SWITCH_SIZE: usize = 40;

pub(super) fn v2ip_manual_source_switch(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let target = rx.uid_or_zero(0);
    let payload = rx.frame.payload();
    if payload.len() < MANUAL_SWITCH_SIZE || !takes_command(state, rx.sender(), target) {
        return;
    }
    let video = stream_source(StreamKind::Video, payload, 16);
    let audio = stream_source(StreamKind::Audio, payload, 24);
    let anc = stream_source(StreamKind::Anc, payload, 32);

    if let Some(sink) = state
        .device(target)
        .and_then(|d| d.first_output_port())
        .map(|port| BayUid::new(target, port))
    {
        apply_stream_route(state, sink, video.ip, audio.ip, ev);
    }

    let sink = DeviceV2ipSink {
        addresses: V2ipStreamSources {
            uid: DeviceUid::ZERO,
            video,
            audio,
            anc,
            arc: None,
        },
        audio_fmt: payload.get(40..48).and_then(audio_format),
    };
    if let Some(device) = state.device_mut(target) {
        device.set_v2ip_sink(sink, ev);
    }
}

/// Points a sink at the source bays advertising the given groups, leaving a
/// stream that maps to no known bay alone.
fn apply_stream_route(
    state: &mut State,
    sink: BayUid,
    video_ip: Ipv4Addr,
    audio_ip: Ipv4Addr,
    ev: &mut Vec<Event>,
) {
    let video = state.bay_by_stream_ip(video_ip, false);
    let audio = state.bay_by_stream_ip(audio_ip, true);
    if let Some(bay) = state.bay_mut(sink) {
        if let Some(video) = video {
            bay.set_video_source(Some(video), ev);
        }
        if let Some(audio) = audio {
            bay.set_audio_source(Some(audio), ev);
        }
    }
}

/// The device a OneIP configuration frame is about, or `None` when nothing on
/// the network would act on it.
///
/// The payload names its subject in the first sixteen bytes, and that is what
/// decides whose configuration this is - not who sent it. Equal to the sender
/// it is a device describing itself, which is what almost every one of these
/// frames is. Different, it is a write for the device it names, and a receiver
/// takes one only from a sender it treats as management. Anything else is
/// dropped rather than filed against the sender, because a frame the network
/// ignores must not move a record here.
pub(super) fn v2ip_config_subject(state: &State, rx: &Rx<'_>, p: &[u8]) -> Option<DeviceUid> {
    let subject = uid_at(p, 0);
    if subject == rx.sender() {
        return Some(subject);
    }
    // An unknown subject is dropped, as it is on a device: there is no record
    // to move, and inventing one from a third party's description would create
    // a device nothing has been heard from.
    state.device(subject)?;
    manages(state, rx.sender(), subject).then_some(subject)
}

/// The sink a mirror or filter frame is about, as [`v2ip_config_subject`]
/// finds it, except that a unit on released firmware takes one from any
/// sender, as [`takes_command`] says.
pub(super) fn command_subject(state: &State, rx: &Rx<'_>, p: &[u8]) -> Option<DeviceUid> {
    let subject = uid_at(p, 0);
    if subject == rx.sender() {
        return Some(subject);
    }
    state.device(subject)?;
    takes_command(state, rx.sender(), subject).then_some(subject)
}

/// The protocol from which a unit takes a command for itself, or another
/// unit's, only from management.
const MANAGEMENT_ONLY_SINCE: u16 = 0x2F;

/// Whether `subject` takes a command from `sender`: from management only
/// since [`MANAGEMENT_ONLY_SINCE`], and from any sender on firmware before it,
/// which every released unit runs.
pub(super) fn takes_command(state: &State, sender: DeviceUid, subject: DeviceUid) -> bool {
    manages(state, sender, subject)
        || state
            .device(subject)
            .is_some_and(|d| d.hello.supported_protocol < MANAGEMENT_ONLY_SINCE)
}

/// Whether a device takes a write about `subject` from `sender`, as a unit
/// judges it: the sender announces [`DeviceFeature::MANAGER`], or it is the
/// controller the subject follows.
///
/// This client judges a write about itself as a unit does one about itself:
/// against the controller it follows.
///
/// Which controller that is comes from the mesh membership the subject
/// reports. Until it has reported one, which is the case for as long as a
/// broadcast period after this client starts, the controller's own
/// announcement of [`DeviceFeature::MESH_MASTER`] stands in for it.
pub(super) fn manages(state: &State, sender: DeviceUid, subject: DeviceUid) -> bool {
    if state.authority_withheld {
        return false;
    }
    if subject == state.uid {
        return state.manages_this_client(sender);
    }
    let Some(from) = state.device(sender) else {
        return false;
    };
    if from.hello.features.has(DeviceFeature::MANAGER) {
        return true;
    }
    match state.device(subject).map(|d| d.mesh_master) {
        Some(master) if !master.is_zero() => master == sender,
        _ => from.hello.features.has(DeviceFeature::MESH_MASTER),
    }
}

/// Which scaling flag bits may be believed from this sender: every defined
/// one from a sender announcing `CONFIG_INITIALISED`, and none from any
/// other, as a unit has it.
///
/// A sender without the announcement builds the block over an uninitialised
/// stack local, so its mode, refresh and flags can all be junk. No released
/// build announces it, so a released unit's scaling is not read at all.
fn scaling_flag_mask(state: &State, rx: &Rx<'_>) -> u8 {
    if state
        .device(rx.sender())
        .is_some_and(Device::config_initialised)
    {
        SCALING_FLAGS_DEFINED
    } else {
        0
    }
}

/// The configuration block as it was before the tiling window was appended to
/// it, which is the shortest whole one any sender emits.
///
/// Every field ahead of the window sits at the same offset in both forms, so a
/// sender of this one is decoded in full rather than refused: it is a complete
/// configuration, just an older one.
pub(super) const V2IP_CONFIG_SIZE_BASE: usize = 64;

/// The configuration block with the tiling window on the end.
const V2IP_CONFIG_SIZE: usize = 88;

/// The sink block the options extension opens with.
const V2IP_SINK_SIZE: usize = 32;

/// Where the processor's feature word sits, behind the sink block at the end of
/// the options extension.
const V2IP_CODEC_AT: usize = V2IP_CONFIG_SIZE + V2IP_SINK_SIZE;
const V2IP_CODEC_SIZE: usize = 8;

/// Where the device settings sit, behind the processor's feature word.
const V2IP_SETTINGS_AT: usize = V2IP_CODEC_AT + V2IP_CODEC_SIZE;
/// The settings up to the idle minutes, which is all a sender that predates
/// the power save schedule carries.
const V2IP_SETTINGS_SIZE: usize = 16;
/// The power save schedule, behind the idle minutes: seven start times, then
/// seven end times.
const V2IP_SCHEDULE_AT: usize = V2IP_SETTINGS_AT + V2IP_SETTINGS_SIZE;
const V2IP_SCHEDULE_SIZE: usize = 28;

/// The PTP settings, behind the schedule: mode, domain and priority1, one byte
/// each.
const V2IP_PTP_SETTINGS_AT: usize = V2IP_SCHEDULE_AT + V2IP_SCHEDULE_SIZE;
const V2IP_PTP_SETTINGS_SIZE: usize = 3;

/// The power save level, the last byte of the settings block.
const V2IP_POWER_SAVE_LEVEL_AT: usize = V2IP_PTP_SETTINGS_AT + V2IP_PTP_SETTINGS_SIZE;

/// The VLAN configuration, behind the whole 48-byte settings block.
const V2IP_VLAN_AT: usize = V2IP_SETTINGS_AT + 48;
const V2IP_VLAN_SIZE: usize = 16;

/// The PTP state, behind the VLAN configuration.
const V2IP_PTP_AT: usize = V2IP_VLAN_AT + V2IP_VLAN_SIZE;
const V2IP_PTP_SIZE: usize = 24;

/// The PTP message settings, behind the PTP state.
const V2IP_PTP_MESSAGES_AT: usize = V2IP_PTP_AT + V2IP_PTP_SIZE;
const V2IP_PTP_MESSAGES_SIZE: usize = 8;
/// Where in that block the stream TTL is, which only a longer block holds.
const V2IP_STREAM_TTL_AT: usize = 8;
/// Where in that block the output's rotation and its step are, each a u16.
const V2IP_SINK_ROTATION_AT: usize = 10;
const V2IP_SINK_ROTATION_STEP_AT: usize = 12;

/// The valid word of the settings past `valid`'s 32 bits, then the downmix's
/// mode, level, LFE percent, state and channels, at the end of the settings
/// block.
const V2IP_VALID_EXT_AT: usize = V2IP_PTP_MESSAGES_AT + 16;
const V2IP_DOWNMIX_AT: usize = V2IP_VALID_EXT_AT + 4;
const V2IP_DOWNMIX_SIZE: usize = 5;
/// The live preview's group, an address in network order behind the downmix
/// and three reserved bytes.
const V2IP_PREVIEW_AT: usize = V2IP_DOWNMIX_AT + V2IP_DOWNMIX_SIZE + 3;
const V2IP_PREVIEW_SIZE: usize = 4;
/// The locale's name, NUL padded, at the end of the settings block.
const V2IP_LOCALE_AT: usize = V2IP_PREVIEW_AT + V2IP_PREVIEW_SIZE;

/// Reads a settings block, the last block of its frame, and clears the bits
/// of `valid` whose values it is too short to hold: the three PTP intervals as
/// signed bytes, the announce timeout and the DSCP, then the SAP expiry in
/// minutes, the SAP interval in seconds, from 8 the stream TTL, and from 10
/// the output's rotation and its step.
pub(super) fn ptp_messages(m: &[u8], valid: &mut V2ipDeviceSetting) -> V2ipPtpMessages {
    if m.len() < V2IP_PTP_MESSAGES_SIZE {
        *valid = valid.without(V2ipDeviceSetting::SETTINGS_BLOCK);
        return V2ipPtpMessages::default();
    }
    let stream_ttl = m.get(V2IP_STREAM_TTL_AT).copied();
    if stream_ttl.is_none() {
        *valid = valid.without(V2ipDeviceSetting::STREAM_TTL);
    }
    let rotation = m.len() >= V2IP_SINK_ROTATION_STEP_AT + 2;
    if !rotation {
        *valid = valid.without(V2ipDeviceSetting::SINK_ROTATION);
    }
    let at = |i| if rotation { u16_at(m, i) } else { 0 };
    V2ipPtpMessages {
        log_announce_interval: m[0] as i8,
        log_sync_interval: m[1] as i8,
        log_delay_req_interval: m[2] as i8,
        announce_timeout: m[3],
        dscp: m[4],
        sap_expire_min: m[5],
        sap_interval_s: u16_at(m, 6),
        stream_ttl: stream_ttl.unwrap_or(0),
        sink_rotation: at(V2IP_SINK_ROTATION_AT),
        sink_rotation_step: at(V2IP_SINK_ROTATION_STEP_AT),
    }
}

/// Applies a device's OneIP encoder configuration, and the tiling and sink
/// blocks a longer frame appends to it.
///
/// Every block lands on the device the payload names, which is the sender only
/// when the sender is describing itself.
pub(super) fn v2ip_device_configuration(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    // A whole configuration or nothing. Shorter than the oldest complete form is
    // a frame no device anywhere acts on, and the fields it does carry are not
    // worth holding a configuration nothing else believes in.
    if p.len() < V2IP_CONFIG_SIZE_BASE {
        return;
    }
    let Some(subject) = v2ip_config_subject(state, rx, p) else {
        return;
    };
    let tx_rate = p.get(40).copied().filter(|rate| {
        (crate::wire::V2IP_SOURCE_RATE_MIN..=crate::wire::V2IP_SOURCE_RATE_MAX).contains(rate)
    });
    let details = DeviceV2ipDetails {
        video: stream_source(StreamKind::Video, p, 16),
        audio: stream_source(StreamKind::Audio, p, 24),
        anc: stream_source(StreamKind::Anc, p, 32),
        arc: stream_source(StreamKind::Arc, p, 48),
        tx_rate,
        dscp: V2ipDscpConfig {
            video: crate::types::parse_dscp(byte(p, 41)),
            audio: crate::types::parse_dscp(byte(p, 42)),
            anc: crate::types::parse_dscp(byte(p, 43)),
        },
        scaling: V2ipScalingSettings {
            mode: MxrSignalType::from_wire(u16_at(p, 56)),
            refresh: u16_at(p, 58),
            // With no validity bit read, neither is the mode or refresh.
            flags: byte(p, 60) & scaling_flag_mask(state, rx),
        },
    };
    // A sink's own report carries its whole scaling state, so one with the
    // options but no mode says manual scaling is off. Only from a sender that
    // initialises the block: from any other, the options bit may be junk.
    let whole_scaling = subject == rx.sender()
        && state
            .device(subject)
            .is_some_and(Device::config_initialised)
        && details.scaling.flags & SCALING_FLAG_OPTIONS_VALID != 0;
    if let Some(device) = state.device_mut(subject) {
        device.set_v2ip_details(details, whole_scaling, ev);
    }

    // The tiling window was appended to the configuration, so a sender that
    // predates it stops in front of it and the length is what says it is there.
    // It carries no validity flag of its own; its uid is the marker. Every path
    // that produces a real window stamps it, and a controller writing any other
    // field sends the block zeroed - so a zero uid means "not carried" while a
    // set uid with zero geometry is a real clear.
    //
    // As with the processor word below, the length test cannot be observed to
    // fail: a window that is not there reads as a zero uid through a
    // bounds-checked accessor, which is already the marker for absent. It stays
    // because whether the block is present is a question about the frame's
    // shape, and leaving it to the marker would make that depend on the
    // accessor's out-of-range value rather than on the length.
    let target = uid_at(p, 64);
    if p.len() >= V2IP_CONFIG_SIZE && !target.is_zero() {
        let tiling = V2ipTilingConfig {
            target,
            pos_x: u16_at(p, 80),
            pos_y: u16_at(p, 82),
            width: u16_at(p, 84),
            height: u16_at(p, 86),
        };
        if let Some(device) = state.device_mut(subject) {
            device.set_tiling(tiling, ev);
        }
    }

    // Everything past the configuration is the options extension, found by
    // length alone: each block that was appended to it left every offset ahead
    // of it where it was, so no stamp distinguishes the forms and a sender that
    // predates a block simply stops short of it.
    //
    // The sink block is a device's own report. A controller writing another
    // device's configuration sends it zeroed, because it has nothing to say
    // about that sink's subscription, and caching those zeros would clear
    // every reader's record of the route on each unrelated write.
    if p.len() >= V2IP_CONFIG_SIZE + V2IP_SINK_SIZE && subject == rx.sender() {
        let sink = DeviceV2ipSink {
            addresses: V2ipStreamSources {
                uid: DeviceUid::ZERO,
                video: stream_source(StreamKind::Video, p, 88),
                audio: stream_source(StreamKind::Audio, p, 96),
                anc: stream_source(StreamKind::Anc, p, 104),
                arc: None,
            },
            audio_fmt: p.get(112..120).and_then(audio_format),
        };
        if let Some(device) = state.device_mut(subject) {
            device.set_v2ip_sink(sink, ev);
        }
    }

    // A device's processor features are its own. It fills the word in only on
    // the frame describing itself and leaves it zero on one it sends to
    // configure another device, so a write about a third party says nothing
    // about that party's processor - and caching its zero would report a device
    // as supporting nothing on the strength of a frame that never asked it.
    //
    // Zero from the device itself is no better: the mask is empty until the
    // processor answers after boot, and an older processor answers with none of
    // the optional commands. The two are identical on the wire, so an empty
    // mask stays unknown rather than becoming an empty capability set.
    //
    // The length test cannot be observed to fail while that is true - a word
    // that is not there reads as zero through a bounds-checked accessor, and an
    // absent mask and an empty one mean the same thing to a caller. It stays
    // because it is the rule that decides whether the field is present, which
    // is a different question from what it holds: read the two as one and the
    // presence of a field silently depends on zero meaning "not reported".
    if p.len() >= V2IP_CODEC_AT + V2IP_CODEC_SIZE && subject == rx.sender() {
        let features = V2ipFpgaFeature::from_bits(u64_at(p, V2IP_CODEC_AT));
        if !features.is_empty() {
            if let Some(device) = state.device_mut(subject) {
                device.set_v2ip_features(features, ev);
            }
        }
    }

    // The device reports every setting it has. A controller sends only the
    // ones it changes, and the device applies only those it has, so a write
    // is cached as far as the device will take it and no further.
    if let Some(s) = p.get(V2IP_SETTINGS_AT..V2IP_SETTINGS_AT + V2IP_SETTINGS_SIZE) {
        let mut frame = V2ipDeviceSettings {
            valid: V2ipDeviceSetting::from_bits(u32_at(s, 0)),
            flags: V2ipDeviceSetting::from_bits(u32_at(s, 4)),
            ir_profiles: u32_at(s, 8),
            ir_profile: s[12] as i8,
            ir_profile_sink: s[13] as i8,
            auto_power_save: u16_at(s, 14),
            power_save: V2ipPowerSaveSchedule::default(),
            ptp_mode: V2ipPtpMode::OFF,
            ptp_domain: 0,
            ptp_priority1: 0,
            power_save_level: V2ipPowerSaveLevel::NONE,
            ptp_messages: V2ipPtpMessages::default(),
        };
        match p.get(V2IP_SCHEDULE_AT..V2IP_SCHEDULE_AT + V2IP_SCHEDULE_SIZE) {
            Some(w) => {
                for day in 0..7 {
                    frame.power_save.start[day] = u16_at(w, 2 * day);
                    frame.power_save.end[day] = u16_at(w, 14 + 2 * day);
                }
            }
            // A bit claiming the schedule in a frame too short to hold it.
            None => {
                frame.valid = frame.valid.without(V2ipDeviceSetting::POWER_SAVE_SCHEDULE);
            }
        }
        match p.get(V2IP_PTP_SETTINGS_AT..V2IP_PTP_SETTINGS_AT + V2IP_PTP_SETTINGS_SIZE) {
            Some(t) => {
                frame.ptp_mode = V2ipPtpMode::from_wire(t[0]);
                frame.ptp_domain = t[1];
                frame.ptp_priority1 = t[2];
            }
            None => {
                frame.valid = frame.valid.without(V2ipDeviceSetting::PTP_SETTINGS);
            }
        }
        match p.get(V2IP_POWER_SAVE_LEVEL_AT) {
            Some(level) => frame.power_save_level = V2ipPowerSaveLevel::from_wire(*level),
            None => {
                frame.valid = frame.valid.without(V2ipDeviceSetting::POWER_SAVE_LEVEL);
            }
        }
        // The message settings' values travel in a block of their own behind
        // the PTP state, so their bits mean nothing in a frame without it.
        let block = p.get(V2IP_PTP_MESSAGES_AT..).unwrap_or_default();
        frame.ptp_messages = ptp_messages(block, &mut frame.valid);
        if let Some(device) = state.device_mut(subject) {
            let frame = if subject == rx.sender() {
                frame
            } else {
                frame.as_applied_to(&device.v2ip_settings.unwrap_or_default())
            };
            device.merge_v2ip_settings(frame, ev);
        }
    }

    // The downmix ends the settings block, behind a valid word of its own. A
    // device reporting itself in a block that holds it says whether it has
    // one. A write is applied as the device applies it: only to one that
    // reports a downmix, and never to what only the device reports.
    if let Some(d) = p.get(V2IP_DOWNMIX_AT..V2IP_DOWNMIX_AT + V2IP_DOWNMIX_SIZE) {
        let carried = u32_at(p, V2IP_VALID_EXT_AT) & V2IP_SETTING_EXT_DOWNMIX != 0;
        let frame = V2ipDownmix {
            mode: V2ipDownmixMode::from_wire(d[0]),
            level: V2ipDownmixLevel::from_wire(d[1]),
            lfe: d[2],
            status: Some(V2ipDownmixStatus {
                state: d[3],
                channels: d[4],
            }),
        };
        if let Some(device) = state.device_mut(subject) {
            if subject == rx.sender() {
                device.set_v2ip_downmix(carried.then_some(frame), ev);
            } else if let Some(reported) = device.v2ip_downmix.filter(|_| carried) {
                device.set_v2ip_downmix(Some(reported.written(frame)), ev);
            }
        }
    }

    // A device without locales ignores a write of one, so only one that reports a locale takes it.
    if let Some(name) = p.get(V2IP_LOCALE_AT..V2IP_LOCALE_AT + V2IP_LOCALE_MAX) {
        let carried = u32_at(p, V2IP_VALID_EXT_AT) & V2IP_SETTING_EXT_LOCALE != 0;
        let locale = carried.then(|| cstr(name));
        if let Some(device) = state.device_mut(subject) {
            if subject == rx.sender() || (locale.is_some() && device.v2ip_locale.is_some()) {
                device.set_v2ip_locale(locale, ev);
            }
        }
    }

    // Only the device reports where it sends its preview: a block without the
    // group, or with 0, is firmware that sends none.
    if subject == rx.sender() {
        let preview = p
            .get(V2IP_PREVIEW_AT..V2IP_PREVIEW_AT + V2IP_PREVIEW_SIZE)
            .map(|g| ipv4_at(g, 0))
            .filter(|g| !g.is_unspecified());
        if let Some(device) = state.device_mut(subject) {
            device.set_v2ip_preview(preview, ev);
        }
    }

    // Only the device knows what it runs. A controller's frame about it is a
    // write the device may yet revert, or the confirmation of one.
    if subject == rx.sender() {
        if let Some(v) = p.get(V2IP_VLAN_AT..V2IP_VLAN_AT + V2IP_VLAN_SIZE) {
            let flags = V2ipVlanFlag::from_bits(u16_at(v, 0));
            if flags.has(V2ipVlanFlag::VALID) {
                let vlan = V2ipVlan {
                    flags,
                    device: u16_at(v, 2),
                    port: [u16_at(v, 4), u16_at(v, 6), u16_at(v, 8)],
                    uplink: v[10],
                    active_uplink: v[11],
                    revert_s: v[12],
                };
                if let Some(device) = state.device_mut(subject) {
                    device.set_v2ip_vlan(vlan, ev);
                }
            }
        }
    }

    // Only the device can read its own video processor, so a controller's
    // frame about it carries none. Without the valid bit the device has no
    // state to report, which replaces whatever it reported before.
    if subject == rx.sender() {
        if let Some(t) = p.get(V2IP_PTP_AT..V2IP_PTP_AT + V2IP_PTP_SIZE) {
            let flags = V2ipPtpFlag::from_bits(t[0]);
            let ptp = flags.has(V2ipPtpFlag::VALID).then(|| V2ipPtpState {
                flags,
                mode: V2ipPtpMode::from_wire(t[1]),
                domain: t[2],
                port_state: t[3],
                lock: V2ipPtpLock::from_wire(t[4]),
                clock_identity: eight(&t[8..16]),
                grandmaster_identity: eight(&t[16..24]),
            });
            if let Some(device) = state.device_mut(subject) {
                device.set_v2ip_ptp(ptp, ev);
            }
        }
    }
}

/// The length of a hide: uid, port and flag, padded to a multiple of eight.
pub(super) const BAY_HIDE_SIZE: usize = 24;

pub(super) fn bay_hide(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    // A unit takes it only from management, and only with its padding.
    let target = rx.uid_or_zero(0);
    if rx.frame.payload().len() < BAY_HIDE_SIZE || !takes_command(state, rx.sender(), target) {
        return;
    }
    let Some(port) = rx.frame.u16(16) else {
        return;
    };
    let hidden = if rx.frame.boolean(18) {
        HiddenStatus::Hidden
    } else {
        HiddenStatus::Visible
    };
    if let Some(bay) = state.bay_mut(BayUid::new(target, port)) {
        bay.apply_hidden(hidden, ev);
    }
}

/// Width of one `mxr_bay_status` record: 28 bytes of fields, padded to 8.
const BAY_STATUS_RECORD: usize = 32;

/// Applies a bay status report, one record per bay.
///
/// A frame packs as many records as the sender has bays to report, so every
/// whole record is read rather than only the first. A frame shorter than one
/// record still carries its one bay, read as far as it goes.
pub(super) fn bay_status(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    // Whole records only; a unit ignores bytes behind the last.
    for record in rx.frame.payload().chunks_exact(BAY_STATUS_RECORD) {
        bay_status_record(state, rx.sender(), record, rx.timestamp, ev);
    }
}

/// Applies one bay status record.
///
/// `mxr_bay_status.local_bay` is an `mbay_port_id`, so it is a `u16` at 0.
/// Reading its high byte at 1 yields zero for every real port and finds no bay
/// at all.
fn bay_status_record(
    state: &mut State,
    sender: DeviceUid,
    record: &[u8],
    now: std::time::Instant,
    ev: &mut Vec<Event>,
) {
    let Some(port) = record.get(..2).map(|_| u16_at(record, 0)) else {
        return;
    };
    let Some(device) = state.device(sender) else {
        return;
    };
    if device.bay(port).is_none() {
        return;
    }
    let is_v2ip = device.is_v2ip();
    let features = record.get(24..28).map(|_| u32_at(record, 24));
    let Some(status) = record
        .get(20..24)
        .map(|_| BayStatus::from_bits(u32_at(record, 20)))
    else {
        return;
    };
    // `mxr_cfg_signal` is a 14-byte description followed by a 2-byte signal
    // type, so the description stops at 14 rather than running into the type.
    let description = record.get(2..16).map(cstr);

    if let Some(bay) = state.bay_mut(BayUid::new(sender, port)) {
        if let Some(features) = features {
            bay.features = crate::wire::BayFeatures::from_bits(features);
        }
        bay.apply_bay_status(status, now, ev);
        // A OneIP source reporting a signal describes it in its own detailed
        // report, which carries the frame rate this field has no room for.
        if !status.has(BayStatus::SIGNAL_DETECTED) || !is_v2ip {
            bay.apply_signal_status(status.has(BayStatus::SIGNAL_DETECTED), description, ev);
        }
    }
}

/// Width of one record in the link configuration frame.
const LINK_RECORD: usize = 38;

/// Merges one page of link descriptors into the link registry, paged the same
/// way as the bay configuration.
pub(super) fn links(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let sender = rx.sender();
    let records: Vec<(u16, String, String, u32)> = rx
        .frame
        .payload()
        .chunks_exact(LINK_RECORD)
        .map(|record| {
            (
                u16::from(byte(record, 0)),
                crate::wire::cstr(&record[2..18]),
                crate::wire::cstr(&record[18..34]),
                u32_at(record, 34),
            )
        })
        .collect();
    for (port, linked_serial, linked_bay, features) in records {
        let origin = BayUid::new(sender, port);
        // A record naming a bay this client has not seen is dropped rather
        // than held, matching what a device does with the same frame, and the
        // device re-sends.
        if state.bay(origin).is_none() {
            continue;
        }
        state.update_link(origin, linked_serial, linked_bay, features, ev);
    }
    // The page counts as the list having been reported whatever landed, which
    // is the whole of what the link configuration establishes. Most of a OneIP
    // device's bays own no record, so a record per bay is a total no device
    // reaches.
    if let Some(device) = state.device_mut(sender) {
        device.note_link_config(rx.timestamp, ev);
    }
}

/// Applies a mirror report: which device's output this one is repeating.
/// Applies which sink a sink mirrors: a unit's report on its own sink, or
/// management setting it.
pub(super) fn mirror_status(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    if p.len() < MIRROR_SIZE {
        return;
    }
    let Some(sink) = command_subject(state, rx, p) else {
        return;
    };
    let Some(port) = state.device(sink).and_then(|d| d.first_output_port()) else {
        return;
    };
    // All zero and all ones both mean the sink mirrors nothing.
    let master = uid_at(p, 16);
    let none = master.is_zero() || master.as_bytes() == &[0xFF; 16] || master == sink;
    let mirror = BayMirrorStatus {
        target: (!none).then(|| BayUid::new(master, 0)),
    };
    if let Some(bay) = state.bay_mut(BayUid::new(sink, port)) {
        bay.set_mirroring(mirror, ev);
    }
}

/// The length of a mirror report: the sink, then the sink it mirrors.
const MIRROR_SIZE: usize = 32;

/// The protocol version from which a mesh operation is acted on at all.
///
/// Below this the opcode's own receiver ignores the frame, so a client that
/// read one anyway would take a mesh master from a frame no device acted on.
/// It is not this opcode's table entry: that is 0x1D, the version its
/// report-controller operation grew a second parameter at.
///
/// This is the one version test on a receive path here that a length cannot
/// replace. The operation struct is fixed size, and what changed at this
/// version is what its bytes mean rather than how many there are, so every form
/// of it measures the same and nothing about the payload distinguishes them.
/// Senders below this are still on the network, and their operations are
/// ignored deliberately rather than missed.
const MESH_OPERATION_PROTOCOL: u16 = 0x1A;

/// The protocol version from which a controller report carries the installer
/// id in its second word. Below it units read no installer from the frame.
const MESH_REPORT_INSTALLER_PROTOCOL: u16 = 0x1D;

/// The mesh operation a frame carries, `None` for one no unit takes.
pub(super) fn read_mesh_operation(frame: &Frame<'_>) -> Option<MeshOperation> {
    if frame.payload().len() < MESH_OPERATION_SIZE || frame.protocol() < MESH_OPERATION_PROTOCOL {
        return None;
    }
    // A unit reads the token and flags only from a payload carrying both.
    let (token, flags) = match (frame.u32(40), frame.u32(44)) {
        (Some(token), Some(flags)) => (token, flags),
        _ => (0, 0),
    };
    Some(MeshOperation {
        kind: MeshOperationKind::from_wire(frame.u8(0)?),
        target: frame.uid(4)?,
        param: frame.uid(20)?,
        token,
        flags: MeshOperationFlag::from_bits(flags),
    })
}

pub(super) fn mesh_operation(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(mut operation) = read_mesh_operation(&rx.frame) else {
        return;
    };
    let target = operation.target;
    let sender = rx.sender();
    match operation.kind {
        MeshOperationKind::REPORT_MEMBERSHIP => {
            if let Some(device) = state.device_mut(sender) {
                device.set_mesh_master(
                    target,
                    operation.membership_lost(),
                    operation.membership_token(),
                    ev,
                );
            }
        }
        MeshOperationKind::REPORT_CONTROLLER => {
            if rx.frame.protocol() < MESH_REPORT_INSTALLER_PROTOCOL {
                operation = MeshOperation::report_controller(target, operation.priority(), 0);
            }
            let report = MeshControllerReport {
                priority: operation.priority(),
                installer: operation.installer(),
            };
            if target == sender {
                if let Some(device) = state.device_mut(sender) {
                    device.set_mesh_controller_report(report, ev);
                }
            }
        }
        _ => ev.push(Event::MeshOperationReceived {
            device: sender,
            operation,
        }),
    }
}

/// Records which source device each OneIP bay stands in for.
///
/// The first `u16` packs the record count above a direction bit, and the
/// second is the port of the bay the page starts at. A device may split its
/// list over several pages, so each is filed on its own and none replaces what
/// another said.
pub(super) fn v2ip_bay_mapping(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    let (Some(header), Some(first_port)) = (f.u16(0), f.u16(2)) else {
        return;
    };
    // A unit takes no page shorter than the uids it counts.
    let count = usize::from(header >> 1);
    if f.payload().len() < 8 + 16 * count {
        return;
    }
    let page: Vec<DeviceUid> = (0..count).filter_map(|i| f.uid(8 + 16 * i)).collect();
    let Some(device) = state.device_mut(rx.sender()) else {
        return;
    };
    for (bay, change) in device.set_v2ip_bay_mapping_page(first_port, &page) {
        ev.push(match change {
            MeshBayChange::Registered => Event::BayRegistered { bay },
            // The bay now describes another unit's bay, under that one's name.
            MeshBayChange::Remapped => Event::NameChanged {
                bay,
                name: state
                    .bay(bay)
                    .map(|b| state.described(b).user_name().to_owned())
                    .unwrap_or_default(),
            },
        });
    }
}

/// Records the time zone a device announces for its mesh: the IANA name, then
/// the POSIX rule, each a NUL-terminated string in a fixed field.
pub(super) fn time_zone(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    let (Some(zone), Some(rule)) = (
        p.get(..TIME_ZONE_NAME_LEN),
        p.get(TIME_ZONE_NAME_LEN..TIME_ZONE_NAME_LEN + TIME_ZONE_RULE_LEN),
    ) else {
        return;
    };
    let time_zone = TimeZone {
        zone: cstr(zone),
        rule: cstr(rule),
    };
    if let Some(device) = state.device_mut(rx.sender()) {
        device.set_time_zone(time_zone, ev);
    }
}

/// Records the time a device announces: seconds since 1970 UTC, as a `u32`.
///
/// The mesh controller repeats it with every periodic broadcast, so no event
/// marks it; [`Remote::device_clock`](crate::Remote::device_clock) reads it.
pub(super) fn time(state: &mut State, rx: &Rx<'_>, _ev: &mut [Event]) {
    let Some(utc) = rx.frame.u32(0) else {
        return;
    };
    if let Some(device) = state.device_mut(rx.sender()) {
        device.clock = Some((utc, rx.timestamp));
    }
}

/// The size of every `V2IP_TESTCARD` frame.
const TESTCARD_SIZE: usize = 56;

/// The frame type of a sink's report of its test card; the other two, a
/// request and a change, are addressed to a sink and change nothing here.
const TESTCARD_STATE: u8 = 2;

/// Records the test card a sink reports: the sink's uid at 0, the type at 16,
/// the flags at 17, pattern and tone mode at 18 and 19, the colour u32 at 20,
/// then the tone - frequency u16 at 24, level i8 at 26, channels at 27, rate
/// u32 at 28 - the lip-sync - period and lead u16 at 32 and 34, offset u32 at
/// 36, beep u16 at 40 - two reserved bytes, and the counters u32 at 44, 48 and
/// 52.
///
/// A sink answers the device that asked, but on the group, so every device
/// hears it and records it against the sink the frame names.
pub(super) fn v2ip_testcard(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let p = rx.frame.payload();
    let Some(p) = p.get(..TESTCARD_SIZE) else {
        return;
    };
    // A unit takes a state only from the unit it describes, and only with a
    // pattern and tone mode it knows.
    if p[16] != TESTCARD_STATE
        || uid_at(p, 0) != rx.sender()
        || p[18] > V2ipTestPattern::CARD.to_wire()
        || p[19] > V2ipToneMode::BEEP.to_wire()
    {
        return;
    }
    let testcard = V2ipTestcard {
        flags: V2ipTestcardFlag::from_bits(p[17]),
        pattern: V2ipTestPattern::from_wire(p[18]),
        colour: u32_at(p, 20) & 0x00FF_FFFF,
        tone: V2ipTestTone {
            mode: V2ipToneMode::from_wire(p[19]),
            freq: u16_at(p, 24),
            level: p[26] as i8,
            channels: p[27],
            rate: u32_at(p, 28),
        },
        sync: V2ipTestSync {
            period: u16_at(p, 32),
            lead: u16_at(p, 34),
            offset: u32_at(p, 36),
            beep_ms: u16_at(p, 40),
        },
        frames: u32_at(p, 44),
        periods: u32_at(p, 48),
        marks: u32_at(p, 52),
    };
    if let Some(device) = state.device_mut(uid_at(p, 0)) {
        device.set_v2ip_testcard(testcard, ev);
    }
}

/// Width of one entry in a topology report: a uid, the mask, and four bytes of
/// padding that round the entry to a multiple of eight.
const TOPOLOGY_ENTRY: usize = 24;

pub(super) fn topology(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    // A unit takes whole entries only, and none from a ragged list.
    if rx.frame.payload().len() % TOPOLOGY_ENTRY != 0 {
        return;
    }
    let topology: Vec<TopologyEntry> = rx
        .frame
        .payload()
        .chunks_exact(TOPOLOGY_ENTRY)
        .map(|entry| TopologyEntry {
            uid: uid_at(entry, 0),
            mask: u32_at(entry, 16),
        })
        .collect();
    let Some(device) = state.device_mut(rx.sender()) else {
        return;
    };
    // Only a list differing byte for byte from the last reshapes the tree,
    // as on a unit.
    let raw = rx.frame.payload();
    if device.topology_raw != raw {
        device.topology_raw = raw.to_vec();
        let listed: Vec<DeviceUid> = topology.iter().map(|e| e.uid).collect();
        state.apply_topology(rx.sender(), &listed);
    }
    if let Some(device) = state.device_mut(rx.sender()) {
        device.set_topology(topology, ev);
    }
}

/// Applies a firmware version report for one component.
/// Where a firmware report's RTOS and loader block ends, and where the block
/// on the unit's own firmware and bootloader behind it ends.
const FW_RTOS_LOADER_END: usize = 152;
const FW_MCU_END: usize = 200;

pub(super) fn firmware_version(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let f = &rx.frame;
    let Some(firmware_type) = f.u8(0) else {
        return;
    };
    // Read at most the field's own width, but settle for what a peer sending a
    // short frame did give us rather than losing the whole report over a name.
    let available = f.payload().len().saturating_sub(12);
    let name_len = available.min(FW_VERSION_LEN);
    if name_len == 0 {
        return;
    }
    let (Some(version), Some(timestamp)) = (f.str(12, name_len), f.u32(8)) else {
        return;
    };
    let firmware_type = FirmwareType::from_wire(firmware_type);
    let mut versions = vec![FirmwareVersion {
        firmware_type,
        timestamp,
        version: version.clone(),
        hash: f.u32(4).unwrap_or(0),
    }];
    // A OneIP's FPGA report carries two more blocks behind its 144 bytes. The
    // first holds the hashes of the RTOS and loader images, which share the
    // FPGA's version and install time. The second describes the unit's own
    // firmware and its bootloader.
    let len = f.payload().len();
    if firmware_type == FirmwareType::FPGA && len >= FW_RTOS_LOADER_END {
        for (firmware_type, at) in [(FirmwareType::RTOS, 144), (FirmwareType::LOADER, 148)] {
            versions.push(FirmwareVersion {
                firmware_type,
                timestamp,
                version: version.clone(),
                hash: f.u32(at).unwrap_or(0),
            });
        }
    }
    if firmware_type == FirmwareType::FPGA && len >= FW_MCU_END {
        for (firmware_type, at, version_at) in [
            (FirmwareType::MCU, 152, 168),
            (FirmwareType::BOOTLOADER, 160, 184),
        ] {
            versions.push(FirmwareVersion {
                firmware_type,
                timestamp: f.u32(at + 4).unwrap_or(0),
                version: f.str(version_at, 16).unwrap_or_default(),
                hash: f.u32(at).unwrap_or(0),
            });
        }
    }
    if let Some(device) = state.device_mut(rx.sender()) {
        for version in versions {
            device.set_firmware_version(version, ev);
        }
    }
}

/// Applies a unit's system status, which a unit reports only about itself.
pub(super) fn system_status(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(status) = rx.frame.u16(16) else {
        return;
    };
    if rx.frame.uid(0) != Some(rx.sender()) {
        return;
    }
    let message = rx.frame.str_to_end(18).unwrap_or_default();
    if let Some(device) = state.device_mut(rx.sender()) {
        device.set_system_status(status, message, ev);
    }
}

// ---- shared readers ----

pub(super) fn byte(p: &[u8], idx: usize) -> u8 {
    p.get(idx).copied().unwrap_or(0)
}

pub(super) fn u16_at(p: &[u8], idx: usize) -> u16 {
    p.get(idx..idx + 2)
        .and_then(|b| <[u8; 2]>::try_from(b).ok())
        .map_or(0, u16::from_le_bytes)
}

pub(super) fn u32_at(p: &[u8], idx: usize) -> u32 {
    p.get(idx..idx + 4)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map_or(0, u32::from_le_bytes)
}

pub(super) fn u64_at(p: &[u8], idx: usize) -> u64 {
    p.get(idx..idx + 8)
        .and_then(|b| <[u8; 8]>::try_from(b).ok())
        .map_or(0, u64::from_le_bytes)
}

/// Eight bytes as an array, zero where `p` is shorter.
fn eight(p: &[u8]) -> [u8; 8] {
    let mut out = [0; 8];
    for (o, b) in out.iter_mut().zip(p) {
        *o = *b;
    }
    out
}

pub(super) fn uid_at(p: &[u8], idx: usize) -> DeviceUid {
    p.get(idx..idx + 16)
        .and_then(|b| <[u8; 16]>::try_from(b).ok())
        .map_or(DeviceUid::ZERO, DeviceUid::from_array)
}

/// Reads a network-order IPv4 address.
pub(super) fn ipv4_at(p: &[u8], idx: usize) -> Ipv4Addr {
    Ipv4Addr::new(
        byte(p, idx),
        byte(p, idx + 1),
        byte(p, idx + 2),
        byte(p, idx + 3),
    )
}

/// Reads a `v2ip_stream_addr`: an address and a port.
pub(super) fn stream_source(kind: StreamKind, p: &[u8], idx: usize) -> V2ipStreamSource {
    V2ipStreamSource {
        kind,
        ip: ipv4_at(p, idx),
        port: u16_at(p, idx + 4),
    }
}

/// Reads an audio format block, which is absent when it reports no channels.
pub(super) fn audio_format(p: &[u8]) -> Option<crate::types::V2ipAudioFormat> {
    let channels = byte(p, 4);
    (channels != 0).then(|| crate::types::V2ipAudioFormat {
        sample_rate: u32_at(p, 0),
        channels,
    })
}
