// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! OneIP stream configuration, statistics and the sink-side route.

use core::fmt;
use std::net::Ipv4Addr;

use crate::wire::{
    DeviceUid, MxrSignalType, V2ipColourSpace, V2ipDeviceSetting, V2ipDownmixLevel,
    V2ipDownmixMode, V2ipPowerSaveLevel, V2ipPtpFlag, V2ipPtpLock, V2ipPtpMode, V2ipSdpClockMode,
    V2ipSdpClockState, V2ipSdpEncoding, V2ipSdpFlag, V2ipSdpMediaClock, V2ipSdpRefClock,
    V2ipTestPattern, V2ipTestcardFlag, V2ipToneMode, V2ipVlanFlag, V2IP_AUDIO_DEFAULT_CHANNELS,
    V2IP_AUDIO_DEFAULT_SAMPLE_RATE, V2IP_DSCP_MAX, V2IP_DSCP_SET, V2IP_IR_PROFILE_MAX,
    V2IP_IR_PROFILE_NOT_SET,
};

/// Which of a OneIP device's streams an address describes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamKind {
    /// The video stream.
    #[default]
    Video,
    /// The audio stream.
    Audio,
    /// The ancillary-data stream.
    Anc,
    /// The audio-return stream.
    Arc,
}

impl fmt::Display for StreamKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Anc => "anc",
            Self::Arc => "arc",
        })
    }
}

/// A single multicast stream address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V2ipStreamSource {
    /// Which stream this address is for.
    pub kind: StreamKind,
    /// The multicast group.
    pub ip: Ipv4Addr,
    /// The destination UDP port.
    pub port: u16,
}

impl Default for V2ipStreamSource {
    fn default() -> Self {
        Self {
            kind: StreamKind::default(),
            ip: Ipv4Addr::UNSPECIFIED,
            port: 0,
        }
    }
}

impl V2ipStreamSource {
    /// Reports whether this carries a usable address: a multicast group and a
    /// non-zero port, both, matching firmware `mxr_v2ip_stream_valid`.
    pub const fn is_valid(&self) -> bool {
        self.ip.is_multicast() && self.port != 0
    }
}

impl fmt::Display for V2ipStreamSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}:{}", self.kind, self.ip, self.port)
    }
}

/// The streams advertised by a single OneIP source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipStreamSources {
    /// The originating device, or the zero UID when it is not known.
    pub uid: DeviceUid,
    /// The video stream.
    pub video: V2ipStreamSource,
    /// The audio stream.
    pub audio: V2ipStreamSource,
    /// The ancillary-data stream.
    pub anc: V2ipStreamSource,
    /// The audio-return stream, when one is advertised.
    pub arc: Option<V2ipStreamSource>,
}

impl fmt::Display for V2ipStreamSources {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "video:{} audio:{} anc:{}",
            self.video, self.audio, self.anc
        )
    }
}

/// One multicast destination in a route the caller assembles.
///
/// The unspecified address sends the slot zeroed, naming no group for that
/// stream. It is not a way to leave one stream alone: the firmware decides
/// whether a sink has a manual route at all by reading the video and
/// ancillary slots, so an empty one of those disqualifies the whole route
/// rather than preserving anything - see
/// [`crate::Remote::select_source_addr`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V2ipRouteTarget {
    /// The multicast group.
    pub ip: Ipv4Addr,
    /// The destination UDP port. Zero means the standard port for the stream
    /// this target is given as.
    pub port: u16,
}

impl Default for V2ipRouteTarget {
    fn default() -> Self {
        Self {
            ip: Ipv4Addr::UNSPECIFIED,
            port: 0,
        }
    }
}

impl V2ipRouteTarget {
    /// A target at the standard port for its stream.
    pub const fn new(ip: Ipv4Addr) -> Self {
        Self { ip, port: 0 }
    }

    /// The port to send, substituting `standard` for an unset one.
    pub(crate) const fn port_or(self, standard: u16) -> u16 {
        if self.port == 0 {
            standard
        } else {
            self.port
        }
    }
}

impl fmt::Display for V2ipRouteTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.ip, self.port)
    }
}

/// The three streams a manual route points a OneIP sink at.
///
/// Fill in all three. The firmware decides whether a sink has a manual route
/// at all by looking at the video and ancillary groups, so a route carrying
/// only audio does not register as one and the sink falls back to the audio
/// source its mesh picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipRoute {
    /// The video stream, at [`crate::V2IP_PORT_VIDEO`] unless the port says otherwise.
    pub video: V2ipRouteTarget,
    /// The audio stream, at [`crate::V2IP_PORT_AUDIO`] unless the port says otherwise.
    pub audio: V2ipRouteTarget,
    /// The ancillary-data stream, at [`crate::V2IP_PORT_ANC`] unless the port says
    /// otherwise.
    pub anc: V2ipRouteTarget,
}

impl V2ipRoute {
    /// The three streams of one source, at the ports it advertises them on.
    pub fn of(sources: &V2ipStreamSources) -> Self {
        let target = |s: &V2ipStreamSource| V2ipRouteTarget {
            ip: s.ip,
            port: s.port,
        };
        Self {
            video: target(&sources.video),
            audio: target(&sources.audio),
            anc: target(&sources.anc),
        }
    }
}

impl fmt::Display for V2ipRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "video:{} audio:{} anc:{}",
            self.video, self.audio, self.anc
        )
    }
}

/// The sample rate and channel count a OneIP audio stream is decoded at.
///
/// Fill both in. The firmware header calls zero "use the default", but the
/// path that applies a manual route substitutes nothing: it hands the pair to
/// the FPGA as it arrived, and the FPGA rejects a zero rate and takes the
/// whole switch down with it. [`V2ipAudioFormat::STANDARD`] is the pair the
/// header documents as the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipAudioFormat {
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u8,
}

impl V2ipAudioFormat {
    /// 48kHz stereo: the rate and channel count the firmware header names as
    /// its default, which a caller has to send because firmware does not
    /// substitute it.
    pub const STANDARD: Self = Self {
        sample_rate: V2IP_AUDIO_DEFAULT_SAMPLE_RATE,
        channels: V2IP_AUDIO_DEFAULT_CHANNELS,
    };

    /// Encodes `v2ip_audio_format`: a `u32` rate, a channel byte and three
    /// reserved bytes, padded to the struct's 8-byte alignment.
    pub(crate) fn wire(&self) -> [u8; 8] {
        let r = self.sample_rate.to_le_bytes();
        [r[0], r[1], r[2], r[3], self.channels, 0, 0, 0]
    }
}

impl fmt::Display for V2ipAudioFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}Hz/{}ch", self.sample_rate, self.channels)
    }
}

/// A OneIP output's scaling mode, refresh rate and flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipScalingSettings {
    /// The signal type the output scales to.
    pub mode: MxrSignalType,
    /// Refresh rate in Hz.
    pub refresh: u16,
    /// The flag bits below.
    pub flags: u8,
}

/// Set when the frame carries a scaling mode and refresh rate.
pub const SCALING_FLAG_MODE_VALID: u8 = 1 << 0;

/// Set when the frame carries the scaling options.
pub const SCALING_FLAG_OPTIONS_VALID: u8 = 1 << 1;

/// Set when the frame carries the second group of scaling options.
///
/// Firmware that has those options sets this on every configuration it sends
/// about itself, so it doubles as the report that the device has them at all.
pub const SCALING_FLAG_OPTIONS2_VALID: u8 = 1 << 4;

/// Set when the output follows its source's format instead of a fixed one.
pub const SCALING_FLAG_MATCH_SOURCE: u8 = 1 << 5;

/// Set when the output declines 4:2:0 rather than scaling it.
pub const SCALING_FLAG_SKIP_420: u8 = 1 << 6;

/// Set when the output scales automatically.
pub const SCALING_FLAG_AUTO_SCALING: u8 = 1 << 7;

/// The flag bits that carry meaning.
///
/// Bits 2 and 3 have no meaning and are excluded: they are not reliably zero
/// on the wire, because firmware that does not initialise the configuration it
/// broadcasts builds this frame from an uninitialised stack local and ORs its
/// flags onto whatever was there. The same is true of every bit here on such a
/// sender, which is why each reading below says what it rests on.
pub const SCALING_FLAGS_DEFINED: u8 = SCALING_FLAG_MODE_VALID
    | SCALING_FLAG_OPTIONS_VALID
    | SCALING_FLAG_OPTIONS2_VALID
    | SCALING_FLAG_MATCH_SOURCE
    | SCALING_FLAG_SKIP_420
    | SCALING_FLAG_AUTO_SCALING;

