// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Announcing this client as a OneIP unit with an input and an output of its
//! own.

use std::io;
use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::schedule::jitter;
use super::{lock, Config, ControlError, Remote, Shared};
use crate::state::{OwnBays, UnitRequest};
use crate::types::{
    StreamKind, V2ipRouteTarget, V2ipStreamSource, V2ipStreamSources, V2ipStreamsRequest,
    V2ipUnitRoute, V2ipUnitSignal,
};
use crate::wire::{
    build_own_bay_config, build_own_bay_status, build_own_input_mappings, build_own_route,
    build_own_signal, build_own_v2ip_config, build_v2ip_source_frames, latin1, op, Addressee,
    DeviceFeature, DeviceUid, OwnBay, SendError, V2IP_PORT_ANC, V2IP_PORT_AUDIO, V2IP_PORT_VIDEO,
};

/// How often a unit describes itself: every 45 s, and up to 15 s more.
const REPEAT: Duration = Duration::from_secs(45);
const REPEAT_JITTER: Duration = Duration::from_secs(15);

/// How long the answer to a discover for every unit is put off at most, so
/// the answers of a whole mesh do not come at once.
const ANSWER_JITTER: Duration = Duration::from_secs(5);

/// The units both of those are meant for. A larger mesh spaces them out.
const UNITS_PER_PERIOD: usize = 32;

/// The longest serial a unit has.
const SERIAL_LEN: usize = 13;

/// The longest name a unit keeps of a bay.
const NAME_LEN: usize = 15;

/// A OneIP unit this client announces itself as ([`Config::v2ip_unit`]): one
/// with an input, which sends streams, an output, which plays them, or both,
/// as a OneIP Transceiver has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipUnit {
    /// The input: the streams this client sends.
    pub input: Option<V2ipUnitInput>,
    /// The output: this client playing another unit's streams.
    pub output: Option<V2ipUnitOutput>,
}

impl V2ipUnit {
    /// A unit with this input and output.
    pub fn new(input: Option<V2ipUnitInput>, output: Option<V2ipUnitOutput>) -> Self {
        Self { input, output }
    }
}

/// The input of a [`V2ipUnit`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipUnitInput {
    /// The name users see: 1 to 15 characters of Latin-1.
    pub name: String,
    /// The group the video goes to. The unspecified address reports none, as
    /// for the two after it. A mesh takes the input as a source only with
    /// both video and ancillary data, so those are given together, and audio
    /// only beside them.
    pub video: V2ipRouteTarget,
    /// The group the audio goes to.
    pub audio: V2ipRouteTarget,
    /// The group the ancillary data goes to. Nothing needs to be sent there.
    /// It may be the video's group, on another port.
    pub anc: V2ipRouteTarget,
    /// The signal it sends, `None` for none, which users see as an input
    /// with nothing connected.
    pub signal: Option<V2ipUnitSignal>,
    /// Whether it is hidden from the user interface.
    pub hidden: bool,
}

impl V2ipUnitInput {
    /// An input of this name that sends no streams yet.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

/// The output of a [`V2ipUnit`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct V2ipUnitOutput {
    /// The name users see: 1 to 15 characters of Latin-1.
    pub name: String,
    /// The signal it puts out, `None` for none: the picture as it leaves this
    /// client, after any scaling, with the sound and the HDR flag of the
    /// stream received. A client that drives no display gives the picture of
    /// the stream received too, not the size it decodes it to: users see the
    /// format as that of the output. Reported only while the output has a route
    /// ([`Remote::v2ip_unit_route`]); without one it is reported as switched
    /// off.
    pub signal: Option<V2ipUnitSignal>,
    /// Whether it is hidden from the user interface.
    pub hidden: bool,
}

impl V2ipUnitOutput {
    /// An output of this name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

/// The unit this client is, and when it next describes itself.
pub(super) struct OwnUnit {
    /// What having these bays adds to the hello.
    features: DeviceFeature,
    pub(super) description: Mutex<Description>,
}

pub(super) struct Description {
    pub(super) unit: V2ipUnit,
    /// `None` until it went out once.
    pub(super) due: Option<Instant>,
    /// What the output plays, `None` for nothing.
    route: Option<V2ipUnitRoute>,
    /// The units behind the inputs this unit numbers from port 1: those its
    /// output played, in the order it first did.
    numbered: Vec<DeviceUid>,
    /// A peer asked for the signal on the bays, and it was not reported yet.
    signal_asked: bool,
}

/// The inputs of other units one can number: ports 1 to 126.
const REMOTE_INPUTS: usize = 126;

impl Description {
    /// Sets what the output plays, numbering the units it is of. A full list
    /// starts over, as every port in use is in the route.
    fn set_route(&mut self, route: Option<V2ipUnitRoute>, own: DeviceUid) {
        self.route = route;
        let sources = route.map_or([DeviceUid::ZERO; 2], |r| [r.streams.uid, r.audio_source]);
        for start_over in [false, true] {
            if start_over {
                self.numbered.clear();
            }
            for uid in sources {
                if !uid.is_zero() && uid != own && !self.numbered.contains(&uid) {
                    self.numbered.push(uid);
                }
            }
            if self.numbered.len() <= REMOTE_INPUTS {
                break;
            }
        }
    }

