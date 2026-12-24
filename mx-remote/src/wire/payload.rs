// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Payload builders.
//!
//! Each function lays out one command payload from its firmware declaration.
//! They produce bytes only - a payload reaches the wire through the single
//! transmit path, which is what applies the per-opcode protocol floor.

use std::net::Ipv4Addr;

use crate::types::{
    AmpZoneSettings, MeshOperation, RcSettings, ThirdPartyVendor, UnitNetConfig, UnitStatus,
    V2ipAudioFormat, V2ipDeviceSettings, V2ipDownmix, V2ipPrivacy, V2ipPtpMessages,
    V2ipStreamSources, V2ipTestcard, V2ipTilingConfig, V2ipUnitRoute, V2ipUnitSignal, V2ipVlan,
    VideoWallOp, VideoWallWindow, VolumeMuteStatus, RC_STATUS_NAME_MAX, UNIT_MAX_TEMPERATURES,
    VIDEO_WALL_CLEARED,
};

use super::bayconfig::BAY_CONFIG_SIZE;
use super::constants::{
    TIME_ZONE_NAME_LEN, TIME_ZONE_RULE_LEN, V2IP_DSCP_SET, V2IP_LOCALE_MAX,
    V2IP_SETTING_EXT_DOWNMIX, V2IP_SETTING_EXT_LOCALE,
};
use super::enums::{
    BayFeatures, BayStatus, EdidProfile, MxrSignalType, RcAction, RcKey, UnitCommandFlag,
    UnitCommandKind, V2ipDeviceSetting,
};
use super::opcode::audio_sub;
use super::text::to_latin1;
use super::uid::DeviceUid;

/// Appends `value` as Latin-1 ([`to_latin1`]), truncated to `size`
/// characters and NUL-padded to `size` bytes.
pub(crate) fn append_fixed_str(dst: &mut Vec<u8>, value: &str, size: usize) {
    let end = dst.len() + size;
    dst.extend(to_latin1(value).take(size));
    dst.resize(end, 0);
}

/// One multicast stream destination.
///
/// 0.0.0.0 is how a caller says "no stream here", and firmware leaves that
/// stream where it is rather than tearing it down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StreamAddr {
    /// The group address.
    pub(crate) ip: Ipv4Addr,
    /// Destination UDP port.
    pub(crate) port: u16,
}

impl Default for StreamAddr {
    fn default() -> Self {
        Self {
            ip: Ipv4Addr::UNSPECIFIED,
            port: 0,
        }
    }
}

/// The video, audio and ancillary streams a OneIP sink is told to subscribe to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct V2ipStreams {
    /// Video stream destination.
    pub(crate) video: StreamAddr,
    /// Audio stream destination.
    pub(crate) audio: StreamAddr,
    /// Ancillary-data stream destination.
    pub(crate) anc: StreamAddr,
}

/// Appends a `v2ip_stream_addr`: an IPv4 address, a `u16` port and two pad bytes.
///
/// The two carry opposite byte orders. An address is held in network order, so
/// its octets go out as they are written down, while the port beside it is
/// little-endian like every other scalar here. Writing the address as a `u32`
/// reverses it, and stays invisible for as long as the addresses under test
/// read the same backwards.
pub(crate) fn append_stream_addr(dst: &mut Vec<u8>, addr: StreamAddr) {
    dst.extend_from_slice(&addr.ip.octets());
    dst.extend_from_slice(&addr.port.to_le_bytes());
    dst.extend_from_slice(&[0, 0]);
}

/// Builds the `V2IP_MANUAL_SRC_SWITCH` (0x24) payload.
///
/// The three stream addresses are named rather than passed as six positional
/// values, so a transposed pair is a compile error rather than a frame that
/// sends audio to the video group.
pub(crate) fn build_v2ip_manual_source_switch(
    target: DeviceUid,
    streams: V2ipStreams,
    format: Option<V2ipAudioFormat>,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(48);
    p.extend_from_slice(target.as_bytes());
    append_stream_addr(&mut p, streams.video);
    append_stream_addr(&mut p, streams.audio);
    append_stream_addr(&mut p, streams.anc);
    if let Some(f) = format {
        p.extend_from_slice(&f.wire());
    }
    p
}

/// Builds the `AUDIO_SET_VOLUME` (0x14) payload for one bay.
pub(crate) fn build_set_volume(target: DeviceUid, port: u16, volume: VolumeMuteStatus) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&port.to_le_bytes());
    p.extend_from_slice(&volume.wire());
    // mxr_set_volume_request is ALIGN(8): three bytes of trailing padding.
    p.extend_from_slice(&[0, 0, 0]);
    p
}

/// Builds the `V2IP_AUDIO` (0x43) command header: a `u16` sub-opcode, the
/// `u16` flags, which are zero on every command, and the target uid.
pub(crate) fn audio_cmd_header(sub_opcode: u16, target: DeviceUid) -> Vec<u8> {
    let mut h = Vec::with_capacity(20);
    h.extend_from_slice(&sub_opcode.to_le_bytes());
    h.extend_from_slice(&[0, 0]);
    h.extend_from_slice(target.as_bytes());
    h
}

/// Builds the endpoint/value pair a `V2IP_AUDIO` command carries after its header.
pub(crate) fn audio_param(endpoint_id: u16, param: u32) -> [u8; 8] {
    let e = endpoint_id.to_le_bytes();
    let v = param.to_le_bytes();
    [e[0], e[1], 0, 0, v[0], v[1], v[2], v[3]]
}

/// Builds the `V2IP_MULTIVIEWER` (0x42) payload: the target uid, the sub-opcode
/// at 16, seven pad bytes, and the command's own parameters from 24.
pub(crate) fn mv_cmd_payload(target: DeviceUid, sub_opcode: u8, args: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(24 + args.len());
    p.extend_from_slice(target.as_bytes());
    p.push(sub_opcode);
    p.extend_from_slice(&[0; 7]);
    p.extend_from_slice(args);
    p
}

/// Builds the `AMP_ZONE_SETTINGS` (0x3D) payload for the given target bay.
pub(crate) fn build_amp_zone_settings(
    target: DeviceUid,
    zone: u16,
    s: &AmpZoneSettings,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(56);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&zone.to_le_bytes());
    p.extend_from_slice(&[s.gain_left, s.gain_right, s.volume_min, s.volume_max]);
    // The u32 delays align to 4, so the padding sits ahead of them.
    p.extend_from_slice(&[0, 0]);
    p.extend_from_slice(&s.delay_left.to_le_bytes());
    p.extend_from_slice(&s.delay_right.to_le_bytes());
    p.extend_from_slice(&[s.bass, s.treble, s.bridged, s.power_mode, s.power_level]);
    // power_auto_time aligns to 4 in the same way.
    p.extend_from_slice(&[0, 0, 0]);
    p.extend_from_slice(&s.power_timeout.to_le_bytes());
    p.extend_from_slice(&s.eq_left);
    p.extend_from_slice(&s.eq_right);
    // mxr_amp_zone_settings is ALIGN(8), rounding 54 bytes up to 56.
    p.extend_from_slice(&[0, 0]);
    p
}

