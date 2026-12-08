// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Byte-exact transmit vectors.
//!
//! The expected bytes come from outside this crate, which is the whole point: a
//! builder and a decoder that are wrong together look correct to every round
//! trip, so only a vector from elsewhere catches that. Two sources, and a
//! reader should know which one a vector rests on.
//!
//! Most were generated from the reference Python library, and predate this
//! port. The five marked "adjudicated" were derived from the receiving struct's
//! own declaration, read out of the receiver by whoever maintains it and pinned
//! with that target\'s compiler rather than by reading a header - which matters,
//! because on that target an enum can be one byte and an `ALIGN(8)` written
//! ahead of the `struct` keyword is ignored. Neither kind is a captured frame;
//! no capture exists in this tree.
//!
//! Every field in a fixture carries a distinct value wherever the layout allows
//! it. A fixture hides a shift whenever the neighbouring bytes hold the same
//! value, so equal neighbours here would pass for an offset that is off by one.

use std::net::Ipv4Addr;

use crate::types::{
    AmpZoneSettings, V2ipAudioFormat, VideoWallOp, VideoWallWindow, VolumeMuteStatus,
    SCALING_FLAG_AUTO_SCALING, SCALING_FLAG_MODE_VALID, SCALING_FLAG_OPTIONS_VALID,
};

use super::bayconfig::{parse_bay_config, BAY_CONFIG_SIZE};
use super::enums::{
    BayFeatures, BayStatus, DeviceFeature, EdidProfile, MultiviewerViewMode, MxrSignalType,
    RcAction, RcKey,
};
use super::frame::build_frame;
use super::opcode::{audio_sub, op, protocol_for};
use super::payload::*;
use super::uid::DeviceUid;