    /// The ports of the video and audio source of the route.
    fn route_ports(&self, own: DeviceUid) -> [Option<u8>; 2] {
        let port = |uid: DeviceUid| {
            if uid == own {
                return Some(0);
            }
            let index = self.numbered.iter().position(|u| *u == uid)?;
            u8::try_from(index + 1).ok()
        };
        let Some(route) = &self.route else {
            return [None; 2];
        };
        let heard = !route.streams.audio.ip.is_unspecified();
        [
            port(route.streams.uid),
            port(route.audio_source).filter(|_| heard),
        ]
    }
}

impl OwnUnit {
    /// The unit `config` describes, if any, refusing one no mesh takes.
    pub(super) fn of(config: &Config) -> io::Result<Option<Self>> {
        let Some(unit) = &config.v2ip_unit else {
            return Ok(None);
        };
        let refused = |why| Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        if !config.mesh_device || config.dedicated_controller {
            return refused("a OneIP unit is a mesh device, and no dedicated controller");
        }
        let serial = config.serial.as_deref().unwrap_or_default();
        let default = serial.starts_with("P9SN0000") || serial.starts_with("P9SNDEV-");
        if serial.is_empty() || serial.len() > SERIAL_LEN || default {
            return refused("a OneIP unit has a serial of its own, of at most 13 characters");
        }
        if let Err(why) = check(unit) {
            return refused(why);
        }
        let mut features = DeviceFeature::default();
        if unit.input.is_some() {
            features |= DeviceFeature::V2IP_SOURCE;
        }
        if unit.output.is_some() {
            features |= DeviceFeature::V2IP_SINK | DeviceFeature::VIDEO_ROUTING;
        }
        Ok(Some(Self {
            features,
            description: Mutex::new(Description {
                unit: unit.clone(),
                due: None,
                route: None,
                numbered: Vec::new(),
                signal_asked: false,
            }),
        }))
    }

    pub(super) fn features(&self) -> DeviceFeature {
        self.features
    }

    pub(super) fn bays(&self) -> OwnBays {
        OwnBays {
            input: self.features.has(DeviceFeature::V2IP_SOURCE),
            output: self.features.has(DeviceFeature::V2IP_SINK),
        }
    }
}

/// What a mesh would not take of `unit`.
fn check(unit: &V2ipUnit) -> Result<(), &'static str> {
    if unit.input.is_none() && unit.output.is_none() {
        return Err("a OneIP unit has an input, an output or both");
    }
    let names = [
        unit.input.as_ref().map(|i| &i.name),
        unit.output.as_ref().map(|o| &o.name),
    ];
    for name in names.into_iter().flatten() {
        let length = name.chars().count();
        if !(1..=NAME_LEN).contains(&length) || name.chars().any(|c| latin1(c).is_none()) {
            return Err("a bay's name is 1 to 15 characters of printable Latin-1");
        }
    }
    if let Some(input) = &unit.input {
        let reported = streams(input);
        let sent: Vec<_> = [reported.video, reported.audio, reported.anc]
            .into_iter()
            .filter(|s| !s.ip.is_unspecified())
            .collect();
        if sent.iter().any(|s| !s.ip.is_multicast()) {
            return Err("a stream goes to a multicast group");
        }
        let taken = reported.video.is_valid() && reported.anc.is_valid();
        if !sent.is_empty() && !taken {
            return Err("an input sends video and ancillary data, or nothing");
        }
        let same = |a: &V2ipStreamSource, b: &V2ipStreamSource| (a.ip, a.port) == (b.ip, b.port);
        if (1..sent.len()).any(|i| sent[..i].iter().any(|s| same(s, &sent[i]))) {
            return Err("no two streams go to one group and port");
        }
    }
    let signals = [
        unit.input.as_ref().and_then(|i| i.signal),
        unit.output.as_ref().and_then(|o| o.signal),
    ];
    if signals.iter().flatten().any(|s| !known(s)) {
        return Err("a signal has a size, a rate, a colour space and a depth");
    }
    Ok(())
}