/// Lowest refresh rate a OneIP output stage accepts, in Hz.
///
/// A receiver replaces anything outside
/// [`V2IP_SCALING_REFRESH_MIN`]..=[`V2IP_SCALING_REFRESH_MAX`] with 50 rather
/// than refusing the write, so 0 asks for 50Hz here instead of asking for
/// nothing.
pub const V2IP_SCALING_REFRESH_MIN: u16 = 24;

/// Highest refresh rate a OneIP output stage accepts, in Hz. See
/// [`V2IP_SCALING_REFRESH_MIN`].
pub const V2IP_SCALING_REFRESH_MAX: u16 = 120;

/// The output format to scale a OneIP sink to.
///
/// Built from a depth and a colour space rather than from a packed signal-type
/// word, so the word a caller sends cannot carry the unset bpp index a sink
/// reports while it has no mode configured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipOutputMode {
    /// The CTA-861 short video descriptor to output.
    pub svd: u8,
    /// Bit depth: 8, 10 or 12.
    pub depth: u8,
    /// The colour space to output.
    pub colour: V2ipColourSpace,
    /// Refresh rate in Hz, [`V2IP_SCALING_REFRESH_MIN`] to
    /// [`V2IP_SCALING_REFRESH_MAX`].
    pub refresh: u16,
}

impl V2ipOutputMode {
    /// Reports whether a sink will take this mode, or why it will not.
    ///
    /// Checked here because a sink checks it and then says nothing: every value
    /// this rejects is one the receiver decodes cleanly and drops, leaving a
    /// caller with a send that succeeded and a setting that did not move.
    ///
    /// Passing is not a guarantee. A sink also weighs the format against the
    /// EDID of the display attached to it and against what its own clock and
    /// output stage can produce, and none of that is knowable from here.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.svd == 0 {
            return Err("svd 0 is how a mode is cleared, not a mode to set");
        }
        if crate::lookup_svd(u16::from(self.svd)).is_none() {
            return Err("the svd names no known video descriptor");
        }
        if MxrSignalType::bpp_index_for_depth(self.depth).is_none() {
            return Err("a OneIP output stage takes 8, 10 or 12 bits per pixel");
        }
        if self.colour > V2ipColourSpace::YCBCR420 {
            return Err("the colour space names none of RGB, 4:4:4, 4:2:2 or 4:2:0");
        }
        if !(V2IP_SCALING_REFRESH_MIN..=V2IP_SCALING_REFRESH_MAX).contains(&self.refresh) {
            return Err("the refresh rate is outside 24..=120Hz");
        }
        Ok(())
    }

    /// The packed signal type a scaling write carries for this mode.
    ///
    /// Call [`V2ipOutputMode::validate`] first: an unvalidated depth packs as
    /// the index for "no depth", which a receiver drops.
    pub(crate) fn to_signal_type(self) -> MxrSignalType {
        MxrSignalType::from_parts(
            self.svd,
            self.colour.to_wire(),
            MxrSignalType::bpp_index_for_depth(self.depth).unwrap_or(0),
        )
    }
}

impl fmt::Display for V2ipOutputMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "svd {}, colour {}, {}bpp, {}Hz",
            self.svd,
            self.colour.to_wire(),
            self.depth,
            self.refresh
        )
    }
}

impl V2ipScalingSettings {
    /// The mode this sink is configured to scale to, `None` when it has none.
    ///
    /// The two are distinct on the wire: a sink with no mode configured leaves
    /// [`SCALING_FLAG_MODE_VALID`] clear, and never sets it over a zero mode.
    ///
    /// Trust it only where the sender reports
    /// [`crate::DeviceInfo::config_initialised`]. Firmware without that builds
    /// this block over uninitialised stack, where the valid bit itself is
    /// noise.
    pub const fn configured_mode(&self) -> Option<(MxrSignalType, u16)> {
        if self.flags & SCALING_FLAG_MODE_VALID == 0 {
            return None;
        }
        Some((self.mode, self.refresh))
    }

    /// Whether the output scales automatically, `None` when the sender did not
    /// say.
    pub const fn auto_scaling(&self) -> Option<bool> {
        if self.flags & SCALING_FLAG_OPTIONS_VALID == 0 {
            return None;
        }
        Some(self.flags & SCALING_FLAG_AUTO_SCALING != 0)
    }

    /// Whether the output follows its source's format, `None` when the device
    /// has never said.
    ///
    /// Firmware with this option announces it on every configuration it sends
    /// about itself, so a device that has reported it once is known to have
    /// it. The cached block accumulates its validity bits, so a later write
    /// carrying only the first options group does not take that back.
    ///
    /// Reported only from a sender announcing
    /// [`crate::DeviceInfo::config_initialised`], so this needs no caveat of
    /// its own: no firmware has these options without that announcement, and
    /// one that lacks it would be reporting uninitialised stack. That is the
    /// difference from [`Self::configured_mode`], which is reported from any
    /// sender because a mode can be genuine on one of those.
    pub const fn match_source(&self) -> Option<bool> {
        if self.flags & SCALING_FLAG_OPTIONS2_VALID == 0 {
            return None;
        }
        Some(self.flags & SCALING_FLAG_MATCH_SOURCE != 0)
    }

    /// Whether the output declines 4:2:0 rather than scaling it, `None` when
    /// the device has never said. Reported on the same terms as
    /// [`Self::match_source`], which shares its validity bit.
    pub const fn skip_420(&self) -> Option<bool> {
        if self.flags & SCALING_FLAG_OPTIONS2_VALID == 0 {
            return None;
        }
        Some(self.flags & SCALING_FLAG_SKIP_420 != 0)
    }

    /// Folds a received scaling config onto the cached one, field by field.
    ///
    /// A write carries the mode or the options alone, so taking the block
    /// wholesale would drop whichever half was not being written. The options
    /// branch replaces the option bit rather than adding to it, which is what
    /// lets an options-only write clear [`SCALING_FLAG_AUTO_SCALING`].
    #[must_use]
    pub fn merge(self, previous: Self) -> Self {
        let mut out = previous;
        if self.flags & SCALING_FLAG_MODE_VALID != 0 {
            out.mode = self.mode;
            out.refresh = self.refresh;
            out.flags |= SCALING_FLAG_MODE_VALID;
        }
        if self.flags & SCALING_FLAG_OPTIONS_VALID != 0 {
            out.flags &= !SCALING_FLAG_AUTO_SCALING;
            out.flags |= SCALING_FLAG_OPTIONS_VALID;
            out.flags |= self.flags & SCALING_FLAG_AUTO_SCALING;
        }
        // One validity bit covers both options in this group, so a frame
        // carrying it replaces both and a frame without it leaves both alone -
        // which is also what keeps the bit itself, and so the knowledge that
        // the device has these options, from being taken back by a later write
        // that carries only the first group.
        if self.flags & SCALING_FLAG_OPTIONS2_VALID != 0 {
            out.flags &= !(SCALING_FLAG_MATCH_SOURCE | SCALING_FLAG_SKIP_420);
            out.flags |= SCALING_FLAG_OPTIONS2_VALID;
            out.flags |= self.flags & (SCALING_FLAG_MATCH_SOURCE | SCALING_FLAG_SKIP_420);
        }
        out
    }
}

/// The per-stream DSCP marking in a OneIP device configuration.
///
/// A stream whose wire byte carries no [`V2IP_DSCP_SET`] bit reads back as
/// `None`. Firmware treats the marking as all-or-nothing: it applies one only
/// when all three streams carry a value and otherwise falls back to the
/// default, so [`V2ipDscpConfig::is_complete`] reports which case a frame is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDscpConfig {
    /// Marking for the video stream.
    pub video: Option<u8>,
    /// Marking for the audio stream.
    pub audio: Option<u8>,
    /// Marking for the ancillary-data stream.
    pub anc: Option<u8>,
}

