// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The device registry and everything reachable from it.
//!
//! State is addressed by identifier rather than by reference: a device is a
//! [`DeviceUid`] and a bay a [`BayUid`]. A cyclic pointer graph is the shape
//! this naturally wants, and neither Rust's borrow rules nor a C ABI can carry
//! one; the same identifiers serve both.
//!
//! Every mutator takes the event queue it appends to. The queue is drained
//! after the state lock is released, so an event handler may call back into
//! the library.

mod bay;
mod controller;
mod device;
mod links;
mod metadata;
mod tree;

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::net::Ipv4Addr;
use std::time::Duration;
use std::time::Instant;

use crate::event::Event;
use crate::types::{
    MacAddress, MeshBays, MeshConfig, OsdSyncRequest, V2ipAudioFormat, V2ipStreamSource,
    V2ipStreamSources, V2ipStreamsRequest,
};
use crate::wire::{BayFeatures, BayUid, DeviceFeature, DeviceUid, LinkFeature};

pub(crate) use bay::Bay;
#[cfg(test)]
pub(crate) use device::PROXY_ANNOUNCE_WINDOW;
pub(crate) use device::{Device, HelloInfo, MeshBayChange, SdpPages, CONFIG_GRACE};
pub(crate) use links::{BayLink, BayLinks};
pub(crate) use metadata::{valid_long_name, Metadata, MetadataFrame, MetadataRefusal};
use tree::Tree;

/// How long a peer is heard before it counts towards a multicast fault, from
/// when it is first heard and, for every peer, from when this client opens
/// its endpoints: a peer's broadcast copies can arrive before its first
/// multicast frame, or before the switch forwards the group to this client.
pub(crate) const MCAST_FAULT_GRACE: Duration = Duration::from_secs(60);