/// Builds the `AMP_DOLBY_STATE` (0x3E) request: the target uid, the Dolby
/// mode at 16 and the flags at 17, of which the amplifier takes bit 0
/// (PCM up-mix) alone.
pub(crate) fn build_amp_dolby_settings(target: DeviceUid, mode: u8, pcm_upmix: bool) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(target.as_bytes());
    p.push(mode);
    p.push(u8::from(pcm_upmix));
    // mxr_amp_dolby_settings is ALIGN(8), rounding 18 bytes up to 24.
    p.extend_from_slice(&[0; 6]);
    p
}

/// Builds the `MX_SET_ROUTE` (0x09) payload, `mxr_routing_change_request`,
/// packed: the serial of the device to act on, the sink and source port ids,
/// and `no_power_on`, sent as 0. 21 bytes.
pub(crate) fn build_set_route(serial: &str, sink: u16, source: u16) -> Vec<u8> {
    let mut p = Vec::with_capacity(21);
    append_fixed_str(&mut p, serial, 16);
    p.extend_from_slice(&sink.to_le_bytes());
    p.extend_from_slice(&source.to_le_bytes());
    p.push(0);
    p
}

/// Builds the `SYS_HELLO` (0x00) payload announcing this client.
///
/// **Never append a field here.** Receivers check this payload's length
/// exactly, alone among the opcodes, so a longer hello is discarded rather
/// than read up to the part the receiver knows. What that costs is not a
/// feature: a hello is how this client stops being unknown, so a device that
/// drops it never registers the sender and ignores everything sent afterwards
/// as coming from a stranger. Announce anything new on an opcode that tolerates
/// growth.
///
/// This holds however many receivers are later fixed to accept a longer hello:
/// the ones already deployed are the ones that decide, and a client that cannot
/// be seen by them is worth less than any field it might have announced.
///
/// The asymmetry is deliberate and only on this side: [`super::Frame`] reads a
/// received hello field by field with no length gate at all, so a peer that
/// grows its own hello stays readable here.
pub(crate) fn build_hello(
    protocol: u16,
    app_name: &str,
    serial: &str,
    version: &str,
    features: u32,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(54);
    p.extend_from_slice(&protocol.to_le_bytes());
    // A unit reads the serial and version up to their first zero byte, so
    // one filling its 16 bytes would run on into the field after it.
    append_fixed_str(&mut p, app_name, 16);
    append_fixed_str(&mut p, serial, 15);
    p.push(0);
    append_fixed_str(&mut p, version, 15);
    p.push(0);
    p.extend_from_slice(&features.to_le_bytes());
    p
}

/// Builds the `CHANGE_BAY_NAME` (0x22) payload.
pub(crate) fn build_set_bay_name(target: DeviceUid, port: u16, name: &str) -> Vec<u8> {
    let mut p = Vec::with_capacity(40);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&port.to_le_bytes());
    append_fixed_str(&mut p, name, 16);
    // mxr_bay_name_data is ALIGN(8), rounding 34 bytes up to 40.
    p.extend_from_slice(&[0; 6]);
    p
}

/// Builds a payload naming only a target device, used by the commands whose
/// whole request is "you".
pub(crate) fn build_target_only(target: DeviceUid) -> Vec<u8> {
    target.as_bytes().to_vec()
}

/// Builds the `SYS_UNIT_COMMAND` (0x50) payload: the target uid, the command
/// at 16, its flags at 17 and two reserved bytes, 20 in all. A command
/// carrying an IP configuration appends it as five addresses in network byte
/// order, 40 in all.
pub(crate) fn build_unit_command(
    target: DeviceUid,
    command: UnitCommandKind,
    flags: UnitCommandFlag,
    network: Option<&UnitNetConfig>,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(40);
    p.extend_from_slice(target.as_bytes());
    p.push(command.to_wire());
    p.push(flags.bits());
    p.extend_from_slice(&[0, 0]);
    if let Some(n) = network {
        for addr in [n.ip, n.netmask, n.gateway, n.dns1, n.dns2] {
            p.extend_from_slice(&addr.octets());
        }
    }
    p
}

/// Bytes of each name a unit link carries, NUL-terminated.
pub(crate) const UNIT_LINK_NAME_LEN: usize = 17;

/// Builds the `SYS_UNIT_COMMAND` (0x50) payload of a
/// [`UnitCommandKind::LINK`]: the 20-byte command, then the bay's mode
/// (0 input, 1 output) at 20, its bay number at 21, and the linked device's
/// serial at 22 and its bay's name at 39, each NUL-padded to 17 bytes, 56 in
/// all. Empty names clear the link.
pub(crate) fn build_unit_link(
    target: DeviceUid,
    output: bool,
    bay: u8,
    linked_serial: &str,
    linked_bay: &str,
) -> Vec<u8> {
    let mut p = build_unit_command(target, UnitCommandKind::LINK, UnitCommandFlag::NONE, None);
    p.push(u8::from(output));
    p.push(bay);
    for name in [linked_serial, linked_bay] {
        append_fixed_str(&mut p, name, UNIT_LINK_NAME_LEN - 1);
        p.push(0);
    }
    p
}

/// Builds the `SYS_UNIT_COMMAND` (0x50) payload of a
/// [`UnitCommandKind::AMP_TEST_TONE`]: the 20-byte command, then the output's
/// bay number at 20, the tone at 21, its length in seconds at 22 and a
/// reserved byte, 24 in all. Tone 0xFF or 0 seconds stops it.
pub(crate) fn build_amp_test_tone(target: DeviceUid, bay: u8, tone: u8, seconds: u8) -> Vec<u8> {
    let mut p = build_unit_command(
        target,
        UnitCommandKind::AMP_TEST_TONE,
        UnitCommandFlag::NONE,
        None,
    );
    p.extend_from_slice(&[bay, tone, seconds, 0]);
    p
}

/// Width of `mxr_unit_status`: 108 bytes of fields that `ALIGN(8)` rounds up.
pub(crate) const UNIT_STATUS_LEN: usize = 112;

/// Bytes of `mxr_unit_status.status_message`, not NUL-terminated when full.
pub(crate) const UNIT_STATUS_MESSAGE_LEN: usize = 48;

