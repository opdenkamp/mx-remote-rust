// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! A single input or output port on a device.

use std::time::{Duration, Instant};

use crate::event::Event;
use crate::types::{
    AmpZoneSettings, ArcStatus, BayContentField, BayMirrorStatus, BaySignalDetails, ConnectStatus,
    HiddenStatus, P8ModelInfo, PowerStatus, VolumeMuteStatus,
};
use crate::wire::{
    BayConfig, BayFeatures, BayStatus, BayUid, DeviceUid, EdidProfile, MxrSignalType, RcType,
};

/// How long after a volume command a report that contradicts it is held back.
///
/// Some amplifiers answer a command with the new volume and the mute state
/// from before it, and report the new mute state only later. Asked for its
/// state [`VOLUME_ASK_DELAY`] after the command, such a device has answered
/// for every output within some seven seconds.
pub(crate) const VOLUME_REPORT_GUARD: Duration = Duration::from_secs(10);

/// How long after the last volume command its device is asked for its state.
pub(crate) const VOLUME_ASK_DELAY: Duration = Duration::from_secs(1);

/// How long a unit has to report the power it was commanded, and, from its
/// report on, how long a display that stops answering CEC still counts as in
/// that power: one that is starting may answer nothing for a while.
pub(crate) const POWER_SETTLE: Duration = Duration::from_secs(20);

/// How long after a commanded display was reported off a report that it is on
/// is doubted: a unit can take one that is shutting down for one that is on.
const POWER_DOUBT_WINDOW: Duration = Duration::from_secs(30);

/// How long a doubted report is kept back, in which the unit can correct it.
const POWER_DOUBT: Duration = Duration::from_secs(15);

/// The power a display is going to, or has just reached.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PowerHold {
    target: PowerStatus,
    /// Whether the unit has reported `target`.
    confirmed: bool,
    /// When it was commanded, or reported once confirmed.
    since: Instant,
}

impl PowerHold {
    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= POWER_SETTLE
    }
}

/// A volume command this client sent, while reports are held against it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VolumeGuard {
    command: VolumeMuteStatus,
    pub(crate) since: Instant,
    /// The device was asked for its state after the command.
    pub(crate) asked: bool,
    /// What the reports since the command add up to.
    latest: Option<VolumeMuteStatus>,
}

/// One port on a device.
///
/// A bay names other bays by [`BayUid`] rather than holding a reference to
/// them: a routed source is often a bay on a different device, and the sink
/// learns of it before that device has been discovered.
#[derive(Clone, Debug)]
pub(crate) struct Bay {
    pub(crate) device: DeviceUid,
    pub(crate) port: u16,
    pub(crate) port_name: String,
    pub(crate) user_name: Option<String>,
    pub(crate) features: BayFeatures,
    /// The direction the bay's record gives: 0 an input, 1 an output.
    pub(crate) mode: u8,
    pub(crate) status_mask: BayStatus,
    /// The status word the device last sent for the bay, by any report.
    pub(crate) status_word: Option<BayStatus>,
    /// The bay number the device's own API and topology use, once a bay config
    /// has reported it. Until then [`Bay::bay_num`] reads it off the port name.
    pub(crate) mbay_id: Option<u8>,

    pub(crate) video_source: Option<BayUid>,
    pub(crate) audio_source: Option<BayUid>,