/// Every device this client has heard from, and the links between their bays.
#[derive(Debug)]
pub(crate) struct State {
    /// This client's own identifier, so its own frames can be ignored.
    pub(crate) uid: DeviceUid,
    /// The identifier this client announces itself under on announce
    /// interfaces, whose frames are its own as well.
    pub(crate) announce_uid: Option<DeviceUid>,
    /// The mesh controller this client follows, zero for none: what a unit
    /// judges a write to itself against.
    pub(crate) mesh_controller: DeviceUid,
    /// The membership token that controller gave this client, zero for none.
    pub(crate) mesh_token: u32,
    /// The bays of the OneIP unit this client is, if it is one.
    pub(crate) own_bays: Option<OwnBays>,
    /// What the mesh asked of that unit, and it has not done yet.
    pub(crate) unit_requests: Vec<UnitRequest>,
    pub(crate) devices: HashMap<DeviceUid, Device>,
    pub(crate) links: BayLinks,
    /// How many frames from other senders have parsed, whatever they carried.
    pub(crate) frames_received: u64,
    /// A peer asked this client to announce itself, and it has not yet.
    pub(crate) hello_requested: bool,
    /// A peer asked this client for all it reports of itself, and it has not
    /// answered yet: `true` when it asked this client by name.
    pub(crate) description_requested: Option<bool>,
    /// A peer asked how this client's own streams are encrypted, and it has
    /// not answered yet.
    pub(crate) privacy_requested: bool,
    /// Devices that may hold state this client never received, and have not
    /// yet been asked for it.
    pub(crate) state_requests: Vec<DeviceUid>,
    /// Overlay sync requests this client may be the one to answer: those
    /// asking for a new sync, and those naming this client as the source.
    pub(crate) osd_requests: Vec<OsdSyncRequest>,
    /// When this client last asked for an overlay sync of its own (seq 0):
    /// a sync naming it is taken from any device for 10 s after.
    pub(crate) osd_sync_asked: Option<Instant>,
    /// The syncs this client last asked settings of, as their source and
    /// seq, newest last: their settings are taken from that source.
    pub(crate) osd_settings_asked: VecDeque<(DeviceUid, u16)>,
    /// The kept settings of each unit, by that unit, as a device last sent
    /// them whole.
    pub(crate) mesh_configs: HashMap<DeviceUid, MeshConfig>,
    /// Each controller's numbering, by controller, as a device last sent it
    /// whole.
    pub(crate) mesh_bays: HashMap<DeviceUid, MeshBays>,
    /// The settings each sender is still sending, by sender.
    pub(crate) mesh_config_transfers: HashMap<DeviceUid, MeshConfigTransfer>,
    /// The port metadata this client holds, and the index it is taking.
    pub(crate) metadata: Metadata,
    /// The lister and the unit of this client's last request to replace one,
    /// until it is answered.
    pub(crate) mesh_replace_pending: Option<(DeviceUid, DeviceUid)>,
    /// When this client last asked which units it can replace.
    pub(crate) mesh_replace_queried: Option<Instant>,
    /// A dedicated controller whose `CONTROLLER_STATE` requests and data are
    /// taken though it is of no mesh of this client's: one replacing a router
    /// of it.
    pub(crate) controller_state_allowed: Option<DeviceUid>,
    /// `CONTROLLER_STATE` requests to answer, as their sender and header.
    pub(crate) controller_state_requests: Vec<(DeviceUid, crate::wire::StateHeader)>,
    /// Frame authentication, when this client runs it.
    #[cfg(feature = "auth")]
    pub(crate) auth: Option<crate::auth::Shared>,
    /// What frame authentication asked to send while a datagram was handled.
    #[cfg(feature = "auth")]
    pub(crate) auth_outbox: Vec<crate::auth::engine::Outbound>,
    /// The last datagram frame authentication passed, as it would have
    /// arrived unsigned, and whether it verified: what the mesh tap hands on.
    #[cfg(feature = "auth")]
    pub(crate) auth_passed: Option<(Vec<u8>, bool)>,
    /// Set while a frame that carries no management or controller authority
    /// is handled: every check of either then fails for its sender.
    pub(crate) authority_withheld: bool,
    /// The parts of other dedicated controllers' state being pulled.
    pub(crate) controller_pulls: Vec<controller::ControllerPull>,
    /// `CONTROLLER_STATE` requests the pulls raised, to send, as their
    /// addressee and payload.
    pub(crate) controller_asks: Vec<(DeviceUid, Vec<u8>)>,
    /// When this client last opened its endpoints, which starts every peer's
    /// [`MCAST_FAULT_GRACE`] again.
    pub(crate) endpoints_opened: Option<Instant>,
    /// Where each registered device, this client included, sits.
    tree: Tree,
    /// The source address of the last hello captured from each sender below
    /// the IP stack, and when.
    hello_sources: HashMap<DeviceUid, (MacAddress, Instant)>,
    /// A digest and arrival time of each datagram received in the last
    /// [`DUPLICATE_WINDOW`], at most [`DUPLICATE_RING`] of them.
    recent: VecDeque<(u64, Instant)>,
}

/// Which bays the OneIP unit this client is has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OwnBays {
    pub(crate) input: bool,
    pub(crate) output: bool,
}

/// Something a mesh asked of the OneIP unit this client is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum UnitRequest {
    /// Play what is sent to these addresses, both unspecified for nothing.
    Switch { video: Ipv4Addr, audio: Ipv4Addr },
    /// Play these streams, whoever sends them.
    Play {
        streams: V2ipStreamSources,
        format: Option<V2ipAudioFormat>,
    },
    /// Change the groups the input sends to.
    Streams(V2ipStreamsRequest),
    /// Hide the bay at this port, or show it again.
    Hide { port: u16, hidden: bool },
    /// Report the signal on every bay.
    Signal,
    /// The controller followed changed from `before`, or its token did.
    Followed { before: DeviceUid },
    /// Report the controller followed again.
    ReportMembership,
}

/// The settings of one unit a sender is part way through sending: every
/// frame names the same kind, unit, length and crc32, and brings the bytes
/// that follow the ones already here.
#[derive(Debug)]
pub(crate) struct MeshConfigTransfer {
    pub(crate) kind: u8,
    pub(crate) flags: u8,
    pub(crate) subject: DeviceUid,
    pub(crate) total: u16,
    pub(crate) crc: u32,
    pub(crate) bytes: Vec<u8>,
}