impl V2ipDscpConfig {
    /// Reports whether all three streams carry a marking, which is what
    /// firmware requires before it applies one.
    pub const fn is_complete(&self) -> bool {
        self.video.is_some() && self.audio.is_some() && self.anc.is_some()
    }
}

impl fmt::Display for V2ipDscpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.video, self.audio, self.anc) {
            (Some(v), Some(a), Some(n)) => write!(f, "video:{v} audio:{a} anc:{n}"),
            _ => f.write_str("no marking"),
        }
    }
}

/// Decodes one `dscp` byte, or `None` when the byte carries no marking.
pub(crate) fn parse_dscp(raw: u8) -> Option<u8> {
    (raw & V2IP_DSCP_SET != 0).then_some(raw & V2IP_DSCP_MAX)
}

/// The local encoder/decoder configuration of a OneIP device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceV2ipDetails {
    /// The video stream this device sources.
    pub video: V2ipStreamSource,
    /// The audio stream this device sources.
    pub audio: V2ipStreamSource,
    /// The ancillary-data stream this device sources.
    pub anc: V2ipStreamSource,
    /// The audio-return stream this device sources.
    pub arc: V2ipStreamSource,

    /// Encoder rate in units of 10Mb/s, or `None` when the sender offered no
    /// rate.
    ///
    /// A rate-only write carries the rate on its own; every other controller
    /// write puts a value outside the valid range here, which firmware drops as
    /// invalid so that address-only and scaling writes leave the peer's rate
    /// alone.
    pub tx_rate: Option<u8>,

    /// Per-stream DSCP marking.
    pub dscp: V2ipDscpConfig,
    /// Scaling mode, refresh rate and flags.
    pub scaling: V2ipScalingSettings,
}

impl DeviceV2ipDetails {
    /// Reports whether the source block carries usable addresses.
    ///
    /// Firmware requires video and anc; audio is optional and is carried with
    /// them.
    pub const fn source_is_valid(&self) -> bool {
        self.video.is_valid() && self.anc.is_valid()
    }

    /// Folds a received device configuration onto the cached one.
    ///
    /// Every field is optional behind its own validity marker: the payload is
    /// zeroed before a sender fills in the one field it is writing, so a
    /// controller writing a TX rate sends zeroed addresses and a controller
    /// writing addresses sends an out-of-range rate. Firmware applies each
    /// field only behind its own test, so replacing the whole cached config on
    /// every frame would make the peer read back with its addresses, rate or
    /// marking gone.
    #[must_use]
    pub fn merge(mut self, previous: Option<Self>) -> Self {
        let Some(previous) = previous else {
            return self;
        };
        if !self.source_is_valid() {
            self.video = previous.video;
            self.audio = previous.audio;
            self.anc = previous.anc;
        }
        if !self.arc.is_valid() {
            self.arc = previous.arc;
        }
        if self.tx_rate.is_none() {
            self.tx_rate = previous.tx_rate;
        }
        // A unit keeps the markings only when all three carry their set bit.
        if !self.dscp.is_complete() {
            self.dscp = previous.dscp;
        }
        self.scaling = self.scaling.merge(previous.scaling);
        self
    }
}

/// The sink-side route a OneIP device is subscribed to, as the mesh believes it.
///
/// A route request addressed to the device sets this the moment it is seen,
/// which is what every device on the mesh does with one. So a request the
/// device refused, or that reached it while it was offline, reads back here as
/// though it had taken effect. Only the device's own configuration report
/// confirms a route, and it sends that on its own schedule rather than in reply.
///
/// **Addresses that read as unset mean "no route, or the sink could not work
/// one out" - never "definitely not subscribed".** This block is the one part
/// of a device configuration with no validity marker of its own, so a sender
/// with nothing to say sends zeros and every receiver stores them. A sender
/// leaves it empty when its own stream configuration does not resolve, and that
/// covers more than having no route: a selected source whose record has not
/// arrived yet, which is the state after a restart at either end, missing audio
/// bay configuration, or any of the three streams failing its validity check.
/// The audio format has a second gate of its own, so it can be absent while the
/// addresses are not.
///
/// This is worth expecting rather than guarding against. Any scaling change
/// makes the device rebuild and rebroadcast this block - so the empty reading
/// arrives most often during exactly the no-signal troubleshooting that
/// prompted the change. A device's periodic report puts a real route back
/// within a minute of it having one.
///
/// An empty reading is applied rather than ignored on purpose. A sink that has
/// genuinely dropped its route sends the same zeros, and so does every report
/// after it, so refusing them would cache a route that nothing later could ever
/// clear.
///
/// A configuration frame sets this only when the device sent it about itself.
/// A controller writing another device's configuration sends the block zeroed
/// because it has nothing to say about that sink, so its frame is ignored here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceV2ipSink {
    /// The streams the sink subscribes to.
    pub addresses: V2ipStreamSources,
    /// The resolved audio format, when the sender reported one.
    pub audio_fmt: Option<V2ipAudioFormat>,
}

/// The highest PTP domain a OneIP device runs in.
pub const V2IP_PTP_DOMAIN_MAX: u8 = 127;

/// Minutes in a day: every time in a [`V2ipPowerSaveSchedule`] is below this.
pub const V2IP_MINUTES_PER_DAY: u16 = 24 * 60;

/// A OneIP device's daily power save windows, Monday first, in the device's
/// time zone.
///
/// Day `d` powers down at `start[d]` and up again at `end[d]`, both in minutes
/// after midnight. A window belongs to the day it starts on and runs past
/// midnight into the next when it ends before it starts; one that ends where it
/// starts means no window that day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipPowerSaveSchedule {
    /// When each day's window starts.
    pub start: [u16; 7],
    /// When each day's window ends.
    pub end: [u16; 7],
}

impl V2ipPowerSaveSchedule {
    /// The window of day `day`, Monday being 0, or `None` for a day without
    /// one or past Sunday.
    pub fn window(&self, day: usize) -> Option<(u16, u16)> {
        let (start, end) = (*self.start.get(day)?, *self.end.get(day)?);
        (start != end).then_some((start, end))
    }

    /// Whether every time is a time of day.
    pub fn is_valid(&self) -> bool {
        self.start
            .iter()
            .chain(&self.end)
            .all(|m| *m < V2IP_MINUTES_PER_DAY)
    }
}

/// The device settings of a OneIP unit, as it reports them and as its
/// controller changes them.
///
/// Each setting is carried only behind its bit in [`valid`](Self::valid), so a
/// frame changes one setting without restating the others, and a device
/// reports only the settings it has. Read a setting through the accessors,
/// which answer `None` for one the device has not reported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDeviceSettings {
    /// The settings reported so far.
    pub valid: V2ipDeviceSetting,
    /// The values of the on/off settings among [`valid`](Self::valid).
    pub flags: V2ipDeviceSetting,
    /// The infrared profiles stored on the device, bit n for profile n.
    pub ir_profiles: u32,
    /// The infrared profile of the global infrared port.
    pub ir_profile: i8,
    /// The infrared profile of the output's infrared port, or
    /// [`V2IP_IR_PROFILE_NOT_SET`] when it follows the global one.
    pub ir_profile_sink: i8,
    /// The minutes the device stays idle before it powers down by itself, 0
    /// for never.
    pub auto_power_save: u16,
    /// The daily windows in which the device powers down.
    pub power_save: V2ipPowerSaveSchedule,
    /// The PTP mode the device runs.
    pub ptp_mode: V2ipPtpMode,
    /// The PTP domain the device runs in, up to [`V2IP_PTP_DOMAIN_MAX`].
    pub ptp_domain: u8,
    /// The priority1 the device announces as a PTP grandmaster, lower winning.
    pub ptp_priority1: u8,
    /// The level the device powers down to in power save. While
    /// [`POWER_SAVE_DISABLED`](V2ipDeviceSetting::POWER_SAVE_DISABLED) is on,
    /// the level a power save request powers it down to.
    pub power_save_level: V2ipPowerSaveLevel,
    /// The device's PTP message settings.
    pub ptp_messages: V2ipPtpMessages,
}

