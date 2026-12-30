// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Reading state: the snapshot structs, and the calls that fill them.
//!
//! State lives behind a lock that the receive thread also takes, so nothing
//! here hands back a pointer into it. A caller passes an identifier and a
//! struct it owns, and gets a copy that stays valid however the network
//! behaves afterwards.
//!
//! Two conventions run through the structs. A flag the device has not reported
//! is a [`mxr_tribool_t`] rather than a `bool`, because firmware sends only
//! what it has and "off" is a different answer from "never said". A route that
//! names no bay carries the zero device identifier, which is the spelling the
//! protocol itself uses for absence.

use std::ffi::c_char;

use mx_remote::{
    AmpZoneSettings, ArcStatus, BayAudioDetails, BayContentField, BayInfo, BaySignalDetails,
    DeviceInfo, DeviceStatus, PowerStatus, AMP_EQ_BANDS, BAY_CONTENT_KEY_MAX,
    BAY_CONTENT_VALUE_MAX,
};

use crate::abi::{
    bay_or_zero, fail, guard, mxr_bay_uid_t, mxr_result_t, mxr_tribool_t, mxr_uid_t, put_bytes,
    put_str,
};
use crate::bits::mxr_signal_type_t;
use crate::remote::{mxr_remote_t, with, MXR_IP_STRING_LEN};

/// Bytes a device, bay or port name needs, the terminator included.
///
/// The wire field is 16 bytes wide. The rest is headroom for the names this
/// library derives rather than reads, which that width does not bound.
pub const MXR_NAME_LEN: usize = 32;

/// Bytes a serial number needs, the terminator included.
pub const MXR_SERIAL_LEN: usize = 32;

/// Bytes a model name needs, the terminator included.
pub const MXR_MODEL_LEN: usize = 48;

/// Bytes a firmware version string needs, the terminator included.
///
/// The wire field is 128 bytes and is not NUL-terminated when full.
pub const MXR_VERSION_LEN: usize = 129;

/// Bytes a hello string field needs as it was announced, the terminator
/// included: the wire field is 16 bytes and is not NUL-terminated when full.
pub const MXR_HELLO_FIELD_LEN: usize = 17;

/// Bytes a signal description such as `1080p60 444 8` needs, the terminator
/// included.
pub const MXR_SIGNAL_TYPE_LEN: usize = 48;

/// Bytes a device's system-status message needs, the terminator included.
pub const MXR_MESSAGE_LEN: usize = 128;

/// Number of EQ bands an amplifier zone carries.
///
/// Written as a literal because the generated header needs one, and checked
/// against the core crate's value below so the two cannot drift apart.
pub const MXR_AMP_EQ_BANDS: usize = 5;

const _: () = assert!(MXR_AMP_EQ_BANDS == AMP_EQ_BANDS);

/// Bytes in `mxr_bay_content_field_t.key`, its NUL included.
pub const MXR_BAY_CONTENT_KEY_LEN: usize = 32;
/// Bytes in `mxr_bay_content_field_t.value`, its NUL included.
pub const MXR_BAY_CONTENT_VALUE_LEN: usize = 256;

const _: () = assert!(MXR_BAY_CONTENT_KEY_LEN == BAY_CONTENT_KEY_MAX + 1);
const _: () = assert!(MXR_BAY_CONTENT_VALUE_LEN == BAY_CONTENT_VALUE_MAX + 1);

/// One thing an input's source is showing, such as its channel name.
///
/// Keys are open-ended: a driver for a new kind of source adds its own, so
/// pass on a key you do not know rather than drop it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_bay_content_field_t {
    /// What the value is, such as `name` or `number`.
    pub key: [c_char; MXR_BAY_CONTENT_KEY_LEN],
    /// The value, as UTF-8 text.
    pub value: [c_char; MXR_BAY_CONTENT_VALUE_LEN],
}

impl From<&BayContentField> for mxr_bay_content_field_t {
    fn from(f: &BayContentField) -> Self {
        let mut out = Self {
            key: [0; MXR_BAY_CONTENT_KEY_LEN],
            value: [0; MXR_BAY_CONTENT_VALUE_LEN],
        };
        put_str(&mut out.key, &f.key);
        put_str(&mut out.value, &f.value);
        out
    }
}

/// The high-level state of a device on the network.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum mxr_device_status_t {
    /// Reachable and reporting.
    MXR_DEVICE_ONLINE = 0,
    /// Has stopped answering.
    MXR_DEVICE_OFFLINE = 1,
    /// Announced a reboot.
    MXR_DEVICE_REBOOTING = 2,
    /// Still coming up.
    MXR_DEVICE_BOOTING = 3,
    /// Present but not participating.
    MXR_DEVICE_INACTIVE = 4,
}

impl From<DeviceStatus> for mxr_device_status_t {
    fn from(status: DeviceStatus) -> Self {
        match status {
            DeviceStatus::Online => Self::MXR_DEVICE_ONLINE,
            DeviceStatus::Offline => Self::MXR_DEVICE_OFFLINE,
            DeviceStatus::Rebooting => Self::MXR_DEVICE_REBOOTING,
            DeviceStatus::Booting => Self::MXR_DEVICE_BOOTING,
            DeviceStatus::Inactive => Self::MXR_DEVICE_INACTIVE,
        }
    }
}