    pub(crate) power_status: Option<PowerStatus>,
    /// The power last reported, which `power_status` differs from while
    /// `power_hold` is held against it.
    power_reported: Option<PowerStatus>,
    power_hold: Option<PowerHold>,
    /// When the unit first reported the display off after a command to.
    power_off_reported: Option<Instant>,
    /// When the unit reported the display on, while that is doubted.
    power_doubted: Option<Instant>,
    pub(crate) faulty: Option<bool>,
    pub(crate) hidden: Option<bool>,
    pub(crate) zone_powered: Option<bool>,
    pub(crate) hdbt_connected: Option<bool>,
    pub(crate) signal_detected: Option<bool>,
    pub(crate) hpd_detected: Option<bool>,
    pub(crate) cec_detected: Option<bool>,
    pub(crate) decoder_disabled: Option<bool>,
    pub(crate) encoder_disabled: Option<bool>,
    pub(crate) signal_type: Option<String>,
    pub(crate) signal_details: Option<BaySignalDetails>,
    /// The Pulse-Eight device the unit last reported connected to the bay.
    pub(crate) p8_device: Option<P8ModelInfo>,
    pub(crate) signal_mode: MxrSignalType,
    pub(crate) filtered: Vec<DeviceUid>,
    pub(crate) arc: ArcStatus,
    pub(crate) audio_volume: Option<VolumeMuteStatus>,
    pub(crate) volume_guard: Option<VolumeGuard>,
    pub(crate) rc_type: Option<RcType>,
    pub(crate) edid_profile: Option<EdidProfile>,
    /// The source device this OneIP bay maps to, from the bay-mapping report.
    pub(crate) v2ip_uid: DeviceUid,
    pub(crate) mirror: BayMirrorStatus,
    pub(crate) audio_endpoint: Option<u8>,
    pub(crate) amp_settings: Option<AmpZoneSettings>,
    /// The clip level last reported, zero once clipping ended.
    pub(crate) clip_level: Option<u8>,
    pub(crate) content: Vec<BayContentField>,
}

/// A bay record's `local_mode` for an input and for an output.
const MODE_INPUT: u8 = 0;
const MODE_OUTPUT: u8 = 1;

impl Bay {
    pub(crate) fn new(device: DeviceUid, cfg: &BayConfig) -> Self {
        Self {
            status_mask: cfg.status,
            status_word: None,
            ..Self::blank(
                device,
                u16::from(cfg.port),
                cfg.bay_name.clone(),
                cfg.features,
                cfg.modenum,
            )
        }
    }

    /// A OneIP bay standing for bay 0 of the same direction on `owner`, as a
    /// bay mapping names it: input `number` or output `number`, on `port`.
    ///
    /// It carries only its identity. What it describes is read from the
    /// owner's own bay, since what a unit reports about another unit's bay is
    /// never refreshed.
    pub(crate) fn mesh(
        device: DeviceUid,
        port: u16,
        is_input: bool,
        number: u8,
        owner: DeviceUid,
    ) -> Self {
        let (mode, features, name) = if is_input {
            (MODE_INPUT, BayFeatures::V2IP_SOURCE_REMOTE, "Input")
        } else {
            (MODE_OUTPUT, BayFeatures::V2IP_SINK_REMOTE, "Output")
        };
        let port_name = format!("{name} {}", u16::from(number) + 1);
        Self {
            mbay_id: Some(number),
            v2ip_uid: owner,
            ..Self::blank(device, port, port_name, features, mode)
        }
    }

    fn blank(
        device: DeviceUid,
        port: u16,
        port_name: String,
        features: BayFeatures,
        mode: u8,
    ) -> Self {
        Self {
            device,
            port,
            port_name,
            user_name: None,
            features,
            mode,
            status_mask: BayStatus::NONE,
            status_word: None,
            mbay_id: None,
            video_source: None,
            audio_source: None,
            power_status: None,
            power_reported: None,
            power_hold: None,
            power_off_reported: None,
            power_doubted: None,
            faulty: None,
            hidden: None,
            zone_powered: None,
            hdbt_connected: None,
            signal_detected: None,
            hpd_detected: None,
            cec_detected: None,
            decoder_disabled: None,
            encoder_disabled: None,
            signal_type: None,
            signal_details: None,
            p8_device: None,
            signal_mode: MxrSignalType::NONE,
            filtered: Vec::new(),
            arc: ArcStatus::Inactive,
            audio_volume: None,
            volume_guard: None,
            rc_type: None,
            edid_profile: None,
            v2ip_uid: DeviceUid::ZERO,
            mirror: BayMirrorStatus::default(),
            audio_endpoint: None,
            amp_settings: None,
            clip_level: None,
            content: Vec::new(),
        }
    }

    /// How this bay is addressed: its device and its port number.
    ///
    /// This is the identity every command and event uses. [`Bay::link_key`] is
    /// the other one, and the two differ for a OneIP source.
    pub(crate) fn uid(&self) -> BayUid {
        BayUid::new(self.device, self.port)
    }

    // ---- static properties ----