/// Builds `SYS_UNIT_STATUS` (0x4F), `mxr_unit_status`: the flags, counters and
/// health words, the IP configuration in network order, the fan, the status,
/// the temperatures behind their count, the message NUL-padded to 48 bytes,
/// the power save levels and the padding.
///
/// The temperatures and message are cut to their fields;
/// [`crate::Remote::send_unit_status`] refuses what they would cut.
pub(crate) fn build_unit_status(status: &UnitStatus) -> Vec<u8> {
    let mut p = Vec::with_capacity(UNIT_STATUS_LEN);
    for word in [
        status.flags.bits(),
        status.uptime,
        status.boot_count,
        status.reboot_count,
        status.encoder_health,
        status.decoder_health,
    ] {
        p.extend_from_slice(&word.to_le_bytes());
    }
    let n = &status.network;
    for addr in [n.ip, n.netmask, n.gateway, n.dns1, n.dns2] {
        p.extend_from_slice(&addr.octets());
    }
    p.extend_from_slice(&status.fan_rpm.to_le_bytes());
    p.push(status.fan_duty);
    p.push(status.status);
    p.push(status.net_revert_s);
    let temperatures = &status.temperatures[..status.temperatures.len().min(UNIT_MAX_TEMPERATURES)];
    p.push(temperatures.len() as u8);
    let mut slots = [0u8; UNIT_MAX_TEMPERATURES];
    for (slot, t) in slots.iter_mut().zip(temperatures) {
        *slot = *t as u8;
    }
    p.extend_from_slice(&slots);
    append_fixed_str(&mut p, &status.status_message, UNIT_STATUS_MESSAGE_LEN);
    p.extend(status.power_save.iter().map(|level| level.bits()));
    p.resize(UNIT_STATUS_LEN, 0);
    p
}

/// Frame types of `V2IP_SINK_SDP` (0x52), the byte behind the output's uid.
pub(crate) mod sdp_type {
    pub(crate) const PAGE: u8 = 1;
    pub(crate) const STOP: u8 = 2;
    pub(crate) const SCREEN: u8 = 3;
    pub(crate) const REQUEST: u8 = 4;
}

/// The most bytes of a session description one `V2IP_SINK_SDP` page carries.
pub(crate) const SDP_PAGE_LEN: usize = 1024;

/// Builds a `V2IP_SINK_SDP` (0x52) command without a description: the
/// output's uid, the type at 16, its value at 17 and two reserved bytes.
pub(crate) fn build_sink_sdp_command(target: DeviceUid, kind: u8, value: u8) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&[kind, value, 0, 0]);
    p
}

/// Builds a `V2IP_PRIVACY` (0x54) request: the source unit asked, or the zero
/// uid for every one, then type 1 (REQUEST), a count of 0 and two reserved
/// bytes.
pub(crate) fn build_privacy_request(target: DeviceUid) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&[1, 0, 0, 0]);
    p
}

/// Builds a `V2IP_PRIVACY` (0x54) report of the streams `source` sends: the
/// uid, type 0 (REPORT), a count of 3 and two reserved bytes, then 48 bytes
/// for video, audio and ancillary data each. Every integer is little-endian.
pub(crate) fn build_privacy_report(source: DeviceUid, report: &V2ipPrivacy) -> Vec<u8> {
    let mut p = Vec::with_capacity(20 + 3 * 48);
    p.extend_from_slice(source.as_bytes());
    p.extend_from_slice(&[0, 3, 0, 0]);
    for s in [&report.video, &report.audio, &report.anc] {
        p.extend_from_slice(&s.group.octets());
        p.extend_from_slice(&s.port.to_le_bytes());
        p.extend_from_slice(&[s.version, 0, u8::from(s.on), s.full_id, s.short_id]);
        p.extend_from_slice(&s.iv);
        p.extend_from_slice(&s.key_generator);
        p.extend_from_slice(&s.key_id);
        p.extend_from_slice(&s.key_version.to_le_bytes());
        p.push(0);
    }
    p
}

/// Builds a `THIRD_PARTY` (0x55) message: the vendor's flag byte and three
/// identifying bytes, then the application's payload as it was given.
pub(crate) fn build_third_party(vendor: ThirdPartyVendor, payload: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(4 + payload.len());
    p.extend_from_slice(&vendor.to_wire());
    p.extend_from_slice(payload);
    p
}

/// Builds the `V2IP_SINK_SDP` (0x52) pages that hand an output a session
/// description, in order: each the page header of
/// [`build_sink_sdp_command`], then the description's length, the page's
/// offset into it and the page's length, all u16, two reserved bytes, and at
/// most [`SDP_PAGE_LEN`] bytes of it. The output starts a description at
/// offset 0 and plays it once the last byte has arrived.
///
/// `sdp` is at most 65535 bytes, which the caller checks.
pub(crate) fn build_sink_sdp_pages(target: DeviceUid, sdp: &[u8]) -> Vec<Vec<u8>> {
    let total = sdp.len() as u16;
    sdp.chunks(SDP_PAGE_LEN)
        .enumerate()
        .map(|(i, chunk)| {
            let mut p = build_sink_sdp_command(target, sdp_type::PAGE, 0);
            p.extend_from_slice(&total.to_le_bytes());
            p.extend_from_slice(&((i * SDP_PAGE_LEN) as u16).to_le_bytes());
            p.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
            p.extend_from_slice(&[0, 0]);
            p.extend_from_slice(chunk);
            p
        })
        .collect()
}

/// Builds the `BAY_MIRROR_STATUS` (0x32) payload: the output that mirrors,
/// then the output it mirrors, all zero for none.
pub(crate) fn build_mirror_status(sink: DeviceUid, mirrored: Option<DeviceUid>) -> Vec<u8> {
    let mut p = Vec::with_capacity(32);
    p.extend_from_slice(sink.as_bytes());
    p.extend_from_slice(mirrored.unwrap_or_default().as_bytes());
    p
}

/// Builds the `BAY_FILTER_STATUS` (0x38) payload: the output, then each
/// source it may not show.
pub(crate) fn build_filter_status(sink: DeviceUid, filtered: &[DeviceUid]) -> Vec<u8> {
    let mut p = Vec::with_capacity((1 + filtered.len()) * 16);
    p.extend_from_slice(sink.as_bytes());
    for uid in filtered {
        p.extend_from_slice(uid.as_bytes());
    }
    p
}

/// Builds the `V2IP_TILING` (0x40) payload: the output, then its window's
/// origin and size.
pub(crate) fn build_tiling(tiling: &V2ipTilingConfig) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(tiling.target.as_bytes());
    for v in [tiling.pos_x, tiling.pos_y, tiling.width, tiling.height] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

/// Builds the `RC_SETTINGS` (0x45) payload, 48 bytes: the unit, the control
/// method and three bytes of padding, the controlled device's address in
/// network order, the flags in a 16-bit field and a reserved one, the status
/// text in 16 bytes, and four bytes of padding. The caller has checked the
/// state fits its four bits and the text its field.
pub(crate) fn build_rc_settings(settings: &RcSettings) -> Vec<u8> {
    let mut p = Vec::with_capacity(48);
    p.extend_from_slice(settings.target.as_bytes());
    p.push(settings.rc_target);
    p.extend_from_slice(&[0; 3]);
    p.extend_from_slice(&settings.ip.unwrap_or(Ipv4Addr::UNSPECIFIED).octets());
    let flags = u16::from(settings.cec_enabled)
        | u16::from(settings.cec_auto_on) << 1
        | u16::from(settings.forward_rc) << 2
        | u16::from(settings.forward_ir) << 3
        | u16::from(settings.rc_status) << 4;
    p.extend_from_slice(&flags.to_le_bytes());
    p.extend_from_slice(&[0; 2]);
    append_fixed_str(&mut p, &settings.status_name, RC_STATUS_NAME_MAX + 1);
    p.extend_from_slice(&[0; 4]);
    p
}