/// How a OneIP output mixes 5.1 and 7.1 PCM down to stereo, and whether it
/// does now.
///
/// A device reports it once its video processor has answered for it, so
/// never one whose output cannot mix down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDownmix {
    /// When the output mixes down.
    pub mode: V2ipDownmixMode,
    /// How loud the mix is.
    pub level: V2ipDownmixLevel,
    /// The percent the LFE channel is mixed in at, at most
    /// [`V2IP_DOWNMIX_LFE_MAX`]; 0 leaves it out.
    pub lfe: u8,
    /// Whether the stream is mixed down now. Only the device reports it: it
    /// is `None` from this client's own write until the device's next report,
    /// and a write ignores it.
    pub status: Option<V2ipDownmixStatus>,
}

/// Whether a OneIP output mixes its stream down now, as the device reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDownmixStatus {
    /// Why the stream is or is not mixed down, as the device's own code.
    pub state: u8,
    /// The stream's channels while it is mixed down, else 0.
    pub channels: u8,
}

/// The largest percent a OneIP output mixes its LFE channel in at.
pub const V2IP_DOWNMIX_LFE_MAX: u8 = 100;

impl V2ipDownmix {
    /// Whether the settings a write carries are in range.
    pub(crate) fn is_valid(&self) -> bool {
        self.mode <= V2ipDownmixMode::ALWAYS
            && self.level <= V2ipDownmixLevel::UNSCALED
            && self.lfe <= V2IP_DOWNMIX_LFE_MAX
    }

    /// The settings of `write` applied to this report, which keeps what only
    /// the device reports.
    #[must_use]
    pub(crate) fn written(self, write: Self) -> Self {
        Self {
            mode: write.mode,
            level: write.level,
            lfe: write.lfe,
            ..self
        }
    }
}

/// How a OneIP device paces its PTP messages, its SAP timings, its streams'
/// TTL and its output's rotation, which a frame carries in the same block. Each value is behind its own bit of
/// [`V2ipDeviceSettings::valid`], one of
/// [`SETTINGS_BLOCK`](V2ipDeviceSetting::SETTINGS_BLOCK).
///
/// Intervals are base-2 logarithms of seconds, so -3 is 125 ms and 1 is 2 s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipPtpMessages {
    /// Between announce messages, behind
    /// [`PTP_ANNOUNCE`](V2ipDeviceSetting::PTP_ANNOUNCE).
    pub log_announce_interval: i8,
    /// Between sync messages, behind [`PTP_SYNC`](V2ipDeviceSetting::PTP_SYNC).
    pub log_sync_interval: i8,
    /// Between delay requests, behind
    /// [`PTP_DELAY_REQ`](V2ipDeviceSetting::PTP_DELAY_REQ).
    pub log_delay_req_interval: i8,
    /// The announce intervals before a silent master is dropped, behind
    /// [`PTP_ANNOUNCE_TIMEOUT`](V2ipDeviceSetting::PTP_ANNOUNCE_TIMEOUT).
    pub announce_timeout: u8,
    /// The DSCP of the messages, at most [`V2IP_DSCP_MAX`], behind
    /// [`PTP_DSCP`](V2ipDeviceSetting::PTP_DSCP).
    pub dscp: u8,
    /// The minutes after which a SAP announcement the device heard is
    /// forgotten, behind [`SAP_EXPIRE`](V2ipDeviceSetting::SAP_EXPIRE).
    pub sap_expire_min: u8,
    /// The seconds between the device's SAP announcements, behind
    /// [`SAP_INTERVAL`](V2ipDeviceSetting::SAP_INTERVAL).
    pub sap_interval_s: u16,
    /// The TTL of the device's streams, 1 to 255, behind
    /// [`STREAM_TTL`](V2ipDeviceSetting::STREAM_TTL). A device whose video
    /// processor cannot change it keeps the setting and sends
    /// [`V2IP_STREAM_TTL_DEFAULT`].
    pub stream_ttl: u8,
    /// The degrees the device's HDMI output is turned by, clockwise, at most
    /// [`V2IP_SINK_ROTATION_MAX`], behind
    /// [`SINK_ROTATION`](V2ipDeviceSetting::SINK_ROTATION).
    pub sink_rotation: u16,
    /// The step the output turns by: the device takes only an angle that is
    /// a multiple of it, and 0 alone when it is 0. Only the device reports
    /// it, behind the same bit.
    pub sink_rotation_step: u16,
}

/// The TTL a OneIP device's streams carry until it is set.
pub const V2IP_STREAM_TTL_DEFAULT: u8 = 64;

/// The largest angle a OneIP device's HDMI output is turned by, in degrees.
pub const V2IP_SINK_ROTATION_MAX: u16 = 359;

impl V2ipPtpMessages {
    /// The values behind the bits of `which` copied from `from`, the rest
    /// kept.
    #[must_use]
    pub(crate) fn merge(self, from: Self, which: V2ipDeviceSetting) -> Self {
        let mut out = self;
        if which.has(V2ipDeviceSetting::PTP_ANNOUNCE) {
            out.log_announce_interval = from.log_announce_interval;
        }
        if which.has(V2ipDeviceSetting::PTP_SYNC) {
            out.log_sync_interval = from.log_sync_interval;
        }
        if which.has(V2ipDeviceSetting::PTP_DELAY_REQ) {
            out.log_delay_req_interval = from.log_delay_req_interval;
        }
        if which.has(V2ipDeviceSetting::PTP_ANNOUNCE_TIMEOUT) {
            out.announce_timeout = from.announce_timeout;
        }
        if which.has(V2ipDeviceSetting::PTP_DSCP) {
            out.dscp = from.dscp;
        }
        if which.has(V2ipDeviceSetting::SAP_EXPIRE) {
            out.sap_expire_min = from.sap_expire_min;
        }
        if which.has(V2ipDeviceSetting::SAP_INTERVAL) {
            out.sap_interval_s = from.sap_interval_s;
        }
        if which.has(V2ipDeviceSetting::STREAM_TTL) {
            out.stream_ttl = from.stream_ttl;
        }
        if which.has(V2ipDeviceSetting::SINK_ROTATION) {
            out.sink_rotation = from.sink_rotation;
            out.sink_rotation_step = from.sink_rotation_step;
        }
        out
    }

    /// Whether a device reporting this step takes `degrees` as its output's
    /// rotation.
    pub(crate) const fn takes_sink_rotation(&self, degrees: u16) -> bool {
        degrees == 0
            || (degrees <= V2IP_SINK_ROTATION_MAX
                && self.sink_rotation_step != 0
                && degrees % self.sink_rotation_step == 0)
    }
}

impl V2ipDeviceSettings {
    /// Whether an on/off setting is on, `None` while the device has not
    /// reported it.
    pub const fn get(&self, setting: V2ipDeviceSetting) -> Option<bool> {
        if !self.valid.has(setting) {
            return None;
        }
        Some(self.flags.has(setting))
    }

    /// The global infrared port's profile, `None` while it is not reported.
    pub const fn ir_profile(&self) -> Option<i8> {
        if !self.valid.has(V2ipDeviceSetting::IR_PROFILE) {
            return None;
        }
        Some(self.ir_profile)
    }

    /// The output infrared port's profile, `None` while it is not reported.
    /// [`V2IP_IR_PROFILE_NOT_SET`] means the port follows the global one.
    pub const fn ir_profile_sink(&self) -> Option<i8> {
        if !self.valid.has(V2ipDeviceSetting::IR_PROFILE_SINK) {
            return None;
        }
        Some(self.ir_profile_sink)
    }

    /// The infrared profiles stored on the device, bit n for profile n, `None`
    /// while it is not reported.
    pub const fn stored_ir_profiles(&self) -> Option<u32> {
        if !self.valid.has(V2ipDeviceSetting::IR_PROFILES) {
            return None;
        }
        Some(self.ir_profiles)
    }

    /// The idle minutes before the device powers down by itself, 0 for never,
    /// `None` while it is not reported.
    pub const fn auto_power_save(&self) -> Option<u16> {
        if !self.valid.has(V2ipDeviceSetting::AUTO_POWER_SAVE) {
            return None;
        }
        Some(self.auto_power_save)
    }

    /// The daily power save windows, `None` while they are not reported.
    pub const fn power_save_schedule(&self) -> Option<V2ipPowerSaveSchedule> {
        if !self.valid.has(V2ipDeviceSetting::POWER_SAVE_SCHEDULE) {
            return None;
        }
        Some(self.power_save)
    }

