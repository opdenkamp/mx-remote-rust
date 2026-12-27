// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The audio endpoint tree a OneIP device or amplifier reports.

use std::collections::BTreeMap;
use std::net::SocketAddrV4;

use crate::wire::DeviceUid;

use super::V2ipStreamSource;

/// What one audio endpoint can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AudioFeatures(u32);

impl AudioFeatures {
    /// Accepts audio.
    pub const INPUT: Self = Self(1 << 0);
    /// Produces audio.
    pub const OUTPUT: Self = Self(1 << 1);
    /// Sends a OneIP audio stream.
    pub const V2IP_TX: Self = Self(1 << 2);
    /// Receives a OneIP audio stream.
    pub const V2IP_RX: Self = Self(1 << 3);
    /// Carries HDMI audio.
    pub const HDMI: Self = Self(1 << 4);
    /// Is an analogue RCA connector.
    pub const RCA: Self = Self(1 << 5);
    /// Is an S/PDIF connector.
    pub const SPDIF: Self = Self(1 << 6);
    /// Drives a trigger output.
    pub const TRIGGER: Self = Self(1 << 7);
    /// Can be muted.
    pub const MUTE: Self = Self(1 << 8);
    /// Can be routed to as an input.
    pub const ROUTE_INPUT: Self = Self(1 << 9);
    /// Can be routed from as an output.
    pub const ROUTE_OUTPUT: Self = Self(1 << 10);
    /// Accepts "no input" as a route.
    pub const ROUTE_IN_NONE: Self = Self(1 << 11);
    /// Is an amplifier output.
    pub const AMP_OUTPUT: Self = Self(1 << 12);
    /// Has a volume control.
    pub const VOLUME_CONTROL: Self = Self(1 << 13);
    /// Has a gain control.
    pub const GAIN_CONTROL: Self = Self(1 << 14);
    /// Keeps its audio source when the video route changes, while locked.
    pub const AUDIO_LOCK: Self = Self(1 << 15);

    /// Wraps the raw wire bits, including ones this library has no name for.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Returns the raw wire bits.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Reports whether every bit of `other` is set.
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Reports whether this endpoint is either end of a OneIP audio stream.
    pub const fn is_v2ip(self) -> bool {
        self.has(Self::V2IP_TX) || self.has(Self::V2IP_RX)
    }
}

/// The state of a unit's AES67 export, as the [`Aes67Export`] report gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Aes67Flags(u32);

impl Aes67Flags {
    /// An installer marked the unit's AES67 flow for export.
    pub const EXPORT: Self = Self(1 << 0);
    /// The unit's AES67 flow is running.
    pub const FLOW: Self = Self(1 << 1);
    /// The flow goes out unencrypted now. Only a running flow does, and only
    /// while either export mark is set and the source's own privacy allows;
    /// the unit follows a mark within about a second.
    pub const CLEAR: Self = Self(1 << 2);
    /// The mesh controller marked the unit's AES67 flow for an exported
    /// output. The unit holds this mark in memory only, and drops it when it
    /// restarts or its controller changes.
    pub const OUTPUT_EXPORT: Self = Self(1 << 3);
    /// The unit takes the mesh controller's mark
    /// ([`OUTPUT_EXPORT`](Self::OUTPUT_EXPORT)). A unit without it has only
    /// the installer's mark ([`EXPORT`](Self::EXPORT)).
    pub const OUTPUT_EXPORT_SUPPORTED: Self = Self(1 << 4);
    /// The unit has restarted and holds its audio until the mesh controller
    /// sends its mark, set or unset
    /// ([`Remote::set_aes67_output_export`](crate::Remote::set_aes67_output_export)).
    pub const OUTPUT_EXPORT_WAITING: Self = Self(1 << 7);

    /// Wraps the raw wire bits, including ones this library has no name for.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Returns the raw wire bits.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Reports whether every bit of `other` is set.
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Reports whether the flow carries either export mark and goes out
    /// unencrypted: the only state in which a receiver outside the mesh can
    /// play it.
    pub const fn is_exported(self) -> bool {
        self.0 & (Self::EXPORT.0 | Self::OUTPUT_EXPORT.0) != 0 && self.has(Self::CLEAR)
    }
}

/// A unit's AES67 export: whether its flow leaves unencrypted for receivers
/// outside the mesh, and the play-out offset it announces for them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Aes67Export {
    /// The export's state.
    pub flags: Aes67Flags,
    /// The play-out offset in microseconds; 0 is the unit's default of
    /// [`AES67_OFFSET_DEFAULT_US`].
    pub offset_us: u32,
}

/// What AES67 commands to a unit set in its export.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Aes67Change {
    /// The marks commanded, whichever way.
    marks: u32,
    /// Those of `marks` commanded on.
    on: u32,
    offset_us: Option<u32>,
}

