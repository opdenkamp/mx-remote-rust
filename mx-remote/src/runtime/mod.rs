// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The running client: the socket, the two threads that drive it, and the
//! read surface over what they discover.

#[cfg(feature = "auth")]
mod auth;
mod control;
mod controller;
mod info;
mod logo_server;
mod membership;
mod mesh;
mod metadata;
mod osd;
mod own_unit;
mod preview;
mod privacy;
#[cfg(feature = "proxy")]
mod proxy;
mod relay;
mod schedule;

#[cfg(all(test, feature = "auth"))]
mod auth_tests;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod controller_tests;
#[cfg(test)]
mod own_unit_mesh_tests;
#[cfg(test)]
mod own_unit_tests;
#[cfg(test)]
mod privacy_tests;
#[cfg(test)]
mod tests;

// The reuseport check reads a Linux socket option, and pinning an addressless
// interface is Linux-only, so the whole file is.
#[cfg(all(test, target_os = "linux"))]
mod socket;

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::event::{Event, EventHandler};
use crate::rx::{hello_source, process_frame_on};
use crate::state::{Device, State, CONFIG_GRACE};
use crate::types::*;
use crate::wire::{
    build_controller_hello, build_hello, op, Addressee, Announcer, BayUid, Capture, Conn,
    DeviceFeature, DeviceUid, FirmwareType, Opcode, Path, Reach, SendError, Tx, V2ipFpgaFeature,
    MULTICAST_IP, MULTICAST_PORT, VERSION,
};

#[cfg(feature = "auth")]
pub use auth::{
    AuthFrame, AuthJoin, AuthPeer, AuthResend, AuthStatus, CarryPage, KeyControllerState,
};
pub use control::ControlError;
pub use info::{BayInfo, BayLinkRecord, DeviceInfo, DeviceTreeEntry};
use osd::OsdSender;
pub use own_unit::{V2ipUnit, V2ipUnitInput, V2ipUnitOutput};
pub use preview::{
    V2ipPreview, V2ipPreviewFrame, V2ipPreviewFrames, V2ipPreviewState, V2IP_PREVIEW_IDLE,
};
#[cfg(feature = "proxy")]
pub use proxy::{
    ProxyAes67Output, ProxyAes67OutputState, ProxyConfig, ProxyJoinStatus, ProxyMeshPreset,
    ProxyPairStatus, ProxyPresetStatus, ProxyResult,
};
use schedule::Schedule;

/// The name this client advertises when the caller sets none.
const DEFAULT_NAME: &str = "MXR Rust";

/// The serial this client advertises when the caller sets none.
///
/// A client is not a unit with a serial number, but the field is fixed-width
/// and every device fills it, so it carries a constant rather than a blank.
const CLIENT_SERIAL: &str = "P9SN00000000";

/// The file the client's identifier is kept in, under the user's home
/// directory. The identifier has to survive a restart, or every peer would see
/// each run as a new client.
const UID_FILE: &str = ".mxr-uid";

/// Largest datagram the receive buffer accepts.
const RECV_BUFFER: usize = 65535;

/// How often the background thread re-examines the network.
const PROBE_TICK: Duration = Duration::from_secs(1);

/// How often that thread looks up from waiting to see whether it should stop.
const SHUTDOWN_POLL: Duration = Duration::from_millis(50);

/// Longest a unit leaves its hello off the broadcast endpoint.
const HELLO_BROADCAST: Duration = Duration::from_secs(30);

/// How often a dedicated controller sends its `CONTROLLER_STATE` hello, right
/// after a hello to every unit.
const CONTROLLER_HELLO_EVERY: Duration = Duration::from_secs(10);

/// Whether a hello at `now` goes to the broadcast endpoint whatever peers
/// need: the first since the sockets opened, or [`HELLO_BROADCAST`] or more
/// after the last one there.
fn hello_due_on_broadcast(last: Option<Instant>, now: Instant) -> bool {
    last.map_or(true, |last| {
        now.saturating_duration_since(last) >= HELLO_BROADCAST
    })
}

/// The features of the hello on an interface this client only announces
/// itself on ([`Config::announce_interfaces`]): this client's own, less each
/// that a unit there acts on, and each that tells the mesh's state or
/// health.
///
/// Acted on by a unit hearing it from a device outside its mesh:
/// - [`MANAGER`](DeviceFeature::MANAGER): a unit takes a promotion to
///   controller from a manager, as from its own controller.
/// - [`MESH_MASTER`](DeviceFeature::MESH_MASTER): a unit joining a mesh joins
///   the sender of a hello with it.
/// - [`OSD_SYNC`](DeviceFeature::OSD_SYNC): a source sends its overlay syncs
///   to every device with it, in whatever mesh.
/// - [`STATUS_MCAST_FAULT`](DeviceFeature::STATUS_MCAST_FAULT): every unit
///   hearing it sends each frame to both endpoints.
/// - [`V2IP_SOURCE`](DeviceFeature::V2IP_SOURCE),
///   [`V2IP_SINK`](DeviceFeature::V2IP_SINK) and
///   [`VIDEO_ROUTING`](DeviceFeature::VIDEO_ROUTING): a unit asks a device
///   with them for its bays, which are not reported there.
///
/// The mesh's state, which nothing there is entitled to:
/// [`SETUP_COMPLETED`](DeviceFeature::SETUP_COMPLETED),
/// [`MESH`](DeviceFeature::MESH), the pending notification, warning and
/// error, [`STATUS_CRASHED`](DeviceFeature::STATUS_CRASHED),
/// [`STATUS_UPGRADING`](DeviceFeature::STATUS_UPGRADING) and
/// [`BOOT_BIT`](DeviceFeature::BOOT_BIT).
///
/// [`MESH_MEMBER`](DeviceFeature::MESH_MEMBER) stays: without it a unit takes
/// this client for a unit free to join its mesh.
/// [`STATUS_REBOOT`](DeviceFeature::STATUS_REBOOT) and
/// [`BOOTING`](DeviceFeature::BOOTING) stay, so a client there holds off
/// while this one restarts.
fn announced_only(features: DeviceFeature) -> DeviceFeature {
    let acted_on = DeviceFeature::MANAGER
        | DeviceFeature::V2IP_SOURCE
        | DeviceFeature::V2IP_SINK
        | DeviceFeature::VIDEO_ROUTING
        | DeviceFeature::MESH_MASTER
        | DeviceFeature::OSD_SYNC
        | DeviceFeature::STATUS_MCAST_FAULT;
    let mesh_state = DeviceFeature::SETUP_COMPLETED
        | DeviceFeature::MESH
        | DeviceFeature::STATUS_NOTIFY
        | DeviceFeature::STATUS_WARNING
        | DeviceFeature::STATUS_ERROR
        | DeviceFeature::STATUS_CRASHED
        | DeviceFeature::STATUS_UPGRADING
        | DeviceFeature::BOOT_BIT;
    DeviceFeature::from_bits(features.bits() & !(acted_on | mesh_state).bits())
}

/// Shortest gap between two discovers to every device.
///
/// Every unit answers one with everything it holds, so each costs the whole
/// mesh's state, and a unit merges only the discovers that arrive while its
/// answer is pending.
const DISCOVER_INTERVAL: Duration = Duration::from_secs(60);

/// Shortest gap between two discovers asking one device for what it still
/// owes.
const OWED_ASK_INTERVAL: Duration = Duration::from_secs(60);

/// How many times a device is asked for what it still owes.
///
/// Every unit broadcasts everything it holds every five minutes unasked, so a
/// device still owing something after these asks is described by that.
const OWED_ASK_LIMIT: u8 = 3;

/// How long a discover to every device stands in for asking any one of them.
///
/// Each device answers it with everything it holds, after a jitter of up to a
/// few seconds, so asking one again inside this window repeats an answer
/// already on its way.
const DISCOVER_COVERS: Duration = Duration::from_secs(60);

