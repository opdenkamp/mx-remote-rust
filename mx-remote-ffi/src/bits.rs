// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The names behind the words the API hands over as plain integers.
//!
//! A feature word, a status word and a key code all cross the boundary as the
//! integer the wire carried, because firmware sets bits and sends values this
//! library has no name for and folding those onto a known set would lose them.
//! What a caller needs alongside is the names, so that every consumer does not
//! end up keeping its own copy of each bit position - which is the drift these
//! definitions exist to end.
//!
//! The values are spelled out rather than derived from the core crate's own
//! constants: cbindgen transliterates a constant's expression into the header
//! and cannot evaluate a call, so `DeviceFeature::IR_RX.bits()` would reach C
//! as text it cannot compile. `constants_match_the_core_crate` in
//! `tests/abi.rs` is what holds the two copies to the same values, and
//! `every_core_bit_has_a_name_here` is what stops one being added on one side
//! alone.

use mx_remote::{BayStatus, MxrSignalType};

use crate::abi::guard;

/// The signal format a device reports, packed into one 16-bit word.
///
/// Read it with the `mxr_signal_type_*` functions rather than by shifting it
/// directly: the bit depth in it is an index into a table rather than a depth,
/// and two different encodings both mean "nothing configured".
pub type mxr_signal_type_t = u16;

// ---- what a device says it can do, in `mxr_device_info_t::features` ----

/// Receives infrared.
pub const MXR_FEATURE_IR_RX: u32 = 1 << 0;

/// Transmits infrared.
pub const MXR_FEATURE_IR_TX: u32 = 1 << 1;

/// Speaks CEC.
pub const MXR_FEATURE_CEC: u32 = 1 << 2;

/// Acts as a OneIP stream source.
pub const MXR_FEATURE_V2IP_SOURCE: u32 = 1 << 3;

/// Acts as a OneIP stream sink.
pub const MXR_FEATURE_V2IP_SINK: u32 = 1 << 4;

/// Routes video.
pub const MXR_FEATURE_VIDEO_ROUTING: u32 = 1 << 5;

/// Routes audio.
pub const MXR_FEATURE_AUDIO_ROUTING: u32 = 1 << 6;

/// Controls volume.
pub const MXR_FEATURE_VOLUME_CONTROL: u32 = 1 << 7;

/// Supports audio return.
pub const MXR_FEATURE_AUDIO_RETURN: u32 = 1 << 8;

/// Passes remote-control commands through.
pub const MXR_FEATURE_REMOTE_CONTROL: u32 = 1 << 9;

/// Installer setup has been completed.
pub const MXR_FEATURE_SETUP_COMPLETED: u32 = 1 << 10;

/// Is the master of its mesh.
pub const MXR_FEATURE_MESH_MASTER: u32 = 1 << 11;

/// Has a notification pending.
pub const MXR_FEATURE_STATUS_NOTIFY: u32 = 1 << 12;

/// Has a warning pending.
pub const MXR_FEATURE_STATUS_WARNING: u32 = 1 << 13;

/// Has an error pending.
pub const MXR_FEATURE_STATUS_ERROR: u32 = 1 << 14;

/// Is about to reboot.
pub const MXR_FEATURE_STATUS_REBOOT: u32 = 1 << 15;

/// Is a member of a mesh.
pub const MXR_FEATURE_MESH_MEMBER: u32 = 1 << 16;

/// Is an audio amplifier.
pub const MXR_FEATURE_AUDIO_AMPLIFIER: u32 = 1 << 17;

/// Is still booting.
pub const MXR_FEATURE_BOOTING: u32 = 1 << 18;

/// Is a management client rather than a device.
pub const MXR_FEATURE_MANAGER: u32 = 1 << 19;

/// Is in power-save mode.
pub const MXR_FEATURE_STATUS_POWER_SAVE: u32 = 1 << 20;

/// Supports meshing.
pub const MXR_FEATURE_MESH: u32 = 1 << 21;

/// Is a multiviewer.
pub const MXR_FEATURE_MULTIVIEWER: u32 = 1 << 22;

/// Has crashed since it last booted.
pub const MXR_FEATURE_STATUS_CRASHED: u32 = 1 << 23;

/// Supports video walls.
pub const MXR_FEATURE_VIDEO_WALL: u32 = 1 << 24;

/// Initialises the configuration it broadcasts.
///
/// Firmware without this bit sends a device configuration built over
/// uninitialised memory, so fields it did not mean to write carry junk.
pub const MXR_FEATURE_CONFIG_INITIALISED: u32 = 1 << 25;

/// Receives one or more peers only by broadcast: the multicast path from that
/// peer is faulty, which is not necessarily this device. A peer whose multicast
/// reaches no one makes every device set it.
pub const MXR_FEATURE_STATUS_MCAST_FAULT: u32 = 1 << 26;

/// Powers its video processor down in power save. A device without it refuses
/// to enter power save.
pub const MXR_FEATURE_POWER_SAVE: u32 = 1 << 27;

/// Tags its uplink by the VLAN configuration it reports, and takes one written
/// to it.
pub const MXR_FEATURE_VLAN: u32 = 1 << 28;

/// Copies the overlay settings and logos of another unit when asked.
pub const MXR_FEATURE_OSD_SYNC: u32 = 1 << 29;

/// Is downloading or installing a firmware or video processor upgrade.
/// `MXR_FEATURE_STATUS_REBOOT` follows when it reboots to complete it.
pub const MXR_FEATURE_STATUS_UPGRADING: u32 = 1 << 30;

/// Flips on every reboot, so a peer that sees it change knows the device restarted.
pub const MXR_FEATURE_BOOT_BIT: u32 = 1 << 31;

// ---- what a bay is wired for, in `mxr_bay_info_t::features` ----

/// HDMI output.
pub const MXR_BAY_HDMI_OUT: u32 = 1 << 0;

/// HDMI input.
pub const MXR_BAY_HDMI_IN: u32 = 1 << 1;

/// Digital audio output.
pub const MXR_BAY_AUDIO_DIG_OUT: u32 = 1 << 2;

/// Digital audio input.
pub const MXR_BAY_AUDIO_DIG_IN: u32 = 1 << 3;

/// Analogue audio output.
pub const MXR_BAY_AUDIO_ANA_OUT: u32 = 1 << 4;

/// Analogue audio input.
pub const MXR_BAY_AUDIO_ANA_IN: u32 = 1 << 5;

/// Infrared input.
pub const MXR_BAY_IR_IN: u32 = 1 << 6;

/// Infrared output.
pub const MXR_BAY_IR_OUT: u32 = 1 << 7;

/// Amplified audio output.
pub const MXR_BAY_AUDIO_AMP_OUT: u32 = 1 << 8;

/// Remote-control output.
pub const MXR_BAY_RC_OUT: u32 = 1 << 9;

/// Remote-control input.
pub const MXR_BAY_RC_IN: u32 = 1 << 10;

/// Dolby decoding.
pub const MXR_BAY_DOLBY: u32 = 1 << 11;

/// Switches itself off when idle.
pub const MXR_BAY_AUTO_OFF: u32 = 1 << 12;

/// Is a remote OneIP source.
pub const MXR_BAY_V2IP_SOURCE_REMOTE: u32 = 1 << 13;