/// Whether every unit can describe `signal`.
fn known(signal: &V2ipUnitSignal) -> bool {
    let video = &signal.video;
    video.width != 0
        && video.height != 0
        && signal.frame_rate != 0
        && video.colour <= 3
        && matches!(video.bpp, 8 | 10 | 12 | 16)
}

/// The streams of `input` as reported, without the unit they are of.
fn streams(input: &V2ipUnitInput) -> V2ipStreamSources {
    V2ipStreamSources {
        video: stream(StreamKind::Video, input.video, V2IP_PORT_VIDEO),
        audio: stream(StreamKind::Audio, input.audio, V2IP_PORT_AUDIO),
        anc: stream(StreamKind::Anc, input.anc, V2IP_PORT_ANC),
        ..V2ipStreamSources::default()
    }
}

/// One stream as reported, at its standard port unless it names one.
fn stream(kind: StreamKind, target: V2ipRouteTarget, standard: u16) -> V2ipStreamSource {
    if target.ip.is_unspecified() {
        return V2ipStreamSource {
            kind,
            ..V2ipStreamSource::default()
        };
    }
    V2ipStreamSource {
        kind,
        ip: target.ip,
        port: target.port_or(standard),
    }
}

/// The group at `ip` and `port`.
fn at(kind: StreamKind, ip: Ipv4Addr, port: u16) -> V2ipStreamSource {
    V2ipStreamSource { kind, ip, port }
}

impl Remote {
    /// Changes what this client reports of the unit it is
    /// ([`Config::v2ip_unit`]), such as the groups its input sends to once it
    /// starts or stops, and reports it at once when running.
    ///
    /// Refused without [`Config::v2ip_unit`], for what [`Remote::new`]
    /// refuses there, and when the unit would gain or lose its input or
    /// output, which a mesh takes as fixed. When sending fails the change is
    /// kept and sent again.
    pub fn set_v2ip_unit(&self, unit: V2ipUnit) -> Result<(), ControlError> {
        let Some(own) = &self.shared.own_unit else {
            return Err(ControlError::Unsupported("this client is no OneIP unit"));
        };
        check(&unit).map_err(ControlError::InvalidRequest)?;
        let mut description = lock(&own.description);
        let held = &description.unit;
        if held.input.is_some() != unit.input.is_some()
            || held.output.is_some() != unit.output.is_some()
        {
            return Err(ControlError::InvalidRequest(
                "a unit keeps the input and output it started with",
            ));
        }
        if *held == unit {
            return Ok(());
        }
        description.unit = unit;
        description.due = None;
        if lock(&self.shared.tx).conn().is_none() {
            return Ok(());
        }
        self.shared.describe(&mut description, Instant::now())?;
        Ok(())
    }

    /// What the output of the OneIP unit this client is plays
    /// ([`Config::v2ip_unit`]), `None` for nothing.
    pub fn v2ip_unit_route(&self) -> Option<V2ipUnitRoute> {
        let own = self.shared.own_unit.as_ref()?;
        lock(&own.description).route
    }

    /// Changes what the output plays, `None` for nothing, when a user of this
    /// client picks it rather than the mesh, and reports it at once as such
    /// when running.
    ///
    /// The unit the streams are of is looked up by their addresses where the
    /// route leaves it zero. Refused without [`Config::v2ip_unit`] or without
    /// an output. When sending fails the route is kept and sent again.
    pub fn set_v2ip_unit_route(&self, route: Option<V2ipUnitRoute>) -> Result<(), ControlError> {
        let own = self.shared.own_unit.as_ref();
        if !own.is_some_and(|own| own.bays().output) {
            return Err(ControlError::Unsupported(
                "this client is no OneIP unit with an output",
            ));
        }
        self.shared.play(route, true)?;
        Ok(())
    }
}

impl Shared {
    /// Describes this client as the unit it is, if it is one and that is due,
    /// or at once when `now_due`.
    pub(super) fn describe_own_unit(&self, now: Instant, now_due: bool) {
        let Some(own) = &self.own_unit else {
            return;
        };
        let mut description = lock(&own.description);
        if now_due || description.due.map_or(true, |due| now >= due) {
            let _ = self.describe(&mut description, now);
        } else if description.signal_asked {
            let _ = self.report_signal(&mut description);
        }
    }