    /// The PTP mode, `None` while it is not reported.
    pub const fn ptp_mode(&self) -> Option<V2ipPtpMode> {
        if !self.valid.has(V2ipDeviceSetting::PTP_MODE) {
            return None;
        }
        Some(self.ptp_mode)
    }

    /// The PTP domain, `None` while it is not reported.
    pub const fn ptp_domain(&self) -> Option<u8> {
        if !self.valid.has(V2ipDeviceSetting::PTP_DOMAIN) {
            return None;
        }
        Some(self.ptp_domain)
    }

    /// The PTP priority1, `None` while it is not reported.
    pub const fn ptp_priority1(&self) -> Option<u8> {
        if !self.valid.has(V2ipDeviceSetting::PTP_PRIORITY1) {
            return None;
        }
        Some(self.ptp_priority1)
    }

    /// The level the device powers down to in power save, which it picks
    /// itself, `None` while it is not reported.
    pub const fn power_save_level(&self) -> Option<V2ipPowerSaveLevel> {
        if !self.valid.has(V2ipDeviceSetting::POWER_SAVE_LEVEL) {
            return None;
        }
        Some(self.power_save_level)
    }

    /// The PTP message and SAP settings the device has reported, `None` while
    /// it has reported none of them; each value is meaningful only behind its
    /// own bit of [`valid`](Self::valid).
    pub fn ptp_messages(&self) -> Option<V2ipPtpMessages> {
        (!(self.valid & V2ipDeviceSetting::SETTINGS_BLOCK).is_empty()).then_some(self.ptp_messages)
    }

    /// Folds a received settings block onto the cached one.
    ///
    /// Each bit in the frame's [`valid`](Self::valid) replaces its own setting
    /// and leaves the others alone, so a write about one setting does not
    /// clear what was known about the rest.
    #[must_use]
    pub(crate) fn merge(self, previous: Self) -> Self {
        let valid = self.valid;
        let mut out = previous;
        out.valid |= valid;
        out.flags = previous.flags.without(valid) | (self.flags & valid);
        if valid.has(V2ipDeviceSetting::IR_PROFILE) {
            out.ir_profile = self.ir_profile;
        }
        if valid.has(V2ipDeviceSetting::IR_PROFILE_SINK) {
            out.ir_profile_sink = self.ir_profile_sink;
        }
        if valid.has(V2ipDeviceSetting::IR_PROFILES) {
            out.ir_profiles = self.ir_profiles;
        }
        if valid.has(V2ipDeviceSetting::AUTO_POWER_SAVE) {
            out.auto_power_save = self.auto_power_save;
        }
        if valid.has(V2ipDeviceSetting::POWER_SAVE_SCHEDULE) {
            out.power_save = self.power_save;
        }
        if valid.has(V2ipDeviceSetting::PTP_MODE) {
            out.ptp_mode = self.ptp_mode;
        }
        if valid.has(V2ipDeviceSetting::PTP_DOMAIN) {
            out.ptp_domain = self.ptp_domain;
        }
        if valid.has(V2ipDeviceSetting::PTP_PRIORITY1) {
            out.ptp_priority1 = self.ptp_priority1;
        }
        if valid.has(V2ipDeviceSetting::POWER_SAVE_LEVEL) {
            out.power_save_level = self.power_save_level;
        }
        out.ptp_messages = previous.ptp_messages.merge(self.ptp_messages, valid);
        out
    }

    /// This block limited to what a device takes from a write about it.
    ///
    /// A device applies a setting only if it has it, a profile only within
    /// its range, a rotation only by its own step, and never what only it can
    /// report about itself. It picks its power save level itself, and takes
    /// a level it is written, without
    /// [`POWER_SAVE_DISABLED`](V2ipDeviceSetting::POWER_SAVE_DISABLED), as
    /// switching power save on.
    #[must_use]
    pub(crate) fn as_applied_to(self, reported: &Self) -> Self {
        let mut valid = (self.valid & reported.valid).without(V2ipDeviceSetting::REPORTED_ONLY);
        if !(0..V2IP_IR_PROFILE_MAX).contains(&self.ir_profile) {
            valid = valid.without(V2ipDeviceSetting::IR_PROFILE);
        }
        if !(V2IP_IR_PROFILE_NOT_SET..V2IP_IR_PROFILE_MAX).contains(&self.ir_profile_sink) {
            valid = valid.without(V2ipDeviceSetting::IR_PROFILE_SINK);
        }
        if self.ptp_mode > V2ipPtpMode::AUTO {
            valid = valid.without(V2ipDeviceSetting::PTP_MODE);
        }
        if self.ptp_domain > V2IP_PTP_DOMAIN_MAX {
            valid = valid.without(V2ipDeviceSetting::PTP_DOMAIN);
        }
        if self.ptp_messages.dscp > V2IP_DSCP_MAX {
            valid = valid.without(V2ipDeviceSetting::PTP_DSCP);
        }
        if self.ptp_messages.stream_ttl == 0 {
            valid = valid.without(V2ipDeviceSetting::STREAM_TTL);
        }
        if !reported
            .ptp_messages
            .takes_sink_rotation(self.ptp_messages.sink_rotation)
        {
            valid = valid.without(V2ipDeviceSetting::SINK_ROTATION);
        }
        let mut flags = self.flags;
        if valid.has(V2ipDeviceSetting::POWER_SAVE_LEVEL) {
            valid = valid.without(V2ipDeviceSetting::POWER_SAVE_LEVEL);
            if !valid.has(V2ipDeviceSetting::POWER_SAVE_DISABLED)
                && reported.valid.has(V2ipDeviceSetting::POWER_SAVE_DISABLED)
            {
                valid |= V2ipDeviceSetting::POWER_SAVE_DISABLED;
                flags = flags.without(V2ipDeviceSetting::POWER_SAVE_DISABLED);
            }
        }
        let ptp_messages = V2ipPtpMessages {
            sink_rotation_step: reported.ptp_messages.sink_rotation_step,
            ..self.ptp_messages
        };
        Self {
            valid,
            flags,
            ptp_messages,
            ..self
        }
    }
}

/// The longest session description a OneIP output takes, in bytes.
pub const V2IP_SDP_MAX: usize = 2048;

/// The most sources one OneIP output's filter can name: what one frame holds
/// behind the output itself. A unit takes the filter only whole, in one
/// frame.
pub const V2IP_SOURCE_FILTER_MAX: usize = 89;

/// What a OneIP output plays from a session description, as it last reported
/// it. The stream's fields are zero while it plays none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct V2ipSinkSdp {
    /// The report's flags.
    pub flags: V2ipSdpFlag,
    /// What the output shows while it plays audio alone, as the wire value.
    pub screen: u8,
    /// The sample encoding.
    pub encoding: V2ipSdpEncoding,
    /// The channel count.
    pub channels: u8,
    /// The RTP payload type.
    pub payload_type: u8,
    /// Where the media clock comes from.
    pub media_clock: V2ipSdpMediaClock,
    /// The reference clock.
    pub ref_clock: V2ipSdpRefClock,
    /// What the video processor times the stream by, when `flags` has
    /// [`CLOCK`](V2ipSdpFlag::CLOCK).
    pub clock_mode: V2ipSdpClockMode,
    /// How far the video processor has got with the timing, when `flags` has
    /// [`CLOCK`](V2ipSdpFlag::CLOCK).
    pub clock_state: V2ipSdpClockState,
    /// The destination UDP port.
    pub port: u16,
    /// The sample rate, in Hz.
    pub rate_hz: u32,
    /// The media clock offset.
    pub media_clock_offset: u32,
    /// The multicast group.
    pub group: Ipv4Addr,
    /// The session name (`s=`).
    pub name: String,
    /// The channel grouping it plays, empty without one.
    pub layout: String,
}

impl V2ipSinkSdp {
    /// Whether the output plays a stream from a description.
    pub const fn is_active(&self) -> bool {
        self.flags.has(V2ipSdpFlag::ACTIVE)
    }
}