/// Width of one record of a `SYS_BAY_V2IP_SOURCES` (0x26) list.
pub(crate) const V2IP_SOURCE_RECORD_LEN: usize = 40;

/// Records of a `SYS_BAY_V2IP_SOURCES` (0x26) list one frame carries: as many
/// as fit the largest payload behind the 8-byte page header.
pub(crate) const V2IP_SOURCES_PER_FRAME: usize = 36;

/// Builds the `SYS_BAY_V2IP_SOURCES` (0x26) frames carrying a whole source
/// list.
///
/// Each record is the source's uid, then its video, audio and ancillary
/// stream addresses. A list that fits one frame goes as bare records; a longer
/// one goes in pages, each led by the index of its first record and the
/// length of the whole list, so a receiver can tell when it holds all of it.
/// An empty list is one frame with no records.
///
/// The list holds at most 65535 records, which the caller checks.
pub(crate) fn build_v2ip_source_frames(sources: &[V2ipStreamSources]) -> Vec<Vec<u8>> {
    let record = |p: &mut Vec<u8>, s: &V2ipStreamSources| {
        p.extend_from_slice(s.uid.as_bytes());
        for stream in [s.video, s.audio, s.anc] {
            append_stream_addr(
                p,
                StreamAddr {
                    ip: stream.ip,
                    port: stream.port,
                },
            );
        }
    };
    if sources.len() <= V2IP_SOURCES_PER_FRAME {
        let mut p = Vec::with_capacity(sources.len() * V2IP_SOURCE_RECORD_LEN);
        for s in sources {
            record(&mut p, s);
        }
        return vec![p];
    }
    let total = sources.len() as u16;
    sources
        .chunks(V2IP_SOURCES_PER_FRAME)
        .enumerate()
        .map(|(i, page)| {
            let mut p = Vec::with_capacity(8 + page.len() * V2IP_SOURCE_RECORD_LEN);
            p.extend_from_slice(&((i * V2IP_SOURCES_PER_FRAME) as u16).to_le_bytes());
            p.extend_from_slice(&total.to_le_bytes());
            p.extend_from_slice(&[0; 4]);
            for s in page {
                record(&mut p, s);
            }
            p
        })
        .collect()
}

/// A bay of the OneIP unit this client is, with the name users see.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OwnBay<'a> {
    Input {
        name: &'a str,
        signal: Option<&'a V2ipUnitSignal>,
        hidden: bool,
    },
    Output {
        name: &'a str,
        signal: Option<&'a V2ipUnitSignal>,
        hidden: bool,
        /// Whether it plays a route. It has no signal without one.
        plays: bool,
        /// The ports of its video and audio source, if it has them.
        route: [Option<u8>; 2],
    },
}

/// A port no bay has, in a field of one byte and of two.
const NO_PORT_8: u8 = 0xFF;
const NO_PORT: u16 = 0xFFFF;
/// The port of the video source of an output that plays nothing.
const UNROUTED: u16 = 0xFFFE;

/// The port of a OneIP unit's own input. Those of other units follow it.
pub(crate) const V2IP_INPUT_PORT: u8 = 0;
/// The port of a OneIP unit's own output, whatever the size of its mesh.
pub(crate) const V2IP_OUTPUT_PORT: u8 = 127;

impl OwnBay<'_> {
    fn port(&self) -> u8 {
        match self {
            Self::Input { .. } => V2IP_INPUT_PORT,
            Self::Output { .. } => V2IP_OUTPUT_PORT,
        }
    }

    fn signal(&self) -> Option<&V2ipUnitSignal> {
        match self {
            Self::Input { signal, .. } => *signal,
            Self::Output { signal, plays, .. } => signal.filter(|_| *plays),
        }
    }

    fn features(&self) -> BayFeatures {
        match self {
            Self::Input { .. } => BayFeatures::HDMI_IN | BayFeatures::V2IP_SOURCE_LOCAL,
            Self::Output { .. } => BayFeatures::HDMI_OUT | BayFeatures::V2IP_SINK_LOCAL,
        }
    }

    fn status(&self) -> BayStatus {
        let (Self::Input { hidden, .. } | Self::Output { hidden, .. }) = self;
        let mut status = BayStatus::default();
        if self.signal().is_some() {
            status |= BayStatus::SIGNAL_DETECTED;
        }
        // A controller shows an output's signal by these two rather than by
        // the flag above.
        if let Self::Output { plays, .. } = self {
            if self.signal().is_some() {
                status |= BayStatus::HPD_DETECTED;
            }
            if !plays {
                status |= BayStatus::DECODER_DISABLE;
            }
        }
        if *hidden {
            status |= BayStatus::HIDDEN;
        }
        status
    }

    /// Appends the signal as text, 14 bytes, and as a type.
    fn append_signal(&self, p: &mut Vec<u8>) {
        let (text, kind) = match self.signal() {
            Some(s) => (
                format!("{}x{}", s.video.width, s.video.height),
                MxrSignalType::of_signal(s),
            ),
            None => ("no signal".to_owned(), MxrSignalType::NONE),
        };
        append_fixed_str(p, &text, 13);
        p.push(0);
        p.extend_from_slice(&kind.to_wire().to_le_bytes());
    }
}