    /// Whether the bay is an input, as its record's mode says. The feature
    /// bits decide only for a mode that is neither.
    pub(crate) fn is_input(&self) -> bool {
        match self.mode {
            MODE_INPUT => true,
            MODE_OUTPUT => false,
            _ => {
                self.features.has(BayFeatures::HDMI_IN)
                    || self.features.has(BayFeatures::AUDIO_DIG_IN)
                    || self.features.has(BayFeatures::AUDIO_ANA_IN)
                    || self.is_v2ip_source()
            }
        }
    }

    /// Whether the bay is an output, as [`Bay::is_input`] decides.
    pub(crate) fn is_output(&self) -> bool {
        match self.mode {
            MODE_INPUT => false,
            MODE_OUTPUT => true,
            _ => {
                self.features.has(BayFeatures::HDMI_OUT)
                    || self.features.has(BayFeatures::AUDIO_AMP_OUT)
                    || self.features.has(BayFeatures::AUDIO_DIG_OUT)
                    || self.features.has(BayFeatures::AUDIO_ANA_OUT)
                    || self.is_v2ip_sink()
            }
        }
    }

    pub(crate) fn is_hdmi(&self) -> bool {
        self.features.has(BayFeatures::HDMI_IN) || self.features.has(BayFeatures::HDMI_OUT)
    }

    pub(crate) fn is_audio(&self) -> bool {
        !self.is_hdmi()
            && (self.features.has(BayFeatures::AUDIO_AMP_OUT)
                || self.features.has(BayFeatures::AUDIO_ANA_IN)
                || self.features.has(BayFeatures::AUDIO_ANA_OUT)
                || self.features.has(BayFeatures::AUDIO_DIG_IN)
                || self.features.has(BayFeatures::AUDIO_DIG_OUT))
    }

    pub(crate) fn is_v2ip_source(&self) -> bool {
        self.features.has(BayFeatures::V2IP_SOURCE_LOCAL)
            || self.features.has(BayFeatures::V2IP_SOURCE_REMOTE)
    }

    pub(crate) fn is_v2ip_sink(&self) -> bool {
        self.features.has(BayFeatures::V2IP_SINK_LOCAL)
            || self.features.has(BayFeatures::V2IP_SINK_REMOTE)
    }

    /// Whether this bay lives on another device and reaches us through the
    /// mesh.
    pub(crate) fn is_v2ip_remote(&self) -> bool {
        self.features.has(BayFeatures::V2IP_SINK_REMOTE)
            || self.features.has(BayFeatures::V2IP_SOURCE_REMOTE)
    }

    pub(crate) fn is_local(&self) -> bool {
        !self.is_v2ip_remote()
    }

    /// Whether a unit takes a volume for the bay. A OneIP output carries a
    /// digital audio output and takes one.
    pub(crate) fn has_volume_control(&self) -> bool {
        self.features.has(BayFeatures::AUDIO_ANA_OUT)
            || self.features.has(BayFeatures::AUDIO_DIG_OUT)
            || self.features.has(BayFeatures::AUDIO_AMP_OUT)
            || self.features.has(BayFeatures::AUDIO_ANA_IN)
            || self.features.has(BayFeatures::AUDIO_DIG_IN)
    }

    pub(crate) fn has_dolby(&self) -> bool {
        self.features.has(BayFeatures::DOLBY)
    }