/// The CEC power state of whatever is connected to a bay.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum mxr_power_status_t {
    /// The bay has not reported a power state.
    MXR_POWER_UNKNOWN = 0,
    /// Powered on.
    MXR_POWER_ON = 1,
    /// Powered off.
    MXR_POWER_OFF = 2,
}

impl From<Option<PowerStatus>> for mxr_power_status_t {
    fn from(status: Option<PowerStatus>) -> Self {
        match status {
            Some(PowerStatus::On) => Self::MXR_POWER_ON,
            Some(PowerStatus::Off) => Self::MXR_POWER_OFF,
            // A bay that reported PowerStatus::Unknown and one that reported
            // nothing at all are the same answer to the only question a caller
            // can ask of this field.
            Some(PowerStatus::Unknown) | None => Self::MXR_POWER_UNKNOWN,
        }
    }
}

/// The audio return channel a bay is carrying.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum mxr_arc_status_t {
    /// No audio is being returned.
    MXR_ARC_INACTIVE = 0,
    /// Returned over HDMI.
    MXR_ARC_HDMI = 1,
    /// Returned over optical.
    MXR_ARC_OPTICAL = 2,
    /// Returned over analogue.
    MXR_ARC_ANALOG = 3,
}

impl From<ArcStatus> for mxr_arc_status_t {
    fn from(arc: ArcStatus) -> Self {
        match arc {
            ArcStatus::Inactive => Self::MXR_ARC_INACTIVE,
            ArcStatus::Hdmi => Self::MXR_ARC_HDMI,
            ArcStatus::Optical => Self::MXR_ARC_OPTICAL,
            ArcStatus::Analog => Self::MXR_ARC_ANALOG,
        }
    }
}

/// What a device is, and what it is doing.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_device_info_t {
    /// The device's identifier.
    pub uid: mxr_uid_t,
    /// The name the device advertises.
    pub name: [c_char; MXR_NAME_LEN],
    /// Serial number.
    pub serial: [c_char; MXR_SERIAL_LEN],
    /// A friendly model name, derived from the advertised name and the bays
    /// the device reports.
    pub model: [c_char; MXR_MODEL_LEN],
    /// Firmware version string from the hello frame.
    pub version: [c_char; MXR_VERSION_LEN],
    /// The highest protocol version the device can decode, or zero before it
    /// has said. A command above it is refused rather than sent.
    pub supported_protocol: u16,
    /// What the device says it can do, as `MXR_FEATURE_*` bits.
    pub features: u32,
    /// The address the device was last heard from, empty when never.
    pub address: [c_char; MXR_IP_STRING_LEN],
    /// Online, offline, booting or rebooting.
    pub status: mxr_device_status_t,
    /// Whether the device has been heard from recently enough to count as
    /// present.
    pub online: bool,
    /// Whether every part of the device's configuration has arrived.
    ///
    /// A device that withholds its link configuration is reported complete
    /// fifteen seconds after it was discovered, and is asked for the rest up to
    /// three times, a minute apart: an unreported link reads as no link, which
    /// is what a link coming up later looks like anyway. Its bays, and a OneIP device's source list,
    /// are waited for without limit - a caller names things after a bay, and a
    /// name assigned to a placeholder outlives the frame that would have
    /// corrected it. A management client has none of these to send and is
    /// complete from its hello.
    pub configuration_complete: bool,
    /// Whether the device's firmware initialises the configuration it
    /// broadcasts.
    ///
    /// Firmware without it builds some frames over uninitialised stack, so
    /// those fields carry noise rather than values: the scaling flags and,
    /// behind a spuriously set valid bit, the scaling mode and refresh; bay
    /// zero's addresses in the OneIP sources frame; and the padding beside the
    /// remote-control target.
    pub config_initialised: bool,
    /// The mesh master this device follows, zero when it is in no mesh.
    pub mesh_master: mxr_uid_t,
    /// How many HDBaseT outputs this model has.
    pub hdbt_outputs: u8,
    /// Whether installation was marked complete.
    pub setup_done: mxr_tribool_t,
    /// The installer identifier, or -1 when the device has not reported one.
    pub installer_id: i32,
    /// Whether the device has reported a status about itself.
    pub has_system_status: bool,
    /// The status code, meaningful only when `has_system_status` is set.
    pub system_status: u16,
    /// The status message, empty when there is none.
    pub system_message: [c_char; MXR_MESSAGE_LEN],
    /// How many temperatures `mxr_device_temperatures()` would return.
    pub temperature_count: usize,
    /// How many bays `mxr_device_bays()` would return.
    pub bay_count: usize,
    /// Whether the device has announced itself as a mesh controller.
    pub has_mesh_controller_report: bool,
    /// Its priority as controller, lower winning; meaningful only when
    /// `has_mesh_controller_report` is set.
    pub mesh_controller_priority: u16,
    /// The installer id its members take, zero for none; meaningful only when
    /// `has_mesh_controller_report` is set.
    pub mesh_controller_installer: u16,
    /// The name exactly as the device announced it: the bytes of its hello's
    /// name field up to the first NUL, NUL-terminated here. Empty before the
    /// device has said, never substituted, and not necessarily UTF-8.
    pub raw_name: [c_char; MXR_HELLO_FIELD_LEN],
    /// The firmware version exactly as the device announced it, read as
    /// `raw_name` is.
    pub raw_version: [c_char; MXR_HELLO_FIELD_LEN],
    /// The serial exactly as the device announced it, read as `raw_name` is.
    pub raw_serial: [c_char; MXR_HELLO_FIELD_LEN],
    /// Whether the device is online as a unit judges it: `online` is set, and
    /// its bays have arrived since it was first heard, last announced a reboot
    /// or last went offline - a OneIP device's with its source list, any
    /// other's with its primary bay list. Until then a unit uses none of the
    /// device's bays, links or routes.
    pub bays_online: bool,
    /// Whether a frame from the device arrived by multicast within the last
    /// two minutes, the frame that registered it excepted: one sent to a
    /// multicast group, as a unit judges it, which on Linux is read from each
    /// datagram and elsewhere from the endpoint that took it. Unknown before
    /// the client has started, and on one running a single test endpoint
    /// (`target_ip` in its config).
    pub multicast: mxr_tribool_t,
    /// Whether the source hardware address of the device's hellos is known:
    /// only a client that sets `capture_hello_mac` in its config captures it.
    pub has_mac: bool,
    /// The source hardware address of the device's hellos, as a unit stores
    /// it with each one it takes; meaningful only when `has_mac` is set.
    pub mac: [u8; 6],
    /// The IGMP querier the device's last uplink report names, as a unit
    /// stores it; empty while it names none.
    pub igmp_querier: [c_char; MXR_IP_STRING_LEN],
    /// The device is a dedicated mesh controller, such as a router: it has
    /// sent a `CONTROLLER_STATE` hello, which `mxr_controller_hello()` reads.
    pub dedicated_controller: bool,
    /// The device's last membership report says it lost its settings, its
    /// membership possibly with them; its controller adds it back.
    pub mesh_membership_lost: bool,
    /// The membership token the device's last membership report carries,
    /// zero for none: the one its controller gave it. A device before
    /// protocol 0x35 reports none.
    pub mesh_membership_token: u32,
}

