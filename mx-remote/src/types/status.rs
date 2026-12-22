// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Device and bay state.

use core::fmt;

use crate::wire::{BayStatus, BayUid, FirmwareType, MxrSignalType};

/// The high-level state of a device or bay on the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeviceStatus {
    /// Reachable and reporting.
    #[default]
    Online,
    /// Has stopped answering.
    Offline,
    /// Announced a reboot.
    Rebooting,
    /// Still coming up.
    Booting,
    /// Present but not participating.
    Inactive,
}

impl fmt::Display for DeviceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Online => "Online",
            Self::Offline => "Offline",
            Self::Rebooting => "Rebooting",
            Self::Booting => "Booting",
            Self::Inactive => "Inactive",
        })
    }
}

/// The CEC power state of a device connected to a bay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PowerStatus {
    /// The device has not reported a power state.
    #[default]
    Unknown,
    /// Powered on.
    On,
    /// Powered off.
    Off,
}

impl fmt::Display for PowerStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Unknown => "unknown",
        })
    }
}

/// The connect / signal-detect state reported for a bay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnectStatus {
    /// The device has not reported a connect state.
    #[default]
    Unknown,
    /// Something is attached.
    Connected,
    /// Nothing is attached.
    Disconnected,
}

impl fmt::Display for ConnectStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connected => "connected",
            Self::Disconnected => "disconnected",
            Self::Unknown => "unknown",
        })
    }
}

/// The visibility state of a bay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HiddenStatus {
    /// The device has not reported a visibility.
    #[default]
    Unknown,
    /// Hidden from the user interface.
    Hidden,
    /// Shown in the user interface.
    Visible,
}

impl fmt::Display for HiddenStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Hidden => "hidden",
            Self::Visible => "visible",
            Self::Unknown => "unknown",
        })
    }
}

/// The value that means "leave this one alone" in a volume or mute field.
///
/// It is not a level and not a mute state. A device reads it as "do not
/// change", and the right channel additionally as "no such channel", so a
/// decoder that surfaces it as a volume of 255 or as a muted pair reports a
/// setting the sender was declining to touch.
pub const VOLUME_UNCHANGED: u8 = 0xFF;

/// The per-channel mute bitfield: bit 0 is left, bit 1 is right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MuteStatus(u8);

impl MuteStatus {
    /// Wraps the raw wire byte.
    pub const fn from_wire(value: u8) -> Self {
        Self(value)
    }

    /// Returns the raw wire byte.
    pub const fn to_wire(self) -> u8 {
        self.0
    }

    /// Whether the left channel is muted.
    pub const fn left(self) -> bool {
        self.0 & (1 << 0) != 0
    }

    /// Whether the right channel is muted.
    pub const fn right(self) -> bool {
        self.0 & (1 << 1) != 0
    }

    /// Whether either channel is muted.
    pub const fn muted(self) -> bool {
        self.0 != 0
    }
}

/// The volume and mute state of a bay.
///
/// A `None` field is one the device did not report, which is distinct from a
/// reported zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VolumeMuteStatus {
    /// Left channel volume, as a percentage.
    pub volume_left: Option<u8>,
    /// Right channel volume, as a percentage.
    pub volume_right: Option<u8>,
    /// Whether the left channel is muted.
    pub muted_left: Option<bool>,
    /// Whether the right channel is muted.
    pub muted_right: Option<bool>,
}

impl VolumeMuteStatus {
    /// The combined left/right volume percentage, or zero when neither channel
    /// reported one.
    pub fn volume(&self) -> u8 {
        match (self.volume_left, self.volume_right) {
            (Some(l), Some(r)) => ((u16::from(l) + u16::from(r)) / 2) as u8,
            (Some(l), None) => l,
            (None, Some(r)) => r,
            (None, None) => 0,
        }
    }

    /// The combined mute state, or `None` when neither channel reported one.
    pub fn muted(&self) -> Option<bool> {
        match (self.muted_left, self.muted_right) {
            (None, None) => None,
            (l, r) => Some(l.unwrap_or(false) || r.unwrap_or(false)),
        }
    }