/// How a [`Remote`] finds the network.
///
/// A client always runs both endpoints a unit has: the discovery group
/// 224.8.8.8 on 8812, and the subnet broadcast address on 8811, on the
/// interface the host picks unless one is selected, which is the right answer
/// on a single-homed machine and arbitrary on any other.
///
/// It picks each frame's endpoints as a unit does. A frame for every unit at
/// once goes to both, and the hello does at least every 30 seconds. A frame
/// meant for one device alone, such as a ping, goes by the endpoint that
/// device is heard by. Every other frame goes to the group, and to the
/// broadcast address as well while some peer has not been heard by multicast
/// for two minutes or reports a multicast fault. A peer heard only by
/// broadcast in that time has this client announce a multicast fault, which
/// lies on the path from that peer, not necessarily here. A datagram arriving
/// by both endpoints within 100ms is acted on once.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Config {
    /// For tests and development only: replaces both endpoints with one on
    /// this address, so a test runs on a scratch group rather than a live
    /// network. A production client leaves it unset, and always runs both
    /// endpoints a unit has.
    pub target_ip: Option<Ipv4Addr>,
    /// For tests and development only: the port of the one endpoint
    /// [`Config::target_ip`] opens, 8812 when unset. Ignored without it.
    pub port: Option<u16>,
    /// Selects the interface by address.
    ///
    /// It becomes both the multicast egress interface and the membership
    /// interface, so it decides which NIC frames leave by and which one they
    /// are accepted on. Getting it wrong on a multi-homed host is one-sided:
    /// periodic broadcasts still arrive, so discovery looks healthy while
    /// every request this client sends leaves by the wrong NIC and is never
    /// answered.
    ///
    /// On Linux, a selected interface is the only one datagrams and
    /// [`Config::capture_hello_mac`] frames are taken from, so a device
    /// reachable only by another interface stays unknown. Elsewhere,
    /// broadcasts on every interface still arrive. [`Remote::start`] fails
    /// when no interface holds the address.
    pub local_ip: Option<Ipv4Addr>,
    /// Selects the interface by name, taking precedence over
    /// [`Config::local_ip`], and confining what is taken as it does.
    ///
    /// An interface with no address of its own - a tagged VLAN - can only be
    /// named this way, and only on Linux. Broadcasts then go to
    /// 255.255.255.255 by that interface. The host does not know the subnet's
    /// broadcast address there, so of what units send it takes the multicast
    /// alone.
    pub interface: Option<String>,
    /// Interfaces, by name, this client only announces itself on: each hello
    /// goes there to both endpoints a unit has, from a socket that is never
    /// read. Nothing arriving there is taken.
    ///
    /// The `CONTROLLER_STATE` hello of a [`Config::dedicated_controller`] does
    /// not go there: a unit hearing it takes this controller as online and
    /// refuses every other controller's promotion, though this client can
    /// never answer it there.
    ///
    /// The hello there leaves out every feature a unit acts on
    /// ([`MANAGER`](DeviceFeature::MANAGER),
    /// [`MESH_MASTER`](DeviceFeature::MESH_MASTER),
    /// [`OSD_SYNC`](DeviceFeature::OSD_SYNC),
    /// [`STATUS_MCAST_FAULT`](DeviceFeature::STATUS_MCAST_FAULT), and those
    /// of a [`Config::v2ip_unit`]) and every one telling the mesh's state or
    /// health, keeping
    /// [`MESH_MEMBER`](DeviceFeature::MESH_MEMBER),
    /// [`STATUS_REBOOT`](DeviceFeature::STATUS_REBOOT) and
    /// [`BOOTING`](DeviceFeature::BOOTING).
    ///
    /// They carry [`Config::announce_uid`] when it is set.
    ///
    /// Each follows its interface's current address and is skipped while it
    /// has none. Naming the selected interface sends each hello there twice.
    /// [`Remote::set_announce_interfaces`] changes them while running.
    pub announce_interfaces: Vec<String>,
    /// The name this client advertises: 16 characters of Latin-1, a longer
    /// one cut there and a character with no printable Latin-1 byte sent as
    /// `?`. Unset means `MXR Rust`.
    pub name: Option<String>,
    /// The serial number this client advertises, at most 15 bytes. Unset
    /// means `P9SN00000000`.
    ///
    /// A unit takes every other serial starting `P9SN0000` as a default
    /// serial, which [`Config::mesh_device`] must not announce.
    pub serial: Option<String>,
    /// The firmware version this client advertises. Unset means this
    /// library's version.
    pub version: Option<String>,
    /// This client's identifier. Unset loads it from
    /// [`Config::uid_path`], generating and storing one on first run.
    pub uid: Option<DeviceUid>,
    /// Where the identifier is kept. Unset means `.mxr-uid` in the user's home
    /// directory.
    pub uid_path: Option<PathBuf>,
    /// The identifier this client announces itself under on
    /// [`Config::announce_interfaces`], in place of its own. Unset announces
    /// its own there too. Keeping it is the caller's; zero is refused.
    ///
    /// A unit that heard this client on the mesh and was moved to an
    /// announce interface keeps its record of this client, the dedicated
    /// controller's included, for as long as it hears that identifier. Under
    /// another one there, the record expires and the unit takes a promotion
    /// from another controller.
    ///
    /// A frame received under it is taken as this client's own.
    pub announce_uid: Option<DeviceUid>,
    /// The TCP port units fetch an overlay sync's logo images from. Unset
    /// picks a free one when the first sync with images is sent.
    ///
    /// It listens on the selected interface's address, or on every address
    /// when none is selected. No unit can fetch them by a selected interface
    /// that has no address, so then it listens on loopback alone.
    pub logo_port: Option<u16>,
    /// Announce this client as a mesh device rather than a management
    /// application.
    ///
    /// A mesh device announces mesh support instead of management, which is
    /// what a mesh takes as a member and can hand its controller role to.
    /// Units then take writes from it only while they follow it as their
    /// controller.
    ///
    /// Units count a mesh device without bays as a member only when its
    /// [`Config::serial`] is not a default one: `P9SN00000000`, or one that
    /// does not start `P9SN0000`.
    pub mesh_device: bool,
    /// Announce this client as a OneIP unit with an input, an output or both,
    /// for a mesh to list it as it lists any other: it reports the bays, the
    /// groups its input sends to and its configuration at the start, every 45
    /// to 60 s and to a discover. [`Remote::set_v2ip_unit`] changes them.
    ///
    /// Such a unit never takes the controller role, so
    /// [`Remote::set_mesh_controller`] ignores this client's own uid, and it
    /// announces mesh support only while it follows a controller.
    ///
    /// It joins the mesh of a controller that takes it in and leaves when told
    /// to, by itself, reporting it each time
    /// ([`EventHandler::on_mesh_membership`]). With mesh keys held and
    /// signing on, it takes only signed frames for that.
    ///
    /// What its controller or a management application tells the output to
    /// play it reports as its route at once
    /// ([`EventHandler::on_v2ip_unit_route`]), and new groups for the input
    /// it hands on ([`EventHandler::on_v2ip_unit_streams`]). Playing and
    /// sending are the caller's.
    ///
    /// So is a bay's name: a rename from either arrives as
    /// [`EventHandler::on_bay_name_change_requested`] with this client's own
    /// uid, the port being 0 for the input and 127 for the output, and an
    /// empty name for the default one. [`Remote::set_v2ip_unit`] with that
    /// name reports it; until then the old one stays. Hiding a bay goes the
    /// same way, through [`EventHandler::on_v2ip_unit_hide`].
    ///
    /// [`Remote::new`] refuses it without [`Config::mesh_device`], beside
    /// [`Config::dedicated_controller`], without a [`Config::serial`] of 1 to
    /// 13 characters or with a default one (`P9SN0000` or `P9SNDEV-` and what
    /// follows), and for a bay without a name of 1 to 15 characters of
    /// Latin-1, a stream to an address that is no multicast group, two
    /// streams to one group and port, or an input with only some of its
    /// streams ([`V2ipUnitInput::video`]).
    pub v2ip_unit: Option<V2ipUnit>,
    /// The mesh a [`Config::v2ip_unit`] was a member of when it last ran, as
    /// [`EventHandler::on_mesh_membership`] last gave it: a unit stays a
    /// member through a restart. [`Remote::new`] refuses one on any other
    /// client, and one naming this client itself.
    pub mesh_membership: MeshMembership,
    /// Read the source hardware address of every hello, as a unit stores it,
    /// into [`DeviceInfo::mac`].
    ///
    /// A UDP socket never sees that address, so this opens a packet socket
    /// taking a copy of every IPv4 frame on every interface, which
    /// [`Remote::start`] fails without. Linux only, and it needs
    /// `CAP_NET_RAW`. Only a hello to one of this client's own ports counts.
    /// [`EventHandler::on_hello_capture_stopped`] tells when it fails later.
    pub capture_hello_mac: bool,
    /// Announce this client as a dedicated mesh controller, one without bays
    /// of its own such as a router: right after its hello to every unit, at
    /// most every 10 s, and at once when
    /// [`Remote::set_controller_role`] or
    /// [`Remote::set_controller_parts`] changes it, it sends a
    /// `CONTROLLER_STATE` (0x58) hello, in a mesh or not. Its hello stays at
    /// the 54 bytes every unit takes. A OneIP unit at protocol 0x34 or later
    /// knows it as a dedicated controller once it has had one, and then takes
    /// the controller role from none while one it follows is online.
    pub dedicated_controller: bool,
    /// Take overlay syncs (0x53) as a unit does: the hello announces
    /// [`OSD_SYNC`](DeviceFeature::OSD_SYNC), for which a source sends this
    /// client a sync of its own, as to any unit that takes one. Without
    /// [`MANAGER`](DeviceFeature::MANAGER) next to it, as on a
    /// [`Config::mesh_device`], that marks a unit copying overlays, not a
    /// manager answering requests for them.
    ///
    /// [`Remote::request_osd_sync`] and [`Remote::request_osd_settings`] ask
    /// for a sync and for its settings; the sync arrives at
    /// [`crate::EventHandler::on_osd_sync_changed`], each setting at
    /// [`crate::EventHandler::on_osd_sync_setting_received`]. Fetching the
    /// logos is the caller's, from [`OsdSync::logo_url`](crate::OsdSync::logo_url).
    pub osd_sync: bool,
    /// Reach a mesh through a OneIP controller's driver proxy instead of its
    /// endpoints: peer mode.
    ///
    /// This client pairs with the controller on [`ProxyConfig::port`]
    /// unless [`ProxyConfig::controller_key`] says it is paired, then joins
    /// it, and from then on every frame either way goes sealed between the
    /// two, the controller relaying the mesh to this client and this
    /// client's frames to the mesh. Pairing's and the join's progress
    /// arrive at [`EventHandler::on_proxy_join_status`]. Every device then reads the
    /// controller's address as its own
    /// ([`DeviceInfo::address`](crate::DeviceInfo::address)), and the
    /// controller itself, on its mesh, is [`Remote::proxy_mesh_uid`].
    ///
    /// The mesh ports only listen, for the controller's announcement and
    /// for its hello from another address. Nothing heard there reaches the
    /// registry.
    ///
    /// [`Remote::new`] refuses it beside [`Config::target_ip`],
    /// [`Config::announce_interfaces`], [`Config::mesh_device`],
    /// [`Config::dedicated_controller`] or [`Config::osd_sync`], and under
    /// the controller's own uid, and with a pairing request out of the
    /// bounds [`ProxyConfig`] sets. Overlay syncs and their previews are
    /// refused: the controller is the mesh's overlay source and drops them.
    /// Overlay messages pass, and so does a unit's live preview
    /// ([`Remote::open_v2ip_preview`]).
    #[cfg(feature = "proxy")]
    pub proxy: Option<ProxyConfig>,
    /// Run frame authentication, keeping its record in this store.
    ///
    /// This client then announces the protocol version that pairs, answers
    /// a PAIR from the mesh controller it follows
    /// ([`Remote::set_mesh_controller`]) or from the controller
    /// [`Remote::auth_expect_pairing`] names, takes the mesh keys the
    /// controller of the keys sends it, and signs and checks frames as the
    /// mesh's mode says. [`EventHandler::on_auth`] reports what changes.
    ///
    /// While frames are authenticated, a payload is at most 1420 bytes.
    #[cfg_attr(
        feature = "proxy",
        doc = "[`Remote::new`] refuses it beside [`Config::proxy`]."
    )]
    #[cfg_attr(
        not(feature = "proxy"),
        doc = "[`Remote::new`] refuses it beside `Config::proxy`."
    )]
    #[cfg(feature = "auth")]
    pub auth: Option<Arc<dyn crate::AuthStore>>,
}