/// Builds the `SYS_BAY_CONFIG` (0x02) payload describing this client's own
/// bays, one record of [`BAY_CONFIG_SIZE`] bytes each.
///
/// Port, mode and bay number lead a record. An output then has the ports of
/// its video and audio source, 0xFF for none, where an input has its EDID
/// profile and remote control target. The bay's fixed name follows at 5, the
/// name users see at 21, the signal as text at 37 and as a type at 51, the
/// status at 53 and the features at 57.
pub(crate) fn build_own_bay_config(bays: &[OwnBay<'_>]) -> Vec<u8> {
    let mut p = Vec::with_capacity(bays.len() * BAY_CONFIG_SIZE);
    for bay in bays {
        let (mode, sources, fixed, name) = match bay {
            OwnBay::Input { name, .. } => (0, [0, 0], "Input 1", name),
            OwnBay::Output { name, route, .. } => {
                (1, route.map(|p| p.unwrap_or(NO_PORT_8)), "Output 1", name)
            }
        };
        p.extend_from_slice(&[bay.port(), mode, 0]);
        p.extend_from_slice(&sources);
        append_fixed_str(&mut p, fixed, 16);
        append_fixed_str(&mut p, name, 15);
        p.push(0);
        bay.append_signal(&mut p);
        p.extend_from_slice(&bay.status().bits().to_le_bytes());
        p.extend_from_slice(&bay.features().bits().to_le_bytes());
    }
    p
}

/// Builds the `BAY_STATUS` (0x39) payload of this client's own bays, 32 bytes
/// each: the port, the signal at 2 as in a bay configuration, the status at
/// 20 and the features at 24.
pub(crate) fn build_own_bay_status(bays: &[OwnBay<'_>]) -> Vec<u8> {
    let mut p = Vec::with_capacity(bays.len() * 32);
    for bay in bays {
        p.extend_from_slice(&u16::from(bay.port()).to_le_bytes());
        bay.append_signal(&mut p);
        p.extend_from_slice(&[0; 2]);
        p.extend_from_slice(&bay.status().bits().to_le_bytes());
        p.extend_from_slice(&bay.features().bits().to_le_bytes());
        p.extend_from_slice(&[0; 4]);
    }
    p
}

/// Builds the `BAY_SIGNAL_STATUS` (0x31) payload of one of this client's own
/// bays: 112 bytes, packed.
///
/// What is present and the flags of the stream are at 2 and 3, the sound at
/// 34, the picture at 40, its active size at 58 and 68, and the bay's port,
/// status and scaled format at 100, 102 and 106. What this client does not
/// know stays zero.
pub(crate) fn build_own_signal(bay: &OwnBay<'_>) -> Vec<u8> {
    let mut p = vec![0; 112];
    if let Some(s) = bay.signal() {
        // Detected, valid, with a colour depth and video details.
        p[2] = 1 | 1 << 1 | 1 << 2 | 1 << 6;
        p[3] = u8::from(s.video.interlaced) << 1
            | u8::from(s.non_integer) << 3
            | u8::from(s.video.hdr) << 4;
        p[4] = s.video.bpp;
        if let Some(audio) = s.audio {
            p[2] |= 1 << 5;
            // LPCM.
            p[34] = 1;
            p[35] = audio.channels;
            p[36..40].copy_from_slice(&audio.sample_rate.to_le_bytes());
        }
        p[40..43].copy_from_slice(&[s.video.svd, s.video.colour, s.video.bpp]);
        p[48..50].copy_from_slice(&s.frame_rate.to_le_bytes());
        p[58..60].copy_from_slice(&s.video.width.to_le_bytes());
        p[68..70].copy_from_slice(&s.video.height.to_le_bytes());
    }
    p[100..102].copy_from_slice(&u16::from(bay.port()).to_le_bytes());
    p[102..106].copy_from_slice(&bay.status().bits().to_le_bytes());
    if matches!(bay, OwnBay::Output { plays: true, .. }) {
        p[106..108].copy_from_slice(&MxrSignalType::UNSCALED.to_wire().to_le_bytes());
    }
    p
}

/// The most units one mapping frame names: what a signed frame carries.
const MAPPINGS_PER_FRAME: usize = 88;

/// Builds the `V2IP_BAY_MAPPINGS` (0x44) frames naming the unit behind each
/// input this client numbers from port 1, none without any.
pub(crate) fn build_own_input_mappings(units: &[DeviceUid]) -> Vec<Vec<u8>> {
    let page = |(i, page): (usize, &[DeviceUid])| {
        let first = (1 + i * MAPPINGS_PER_FRAME) as u16;
        let mut p = Vec::with_capacity(8 + 16 * page.len());
        // The count, above the bit that says these are inputs.
        p.extend_from_slice(&((page.len() as u16) << 1 | 1).to_le_bytes());
        p.extend_from_slice(&first.to_le_bytes());
        p.extend_from_slice(&[0; 4]);
        for unit in page {
            p.extend_from_slice(unit.as_bytes());
        }
        p
    };
    units
        .chunks(MAPPINGS_PER_FRAME)
        .enumerate()
        .map(page)
        .collect()
}

/// Builds the `MX_ROUTE` (0x08) payload reporting the route of this client's
/// own output: 10 bytes, the output's port, the selected and played video
/// source at 2 and 4, whether it is scrambled at 6, the audio source at 7 and
/// at 9 whether this client chose the route itself.
pub(crate) fn build_own_route([video, audio]: [Option<u8>; 2], own: bool) -> Vec<u8> {
    let video = video.map_or(UNROUTED, u16::from).to_le_bytes();
    let mut p = u16::from(V2IP_OUTPUT_PORT).to_le_bytes().to_vec();
    p.extend_from_slice(&video);
    p.extend_from_slice(&video);
    p.push(0);
    p.extend_from_slice(&audio.map_or(NO_PORT, u16::from).to_le_bytes());
    p.push(u8::from(own));
    p
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload in which this client reports
/// its own configuration: the groups its input sends to and, at 88, those its
/// output plays, with the audio's format at 112.
///
/// The whole 256 bytes a unit sends. The rate is out of range and no
/// validity bit is set, so nothing else is taken as reported.
pub(crate) fn build_own_v2ip_config(
    own: &V2ipStreamSources,
    played: Option<&V2ipUnitRoute>,
) -> Vec<u8> {
    let append = |p: &mut Vec<u8>, streams: &V2ipStreamSources| {
        for stream in [streams.video, streams.audio, streams.anc] {
            append_stream_addr(
                p,
                StreamAddr {
                    ip: stream.ip,
                    port: stream.port,
                },
            );
        }
    };
    let mut p = Vec::with_capacity(V2IP_OWN_CONFIG_LEN);
    p.extend_from_slice(own.uid.as_bytes());
    append(&mut p, own);
    p.push(V2IP_RATE_UNSET);
    p.resize(88, 0);
    if let Some(route) = played {
        append(&mut p, &route.streams);
        if let Some(format) = route.audio_format {
            p.extend_from_slice(&format.sample_rate.to_le_bytes());
            p.push(format.channels);
        }
    }
    p.resize(V2IP_OWN_CONFIG_LEN, 0);
    p
}

/// The length of a unit's report of its own configuration.
const V2IP_OWN_CONFIG_LEN: usize = 256;

/// Builds the `BAY_EDID_PROFILE` (0x34) payload.
pub(crate) fn build_edid_profile(target: DeviceUid, profile: EdidProfile) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&profile.to_wire().to_le_bytes());
    // mxr_edid_profile_request is ALIGN(8), rounding 18 bytes up to 24.
    p.extend_from_slice(&[0; 6]);
    p
}

/// Builds the `RC_TX_ACTION` (0x0E) payload.
pub(crate) fn build_rc_action(target: DeviceUid, port: u16, action: RcAction) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&port.to_le_bytes());
    p.extend_from_slice(&action.to_wire().to_le_bytes());
    p
}

/// Builds the `RC_TX_KEY` (0x0C) payload for one bay.
///
/// The device routes the key onward over CEC, infrared or IP, whichever that
/// bay is configured for.
pub(crate) fn build_rc_key(target: DeviceUid, port: u16, key: RcKey) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&port.to_le_bytes());
    p.extend_from_slice(&key.to_wire().to_le_bytes());
    p
}