/// How one of a OneIP source unit's streams is encrypted, as the unit reports
/// it: the values of the stream's `a=privacy` and `a=extmap` session
/// description attributes.
///
/// A receiver needs these to decrypt the stream. The key itself never
/// travels: every unit of a mesh holds the same one. With the `auth`
/// feature, `Remote::auth_preview_cipher` decrypts a unit's live preview
/// under the mesh key this client holds, and `Remote::auth_stream_key` gives
/// the key of any other stream; nothing but the preview is decrypted here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V2ipPrivacyStream {
    /// The stream's destination address.
    pub group: Ipv4Addr,
    /// The stream's UDP port.
    pub port: u16,
    /// Steps whenever the parameters change.
    pub version: u8,
    /// Whether the stream is encrypted. Without it the stream goes out in the
    /// clear, and the fields below mean nothing.
    pub on: bool,
    /// The RTP header extension id of the full IV counter.
    pub full_id: u8,
    /// The RTP header extension id of the short IV counter.
    pub short_id: u8,
    /// The initialisation vector.
    pub iv: [u8; 8],
    /// The key generator.
    pub key_generator: [u8; 16],
    /// Names the mesh's key. A receiver holding another drops the stream.
    pub key_id: [u8; 8],
    /// The key version.
    pub key_version: u32,
}

/// How a OneIP source unit's streams are encrypted, as it last reported it.
///
/// A unit reports this whenever it changes, at least once a minute, and when
/// asked. A unit that is in no mesh sends in the clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V2ipPrivacy {
    /// The video stream.
    pub video: V2ipPrivacyStream,
    /// The audio stream.
    pub audio: V2ipPrivacyStream,
    /// The ancillary data stream.
    pub anc: V2ipPrivacyStream,
}

/// A OneIP device's PTP state, as it reports it about itself.
///
/// Only the device can read its own video processor, so this is never written
/// to a device, and a controller's frame about one carries none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipPtpState {
    /// The block's flags.
    pub flags: V2ipPtpFlag,
    /// The mode the video processor runs.
    pub mode: V2ipPtpMode,
    /// The domain the video processor runs in.
    pub domain: u8,
    /// The IEEE 1588 portState.
    pub port_state: u8,
    /// How far the clock has locked.
    pub lock: V2ipPtpLock,
    /// The device's own clock identity.
    pub clock_identity: [u8; 8],
    /// The clock identity of the grandmaster the device runs on, all zero
    /// while it runs on none.
    pub grandmaster_identity: [u8; 8],
}

impl V2ipPtpState {
    /// Whether the device locked to a master since its PTP started, so its
    /// mesh holds a time.
    pub const fn followed(&self) -> bool {
        self.flags.has(V2ipPtpFlag::FOLLOWED)
    }

    /// The grandmaster the device runs on, `None` while it runs on none.
    pub fn grandmaster(&self) -> Option<[u8; 8]> {
        (self.grandmaster_identity != [0; 8]).then_some(self.grandmaster_identity)
    }
}

/// The external network ports a [`V2ipVlan`] covers, in the order of
/// [`V2ipVlan::port`]: the SFP port, the UTP port with PoE, then the UTP port.
pub const V2IP_VLAN_PORTS: usize = 3;

/// The index of the SFP port in [`V2ipVlan::port`].
pub const V2IP_VLAN_PORT_SFP: usize = 0;

/// The highest VLAN id: 0 means untagged, and 4095 is reserved by IEEE 802.1Q.
pub const V2IP_VLAN_ID_MAX: u16 = 4094;

/// VLAN tagging on a OneIP device's uplink.
///
/// Only the device knows what it runs, so this is what it reported about
/// itself. A change written to it is applied at once and stays
/// [`PENDING`](V2ipVlanFlag::PENDING) until the mesh controller confirms it,
/// which proves the device still reaches the mesh and the mesh still reaches
/// it; unconfirmed, the device reverts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipVlan {
    /// The block's flags.
    pub flags: V2ipVlanFlag,
    /// The VLAN id of the device's own traffic, 0 for untagged.
    pub device: u16,
    /// The VLAN id each downlink port carries, 0 to share the device's
    /// untagged traffic, indexed as [`V2IP_VLAN_PORTS`] orders them.
    pub port: [u16; V2IP_VLAN_PORTS],
    /// The port pinned as the uplink as 1 + its index, 0 to detect it.
    pub uplink: u8,
    /// Reported by the device: the port in use as the uplink, as 1 + its
    /// index.
    pub active_uplink: u8,
    /// Reported by the device: the seconds before a pending configuration is
    /// reverted.
    pub revert_s: u8,
}

impl V2ipVlan {
    /// Whether untagged frames arriving on the uplink are dropped.
    pub const fn trunk(&self) -> bool {
        self.flags.has(V2ipVlanFlag::TRUNK)
    }

    /// Whether the device reverts this configuration unless the mesh
    /// controller confirms it.
    pub const fn is_pending(&self) -> bool {
        self.flags.has(V2ipVlanFlag::PENDING)
    }

    /// Whether the device has an SFP port.
    pub const fn has_sfp(&self) -> bool {
        self.flags.has(V2ipVlanFlag::HAS_SFP)
    }

    /// The index of the port pinned as the uplink, `None` when the device
    /// detects it.
    pub const fn pinned_uplink(&self) -> Option<usize> {
        port_index(self.uplink)
    }

    /// The index of the port the device uses as its uplink, `None` for a
    /// value that names no port.
    pub const fn active_uplink(&self) -> Option<usize> {
        port_index(self.active_uplink)
    }

    /// Whether every VLAN id is at most [`V2IP_VLAN_ID_MAX`] and the uplink is
    /// detected or names a port.
    pub fn is_valid(&self) -> bool {
        let ids_ok = core::iter::once(&self.device)
            .chain(&self.port)
            .all(|id| *id <= V2IP_VLAN_ID_MAX);
        ids_ok && (self.uplink == 0 || self.pinned_uplink().is_some())
    }
}

/// A port index from its 1-based wire form.
const fn port_index(wire: u8) -> Option<usize> {
    match wire {
        1..=3 => Some(wire as usize - 1),
        _ => None,
    }
}

/// The lowest test tone frequency, in Hz.
pub const V2IP_TONE_FREQ_MIN: u16 = 20;
/// The highest test tone frequency, in Hz.
pub const V2IP_TONE_FREQ_MAX: u16 = 20_000;
/// The quietest test tone level, in dBFS; the loudest is 0.
pub const V2IP_TONE_LEVEL_MIN: i8 = -60;
/// The most channels a test tone plays on.
pub const V2IP_TONE_CHANNELS_MAX: u8 = 8;
/// The sample rates a test tone plays at, in Hz.
pub const V2IP_TONE_RATES: [u32; 3] = [44_100, 48_000, 96_000];
/// The largest lip-sync beep offset, in sample periods.
pub const V2IP_SYNC_OFFSET_MAX: u32 = 0x00FF_FFFF;
/// The shortest lip-sync beep, in milliseconds.
pub const V2IP_SYNC_BEEP_MS_MIN: u16 = 1;
/// The longest lip-sync beep, in milliseconds.
pub const V2IP_SYNC_BEEP_MS_MAX: u16 = 10_000;

/// A OneIP sink's test tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipTestTone {
    /// What plays.
    pub mode: V2ipToneMode,
    /// The frequency, in Hz.
    pub freq: u16,
    /// The level, in dBFS.
    pub level: i8,
    /// The channels it plays on.
    pub channels: u8,
    /// The sample rate, in Hz.
    pub rate: u32,
}

impl V2ipTestTone {
    /// Whether a sink plays this tone: a mode it names, and every value in
    /// range. A line-up tone needs two channels or more.
    pub fn is_valid(&self) -> bool {
        let min_channels = if self.mode == V2ipToneMode::LINEUP {
            2
        } else {
            1
        };
        self.mode.to_wire() <= V2ipToneMode::BEEP.to_wire()
            && (V2IP_TONE_FREQ_MIN..=V2IP_TONE_FREQ_MAX).contains(&self.freq)
            && (V2IP_TONE_LEVEL_MIN..=0).contains(&self.level)
            && (min_channels..=V2IP_TONE_CHANNELS_MAX).contains(&self.channels)
            && V2IP_TONE_RATES.contains(&self.rate)
    }
}