/// What a bay is, and what is connected to it.
///
/// A mesh bay, a OneIP bay on one unit standing for another unit's input or
/// output (`is_local` false), reports that unit's own bay 0 in the same
/// direction. Only its identity is its own: `uid`, `port_name`, `bay_num`,
/// `features`, its direction, `is_local` and `v2ip_uid`, which names that
/// unit. Every change to that bay is reported for each mesh bay standing for
/// it as well.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_bay_info_t {
    /// How the bay is addressed.
    pub uid: mxr_bay_uid_t,
    /// The name the device gives the port, such as `Output 1`.
    pub port_name: [c_char; MXR_NAME_LEN],
    /// The name the installer gave the bay, falling back to the port name.
    pub user_name: [c_char; MXR_NAME_LEN],
    /// The bay number the device's own API and topology use, which is not the
    /// port number this library addresses it by.
    pub bay_num: u8,
    /// What the bay is wired for, as `MXR_BAY_*` bits.
    pub features: u32,
    /// Whether the bay takes a signal in.
    pub is_input: bool,
    /// Whether the bay puts a signal out.
    pub is_output: bool,
    /// Whether the bay carries audio and no video.
    pub is_audio: bool,
    /// Whether the bay can decode Dolby.
    pub has_dolby: bool,
    /// Whether the bay is on this device rather than reached through the mesh.
    pub is_local: bool,
    /// The bay routed to this one for video, zero when unrouted.
    pub video_source: mxr_bay_uid_t,
    /// The bay routed to this one for audio, which follows the video source
    /// until the bay is told otherwise. Zero when unrouted.
    pub audio_source: mxr_bay_uid_t,
    /// Power state of what is connected.
    pub power_status: mxr_power_status_t,
    /// Whether the bay is hidden from the installation's user interface.
    pub hidden: mxr_tribool_t,
    /// Whether the device reports the bay as faulty.
    pub faulty: mxr_tribool_t,
    /// Whether the amplifier zone the bay drives is powered on.
    pub zone_powered: mxr_tribool_t,
    /// Whether an HDBaseT link is up.
    pub hdbt_connected: mxr_tribool_t,
    /// Whether a signal is present.
    pub signal_detected: mxr_tribool_t,
    /// Whether hot-plug detect is asserted.
    pub hpd_detected: mxr_tribool_t,
    /// Whether a CEC device answered.
    pub cec_detected: mxr_tribool_t,
    /// Whether the bay's encoder is switched off.
    pub encoder_disabled: mxr_tribool_t,
    /// Whether the bay's decoder is switched off.
    pub decoder_disabled: mxr_tribool_t,
    /// The signal as the device describes it, empty when it has not.
    pub signal_type: [c_char; MXR_SIGNAL_TYPE_LEN],
    /// The signal format the device reports, packed. Read it with the
    /// `mxr_signal_type_*` functions.
    pub signal_mode: mxr_signal_type_t,
    /// Whether audio return is active, and over which connector.
    pub arc: mxr_arc_status_t,
    /// Whether the bay has reported a volume.
    pub has_volume: bool,
    /// The combined left/right volume percentage.
    pub volume: u8,
    /// Whether either channel is muted.
    pub muted: mxr_tribool_t,
    /// Whether the bay has reported a remote-control type.
    pub has_rc_type: bool,
    /// The kind of remote control attached, as the wire value.
    pub rc_type: u8,
    /// Whether the bay has reported an EDID profile.
    pub has_edid_profile: bool,
    /// The EDID profile the bay presents.
    pub edid_profile: u16,
    /// The bay this one mirrors, zero when it mirrors nothing.
    pub mirror: mxr_bay_uid_t,
    /// The audio endpoint this bay feeds, or -1 on a device without them.
    pub audio_endpoint: i16,
    /// The bay on another device this one is linked to, zero when it is
    /// linked to none or that bay is not yet known.
    ///
    /// The link is mesh configuration, not a route: it names the bay elsewhere
    /// that belongs to this one, such as the amplifier zone carrying a OneIP
    /// output's volume. `volume` is already read through it, and
    /// `mxr_set_volume()` already writes through it.
    pub linked_bay: mxr_bay_uid_t,
    /// The unit a OneIP bay stands for, zero when it maps to none.
    pub v2ip_uid: mxr_uid_t,
    /// How many devices `mxr_bay_filtered()` would return.
    pub filtered_count: usize,
    /// Whether the device has sent the bay's status word.
    pub has_status: bool,
    /// The bay's whole status word as the device last sent it, as
    /// `MXR_BAY_STATUS_*` bits with the remote-control type in bits 16-19 and
    /// the source's HDCP mode in bits 22-23; meaningful only when `has_status`
    /// is set.
    pub status: u32,
}