/// Builds a payload naming a target device and one flag byte.
fn build_target_and_flag(target: DeviceUid, flag: bool) -> Vec<u8> {
    let mut p = Vec::with_capacity(17);
    p.extend_from_slice(target.as_bytes());
    p.push(u8::from(flag));
    p
}

/// Builds the `V2IP_VIDEO_WALL` (0x49) payload.
///
/// 32 bytes, not the 29 its fields add up to. The struct is 4-aligned, so the
/// op byte at 28 is followed by three bytes of padding, and the receiver's
/// length check is against the whole struct: a payload built by summing field
/// widths is three bytes short and dropped without a word.
///
/// A revert carries no window, so the geometry is zeroed rather than filled
/// in: the receiver ignores it, and sending a window there would leave a
/// reader of the frame unable to tell a revert from a placement.
pub(crate) fn build_video_wall(
    target: DeviceUid,
    window: VideoWallWindow,
    op: VideoWallOp,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(32);
    p.extend_from_slice(target.as_bytes());
    let geometry = if op == VideoWallOp::REVERT {
        VIDEO_WALL_CLEARED
    } else {
        window
    };
    for value in [
        geometry.pos_x,
        geometry.pos_y,
        geometry.width,
        geometry.height,
        geometry.raster_w,
        geometry.raster_h,
    ] {
        p.extend_from_slice(&value.to_le_bytes());
    }
    p.push(op.to_wire());
    p.extend_from_slice(&[0, 0, 0]);
    p
}

/// Builds the `V2IP_STATS` (0x3F) request payload.
pub(crate) fn build_stats_request(target: DeviceUid, subscribe: bool) -> Vec<u8> {
    build_target_and_flag(target, subscribe)
}

/// Builds the `DEV_EDID` (0x07) request payload.
///
/// `output` asks for the EDID of the display on the device's output rather
/// than the one the device presents on its input.
pub(crate) fn build_edid_request(target: DeviceUid, output: bool) -> Vec<u8> {
    build_target_and_flag(target, output)
}

/// Builds the `V2IP_SOURCE_SWITCH` (0x1F) payload: the sink uid, the video
/// and audio group addresses to subscribe to, then the options block.
///
/// A video of 0.0.0.0 keeps the sink's video where it is. An audio of 0.0.0.0
/// has the sink take its audio from its video, dropping a separate audio
/// route. `power_on` has the sink power its display on with the switch.
pub(crate) fn build_v2ip_source_switch(
    sink: DeviceUid,
    video_ip: Ipv4Addr,
    audio_ip: Ipv4Addr,
    power_on: bool,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(32);
    p.extend_from_slice(sink.as_bytes());
    p.extend_from_slice(&video_ip.octets());
    p.extend_from_slice(&audio_ip.octets());
    p.push(u8::from(power_on));
    // mxr_v2ip_switch_options is ALIGN(8), rounding its 1 byte up to 8.
    p.extend_from_slice(&[0; 7]);
    p
}

/// Builds the `BAY_HIDE` (0x27) payload.
pub(crate) fn build_bay_hide(target: DeviceUid, port: u16, hidden: bool) -> Vec<u8> {
    let mut p = Vec::with_capacity(24);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&port.to_le_bytes());
    p.push(u8::from(hidden));
    // mxr_bay_hide_request is ALIGN(8), rounding 19 bytes up to 24.
    p.extend_from_slice(&[0; 5]);
    p
}

/// Builds the `V2IP_AUDIO` (0x43) `SELECT_INPUT` body.
///
/// The body names the route end to end - its first uid is the sink and its
/// second is the source - while the header names `addressee`, the device that
/// must act on this frame. A route through several units goes to each of them
/// with the same body, so the two are separate fields and a receiver resolves
/// the body on its own: do not read one from the other.
///
/// The receiving struct calls its first field `source` and its second `target`,
/// which is the reverse of what they carry. Nothing on the wire distinguishes a
/// client that swapped them from one that did not, and the naming invites the
/// swap, so the orientation here rests on how the module reads the fields
/// rather than on what they are called.
pub(crate) fn build_audio_select_input(
    addressee: DeviceUid,
    sink: DeviceUid,
    sink_endpoint: u16,
    source: DeviceUid,
    source_endpoint: u16,
) -> Vec<u8> {
    let mut p = audio_cmd_header(audio_sub::SELECT_INPUT, addressee);
    p.extend_from_slice(sink.as_bytes());
    p.extend_from_slice(source.as_bytes());
    p.extend_from_slice(&sink_endpoint.to_le_bytes());
    p.extend_from_slice(&source_endpoint.to_le_bytes());
    p
}