impl Aes67Change {
    pub(crate) fn mark(mark: Aes67Flags, on: bool) -> Self {
        Self {
            marks: mark.bits(),
            on: if on { mark.bits() } else { 0 },
            offset_us: None,
        }
    }

    pub(crate) fn offset(offset_us: u32) -> Self {
        Self {
            offset_us: Some(offset_us),
            ..Self::default()
        }
    }

    /// This change with `later` made after it.
    pub(crate) fn then(self, later: Self) -> Self {
        Self {
            marks: self.marks | later.marks,
            on: self.on & !later.marks | later.on,
            offset_us: later.offset_us.or(self.offset_us),
        }
    }

    pub(crate) fn apply(self, export: &mut Aes67Export) {
        export.flags = Aes67Flags(export.flags.0 & !self.marks | self.on);
        if let Some(offset_us) = self.offset_us {
            export.offset_us = offset_us;
        }
    }

    /// Whether a unit reporting `export` has taken this change. One still
    /// waiting for the controller's mark has not taken that mark, even where
    /// the mark reads as commanded.
    pub(crate) fn shown_by(self, export: Aes67Export) -> bool {
        let waiting = Aes67Flags(self.marks).has(Aes67Flags::OUTPUT_EXPORT)
            && export.flags.has(Aes67Flags::OUTPUT_EXPORT_WAITING);
        export.flags.0 & self.marks == self.on
            && self.offset_us.map_or(true, |us| us == export.offset_us)
            && !waiting
    }
}

/// The play-out offset a unit uses when none is set, in microseconds.
pub const AES67_OFFSET_DEFAULT_US: u32 = 4000;

/// The play-out offsets a unit takes, in microseconds, besides 0 for its
/// default.
pub const AES67_OFFSET_RANGE_US: std::ops::RangeInclusive<u32> = 1000..=20000;

/// One audio endpoint: an input, an output, or a processing node between them.
///
/// The tree is held by id rather than by reference: `parent` and `children`
/// name endpoints in the same [`AudioEndpoints`] collection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioEndpoint {
    /// The endpoint's id within its device.
    pub id: u8,
    /// What this endpoint can do.
    pub features: AudioFeatures,
    /// The stream this endpoint sends or receives, when it has one.
    pub address: Option<V2ipStreamSource>,
    /// The endpoint this one feeds into.
    pub parent: Option<u8>,
    /// The endpoints feeding into this one.
    pub children: Vec<u8>,
    /// Bitmask of the endpoints that may be routed to this one.
    pub inputs_available: Option<u32>,
    /// Bitmask of the endpoints currently routed to this one.
    pub inputs_routed: Option<u32>,
    /// The device holding the endpoint this one is linked to.
    pub linked_device: DeviceUid,
    /// The endpoint on `linked_device` this one is linked to.
    pub linked_endpoint: Option<u8>,
}

impl AudioEndpoint {
    /// The endpoint currently routed to this one, or `None` when none is.
    pub fn input(&self) -> Option<u8> {
        let routed = self.inputs_routed?;
        (0..32).find(|id| routed & (1 << id) != 0)
    }

    /// The endpoints that may be routed to this one.
    pub fn available_inputs(&self) -> Vec<u8> {
        let Some(mask) = self.inputs_available else {
            return Vec::new();
        };
        (0..32).filter(|id| mask & (1 << id) != 0).collect()
    }
}

/// The audio endpoints a device reports, in the order it reported them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioEndpoints {
    order: Vec<u8>,
    endpoints: BTreeMap<u8, AudioEndpoint>,
    status: BTreeMap<u8, AudioFeatures>,
    address: Option<SocketAddrV4>,
    aes67: Option<Aes67Export>,
}

impl AudioEndpoints {
    /// The device's own address and HTTP port, as its report gives them.
    pub fn address(&self) -> Option<SocketAddrV4> {
        self.address
    }

    pub(crate) fn set_address(&mut self, address: SocketAddrV4) {
        self.address = Some(address);
    }

    /// The device's AES67 export. `None` from a unit whose audio module
    /// reports none, and from one that may have restarted until it reports
    /// again: it was offline, its reboot toggle flipped, or it is about to
    /// reboot. What it reported before may no longer hold, and an encrypted
    /// flow played as an unencrypted one is loud noise.
    pub fn aes67(&self) -> Option<Aes67Export> {
        self.aes67
    }

    pub(crate) fn set_aes67(&mut self, export: Aes67Export) {
        self.aes67 = Some(export);
    }

    pub(crate) fn drop_aes67(&mut self) -> Option<Aes67Export> {
        self.aes67.take()
    }