/// Bytes in one EDID: a base block and exactly one extension block.
pub const MXR_EDID_LEN: usize = 256;

/// The audio a bay signal report describes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_audio_details_t {
    /// How the stream is encoded: 0 unknown, 1 L-PCM, 2 high bit rate, 3
    /// IEC 61937 (compressed audio in two-channel frames).
    pub format: u8,
    /// Channel count: the stream's, or the infoframe's where the stream
    /// gives none, and 0 where neither does.
    pub channels: u8,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Whether the source sent a CTA-861 audio infoframe at all.
    ///
    /// Zero is a coding type a source can claim, so without this flag a source
    /// that said nothing could not be told from one that claimed zero.
    pub has_coding: bool,
    /// The coding type the source claims, meaningful only when `has_coding`
    /// is set.
    pub coding: u8,
}

impl From<BayAudioDetails> for mxr_audio_details_t {
    fn from(d: BayAudioDetails) -> Self {
        Self {
            format: d.format,
            channels: d.channels,
            sample_rate: d.sample_rate,
            has_coding: d.coding.is_some(),
            coding: d.coding.unwrap_or(0),
        }
    }
}

/// The signal a bay measures, beyond the description in
/// [`mxr_bay_info_t::signal_type`].
///
/// **On a decoder's output bay the signal description is a snapshot of the
/// routed source, taken when that stream last started.** Nothing refreshes it
/// while the route holds, so a source that changes format in place leaves
/// `frame_rate`, `tmds_clock` and the bay's signal description all reading the
/// format from before the change. Re-routing the bay does resample them, unless
/// the newly selected source's record has not arrived yet - which leaves the
/// previous values standing rather than clearing them.
///
/// The audio block is the exception: it describes the audio the output
/// receives, from the stream's own description while its sender gives one, and
/// the output reports a change in it with the picture unchanged.
///
/// `status` and `scaling` are re-stamped on every scaling change too, so they
/// can be newer than the description beside them. `clock_rate` is computed from
/// the snapshot and carries its age despite sitting with them.
///
/// **For a decoder's current input format, read the input bay it is routed to.**
/// That record is refreshed by the source's own reports, and it is the reason a
/// decoder's own output bay can disagree with the picture on the cable.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_signal_details_t {
    /// Frame rate in Hz, already corrected for a 1000/1001 clock.
    pub frame_rate: f64,
    /// TMDS clock rate in Hz.
    pub tmds_clock: u32,
    /// Video clock rate in Hz, computed rather than measured: the pixel clock of
    /// `scaling` while the bay scales, and otherwise the signal description's
    /// own, halved for 4:2:0 and scaled by colour depth.
    pub clock_rate: u32,
    /// The bay status word from the report's bay block.
    pub status: u32,
    /// The format the bay is scaling to, carrying none while it is not scaling.
    pub scaling: mxr_signal_type_t,
}

