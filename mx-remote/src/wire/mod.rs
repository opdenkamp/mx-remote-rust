// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The wire format: frame header, identifiers, opcodes and enumerations.
//!
//! The frame constructor, the socket write and the transmit path that joins
//! them all live here rather than on the public surface, and the first two are
//! reachable only from inside this module. Every frame is therefore built by
//! one function and written by one other, with the per-opcode protocol-floor
//! check between them: a send that skips the check cannot be written, because
//! there is nothing outside this module for it to call.
//!
//! The payload builders are the exception, and are not one: they assemble
//! bytes and have no way to reach a socket, so a caller holding one still has
//! to hand it to the transmit path to get it sent.
//!
//! A frame built outside this client, which a caller relays onto the mesh
//! whole, takes the one other way to the write. It addresses no device this
//! client knows of, so it has no floor to check.

mod bayconfig;
mod conn;
mod constants;
mod controller;
mod enums;
mod frame;
mod link;
mod mesh;
mod netif;
mod opcode;
mod osd;
mod payload;
mod rtp_jpeg;
mod signed;
mod text;
mod tx;
mod uid;

#[cfg(test)]
mod vectors;

pub use constants::*;
pub use enums::{
    AmpTestTone, BayFeatures, BayStatus, ControllerRole, DeviceFeature, EdidProfile, FirmwareType,
    LinkFeature, MeshOperationFlag, MeshOperationKind, MeshReplaceResult, MultiviewerAspectRatio,
    MultiviewerBool, MultiviewerEdidTemplate, MultiviewerHdcpMode, MultiviewerItcMode,
    MultiviewerOutputMode, MultiviewerPipPosition, MultiviewerPipSize, MultiviewerSource,
    MultiviewerViewMode, MxrSignalType, OsdCaptionAlign, OsdCaptionField, OsdCaptionFormat,
    OsdLogoField, OsdMessageFlag, OsdMessagePriority, OsdSyncSize, OsdSyncState, OsdSyncWhat,
    RcAction, RcKey, RcType, ThirdPartyVendorFlag, UnitCommandFlag, UnitCommandKind, UnitFlag,
    UnitPowerSave, UtpLinkSpeed, V2ipColourSpace, V2ipDeviceSetting, V2ipDownmixLevel,
    V2ipDownmixMode, V2ipFpgaFeature, V2ipPowerSaveLevel, V2ipPtpFlag, V2ipPtpLock, V2ipPtpMode,
    V2ipSdpClockMode, V2ipSdpClockState, V2ipSdpEncoding, V2ipSdpFlag, V2ipSdpMediaClock,
    V2ipSdpRefClock, V2ipTestPattern, V2ipTestcardFlag, V2ipToneMode, V2ipVlanFlag,
};
pub use netif::valid_addresses;
#[cfg(target_os = "espidf")]
pub use netif::{set_host_interfaces, HostInterface};
pub use rtp_jpeg::{
    rtp_jpeg_headers, rtp_jpeg_quant_tables, JpegFrame, RtpJpegAssembler, RTP_JPEG_SCAN_MAX,
};
pub use tx::SendError;
pub use uid::{BayUid, DeviceUid, UidParseError};

pub(crate) use bayconfig::{parse_bay_config, BayConfig, BAY_CONFIG_SIZE};
#[cfg(target_os = "linux")]
pub(crate) use conn::arrived_on;
#[cfg(test)]
pub(crate) use conn::loopback_only;
#[cfg(feature = "proxy")]
pub(crate) use conn::open_relay;
pub(crate) use conn::{is_timeout, open_preview, Announcer, Conn, Path, Reach};
pub(crate) use controller::*;
pub(crate) use frame::{Frame, DEVICE_NAME_LEN, FW_VERSION_LEN};
pub(crate) use frame::{HEADER_LEN, MAGIC};
pub(crate) use link::{udp_in_ethernet, Capture};
pub(crate) use mesh::*;
pub(crate) use netif::{address_of, broadcast_address, host_addresses};
pub(crate) use opcode::{audio_sub, mv_sub, op, Opcode};
pub(crate) use osd::*;
pub(crate) use payload::*;
pub(crate) use signed::unsigned;
#[cfg(feature = "auth")]
pub(crate) use signed::{FLAG_AUTH, FLAG_SEALED, STAMP_MASK, TRAILER_LEN};
pub(crate) use text::{cstr, cstr_mixed, from_latin1, latin1, to_latin1};
#[cfg(feature = "proxy")]
pub(crate) use tx::Wrap;
pub(crate) use tx::{Addressee, Endpoints, ProtocolTarget, Sent, Tx};
pub(crate) use uid::UID_LEN;

// Reached only from the test modules elsewhere in the crate, so they are cut
// from a release build rather than carried there behind an allow.
// Read only by the socket tests, which are Linux-only.
#[cfg(all(test, target_os = "linux"))]
pub(crate) use netif::{index_holding, name_holding};
#[cfg(test)]
pub(crate) use opcode::protocol_for;
