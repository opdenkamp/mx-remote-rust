// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Replacing a unit of a mesh, and the settings a mesh keeps of its units.

use crate::wire::{DeviceFeature, DeviceUid};

/// The most units a controller lists as replaceable, and the most a unit
/// keeps of every controller together.
pub const MESH_REPLACE_UNITS_MAX: usize = 32;

/// The most characters of a bay name a replaceable unit's record carries.
pub const MESH_REPLACE_NAME_MAX: usize = 16;

/// The most bytes a unit's kept settings take, as they are carried: each
/// setting a byte of name length, the name, a byte of value length and the
/// value.
pub const MESH_CONFIG_MAX: usize = 1984;

/// A unit a controller can have replaced: it has bays on the controller, it
/// is not the controller, and it is offline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshReplaceUnit {
    /// The unit.
    pub uid: DeviceUid,
    /// Its [`DeviceFeature::V2IP_SOURCE`], [`DeviceFeature::V2IP_SINK`] and
    /// [`DeviceFeature::MULTIVIEWER`], which a unit replacing it must have
    /// too.
    pub features: DeviceFeature,
    /// Its first input bay on the controller, 0 when it has none.
    pub input: u16,
    /// Its first output bay on the controller, 0 when it has none.
    pub output: u16,
    /// The name of that input, at most [`MESH_REPLACE_NAME_MAX`] characters.
    pub input_name: String,
    /// The name of that output, at most [`MESH_REPLACE_NAME_MAX`] characters.
    pub output_name: String,
}

/// The units one device listed as replaceable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshReplaceUnits {
    /// The units are the sender's own controller, which is offline. A member
    /// lists its controller this way; a controller lists its own offline
    /// units.
    pub offline_controller: bool,
    /// The units, as many of the list as has arrived.
    pub units: Vec<MeshReplaceUnit>,
    /// How many units the whole list holds.
    pub total: u16,
}

/// A unit this client can ask to replace, and who to ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshReplaceable {
    /// The device that listed it, which a request to replace it goes to.
    pub lister: DeviceUid,
    /// The unit is the lister's own controller, which is offline.
    pub offline_controller: bool,
    /// The unit.
    pub unit: MeshReplaceUnit,
}

/// One setting a unit keeps for its mesh: an application configuration name
/// and its value, each at most 255 bytes.
///
/// A unit carries only the settings that differ from their default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshSetting {
    /// The configuration name, such as `led.status`.
    pub name: String,
    /// The value, as text.
    pub value: String,
}

impl MeshSetting {
    /// A setting of `name` to `value`.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// The length and crc32 of the settings a unit keeps for its mesh, as the
/// unit announces them. A unit announces them every 60 seconds while it is
/// in a mesh, and shortly after one of them changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshConfigDigest {
    /// The settings' length in bytes, as they are carried.
    pub length: u16,
    /// The crc32 of those bytes.
    pub crc32: u32,
    /// The unit lost its settings and announces defaults: a controller that
    /// keeps a record of it restores that record, whatever the length and
    /// crc32 say. Never set by a unit that predates the flag.
    pub lost: bool,
}

/// A unit's kept settings, as a device sent them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshConfig {
    /// The unit the settings belong to.
    pub subject: DeviceUid,
    /// The device that sent them.
    pub holder: DeviceUid,
    /// They are a copy `holder` keeps of `subject`, not its own: the
    /// controller keeps one of every member, and a member one of its
    /// controller.
    pub copy: bool,
    /// The unit lost its settings, and these are its defaults: a controller
    /// that keeps a record of it drops them. Only ever set on a unit's own
    /// settings, never on a copy.
    pub lost: bool,
    /// The settings, in the order they were sent.
    pub settings: Vec<MeshSetting>,
}

/// The most entries a controller's numbering holds: up to 256 bays of each
/// mode, as a unit walks them.
pub const MESH_BAYS_MAX: usize = 2 * 256;

/// One bay of a controller's numbering: the unit that owns it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshBay {
    /// An input, or else an output.
    pub input: bool,
    /// The bay number the controller gives it, as its `/port/list` `Bay`; 0
    /// is the controller's own.
    pub bay: u16,
    /// The unit's [`DeviceFeature::V2IP_SOURCE`],
    /// [`DeviceFeature::V2IP_SINK`] and [`DeviceFeature::MULTIVIEWER`] as the
    /// sender knows them, none when it doesn't.
    pub features: DeviceFeature,
    /// The unit that owns the bay.
    pub unit: DeviceUid,
}