/// Is a remote OneIP sink.
pub const MXR_BAY_V2IP_SINK_REMOTE: u32 = 1 << 14;

/// Is a local OneIP source.
pub const MXR_BAY_V2IP_SOURCE_LOCAL: u32 = 1 << 15;

/// Is a local OneIP sink.
pub const MXR_BAY_V2IP_SINK_LOCAL: u32 = 1 << 16;

// ---- the live status of a bay, in `mxr_signal_details_t::status` ----
//
// Bits 16-19 and 22-23 are bit-fields rather than flags. Read them with
// `mxr_bay_status_rc_type()` and `mxr_bay_status_hdcp()`.

/// The bay reports a fault.
pub const MXR_BAY_STATUS_FAULT: u32 = 1 << 0;

/// The bay is hidden from the user interface.
pub const MXR_BAY_STATUS_HIDDEN: u32 = 1 << 1;

/// The amplifier zone the bay drives is powered on.
pub const MXR_BAY_STATUS_POWERED: u32 = 1 << 2;

/// A signal is present.
pub const MXR_BAY_STATUS_SIGNAL_DETECTED: u32 = 1 << 3;

/// Hot-plug detect is asserted.
pub const MXR_BAY_STATUS_HPD_DETECTED: u32 = 1 << 4;

/// The signal is scrambled.
pub const MXR_BAY_STATUS_SIGNAL_SCRAMBLE: u32 = 1 << 5;

/// An HDBaseT link is up.
pub const MXR_BAY_STATUS_HDBT_CONNECTED: u32 = 1 << 6;

/// A CEC device answered.
pub const MXR_BAY_STATUS_CEC_DETECTED: u32 = 1 << 7;

/// The attached device was powered on.
pub const MXR_BAY_STATUS_POWERED_ON: u32 = 1 << 8;

/// The attached device was powered off.
pub const MXR_BAY_STATUS_POWERED_OFF: u32 = 1 << 9;

/// Audio return over HDMI is active.
pub const MXR_BAY_STATUS_AUDIO_ARC_HDMI: u32 = 1 << 10;

/// Audio return over optical is active.
pub const MXR_BAY_STATUS_AUDIO_ARC_OPTIC: u32 = 1 << 11;

/// Audio return over analogue is active.
pub const MXR_BAY_STATUS_AUDIO_ARC_ANALOG: u32 = 1 << 12;

/// The bay is offline.
pub const MXR_BAY_STATUS_OFFLINE: u32 = 1 << 13;

/// The OneIP decoder is disabled.
pub const MXR_BAY_STATUS_DECODER_DISABLE: u32 = 1 << 14;

/// The OneIP encoder is disabled.
pub const MXR_BAY_STATUS_ENCODER_DISABLE: u32 = 1 << 15;

/// CEC is switched off for this bay.
pub const MXR_BAY_STATUS_CEC_DISABLED: u32 = 1 << 20;

/// The OneIP encoder reports an error.
pub const MXR_BAY_STATUS_ENCODER_ERROR: u32 = 1 << 21;

/// The bay's name was generated - a default, or taken from CEC or the EDID -
/// rather than set by a user. A device that predates this bit never sets it,
/// so a clear bit does not prove a user set the name.
pub const MXR_BAY_STATUS_AUTO_NAME: u32 = 1 << 24;

/// The device lost its settings, so the bay's name and hidden flag are its
/// defaults: the library keeps the ones it already holds until the bit
/// clears. A device that predates this bit never sets it.
pub const MXR_BAY_STATUS_SETTINGS_LOST: u32 = 1 << 25;

// ---- what an audio endpoint can do, in `mxr_audio_endpoint_t::features` ----

/// Accepts audio.
pub const MXR_AUDIO_INPUT: u32 = 1 << 0;

/// Produces audio.
pub const MXR_AUDIO_OUTPUT: u32 = 1 << 1;

/// Sends a OneIP audio stream.
pub const MXR_AUDIO_V2IP_TX: u32 = 1 << 2;

/// Receives a OneIP audio stream.
pub const MXR_AUDIO_V2IP_RX: u32 = 1 << 3;

/// Carries HDMI audio.
pub const MXR_AUDIO_HDMI: u32 = 1 << 4;

/// Is an analogue RCA connector.
pub const MXR_AUDIO_RCA: u32 = 1 << 5;

/// Is an S/PDIF connector.
pub const MXR_AUDIO_SPDIF: u32 = 1 << 6;

/// Drives a trigger output.
pub const MXR_AUDIO_TRIGGER: u32 = 1 << 7;

/// Can be muted.
pub const MXR_AUDIO_MUTE: u32 = 1 << 8;

/// Can be routed to as an input.
pub const MXR_AUDIO_ROUTE_INPUT: u32 = 1 << 9;

/// Can be routed from as an output.
pub const MXR_AUDIO_ROUTE_OUTPUT: u32 = 1 << 10;

/// Accepts "no input" as a route.
pub const MXR_AUDIO_ROUTE_IN_NONE: u32 = 1 << 11;

/// Is an amplifier output.
pub const MXR_AUDIO_AMP_OUTPUT: u32 = 1 << 12;

/// Has a volume control.
pub const MXR_AUDIO_VOLUME_CONTROL: u32 = 1 << 13;

/// Has a gain control.
pub const MXR_AUDIO_GAIN_CONTROL: u32 = 1 << 14;

/// Keeps its audio source when the video route changes, while locked.
pub const MXR_AUDIO_AUDIO_LOCK: u32 = 1 << 15;

// ---- remote-control keys, for `mxr_send_key()` ----
//
// A key above the last named here is sent as it is given: the range from
// `MXR_KEY_CUSTOM_CEC` carries a raw CEC user-control code and the one from
// `MXR_KEY_CUSTOM_SKY` a raw Sky code, each as the base plus the code.

/// Digit 0.
pub const MXR_KEY_NUM0: u16 = 0;

/// Digit 1.
pub const MXR_KEY_NUM1: u16 = 1;

/// Digit 2.
pub const MXR_KEY_NUM2: u16 = 2;

/// Digit 3.
pub const MXR_KEY_NUM3: u16 = 3;

/// Digit 4.
pub const MXR_KEY_NUM4: u16 = 4;

/// Digit 5.
pub const MXR_KEY_NUM5: u16 = 5;

/// Digit 6.
pub const MXR_KEY_NUM6: u16 = 6;

/// Digit 7.
pub const MXR_KEY_NUM7: u16 = 7;

/// Digit 8.
pub const MXR_KEY_NUM8: u16 = 8;

/// Digit 9.
pub const MXR_KEY_NUM9: u16 = 9;

/// Confirm the highlighted item.
pub const MXR_KEY_SELECT: u16 = 10;

/// Go back one step.
pub const MXR_KEY_BACK: u16 = 11;

/// Navigate up.
pub const MXR_KEY_UP: u16 = 12;

/// Navigate down.
pub const MXR_KEY_DOWN: u16 = 13;

/// Navigate left.
pub const MXR_KEY_LEFT: u16 = 14;

/// Navigate right.
pub const MXR_KEY_RIGHT: u16 = 15;

/// Open the main menu.
pub const MXR_KEY_MENU: u16 = 16;

/// Open the content menu.
pub const MXR_KEY_CONTENT_MENU: u16 = 17;