    /// Adds an endpoint, replacing one with the same id and keeping its place
    /// in the reported order.
    pub(crate) fn add(&mut self, endpoint: AudioEndpoint) {
        if !self.endpoints.contains_key(&endpoint.id) {
            self.order.push(endpoint.id);
        }
        self.endpoints.insert(endpoint.id, endpoint);
    }

    /// The state endpoint `id` reports, on the bits of its features: `MUTE`
    /// while it is muted, `TRIGGER` while its trigger is active, and
    /// `AUDIO_LOCK` while its audio source is locked. `None` for an endpoint
    /// the device did not report.
    pub fn status(&self, id: u8) -> Option<AudioFeatures> {
        self.status.get(&id).copied()
    }

    pub(crate) fn set_status(&mut self, id: u8, status: AudioFeatures) {
        self.status.insert(id, status);
    }

    /// Routes endpoint `source` alone to endpoint `sink`, when `sink` can be
    /// routed to, reporting whether that changed it.
    pub(crate) fn route(&mut self, sink: u8, source: u8) -> bool {
        let Some(ep) = self.endpoints.get_mut(&sink) else {
            return false;
        };
        let routed = 1u32.checked_shl(u32::from(source));
        if ep.inputs_available.is_none() || routed.is_none() || ep.inputs_routed == routed {
            return false;
        }
        ep.inputs_routed = routed;
        true
    }

    /// Sets or clears `feature` in endpoint `id`'s state, reporting whether
    /// that changed it.
    pub(crate) fn switch_status(&mut self, id: u8, feature: AudioFeatures, on: bool) -> bool {
        let Some(status) = self.status.get_mut(&id) else {
            return false;
        };
        let bits = if on {
            status.0 | feature.0
        } else {
            status.0 & !feature.0
        };
        let changed = bits != status.0;
        status.0 = bits;
        changed
    }

    /// The endpoint with the given id.
    pub fn get(&self, id: u8) -> Option<&AudioEndpoint> {
        self.endpoints.get(&id)
    }

    pub(crate) fn get_mut(&mut self, id: u8) -> Option<&mut AudioEndpoint> {
        self.endpoints.get_mut(&id)
    }

    /// Every endpoint, in the order the device reported them.
    pub fn list(&self) -> impl Iterator<Item = &AudioEndpoint> {
        self.order.iter().filter_map(|id| self.endpoints.get(id))
    }

    /// The endpoints with no parent: the roots of the device's audio tree.
    pub fn roots(&self) -> impl Iterator<Item = &AudioEndpoint> {
        self.list().filter(|ep| ep.parent.is_none())
    }

    /// The first root that accepts audio.
    pub fn first_root_input(&self) -> Option<&AudioEndpoint> {
        self.roots()
            .find(|ep| ep.features.has(AudioFeatures::INPUT))
    }

    /// The first root that produces audio.
    pub fn first_root_output(&self) -> Option<&AudioEndpoint> {
        self.roots()
            .find(|ep| ep.features.has(AudioFeatures::OUTPUT))
    }

    /// Reports whether two collections describe the same tree.
    ///
    /// Only the id, the features and the parent are compared: the routing and
    /// link fields change on every report, and a device that re-sends an
    /// unchanged tree must not read as a new one.
    pub(crate) fn same_tree(&self, other: &Self) -> bool {
        self.endpoints.len() == other.endpoints.len()
            && self.endpoints.iter().all(|(id, ep)| {
                other
                    .endpoints
                    .get(id)
                    .is_some_and(|o| o.features == ep.features && o.parent == ep.parent)
            })
    }

    /// Reports whether every endpoint reports the same status in both, and the
    /// device the same AES67 export.
    pub(crate) fn same_status(&self, other: &Self) -> bool {
        self.status == other.status && self.aes67 == other.aes67
    }

    /// Records the endpoint and device one of these endpoints is linked to.
    pub(crate) fn apply_link(&mut self, link: &AudioLink) {
        if let Some(ep) = self.endpoints.get_mut(&link.endpoint) {
            ep.linked_device = link.linked_device;
            ep.linked_endpoint = Some(link.linked_endpoint);
        }
    }
}

/// One hop of an audio route: `source` on `source_device` feeds `sink` on
/// `sink_device`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioHop {
    /// The device holding the endpoint fed.
    pub sink_device: DeviceUid,
    /// The endpoint fed.
    pub sink: u8,
    /// The device holding the endpoint feeding it.
    pub source_device: DeviceUid,
    /// The endpoint feeding it.
    pub source: u8,
}

/// A link from an audio endpoint on this device to one on another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioLink {
    /// The local endpoint.
    pub endpoint: u8,
    /// The endpoint it is linked to.
    pub linked_endpoint: u8,
    /// The device holding the linked endpoint.
    pub linked_device: DeviceUid,
}