    /// Does what the mesh asked of the unit this client is.
    pub(super) fn answer_unit_requests(&self, requests: Vec<UnitRequest>) {
        let Some(own) = &self.own_unit else {
            return;
        };
        for request in requests {
            match request {
                UnitRequest::Switch { video, audio } => {
                    let route = self.switched(own, video, audio);
                    self.play_as_asked(route);
                }
                UnitRequest::Play { streams, format } => {
                    let sent = [streams.video, streams.audio, streams.anc];
                    let plays = sent.iter().any(|s| !s.ip.is_unspecified());
                    self.play_as_asked(plays.then(|| V2ipUnitRoute {
                        audio_format: format,
                        ..V2ipUnitRoute::new(streams)
                    }));
                }
                UnitRequest::Streams(asked) => {
                    if self.sends_to(own, &asked) {
                        self.describe_own_unit(Instant::now(), true);
                    } else {
                        self.handler.on_v2ip_unit_streams(asked);
                    }
                }
                UnitRequest::Hide { port, hidden } => {
                    self.handler.on_v2ip_unit_hide(port, hidden);
                }
                // Reported from the timer, so a mesh that asks many times at
                // once gets one answer.
                UnitRequest::Signal => lock(&own.description).signal_asked = true,
                UnitRequest::Followed { before } => {
                    self.follow(before);
                    self.handler.on_mesh_membership(self.membership());
                }
                UnitRequest::ReportMembership => {
                    let _ = self.report_membership();
                }
            }
        }
    }

    fn play_as_asked(&self, route: Option<V2ipUnitRoute>) {
        let _ = self.play(route, false);
        self.handler.on_v2ip_unit_route(
            self.own_unit
                .as_ref()
                .and_then(|own| lock(&own.description).route),
        );
    }

    /// Whether the input already sends to exactly the groups `asked` names.
    fn sends_to(&self, own: &OwnUnit, asked: &V2ipStreamsRequest) -> bool {
        let V2ipStreamsRequest::Use { video, audio, anc } = *asked else {
            return false;
        };
        let asked = streams(&V2ipUnitInput {
            video,
            audio,
            anc,
            ..V2ipUnitInput::default()
        });
        lock(&own.description).unit.input.as_ref().map(streams) == Some(asked)
    }

    /// The route a switch to these addresses makes, which names no ports: the
    /// groups of the units that send there, or else the addresses themselves
    /// at the standard ports. Without a video address the picture stays, and
    /// without an audio address the sound is the video source's.
    fn switched(&self, own: &OwnUnit, video: Ipv4Addr, audio: Ipv4Addr) -> Option<V2ipUnitRoute> {
        if video.is_unspecified() && audio.is_unspecified() {
            return None;
        }
        let mut route = if video.is_unspecified() {
            lock(&own.description).route.unwrap_or_default()
        } else {
            V2ipUnitRoute::new(self.streams_at(own, video, false).unwrap_or_else(|| {
                V2ipStreamSources {
                    video: at(StreamKind::Video, video, V2IP_PORT_VIDEO),
                    anc: at(StreamKind::Anc, video, V2IP_PORT_ANC),
                    ..V2ipStreamSources::default()
                }
            }))
        };
        if !audio.is_unspecified() {
            let source = self.streams_at(own, audio, true);
            route.audio_format = None;
            route.audio_source = source.map(|s| s.uid).unwrap_or_default();
            route.streams.audio = source
                .map(|s| s.audio)
                .or_else(|| self.read(|state| state.audio_return_at(audio)))
                .map_or(at(StreamKind::Audio, audio, V2IP_PORT_AUDIO), |s| {
                    at(StreamKind::Audio, s.ip, s.port)
                });
        }
        Some(route)
    }

    /// The streams of the unit whose input sends its video, or its audio, to
    /// `ip`, this one included.
    fn streams_at(&self, own: &OwnUnit, ip: Ipv4Addr, audio: bool) -> Option<V2ipStreamSources> {
        let mine = lock(&own.description).unit.input.as_ref().map(streams);
        mine.filter(|s| {
            if audio {
                s.audio.ip == ip
            } else {
                s.video.ip == ip
            }
        })
        .map(|s| V2ipStreamSources { uid: self.uid, ..s })
        .or_else(|| self.read(|state| state.streams_at(ip, audio)))
    }