    /// Encodes the 3-byte `[volume_left, volume_right, muted]` field. A channel
    /// with no volume is sent the other one's, or [`VOLUME_UNCHANGED`] when
    /// neither has one.
    pub(crate) fn wire(&self) -> [u8; 3] {
        let (left, right) = (self.volume_left, self.volume_right);
        [
            left.or(right).unwrap_or(VOLUME_UNCHANGED),
            right.or(left).unwrap_or(VOLUME_UNCHANGED),
            self.muted_value(),
        ]
    }

    /// Encodes the mute field: a per-channel bitmask, or
    /// [`VOLUME_UNCHANGED`] where neither channel says.
    ///
    /// Not knowing is not the same as knowing it is unmuted. Zero is what a
    /// device is told to unmute by, so sending it for a caller who named no
    /// mute state would unmute a bay they only meant to set the volume of.
    fn muted_value(&self) -> u8 {
        match self.muted() {
            None => VOLUME_UNCHANGED,
            Some(false) => 0,
            Some(true) => match (
                self.muted_left.unwrap_or(false),
                self.muted_right.unwrap_or(false),
            ) {
                (true, true) => 3,
                (true, false) => 1,
                _ => 2,
            },
        }
    }
}

/// What a bay signal status report carries beyond the signal-detected flag and
/// the human-readable signal type.
///
/// **On a decoder's output bay the signal description is a snapshot of the
/// routed source, taken when that stream last started.** Nothing refreshes it
/// while the route holds, so a source that changes format in place leaves
/// [`frame_rate`](Self::frame_rate), [`tmds_clock`](Self::tmds_clock) and the
/// bay's signal description all reading the format from before the change.
/// Re-routing the bay does resample them, unless the newly selected source's
/// record has not arrived yet - which leaves the previous values standing
/// rather than clearing them.
///
/// [`audio`](Self::audio) is the exception: it describes the audio the output
/// receives, from the stream's own description while its sender gives one, and
/// the output reports a change in it with the picture unchanged.
///
/// [`status`](Self::status) and [`scaling`](Self::scaling) are re-stamped on
/// every scaling change too, so they can be newer than the description beside
/// them. [`clock_rate`](Self::clock_rate) is computed from the snapshot and
/// carries its age despite sitting with them.
///
/// **For a decoder's current input format, read the input bay it is routed to.**
/// That record is refreshed by the source's own reports, and it is the reason a
/// decoder's own output bay can disagree with the picture on the cable.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BaySignalDetails {
    /// Frame rate in Hz, already corrected for a 1000/1001 clock.
    pub frame_rate: f64,
    /// TMDS clock rate in Hz.
    pub tmds_clock: u32,
    /// The bay status word from the report's bay block.
    pub status: BayStatus,
    /// The format the bay is scaling to, not [`MxrSignalType::is_set`] while it
    /// is not scaling.
    pub scaling: MxrSignalType,
    /// Video clock rate in Hz, computed rather than measured: the pixel clock of
    /// [`scaling`](Self::scaling) while the bay scales, and otherwise the
    /// signal description's own, halved for 4:2:0 and scaled by colour depth.
    pub clock_rate: u32,
    /// The audio alongside the video, absent when the report carried no audio
    /// block.
    pub audio: Option<BayAudioDetails>,
    /// The video the report describes, absent unless it marks a valid stream.
    pub video: Option<BayVideoDetails>,
}

/// The video a bay signal report describes: what
/// [`BayInfo::signal_type`](crate::BayInfo::signal_type) is written from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BayVideoDetails {
    /// The stream's video mode id, 0 when it names none.
    pub svd: u8,
    /// The active width: the mode's, or the measured one for a stream
    /// without a known mode.
    pub width: u16,
    /// The active height, as [`width`](Self::width).
    pub height: u16,
    /// The colour space: 0 RGB, 1 4:4:4, 2 4:2:2, 3 4:2:0.
    pub colour: u8,
    /// Bits per component.
    pub bpp: u8,
    /// Whether the stream is interlaced.
    pub interlaced: bool,
    /// Whether the stream carries HDR.
    pub hdr: bool,
}