/// Next channel.
pub const MXR_KEY_CHANNEL_UP: u16 = 18;

/// Previous channel.
pub const MXR_KEY_CHANNEL_DOWN: u16 = 19;

/// Start playback.
pub const MXR_KEY_PLAY: u16 = 20;

/// Pause playback.
pub const MXR_KEY_PAUSE: u16 = 21;

/// Stop playback.
pub const MXR_KEY_STOP: u16 = 22;

/// Start recording.
pub const MXR_KEY_RECORD: u16 = 23;

/// Fast forward.
pub const MXR_KEY_FAST_FORWARD: u16 = 24;

/// Rewind.
pub const MXR_KEY_REWIND: u16 = 25;

/// Red colour key.
pub const MXR_KEY_RED: u16 = 26;

/// Green colour key.
pub const MXR_KEY_GREEN: u16 = 27;

/// Yellow colour key.
pub const MXR_KEY_YELLOW: u16 = 28;

/// Blue colour key.
pub const MXR_KEY_BLUE: u16 = 29;

/// Open help.
pub const MXR_KEY_HELP: u16 = 30;

/// Show information.
pub const MXR_KEY_INFORMATION: u16 = 31;

/// Open teletext.
pub const MXR_KEY_TEXT: u16 = 32;

/// Open the programme guide.
pub const MXR_KEY_GUIDE: u16 = 33;

/// Open video on demand.
pub const MXR_KEY_VIDEO_ON_DEMAND: u16 = 34;

/// Return to the previous channel.
pub const MXR_KEY_PREVIOUS_CHANNEL: u16 = 80;

/// Toggle 3D mode.
pub const MXR_KEY_MODE_3D: u16 = 81;

/// Toggle subtitles.
pub const MXR_KEY_SUBTITLE: u16 = 82;

/// Select an audio track.
pub const MXR_KEY_SOUND_SELECT: u16 = 83;

/// Select an input.
pub const MXR_KEY_INPUT_SELECT: u16 = 84;

/// Eject the medium.
pub const MXR_KEY_EJECT: u16 = 85;

/// Next chapter.
pub const MXR_KEY_NEXT_CHAPTER: u16 = 86;

/// Previous chapter.
pub const MXR_KEY_PREV_CHAPTER: u16 = 87;

/// Open interactive services.
pub const MXR_KEY_INTERACTIVE: u16 = 128;

/// Open search.
pub const MXR_KEY_SEARCH: u16 = 129;

/// Sky home key.
pub const MXR_KEY_SKY: u16 = 130;

/// Base of the range carrying a raw CEC user-control code.
pub const MXR_KEY_CUSTOM_CEC: u16 = 1280;

/// Base of the range carrying a raw Sky key code.
pub const MXR_KEY_CUSTOM_SKY: u16 = 2048;

// ---- multiviewer settings, for the `mxr_set_multiviewer_*` calls ----
//
// The same values come back in `mxr_multiviewer_status_t`, whose fields are
// the wire's bytes rather than a decoded set: a multiviewer running firmware
// newer than this library reports a mode named here by none of these, and
// passing it through is what lets a caller see it at all.

// What a mesh operation asks, in `mxr_mesh_operation_t::kind`. An operation
// this library has no name for arrives with its wire value unchanged.

/// The target joins the mesh of the controller `param` names.
pub const MXR_MESH_OP_REGISTER: u8 = 0;

/// The target leaves the mesh of the controller `param` names.
pub const MXR_MESH_OP_UNREGISTER: u8 = 1;

/// The unit `param` names takes the target's place in the mesh.
pub const MXR_MESH_OP_REPLACE: u8 = 2;

/// The target picks new stream addresses.
pub const MXR_MESH_OP_REGENERATE_ADDRESSES: u8 = 3;

/// The target announces itself as a mesh controller; `param` carries its
/// priority and installer id.
pub const MXR_MESH_OP_REPORT_CONTROLLER: u8 = 4;

/// The target takes over as mesh controller from the unit `param` names.
pub const MXR_MESH_OP_PROMOTE_CONTROLLER: u8 = 5;

/// The target hands its source addresses back to automatic assignment.
pub const MXR_MESH_OP_AUTO_ADDRESSES: u8 = 6;

/// The target takes over as PTP grandmaster from the sender.
pub const MXR_MESH_OP_PTP_TAKE_OVER: u8 = 7;

/// The sender reports the target as its mesh controller.
pub const MXR_MESH_OP_REPORT_MEMBERSHIP: u8 = 0xFF;

// The flags of a mesh operation, in `mxr_mesh_operation_t::flags`.

/// With `MXR_MESH_OP_PROMOTE_CONTROLLER`: the promotion corrects a member
/// that reports another controller, rather than taking over a mesh.
pub const MXR_MESH_OP_FLAG_PROMOTE_CORRECTIVE: u32 = 1 << 0;

/// The multiviewer reports no window layout.
pub const MXR_MV_VIEW_MODE_UNKNOWN: u8 = 0;

/// One full-screen window.
pub const MXR_MV_VIEW_MODE_SINGLE: u8 = 1;

/// Picture in picture.
pub const MXR_MV_VIEW_MODE_PIP: u8 = 2;

/// Two windows, large.
pub const MXR_MV_VIEW_MODE_TWO_SCREEN_LARGE: u8 = 3;

/// Two windows, small.
pub const MXR_MV_VIEW_MODE_TWO_SCREEN_SMALL: u8 = 4;

/// Three windows, large.
pub const MXR_MV_VIEW_MODE_THREE_SCREEN_LARGE: u8 = 5;

/// Three windows, small.
pub const MXR_MV_VIEW_MODE_THREE_SCREEN_SMALL: u8 = 6;

/// Four windows, equal size.
pub const MXR_MV_VIEW_MODE_FOUR_SCREEN_EQUAL: u8 = 7;

/// Four windows, small.
pub const MXR_MV_VIEW_MODE_FOUR_SCREEN_SMALL: u8 = 8;

/// The multiviewer reports no picture-in-picture position.
pub const MXR_MV_PIP_POSITION_UNKNOWN: u8 = 0;

/// Top left.
pub const MXR_MV_PIP_POSITION_LEFT_TOP: u8 = 1;

/// Bottom left.
pub const MXR_MV_PIP_POSITION_LEFT_BOTTOM: u8 = 2;

/// Top right.
pub const MXR_MV_PIP_POSITION_RIGHT_TOP: u8 = 3;

/// Bottom right.
pub const MXR_MV_PIP_POSITION_RIGHT_BOTTOM: u8 = 4;

/// The multiviewer reports no picture-in-picture size.
pub const MXR_MV_PIP_SIZE_UNKNOWN: u8 = 0;

/// Small.
pub const MXR_MV_PIP_SIZE_SMALL: u8 = 1;

/// Medium.
pub const MXR_MV_PIP_SIZE_MEDIUM: u8 = 2;

/// Large.
pub const MXR_MV_PIP_SIZE_LARGE: u8 = 3;

/// The multiviewer reports no output mode.
pub const MXR_MV_OUTPUT_UNKNOWN: u8 = 0;

/// 4096x2160p60.
pub const MXR_MV_OUTPUT_DCI4K_P60: u8 = 1;

/// 4096x2160p50.
pub const MXR_MV_OUTPUT_DCI4K_P50: u8 = 2;