    /// Plays `route` on the output and reports it: the whole description, for
    /// the port numbers it uses, then the route itself. `own` when this
    /// client chose it, rather than its mesh.
    fn play(&self, mut route: Option<V2ipUnitRoute>, own: bool) -> Result<(), SendError> {
        let Some(unit) = &self.own_unit else {
            return Ok(());
        };
        if let Some(route) = &mut route {
            let source = |ip: Ipv4Addr, audio| {
                (!ip.is_unspecified())
                    .then(|| self.streams_at(unit, ip, audio))
                    .flatten()
                    .map(|s| s.uid)
                    .unwrap_or_default()
            };
            if route.streams.uid.is_zero() {
                route.streams.uid = source(route.streams.video.ip, false);
            }
            if route.audio_source.is_zero() {
                route.audio_source = source(route.streams.audio.ip, true);
            }
        }
        let mut description = lock(&unit.description);
        description.set_route(route, self.uid);
        if lock(&self.tx).conn().is_none() {
            return Ok(());
        }
        self.describe(&mut description, Instant::now())?;
        let ports = description.route_ports(self.uid);
        self.send(
            &Addressee::Broadcast,
            op::MX_ROUTE,
            &build_own_route(ports, own),
        )?;
        Ok(())
    }

    /// Answers a discover: at once when it `named` this client, as no other
    /// unit answers it, or else within a few seconds.
    pub(super) fn answer_discover(&self, now: Instant, named: bool) {
        let Some(own) = &self.own_unit else {
            return;
        };
        if named {
            return self.describe_own_unit(now, true);
        }
        let at = now + jitter(ANSWER_JITTER * self.periods());
        let mut description = lock(&own.description);
        description.due = description.due.map(|due| due.min(at));
    }

    /// Sends the bays, then the streams, which bring a OneIP unit online, and
    /// then the rest: whose inputs it numbers, its configuration, the unit it
    /// plays, the mesh it follows and the signals. The description is held
    /// throughout, so an older one never goes out after a newer one.
    fn describe(&self, description: &mut Description, now: Instant) -> Result<(), SendError> {
        // Due again unless all of it went out.
        description.due = None;
        let unit = &description.unit;
        let sources = V2ipStreamSources {
            uid: self.uid,
            ..unit.input.as_ref().map(streams).unwrap_or_default()
        };
        // The first record stands for the sender's own input, so a unit
        // without one lists nothing.
        let listed = if unit.input.is_some() {
            std::slice::from_ref(&sources)
        } else {
            &[]
        };
        let to = Addressee::Broadcast;
        let bays = self.own_bays(description);
        self.send(&to, op::SYS_BAY_CONFIG, &build_own_bay_config(&bays))?;
        for frame in build_v2ip_source_frames(listed) {
            self.send(&to, op::SYS_BAY_V2IP_SOURCES, &frame)?;
        }
        for frame in build_own_input_mappings(&description.numbered) {
            self.send(&to, op::V2IP_BAY_MAPPINGS, &frame)?;
        }
        let route = description.route.as_ref();
        self.send(
            &to,
            op::V2IP_DEVICE_CFG,
            &build_own_v2ip_config(&sources, route),
        )?;
        if unit.output.is_some() {
            let played = route.map(|r| r.streams.uid).unwrap_or_default();
            self.send(&to, op::V2IP_LINK_REMOTE, played.as_bytes())?;
        }
        self.report_membership()?;
        self.report_signal(description)?;
        description.due = Some(now + (REPEAT + jitter(REPEAT_JITTER)) * self.periods());
        Ok(())
    }

    fn own_bays<'a>(&self, description: &'a Description) -> Vec<OwnBay<'a>> {
        let unit = &description.unit;
        let input = unit.input.iter().map(|i| OwnBay::Input {
            name: &i.name,
            signal: i.signal.as_ref(),
            hidden: i.hidden,
        });
        let route = description.route_ports(self.uid);
        let output = unit.output.iter().map(|o| OwnBay::Output {
            name: &o.name,
            signal: o.signal.as_ref(),
            hidden: o.hidden,
            plays: description.route.is_some(),
            route,
        });
        input.chain(output).collect()
    }

    /// Reports the state of every bay, then the signal on each.
    fn report_signal(&self, description: &mut Description) -> Result<(), SendError> {
        let to = Addressee::Broadcast;
        let bays = self.own_bays(description);
        self.send(&to, op::BAY_STATUS, &build_own_bay_status(&bays))?;
        for bay in &bays {
            self.send(&to, op::BAY_SIGNAL_STATUS, &build_own_signal(bay))?;
        }
        description.signal_asked = false;
        Ok(())
    }

    /// How many times over a mesh of this size stretches its periods.
    fn periods(&self) -> u32 {
        let units = self.read(|state| state.devices.len()) + 1;
        units.div_ceil(UNITS_PER_PERIOD) as u32
    }
}