impl Default for Config {
    /// Both endpoints a unit has, on the interface the host picks, with
    /// every other setting unset.
    fn default() -> Self {
        Self {
            target_ip: None,
            port: None,
            local_ip: None,
            interface: None,
            name: None,
            serial: None,
            version: None,
            uid: None,
            uid_path: None,
            announce_uid: None,
            logo_port: None,
            mesh_device: false,
            v2ip_unit: None,
            mesh_membership: MeshMembership::default(),
            capture_hello_mac: false,
            dedicated_controller: false,
            osd_sync: false,
            announce_interfaces: Vec::new(),
            #[cfg(feature = "proxy")]
            proxy: None,
            #[cfg(feature = "auth")]
            auth: None,
        }
    }
}

/// The name this client advertises, which can change while a caller holds a
/// reference to it: a change is appended behind the names before it, and the
/// last one is current.
struct Name {
    value: String,
    next: OnceLock<Box<Name>>,
}

impl Name {
    fn new(value: String) -> Self {
        Self {
            value,
            next: OnceLock::new(),
        }
    }

    fn last(&self) -> &Self {
        let mut at = self;
        while let Some(next) = at.next.get() {
            at = next;
        }
        at
    }

    fn current(&self) -> &str {
        &self.last().value
    }

    /// Makes `value` current, and returns whether it was not already.
    fn set(&self, value: &str) -> bool {
        let mut new = Box::new(Self::new(value.to_owned()));
        loop {
            let last = self.last();
            if last.value == value {
                return false;
            }
            // Another thread may have appended to `last` since.
            match last.next.set(new) {
                Ok(()) => return true,
                Err(back) => new = back,
            }
        }
    }
}

/// Everything the threads share.
struct Shared {
    uid: DeviceUid,
    /// [`Config::announce_uid`], or `uid` when unset.
    announce_uid: DeviceUid,
    name: Name,
    serial: String,
    version: String,
    mesh_device: bool,
    /// The OneIP unit this client announces itself as.
    own_unit: Option<own_unit::OwnUnit>,
    capture_hello_mac: bool,
    dedicated_controller: bool,
    /// The hello announces [`DeviceFeature::OSD_SYNC`] whatever is held.
    osd_sync: bool,
    /// What a dedicated controller announces in its `CONTROLLER_STATE` hello
    /// and serves, and when the hello last went out.
    own_controller: Mutex<controller::OwnController>,
    /// The mesh controller this client follows, zero for none.
    mesh_controller: Mutex<DeviceUid>,
    /// Whether the caller has mesh bays mapped, without which a controller
    /// does not announce the role.
    mesh_bays_mapped: AtomicBool,
    /// Whether this client's own setup is completed.
    setup_completed: AtomicBool,
    handler: Arc<dyn EventHandler>,
    state: Mutex<State>,
    tx: Mutex<Tx>,
    schedule: Mutex<Schedule>,
    /// How the streams this client sends itself are encrypted.
    own_privacy: Mutex<privacy::OwnPrivacy>,
    network: Mutex<Network>,
    osd: Mutex<OsdSender>,
    /// Woken when units ask for overlay settings.
    osd_queued: Condvar,
    logo_port: Option<u16>,
    closing: AtomicBool,
    /// The hello says this client is about to go.
    leaving: AtomicBool,
    /// Whether some peer has to be reached by broadcast as well.
    broadcast_needed: AtomicBool,
    /// When a hello last went to the broadcast endpoint, `None` since the
    /// sockets opened.
    hello_on_broadcast: Mutex<Option<Instant>>,
    /// Whether a live peer is heard by broadcast but not by multicast.
    multicast_fault: AtomicBool,
    /// This host's addresses, which no frame handed on as received comes
    /// from.
    own_addresses: Mutex<relay::OwnAddresses>,
    /// Whether this client reaches its mesh through a driver proxy.
    through_proxy: bool,
    #[cfg(feature = "proxy")]
    proxy_config: Option<ProxyConfig>,
    /// The proxy side while running in peer mode.
    #[cfg(feature = "proxy")]
    peer: Mutex<Option<Arc<proxy::Peer>>>,
    /// Frame authentication, when this client runs it.
    #[cfg(feature = "auth")]
    auth: Option<crate::auth::Shared>,
    /// The live preview receivers, by unit.
    previews: preview::Receivers,
}

/// The network parameters the socket was opened with, so it can be reopened.
#[derive(Clone, Debug)]
struct Network {
    target_ip: Option<Ipv4Addr>,
    port: Option<u16>,
    local_ip: Option<Ipv4Addr>,
    interface: Option<String>,
    announce_interfaces: Vec<String>,
}

/// Which endpoints a client opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Both a unit has: the discovery group and the subnet broadcast address.
    Both,
    /// One endpoint on this address and port, for tests and development.
    One(Ipv4Addr, u16),
}

impl Network {
    /// The endpoints to open: both a unit has, unless a test or development
    /// setup named one of its own.
    fn plan(&self) -> Plan {
        match self.target_ip {
            Some(ip) => Plan::One(ip, self.port.unwrap_or(MULTICAST_PORT)),
            None => Plan::Both,
        }
    }

    /// The selected interface's address, `None` when none is selected or the
    /// selected one has none.
    fn selected_address(&self) -> Option<Ipv4Addr> {
        match &self.interface {
            Some(name) => crate::wire::address_of(name),
            None => self.local_ip,
        }
    }

    /// The address the overlay sync image server listens on: the selected
    /// interface's, or every address when none is selected.
    ///
    /// Loopback for a selected interface without an address: no unit there
    /// can reach a server, and every address would offer the images to the
    /// host's other networks.
    fn listen_address(&self) -> Ipv4Addr {
        self.selected_address().unwrap_or(match self.interface {
            Some(_) => Ipv4Addr::LOCALHOST,
            None => Ipv4Addr::UNSPECIFIED,
        })
    }

    /// A send-only socket on each interface this client only announces itself
    /// on, and where a frame goes there: the endpoints [`Self::open`] opens.
    fn announcers(&self) -> (Vec<Announcer>, Vec<Reach>) {
        let reach = match self.plan() {
            Plan::One(ip, port) if ip.is_multicast() => {
                vec![Reach::To(SocketAddrV4::new(ip, port))]
            }
            Plan::One(_, port) => vec![Reach::SubnetBroadcast(port)],
            Plan::Both => vec![
                Reach::To(SocketAddrV4::new(MULTICAST_IP, MULTICAST_PORT)),
                Reach::SubnetBroadcast(crate::wire::BROADCAST_PORT),
            ],
        };
        let announcers = self
            .announce_interfaces
            .iter()
            .cloned()
            .map(Announcer::new)
            .collect();
        (announcers, reach)
    }

    fn open(&self) -> io::Result<Conn> {
        match self.plan() {
            Plan::One(ip, port) => Conn::open(ip, port, self.local_ip, self.interface.as_deref()),
            Plan::Both => Conn::open_both(
                crate::wire::BROADCAST_PORT,
                self.local_ip,
                self.interface.as_deref(),
            ),
        }
    }
}