    /// The word the device uses for this bay's direction in the names it
    /// reports and in its bay-mapping frames.
    pub(crate) fn mode_str(&self) -> &'static str {
        if self.is_output() {
            "Output"
        } else if self.is_input() {
            "Input"
        } else {
            "unknown"
        }
    }

    /// The bay number the device's own API and topology use.
    ///
    /// A bay config reports it directly. Before one arrives it comes off the
    /// port name, which the device formats as its direction and this number.
    pub(crate) fn bay_num(&self) -> u8 {
        if let Some(id) = self.mbay_id {
            return id;
        }
        let Some(tail) = self.port_name.strip_prefix(self.mode_str()) else {
            return 0;
        };
        let digits: String = tail
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap_or(0)
    }

    pub(crate) fn user_name(&self) -> &str {
        self.user_name.as_deref().unwrap_or(&self.port_name)
    }

    /// The routed audio source, which follows the video source until the bay
    /// is told otherwise.
    pub(crate) fn effective_audio_source(&self) -> Option<BayUid> {
        self.audio_source.or(self.video_source)
    }

    // ---- mutators ----

    pub(crate) fn set_user_name(&mut self, value: String, ev: &mut Vec<Event>) {
        if self.user_name() == value {
            return;
        }
        self.user_name = Some(value.clone());
        ev.push(Event::NameChanged {
            bay: self.uid(),
            name: value,
        });
    }

    /// Sets the video source, `None` for none. Audio that follows the video
    /// moves with it, and is reported as moving.
    pub(crate) fn set_video_source(&mut self, source: Option<BayUid>, ev: &mut Vec<Event>) {
        if !self.is_output() || self.video_source == source {
            return;
        }
        let audio = self.effective_audio_source();
        self.video_source = source;
        ev.push(Event::VideoSourceChanged {
            bay: self.uid(),
            source,
        });
        self.report_audio_move(audio, ev);
    }

    /// Sets a separate audio source, or `None` for audio that follows the
    /// video.
    pub(crate) fn set_audio_source(&mut self, source: Option<BayUid>, ev: &mut Vec<Event>) {
        if !self.is_output() {
            return;
        }
        let audio = self.effective_audio_source();
        self.audio_source = source;
        self.report_audio_move(audio, ev);
    }

    fn report_audio_move(&self, previous: Option<BayUid>, ev: &mut Vec<Event>) {
        let current = self.effective_audio_source();
        if previous != current {
            ev.push(Event::AudioSourceChanged {
                bay: self.uid(),
                source: current,
            });
        }
    }

    pub(crate) fn set_signal_type(&mut self, value: String, ev: &mut Vec<Event>) {
        if self.signal_type.as_deref() == Some(value.as_str()) {
            return;
        }
        self.signal_type = Some(value.clone());
        ev.push(Event::SignalTypeChanged {
            bay: self.uid(),
            signal_type: value,
        });
    }

    pub(crate) fn set_signal_details(&mut self, details: BaySignalDetails) {
        self.signal_details = Some(details);
    }

    pub(crate) fn set_filtered(&mut self, filtered: Vec<DeviceUid>, ev: &mut Vec<Event>) {
        if self.filtered == filtered {
            return;
        }
        self.filtered.clone_from(&filtered);
        ev.push(Event::FilteredDevicesChanged {
            bay: self.uid(),
            filtered,
        });
    }

    pub(crate) fn set_content(&mut self, content: Vec<BayContentField>, ev: &mut Vec<Event>) {
        if self.content == content {
            return;
        }
        self.content.clone_from(&content);
        ev.push(Event::ContentChanged {
            bay: self.uid(),
            content,
        });
    }

    pub(crate) fn set_arc(&mut self, arc: ArcStatus, ev: &mut Vec<Event>) {
        if self.arc == arc {
            return;
        }
        self.arc = arc;
        ev.push(Event::ArcChanged {
            bay: self.uid(),
            arc,
        });
    }

    /// Holds a reported clip level, or drops it with `None`.
    pub(crate) fn set_clip_level(&mut self, level: Option<u8>, ev: &mut Vec<Event>) {
        if self.clip_level == level {
            return;
        }
        self.clip_level = level;
        ev.push(Event::AudioClipChanged {
            bay: self.uid(),
            level,
        });
    }

    /// The power commanded, until the unit reports it.
    pub(crate) fn power_transition(&self) -> Option<PowerStatus> {
        self.power_hold.filter(|h| !h.confirmed).map(|h| h.target)
    }

    /// Takes a power command that was sent: its target shows at once, and is
    /// confirmed when the unit already reports it, unless an earlier command
    /// is still under way.
    pub(crate) fn command_power(&mut self, target: PowerStatus, now: Instant, ev: &mut Vec<Event>) {
        let confirmed = self.power_transition().is_none() && self.power_reported == Some(target);
        let hold = PowerHold {
            target,
            confirmed,
            since: now,
        };
        // Off asked for again, of a display reported off, is no new start.
        if !(confirmed && target == PowerStatus::Off) {
            self.power_off_reported = None;
            self.power_doubted = None;
        }
        self.hold_power(Some(hold), target, ev);
    }

    /// Takes the power a unit reports.
    ///
    /// Until it reports the power commanded, anything else is the state from
    /// before the command. Once it has, or changed power by itself, a display
    /// that answers nothing is still settling, and only the opposite power is
    /// news. That a display commanded off is on again is believed only when
    /// the unit does not take it back.
    pub(crate) fn report_power(&mut self, power: PowerStatus, now: Instant, ev: &mut Vec<Event>) {
        self.power_reported = Some(power);
        if power == PowerStatus::On {
            let within = |since: Option<Instant>, time| {
                since.is_some_and(|at| now.saturating_duration_since(at) < time)
            };
            if self.power_doubted.is_none() && within(self.power_off_reported, POWER_DOUBT_WINDOW) {
                self.power_doubted = Some(now);
            }
            if within(self.power_doubted, POWER_DOUBT) {
                return;
            }
            self.power_off_reported = None;
        }
        self.power_doubted = None;
        self.take_power(power, now, ev);
    }

    fn take_power(&mut self, power: PowerStatus, now: Instant, ev: &mut Vec<Event>) {
        if power == PowerStatus::Off && self.power_transition() == Some(power) {
            self.power_off_reported = Some(now);
        }
        let hold = match self.power_hold.filter(|h| !h.is_over(now)) {
            Some(h) if h.target == power && !h.confirmed => Some(PowerHold {
                confirmed: true,
                since: now,
                ..h
            }),
            Some(h) if h.target == power || !h.confirmed || power == PowerStatus::Unknown => {
                Some(h)
            }
            _ if power == PowerStatus::Unknown || self.power_status == Some(power) => None,
            _ => Some(PowerHold {
                target: power,
                confirmed: true,
                since: now,
            }),
        };
        self.hold_power(hold, hold.map_or(power, |h| h.target), ev);
    }

    /// Goes back to the power last reported once the time for another is over.
    pub(crate) fn settle_power(&mut self, now: Instant, ev: &mut Vec<Event>) {
        if self.power_doubted.is_some() {
            return self.report_power(PowerStatus::On, now, ev);
        }
        if self.power_hold.is_some_and(|h| h.is_over(now)) {
            let reported = self.power_reported.unwrap_or(PowerStatus::Unknown);
            self.hold_power(None, reported, ev);
        }
    }

    fn hold_power(&mut self, hold: Option<PowerHold>, shown: PowerStatus, ev: &mut Vec<Event>) {
        let before = self.power_transition();
        self.power_hold = hold;
        self.set_power_status(shown, ev);
        let transition = self.power_transition();
        if transition != before {
            ev.push(Event::PowerTransitionChanged {
                bay: self.uid(),
                transition,
            });
        }
    }

    fn set_power_status(&mut self, power: PowerStatus, ev: &mut Vec<Event>) {
        if self.power_status == Some(power) {
            return;
        }
        self.power_status = Some(power);
        ev.push(Event::PowerChanged {
            bay: self.uid(),
            power,
        });
    }

    pub(crate) fn set_edid_profile(&mut self, profile: EdidProfile, ev: &mut Vec<Event>) {
        if !self.is_hdmi() || !self.is_input() || self.edid_profile == Some(profile) {
            return;
        }
        self.edid_profile = Some(profile);
        ev.push(Event::EdidProfileChanged {
            bay: self.uid(),
            profile,
        });
    }

    pub(crate) fn set_rc_type(&mut self, rc_type: RcType, ev: &mut Vec<Event>) {
        if !self.is_hdmi() || !self.is_input() || self.rc_type == Some(rc_type) {
            return;
        }
        self.rc_type = Some(rc_type);
        ev.push(Event::RcTypeChanged {
            bay: self.uid(),
            rc_type,
        });
    }

    /// Takes a volume this client set, and holds back the reports that
    /// contradict it for [`VOLUME_REPORT_GUARD`].
    pub(crate) fn command_volume(
        &mut self,
        command: VolumeMuteStatus,
        now: Instant,
        ev: &mut Vec<Event>,
    ) {
        if !self.has_volume_control() {
            return;
        }
        self.volume_guard = Some(VolumeGuard {
            command,
            since: now,
            asked: false,
            latest: None,
        });
        self.set_volume_status(command, ev);
    }

    /// Takes a volume another device reported or set: at once, unless it
    /// contradicts a command [`VOLUME_REPORT_GUARD`] still covers.
    pub(crate) fn report_volume(
        &mut self,
        report: VolumeMuteStatus,
        now: Instant,
        ev: &mut Vec<Event>,
    ) {
        self.settle_volume(now, ev);
        if let Some(guard) = self.volume_guard.as_mut() {
            merge_volume(guard.latest.get_or_insert(report), report);
            if contradicts(guard.command, report) {
                return;
            }
        }
        self.set_volume_status(report, ev);
    }

    /// Ends a guard that has run out, and takes what was reported during it.
    pub(crate) fn settle_volume(&mut self, now: Instant, ev: &mut Vec<Event>) {
        let over = |g: &VolumeGuard| now.saturating_duration_since(g.since) >= VOLUME_REPORT_GUARD;
        if !self.volume_guard.as_ref().is_some_and(over) {
            return;
        }
        if let Some(latest) = self.volume_guard.take().and_then(|g| g.latest) {
            self.set_volume_status(latest, ev);
        }
    }

    fn set_volume_status(&mut self, other: VolumeMuteStatus, ev: &mut Vec<Event>) {
        if !self.has_volume_control() {
            return;
        }
        let changed = match self.audio_volume.as_mut() {
            None => {
                self.audio_volume = Some(other);
                true
            }
            Some(current) => merge_volume(current, other),
        };
        if let (true, Some(volume)) = (changed, self.audio_volume) {
            ev.push(Event::VolumeChanged {
                bay: self.uid(),
                volume,
            });
        }
    }

    pub(crate) fn set_mirroring(&mut self, mirror: BayMirrorStatus, ev: &mut Vec<Event>) {
        if self.mirror == mirror {
            return;
        }
        self.mirror = mirror;
        ev.push(Event::MirrorStatusChanged {
            bay: self.uid(),
            mirror,
        });
    }

    pub(crate) fn set_amp_settings(&mut self, settings: AmpZoneSettings, ev: &mut Vec<Event>) {
        if self.amp_settings.as_ref() == Some(&settings) {
            return;
        }
        self.amp_settings = Some(settings);
        ev.push(Event::AmpZoneSettingsChanged {
            bay: self.uid(),
            settings,
        });
    }

    pub(crate) fn set_audio_endpoint(&mut self, endpoint: u8, ev: &mut Vec<Event>) {
        if self.audio_endpoint == Some(endpoint) {
            return;
        }
        self.audio_endpoint = Some(endpoint);
        ev.push(Event::AudioEndpointChanged {
            bay: self.uid(),
            endpoint,
        });
    }

    /// Applies a `DEV_CONNECT` or `DEV_SIGNAL_OLD` report, which means "a signal arrived" on an
    /// input and "a sink answered" on an output.
    pub(crate) fn apply_connect_status(&mut self, status: ConnectStatus, ev: &mut Vec<Event>) {
        let connected = status == ConnectStatus::Connected;
        if self.is_input() {
            if set_bool(&mut self.signal_detected, connected) {
                ev.push(Event::SignalDetectedChanged {
                    bay: self.uid(),
                    detected: connected,
                });
            }
        } else if set_bool(&mut self.hpd_detected, connected) {
            ev.push(Event::HpdDetectedChanged {
                bay: self.uid(),
                detected: connected,
            });
        }
    }

    pub(crate) fn apply_hidden(&mut self, hidden: HiddenStatus, ev: &mut Vec<Event>) {
        if hidden == HiddenStatus::Unknown {
            return;
        }
        let value = hidden == HiddenStatus::Hidden;
        if set_bool(&mut self.hidden, value) {
            ev.push(Event::HiddenChanged {
                bay: self.uid(),
                hidden: value,
            });
        }
    }

    pub(crate) fn apply_signal_status(
        &mut self,
        detected: bool,
        description: Option<String>,
        ev: &mut Vec<Event>,
    ) {
        if set_bool(&mut self.signal_detected, detected) {
            ev.push(Event::SignalDetectedChanged {
                bay: self.uid(),
                detected,
            });
        }
        if let Some(description) = description {
            self.set_signal_type(description, ev);
        }
    }

    /// Applies a bay status word: the flag bits, then the power state and the
    /// audio return channel it encodes.
    pub(crate) fn apply_bay_status(&mut self, data: BayStatus, now: Instant, ev: &mut Vec<Event>) {
        self.status_word = Some(data);
        let uid = self.uid();
        macro_rules! flag {
            ($field:ident, $bit:ident, $event:ident { $arg:ident }) => {
                let value = data.has(BayStatus::$bit);
                if set_bool(&mut self.$field, value) {
                    ev.push(Event::$event {
                        bay: uid,
                        $arg: value,
                    });
                }
            };
        }
        flag!(faulty, FAULT, FaultyChanged { faulty });
        // A device that lost its settings reports its default, which would
        // undo the flag a user set; the one held stays until the bit clears.
        if !(data.has(BayStatus::SETTINGS_LOST) && self.hidden.is_some()) {
            flag!(hidden, HIDDEN, HiddenChanged { hidden });
        }
        flag!(zone_powered, POWERED, ZonePoweredChanged { powered });
        flag!(
            hdbt_connected,
            HDBT_CONNECTED,
            HdbtConnectedChanged { connected }
        );
        flag!(hpd_detected, HPD_DETECTED, HpdDetectedChanged { detected });
        flag!(cec_detected, CEC_DETECTED, CecDetectedChanged { detected });
        flag!(
            signal_detected,
            SIGNAL_DETECTED,
            SignalDetectedChanged { detected }
        );
        flag!(
            encoder_disabled,
            ENCODER_DISABLE,
            EncoderDisabledChanged { disabled }
        );
        flag!(
            decoder_disabled,
            DECODER_DISABLE,
            DecoderDisabledChanged { disabled }
        );

        // Power is reported by a device answering CEC. Without an answer there
        // is nothing to report, whatever the two power bits say.
        let power = if !data.has(BayStatus::CEC_DETECTED) {
            PowerStatus::Unknown
        } else if data.has(BayStatus::POWERED_ON) {
            PowerStatus::On
        } else if data.has(BayStatus::POWERED_OFF) {
            PowerStatus::Off
        } else {
            PowerStatus::Unknown
        };
        self.report_power(power, now, ev);

        let arc = if data.has(BayStatus::AUDIO_ARC_HDMI) {
            ArcStatus::Hdmi
        } else if data.has(BayStatus::AUDIO_ARC_OPTIC) {
            ArcStatus::Optical
        } else if data.has(BayStatus::AUDIO_ARC_ANALOG) {
            ArcStatus::Analog
        } else {
            ArcStatus::Inactive
        };
        self.set_arc(arc, ev);
    }
}