/// How long a datagram identical to one already received counts as its
/// second copy. Short, because a key press carries nothing that tells two
/// presses apart.
const DUPLICATE_WINDOW: Duration = Duration::from_millis(100);

/// How long the captured source address of a hello waits for the hello's UDP
/// copy to register its sender.
const HELLO_SOURCE_PENDING: Duration = Duration::from_secs(10);

/// How many recent datagrams the duplicate check compares against.
const DUPLICATE_RING: usize = 64;

impl State {
    pub(crate) fn new(uid: DeviceUid) -> Self {
        Self {
            uid,
            announce_uid: None,
            mesh_controller: DeviceUid::ZERO,
            mesh_token: 0,
            own_bays: None,
            unit_requests: Vec::new(),
            devices: HashMap::new(),
            links: BayLinks::default(),
            frames_received: 0,
            hello_requested: false,
            description_requested: None,
            privacy_requested: false,
            state_requests: Vec::new(),
            osd_requests: Vec::new(),
            osd_sync_asked: None,
            osd_settings_asked: VecDeque::new(),
            mesh_configs: HashMap::new(),
            mesh_bays: HashMap::new(),
            mesh_config_transfers: HashMap::new(),
            metadata: Metadata::default(),
            mesh_replace_pending: None,
            mesh_replace_queried: None,
            controller_state_allowed: None,
            controller_state_requests: Vec::new(),
            #[cfg(feature = "auth")]
            auth: None,
            #[cfg(feature = "auth")]
            auth_outbox: Vec::new(),
            #[cfg(feature = "auth")]
            auth_passed: None,
            authority_withheld: false,
            controller_pulls: Vec::new(),
            controller_asks: Vec::new(),
            endpoints_opened: None,
            tree: Tree::new(uid),
            hello_sources: HashMap::new(),
            recent: VecDeque::with_capacity(DUPLICATE_RING),
        }
    }

    /// Whether `data` repeats a datagram received within
    /// [`DUPLICATE_WINDOW`] of `now`, recording it when it does not.
    ///
    /// A frame sent to both endpoints arrives once by each, and the first
    /// copy is the one acted on.
    pub(crate) fn is_duplicate(&mut self, data: &[u8], now: Instant) -> bool {
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let digest = hasher.finish();
        self.recent
            .retain(|(_, at)| now.saturating_duration_since(*at) < DUPLICATE_WINDOW);
        if self.recent.iter().any(|(d, _)| *d == digest) {
            return true;
        }
        if self.recent.len() == DUPLICATE_RING {
            self.recent.pop_front();
        }
        self.recent.push_back((digest, now));
        false
    }

    /// Whether some peer has to be reached by broadcast as well: it has not
    /// been heard by multicast within the path window, or it reports a
    /// multicast fault. Every registered peer counts, one gone silent
    /// included, as a unit judges by every peer it knows.
    pub(crate) fn needs_broadcast(&self, now: Instant) -> bool {
        self.peers().any(|d| {
            d.broadcast_only(now) || d.hello.features.has(DeviceFeature::STATUS_MCAST_FAULT)
        })
    }

    /// Whether this client has a multicast fault: a peer, not about to
    /// reboot and past its [`MCAST_FAULT_GRACE`], is heard by broadcast but
    /// not by multicast.
    pub(crate) fn multicast_fault(&self, now: Instant) -> bool {
        let opened = self.endpoints_opened;
        self.peers().any(|d| {
            let since = opened.map_or(d.first_seen, |at| at.max(d.first_seen));
            now.saturating_duration_since(since) >= MCAST_FAULT_GRACE
                && !d.hello.features.has(DeviceFeature::STATUS_REBOOT)
                && d.broadcast_only(now)
                && d.heard_broadcast_lately(now)
        })
    }