/// A UID whose every byte differs, so a misread offset lands on a wrong value.
const TEST_UID: DeviceUid =
    DeviceUid::from_array([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);

/// A sink and a source whose bytes differ from `TEST_UID` and from each other,
/// so a frame that names the wrong one of the three is visible as wrong.
const SINK_UID: DeviceUid = DeviceUid::from_array([
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f,
]);
const SOURCE_UID: DeviceUid = DeviceUid::from_array([
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
]);

fn hex_of(b: &[u8]) -> String {
    use core::fmt::Write as _;
    b.iter()
        .fold(String::with_capacity(b.len() * 2), |mut out, x| {
            let _ = write!(out, "{x:02x}");
            out
        })
}

/// Sub-opcodes of `V2IP_MULTIVIEWER`, from the multiviewer module.
const MV_OP_VIEW_MODE: u8 = 1;
const MV_OP_AUDIO_VOLUME: u8 = 4;

#[test]
fn uid_round_trips_through_its_dotted_hex_form() {
    assert_eq!(TEST_UID.to_string(), "03020100.07060504.0b0a0908.0f0e0d0c");
    assert_eq!(
        TEST_UID.to_string().parse::<DeviceUid>().unwrap(),
        TEST_UID,
        "dotted-hex form did not survive a round trip"
    );
}

/// A OneIP controller's uplink uid as the controller stores it, and the same
/// uid as its hello carries it, from a live controller.
#[test]
fn uid_reads_the_plain_hex_form_in_wire_order() {
    let plain: DeviceUid = "e8cd652b23e8635a3b715073efc8e055".parse().unwrap();
    let dotted: DeviceUid = "2b65cde8.5a63e823.7350713b.55e0c8ef".parse().unwrap();
    assert_eq!(plain, dotted);
    assert_eq!(hex_of(plain.as_bytes()), "e8cd652b23e8635a3b715073efc8e055");
    for bad in [
        "e8cd652b23e8635a3b715073efc8e05",
        "e8cd652b23e8635a3b715073efc8e0555",
        "e8cd652b23e8635a3b715073efc8e05g",
        "+8cd652b23e8635a3b715073efc8e055",
    ] {
        assert!(bad.parse::<DeviceUid>().is_err(), "{bad} parsed");
    }
}

#[test]
fn hello_frame() {
    // The version string and the announced protocol are fixed data rather than
    // the crate's own VERSION and PROTOCOL_VERSION: this vector pins the
    // payload layout, which a number that moves cannot do. That this client
    // announces PROTOCOL_VERSION is asserted where a peer decodes its hello,
    // in runtime::tests.
    let payload = build_hello(
        0x28,
        "TestApp",
        "P9SN00000000",
        "2.1.3",
        DeviceFeature::MANAGER.bits(),
    );
    let got = build_frame(
        TEST_UID,
        op::SYS_HELLO,
        protocol_for(op::SYS_HELLO),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380100000102030405060708090a0b0c0d0e0f000036002800546573744170700000000000000000005039534e303030303030303000000000322e312e33000000000000000000000000000800"
    );
}

/// A unit reads the serial and version up to their first zero byte, so each
/// keeps one at its last byte however long it is given; the name may fill its
/// field.
#[test]
fn hello_fields_keep_a_terminator() {
    let long = "0123456789ABCDEFGH";
    let p = build_hello(0x28, long, long, long, 0);
    assert_eq!(p.len(), 54);
    assert_eq!(&p[2..18], &long.as_bytes()[..16], "the name");
    assert_eq!(&p[18..34], b"0123456789ABCDE\0", "the serial");
    assert_eq!(&p[34..50], b"0123456789ABCDE\0", "the version");
}

#[test]
fn discover_frame() {
    let got = build_frame(
        TEST_UID,
        op::SYS_DISCOVER,
        protocol_for(op::SYS_DISCOVER),
        &[],
    );
    assert_eq!(
        hex_of(&got),
        "50380100000102030405060708090a0b0c0d0e0f01000000"
    );
}

#[test]
fn set_bay_name_frame() {
    // Six bytes longer than the reference Python library sends, which stops at
    // the last name byte. `mxr_bay_name_data` is ALIGN(8) and the addressed
    // device measures the payload against the whole struct, so the shorter form
    // is dropped on the length check. The bytes up to the padding are the
    // reference's.
    let payload = build_set_bay_name(TEST_UID, 5, "Living Room");
    let got = build_frame(
        TEST_UID,
        op::CHANGE_BAY_NAME,
        protocol_for(op::CHANGE_BAY_NAME),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380600000102030405060708090a0b0c0d0e0f22002800000102030405060708090a0b0c0d0e0f05004c6976696e6720526f6f6d0000000000000000000000"
    );
}

#[test]
fn set_volume_frame() {
    let vol = VolumeMuteStatus {
        volume_left: Some(40),
        volume_right: Some(40),
        muted_left: Some(false),
        muted_right: Some(false),
    };
    assert_eq!(hex_of(&vol.wire()), "282800");

    let payload = build_set_volume(TEST_UID, 5, vol);
    let got = build_frame(
        TEST_UID,
        op::AUDIO_SET_VOLUME,
        protocol_for(op::AUDIO_SET_VOLUME),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50381100000102030405060708090a0b0c0d0e0f14001800000102030405060708090a0b0c0d0e0f0500282800000000"
    );
}

#[test]
fn manual_source_switch_frame() {
    let format = V2ipAudioFormat {
        sample_rate: 48000,
        channels: 2,
    };
    let payload = build_v2ip_manual_source_switch(
        TEST_UID,
        V2ipStreams {
            video: StreamAddr {
                ip: Ipv4Addr::new(239, 1, 2, 3),
                port: 50020,
            },
            audio: StreamAddr {
                ip: Ipv4Addr::new(239, 1, 2, 4),
                port: 50022,
            },
            anc: StreamAddr::default(),
        },
        Some(format),
    );
    let got = build_frame(
        TEST_UID,
        op::V2IP_MANUAL_SRC_SWITCH,
        protocol_for(op::V2IP_MANUAL_SRC_SWITCH),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380700000102030405060708090a0b0c0d0e0f24003000000102030405060708090a0b0c0d0e0fef01020364c30000ef01020466c30000000000000000000080bb000002000000"
    );
}

#[test]
fn edid_profile_frame() {
    let payload = build_edid_profile(TEST_UID, EdidProfile::HDR_SURROUND71_4K);
    let got = build_frame(
        TEST_UID,
        op::BAY_EDID_PROFILE,
        protocol_for(op::BAY_EDID_PROFILE),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380800000102030405060708090a0b0c0d0e0f34001800000102030405060708090a0b0c0d0e0f0800000000000000"
    );
}

/// The firmware's vectors for `mxr_unit_command` (`ALIGN(4)`, 20 bytes) then
/// `mxr_unit_link` (`PACKED`, 36 bytes): the bay's mode and number, then the
/// linked serial and bay name, each NUL-padded to 17 bytes.
#[test]
fn unit_link_payload() {
    let link = build_unit_link(SOURCE_UID, false, 8, "P8SN1271208", "Output 1");
    assert_eq!(
        hex_of(&link),
        "101112131415161718191a1b1c1d1e1f0500000000085038534e313237313230380000000000\
         004f75747075742031000000000000000000"
    );
    let unlink = build_unit_link(SOURCE_UID, true, 0, "", "");
    assert_eq!(
        hex_of(&unlink),
        "101112131415161718191a1b1c1d1e1f05000000010000000000000000000000000000000000\
         000000000000000000000000000000000000"
    );
}

#[test]
fn reboot_frame() {
    let payload = build_target_only(TEST_UID);
    let got = build_frame(
        TEST_UID,
        op::SYS_REBOOT,
        protocol_for(op::SYS_REBOOT),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380100000102030405060708090a0b0c0d0e0f28001000000102030405060708090a0b0c0d0e0f"
    );
}

/// Adjudicated against `mxr_tx_key_data`: `PACKED`, 20 bytes, no tail padding.
///
/// The uid names the device that should act, not the sender, and the bay is a
/// port on that target - the inverse of `RC_KEY`, which reports a press on a
/// port of the device sending it. Both call the field the same thing and encode
/// it identically, so only the direction distinguishes them and nothing on the
/// wire catches a swap.
/// Adjudicated against `mxr_v2ip_audio_change_source`: a 20-byte command header
/// then a 36-byte body, 56 in all.
///
/// Three distinct uids, because two of the three regions carry the sink and a
/// vector that used one uid for sender and sink would pass for a builder that
/// confused them. The body holds the route end to end - sink at 20, source at
/// 36, their endpoint ids at 52 and 54 - while the header names the device
/// addressed for this hop, which a single-hop command makes the sink again.
///
/// The receiving struct's own field names are the reverse of what they carry,
/// and its receiver has no length check at all on this sub-command: a payload
/// short of 56 is read past its end rather than refused, so the size is as much
/// the assertion here as the offsets are.
#[test]
fn audio_select_input_frame() {
    let payload = build_audio_select_input(SINK_UID, SINK_UID, 0x0203, SOURCE_UID, 0x0405);
    let got = build_frame(
        TEST_UID,
        op::V2IP_AUDIO,
        protocol_for(op::V2IP_AUDIO),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50381a00000102030405060708090a0b0c0d0e0f4300380003000000202122232425262728292a2b2c2d2e2f202122232425262728292a2b2c2d2e2f101112131415161718191a1b1c1d1e1f03020504"
    );
}

#[test]
fn rc_tx_key_frame() {
    let payload = build_rc_key(TEST_UID, 0x0203, RcKey::from_wire(0x0405));
    let got = build_frame(
        TEST_UID,
        op::RC_TX_KEY,
        protocol_for(op::RC_TX_KEY),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380c00000102030405060708090a0b0c0d0e0f0c001400000102030405060708090a0b0c0d0e0f03020504"
    );
}

/// Adjudicated against `mxr_bay_hidden_data`: 19 bytes of fields in a 24-byte
/// `ALIGN(8)` struct, and the receiver requires all 24.
///
/// The five zeros are the tail. A payload built by summing field widths is 19
/// and is dropped without a word, so the padding is the assertion here.
#[test]
fn bay_hide_frame() {
    let payload = build_bay_hide(TEST_UID, 0x0203, true);
    let got = build_frame(TEST_UID, op::BAY_HIDE, protocol_for(op::BAY_HIDE), &payload);
    assert_eq!(
        hex_of(&got),
        "50380600000102030405060708090a0b0c0d0e0f27001800000102030405060708090a0b0c0d0e0f0302010000000000"
    );
}

/// Adjudicated: 17 bytes exactly, the uid then 0 for input and 1 for output.
///
/// The receiver takes 17, 257 or 514 and ignores everything else. The two
/// delivery forms put their mode byte first; this one puts it after the uid.
#[test]
fn edid_request_frame() {
    let payload = build_edid_request(TEST_UID, true);
    let got = build_frame(TEST_UID, op::DEV_EDID, protocol_for(op::DEV_EDID), &payload);
    assert_eq!(
        hex_of(&got),
        "50380100000102030405060708090a0b0c0d0e0f07001100000102030405060708090a0b0c0d0e0f01"
    );
}

/// Adjudicated against `mxr_v2ip_switch_data` (24 bytes, no padding) followed
/// by `mxr_v2ip_switch_options`: one power-on byte padded to 8.
///
/// The two addresses are big-endian and sit immediately after little-endian
/// scalars, so they are given octets that differ from each other and read
/// differently reversed.
#[test]
fn v2ip_source_switch_frame() {
    let payload = build_v2ip_source_switch(
        TEST_UID,
        Ipv4Addr::new(10, 8, 8, 9),
        Ipv4Addr::new(172, 20, 30, 40),
        true,
    );
    let got = build_frame(
        TEST_UID,
        op::V2IP_SOURCE_SWITCH,
        protocol_for(op::V2IP_SOURCE_SWITCH),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380600000102030405060708090a0b0c0d0e0f1f002000000102030405060708090a0b0c0d0e0f0a080809ac141e280100000000000000"
    );
}

/// Adjudicated against `vw_mesh_frame`: 29 bytes of fields in a 32-byte
/// 4-aligned struct, and the receiver requires all 32.
///
/// The raster travels with the window on purpose: only the sender knows what
/// raster the window was measured against, and a window without it cannot be
/// moved onto a later source. Dropping the two raster fields still produces a
/// well-formed 28-byte payload, which is why they are pinned here.
#[test]
fn video_wall_frame() {
    let window = VideoWallWindow {
        pos_x: 1920,
        pos_y: 1080,
        width: 960,
        height: 540,
        raster_w: 3840,
        raster_h: 2160,
    };
    let payload = build_video_wall(TEST_UID, window, VideoWallOp::STORE);
    let got = build_frame(
        TEST_UID,
        op::V2IP_VIDEO_WALL,
        protocol_for(op::V2IP_VIDEO_WALL),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50382800000102030405060708090a0b0c0d0e0f49002000000102030405060708090a0b0c0d0e0f80073804c0031c02000f700801000000"
    );
}

#[test]
fn rc_action_frame() {
    let payload = build_rc_action(TEST_UID, 5, RcAction::POWER_ON);
    let got = build_frame(
        TEST_UID,
        op::RC_TX_ACTION,
        protocol_for(op::RC_TX_ACTION),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50380c00000102030405060708090a0b0c0d0e0f0e001400000102030405060708090a0b0c0d0e0f05000100"
    );
}

#[test]
fn multiviewer_frames() {
    // The one vector here whose stamped version differs from the reference
    // Python library, which sends this opcode at 0x20. The receiving module
    // dispatches this frame on its payload length and never reads the stamp,
    // so 0x20 enables nothing and is refused by every receiver capped between
    // this opcode's own 0x16 and 0x1F. The payload bytes still come from the
    // reference; only the header version is ours.
    let view = build_frame(
        TEST_UID,
        op::V2IP_MULTIVIEWER,
        protocol_for(op::V2IP_MULTIVIEWER),
        &mv_cmd_payload(
            TEST_UID,
            MV_OP_VIEW_MODE,
            &[MultiviewerViewMode::PIP.to_wire()],
        ),
    );
    assert_eq!(
        hex_of(&view),
        "50381600000102030405060708090a0b0c0d0e0f42001900000102030405060708090a0b0c0d0e0f010000000000000002"
    );

    let volume = build_frame(
        TEST_UID,
        op::V2IP_MULTIVIEWER,
        protocol_for(op::V2IP_MULTIVIEWER),
        &mv_cmd_payload(TEST_UID, MV_OP_AUDIO_VOLUME, &[42, 1]),
    );
    assert_eq!(
        hex_of(&volume),
        "50381600000102030405060708090a0b0c0d0e0f42001a00000102030405060708090a0b0c0d0e0f04000000000000002a01"
    );
}

#[test]
fn audio_command_frames() {
    let mut mute = audio_cmd_header(audio_sub::MUTE, TEST_UID);
    mute.extend_from_slice(&audio_param(3, 1));
    let got = build_frame(
        TEST_UID,
        op::V2IP_AUDIO,
        protocol_for(op::V2IP_AUDIO),
        &mute,
    );
    assert_eq!(
        hex_of(&got),
        "50381a00000102030405060708090a0b0c0d0e0f43001c0001000000000102030405060708090a0b0c0d0e0f0300000001000000"
    );

    let mut volume = audio_cmd_header(audio_sub::VOLUME, TEST_UID);
    volume.extend_from_slice(&audio_param(5, 80));
    let got = build_frame(
        TEST_UID,
        op::V2IP_AUDIO,
        protocol_for(op::V2IP_AUDIO),
        &volume,
    );
    assert_eq!(
        hex_of(&got),
        "50381a00000102030405060708090a0b0c0d0e0f43001c0004000000000102030405060708090a0b0c0d0e0f0500000050000000"
    );
}

/// The expected bytes here are laid out from the C declaration field by field,
/// not produced by `build_amp_zone_settings` - a vector taken from the builder
/// only proves the builder agrees with itself, which is how the delays sat at
/// the wrong offset in two libraries at once.
#[test]
fn amp_zone_settings_frame() {
    let settings = AmpZoneSettings {
        gain_left: 10,
        gain_right: 11,
        volume_min: 0,
        volume_max: 100,
        delay_left: 5,
        delay_right: 6,
        bass: 3,
        treble: 4,
        bridged: 1,
        power_mode: 2,
        power_level: 7,
        power_timeout: 300,
        eq_left: [1, 2, 3, 4, 5],
        eq_right: [6, 7, 8, 9, 10],
    };
    let payload = build_amp_zone_settings(TEST_UID, 5, &settings);
    let got = build_frame(
        TEST_UID,
        op::AMP_ZONE_SETTINGS,
        protocol_for(op::AMP_ZONE_SETTINGS),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50381c00000102030405060708090a0b0c0d0e0f3d003800000102030405060708090a0b0c0d0e0f05000a0b00640000050000000600000003040102070000002c0100000102030405060708090a0000"
    );
}

#[test]
fn stats_request_frame() {
    let payload = build_stats_request(TEST_UID, true);
    let got = build_frame(
        TEST_UID,
        op::V2IP_STATS,
        protocol_for(op::V2IP_STATS),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50381300000102030405060708090a0b0c0d0e0f3f001100000102030405060708090a0b0c0d0e0f01"
    );
}

#[test]
fn bay_config_record_fields() {
    let mut p = vec![0u8; BAY_CONFIG_SIZE];
    p[0] = 7; // port
    p[1] = 1; // output
    p[2] = 2; // bay
    p[3] = 3; // video source
    p[4] = 4; // audio source
    p[5..13].copy_from_slice(b"Output 3");
    p[21..28].copy_from_slice(b"Kitchen");
    p[37..44].copy_from_slice(b"1080p60");
    p[53] = 1 << 3; // status: signal detected
    p[57] = 1 << 0; // features: HDMI out

    let cfg = parse_bay_config(&p).expect("a full-width record must parse");
    assert_eq!((cfg.port, cfg.modenum, cfg.bay), (7, 1, 2));
    assert_eq!(cfg.bay_name, "Output 3");
    assert_eq!(cfg.user_name, "Kitchen");
    assert_eq!(cfg.signal_type, "1080p60");
    assert!(cfg.status.has(BayStatus::SIGNAL_DETECTED));
    assert!(cfg.features.has(BayFeatures::HDMI_OUT));
}

#[test]
fn a_record_shorter_than_the_declared_width_is_dropped() {
    assert!(parse_bay_config(&[0u8; BAY_CONFIG_SIZE - 1]).is_none());
}

/// Adjudicated against `v2ip_device_config_update`: 88 bytes, which is the
/// whole struct and the receiver's minimum.
///
/// Three of the zero runs are the assertion, not filler. The source block at
/// 16..40 is zeroed because a receiver hands this frame's addresses to its
/// encoder on every frame it applies rather than only on the ones that carry
/// addresses, and a zero video address is refused for not being multicast -
/// so a scaling write that put anything there would repoint a transceiver's
/// stream. The `ff` at 40 is a rate outside the valid range, which is how a
/// frame says it is not setting one; a zero there asks for a rate of zero. The
/// tiling uid at 64 is zero, which is what says no window is carried.
///
/// The payload stops at 88 rather than running to the 120-byte form. The tail
/// that form appends is copied into a receiver's record for the target with no
/// validity test, and this frame is a broadcast, so the longer form would zero
/// every device's idea of the target's sink subscription as a side effect.
#[test]
fn v2ip_scaling_frame() {
    let payload = build_v2ip_scaling(
        TEST_UID,
        // svd 16, colour 4:2:2, the bpp index for 12bpp.
        MxrSignalType::from_wire(0x6210),
        60,
        SCALING_FLAG_MODE_VALID | SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING,
    );
    let got = build_frame(
        TEST_UID,
        op::V2IP_DEVICE_CFG,
        protocol_for(op::V2IP_DEVICE_CFG),
        &payload,
    );
    assert_eq!(
        hex_of(&got),
        "50381100000102030405060708090a0b0c0d0e0f3c005800000102030405060708090a0b0c0d0e0f\
         000000000000000000000000000000000000000000000000ff0000000000000000000000000000\
         0010623c0083000000000000000000000000000000000000000000000000000000"
            .replace(['\n', ' '], "")
    );
}