/// 3840x2160p60.
pub const MXR_MV_OUTPUT_UHD_P60: u8 = 3;

/// 3840x2160p50.
pub const MXR_MV_OUTPUT_UHD_P50: u8 = 4;

/// 3840x2160p30.
pub const MXR_MV_OUTPUT_UHD_P30: u8 = 5;

/// 3840x2160p25.
pub const MXR_MV_OUTPUT_UHD_P25: u8 = 6;

/// 1920x1200p60, reduced blanking.
pub const MXR_MV_OUTPUT_WUXGA_P60_RB: u8 = 7;

/// 1920x1080p60.
pub const MXR_MV_OUTPUT_HD1080_P60: u8 = 8;

/// 1920x1080p50.
pub const MXR_MV_OUTPUT_HD1080_P50: u8 = 9;

/// 1360x768p60.
pub const MXR_MV_OUTPUT_WXGA_P60: u8 = 10;

/// 1280x800p60.
pub const MXR_MV_OUTPUT_WXGA800_P60: u8 = 11;

/// 1280x720p60.
pub const MXR_MV_OUTPUT_HD720_P60: u8 = 12;

/// 1280x720p50.
pub const MXR_MV_OUTPUT_HD720_P50: u8 = 13;

/// 1024x768p60.
pub const MXR_MV_OUTPUT_XGA_P60: u8 = 14;

/// The multiviewer reports no HDCP mode.
pub const MXR_MV_HDCP_UNKNOWN: u8 = 0;

/// HDCP 1.4.
pub const MXR_MV_HDCP_V14: u8 = 1;

/// HDCP 2.2.
pub const MXR_MV_HDCP_V22: u8 = 2;

/// Content protection off.
pub const MXR_MV_HDCP_OFF: u8 = 3;

/// The multiviewer reports no EDID template.
pub const MXR_MV_EDID_UNKNOWN: u8 = 0;

/// 4K2K60 4:4:4, stereo 2.0.
pub const MXR_MV_EDID_4K2K60_444_STEREO: u8 = 1;

/// 4K2K60 4:4:4, Dolby/DTS 5.1.
pub const MXR_MV_EDID_4K2K60_444_DOLBY_DTS_51: u8 = 2;

/// 4K2K60 4:4:4, HD audio 7.1.
pub const MXR_MV_EDID_4K2K60_444_HD_AUDIO_71: u8 = 3;

/// 4K2K30 4:4:4, stereo 2.0.
pub const MXR_MV_EDID_4K2K30_444_STEREO: u8 = 4;

/// 4K2K30 4:4:4, Dolby/DTS 5.1.
pub const MXR_MV_EDID_4K2K30_444_DOLBY_DTS_51: u8 = 5;

/// 4K2K30 4:4:4, HD audio 7.1.
pub const MXR_MV_EDID_4K2K30_444_HD_AUDIO_71: u8 = 6;

/// 1080p, stereo 2.0.
pub const MXR_MV_EDID_1080P_STEREO: u8 = 7;

/// 1080p, Dolby/DTS 5.1.
pub const MXR_MV_EDID_1080P_DOLBY_DTS_51: u8 = 8;

/// 1080p, HD audio 7.1.
pub const MXR_MV_EDID_1080P_HD_AUDIO_71: u8 = 9;

/// 1920x1200, stereo 2.0.
pub const MXR_MV_EDID_1920X1200_STEREO: u8 = 10;

/// 1680x1050, stereo 2.0.
pub const MXR_MV_EDID_1680X1050_STEREO: u8 = 11;

/// 1600x1200, stereo 2.0.
pub const MXR_MV_EDID_1600X1200_STEREO: u8 = 12;

/// 1440x900, stereo 2.0.
pub const MXR_MV_EDID_1440X900_STEREO: u8 = 13;

/// 1360x768, stereo 2.0.
pub const MXR_MV_EDID_1360X768_STEREO: u8 = 14;

/// 1280x1024, stereo 2.0.
pub const MXR_MV_EDID_1280X1024_STEREO: u8 = 15;

/// 1024x768, stereo 2.0.
pub const MXR_MV_EDID_1024X768_STEREO: u8 = 16;

/// 720p, stereo 2.0.
pub const MXR_MV_EDID_720P_STEREO: u8 = 17;

/// Whatever the display connected to the HDMI output presents. The template a
/// multiviewer leaves the factory with.
pub const MXR_MV_EDID_COPY_OUTPUT: u8 = 18;

/// The EDID loaded onto the device.
pub const MXR_MV_EDID_CUSTOM: u8 = 19;

/// The multiviewer reports no IT-content mode.
pub const MXR_MV_ITC_UNKNOWN: u8 = 0;

/// Video content.
pub const MXR_MV_ITC_VIDEO: u8 = 1;

/// PC content.
pub const MXR_MV_ITC_PC: u8 = 2;

/// The multiviewer reports no aspect ratio.
pub const MXR_MV_ASPECT_UNKNOWN: u8 = 0;

/// Fill the window.
pub const MXR_MV_ASPECT_FULL: u8 = 1;

/// 16:9.
pub const MXR_MV_ASPECT_RATIO_16_9: u8 = 2;

/// Off.
pub const MXR_MV_BOOL_OFF: u8 = 0;

/// On.
pub const MXR_MV_BOOL_ON: u8 = 1;

/// The multiviewer reports no value.
pub const MXR_MV_BOOL_UNKNOWN: u8 = 255;

/// The multiviewer reports no source.
pub const MXR_MV_SOURCE_UNKNOWN: u8 = 0;

/// Input 1.
pub const MXR_MV_SOURCE_INPUT_1: u8 = 1;

/// Input 2.
pub const MXR_MV_SOURCE_INPUT_2: u8 = 2;

/// Input 3.
pub const MXR_MV_SOURCE_INPUT_3: u8 = 3;

/// Input 4.
pub const MXR_MV_SOURCE_INPUT_4: u8 = 4;

// ---- OneIP device settings, in `mxr_v2ip_device_settings_t` ----

/// Disables the decoder while the display is off.
pub const MXR_V2IP_SETTING_SINK_CHECK_POWER: u32 = 1 << 0;

/// Disables the HDMI output while there is no signal.
pub const MXR_V2IP_SETTING_SINK_OFF_NO_SIGNAL: u32 = 1 << 1;

/// Sends infrared modulated.
pub const MXR_V2IP_SETTING_IR_TX_MODULATED: u32 = 1 << 2;

/// Lights the status LED.
pub const MXR_V2IP_SETTING_STATUS_LED: u32 = 1 << 3;

/// Lights the network port LEDs.
pub const MXR_V2IP_SETTING_NETWORK_LED: u32 = 1 << 4;

/// Runs the fan in quiet mode.
pub const MXR_V2IP_SETTING_FAN_QUIET: u32 = 1 << 5;

/// Accepts CEC combo keys.
pub const MXR_V2IP_SETTING_CEC_COMBO_KEYS: u32 = 1 << 6;

/// Accepts CEC combo keys for the device's own input.
pub const MXR_V2IP_SETTING_CEC_COMBO_INPUT: u32 = 1 << 7;

/// The global infrared port's profile, carried in `ir_profile`.
pub const MXR_V2IP_SETTING_IR_PROFILE: u32 = 1 << 8;