/// A client on the MX Remote network.
///
/// Create one with [`Remote::new`], then [`Remote::start`] it. Discovery runs
/// on threads this client owns until [`Remote::close`], or until the `Remote`
/// is dropped.
pub struct Remote {
    shared: Arc<Shared>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl Remote {
    /// Builds a client, loading or generating its identifier.
    ///
    /// Nothing is sent and no socket is opened until [`Remote::start`]. A
    /// zero [`Config::announce_uid`] is refused.
    pub fn new(config: Config, handler: Arc<dyn EventHandler>) -> io::Result<Self> {
        if config.announce_uid.is_some_and(|uid| uid.is_zero()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the announce uid is zero",
            ));
        }
        let own_unit = own_unit::OwnUnit::of(&config)?;
        let uid = match config.uid {
            Some(uid) => uid,
            None => load_uid(config.uid_path.clone())?,
        };
        #[cfg(feature = "proxy")]
        let through_proxy = match &config.proxy {
            Some(proxy) => {
                let alone = config.target_ip.is_none()
                    && config.announce_interfaces.is_empty()
                    && !config.mesh_device
                    && !config.dedicated_controller
                    && !config.osd_sync
                    && proxy.uplink_uid != uid;
                if !alone {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "peer mode reaches a mesh as a driver alone",
                    ));
                }
                if !proxy.valid_for(uid) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "the pairing request is out of bounds, or the controller key is unusable",
                    ));
                }
                true
            }
            None => false,
        };
        #[cfg(not(feature = "proxy"))]
        let through_proxy = false;
        let mut state = State::new(uid);
        state.announce_uid = config.announce_uid;
        let membership = config.mesh_membership;
        if membership != MeshMembership::default()
            && (own_unit.is_none()
                || membership.controller.is_zero()
                || membership.controller == uid)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a mesh membership is a OneIP unit's, under another device",
            ));
        }
        state.mesh_controller = membership.controller;
        state.mesh_token = membership.token;
        state.own_bays = own_unit.as_ref().map(own_unit::OwnUnit::bays);
        // Configured further only by frame authentication.
        #[cfg_attr(not(feature = "auth"), allow(unused_mut))]
        let mut tx = Tx::default();
        #[cfg(feature = "auth")]
        let auth = match config.auth {
            Some(_) if through_proxy => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "peer mode does not authenticate frames",
                ));
            }
            Some(store) => {
                let engine = crate::auth::engine::Engine::new(
                    store,
                    uid,
                    crate::auth::engine::os_random,
                    Instant::now(),
                );
                let shared: crate::auth::Shared = Arc::new(Mutex::new(engine));
                if !membership.controller.is_zero() {
                    crate::auth::lock(&shared).set_mesh_controller(membership.controller);
                }
                state.auth = Some(Arc::clone(&shared));
                tx.set_auth(Some(Arc::clone(&shared)));
                Some(shared)
            }
            None => None,
        };
        let name = config.name.unwrap_or_else(|| DEFAULT_NAME.to_owned());
        let serial = config.serial.unwrap_or_else(|| CLIENT_SERIAL.to_owned());
        let version = config.version.unwrap_or_else(|| VERSION.to_owned());
        Ok(Self {
            shared: Arc::new(Shared {
                uid,
                announce_uid: config.announce_uid.unwrap_or(uid),
                name: Name::new(name),
                serial,
                version,
                mesh_device: config.mesh_device,
                own_unit,
                capture_hello_mac: config.capture_hello_mac,
                dedicated_controller: config.dedicated_controller,
                osd_sync: config.osd_sync,
                own_controller: Mutex::default(),
                mesh_controller: Mutex::new(membership.controller),
                mesh_bays_mapped: AtomicBool::new(false),
                setup_completed: AtomicBool::new(false),
                handler,
                state: Mutex::new(state),
                tx: Mutex::new(tx),
                schedule: Mutex::new(Schedule::new()),
                own_privacy: Mutex::default(),
                network: Mutex::new(Network {
                    target_ip: config.target_ip,
                    port: config.port,
                    local_ip: config.local_ip,
                    interface: config.interface,
                    announce_interfaces: config.announce_interfaces,
                }),
                osd: Mutex::new(OsdSender::new()),
                osd_queued: Condvar::new(),
                logo_port: config.logo_port,
                closing: AtomicBool::new(false),
                leaving: AtomicBool::new(false),
                broadcast_needed: AtomicBool::new(false),
                hello_on_broadcast: Mutex::new(None),
                multicast_fault: AtomicBool::new(false),
                own_addresses: Mutex::default(),
                through_proxy,
                #[cfg(feature = "proxy")]
                proxy_config: config.proxy,
                #[cfg(feature = "proxy")]
                peer: Mutex::new(None),
                #[cfg(feature = "auth")]
                auth,
                previews: Mutex::default(),
            }),
            workers: Mutex::new(Vec::new()),
        })
    }

    /// Opens the socket, announces this client and begins discovery.
    ///
    /// Returns once the receive thread is running; discovery continues in the
    /// background.
    pub fn start(&self) -> io::Result<()> {
        // Opened first, so a client that cannot capture what it was asked to
        // has opened nothing else either.
        let capture = if self.shared.capture_hello_mac {
            Some(Capture::open()?)
        } else {
            None
        };
        let (conn, (announcers, reach)) = {
            let network = lock(&self.shared.network);
            (network.open()?, network.announcers())
        };
        #[cfg(feature = "proxy")]
        let peer = match &self.shared.proxy_config {
            Some(config) => Some(Arc::new(proxy::Peer::open(config, self.shared.uid)?)),
            None => None,
        };
        {
            let mut tx = lock(&self.shared.tx);
            tx.set_conn(Some(conn));
            tx.set_announcers(announcers, reach);
            #[cfg(feature = "proxy")]
            tx.set_wrap(peer.clone().map(|p| p as Arc<dyn crate::wire::Wrap>));
        }
        #[cfg(feature = "proxy")]
        {
            *lock(&self.shared.peer) = peer;
        }
        lock(&self.shared.state).endpoints_opened = Some(Instant::now());
        // The first hello on new sockets goes to both endpoints.
        *lock(&self.shared.hello_on_broadcast) = None;
        lock(&self.shared.own_controller).sent = None;
        self.shared.closing.store(false, Ordering::SeqCst);
        self.shared.leaving.store(false, Ordering::SeqCst);
        self.spawn_workers(capture)?;
        self.shared.announce();
        self.shared.describe_own_unit(Instant::now(), true);
        let _ = self.shared.discover();
        Ok(())
    }

    /// Stops discovery, closes the socket and waits for the threads to finish.
    ///
    /// Calling it more than once, or before [`Remote::start`], does nothing.
    ///
    /// A [`Config::v2ip_unit`] says it goes, as a unit about to restart does,
    /// so every other shows it as gone at once rather than after it has been
    /// silent for a while.
    pub fn close(&self) {
        #[cfg(feature = "proxy")]
        if let Some(peer) = lock(&self.shared.peer).take() {
            peer.leave();
        }
        self.shared.closing.store(true, Ordering::SeqCst);
        self.shared.stop_previews();
        for worker in std::mem::take(&mut *lock(&self.workers)) {
            let _ = worker.join();
        }
        // After the threads, so nothing follows that would show it is there.
        if self.shared.own_unit.is_some() && lock(&self.shared.tx).conn().is_some() {
            self.shared.leaving.store(true, Ordering::SeqCst);
            self.shared.announce();
        }
        // A closed client answers no unit, so it holds no sync either.
        self.shared.drop_osd_sync();
        // Only once no thread can still be reading from it: a descriptor
        // released while another thread is parked on it can be reissued to
        // something else before that thread returns.
        let mut tx = lock(&self.shared.tx);
        tx.set_conn(None);
        tx.set_announcers(Vec::new(), Vec::new());
        tx.set_wrap(None);
    }

    fn spawn_workers(&self, capture: Option<Capture>) -> io::Result<()> {
        let mut workers = lock(&self.workers);
        if !workers.is_empty() {
            return Ok(());
        }
        if let Some(capture) = capture {
            let shared = Arc::clone(&self.shared);
            workers.push(
                std::thread::Builder::new()
                    .name("mxr-capture".to_owned())
                    .spawn(move || shared.capture_loop(&capture))?,
            );
        }
        for (name, body) in [
            ("mxr-rx", Shared::receive_loop as fn(&Shared)),
            (
                "mxr-rx-bcast",
                Shared::receive_secondary_loop as fn(&Shared),
            ),
            ("mxr-probe", Shared::probe_loop as fn(&Shared)),
            ("mxr-osd", Shared::osd_loop as fn(&Shared)),
            #[cfg(feature = "proxy")]
            ("mxr-proxy", Shared::peer_loop as fn(&Shared)),
        ] {
            let shared = Arc::clone(&self.shared);
            workers.push(
                std::thread::Builder::new()
                    .name(name.to_owned())
                    .spawn(move || body(&shared))?,
            );
        }
        Ok(())
    }

    // ---- identity ----

    /// This client's identifier, as peers see it.
    pub fn uid(&self) -> DeviceUid {
        self.shared.uid
    }

    /// The name this client advertises.
    pub fn name(&self) -> &str {
        self.shared.name.current()
    }

    /// Changes the name this client advertises, [`Config::name`] until then.
    /// A change is announced at once when running.
    ///
    /// A hello carries the first 16 characters. Every name set is kept until
    /// this client is dropped, as [`Remote::name`] lends it out.
    pub fn set_name(&self, name: &str) {
        if self.shared.name.set(name) {
            self.shared.announce();
        }
    }

    /// The serial number this client advertises.
    pub fn serial(&self) -> &str {
        &self.shared.serial
    }

    /// The firmware version this client advertises.
    pub fn version(&self) -> &str {
        &self.shared.version
    }

    /// The mesh controller this client announces it follows, zero for none.
    pub fn mesh_controller(&self) -> DeviceUid {
        *lock(&self.shared.mesh_controller)
    }

    /// Sets whether the caller has mesh bays mapped: the inputs and outputs of
    /// the units in its mesh, which a controller keeps.
    ///
    /// A unit announces the mesh controller role only while it is its own
    /// controller and has bays mapped, so a freshly promoted controller with
    /// none does not, and neither does this client until this is set. A
    /// change is announced at once.
    pub fn set_mesh_bays_mapped(&self, mapped: bool) {
        let before = self.shared.features();
        self.shared.mesh_bays_mapped.store(mapped, Ordering::SeqCst);
        if self.shared.features() != before {
            self.shared.announce();
        }
    }

    /// Sets whether this client's own setup is completed, which its hello
    /// announces as [`DeviceFeature::SETUP_COMPLETED`], as a unit's does. A
    /// change is announced at once.
    ///
    /// It marks only this client. [`Remote::set_mesh_setup_completed`] marks
    /// the units that hear it.
    pub fn set_setup_completed(&self, completed: bool) {
        let before = self.shared.features();
        self.shared
            .setup_completed
            .store(completed, Ordering::SeqCst);
        if self.shared.features() != before {
            self.shared.announce();
        }
    }

    /// The features this client announces in its hello as of now, which is
    /// what a peer lists it with.
    pub fn features(&self) -> DeviceFeature {
        self.shared.features()
    }

    /// The address frames are being sent to, once started.
    pub fn target(&self) -> Option<std::net::SocketAddrV4> {
        lock(&self.shared.tx).conn().map(|conn| conn.target())
    }

    // ---- reading the registry ----

    /// Every device heard from, in the order a unit lists them: the
    /// [`Remote::device_tree`] walk without this client.
    ///
    /// A device silent for three times the window that takes it offline is
    /// forgotten, as a unit forgets one, and one heard after that is listed
    /// last, as a new device.
    pub fn devices(&self) -> Vec<DeviceUid> {
        self.shared.read(State::devices_in_order)
    }

    /// Every device heard from and this client, as a unit keeps its registry:
    /// a tree, walked depth first, a parent before its children.
    ///
    /// This client heads the root, and each device joins the end of it when
    /// first heard. A device another one's topology report lists moves to the
    /// end of that one's children, unless it is below it already, and back to
    /// the end of the root once a later report leaves it out. Only a report
    /// differing byte for byte from that device's last reshapes the tree, and
    /// only for devices registered by then; a device not registered is
    /// skipped. A device the sender sits below, the sender itself included,
    /// stays where it is. A forgotten device's children move to the end of
    /// its parent's.
    pub fn device_tree(&self) -> Vec<DeviceTreeEntry> {
        self.shared.read(|state| {
            state
                .device_tree()
                .into_iter()
                .map(|(uid, depth)| DeviceTreeEntry { uid, depth })
                .collect()
        })
    }

    /// A snapshot of one device.
    pub fn device(&self, uid: DeviceUid) -> Option<DeviceInfo> {
        let now = Instant::now();
        let paths_known = lock(&self.shared.tx).conn().is_some_and(|c| c.is_dual());
        self.shared.read(|state| {
            let mut info = DeviceInfo::of(state.device(uid)?, now, paths_known);
            info.mac = state.hello_source(uid);
            Some(info)
        })
    }

    /// The device with the given serial number.
    pub fn device_by_serial(&self, serial: &str) -> Option<DeviceUid> {
        self.shared
            .read(|state| state.device_by_serial(serial).map(|d| d.uid))
    }

    /// Resolves a device from its dotted-hex identifier, falling back to a
    /// serial-number match.
    pub fn resolve_device(&self, name: &str) -> Option<DeviceUid> {
        if let Ok(uid) = name.parse::<DeviceUid>() {
            if self.shared.read(|state| state.device(uid).is_some()) {
                return Some(uid);
            }
        }
        self.device_by_serial(name)
    }

    /// A snapshot of one bay.
    pub fn bay(&self, uid: BayUid) -> Option<BayInfo> {
        self.shared
            .read(|state| state.bay(uid).map(|bay| BayInfo::of(state, bay)))
    }

    /// The bay on `device` with the given port name, such as `Output 1`.
    pub fn bay_by_name(&self, device: DeviceUid, port_name: &str) -> Option<BayUid> {
        self.shared.read(|state| {
            state
                .device(device)?
                .bay_by_name(port_name)
                .map(crate::state::Bay::uid)
        })
    }

    /// The source bay advertising the given multicast group, for the video or
    /// the audio stream.
    pub fn bay_by_stream_ip(&self, ip: Ipv4Addr, audio: bool) -> Option<BayUid> {
        self.shared.read(|state| state.bay_by_stream_ip(ip, audio))
    }

    /// The inputs whose video the output `output` can show, in port order:
    /// those of its own device, mesh bays included, that carry video and are
    /// not hidden.
    ///
    /// It lists what the device has, not what a user is to be offered: an
    /// input stays listed while its unit is offline or advertises no streams,
    /// and when [`BayInfo::filtered`] names its unit. Empty for an input, and
    /// until the device has reported its bays.
    pub fn available_video_sources(&self, output: BayUid) -> Vec<BayUid> {
        self.shared
            .read(|state| state.available_sources(output, false))
    }

    /// The inputs whose audio the output `output` can play: as
    /// [`Remote::available_video_sources`], with the audio inputs.
    ///
    /// An input fed by an output of another device, as an amplifier's by a
    /// OneIP receiver, also brings in what that output can play, listed ahead
    /// of the input itself. Each source is listed once.
    pub fn available_audio_sources(&self, output: BayUid) -> Vec<BayUid> {
        self.shared
            .read(|state| state.available_sources(output, true))
    }

    /// The OneIP streams a device advertises.
    pub fn v2ip_sources(&self, uid: DeviceUid) -> Option<Vec<V2ipStreamSources>> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_sources.clone())
    }

    /// A OneIP device's own encoder configuration.
    pub fn v2ip_details(&self, uid: DeviceUid) -> Option<DeviceV2ipDetails> {
        self.shared.read(|state| state.device(uid)?.v2ip_details)
    }

    /// The streams a OneIP sink is subscribed to.
    pub fn v2ip_sink(&self, uid: DeviceUid) -> Option<DeviceV2ipSink> {
        self.shared.read(|state| state.device(uid)?.v2ip_sink)
    }

    /// Transport statistics a OneIP device reports.
    pub fn v2ip_stats(&self, uid: DeviceUid) -> Option<V2ipDeviceStats> {
        self.shared.read(|state| state.device(uid)?.v2ip_stats)
    }

    /// What a OneIP device's video processor supports.
    ///
    /// `None` until the device has reported a non-empty mask about itself.
    /// A device reports nothing at all while its processor has yet to answer,
    /// and an older processor answers with none of the optional commands, so
    /// "no features" and "not yet known" are the same bytes on the wire and
    /// both read as `None` here. A mask that has arrived only gains bits.
    pub fn v2ip_features(&self, uid: DeviceUid) -> Option<V2ipFpgaFeature> {
        self.shared.read(|state| state.device(uid)?.v2ip_features)
    }

    /// A OneIP device's settings, `None` until it has reported any.
    ///
    /// A device reports only the settings it has, so one missing from
    /// [`V2ipDeviceSettings::valid`] once the rest have arrived is one the
    /// device does not have.
    pub fn v2ip_device_settings(&self, uid: DeviceUid) -> Option<V2ipDeviceSettings> {
        self.shared.read(|state| state.device(uid)?.v2ip_settings)
    }

    /// How a OneIP device's output mixes down to stereo, as it last reported,
    /// `None` while it reports no downmix: until its video processor has
    /// answered for it, and always for one whose output cannot mix down.
    pub fn v2ip_downmix(&self, uid: DeviceUid) -> Option<V2ipDownmix> {
        self.shared.read(|state| state.device(uid)?.v2ip_downmix)
    }

    /// The locale a OneIP device runs, by its name, as it last reported or as
    /// it was last written; `None` while it reports none, and always for one
    /// whose firmware has no locales.
    pub fn v2ip_locale(&self, uid: DeviceUid) -> Option<String> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_locale.clone())
    }

    /// The multicast group a OneIP device sends its live preview to, on
    /// [`V2IP_PREVIEW_PORT`](crate::V2IP_PREVIEW_PORT), as the device last
    /// reported it about itself; `None` while it reports none, and always for
    /// one whose firmware has no preview.
    pub fn v2ip_preview(&self, uid: DeviceUid) -> Option<Ipv4Addr> {
        self.shared.read(|state| state.device(uid)?.v2ip_preview)
    }

    /// The VLAN configuration a OneIP device last reported about itself,
    /// `None` until it has reported one.
    pub fn v2ip_vlan(&self, uid: DeviceUid) -> Option<V2ipVlan> {
        self.shared.read(|state| state.device(uid)?.v2ip_vlan)
    }

    /// What a OneIP output last reported playing from a session description,
    /// `None` until it has reported.
    pub fn v2ip_sink_sdp(&self, uid: DeviceUid) -> Option<V2ipSinkSdp> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_sink_sdp.clone())
    }

    /// When a OneIP output's last status of what it plays from a session
    /// description arrived, `None` before the first.
    ///
    /// Every status counts, including one identical to the last, which
    /// raises no [`V2ipSinkSdpChanged`](crate::Event::V2ipSinkSdpChanged).
    /// The time is kept while the output is offline, so a caller asking
    /// whether it reported since it came back compares the two.
    pub fn v2ip_sink_sdp_received(&self, uid: DeviceUid) -> Option<Instant> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_sink_sdp_received)
    }

    /// The session description a OneIP output last reported playing, `None`
    /// until it has and once it reports playing none.
    ///
    /// An output reports one when it starts a stream other than by its mesh
    /// controller's command, and when asked with
    /// [`Remote::request_v2ip_sink_description`].
    pub fn v2ip_sink_description(&self, uid: DeviceUid) -> Option<String> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_sink_description.clone())
    }

    /// How a OneIP source unit's streams are encrypted, as it last reported
    /// it, `None` until it has reported since its hello last showed it may
    /// have restarted: it was offline, its reboot toggle flipped, or it is
    /// about to reboot.
    pub fn v2ip_privacy(&self, uid: DeviceUid) -> Option<V2ipPrivacy> {
        self.shared.read(|state| state.device(uid)?.v2ip_privacy)
    }

    /// How a OneIP unit encrypts its output's live preview, from the same
    /// report as [`Remote::v2ip_privacy`]. `None` also for a unit whose video
    /// processor cannot encrypt the preview, which reports no entry for it.
    ///
    /// The entry is as reported: one whose `on` is unset says the preview is
    /// in the clear or not sent at all, and its other fields may be zero.
    pub fn v2ip_preview_privacy(&self, uid: DeviceUid) -> Option<V2ipPrivacyStream> {
        self.shared
            .read(|state| state.device(uid)?.v2ip_preview_privacy)
    }

    /// The overlay sync a management unit last sent, `None` until it has
    /// sent one.
    pub fn osd_sync(&self, uid: DeviceUid) -> Option<OsdSync> {
        self.shared
            .read(|state| state.device(uid)?.osd_sync.clone())
    }

    /// How a unit last reported getting on with an overlay sync, `None` until
    /// it has reported. Match it to the sync by `seq` and the sync's source.
    pub fn osd_sync_report(&self, uid: DeviceUid) -> Option<OsdSyncReport> {
        self.shared
            .read(|state| state.device(uid)?.osd_sync_report.clone())
    }

    /// The message on a unit's output, as the unit last reported it to this
    /// client, `None` until it has. A unit reports it only when asked, or
    /// when this client writes it.
    pub fn osd_message(&self, uid: DeviceUid) -> Option<OsdMessage> {
        self.shared
            .read(|state| state.device(uid)?.osd_message.clone())
    }

    /// When a unit last reported its message, `None` until it has. Every
    /// report counts, one repeating the message included, so a report
    /// later than a write is the unit's answer to it.
    pub fn osd_message_reported(&self, uid: DeviceUid) -> Option<Instant> {
        self.shared
            .read(|state| state.device(uid)?.osd_message_reported)
    }

    /// The health and IP configuration a unit last reported, `None` until it
    /// has reported them.
    pub fn unit_status(&self, uid: DeviceUid) -> Option<UnitStatus> {
        self.shared
            .read(|state| state.device(uid)?.unit_status.clone())
    }

    /// The PTP state a OneIP device last reported about itself, `None` until
    /// it has reported one, and while it has no PTP to report: none on its
    /// video processor, or in power save.
    pub fn v2ip_ptp(&self, uid: DeviceUid) -> Option<V2ipPtpState> {
        self.shared.read(|state| state.device(uid)?.v2ip_ptp)
    }

    /// The test card a OneIP sink last reported, `None` until it has answered
    /// [`Remote::request_v2ip_testcard`] or a change.
    pub fn v2ip_testcard(&self, uid: DeviceUid) -> Option<V2ipTestcard> {
        self.shared.read(|state| state.device(uid)?.v2ip_testcard)
    }

    /// The time zone a device announced for its mesh, `None` until it has.
    ///
    /// The mesh controller announces it with every periodic broadcast, empty
    /// when it has none.
    pub fn time_zone(&self, uid: DeviceUid) -> Option<TimeZone> {
        self.shared
            .read(|state| state.device(uid)?.time_zone.clone())
    }

    /// A device's clock as of now: the time it last announced, advanced by
    /// how long ago that arrived. `None` until it has announced one.
    ///
    /// The mesh controller announces its clock with every periodic broadcast,
    /// and only once it has been set.
    pub fn device_clock(&self, uid: DeviceUid) -> Option<SystemTime> {
        let (utc, at) = self.shared.read(|state| state.device(uid)?.clock)?;
        let announced = UNIX_EPOCH.checked_add(Duration::from_secs(u64::from(utc)))?;
        announced.checked_add(at.elapsed())
    }

    /// The video-wall tiling a OneIP device is configured for.
    pub fn v2ip_tiling(&self, uid: DeviceUid) -> Option<V2ipTilingConfig> {
        self.shared.read(|state| state.device(uid)?.tiling)
    }

    /// The audio endpoint tree a device exposes.
    pub fn audio_endpoints(&self, uid: DeviceUid) -> Option<AudioEndpoints> {
        self.shared.read(|state| state.device(uid)?.audio.clone())
    }

    /// When the device's audio features report was last taken, `None` before
    /// one; a report ignored in the 500 ms after an audio command to the
    /// device doesn't count. One showing what an AES67 command set is not
    /// ignored, so after such a command this moves on as soon as the device
    /// confirms it.
    pub fn audio_reported(&self, uid: DeviceUid) -> Option<Instant> {
        self.shared.read(|state| state.device(uid)?.audio_reported)
    }

    /// The multiviewer layout a device is showing.
    pub fn multiviewer_status(&self, uid: DeviceUid) -> Option<MultiviewerStatus> {
        self.shared
            .read(|state| state.device(uid)?.multiviewer.clone())
    }

    /// An amplifier's Dolby decoder settings.
    pub fn dolby_settings(&self, uid: DeviceUid) -> Option<AmpDolbySettings> {
        self.shared.read(|state| state.device(uid)?.dolby_settings)
    }

    /// Whether an amplifier restores its volumes on startup, once it has
    /// reported its Dolby settings on protocol 0x39 or later.
    pub fn amp_volume_backup(&self, uid: DeviceUid) -> Option<bool> {
        self.shared
            .read(|state| state.device(uid)?.amp_volume_backup)
    }

    /// A device's remote-control settings.
    pub fn rc_settings(&self, uid: DeviceUid) -> Option<RcSettings> {
        self.shared
            .read(|state| state.device(uid)?.rc_settings.clone())
    }

    /// Every network port a device reports, in port order.
    pub fn network_status(&self, uid: DeviceUid) -> Vec<NetworkPortStatus> {
        self.shared.read(|state| {
            state
                .device(uid)
                .map(|d| d.network.values().cloned().collect())
                .unwrap_or_default()
        })
    }

    /// The mesh topology a device reports.
    pub fn topology(&self, uid: DeviceUid) -> Vec<TopologyEntry> {
        self.shared.read(|state| {
            state
                .device(uid)
                .map(|d| d.topology.clone())
                .unwrap_or_default()
        })
    }

    /// The EDID a device last reported: the display on its output, or the one
    /// it presents to the source on its input.
    ///
    /// Filled in by a device's answer to [`Remote::request_edid`], and by any
    /// answer to a peer's request that this client happened to hear.
    pub fn edid(&self, uid: DeviceUid, output: bool) -> Option<Vec<u8>> {
        self.shared
            .read(|state| state.device(uid)?.edid(output).map(<[u8]>::to_vec))
    }

    /// How many frames from other senders have parsed since this client
    /// started.
    ///
    /// It separates a mesh with nothing on it from an interface nothing is on:
    /// a client that has discovered no device but is counting frames is
    /// hearing traffic it cannot get answers from, which on a multi-homed host
    /// is what a wrong [`Config::local_ip`] looks like. Frames this client
    /// sent are not counted, because the host loops its own multicast back
    /// whichever interface was selected.
    pub fn frames_received(&self) -> u64 {
        self.shared.read(|state| state.frames_received)
    }

    /// Every firmware image a device reports a version for.
    pub fn firmware(&self, uid: DeviceUid) -> Vec<(FirmwareType, FirmwareVersion)> {
        self.shared.read(|state| {
            state
                .device(uid)
                .map(|d| d.firmware.iter().map(|(k, v)| (*k, v.clone())).collect())
                .unwrap_or_default()
        })
    }

    // ---- reconfiguring ----

    /// Changes the interface by address while running, reopening the sockets
    /// when it differs from the one in use. `None` lets the host choose again.
    ///
    /// An overlay sync's image server moves to the new address on the port it
    /// has. When it cannot, it stops, this returns the error with the new
    /// sockets in use, and the next sync with images starts it again.
    pub fn update_config(&self, local_ip: Option<Ipv4Addr>) -> io::Result<()> {
        let network = {
            let mut network = lock(&self.shared.network);
            if network.local_ip == local_ip {
                return Ok(());
            }
            network.local_ip = local_ip;
            network.clone()
        };
        // Opened before the old one is dropped, so a bind that fails leaves the
        // client on the socket it had rather than on none.
        let conn = network.open()?;
        lock(&self.shared.tx).set_conn(Some(conn));
        lock(&self.shared.state).endpoints_opened = Some(Instant::now());
        // The first hello on new sockets goes to both endpoints.
        *lock(&self.shared.hello_on_broadcast) = None;
        lock(&self.shared.own_controller).sent = None;
        self.shared.announce();
        self.shared.describe_own_unit(Instant::now(), true);
        let _ = self.shared.discover();
        self.shared.refresh_previews();
        self.shared.move_logo_server(network.listen_address())
    }

    /// Replaces [`Config::announce_interfaces`], announcing on the new ones
    /// at once when running.
    pub fn set_announce_interfaces(&self, interfaces: Vec<String>) {
        let (announcers, reach) = {
            let mut network = lock(&self.shared.network);
            network.announce_interfaces = interfaces;
            network.announcers()
        };
        let running = {
            let mut tx = lock(&self.shared.tx);
            let running = tx.conn().is_some();
            if running {
                tx.set_announcers(announcers, reach);
            }
            running
        };
        if running {
            lock(&self.shared.own_controller).sent = None;
            self.shared.announce();
        }
    }

    /// Asks every device on the network to announce itself.
    pub fn discover(&self) -> Result<(), SendError> {
        self.shared.discover()
    }

    /// Sends this client's hello now, as a discover from another device
    /// does: for a frame this client sends on a device's behalf, such as a
    /// driver's discover relayed under its own uid, which it never hears.
    /// The scheduled hellos go on as before.
    pub fn announce(&self) {
        self.shared.announce();
    }

    /// The uid of the controller this client joined through its driver
    /// proxy, as the controller is known on its mesh: one of the dedicated
    /// controllers among [`Remote::devices`]. `None` before the controller
    /// has said, and outside peer mode ([`Config::proxy`]).
    #[cfg(feature = "proxy")]
    pub fn proxy_mesh_uid(&self) -> Option<DeviceUid> {
        self.shared.peer().and_then(|p| p.mesh_uid())
    }

    /// Whether this client is joined to a controller's driver proxy
    /// ([`Config::proxy`]).
    #[cfg(feature = "proxy")]
    pub fn proxy_joined(&self) -> bool {
        self.shared.peer().is_some_and(|p| p.joined())
    }

    /// The public key of the controller this client pairs or is paired
    /// with ([`Config::proxy`]): the pinned one, or else the one the
    /// controller's announcement gave, for an installer to compare its
    /// [`ProxyConfig::fingerprint`] before approving.
    #[cfg(feature = "proxy")]
    pub fn proxy_controller_key(&self) -> Option<[u8; 32]> {
        self.shared.peer().and_then(|p| p.controller_key())
    }

    /// Starts pairing with the controller again after it stopped unapproved
    /// ([`ProxyJoinStatus::PairingExpired`]). Nothing while paired or while
    /// pairing still asks.
    #[cfg(feature = "proxy")]
    pub fn proxy_pair(&self) {
        if let Some(peer) = self.shared.peer() {
            peer.pair_again();
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    /// The proxy side, while running in peer mode.
    #[cfg(feature = "proxy")]
    fn peer(&self) -> Option<Arc<proxy::Peer>> {
        lock(&self.peer).clone()
    }

    /// Reads the proxy port while running in peer mode.
    #[cfg(feature = "proxy")]
    fn peer_loop(&self) {
        if let Some(peer) = self.peer() {
            self.proxy_loop(&peer);
        }
    }

    /// Refuses what a controller's driver proxy drops, in peer mode.
    fn refuse_through_proxy(&self) -> Result<(), ControlError> {
        if self.through_proxy {
            return Err(ControlError::Unsupported(
                "a controller's driver proxy relays no overlay sync",
            ));
        }
        Ok(())
    }

    /// Reads the registry.
    fn read<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        f(&lock(&self.state))
    }

    /// Mutates the registry, then delivers what changed.
    ///
    /// The queue is drained after the lock is released, so an event handler
    /// may call back into the library.
    fn mutate<R>(&self, f: impl FnOnce(&mut State, &mut Vec<Event>) -> R) -> R {
        let mut events = Vec::new();
        let result = {
            let mut state = lock(&self.state);
            let result = f(&mut state, &mut events);
            state.mirror_mesh_events(&mut events);
            result
        };
        self.dispatch(events);
        result
    }

    fn dispatch(&self, events: Vec<Event>) {
        // Ahead of the handler, so one reading a preview's state on either
        // event finds it applied.
        for event in &events {
            match event {
                Event::V2ipPreviewChanged { device, .. } => self.refresh_preview(*device, false),
                Event::V2ipPrivacyChanged { device, .. } => self.refresh_preview(*device, true),
                _ => {}
            }
        }
        for event in events {
            event.dispatch(&*self.handler);
        }
    }

    /// Decodes one datagram and delivers what it changed.
    ///
    /// This is the receive entry point. Keeping it distinct from the decode
    /// below matters even though the wrapper is thin: announcing is driven by a
    /// clock, and the one frame that may add a hello here is a ping addressed
    /// to this client, which asks for exactly that.
    #[cfg(test)]
    fn process_datagram(&self, data: &[u8], from: Ipv4Addr) {
        let _ = self.process_datagram_on(data, from, None);
    }

    /// [`Self::process_datagram`] for a datagram that arrived by a known one
    /// of two endpoints.
    ///
    /// Returns the frame frame authentication passed, as it would have
    /// arrived unsigned, and whether it verified; `None` without it.
    fn process_datagram_on(
        &self,
        data: &[u8],
        from: Ipv4Addr,
        path: Option<Path>,
    ) -> Option<(Vec<u8>, bool)> {
        let passed;
        let (
            events,
            hello_requested,
            state_requests,
            osd_requests,
            controller_requests,
            privacy_requested,
            description_requested,
            unit_requests,
        ) = {
            let mut state = lock(&self.state);
            let now = Instant::now();
            #[cfg(feature = "auth")]
            {
                state.auth_passed = None;
            }
            let events = process_frame_on(&mut state, data, Some(from), path, now);
            #[cfg(feature = "auth")]
            {
                passed = state.auth_passed.take();
            }
            #[cfg(not(feature = "auth"))]
            {
                passed = None;
            }
            #[cfg(feature = "auth")]
            let auth_outbox = std::mem::take(&mut state.auth_outbox);
            #[cfg(feature = "auth")]
            {
                drop(state);
                self.send_auth_outbox(auth_outbox);
                self.deliver_auth_events();
                state = lock(&self.state);
            }
            let fault_changed = self.judge_paths(&state, now);
            (
                events,
                std::mem::take(&mut state.hello_requested) || fault_changed,
                std::mem::take(&mut state.state_requests),
                std::mem::take(&mut state.osd_requests),
                std::mem::take(&mut state.controller_state_requests),
                std::mem::take(&mut state.privacy_requested),
                state.description_requested.take(),
                std::mem::take(&mut state.unit_requests),
            )
        };
        let reports: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::OsdSyncReportChanged { device, report } => Some((*device, report.clone())),
                _ => None,
            })
            .collect();
        self.dispatch(events);
        if !reports.is_empty() {
            self.end_osd_previews(&reports);
        }
        if hello_requested {
            self.announce();
        }
        if let Some(named) = description_requested {
            self.answer_discover(Instant::now(), named);
        }
        self.answer_unit_requests(unit_requests);
        for device in state_requests {
            self.request_state(device);
        }
        if !osd_requests.is_empty() {
            self.answer_osd_requests(osd_requests);
        }
        if !controller_requests.is_empty() {
            self.answer_controller_requests(controller_requests);
        }
        if privacy_requested {
            self.repeat_privacy(Instant::now(), true);
        }
        self.send_controller_asks();
        self.send_metadata_outbox();
        passed
    }

    /// Takes a datagram the endpoint on `socket` received: hands it on whole
    /// ([`Self::tap_received`]), then decodes it as one that came by `path`.
    /// The copy arriving by the other endpoint is handed on too, and dropped
    /// only by the decode.
    fn receive_on(&self, data: &[u8], from: Ipv4Addr, socket: Path, path: Option<Path>) {
        if self.through_proxy {
            #[cfg(feature = "proxy")]
            if let Some(peer) = self.peer() {
                self.proxy_overheard(&peer, data, from);
            }
            return;
        }
        #[cfg(feature = "auth")]
        if self.auth.is_some() {
            if let Some((frame, verified)) = self.process_datagram_on(data, from, path) {
                self.tap_received_auth(&frame, verified, from, socket);
            }
            return;
        }
        self.tap_received(data, from, socket);
        self.process_datagram_on(data, from, path);
    }

    /// Takes one frame captured below the IP stack, recording the source
    /// address of a hello it carries to one of `ports`.
    fn note_link_frame_on(&self, frame: &[u8], ports: &[u16]) {
        if let Some((sender, mac)) = hello_source(frame, ports) {
            lock(&self.state).note_hello_source(sender, mac, Instant::now());
        }
    }

    /// Takes one frame captured below the IP stack on interface `index`,
    /// against the ports this client's endpoints are bound to, and only from
    /// the interface they take datagrams from.
    fn note_link_frame(&self, frame: &[u8], index: u32) {
        let Some(conn) = lock(&self.tx).conn() else {
            return;
        };
        #[cfg(target_os = "linux")]
        if !crate::wire::arrived_on(conn.arrival(), index) {
            return;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = index;
        let ports: Vec<u16> = std::iter::once(conn.target())
            .chain(conn.secondary_target())
            .map(|target| target.port())
            .collect();
        self.note_link_frame_on(frame, &ports);
    }

    /// Reads captured frames until the client is closing, or the capture
    /// fails and the handler is told.
    fn capture_loop(&self, capture: &Capture) {
        let mut buf = vec![0u8; RECV_BUFFER];
        while !self.closing.load(Ordering::SeqCst) {
            match capture.recv(&mut buf) {
                Ok(Some((frame, index))) => self.note_link_frame(frame, index),
                Ok(None) => {}
                Err(e) => {
                    self.handler.on_hello_capture_stopped(&e);
                    break;
                }
            }
        }
    }

    /// The protocol version this client's hello announces.
    #[cfg(not(feature = "auth"))]
    fn announced_protocol(&self) -> u16 {
        crate::wire::PROTOCOL_VERSION
    }

    /// Sends a frame, refusing one the addressee cannot decode.
    fn send(&self, to: &Addressee, opcode: Opcode, payload: &[u8]) -> Result<usize, SendError> {
        let both = self.broadcast_needed.load(Ordering::SeqCst);
        let sent = lock(&self.tx).send(to, self.uid, opcode, payload, both)?;
        self.tap_sent(&sent);
        Ok(sent.bytes)
    }

    /// Re-judges, as of `now`, whether frames must reach some peer by
    /// broadcast too, and whether this client has a multicast fault, and
    /// returns whether the second changed: a unit announces a change to its
    /// features at once.
    fn judge_paths(&self, state: &State, now: Instant) -> bool {
        self.broadcast_needed
            .store(state.needs_broadcast(now), Ordering::SeqCst);
        let fault = state.multicast_fault(now);
        self.multicast_fault.swap(fault, Ordering::SeqCst) != fault
    }

    fn discover(&self) -> Result<(), SendError> {
        self.discover_at(Instant::now())
    }

    fn discover_at(&self, now: Instant) -> Result<(), SendError> {
        lock(&self.schedule).discovered(now);
        self.send(&Addressee::Broadcast, op::SYS_DISCOVER, &[])?;
        Ok(())
    }

    /// Asks one device for everything it holds, with a discover naming it.
    ///
    /// Skipped while a discover to every device is recent enough to have
    /// covered it. A receiver that predates the named form answers it as a
    /// discover to every device, so each one asked costs the whole mesh's
    /// state on such a network.
    fn request_state(&self, device: DeviceUid) {
        if lock(&self.schedule).discover_covers(Instant::now()) {
            return;
        }
        let _ = self.send(&Addressee::Broadcast, op::SYS_DISCOVER, device.as_bytes());
    }

    /// Announces this client, and re-arms the announcement timer only once the
    /// frame is away.
    ///
    /// The firmware resets its own hello timeout inside the branch where the
    /// transmit succeeded. A send that fails is then retried on the next tick
    /// rather than costing a whole interval of silence, which matters most at
    /// startup and after a network blip: exactly when being heard is worth the
    /// most.
    ///
    /// What it announces is [`Self::features`].
    ///
    /// The hello goes to both endpoints when it is the first since the
    /// sockets opened, or the last one on broadcast went [`HELLO_BROADCAST`]
    /// ago or more, as a unit's does; otherwise as any other frame.
    fn announce(&self) {
        let payload = build_hello(
            self.announced_protocol(),
            self.name.current(),
            &self.serial,
            &self.version,
            self.features().bits(),
        );
        let now = Instant::now();
        let on_broadcast = hello_due_on_broadcast(*lock(&self.hello_on_broadcast), now)
            || self.broadcast_needed.load(Ordering::SeqCst);
        let sent = lock(&self.tx).send(
            &Addressee::Broadcast,
            self.uid,
            op::SYS_HELLO,
            &payload,
            on_broadcast,
        );
        if let Ok(sent) = &sent {
            self.tap_sent(sent);
        }
        if on_broadcast {
            *lock(&self.hello_on_broadcast) = Some(now);
        }
        let only_announced = build_hello(
            self.announced_protocol(),
            self.name.current(),
            &self.serial,
            &self.version,
            announced_only(self.features()).bits(),
        );
        lock(&self.tx).announce(self.announce_uid, op::SYS_HELLO, &only_announced);
        match sent {
            Ok(sent) if sent.bytes > 0 => lock(&self.schedule).announced(now),
            _ => {}
        }
        self.announce_controller(now, false);
    }

    /// A dedicated controller's `CONTROLLER_STATE` hello, which follows its
    /// hello to every unit at most every [`CONTROLLER_HELLO_EVERY`], and goes
    /// at once when `now_due`. Until a unit has had one it does not know this
    /// client is a dedicated controller, so the first follows the first hello.
    fn announce_controller(&self, now: Instant, now_due: bool) {
        if !self.dedicated_controller {
            return;
        }
        let payload = {
            let mut own = lock(&self.own_controller);
            let due = now_due
                || own
                    .sent
                    .map_or(true, |at| now.duration_since(at) >= CONTROLLER_HELLO_EVERY);
            if !due {
                return;
            }
            own.sent = Some(now);
            build_controller_hello(&own.hello())
        };
        let _ = self.send(&Addressee::Broadcast, op::CONTROLLER_STATE, &payload);
    }

    /// The features this client announces as of now.
    ///
    /// It announces `CONFIG_INITIALISED` because a unit uses the scaling
    /// fields of a 0x3C write only from a sender that does, and this client
    /// zeroes every field it does not set.
    ///
    /// While it holds an overlay sync it also announces itself as the mesh's
    /// overlay sync manager, which is what has the controller leave units'
    /// requests for a new sync to it. With [`Config::osd_sync`] it announces
    /// [`DeviceFeature::OSD_SYNC`] always, as a unit taking syncs does.
    ///
    /// It announces the mesh controller role as a unit does: only while it is
    /// its own controller and the caller has bays mapped.
    fn features(&self) -> DeviceFeature {
        let mut features = DeviceFeature::CONFIG_INITIALISED;
        let controller = *lock(&self.mesh_controller);
        features |= match &self.own_unit {
            Some(unit) if controller.is_zero() => unit.features(),
            Some(unit) => unit.features() | DeviceFeature::MESH,
            None if self.mesh_device => DeviceFeature::MESH,
            None => DeviceFeature::MANAGER,
        };
        if self.osd_sync || lock(&self.osd).holds() {
            features |= DeviceFeature::OSD_SYNC;
        }
        if self.leaving.load(Ordering::SeqCst) {
            features |= DeviceFeature::STATUS_REBOOT;
        }
        if self.multicast_fault.load(Ordering::SeqCst) {
            features |= DeviceFeature::STATUS_MCAST_FAULT;
        }
        if self.setup_completed.load(Ordering::SeqCst) {
            features |= DeviceFeature::SETUP_COMPLETED;
        }
        if !controller.is_zero() {
            features |= DeviceFeature::MESH_MEMBER;
        }
        if controller == self.uid && self.mesh_bays_mapped.load(Ordering::SeqCst) {
            features |= DeviceFeature::MESH_MASTER;
        }
        features
    }

    /// Waits out one tick, reporting whether the client is still running.
    ///
    /// Slept in short steps rather than one, so closing does not have to wait
    /// out a whole tick before the thread can be joined.
    fn sleep_until_next_tick(&self) -> bool {
        let deadline = Instant::now() + PROBE_TICK;
        while Instant::now() < deadline {
            if self.closing.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(SHUTDOWN_POLL);
        }
        !self.closing.load(Ordering::SeqCst)
    }

    /// Whether it is time to announce again.
    ///
    /// This is a timer, not a response to traffic: a device announces itself on
    /// a schedule whether or not anything is talking to it, and a client that
    /// only re-announced when a datagram arrived would go silent on a quiet
    /// network and stay unknown to every peer that started after it.
    fn announce_due(&self, now: Instant) -> bool {
        !self.closing.load(Ordering::SeqCst) && lock(&self.schedule).announce_due(now)
    }

    /// Reads datagrams until the client is closing.
    fn receive_loop(&self) {
        let mut buf = vec![0u8; RECV_BUFFER];
        while !self.closing.load(Ordering::SeqCst) {
            let Some(conn) = lock(&self.tx).conn() else {
                break;
            };
            // Only a client with both endpoints judges paths, as only it has
            // a second one to fall back on.
            let dual = conn.is_dual();
            match conn.recv(&mut buf) {
                Ok(Some((data, from, path))) => {
                    self.receive_on(data, from, conn.paths().0, dual.then_some(path));
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
    }

    /// Reads datagrams from the second endpoint until the client is closing,
    /// idling while there is none.
    fn receive_secondary_loop(&self) {
        let mut buf = vec![0u8; RECV_BUFFER];
        while !self.closing.load(Ordering::SeqCst) {
            let Some(conn) = lock(&self.tx).conn() else {
                break;
            };
            let Some(second) = conn.paths().1 else {
                std::thread::sleep(SHUTDOWN_POLL);
                continue;
            };
            match conn.recv_secondary(&mut buf) {
                Ok(Some((data, from, path))) => self.receive_on(data, from, second, Some(path)),
                Ok(None) => {}
                Err(_) => break,
            }
        }
    }

    /// Runs [`Self::probe_once`] once a second until the client is closing.
    fn probe_loop(&self) {
        while self.sleep_until_next_tick() {
            self.probe_once(Instant::now());
        }
    }

    /// One pass: liveness, completion, the announcement timer and discovery.
    ///
    /// A discover to every device goes only while none is known. A device
    /// that is online and still owes part of its description past
    /// [`CONFIG_GRACE`] is asked by a discover naming it, as
    /// [`OWED_ASK_INTERVAL`] and [`OWED_ASK_LIMIT`] allow. An ask skipped
    /// because a discover to every device covers it is not counted.
    ///
    /// A device sent a volume command is asked the same way, whatever it owes
    /// and whatever discover went before the command.
    pub(super) fn probe_once(&self, now: Instant) {
        let covered = lock(&self.schedule).discover_covers(now);
        let (none_known, owed, fault_changed) = self.mutate(|state, ev| {
            let mut owed = Vec::new();
            for device in state.devices.values_mut() {
                device.check_online(now, ev);
                device.check_proxy(now, ev);
                device.check_powers(now, ev);
                // Re-tested here rather than only where a frame lands: a device
                // stops waiting for its links on the clock alone, and no frame
                // arrives to announce that.
                device.check_config_complete(now, ev);
                if device.configuration_complete(now) {
                    device.owed_asks = 0;
                    device.last_owed_ask = None;
                } else if device.online
                    && !covered
                    && now.saturating_duration_since(device.first_seen) > CONFIG_GRACE
                    && device.owed_asks < OWED_ASK_LIMIT
                    && device.last_owed_ask.map_or(true, |last| {
                        now.saturating_duration_since(last) >= OWED_ASK_INTERVAL
                    })
                {
                    device.owed_asks += 1;
                    device.last_owed_ask = Some(now);
                    owed.push(device.uid);
                }
                if device.check_volumes(now, ev) && !owed.contains(&device.uid) {
                    owed.push(device.uid);
                }
            }
            state.forget_silent(now, ev);
            state.check_controller_pulls(now, ev);
            state.check_metadata_index(now, metadata::next_index_interval());
            state.check_long_name_push(now);
            let fault_changed = self.judge_paths(state, now);
            (state.devices.is_empty(), owed, fault_changed)
        });

        let discover_due = lock(&self.schedule).discover_due(now);
        if fault_changed || self.announce_due(now) {
            self.announce();
        }
        if none_known && discover_due {
            let _ = self.discover_at(now);
        }
        for device in owed {
            let _ = self.send(&Addressee::Broadcast, op::SYS_DISCOVER, device.as_bytes());
        }
        self.describe_own_unit(now, false);
        self.repeat_privacy(now, false);
        self.send_controller_asks();
        self.send_metadata_outbox();
        #[cfg(feature = "auth")]
        if let Some(auth) = &self.auth {
            crate::auth::lock(auth).expire_keys_lost(now);
            self.deliver_auth_events();
        }
        #[cfg(feature = "proxy")]
        if let Some(peer) = self.peer() {
            self.proxy_tick(&peer, now);
        }
    }
}

/// Takes a lock, continuing through a poisoning.
///
/// A poisoned lock here means a panic somewhere that held it. The state behind
/// it is a cache of what devices have reported and is rebuilt by the next
/// frame from each, so refusing to touch it again would retire a working
/// client over one bad datagram.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Loads the client's identifier, generating and storing one on first run.
///
/// A generated identifier that cannot be stored is still used: a client with a
/// new identity each run is worse than one that works today, and the failure is
/// the caller's home directory, not the network.
fn load_uid(path: Option<PathBuf>) -> io::Result<DeviceUid> {
    let path = path.or_else(|| {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|home| PathBuf::from(home).join(UID_FILE))
    });
    if let Some(path) = &path {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(array) = <[u8; 16]>::try_from(bytes.get(..16).unwrap_or_default()) {
                return Ok(DeviceUid::from_array(array));
            }
        }
    }
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    if let Some(path) = &path {
        let _ = std::fs::write(path, bytes);
    }
    Ok(DeviceUid::from_array(bytes))
}

/// The protocol floor is checked against what the device says it can decode.
impl crate::wire::ProtocolTarget for Device {
    fn uid(&self) -> DeviceUid {
        self.uid
    }

    fn serial(&self) -> &str {
        Device::serial(self)
    }

    fn supported_protocol(&self) -> u16 {
        self.hello.supported_protocol
    }
}