/// A OneIP sink's lip-sync flash: a pattern frame is marked every `period`,
/// the frame `lead` after a mark flashes white, and a
/// [`BEEP`](V2ipToneMode::BEEP) tone starts `offset` sample periods after it.
///
/// The offset is a calibration: nothing measures the sink's own delay between
/// a picture and a sample reaching the HDMI link, and a display adds its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipTestSync {
    /// Every this many pattern frames is marked, 0 for none.
    pub period: u16,
    /// The frame this many after a mark flashes.
    pub lead: u16,
    /// The sample periods between a mark and the beep.
    pub offset: u32,
    /// How long the beep lasts, in milliseconds.
    pub beep_ms: u16,
}

impl V2ipTestSync {
    /// Whether a sink takes these settings: the lead is below the period, or
    /// 0 without one, and the offset and beep are in range.
    pub fn is_valid(&self) -> bool {
        let lead_ok = if self.period == 0 {
            self.lead == 0
        } else {
            self.lead < self.period
        };
        lead_ok
            && self.offset <= V2IP_SYNC_OFFSET_MAX
            && (V2IP_SYNC_BEEP_MS_MIN..=V2IP_SYNC_BEEP_MS_MAX).contains(&self.beep_ms)
    }
}

/// The test card a OneIP sink draws on its output, as it last reported it.
///
/// A sink reports it only when asked, with
/// [`Remote::request_v2ip_testcard`](crate::Remote::request_v2ip_testcard) or
/// in answer to a change. The counters run free and wrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipTestcard {
    /// What the sink reports about its test card.
    pub flags: V2ipTestcardFlag,
    /// The pattern.
    pub pattern: V2ipTestPattern,
    /// The colour of a [`FLAT`](V2ipTestPattern::FLAT) pattern, `0xRRGGBB`.
    pub colour: u32,
    /// The tone.
    pub tone: V2ipTestTone,
    /// The lip-sync flash.
    pub sync: V2ipTestSync,
    /// Pattern frames sent.
    pub frames: u32,
    /// Sample periods since the tone started.
    pub periods: u32,
    /// Lip-sync marks the tone has seen.
    pub marks: u32,
}

impl V2ipTestcard {
    /// Whether the sink can draw the test card.
    pub const fn supported(&self) -> bool {
        self.flags.has(V2ipTestcardFlag::SUPPORTED)
    }
}

/// Transmitter stream statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipTxStats {
    /// Video packets sent.
    pub video: u32,
    /// Audio packets sent.
    pub audio: u32,
    /// Ancillary-data packets sent.
    pub anc: u32,
    /// Times the stream went down.
    pub stream_down: u32,
    /// Transmit overflows.
    pub overflow: u32,
}

/// The health state of a OneIP decoder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V2ipDecoderState(u8);

impl V2ipDecoderState {
    /// The sink has not reported a state.
    pub const UNKNOWN: Self = Self(0);
    /// Decoding normally.
    pub const HEALTHY: Self = Self(1);
    /// Failed to decode.
    pub const BAD: Self = Self(2);
    /// Still coming up, which any sink subscribed to during a route change
    /// reports.
    pub const STARTING: Self = Self(3);

    /// Wraps a raw wire value, including one this library has no name for.
    pub const fn from_wire(value: u8) -> Self {
        Self(value)
    }

    /// Returns the raw wire value.
    pub const fn to_wire(self) -> u8 {
        self.0
    }

    /// Reports whether the decoder has reached a verdict.
    ///
    /// Only healthy and bad are verdicts. Testing for failure as "not healthy"
    /// reads a receiver that is merely coming up as one that failed to decode,
    /// which is what a sink reports for a moment after every route change.
    pub const fn is_settled(self) -> bool {
        matches!(self, Self::HEALTHY | Self::BAD)
    }
}

impl fmt::Display for V2ipDecoderState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UNKNOWN => f.write_str("Unknown"),
            Self::HEALTHY => f.write_str("Healthy"),
            Self::BAD => f.write_str("Bad"),
            Self::STARTING => f.write_str("Starting"),
            Self(v) => write!(f, "state {v}"),
        }
    }
}

/// Receiver stream statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipRxStats {
    /// Video packets received.
    pub video_total: u32,
    /// Video packets dropped.
    pub video_dropped: u32,
    /// Video sequence errors.
    pub video_seq_errors: u32,
    /// Watchdog timeouts.
    pub wdt_timeout: u32,
    /// Audio packets received.
    pub audio_total: u32,
    /// Audio packets dropped.
    pub audio_dropped: u32,
    /// Audio sequence errors.
    pub audio_seq_errors: u32,
    /// Ancillary-data packets received.
    pub anc_total: u32,
    /// Ancillary-data packets dropped.
    pub anc_dropped: u32,
    /// Ancillary-data sequence errors.
    pub anc_seq_errors: u32,
    /// The decoder's health state.
    pub decoder_state: V2ipDecoderState,
}

/// Why a decoder reports the state it does.
///
/// The primary cause only. Several causes can be true at once, and which of
/// them lands here is a fixed priority order in the firmware that the numbering
/// does not express: these values are identities, not ranks, and comparing or
/// ordering them says nothing. Ask [`V2ipDecoderReport::has_cause`] whether a
/// particular cause applies - a test against this field answers "is this the
/// one that won" instead, which is a different question.
///
/// Firmware adds causes, so the wire value is carried as it arrived: folding an
/// unrecognised one onto a named cause would report a fault this library
/// invented. Appending one cannot reorder the existing priorities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V2ipDecoderReason(u8);

impl V2ipDecoderReason {
    /// Decoding normally.
    pub const OK: Self = Self(0);
    /// No packets are arriving.
    pub const NO_PACKETS: Self = Self(1);
    /// Packets are arriving, degraded.
    pub const PACKETS_DEGRADED: Self = Self(2);
    /// No format could be recovered from the codestream.
    pub const NO_FORMAT: Self = Self(3);
    /// The recovered format is not the one the sink is configured for.
    pub const FORMAT_MISMATCH: Self = Self(4);
    /// The configured output format was refused.
    pub const FORMAT_REJECTED: Self = Self(5);
    /// The converter watchdog is holding the stream back.
    pub const DECODER_BLOCKED: Self = Self(6);
    /// A source switch is in progress: a step in an operation someone asked
    /// for, rather than a fault.
    pub const SWITCH_PENDING: Self = Self(7);
    /// PTP is unlocked. That costs audio alone; the picture is unaffected.
    pub const PTP_UNLOCKED: Self = Self(8);
    /// The pipeline is rebuilding after the HDMI transmitter stayed unlocked.
    ///
    /// The picture is down, and has been for five seconds before this can
    /// appear: the sender debounces the unlocked reading for that long, so
    /// this never reports a transient. Unlike [`Self::SWITCH_PENDING`] nobody
    /// asked for it.
    ///
    /// The debounce restarts each time it elapses, so this holding across
    /// reports is a restart loop rather than one event, and that is what to
    /// escalate on.
    ///
    /// It sits near the bottom of the priority order, below every input-side
    /// cause, so a rebuilding pipeline names one of those in
    /// [`V2ipDecoderReport::reason`] and carries this in
    /// [`V2ipDecoderReport::flags`] alone - always, rather than briefly.
    ///
    /// It is evaluated only while no format change is in progress. Across a
    /// switch it holds its previous value and clears on the first reading
    /// after the change settles, which [`V2ipDecoderReport::updates`] cannot
    /// distinguish: a value carried forward is still a stored reading.
    pub const TX_BRIDGE_UNLOCKED: Self = Self(9);
    /// The sink is configured but switched off, so no stream is expected.
    ///
    /// This outranks every other cause: whenever it applies it is what
    /// [`V2ipDecoderReport::reason`] carries.
    ///
    /// **The causes beneath it stay set in [`V2ipDecoderReport::flags`].** A
    /// sink switched off while it was running keeps the bits the decoder
    /// genuinely observed on the way down - no packets, no format - so a
    /// classifier that tests a fault mask over the whole word calls a
    /// deliberately disabled sink broken. Ask for this cause first and stop
    /// there; the bits below it describe what was seen, not a fault to report.
    ///
    /// This says nothing about geometry, in either direction. The decoder
    /// reports what it currently detects whatever the cause, so a switched-off
    /// sink still detecting a codestream carries a real geometry, and a zero
    /// one means the decoder has nothing rather than that the sink is off.
    ///
    /// Older senders never report this and give [`Self::NO_PACKETS`] for a
    /// disabled sink instead, indistinguishable from one whose source has
    /// died. So an absent [`Self::IDLE`] is not evidence a sink is enabled,
    /// and **nothing in this block answers enablement**: it carries no such
    /// field, and the answer comes from `V2IP_DEVICE_CFG` or the device's HTTP
    /// status.
    pub const IDLE: Self = Self(10);