/// A ProAmp8 zone's gain, delay, tone and power settings.
///
/// Gains and volume limits run 0-248 in 0.5dB steps, with 200 as 0dB. Tone and
/// EQ values are neutral at 128.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mxr_amp_zone_settings_t {
    /// Left channel gain.
    pub gain_left: u8,
    /// Right channel gain.
    pub gain_right: u8,
    /// Lowest volume the zone may be set to.
    pub volume_min: u8,
    /// Highest volume the zone may be set to.
    pub volume_max: u8,
    /// Bass tone control.
    pub bass: u8,
    /// Treble tone control.
    pub treble: u8,
    /// 0 = normal, 1 = bridged.
    pub bridged: u8,
    /// Power-on mode.
    pub power_mode: u8,
    /// Signal level that switches the zone on automatically.
    pub power_level: u8,
    /// Left channel delay, in milliseconds.
    pub delay_left: u32,
    /// Right channel delay, in milliseconds.
    pub delay_right: u32,
    /// Idle time before the zone powers down, in seconds.
    pub power_timeout: u32,
    /// Left channel EQ, from 100Hz to 10KHz.
    pub eq_left: [u8; MXR_AMP_EQ_BANDS],
    /// Right channel EQ, from 100Hz to 10KHz.
    pub eq_right: [u8; MXR_AMP_EQ_BANDS],
}

impl From<AmpZoneSettings> for mxr_amp_zone_settings_t {
    fn from(s: AmpZoneSettings) -> Self {
        Self {
            gain_left: s.gain_left,
            gain_right: s.gain_right,
            volume_min: s.volume_min,
            volume_max: s.volume_max,
            bass: s.bass,
            treble: s.treble,
            bridged: s.bridged,
            power_mode: s.power_mode,
            power_level: s.power_level,
            delay_left: s.delay_left,
            delay_right: s.delay_right,
            power_timeout: s.power_timeout,
            eq_left: s.eq_left,
            eq_right: s.eq_right,
        }
    }
}

impl From<mxr_amp_zone_settings_t> for AmpZoneSettings {
    fn from(s: mxr_amp_zone_settings_t) -> Self {
        Self {
            gain_left: s.gain_left,
            gain_right: s.gain_right,
            volume_min: s.volume_min,
            volume_max: s.volume_max,
            delay_left: s.delay_left,
            delay_right: s.delay_right,
            bass: s.bass,
            treble: s.treble,
            bridged: s.bridged,
            power_mode: s.power_mode,
            power_level: s.power_level,
            power_timeout: s.power_timeout,
            eq_left: s.eq_left,
            eq_right: s.eq_right,
        }
    }
}

impl From<BaySignalDetails> for mxr_signal_details_t {
    fn from(d: BaySignalDetails) -> Self {
        Self {
            frame_rate: d.frame_rate,
            tmds_clock: d.tmds_clock,
            clock_rate: d.clock_rate,
            status: d.status.bits(),
            scaling: d.scaling.to_wire(),
        }
    }
}

impl mxr_device_info_t {
    /// Copies a snapshot into the C shape.
    fn of(info: &DeviceInfo) -> Self {
        let mut out = Self {
            uid: info.uid.into(),
            name: [0; MXR_NAME_LEN],
            serial: [0; MXR_SERIAL_LEN],
            model: [0; MXR_MODEL_LEN],
            version: [0; MXR_VERSION_LEN],
            supported_protocol: info.supported_protocol,
            features: info.features.bits(),
            address: [0; MXR_IP_STRING_LEN],
            status: info.status.into(),
            online: info.online,
            configuration_complete: info.configuration_complete,
            config_initialised: info.config_initialised,
            mesh_master: info.mesh_master.into(),
            hdbt_outputs: info.hdbt_outputs,
            setup_done: info.setup_done.into(),
            // The wire field is 16 bits, so -1 cannot collide with a value a
            // device could report.
            installer_id: info.installer_id.map_or(-1, i32::from),
            has_system_status: info.system_status.is_some(),
            system_status: info.system_status.as_ref().map_or(0, |(code, _)| *code),
            system_message: [0; MXR_MESSAGE_LEN],
            temperature_count: info.temperatures.len(),
            bay_count: info.bays.len(),
            has_mesh_controller_report: info.mesh_controller_report.is_some(),
            mesh_controller_priority: info.mesh_controller_report.map_or(0, |r| r.priority),
            mesh_controller_installer: info.mesh_controller_report.map_or(0, |r| r.installer),
            raw_name: [0; MXR_HELLO_FIELD_LEN],
            raw_version: [0; MXR_HELLO_FIELD_LEN],
            raw_serial: [0; MXR_HELLO_FIELD_LEN],
            bays_online: info.bays_online,
            multicast: info.multicast.into(),
            has_mac: info.mac.is_some(),
            mac: info.mac.unwrap_or_default().0,
            igmp_querier: [0; MXR_IP_STRING_LEN],
            dedicated_controller: info.dedicated_controller,
            mesh_membership_lost: info.mesh_membership_lost,
            mesh_membership_token: info.mesh_membership_token,
        };
        if let Some(querier) = info.igmp_querier {
            put_str(&mut out.igmp_querier, &querier.to_string());
        }
        put_bytes(&mut out.raw_name, &info.raw_name);
        put_bytes(&mut out.raw_version, &info.raw_version);
        put_bytes(&mut out.raw_serial, &info.raw_serial);
        put_str(&mut out.name, &info.name);
        put_str(&mut out.serial, &info.serial);
        put_str(&mut out.model, &info.model);
        put_str(&mut out.version, &info.version);
        if let Some(address) = info.address {
            put_str(&mut out.address, &address.to_string());
        }
        if let Some((_, message)) = &info.system_status {
            put_str(&mut out.system_message, message);
        }
        out
    }
}