/// Records a boolean status, reporting whether it changed.
///
/// A field that has never been reported counts as false, so the first report
/// of a raised flag is a change and the first report of a cleared one is not.
fn set_bool(slot: &mut Option<bool>, value: bool) -> bool {
    let changed = slot.unwrap_or(false) != value;
    *slot = Some(value);
    changed
}

/// Whether a report gives another value for a field the command set. A field
/// that either leaves out contradicts nothing.
fn contradicts(command: VolumeMuteStatus, report: VolumeMuteStatus) -> bool {
    fn differ<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool {
        matches!((a, b), (Some(a), Some(b)) if a != b)
    }
    differ(command.volume_left, report.volume_left)
        || differ(command.volume_right, report.volume_right)
        || differ(command.muted_left, report.muted_left)
        || differ(command.muted_right, report.muted_right)
}

/// Merges a volume report into the state, reporting whether anything changed.
///
/// Each field is merged only when the report carries it: a device that reports
/// only a mute state must not clear the volume beside it.
fn merge_volume(current: &mut VolumeMuteStatus, other: VolumeMuteStatus) -> bool {
    let mut changed = false;
    if other.volume_left.is_some() && current.volume_left != other.volume_left {
        current.volume_left = other.volume_left;
        changed = true;
    }
    if other.volume_right.is_some() && current.volume_right != other.volume_right {
        current.volume_right = other.volume_right;
        changed = true;
    }
    if other.muted_left.is_some() && current.muted_left != other.muted_left {
        current.muted_left = other.muted_left;
        changed = true;
    }
    if other.muted_right.is_some() && current.muted_right != other.muted_right {
        current.muted_right = other.muted_right;
        changed = true;
    }
    changed
}