    /// Wraps a raw wire value, including one this library has no name for.
    pub const fn from_wire(value: u8) -> Self {
        Self(value)
    }

    /// Returns the raw wire value.
    pub const fn to_wire(self) -> u8 {
        self.0
    }
}

impl fmt::Display for V2ipDecoderReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::OK => f.write_str("ok"),
            Self::NO_PACKETS => f.write_str("no packets"),
            Self::PACKETS_DEGRADED => f.write_str("packets degraded"),
            Self::NO_FORMAT => f.write_str("no format recovered"),
            Self::FORMAT_MISMATCH => f.write_str("format mismatch"),
            Self::FORMAT_REJECTED => f.write_str("format rejected"),
            Self::DECODER_BLOCKED => f.write_str("decoder blocked"),
            Self::SWITCH_PENDING => f.write_str("switch pending"),
            Self::PTP_UNLOCKED => f.write_str("PTP unlocked"),
            Self::TX_BRIDGE_UNLOCKED => f.write_str("TX bridge unlocked"),
            Self::IDLE => f.write_str("idle"),
            Self(v) => write!(f, "reason {v}"),
        }
    }
}

/// The colour space a decoder recovered from a codestream.
///
/// Zero is RGB and is also what a decoder with nothing to decode reports, so no
/// value here means "no signal" - [`V2ipDecoderReport::has_geometry`] is what
/// answers that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V2ipDecoderFormat(u16);

impl V2ipDecoderFormat {
    /// RGB.
    pub const RGB: Self = Self(0);
    /// YCbCr 4:4:4.
    pub const YCBCR_444: Self = Self(1);
    /// YCbCr 4:2:2.
    pub const YCBCR_422: Self = Self(2);
    /// YCbCr 4:2:0.
    pub const YCBCR_420: Self = Self(3);
    /// The decoder cannot name the format.
    ///
    /// 255, which is a value of its own rather than the 0xF a signal report
    /// uses for an unknown colour space. Mapping one onto the other yields a
    /// colour space the decoder never reported.
    pub const UNNAMED: Self = Self(255);

    /// Wraps a raw wire value, including one this library has no name for.
    pub const fn from_wire(value: u16) -> Self {
        Self(value)
    }

    /// Returns the raw wire value.
    pub const fn to_wire(self) -> u16 {
        self.0
    }
}

impl fmt::Display for V2ipDecoderFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::RGB => f.write_str("RGB"),
            Self::YCBCR_444 => f.write_str("YCbCr 4:4:4"),
            Self::YCBCR_422 => f.write_str("YCbCr 4:2:2"),
            Self::YCBCR_420 => f.write_str("YCbCr 4:2:0"),
            Self::UNNAMED => f.write_str("unnamed"),
            Self(v) => write!(f, "format {v}"),
        }
    }
}

/// What a sink's decoder recovered from the codestream it is being given.
///
/// This is what the decoder understood, read ahead of the scaler: the geometry
/// is unrounded and is not what the display is being sent. It separates "the
/// decoder understood the codestream" from "a picture came out the other end".
///
/// Colour depth is absent on purpose and will stay absent. The video processor
/// answers that one from a driver constant rather than from the codestream, so
/// there is no reading to carry; assert depth at the encoder's input bay
/// instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDecoderReport {
    /// The primary cause of the state the decoder is in.
    pub reason: V2ipDecoderReason,
    /// The converter watchdog is holding the stream back.
    pub blocking: bool,
    /// The recovered picture width, and 0 when none was recovered.
    pub width: u16,
    /// The recovered picture height, and 0 when none was recovered.
    pub height: u16,
    /// The recovered colour space.
    pub format: V2ipDecoderFormat,
    /// How many readings the sink has stored. Monotonic, wrapping at 65535
    /// after some 36 hours, and never reset.
    ///
    /// A sink reads its video processor every two seconds and reports every
    /// second, so roughly every other report repeats a reading already seen:
    /// a frame arriving says nothing about how fresh the values in it are.
    /// This counter moves only when a reading is stored, so a processor that
    /// stopped answering leaves it still rather than implying a refresh.
    ///
    /// After pointing a sink at something else, wait for this to advance by
    /// two before trusting the geometry. It ticks when a reply lands rather
    /// than when a query is sent, so the first tick can carry an answer the
    /// processor read fractionally before the switch; the second cannot,
    /// because at most one query is outstanding at a time.
    pub updates: u16,
    /// Every cause that applies, as bit N for reason N. See
    /// [`Self::has_cause`].
    ///
    /// This is what to classify on, once [`V2ipDecoderReason::IDLE`] has been
    /// ruled out: that cause outranks the whole word and leaves the bits below
    /// it set, so a fault mask over `flags` reports a switched-off sink as
    /// broken. [`Self::reason`] carries whichever cause won a fixed priority
    /// contest, so a cause that is true can be absent from it while present
    /// here. Bit 0 is cleared by the sender, so an empty word means nothing
    /// beyond the primary cause applies.
    ///
    /// [`V2ipDecoderReason::NO_FORMAT`] and
    /// [`V2ipDecoderReason::FORMAT_MISMATCH`] are the two arms of one decision
    /// and never appear together.
    pub flags: u32,
    /// How many times the converter watchdog has triggered.
    pub blocked_count: u32,
}

impl V2ipDecoderReport {
    /// Reports whether the decoder recovered a geometry.
    ///
    /// This is what says whether the decoder is being given a codestream it
    /// understands. [`Self::format`] cannot: it reads
    /// [`V2ipDecoderFormat::RGB`] when nothing is arriving, which is
    /// indistinguishable from a real RGB reading.
    ///
    /// It answers that and nothing else. The reading is taken before any cause
    /// is decided, so it does not say whether the sink is switched on: a sink
    /// that is off can still detect a codestream, and one that is on can
    /// detect nothing.
    pub const fn has_geometry(&self) -> bool {
        self.width != 0 && self.height != 0
    }

    /// Reports whether `reason` is among the causes that apply.
    ///
    /// [`Self::reason`] carries the primary cause and `flags` carries all of
    /// them at once. Bit 0 is unused, so [`V2ipDecoderReason::OK`] is never
    /// among them and an empty word means nothing beyond the primary cause
    /// applies.
    pub const fn has_cause(&self, reason: V2ipDecoderReason) -> bool {
        let bit = reason.to_wire();
        bit > 0 && bit < u32::BITS as u8 && self.flags & (1 << bit) != 0
    }
}

/// What a statistics report says about the sink's decoder.
///
/// The three states are distinct answers and only [`Self::Answered`] carries a
/// reading. `valid` follows the sink being configured rather than the sink
/// being enabled, so a sink that is switched off still reports: as
/// [`V2ipDecoderReason::IDLE`], or from an older sender as
/// [`V2ipDecoderReason::NO_PACKETS`], which is the same reading a sink whose
/// source has died produces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum V2ipDecoderDetail {
    /// The report carried no decoder block: the sender's firmware predates it.
    #[default]
    Absent,
    /// The block is there and the decoder has never answered. Every field it
    /// would carry is meaningless, so none is offered.
    NeverAnswered,
    /// A reading.
    Answered(V2ipDecoderReport),
}

impl V2ipDecoderDetail {
    /// The reading, for a caller that treats both of the other states as
    /// "nothing to show".
    pub const fn reading(self) -> Option<V2ipDecoderReport> {
        match self {
            Self::Answered(report) => Some(report),
            _ => None,
        }
    }
}

/// The cumulative and per-minute transmit and receive statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct V2ipDeviceStats {
    /// Transmit totals since boot.
    pub tx: V2ipTxStats,
    /// Transmit counts over the last minute.
    pub tx_per_minute: V2ipTxStats,
    /// Receive totals since boot.
    pub rx: V2ipRxStats,
    /// Receive counts over the last minute.
    pub rx_per_minute: V2ipRxStats,
    /// What the sink's decoder recovered from the codestream it is decoding.
    pub decoder: V2ipDecoderDetail,
}