impl mxr_bay_info_t {
    /// Copies a snapshot into the C shape.
    fn of(info: &BayInfo) -> Self {
        let mut out = Self {
            uid: info.uid.into(),
            port_name: [0; MXR_NAME_LEN],
            user_name: [0; MXR_NAME_LEN],
            bay_num: info.bay_num,
            features: info.features.bits(),
            is_input: info.is_input,
            is_output: info.is_output,
            is_audio: info.is_audio,
            has_dolby: info.has_dolby,
            is_local: info.is_local,
            video_source: bay_or_zero(info.video_source),
            audio_source: bay_or_zero(info.audio_source),
            power_status: info.power_status.into(),
            hidden: info.hidden.into(),
            faulty: info.faulty.into(),
            zone_powered: info.zone_powered.into(),
            hdbt_connected: info.hdbt_connected.into(),
            signal_detected: info.signal_detected.into(),
            hpd_detected: info.hpd_detected.into(),
            cec_detected: info.cec_detected.into(),
            encoder_disabled: info.encoder_disabled.into(),
            decoder_disabled: info.decoder_disabled.into(),
            signal_type: [0; MXR_SIGNAL_TYPE_LEN],
            signal_mode: info.signal_mode.to_wire(),
            arc: info.arc.into(),
            has_volume: info.volume.is_some(),
            volume: info.volume.map_or(0, |v| v.volume()),
            muted: info.volume.and_then(|v| v.muted()).into(),
            has_rc_type: info.rc_type.is_some(),
            rc_type: info.rc_type.map_or(0, |t| t.to_wire()),
            has_edid_profile: info.edid_profile.is_some(),
            edid_profile: info.edid_profile.map_or(0, |p| p.to_wire()),
            mirror: bay_or_zero(info.mirror.target),
            // An endpoint is a byte on the wire, so -1 cannot collide with one.
            audio_endpoint: info.audio_endpoint.map_or(-1, i16::from),
            linked_bay: bay_or_zero(info.linked_bay),
            v2ip_uid: info.v2ip_uid.into(),
            filtered_count: info.filtered.len(),
            has_status: info.status.is_some(),
            status: info.status.map_or(0, |s| s.bits()),
        };
        put_str(&mut out.port_name, &info.port_name);
        put_str(&mut out.user_name, &info.user_name);
        if let Some(signal_type) = &info.signal_type {
            put_str(&mut out.signal_type, signal_type);
        }
        out
    }
}

/// Fills `out` with what is known about a device.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_device_info_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_device(
    remote: *const mxr_remote_t,
    uid: mxr_uid_t,
    out: *mut mxr_device_info_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("device info");
        }
        match r.remote.device(uid.into()) {
            Some(info) => {
                // SAFETY: checked non-null just above.
                unsafe { *out = mxr_device_info_t::of(&info) };
                mxr_result_t::MXR_OK
            }
            None => not_heard_from(uid),
        }
    })
}

/// Fills `out` with what is known about a bay.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_bay_info_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_bay_info_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("bay info");
        }
        match r.remote.bay(bay.into()) {
            Some(info) => {
                // SAFETY: checked non-null just above.
                unsafe { *out = mxr_bay_info_t::of(&info) };
                mxr_result_t::MXR_OK
            }
            None => fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            ),
        }
    })
}

/// Fills `out` with the signal a bay measures.
///
/// Fails with `MXR_ERR_NOT_REPORTED` on a bay that has sent no signal report.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_signal_details_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_signal_details(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_signal_details_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("signal details");
        }
        let Some(info) = r.remote.bay(bay.into()) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
        };
        match info.signal_details {
            Some(details) => {
                // SAFETY: checked non-null just above.
                unsafe { *out = details.into() };
                mxr_result_t::MXR_OK
            }
            None => fail(
                mxr_result_t::MXR_ERR_NOT_REPORTED,
                "the bay has reported no signal details",
            ),
        }
    })
}

/// Writes the power state a command asked for and the unit behind a bay has not
/// reported yet, `MXR_POWER_UNKNOWN` with no command under way. `on_bay_update`
/// announces its start and its end.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_power_status_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_power_transition(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_power_status_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("power transition");
        }
        let Some(info) = r.remote.bay(bay.into()) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
        };
        // SAFETY: checked non-null just above.
        unsafe { *out = info.power_transition.into() };
        mxr_result_t::MXR_OK
    })
}