    fn peers(&self) -> impl Iterator<Item = &Device> + '_ {
        let own = self.uid;
        self.devices.values().filter(move |d| d.uid != own)
    }

    /// Whether `sender` is management to this client, as a unit judges it
    /// against its own stored controller: that controller, or a management
    /// application.
    pub(crate) fn manages_this_client(&self, sender: DeviceUid) -> bool {
        if self.authority_withheld {
            return false;
        }
        sender == self.mesh_controller
            || self
                .device(sender)
                .is_some_and(|d| d.hello.features.has(DeviceFeature::MANAGER))
    }

    /// The newest stamp this client takes: the version it announces.
    pub(crate) fn ceiling(&self) -> u16 {
        #[cfg(feature = "auth")]
        if self.auth.is_some() {
            return crate::auth::msg::AUTH_PROTOCOL;
        }
        crate::wire::PROTOCOL_VERSION
    }

    pub(crate) fn device(&self, uid: DeviceUid) -> Option<&Device> {
        self.devices.get(&uid)
    }

    pub(crate) fn device_mut(&mut self, uid: DeviceUid) -> Option<&mut Device> {
        self.devices.get_mut(&uid)
    }

    pub(crate) fn device_by_serial(&self, serial: &str) -> Option<&Device> {
        self.devices.values().find(|d| d.hello.serial == serial)
    }

    pub(crate) fn bay(&self, uid: BayUid) -> Option<&Bay> {
        self.device(uid.device)?.bay(uid.port)
    }

    pub(crate) fn bay_mut(&mut self, uid: BayUid) -> Option<&mut Bay> {
        self.device_mut(uid.device)?.bay_mut(uid.port)
    }

    /// The bay a mesh bay stands for: bay 0 in the same direction on the unit
    /// it maps to, once that unit has reported it. `None` for a bay that is
    /// not a mesh bay.
    pub(crate) fn mesh_owner(&self, bay: &Bay) -> Option<&Bay> {
        if !bay.is_v2ip_remote() {
            return None;
        }
        self.device(bay.v2ip_uid)?.local_bay(bay.is_input())
    }

    /// What describes `bay`: the bay a mesh bay stands for, or `bay` itself.
    pub(crate) fn described<'a>(&'a self, bay: &'a Bay) -> &'a Bay {
        self.mesh_owner(bay).unwrap_or(bay)
    }

    /// The input bay on `device` carrying the given user-assigned name.
    ///
    /// Inputs only, and hidden ones are skipped: this resolves the name a
    /// picker shows, and a picker does not offer what it does not list.
    pub(crate) fn input_by_user_name<'a>(
        &'a self,
        device: &'a Device,
        name: &str,
    ) -> Option<&'a Bay> {
        device.bays.values().filter(|b| b.is_input()).find(|b| {
            let d = self.described(b);
            d.hidden != Some(true) && d.user_name() == name
        })
    }

    /// The inputs `output` can show, or with `audio` those it can play: see
    /// [`Remote::available_audio_sources`](crate::Remote::available_audio_sources).
    pub(crate) fn available_sources(&self, output: BayUid, audio: bool) -> Vec<BayUid> {
        let mut found = Vec::new();
        self.add_available_sources(output, audio, &mut Vec::new(), &mut found);
        found
    }

    /// Adds to `found` what `output` can take. `visited` holds the outputs
    /// already followed, as links between units can form a loop.
    fn add_available_sources(
        &self,
        output: BayUid,
        audio: bool,
        visited: &mut Vec<BayUid>,
        found: &mut Vec<BayUid>,
    ) {
        if visited.contains(&output) || !self.bay(output).is_some_and(Bay::is_output) {
            return;
        }
        visited.push(output);
        let Some(device) = self.device(output.device) else {
            return;
        };
        for input in device.bays.values().filter(|b| b.is_input()) {
            let described = self.described(input);
            if described.hidden == Some(true) || !audio && described.is_audio() {
                continue;
            }
            if audio {
                if let Some(linked) = self.audio_linked_bay(described) {
                    self.add_available_sources(linked, audio, visited, found);
                }
            }
            if !found.contains(&input.uid()) {
                found.push(input.uid());
            }
        }
    }

    /// The bay whose audio endpoint `bay`'s is linked to.
    fn audio_linked_bay(&self, bay: &Bay) -> Option<BayUid> {
        let endpoint = self
            .device(bay.uid().device)?
            .audio
            .as_ref()?
            .get(bay.audio_endpoint?)?;
        let linked = endpoint.linked_endpoint?;
        self.device(endpoint.linked_device)?
            .bays
            .values()
            .find(|b| b.audio_endpoint == Some(linked))
            .map(Bay::uid)
    }

    /// Repeats each change to a unit's own bay 0 for the mesh bays standing
    /// for it, which describe themselves through it.
    ///
    /// A request that arrived on the bay, such as a key press, concerns the
    /// bay it arrived on and is not repeated.
    pub(crate) fn mirror_mesh_events(&self, ev: &mut Vec<Event>) {
        let mut mirrored = Vec::new();
        for event in ev.iter() {
            let Some(uid) = event.mirrored_bay() else {
                continue;
            };
            for device in self.devices.values() {
                for bay in device.bays.values() {
                    if self.mesh_owner(bay).is_some_and(|o| o.uid() == uid) {
                        mirrored.push(event.for_bay(bay.uid()));
                    }
                }
            }
        }
        ev.extend(mirrored);
    }

    /// The bay a link record names: a device serial and a port name.
    pub(crate) fn bay_by_serial_and_name(&self, serial: &str, port_name: &str) -> Option<BayUid> {
        Some(self.device_by_serial(serial)?.bay_by_name(port_name)?.uid())
    }

    /// The source bay advertising the given multicast group.
    ///
    /// A OneIP sink names its route by group address, so this is what turns a
    /// stream subscription back into the bay producing it.
    pub(crate) fn bay_by_stream_ip(&self, ip: Ipv4Addr, audio: bool) -> Option<BayUid> {
        self.source_at(ip, audio).map(|(bay, _)| bay)
    }

    /// The streams of the unit whose input sends to `ip`, as
    /// [`State::bay_by_stream_ip`] finds it.
    pub(crate) fn streams_at(&self, ip: Ipv4Addr, audio: bool) -> Option<V2ipStreamSources> {
        self.source_at(ip, audio)
            .map(|(bay, streams)| V2ipStreamSources {
                uid: bay.device,
                ..*streams
            })
    }

    fn source_at(&self, ip: Ipv4Addr, audio: bool) -> Option<(BayUid, &V2ipStreamSources)> {
        self.devices.values().find_map(|device| {
            let input = device.first_input()?;
            let source = device.v2ip_source_for(input)?;
            let stream = if audio { source.audio } else { source.video };
            (stream.ip == ip).then(|| (self.described(input).uid(), source))
        })
    }

    /// The audio return an output sends to `ip`.
    pub(crate) fn audio_return_at(&self, ip: Ipv4Addr) -> Option<V2ipStreamSource> {
        self.devices
            .values()
            .filter_map(|device| device.v2ip_details)
            .map(|details| details.arc)
            .find(|arc| arc.ip == ip && arc.is_valid())
    }

    /// The cross-device identity the link registry keys a bay by.
    pub(crate) fn link_key(&self, uid: BayUid) -> Option<BayUid> {
        let device = self.device(uid.device)?;
        Some(device.link_key(device.bay(uid.port)?))
    }

    /// The bay on another device that this bay's link record names, once that
    /// bay has been discovered.
    ///
    /// Only this bay's own half of the link is needed. The far half decides
    /// what media the link carries, because that is read from both ends'
    /// features, but the far bay is addressable as soon as it is known.
    pub(crate) fn linked_bay(&self, uid: BayUid) -> Option<BayUid> {
        let link = self.link_record(uid)?;
        self.bay_by_serial_and_name(&link.linked_serial, &link.linked_bay)
    }

    /// This bay's own link record, when it names a far end, whether or not
    /// that end has been discovered.
    pub(crate) fn link_record(&self, uid: BayUid) -> Option<&BayLink> {
        self.links
            .get(self.link_key(uid)?)
            .filter(|link| link.is_configured())
    }

    /// The bay carrying the volume for `uid`, which is `uid` itself unless the
    /// mesh put its volume control on another device.
    ///
    /// A OneIP output wired to an amplifier zone has no volume of its own: the
    /// link is how the mesh says the zone is what that output's volume means.
    /// Reads and commands both resolve through this, so addressing the output
    /// reaches the amplifier the installer wired it to.
    pub(crate) fn volume_bay(&self, uid: BayUid) -> BayUid {
        if self.bay(uid).is_some_and(Bay::has_volume_control) {
            return uid;
        }
        match self.linked_bay(uid) {
            Some(far) if self.bay(far).is_some_and(Bay::has_volume_control) => far,
            _ => uid,
        }
    }

    /// Registers or refreshes a device from a hello frame.
    pub(crate) fn apply_hello(
        &mut self,
        uid: DeviceUid,
        hello: HelloInfo,
        now: Instant,
        ev: &mut Vec<Event>,
    ) {
        let tree = &mut self.tree;
        self.devices
            .entry(uid)
            .or_insert_with(|| {
                tree.add(uid);
                Device::new(uid, hello.clone(), now)
            })
            .apply_hello(hello, now, ev);
    }

    /// Every device and this client, in the order a unit lists them: depth
    /// first, a parent before its children, with how deep each sits.
    pub(crate) fn device_tree(&self) -> Vec<(DeviceUid, usize)> {
        self.tree.walk()
    }

    /// Reshapes the tree by a topology list `sender` reported, as a unit does
    /// with one differing from the last.
    pub(crate) fn apply_topology(&mut self, sender: DeviceUid, listed: &[DeviceUid]) {
        self.tree.apply_topology(sender, listed);
    }

    /// Every device, in the order a unit lists them, this client left out.
    pub(crate) fn devices_in_order(&self) -> Vec<DeviceUid> {
        let own = self.uid;
        self.tree
            .walk()
            .into_iter()
            .map(|(uid, _)| uid)
            .filter(|&uid| uid != own)
            .collect()
    }

    /// Forgets every device silent long enough for a unit to forget it, with
    /// the links it reported and the source address of its hellos, as of
    /// `now`.
    pub(crate) fn forget_silent(&mut self, now: Instant, ev: &mut Vec<Event>) {
        let silent: Vec<DeviceUid> = self
            .devices
            .values()
            .filter(|d| d.is_forgotten(now))
            .map(|d| d.uid)
            .collect();
        for device in silent {
            self.devices.remove(&device);
            self.tree.remove(device);
            self.links.forget_device(device);
            ev.push(Event::DeviceUnregistered { device });
        }
        // A capture of a hello no device was registered by within the window
        // came from a sender this client does not take hellos from, or from
        // one just forgotten, whose last hello is older than that.
        let devices = &self.devices;
        self.hello_sources.retain(|uid, (_, at)| {
            devices.contains_key(uid) || now.saturating_duration_since(*at) < HELLO_SOURCE_PENDING
        });
    }

    /// Records the source address a hello from `uid` was captured with.
    ///
    /// The capture and the UDP copy of the hello arrive by different paths in
    /// either order, so one for a sender not registered yet is kept for
    /// [`HELLO_SOURCE_PENDING`].
    pub(crate) fn note_hello_source(&mut self, uid: DeviceUid, mac: MacAddress, now: Instant) {
        self.hello_sources.insert(uid, (mac, now));
    }

    /// The source address of the last hello captured from `uid`.
    pub(crate) fn hello_source(&self, uid: DeviceUid) -> Option<MacAddress> {
        self.hello_sources.get(&uid).map(|(mac, _)| *mac)
    }

    /// Records the link one bay reports, announcing it to both ends.
    ///
    /// A device reports only its own half of a link. The two halves are
    /// matched by each naming the other's serial and port name, and a link
    /// counts as connected only once both halves agree - which is what decides
    /// the media a link carries, since that is read from the two bays'
    /// features.
    pub(crate) fn update_link(
        &mut self,
        origin: BayUid,
        linked_serial: String,
        linked_bay: String,
        features: u32,
        ev: &mut Vec<Event>,
    ) {
        let Some(key) = self.link_key(origin) else {
            return;
        };
        let Some((origin_serial, origin_bay_name)) = self.bay_identity(origin) else {
            return;
        };
        let new = BayLink {
            linked_serial,
            linked_bay,
            features,
        };

        if let Some(old) = self.links.get(key) {
            // A repeat of the same record is the device re-sending its
            // configuration, not a change.
            if old == &new {
                return;
            }
            if old.is_configured() {
                let old_serial = old.linked_serial.clone();
                let far = self.bay_by_serial_and_name(&old_serial, &old.linked_bay.clone());
                ev.push(Event::BayUnlinked {
                    bay: origin,
                    linked_serial: old_serial,
                    bay_name: origin_bay_name.clone(),
                });
                if let Some(far) = far {
                    ev.push(Event::BayUnlinked {
                        bay: far,
                        linked_serial: origin_serial.clone(),
                        bay_name: origin_bay_name.clone(),
                    });
                }
            }
        }

        self.links.insert(key, new.clone());
        if !new.is_configured() {
            return;
        }
        let far = self.bay_by_serial_and_name(&new.linked_serial, &new.linked_bay);
        let features = self.link_features(origin, far);
        ev.push(Event::BayLinked {
            bay: origin,
            linked_serial: new.linked_serial.clone(),
            bay_name: origin_bay_name.clone(),
            features,
        });
        if let Some(far) = far {
            ev.push(Event::BayLinked {
                bay: far,
                linked_serial: origin_serial,
                bay_name: origin_bay_name,
                features,
            });
        }
    }

    /// The serial of a bay's device and the bay's own port name.
    fn bay_identity(&self, uid: BayUid) -> Option<(String, String)> {
        let device = self.device(uid.device)?;
        let bay = device.bay(uid.port)?;
        Some((device.serial().to_owned(), bay.port_name.clone()))
    }

    /// The media a link carries, which is the pairing of the two bays'
    /// connectors and is empty until both ends name each other.
    fn link_features(&self, origin: BayUid, far: Option<BayUid>) -> LinkFeature {
        let Some(far) = far else {
            return LinkFeature::NONE;
        };
        if !self.link_is_connected(origin, far) {
            return LinkFeature::NONE;
        }
        let (Some(left), Some(right)) = (self.bay(origin), self.bay(far)) else {
            return LinkFeature::NONE;
        };
        let (left, right) = (left.features, right.features);
        let mut rv = LinkFeature::NONE;
        let pairs = [
            (
                BayFeatures::HDMI_OUT,
                BayFeatures::HDMI_IN,
                LinkFeature::VIDEO_HDMI,
            ),
            (
                BayFeatures::AUDIO_DIG_OUT,
                BayFeatures::AUDIO_DIG_IN,
                LinkFeature::AUDIO_OPTICAL,
            ),
            (
                BayFeatures::AUDIO_ANA_OUT,
                BayFeatures::AUDIO_ANA_IN,
                LinkFeature::AUDIO_ANALOG,
            ),
            (BayFeatures::IR_OUT, BayFeatures::IR_IN, LinkFeature::IR),
            (BayFeatures::RC_OUT, BayFeatures::RC_IN, LinkFeature::RC),
        ];
        for (out, into, feature) in pairs {
            if (left.has(out) && right.has(into)) || (left.has(into) && right.has(out)) {
                rv |= feature;
            }
        }
        rv
    }

    /// Whether the far bay's own link record names the origin back.
    fn link_is_connected(&self, origin: BayUid, far: BayUid) -> bool {
        let Some(far_key) = self.link_key(far) else {
            return false;
        };
        let Some(far_link) = self.links.get(far_key) else {
            return false;
        };
        let Some((origin_serial, origin_bay_name)) = self.bay_identity(origin) else {
            return false;
        };
        far_link.is_configured()
            && far_link.linked_serial == origin_serial
            && far_link.linked_bay == origin_bay_name
    }
}