/// The output infrared port's profile, carried in `ir_profile_sink`.
pub const MXR_V2IP_SETTING_IR_PROFILE_SINK: u32 = 1 << 9;

/// The stored infrared profiles, carried in `ir_profiles`. Never written.
pub const MXR_V2IP_SETTING_IR_PROFILES: u32 = 1 << 10;

/// The idle minutes before the device powers down, carried in
/// `mxr_v2ip_power_save_t.auto_minutes`.
pub const MXR_V2IP_SETTING_AUTO_POWER_SAVE: u32 = 1 << 11;

/// The daily power save windows, carried in `mxr_v2ip_power_save_t`'s `start`
/// and `end`.
pub const MXR_V2IP_SETTING_POWER_SAVE_SCHEDULE: u32 = 1 << 12;

/// The device's clock has been set, on/off. Never written.
pub const MXR_V2IP_SETTING_CLOCK_SET: u32 = 1 << 13;

/// The PTP mode, carried in `mxr_v2ip_ptp_settings_t`'s `mode`.
pub const MXR_V2IP_SETTING_PTP_MODE: u32 = 1 << 14;

/// The PTP domain, carried in `mxr_v2ip_ptp_settings_t`'s `domain`.
pub const MXR_V2IP_SETTING_PTP_DOMAIN: u32 = 1 << 15;

/// The PTP grandmaster priority1, carried in `mxr_v2ip_ptp_settings_t`'s
/// `priority1`.
pub const MXR_V2IP_SETTING_PTP_PRIORITY1: u32 = 1 << 16;

/// The source's audio goes out as an AES67 flow, where the source allows. An
/// on/off setting.
pub const MXR_V2IP_SETTING_AES67: u32 = 1 << 17;

/// The level the device powers down to in power save, which it picks itself,
/// read with `mxr_v2ip_power_save_level()`. Writing it switches power save on.
pub const MXR_V2IP_SETTING_POWER_SAVE_LEVEL: u32 = 1 << 18;

/// The interval between PTP announce messages, carried in
/// `mxr_v2ip_ptp_messages_t`'s `log_announce_interval`.
pub const MXR_V2IP_SETTING_PTP_ANNOUNCE: u32 = 1 << 19;

/// The interval between PTP sync messages, in `log_sync_interval`.
pub const MXR_V2IP_SETTING_PTP_SYNC: u32 = 1 << 20;

/// The interval between PTP delay requests, in `log_delay_req_interval`.
pub const MXR_V2IP_SETTING_PTP_DELAY_REQ: u32 = 1 << 21;

/// The announce intervals before a silent PTP master is dropped, in
/// `announce_timeout`.
pub const MXR_V2IP_SETTING_PTP_ANNOUNCE_TIMEOUT: u32 = 1 << 22;

/// The DSCP of the PTP messages, in `dscp`.
pub const MXR_V2IP_SETTING_PTP_DSCP: u32 = 1 << 23;

/// The minutes after which a heard SAP announcement is forgotten, in
/// `mxr_v2ip_ptp_messages_t`'s `sap_expire_min`.
pub const MXR_V2IP_SETTING_SAP_EXPIRE: u32 = 1 << 24;

/// Listens for SAP announcements. An on/off setting.
pub const MXR_V2IP_SETTING_SAP_LISTEN: u32 = 1 << 25;

/// Sends SAP announcements. An on/off setting.
pub const MXR_V2IP_SETTING_SAP_ANNOUNCE: u32 = 1 << 26;

/// The seconds between SAP announcements, in `sap_interval_s`.
pub const MXR_V2IP_SETTING_SAP_INTERVAL: u32 = 1 << 27;

/// Never powers down by itself; a power save request still powers it down.
/// An on/off setting, which a power save level write switches off.
pub const MXR_V2IP_SETTING_POWER_SAVE_DISABLED: u32 = 1 << 28;

/// The TTL of the device's streams, in `mxr_v2ip_ptp_messages_t`'s
/// `stream_ttl`. Reported only by a device with an encoder.
pub const MXR_V2IP_SETTING_STREAM_TTL: u32 = 1 << 29;

/// Connects to the cloud service. An on/off setting; a device that does not
/// report it connects regardless.
pub const MXR_V2IP_SETTING_CLOUD: u32 = 1 << 30;

/// The angle the device's HDMI output is turned by, in
/// `mxr_v2ip_ptp_messages_t`'s `sink_rotation`. Reported only by a device
/// with an HDMI output.
pub const MXR_V2IP_SETTING_SINK_ROTATION: u32 = 1 << 31;

/// The TTL a OneIP device's streams carry until it is set.
pub const MXR_V2IP_STREAM_TTL_DEFAULT: u8 = 64;

/// The largest angle a OneIP device's HDMI output is turned by, in degrees.
pub const MXR_V2IP_SINK_ROTATION_MAX: u16 = 359;

// ---- how a OneIP output mixes down to stereo, in `mxr_v2ip_downmix_t` ----

/// `mode`: never.
pub const MXR_V2IP_DOWNMIX_OFF: u8 = 0;
/// `mode`: when the display's EDID lists two PCM channels or fewer.
pub const MXR_V2IP_DOWNMIX_AUTO: u8 = 1;
/// `mode`: always.
pub const MXR_V2IP_DOWNMIX_ALWAYS: u8 = 2;

/// `level`: scaled so the mix never clips.
pub const MXR_V2IP_DOWNMIX_LEVEL_NORMALISED: u8 = 0;
/// `level`: unscaled, with dialogue at the level it has in stereo.
pub const MXR_V2IP_DOWNMIX_LEVEL_UNSCALED: u8 = 1;

/// The largest percent a OneIP output mixes its LFE channel in at.
pub const MXR_V2IP_DOWNMIX_LFE_MAX: u8 = 100;

/// Bytes in a OneIP device's locale name, its NUL included.
pub const MXR_V2IP_LOCALE_LEN: usize = 9;

// The header carries it as a literal, so it is held to the core's here.
const _: () = assert!(MXR_V2IP_LOCALE_LEN == mx_remote::V2IP_LOCALE_MAX + 1);

/// The UDP port a OneIP unit sends its live preview to, on the group
/// `mxr_v2ip_preview()` names.
pub const MXR_V2IP_PREVIEW_PORT: u16 = 50024;

// The header carries it as a literal, so it is held to the core's here.
const _: () = assert!(MXR_V2IP_PREVIEW_PORT == mx_remote::V2IP_PREVIEW_PORT);

// ---- what a OneIP output plays from a description, in `mxr_v2ip_sink_sdp_t` ----

/// The output plays a stream from a description.
pub const MXR_V2IP_SDP_FLAG_ACTIVE: u8 = 1 << 0;
/// And nothing else, as no video is routed to it.
pub const MXR_V2IP_SDP_FLAG_AUDIO_ONLY: u8 = 1 << 1;
/// `clock_mode` and `clock_state` hold the video processor's answer.
pub const MXR_V2IP_SDP_FLAG_CLOCK: u8 = 1 << 2;

/// No encoding.
pub const MXR_V2IP_SDP_ENCODING_NONE: u8 = 0;
/// 16-bit linear PCM.
pub const MXR_V2IP_SDP_ENCODING_L16: u8 = 1;
/// 24-bit linear PCM.
pub const MXR_V2IP_SDP_ENCODING_L24: u8 = 2;
/// AM824.
pub const MXR_V2IP_SDP_ENCODING_AM824: u8 = 3;