/// Writes the audio clip level a bay last reported: zero when clipping ended,
/// any other value while it lasts. `on_bay_update` announces its changes.
///
/// Returns `MXR_ERR_NOT_REPORTED` until the first report, and again once the
/// device went offline or may have restarted. A device sends the level only
/// when it changes, so one whose report of the end was lost reads as clipping
/// until its next report.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable `uint8_t`.
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_clip_level(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut u8,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("clip level");
        }
        let Some(info) = r.remote.bay(bay.into()) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
        };
        let Some(level) = info.clip_level else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_REPORTED,
                "the bay has no reported clip level",
            );
        };
        // SAFETY: checked non-null just above.
        unsafe { *out = level };
        mxr_result_t::MXR_OK
    })
}

/// Fills `out` with the audio a bay's signal report describes.
///
/// Separate from `mxr_bay_signal_details()` because a report can carry video
/// and no audio: the video block is filled in whenever there is a signal,
/// while the audio block appears only once the source claims one. Fails with
/// `MXR_ERR_NOT_REPORTED` where the report carried none.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_audio_details_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_audio_details(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_audio_details_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("audio details");
        }
        let Some(info) = r.remote.bay(bay.into()) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
        };
        match info.signal_details.and_then(|d| d.audio) {
            Some(audio) => {
                // SAFETY: checked non-null just above.
                unsafe { *out = audio.into() };
                mxr_result_t::MXR_OK
            }
            None => fail(
                mxr_result_t::MXR_ERR_NOT_REPORTED,
                "the bay has reported no audio alongside its signal",
            ),
        }
    })
}

/// Copies the EDID a device last reported into `out`.
///
/// `output` picks the EDID of the display on the device's output over the one
/// the device presents to the source on its input. Ask for one with
/// `mxr_request_edid()`; until a device has answered, or been overheard
/// answering a peer, this fails with `MXR_ERR_NOT_REPORTED`.
///
/// `cap` must be at least `MXR_EDID_LEN`.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at `cap` writable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn mxr_device_edid(
    remote: *const mxr_remote_t,
    device: mxr_uid_t,
    output: bool,
    out: *mut u8,
    cap: usize,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("edid");
        }
        if cap < MXR_EDID_LEN {
            return fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                &format!("an EDID needs {MXR_EDID_LEN} bytes, and {cap} were offered"),
            );
        }
        let Some(edid) = r.remote.edid(device.into(), output) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_REPORTED,
                "the device has reported no EDID",
            );
        };
        // A record is one block and one extension, and the receive path drops
        // a reply of any other length, so this is the whole of what arrived.
        let n = edid.len().min(MXR_EDID_LEN);
        // SAFETY: out is non-null with at least MXR_EDID_LEN writable bytes,
        // checked above, and n is no larger.
        unsafe { std::ptr::copy_nonoverlapping(edid.as_ptr(), out, n) };
        mxr_result_t::MXR_OK
    })
}

/// Fills `out` with an amplifier zone's settings.
///
/// Fails with `MXR_ERR_NOT_REPORTED` on a bay that is not an amplifier zone or
/// has not reported its settings.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` points at a writable
/// [`mxr_amp_zone_settings_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_amp_settings(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_amp_zone_settings_t,
) -> mxr_result_t {
    // SAFETY: the caller guarantees a live handle or null.
    let handle = unsafe { remote.as_ref() };
    with(handle, |r| {
        if out.is_null() {
            return null_out("amp zone settings");
        }
        let Some(info) = r.remote.bay(bay.into()) else {
            return fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
        };
        match info.amp_settings {
            Some(settings) => {
                // SAFETY: checked non-null just above.
                unsafe { *out = settings.into() };
                mxr_result_t::MXR_OK
            }
            None => fail(
                mxr_result_t::MXR_ERR_NOT_REPORTED,
                "the bay has reported no amplifier settings",
            ),
        }
    })
}

/// Writes a device's bays in port order, and returns how many there are.
///
/// Returns the full count even when it exceeds `cap`, so calling with `cap`
/// zero sizes the buffer. Returns zero for a device never heard from.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_bay_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_device_bays(
    remote: *const mxr_remote_t,
    uid: mxr_uid_t,
    out: *mut mxr_bay_uid_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(info) = (unsafe { device_info(remote, uid) }) else {
            return 0;
        };
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_into(&info.bays, out, cap) }
    })
}

/// Writes the inputs whose video an output can show, in port order, and
/// returns how many there are: those of its own device, mesh bays included,
/// that carry video and are not hidden.
///
/// It lists what the device has, not what a user is to be offered: an input
/// stays listed while its unit is offline or advertises no streams, and when
/// `mxr_bay_filtered()` names its unit. Zero for an input, and until the device
/// has reported its bays.
///
/// Returns the full count even when it exceeds `cap`, so calling with `cap`
/// zero sizes the buffer.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_bay_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_available_video_sources(
    remote: *const mxr_remote_t,
    output: mxr_bay_uid_t,
    out: *mut mxr_bay_uid_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        let sources = r.remote.available_video_sources(output.into());
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_into(&sources, out, cap) }
    })
}