/// A controller's numbering, as a device sent it: the controller its own,
/// a member the copy it keeps of its controller's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshBays {
    /// The controller the numbering is of.
    pub subject: DeviceUid,
    /// The device that sent it.
    pub holder: DeviceUid,
    /// It is a copy `holder` keeps of `subject`'s numbering.
    pub copy: bool,
    /// The bays that name a unit, inputs first, each mode by bay number; a
    /// bay naming none is left out.
    pub bays: Vec<MeshBay>,
}

/// The most fields a port's metadata holds.
pub const PORT_METADATA_FIELDS_MAX: usize = 16;

/// The most bytes a port's metadata takes, as it is carried: each field its
/// key, a NUL, its value and a NUL.
pub const PORT_METADATA_MAX: usize = 1024;

/// The longest key of a port's metadata, in characters.
pub const PORT_METADATA_KEY_MAX: usize = 31;

/// The longest value of a port's metadata, in characters of Latin-1.
pub const PORT_METADATA_VALUE_MAX: usize = 255;

/// The port metadata key holding a bay's long name.
///
/// A key starting with `_` is the system's: [`Remote::port_metadata`] does
/// not show one and [`Remote::set_port_metadata`] neither sets nor drops one.
///
/// [`Remote::port_metadata`]: crate::Remote::port_metadata
/// [`Remote::set_port_metadata`]: crate::Remote::set_port_metadata
pub const PORT_LONG_NAME_KEY: &str = "_name";

/// The shortest long name, in characters: a name of up to
/// [`BAY_NAME_WIRE_MAX`] is carried whole by every frame.
pub const PORT_LONG_NAME_MIN: usize = BAY_NAME_WIRE_MAX + 1;

/// The longest long name, in characters.
pub const PORT_LONG_NAME_MAX: usize = 32;

/// The longest bay name the mesh's other frames carry, in characters: a
/// rename and a bay's status keep a longer one's first this many.
pub const BAY_NAME_WIRE_MAX: usize = 15;

/// Whether `reported`, a bay name as a frame carried it, is the bay's long
/// name `long`: equal to it, or exactly its first [`BAY_NAME_WIRE_MAX`]
/// characters.
pub fn port_name_matches(reported: &str, long: &str) -> bool {
    reported == long || long.chars().take(BAY_NAME_WIRE_MAX).eq(reported.chars())
}

/// Whether `key` is a system key, which an installer neither sees nor sets.
pub(crate) fn reserved_metadata_key(key: &str) -> bool {
    key.starts_with('_')
}

/// A port of a mesh unit, as port metadata names it: the unit's input or its
/// output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshPort {
    /// The unit.
    pub unit: DeviceUid,
    /// The unit's input, or else its output.
    pub input: bool,
}

impl MeshPort {
    /// The input of `unit`.
    pub fn input(unit: DeviceUid) -> Self {
        Self { unit, input: true }
    }

    /// The output of `unit`.
    pub fn output(unit: DeviceUid) -> Self {
        Self { unit, input: false }
    }
}

/// One field an installer recorded about the device on a port, such as
/// `device_type` set to `Sony PlayStation 4`.
///
/// A key is 1 to [`PORT_METADATA_KEY_MAX`] characters of `A-Z`, `a-z`,
/// `0-9`, `_` and `-`. A value is 1 to [`PORT_METADATA_VALUE_MAX`]
/// characters of printable Latin-1 (U+0020 to U+007E, U+00A0 to U+00FF),
/// with no `"` or `\`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PortMetadataField {
    /// The key.
    pub key: String,
    /// The value.
    pub value: String,
}

impl PortMetadataField {
    /// A field of `key` set to `value`.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
        }
    }
}

/// The metadata of one port, its fields in the order they were set. No
/// fields means the port has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortMetadata {
    /// The port.
    pub port: MeshPort,
    /// The fields, in order; a key may repeat, as a unit carries it.
    pub fields: Vec<PortMetadataField>,
}

/// All the port metadata this client holds, with the generation it holds it
/// at: what a controller persists and restores.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortMetadataStore {
    /// The generation, which a controller raises by one on every change, and
    /// a unit takes from the index it last took whole.
    pub generation: u32,
    /// Every port holding metadata, each with at least one field, by port.
    pub ports: Vec<PortMetadata>,
}

#[cfg(test)]
mod long_name_tests {
    use super::*;

    #[test]
    fn a_reported_name_matches_whole_or_as_the_first_15_characters() {
        let long = "Living Room Projector";
        assert!(port_name_matches(long, long));
        assert!(port_name_matches("Living Room Pro", long));
        assert!(!port_name_matches("Living Room Pr", long), "14 characters");
        assert!(!port_name_matches("Living Room PrX", long));
        assert!(!port_name_matches("", long));
        let long = "Séjour Projecteur";
        assert!(port_name_matches("Séjour Projecte", long), "15 of them");
        assert!(!port_name_matches("Séjour Project", long), "14 of them");
    }
}
