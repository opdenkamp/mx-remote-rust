// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Library, protocol and network constants.

/// Version of this library.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Highest MX Remote protocol version understood.
///
/// This is what a hello announces about this client, and it is not what any
/// frame is stamped with - `stamp_for` decides that per opcode. A peer holds
/// it as this client's ceiling, so understating it costs whatever the peer
/// then withholds.
///
/// A peer also sets this client's offline window from it: 15s from 0x20, and
/// 60s from 0x2A when the peer is itself on 0x2A.
///
/// It is the newest stamp, or [`ROUTE_OWN_PROTOCOL`] where that is newer: a
/// version that changes what a frame carries rather than which frames exist
/// stamps no opcode of its own.
pub const PROTOCOL_VERSION: u16 = 0x36;

/// The protocol version from which a unit flags a route made on the
/// output's own unit in `MX_ROUTE`, which stays stamped 0x01.
pub const ROUTE_OWN_PROTOCOL: u16 = 0x36;

/// The protocol version from which a unit holds a membership token: it reads
/// one on a register or promotion and reports it in its membership reports.
/// `MESH_OPERATION` itself stays stamped 0x1D.
pub const MESH_TOKEN_PROTOCOL: u16 = 0x35;

/// The protocol version from which an amplifier takes the
/// [`AMP_TEST_TONE`](crate::UnitCommandKind::AMP_TEST_TONE) and
/// [`AMP_VOLUME_BACKUP`](crate::UnitCommandKind::AMP_VOLUME_BACKUP) unit
/// commands, and reports its volume backup in its Dolby settings. An older
/// amplifier ignores both commands.
pub(crate) const AMP_UNIT_PROTOCOL: u16 = 0x39;

/// UDP port used in broadcast mode.
pub const BROADCAST_PORT: u16 = 8811;

/// Multicast group address used for discovery.
pub const MULTICAST_IP: std::net::Ipv4Addr = std::net::Ipv4Addr::new(224, 8, 8, 8);

/// UDP port used in multicast mode.
pub const MULTICAST_PORT: u16 = 8812;

/// UDP port of a OneIP controller's driver proxy, on its customer network
/// address. A driver joins it there and sends from the same port.
pub const PROXY_PORT: u16 = 8813;

/// Default destination UDP port of a OneIP video stream.
pub const V2IP_PORT_VIDEO: u16 = 50020;

/// Default destination UDP port of a OneIP ancillary-data stream.
pub const V2IP_PORT_ANC: u16 = 50021;

/// Default destination UDP port of a OneIP audio stream.
pub const V2IP_PORT_AUDIO: u16 = 50022;

/// Destination UDP port of a OneIP audio stream while its unit's AES67 flow
/// is on: the RTP port AES67 receivers listen on by default.
pub const V2IP_PORT_AES67: u16 = 5004;

/// Destination UDP port of a OneIP unit's live preview, RFC 2435 RTP/JPEG
/// sent to the group the unit reports.
pub const V2IP_PREVIEW_PORT: u16 = 50024;

/// Sample rate a OneIP audio stream uses when none is given.
pub const V2IP_AUDIO_DEFAULT_SAMPLE_RATE: u32 = 48000;

/// Channel count a OneIP audio stream uses when none is given.
pub const V2IP_AUDIO_DEFAULT_CHANNELS: u8 = 2;

/// Lowest channel count a OneIP audio stream accepts.
pub const V2IP_AUDIO_MIN_CHANNELS: u8 = 1;

/// Highest channel count a OneIP audio stream accepts.
pub const V2IP_AUDIO_MAX_CHANNELS: u8 = 8;

/// Lowest valid encoder TX rate, in units of 10Mb/s.
///
/// A OneIP device-config sender with no rate to offer puts a value outside
/// [`V2IP_SOURCE_RATE_MIN`]..=[`V2IP_SOURCE_RATE_MAX`] in `tx_rate`; the
/// firmware drops that as invalid and keeps the rate it already had, which is
/// what stops an address-only or scaling-only write from resetting a peer.
pub const V2IP_SOURCE_RATE_MIN: u8 = 5;

/// Highest valid encoder TX rate, in units of 10Mb/s. See [`V2IP_SOURCE_RATE_MIN`].
pub const V2IP_SOURCE_RATE_MAX: u8 = 100;

/// The infrared profile an output's port reports when it follows the device's
/// global one.
pub const V2IP_IR_PROFILE_NOT_SET: i8 = -1;

/// One past the highest infrared profile: the default profile is 0, the Atlona
/// profile 1, and user-defined profiles 1 to 16 are 2 to 17.
pub const V2IP_IR_PROFILE_MAX: i8 = 18;

/// Marks a DSCP byte as carrying a value.
///
/// DSCP 0 (CS0) is a legal marking, so the byte needs a bit of its own to
/// separate "no marking" from CS0; it is OR'd in alongside the value.
pub const V2IP_DSCP_SET: u8 = 0x80;

/// Highest DSCP value; the marking occupies the upper 6 bits of the IPv4 TOS byte.
pub const V2IP_DSCP_MAX: u8 = 63;

/// CS2, the marking the video processor applies at boot and the value firmware
/// falls back to when a peer sends none.
pub const V2IP_DSCP_DEFAULT: u8 = 16;

/// Bytes a time zone's IANA name takes on the wire, its terminating NUL
/// included.
pub const TIME_ZONE_NAME_LEN: usize = 48;

/// Bytes a time zone's POSIX rule takes on the wire, its terminating NUL
/// included.
pub const TIME_ZONE_RULE_LEN: usize = 64;

/// The bit of a OneIP settings block's second valid word that carries the
/// downmix.
pub(crate) const V2IP_SETTING_EXT_DOWNMIX: u32 = 1 << 0;

/// The bit of a OneIP settings block's second valid word that carries the
/// locale.
pub(crate) const V2IP_SETTING_EXT_LOCALE: u32 = 1 << 1;

/// The longest locale name a OneIP device reports or takes, in bytes.
pub const V2IP_LOCALE_MAX: usize = 8;