/// Writes the inputs whose audio an output can play, and returns how many
/// there are: as `mxr_available_video_sources()`, with the audio inputs.
///
/// An input fed by an output of another device, as an amplifier's by a OneIP
/// receiver, also brings in what that output can play, listed ahead of the
/// input itself. Each source is listed once.
///
/// Returns the full count even when it exceeds `cap`, so calling with `cap`
/// zero sizes the buffer.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_bay_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_available_audio_sources(
    remote: *const mxr_remote_t,
    output: mxr_bay_uid_t,
    out: *mut mxr_bay_uid_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        let sources = r.remote.available_audio_sources(output.into());
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_into(&sources, out, cap) }
    })
}

/// Writes the temperatures a device reports, in its own order, in degrees
/// Celsius, and returns how many there are. A sensor the device failed to read
/// reports -55.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable bytes.
#[no_mangle]
pub unsafe extern "C" fn mxr_device_temperatures(
    remote: *const mxr_remote_t,
    uid: mxr_uid_t,
    out: *mut i8,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(info) = (unsafe { device_info(remote, uid) }) else {
            return 0;
        };
        // SAFETY: the caller guarantees cap writable bytes at out.
        unsafe { copy_into(&info.temperatures, out, cap) }
    })
}

/// Writes the devices whose signals a bay refuses, and returns how many there
/// are.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_uid_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_filtered(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_uid_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        let Some(info) = r.remote.bay(bay.into()) else {
            fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
            return 0;
        };
        // SAFETY: the caller guarantees cap writable elements at out.
        unsafe { copy_into(&info.filtered, out, cap) }
    })
}

/// Writes what the source on an input is showing, in the order it is meant
/// to be shown, and returns how many fields there are.
///
/// Zero means the input shows nothing now. Its unit reports this whenever it
/// changes, announced through `on_bay_update`, and keeps it while the source
/// has no signal, so check `mxr_bay_info_t.signal_detected` before showing
/// it.
///
/// # Safety
///
/// `remote` is null or a live handle, and `out` is null or points at `cap`
/// writable [`mxr_bay_content_field_t`].
#[no_mangle]
pub unsafe extern "C" fn mxr_bay_content(
    remote: *const mxr_remote_t,
    bay: mxr_bay_uid_t,
    out: *mut mxr_bay_content_field_t,
    cap: usize,
) -> usize {
    guard(0, || {
        // SAFETY: the caller guarantees a live handle or null.
        let Some(r) = (unsafe { remote.as_ref() }) else {
            fail(
                mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
                "the client handle is null",
            );
            return 0;
        };
        let Some(info) = r.remote.bay(bay.into()) else {
            fail(
                mxr_result_t::MXR_ERR_NOT_FOUND,
                &format!("no bay {}", mx_remote::BayUid::from(bay)),
            );
            return 0;
        };
        if !out.is_null() {
            // SAFETY: the caller guarantees cap writable elements at out.
            let dst = unsafe { std::slice::from_raw_parts_mut(out, cap) };
            for (slot, field) in dst.iter_mut().zip(&info.content) {
                *slot = field.into();
            }
        }
        info.content.len()
    })
}

/// The snapshot of a device, having reported why there is none.
///
/// # Safety
///
/// `remote` is null or a live handle.
unsafe fn device_info(remote: *const mxr_remote_t, uid: mxr_uid_t) -> Option<DeviceInfo> {
    // SAFETY: the caller guarantees a live handle or null.
    let Some(r) = (unsafe { remote.as_ref() }) else {
        fail(
            mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
            "the client handle is null",
        );
        return None;
    };
    let info = r.remote.device(uid.into());
    if info.is_none() {
        not_heard_from(uid);
    }
    info
}

/// Copies a list into a caller's array and reports how long the list is.
///
/// # Safety
///
/// `out` is null or points at `cap` writable elements.
pub(crate) unsafe fn copy_into<T: Copy, U: Copy + Into<T>>(
    items: &[U],
    out: *mut T,
    cap: usize,
) -> usize {
    if !out.is_null() {
        // SAFETY: the caller guarantees cap writable elements at out.
        let dst = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        for (slot, item) in dst.iter_mut().zip(items) {
            *slot = (*item).into();
        }
    }
    items.len()
}

pub(crate) fn null_out(what: &str) -> mxr_result_t {
    fail(
        mxr_result_t::MXR_ERR_INVALID_ARGUMENT,
        &format!("the {what} output pointer is null"),
    )
}

pub(crate) fn not_heard_from(uid: mxr_uid_t) -> mxr_result_t {
    fail(
        mxr_result_t::MXR_ERR_NOT_FOUND,
        &format!("no device {}", mx_remote::DeviceUid::from(uid)),
    )
}