/// No media clock given.
pub const MXR_V2IP_SDP_MEDIA_CLOCK_NONE: u8 = 0;
/// Direct, at an offset from the reference clock.
pub const MXR_V2IP_SDP_MEDIA_CLOCK_DIRECT: u8 = 1;
/// The sender's.
pub const MXR_V2IP_SDP_MEDIA_CLOCK_SENDER: u8 = 2;

/// No reference clock given.
pub const MXR_V2IP_SDP_REF_CLOCK_NONE: u8 = 0;
/// PTP.
pub const MXR_V2IP_SDP_REF_CLOCK_PTP: u8 = 1;
/// A traceable clock.
pub const MXR_V2IP_SDP_REF_CLOCK_TRACEABLE: u8 = 2;
/// The sender's local MAC.
pub const MXR_V2IP_SDP_REF_CLOCK_LOCAL_MAC: u8 = 3;

/// Timed by arrival.
pub const MXR_V2IP_SDP_CLOCK_MODE_ARRIVAL: u8 = 0;
/// Timed by PTP.
pub const MXR_V2IP_SDP_CLOCK_MODE_PTP: u8 = 1;
/// Timed by the sender.
pub const MXR_V2IP_SDP_CLOCK_MODE_SENDER: u8 = 2;

/// Idle.
pub const MXR_V2IP_SDP_CLOCK_STATE_IDLE: u8 = 0;
/// Running its servo.
pub const MXR_V2IP_SDP_CLOCK_STATE_SERVO: u8 = 1;
/// Aligning.
pub const MXR_V2IP_SDP_CLOCK_STATE_ALIGNING: u8 = 2;
/// Timed.
pub const MXR_V2IP_SDP_CLOCK_STATE_TIMED: u8 = 3;
/// Parked.
pub const MXR_V2IP_SDP_CLOCK_STATE_PARKED: u8 = 4;
/// Playing untimed.
pub const MXR_V2IP_SDP_CLOCK_STATE_UNTIMED: u8 = 5;
/// The timing is not supported.
pub const MXR_V2IP_SDP_CLOCK_STATE_UNSUPPORTED: u8 = 6;

// ---- OneIP power save levels ----

/// No level.
pub const MXR_V2IP_POWER_SAVE_LEVEL_NONE: u8 = 0;
/// Part of the video processing powers down.
pub const MXR_V2IP_POWER_SAVE_LEVEL_REDUCED: u8 = 1;
/// All of the video processing powers down.
pub const MXR_V2IP_POWER_SAVE_LEVEL_LOW: u8 = 2;
/// Everything but the network powers down.
pub const MXR_V2IP_POWER_SAVE_LEVEL_OFF: u8 = 3;

// ---- what a unit offers at a power save level, in `mxr_unit_power_save_t` ----

/// The unit can power down to this level.
pub const MXR_UNIT_POWER_SAVE_SUPPORTED: u8 = 1 << 0;
/// A signal on the HDMI input wakes the unit.
pub const MXR_UNIT_POWER_SAVE_INPUT_WAKE: u8 = 1 << 1;
/// The display powering on wakes the unit, and the unit can power it on.
pub const MXR_UNIT_POWER_SAVE_OUTPUT_WAKE: u8 = 1 << 2;

// ---- OneIP PTP modes, in `mxr_v2ip_ptp_settings_t::mode` ----

/// No PTP.
pub const MXR_V2IP_PTP_MODE_OFF: u8 = 0;
/// Follows a grandmaster, and never becomes one.
pub const MXR_V2IP_PTP_MODE_FOLLOWER: u8 = 1;
/// Follows a grandmaster, or becomes one when there is none.
pub const MXR_V2IP_PTP_MODE_AUTO: u8 = 2;

// ---- unit status flags, in `mxr_unit_status_t::flags` ----

/// A changed setting takes effect after a reboot.
pub const MXR_UNIT_REBOOT_REQUIRED: u32 = 1 << 0;
/// A newer video processor image is available.
pub const MXR_UNIT_FPGA_UPGRADE: u32 = 1 << 1;
/// The IP configuration comes from DHCP.
pub const MXR_UNIT_DHCP: u32 = 1 << 2;
/// The IP configuration was changed through the mesh, and is reverted unless
/// the mesh controller confirms it within `net_revert_s`.
pub const MXR_UNIT_NET_PENDING: u32 = 1 << 3;
/// The fan runs in quiet mode.
pub const MXR_UNIT_FAN_QUIET: u32 = 1 << 4;
/// Powered by an external supply rather than PoE.
pub const MXR_UNIT_EXTERNAL_PSU: u32 = 1 << 5;
/// The video processor runs with its IP configured. Without it
/// `encoder_health` and `decoder_health` carry nothing.
pub const MXR_UNIT_FPGA_CONFIGURED: u32 = 1 << 6;
/// The encoder is enabled.
pub const MXR_UNIT_ENCODER_ACTIVE: u32 = 1 << 7;
/// The decoder is enabled.
pub const MXR_UNIT_DECODER_ACTIVE: u32 = 1 << 8;
/// The decoder disables itself without a display.
pub const MXR_UNIT_AUTO_DISABLE: u32 = 1 << 9;
/// The decoder disabled itself without a display.
pub const MXR_UNIT_AUTO_DISABLE_ACTIVE: u32 = 1 << 10;
/// The HDMI output switches off without a signal.
pub const MXR_UNIT_OFF_NO_SIGNAL: u32 = 1 << 11;
/// The HDMI output switched off without a signal.
pub const MXR_UNIT_OFF_NO_SIGNAL_ACTIVE: u32 = 1 << 12;
/// Display power is checked before the decoder is enabled.
pub const MXR_UNIT_POWER_CHECK: u32 = 1 << 13;
/// `boot_count` is reported.
pub const MXR_UNIT_BOOT_COUNT: u32 = 1 << 14;
/// `fan_rpm` is reported.
pub const MXR_UNIT_FAN_SPEED: u32 = 1 << 15;
/// The unit can be located with `mxr_locate_unit()`.
pub const MXR_UNIT_LOCATE_SUPPORTED: u32 = 1 << 16;
/// The unit is being located: its board-ID LED flashes, and an output shows
/// "Locate Device".
pub const MXR_UNIT_LOCATE: u32 = 1 << 17;
/// The update service offered the unit a firmware upgrade, which waits to be
/// installed or is downloading or installing.
pub const MXR_UNIT_FIRMWARE_UPGRADE: u32 = 1 << 18;
/// The unit is writing an upgrade to its firmware or video processor flash,
/// until it restarts. Its picture is gone meanwhile.
pub const MXR_UNIT_UPGRADE_INSTALLING: u32 = 1 << 19;

// ---- OneIP PTP state, in `mxr_v2ip_ptp_t` ----

/// The device runs PTP and the block holds its state.
pub const MXR_V2IP_PTP_VALID: u8 = 1 << 0;
/// The device locked to a master since its PTP started, so its mesh holds a
/// time.
pub const MXR_V2IP_PTP_FOLLOWED: u8 = 1 << 1;