/// The `tx_rate` a frame that is not setting a rate carries.
///
/// The field's valid range ends well below this, and a receiver drops an
/// out-of-range rate and keeps the one it had. Sending a plain zero would ask
/// for a rate of zero.
const V2IP_RATE_UNSET: u8 = 0xFF;

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that writes one sink's scaling
/// block, leaving every other field of the configuration alone.
///
/// 88 bytes, which is both the receiver's minimum and the whole of
/// `v2ip_device_config_update`: uid 0..16, source 16..40, the options word at
/// 40, audio return 48..56, scaling 56..64, tiling 64..88.
///
/// **88 rather than the 120-byte form.** The longer form appends a sink block,
/// and a receiver copies that block into its record for the target with no
/// validity test of its own - unlike the source, rate, marking, scaling and
/// tiling fields, which each sit behind one. This frame is a broadcast, so
/// every device on the network runs that copy, not just the addressee: sending
/// the long form with the block zeroed would replace the whole network's idea
/// of where the target's sink is subscribed, as a side effect of setting one
/// scaling flag. At 88 the block is absent rather than zeroed and nothing
/// reads it.
///
/// **The source block at 16..40 must stay zeroed**, and does. A receiver hands
/// this frame's addresses to its encoder unconditionally, on every frame it
/// applies rather than only on the ones that carry addresses; what stops a
/// scaling write from repointing the encoder is that the call refuses a video
/// address which is not multicast. Zero is not multicast. Anything that is,
/// written here, would move a transceiver's stream.
///
/// Which halves of the block a receiver reads is chosen by the validity bits in
/// `flags`, not by this layout: the mode and refresh are read behind one bit
/// and the options behind another, so a write that carries neither bit lands as
/// a no-op rather than as a request to zero the settings.
pub(crate) fn build_v2ip_scaling(
    target: DeviceUid,
    mode: MxrSignalType,
    refresh: u16,
    flags: u8,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(88);
    p.extend_from_slice(target.as_bytes());
    // source: three stream slots, left zeroed so the encoder keeps its own.
    p.resize(40, 0);
    p.push(V2IP_RATE_UNSET);
    // Three dscp bytes with no MXR_V2IP_DSCP_SET bit, so no marking is applied,
    // then the padding that aligns the audio-return slot.
    p.resize(48, 0);
    // audio return: zeroed, which reads as carrying no address.
    p.resize(56, 0);
    p.extend_from_slice(&mode.to_wire().to_le_bytes());
    p.extend_from_slice(&refresh.to_le_bytes());
    p.push(flags);
    // The scaling struct is 8-aligned, so its five bytes of fields are followed
    // by three of padding; then the tiling window, whose zero uid is what says
    // no window is carried.
    p.resize(88, 0);
    p
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that marks a source's three
/// streams, video, audio and ancillary at 41, 42 and 43, each with
/// [`V2IP_DSCP_SET`]: a receiver applies a marking only when all three carry
/// it.
///
/// The 88 bytes of [`build_v2ip_scaling`], with the source block zeroed, the
/// rate out of range and no scaling validity bit, so nothing else applies.
pub(crate) fn build_v2ip_dscp(target: DeviceUid, marking: [u8; 3]) -> Vec<u8> {
    let mut p = Vec::with_capacity(88);
    p.extend_from_slice(target.as_bytes());
    p.resize(40, 0);
    p.push(V2IP_RATE_UNSET);
    p.extend(marking.iter().map(|m| V2IP_DSCP_SET | m));
    p.resize(88, 0);
    p
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that changes a device's
/// settings, leaving every other field of the configuration alone.
///
/// 176 bytes: the configuration as [`build_v2ip_scaling`] lays it out but with
/// no scaling validity bit, then the options extension - the sink block at
/// 88..120, the processor's feature word at 120..128 and the settings at
/// 128..176. The settings are the last block, so a frame that carries them
/// carries the two before them too.
///
/// **Both of those go out zeroed.** A device leaves the feature word zero on a
/// frame about another device, and a receiver takes the sink block only from a
/// device describing itself - except on a receiver that predates the settings
/// block, which copies it into its record of the target until the target next
/// reports. That is the frame a controlling device sends for the same change.
///
/// The settings go out whole. A receiver whose block ends at the idle minutes
/// takes a frame of 144 bytes or more; one with the schedule ignores the
/// settings of a frame shorter than 176.
///
/// Settings that carry a PTP message setting run on to 224 bytes: a zeroed
/// VLAN block at 176, which without its valid bit carries nothing, a zeroed
/// PTP state at 192, which a receiver takes only from a device describing
/// itself, and the PTP message block at 216, which runs on to 232 when it
/// carries the stream TTL or the output's rotation.
pub(crate) fn build_v2ip_device_settings(
    target: DeviceUid,
    settings: &V2ipDeviceSettings,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(176);
    p.extend_from_slice(target.as_bytes());
    // source: three stream slots, left zeroed so the encoder keeps its own.
    p.resize(40, 0);
    p.push(V2IP_RATE_UNSET);
    // No dscp, no audio return, a scaling block without a validity bit and a
    // tiling window whose zero uid says none is carried; then the zeroed sink
    // block and feature word.
    p.resize(128, 0);
    p.extend_from_slice(&build_v2ip_settings_block(settings));
    if carries_ptp_messages(settings) {
        p.resize(216, 0);
        p.extend_from_slice(&build_ptp_messages_block(
            settings.valid,
            &settings.ptp_messages,
        ));
    }
    p
}

/// Whether settings carry a value only the PTP message block can hold.
fn carries_ptp_messages(settings: &V2ipDeviceSettings) -> bool {
    !(settings.valid & V2ipDeviceSetting::SETTINGS_BLOCK).is_empty()
}

/// The PTP message block: the announce, sync and delay request intervals as
/// signed bytes at 0, 1 and 2, the announce timeout at 3, the DSCP at 4, the
/// SAP expiry at 5 and the SAP interval as a u16 at 6.
///
/// 8 bytes, or 16 when `valid` carries the stream TTL, at 8, or the output's
/// rotation, a u16 at 10. Only a device that has either reads past 8, so a
/// frame without them keeps the length every device knows. The rotation's
/// step at 12 is the device's to report, and is left 0.
fn build_ptp_messages_block(valid: V2ipDeviceSetting, m: &V2ipPtpMessages) -> Vec<u8> {
    let [i0, i1] = m.sap_interval_s.to_le_bytes();
    let mut block = vec![
        m.log_announce_interval as u8,
        m.log_sync_interval as u8,
        m.log_delay_req_interval as u8,
        m.announce_timeout,
        m.dscp,
        m.sap_expire_min,
        i0,
        i1,
    ];
    let ttl = valid.has(V2ipDeviceSetting::STREAM_TTL);
    let rotation = valid.has(V2ipDeviceSetting::SINK_ROTATION);
    if ttl || rotation {
        block.resize(16, 0);
    }
    if ttl {
        block[8] = m.stream_ttl;
    }
    if rotation {
        block[10..12].copy_from_slice(&m.sink_rotation.to_le_bytes());
    }
    block
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that changes how a device's
/// output mixes down to stereo, leaving every other setting alone.
///
/// 248 bytes: the frame [`build_v2ip_device_settings`] builds, with a settings
/// block that carries no setting, zeroed to 216, then the whole settings block
/// with no bit of `valid` set, the second valid word at 232 carrying the
/// downmix, and its mode, level and LFE percent at 236, 237 and 238. The
/// state and channels at 239 and 240 are the device's to report, and are
/// left 0.
pub(crate) fn build_v2ip_downmix(target: DeviceUid, downmix: &V2ipDownmix) -> Vec<u8> {
    let mut p = build_v2ip_device_settings(target, &V2ipDeviceSettings::default());
    p.resize(248, 0);
    p[232..236].copy_from_slice(&V2IP_SETTING_EXT_DOWNMIX.to_le_bytes());
    p[236] = downmix.mode.to_wire();
    p[237] = downmix.level.to_wire();
    p[238] = downmix.lfe;
    p
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that changes a device's
/// locale, leaving every other setting alone.
///
/// 256 bytes, as [`build_v2ip_downmix`] builds them and then the preview
/// group left 0 and the locale's name at 248, NUL padded, with the second
/// valid word at 232 carrying the locale alone. A device takes the locale
/// only from a block that holds the whole name.
pub(crate) fn build_v2ip_locale(target: DeviceUid, locale: &str) -> Vec<u8> {
    let mut p = build_v2ip_device_settings(target, &V2ipDeviceSettings::default());
    p.resize(248, 0);
    p[232..236].copy_from_slice(&V2IP_SETTING_EXT_LOCALE.to_le_bytes());
    append_fixed_str(&mut p, locale, V2IP_LOCALE_MAX);
    p
}

/// Builds the `V2IP_DEVICE_CFG` (0x3C) payload that changes a device's VLAN
/// configuration, leaving every other field of the configuration alone.
///
/// 192 bytes: the frame [`build_v2ip_device_settings`] builds, with a settings
/// block that carries no setting, then the VLAN block at 176..192. A receiver
/// reads that block only from a frame long enough to hold it, so one that
/// predates it takes the frame as that settings write.
///
/// The VLAN block is `flags` u16 at 0, the device's VLAN id u16 at 2, the
/// three ports' ids u16 at 4, 6 and 8, the pinned uplink at 10, the uplink in
/// use at 11 and the revert seconds at 12, then three reserved bytes.
pub(crate) fn build_v2ip_vlan(target: DeviceUid, vlan: &V2ipVlan) -> Vec<u8> {
    let mut p = build_v2ip_device_settings(target, &V2ipDeviceSettings::default());
    p.extend_from_slice(&vlan.flags.bits().to_le_bytes());
    p.extend_from_slice(&vlan.device.to_le_bytes());
    for id in vlan.port {
        p.extend_from_slice(&id.to_le_bytes());
    }
    p.extend_from_slice(&[vlan.uplink, vlan.active_uplink, vlan.revert_s]);
    p.resize(192, 0);
    p
}

/// Size of a `MESH_OPERATION` payload.
pub(crate) const MESH_OPERATION_SIZE: usize = 40;

/// Size of a `MESH_OPERATION` payload carrying a membership token or flags.
pub(crate) const MESH_OPERATION_TOKEN_SIZE: usize = 48;

/// Builds a `MESH_OPERATION` payload: the operation at 0, three bytes of
/// padding, the target uid at 4, the parameter at 20, then the struct's
/// trailing padding, zero, to 40 bytes. An operation with a token or flags
/// appends the token at 40 and the flags at 44; one with neither stays at
/// the 40 bytes every unit takes.
pub(crate) fn build_mesh_operation(operation: &MeshOperation) -> Vec<u8> {
    let mut p = Vec::with_capacity(MESH_OPERATION_TOKEN_SIZE);
    p.extend_from_slice(&[operation.kind.to_wire(), 0, 0, 0]);
    p.extend_from_slice(operation.target.as_bytes());
    p.extend_from_slice(operation.param.as_bytes());
    p.resize(MESH_OPERATION_SIZE, 0);
    if operation.token != 0 || !operation.flags.is_empty() {
        p.extend_from_slice(&operation.token.to_le_bytes());
        p.extend_from_slice(&operation.flags.bits().to_le_bytes());
    }
    p
}

/// The frame types of `V2IP_TESTCARD` (0x4E) a client sends: ask a sink for
/// its test card, or change parts of it.
pub(crate) mod testcard_type {
    pub(crate) const REQUEST: u8 = 0;
    pub(crate) const SET: u8 = 1;
}

/// The parts of a test card a change carries, in its flags byte.
pub(crate) mod testcard_part {
    pub(crate) const PATTERN: u8 = 1 << 0;
    pub(crate) const TONE: u8 = 1 << 1;
    pub(crate) const SYNC: u8 = 1 << 2;
}

/// Builds a `V2IP_TESTCARD` (0x4E) payload: 56 bytes, laid out as the handler
/// that reads a sink's report describes. A sink reads only the parts `parts`
/// names from a change, and nothing past the type from a request; the counters
/// are the sink's to report and go out zero.
pub(crate) fn build_v2ip_testcard(
    target: DeviceUid,
    kind: u8,
    parts: u8,
    testcard: &V2ipTestcard,
) -> Vec<u8> {
    let mut p = Vec::with_capacity(56);
    p.extend_from_slice(target.as_bytes());
    p.extend_from_slice(&[
        kind,
        parts,
        testcard.pattern.to_wire(),
        testcard.tone.mode.to_wire(),
    ]);
    p.extend_from_slice(&testcard.colour.to_le_bytes());
    p.extend_from_slice(&testcard.tone.freq.to_le_bytes());
    p.extend_from_slice(&testcard.tone.level.to_le_bytes());
    p.push(testcard.tone.channels);
    p.extend_from_slice(&testcard.tone.rate.to_le_bytes());
    p.extend_from_slice(&testcard.sync.period.to_le_bytes());
    p.extend_from_slice(&testcard.sync.lead.to_le_bytes());
    p.extend_from_slice(&testcard.sync.offset.to_le_bytes());
    p.extend_from_slice(&testcard.sync.beep_ms.to_le_bytes());
    p.resize(56, 0);
    p
}

/// Builds the `TIME_ZONE` (0x4B) payload: the IANA name in 48 bytes, then the
/// POSIX rule in 64, each NUL-padded. The caller has checked both leave room
/// for their NUL.
pub(crate) fn build_time_zone(zone: &str, rule: &str) -> Vec<u8> {
    let mut p = Vec::with_capacity(TIME_ZONE_NAME_LEN + TIME_ZONE_RULE_LEN);
    p.extend_from_slice(zone.as_bytes());
    p.resize(TIME_ZONE_NAME_LEN, 0);
    p.extend_from_slice(rule.as_bytes());
    p.resize(TIME_ZONE_NAME_LEN + TIME_ZONE_RULE_LEN, 0);
    p
}

/// Builds the `V2IP_SETTINGS_ALL` (0x4C) payload, the settings every device of
/// the mesh applies: the settings block, and behind it the PTP message block
/// when the settings carry a PTP message setting, as
/// [`build_v2ip_device_settings`] sizes it.
pub(crate) fn build_v2ip_settings_all(settings: &V2ipDeviceSettings) -> Vec<u8> {
    let mut p = build_v2ip_settings_block(settings);
    if carries_ptp_messages(settings) {
        p.extend_from_slice(&build_ptp_messages_block(
            settings.valid,
            &settings.ptp_messages,
        ));
    }
    p
}

/// The 48-byte device settings block.
///
/// `valid` u32 at 0, `flags` u32 at 4, `ir_profiles` u32 at 8, the two
/// profiles as one signed byte each at 12 and 13, the idle minutes u16 at 14,
/// the schedule's seven start times at 16 and seven end times at 30, all u16,
/// the PTP mode, domain and priority1 at 44, 45 and 46, and the power save
/// level at 47.
fn build_v2ip_settings_block(settings: &V2ipDeviceSettings) -> Vec<u8> {
    let mut p = Vec::with_capacity(48);
    p.extend_from_slice(&settings.valid.bits().to_le_bytes());
    p.extend_from_slice(&settings.flags.bits().to_le_bytes());
    p.extend_from_slice(&settings.ir_profiles.to_le_bytes());
    p.extend_from_slice(&settings.ir_profile.to_le_bytes());
    p.extend_from_slice(&settings.ir_profile_sink.to_le_bytes());
    p.extend_from_slice(&settings.auto_power_save.to_le_bytes());
    for minutes in settings
        .power_save
        .start
        .iter()
        .chain(&settings.power_save.end)
    {
        p.extend_from_slice(&minutes.to_le_bytes());
    }
    p.push(settings.ptp_mode.to_wire());
    p.push(settings.ptp_domain);
    p.push(settings.ptp_priority1);
    p.push(settings.power_save_level.to_wire());
    p
}