/// A Pulse-Eight device a unit reports connected to one of its bays, from
/// the long form of its connect frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct P8ModelInfo {
    /// The device's vendor name.
    pub vendor: String,
    /// The device's model name.
    pub model: String,
    /// The device's board revision.
    pub board_rev: u8,
    /// The device's serial.
    pub serial: String,
    /// The device's firmware version.
    pub version: String,
    /// The mode of the bay on the device: -1 unknown, 0 input, 1 output.
    pub remote_mode: i32,
    /// The bay's number on the device.
    pub remote_bay: i32,
    /// Whether the bay connects back to the reporting unit itself.
    pub loopback: bool,
    /// Whether the device is connected over HDMI rather than through mx_remote.
    pub hdmi: bool,
    /// The device's address, unspecified while unknown.
    pub ip: std::net::Ipv4Addr,
    /// The device's netmask.
    pub mask: std::net::Ipv4Addr,
    /// The device's gateway.
    pub gateway: std::net::Ipv4Addr,
}

/// The audio a bay signal report describes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BayAudioDetails {
    /// How the stream is encoded: 0 unknown, 1 L-PCM, 2 high bit rate, 3
    /// IEC 61937 (compressed audio in two-channel frames).
    pub format: u8,
    /// Channel count: the stream's, or the infoframe's where the stream
    /// gives none, and 0 where neither does.
    pub channels: u8,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// The coding type the source claims in its CTA-861 audio infoframe, and
    /// `None` where it sent no infoframe at all.
    ///
    /// The two are worth keeping apart: a source sending no infoframe leaves
    /// this field zero, and zero is also what a source claiming "refer to the
    /// stream header" writes into it.
    pub coding: Option<u8>,
}

/// A firmware component reported by a device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirmwareVersion {
    /// Which component this describes.
    pub firmware_type: FirmwareType,
    /// When the image was built or installed, in seconds since the Unix epoch,
    /// or 0 when it carries no time.
    pub timestamp: u32,
    /// Human-readable version string.
    pub version: String,
    /// Checksum of the image.
    pub hash: u32,
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "firmware {} version {} hash {}",
            self.firmware_type, self.version, self.hash
        )
    }
}

/// The most bytes in a [`BayContentField::key`].
pub const BAY_CONTENT_KEY_MAX: usize = 31;

/// The most characters in a [`BayContentField::value`], all printable
/// Latin-1.
pub const BAY_CONTENT_VALUE_MAX: usize = 255;

/// One thing an input's source is showing, such as its channel name.
///
/// A source reports these as named values in the order they are meant to be
/// shown. The names are open-ended: a driver for a new kind of source adds
/// its own without any other unit changing, so a caller passes on names it
/// does not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BayContentField {
    /// What the value is, such as `name` or `number`.
    pub key: String,
    /// The value, as text.
    pub value: String,
}

/// Whether an output bay mirrors another device's output, and which one.
///
/// The default is "not mirroring".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BayMirrorStatus {
    /// The bay being mirrored, or `None` when this bay mirrors nothing.
    pub target: Option<BayUid>,
}

impl BayMirrorStatus {
    /// Reports whether this bay mirrors another.
    pub const fn is_mirroring(&self) -> bool {
        self.target.is_some()
    }
}

/// One device a unit found behind its switch ports, in its topology report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopologyEntry {
    /// The device this entry describes.
    pub uid: crate::wire::DeviceUid,
    /// The sender's switch ports this device's MAC address was learnt on, one
    /// bit per port.
    pub mask: u32,
}

/// The audio return channel a bay is carrying.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArcStatus {
    /// No audio is being returned.
    #[default]
    Inactive,
    /// Returned over HDMI.
    Hdmi,
    /// Returned over optical.
    Optical,
    /// Returned over analogue.
    Analog,
}

impl fmt::Display for ArcStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Inactive => "Inactive",
            Self::Hdmi => "HDMI",
            Self::Optical => "optical",
            Self::Analog => "analog",
        })
    }
}

/// The time zone a device announces for its mesh.
///
/// The mesh controller announces it with every periodic broadcast, and each
/// device of the mesh keeps its clock and its power save windows by it. An
/// empty name and rule mean the controller has none, and the devices keep
/// UTC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeZone {
    /// The IANA name, such as `Europe/Amsterdam`.
    pub zone: String,
    /// The POSIX TZ rule the devices keep time by, such as
    /// `CET-1CEST,M3.5.0,M10.5.0/3`.
    pub rule: String,
}