/// Not locked.
pub const MXR_V2IP_PTP_LOCK_UNLOCKED: u8 = 0;
/// Locking.
pub const MXR_V2IP_PTP_LOCK_LOCKING: u8 = 1;
/// Locked.
pub const MXR_V2IP_PTP_LOCK_LOCKED: u8 = 2;

// ---- OneIP VLAN flags, in `mxr_v2ip_vlan_t::flags` ----

/// The block carries a configuration. A block without it carries nothing.
pub const MXR_V2IP_VLAN_VALID: u16 = 1 << 0;

/// Untagged frames arriving on the uplink are dropped instead of reaching the
/// device.
pub const MXR_V2IP_VLAN_TRUNK: u16 = 1 << 1;

/// Reported by the device: the configuration is applied, and reverted unless
/// the mesh controller confirms it. Never written.
pub const MXR_V2IP_VLAN_PENDING: u16 = 1 << 2;

/// Sent by the mesh controller: a pending configuration it heard, which the
/// device then keeps.
pub const MXR_V2IP_VLAN_CONFIRM: u16 = 1 << 3;

/// Reported by the device: it has an SFP port. Never written.
pub const MXR_V2IP_VLAN_HAS_SFP: u16 = 1 << 4;

// ---- OneIP test card, in `mxr_v2ip_testcard_t` ----

/// No pattern.
pub const MXR_V2IP_TEST_PATTERN_OFF: u8 = 0;
/// Colour bars.
pub const MXR_V2IP_TEST_PATTERN_BARS: u8 = 1;
/// One flat colour, the test card's `colour`.
pub const MXR_V2IP_TEST_PATTERN_FLAT: u8 = 2;
/// A ramp.
pub const MXR_V2IP_TEST_PATTERN_RAMP: u8 = 3;
/// A grid.
pub const MXR_V2IP_TEST_PATTERN_GRID: u8 = 4;
/// A strip.
pub const MXR_V2IP_TEST_PATTERN_STRIP: u8 = 5;
/// A test card.
pub const MXR_V2IP_TEST_PATTERN_CARD: u8 = 6;

/// No tone.
pub const MXR_V2IP_TONE_MODE_OFF: u8 = 0;
/// A continuous tone.
pub const MXR_V2IP_TONE_MODE_CONTINUOUS: u8 = 1;
/// A channel ident.
pub const MXR_V2IP_TONE_MODE_IDENT: u8 = 2;
/// A line-up tone, which needs two channels or more.
pub const MXR_V2IP_TONE_MODE_LINEUP: u8 = 3;
/// A beep on each lip-sync mark.
pub const MXR_V2IP_TONE_MODE_BEEP: u8 = 4;

/// The sink can draw the test card.
pub const MXR_V2IP_TESTCARD_SUPPORTED: u8 = 1 << 0;
/// The output shows the pattern.
pub const MXR_V2IP_TESTCARD_SHOWING: u8 = 1 << 1;
/// The tone plays on the output.
pub const MXR_V2IP_TESTCARD_PLAYING: u8 = 1 << 2;
/// A pattern change has yet to reach the video processor.
pub const MXR_V2IP_TESTCARD_PATTERN_PENDING: u8 = 1 << 3;
/// A tone change has yet to reach the video processor.
pub const MXR_V2IP_TESTCARD_TONE_PENDING: u8 = 1 << 4;
/// A lip-sync change has yet to reach the video processor.
pub const MXR_V2IP_TESTCARD_SYNC_PENDING: u8 = 1 << 5;

// ---- an amplifier's test tone, for `mxr_play_amp_test_tone()` ----

/// A tone on the left channel.
pub const MXR_AMP_TEST_TONE_LEFT_TONE: u8 = 0;
/// A tone on the right channel.
pub const MXR_AMP_TEST_TONE_RIGHT_TONE: u8 = 1;
/// Noise on the left channel.
pub const MXR_AMP_TEST_TONE_LEFT_NOISE: u8 = 2;
/// Noise on the right channel.
pub const MXR_AMP_TEST_TONE_RIGHT_NOISE: u8 = 3;
/// A tone on both channels.
pub const MXR_AMP_TEST_TONE_BOTH_TONE: u8 = 4;
/// Noise on both channels.
pub const MXR_AMP_TEST_TONE_BOTH_NOISE: u8 = 5;

const _: () = assert!(MXR_AMP_TEST_TONE_BOTH_NOISE == mx_remote::AmpTestTone::BOTH_NOISE.to_wire());

// ---- overlay sync, in `mxr_osd_sync_t` and `mxr_osd_sync_report_t` ----

/// The sync copies captions.
pub const MXR_OSD_SYNC_WHAT_CAPTIONS: u8 = 1 << 0;
/// Which logo is shown, and where.
pub const MXR_OSD_SYNC_WHAT_LOGO: u8 = 1 << 1;
/// Background colours.
pub const MXR_OSD_SYNC_WHAT_BACKGROUNDS: u8 = 1 << 2;
/// The logo images in the four slots.
pub const MXR_OSD_SYNC_WHAT_LOGO_SLOTS: u8 = 1 << 3;

/// The unit is taking the sync.
pub const MXR_OSD_SYNC_STATE_TAKING: u8 = 0;
/// Every setting written and committed.
pub const MXR_OSD_SYNC_STATE_DONE: u8 = 1;
/// Failed, for the reason the report gives.
pub const MXR_OSD_SYNC_STATE_FAILED: u8 = 2;
/// Kept for later, as the unit's video processor is off in power save.
pub const MXR_OSD_SYNC_STATE_DEFERRED: u8 = 3;
/// A preview sync's settings are all written and shown, not stored.
pub const MXR_OSD_SYNC_STATE_PREVIEWING: u8 = 4;
/// A preview sync's settings were put back, for the reason the report gives.
pub const MXR_OSD_SYNC_STATE_REVERTED: u8 = 5;

// ---- the message on a unit's output, in `mxr_osd_message_t` ----

/// A message is set. Without it the other fields are empty.
pub const MXR_OSD_MESSAGE_SET: u8 = 1 << 0;
/// The output shows it, rather than another message ahead of it.
pub const MXR_OSD_MESSAGE_SHOWN: u8 = 1 << 1;
/// The unit's video processor composes the message layer.
pub const MXR_OSD_MESSAGE_SUPPORTED: u8 = 1 << 2;
/// The unit did not take the write it answers, and reports the message it
/// kept.
pub const MXR_OSD_MESSAGE_REFUSED: u8 = 1 << 3;

/// After the unit's own upgrade, Locate Device and encrypted source messages.
pub const MXR_OSD_MESSAGE_PRIORITY_LOW: u8 = 0;
/// Between them.
pub const MXR_OSD_MESSAGE_PRIORITY_NORMAL: u8 = 1;
/// Before them.
pub const MXR_OSD_MESSAGE_PRIORITY_TOP: u8 = 2;

/// The longest message text a unit takes, in bytes.
pub const MXR_OSD_MESSAGE_TEXT_MAX: usize = 255;

// ---- overlay sync settings, in `mxr_osd_sync_entry_t` ----

/// The setting sets a caption.
pub const MXR_OSD_SYNC_TYPE_CAPTION: u8 = 0;
/// The setting sets which logo is shown, and where.
pub const MXR_OSD_SYNC_TYPE_LOGO: u8 = 1;
/// The setting sets a background colour.
pub const MXR_OSD_SYNC_TYPE_BACKGROUND: u8 = 2;

/// Large outputs, which every value but `SMALL` also means.
pub const MXR_OSD_SYNC_SIZE_LARGE: u8 = 1;
/// Small outputs.
pub const MXR_OSD_SYNC_SIZE_SMALL: u8 = 2;

/// A caption's lines aligned to the left.
pub const MXR_OSD_CAPTION_ALIGN_LEFT: u8 = 0;
/// Centred.
pub const MXR_OSD_CAPTION_ALIGN_CENTRE: u8 = 1;
/// To the right.
pub const MXR_OSD_CAPTION_ALIGN_RIGHT: u8 = 2;
/// The layout's default.
pub const MXR_OSD_CAPTION_ALIGN_DEFAULT: u8 = 0xFF;

/// A caption's text read as plain text.
pub const MXR_OSD_CAPTION_FORMAT_PLAIN: u8 = 0;
/// As Markdown.
pub const MXR_OSD_CAPTION_FORMAT_MARKDOWN: u8 = 1;
/// The layout's default.
pub const MXR_OSD_CAPTION_FORMAT_DEFAULT: u8 = 0xFF;

/// The caption fields a setting gives. A field left out keeps what the unit
/// has.
pub const MXR_OSD_CAPTION_FIELD_FONT: u16 = 1 << 0;
/// The size.
pub const MXR_OSD_CAPTION_FIELD_SIZE: u16 = 1 << 1;
/// The horizontal position.
pub const MXR_OSD_CAPTION_FIELD_X: u16 = 1 << 2;
/// The vertical position.
pub const MXR_OSD_CAPTION_FIELD_Y: u16 = 1 << 3;
/// The alignment.
pub const MXR_OSD_CAPTION_FIELD_ALIGN: u16 = 1 << 4;
/// The format.
pub const MXR_OSD_CAPTION_FIELD_FORMAT: u16 = 1 << 5;
/// The colour.
pub const MXR_OSD_CAPTION_FIELD_COLOUR: u16 = 1 << 6;
/// The wrap width.
pub const MXR_OSD_CAPTION_FIELD_WRAP: u16 = 1 << 7;
/// The text.
pub const MXR_OSD_CAPTION_FIELD_TEXT: u16 = 1 << 8;
/// The layout's default text, in place of `MXR_OSD_CAPTION_FIELD_TEXT` and
/// with no text given: the unit goes back to its default caption, drawn in its
/// own locale, before the other fields apply. A unit whose firmware predates it
/// keeps the text it has.
pub const MXR_OSD_CAPTION_FIELD_DEFAULT_TEXT: u16 = 1 << 15;

/// The logo fields a setting gives. A field left out keeps what the unit
/// has.
pub const MXR_OSD_LOGO_FIELD_LOGO: u16 = 1 << 0;
/// The horizontal position.
pub const MXR_OSD_LOGO_FIELD_X: u16 = 1 << 1;
/// The vertical position.
pub const MXR_OSD_LOGO_FIELD_Y: u16 = 1 << 2;

// ---- reading the packed words ----

/// The remote-control type a bay status word carries in bits 16-19.
#[no_mangle]
pub extern "C" fn mxr_bay_status_rc_type(status: u32) -> u8 {
    guard(0, || BayStatus::from_bits(status).rc_type().to_wire())
}

/// The HDCP version a bay status word carries in bits 22-23.
#[no_mangle]
pub extern "C" fn mxr_bay_status_hdcp(status: u32) -> u8 {
    guard(0, || BayStatus::from_bits(status).hdcp())
}

/// The CTA-861 short video descriptor, zero when the signal is not HDMI.
#[no_mangle]
pub extern "C" fn mxr_signal_type_svd(signal_type: mxr_signal_type_t) -> u8 {
    guard(0, || MxrSignalType::from_wire(signal_type).svd())
}

/// The colour space: 0 RGB, 1 4:4:4, 2 4:2:2, 3 4:2:0.
#[no_mangle]
pub extern "C" fn mxr_signal_type_colour_space(signal_type: mxr_signal_type_t) -> u8 {
    guard(0, || MxrSignalType::from_wire(signal_type).colour_space())
}

/// Whether the frame rate carries a 1000/1001 clock.
#[no_mangle]
pub extern "C" fn mxr_signal_type_non_integer(signal_type: mxr_signal_type_t) -> bool {
    guard(false, || {
        MxrSignalType::from_wire(signal_type).is_non_integer()
    })
}

/// The bit depth in bits per component, zero where the word names none.
///
/// The field on the wire is an index into a table of four depths, so it is not
/// the depth: a signal at 12 bits reads 3 there. This converts it.
#[no_mangle]
pub extern "C" fn mxr_signal_type_bpp(signal_type: mxr_signal_type_t) -> u8 {
    guard(0, || {
        MxrSignalType::from_wire(signal_type).bpp().unwrap_or(0)
    })
}

/// The raw bit-depth index, for a caller that wants the wire value.
///
/// See `mxr_signal_type_bpp()` for the depth it stands for.
#[no_mangle]
pub extern "C" fn mxr_signal_type_bpp_index(signal_type: mxr_signal_type_t) -> u8 {
    guard(0, || MxrSignalType::from_wire(signal_type).bpp_index())
}

/// Whether the word names a signal format at all.
///
/// A bay with nothing configured says so two ways: a sender that zeroes the
/// word and stamps the unset bit-depth index, and one that writes a plain
/// zero. Neither is a format, and the svd and colour space beside them are not
/// answers either - both read as zero, which is what this word says for "not
/// HDMI" and "RGB" when it is set.
#[no_mangle]
pub extern "C" fn mxr_signal_type_is_set(signal_type: mxr_signal_type_t) -> bool {
    guard(false, || MxrSignalType::from_wire(signal_type).is_set())
}

// ---- a mesh replace result, for `mxr_send_mesh_replace_result()` ----

/// The unit was replaced with the one that asked.
pub const MXR_MESH_REPLACE_REPLACED: u8 = 0;
/// The unit that asked is a member of a mesh, or is on a default serial.
pub const MXR_MESH_REPLACE_REFUSED: u8 = 1;
/// The unit named is not one the controller lists as replaceable.
pub const MXR_MESH_REPLACE_NOT_FOUND: u8 = 2;
/// The unit that asked lacks a OneIP source, OneIP sink or multiviewer
/// feature of the unit named.
pub const MXR_MESH_REPLACE_NOT_CAPABLE: u8 = 3;
/// The controller could not replace the unit.
pub const MXR_MESH_REPLACE_FAILED: u8 = 4;
/// A membership change of the controller's own has not completed, such as
/// handing the controller role over.
pub const MXR_MESH_REPLACE_BUSY: u8 = 5;

// ---- a dedicated controller's role, in `mxr_controller_hello_t::role` ----

/// Neither primary nor failsafe: in no mesh, or not settled yet.
pub const MXR_CONTROLLER_ROLE_NONE: u8 = 0;
/// The mesh's primary controller.
pub const MXR_CONTROLLER_ROLE_PRIMARY: u8 = 1;
/// The failsafe, holding a copy of the primary's state.
pub const MXR_CONTROLLER_ROLE_FAILSAFE: u8 = 2;
