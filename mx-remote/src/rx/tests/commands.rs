// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The command and notification opcodes: the frames addressed to a device
//! rather than reporting its state.
//!
//! Most of these are unpacked structs whose padding the firmware never clears,
//! so a field read one byte too wide picks up live stack content rather than a
//! zero. The fixtures here are poisoned wherever that padding is in reach.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use crate::event::Event;
use crate::types::{
    AudioChangeSource, MultiviewerCommand, RebootRequest, V2ipBlacklistChange, V2ipDecoderDetail,
    V2ipDecoderFormat, V2ipDecoderReason, V2ipDecoderState, V2ipPowerSaveSchedule, V2ipTestSync,
    V2ipTestTone, V2ipTestcard, V2ipVlan, VideoWallCommand, VideoWallOp, SCALING_FLAG_AUTO_SCALING,
    SCALING_FLAG_MATCH_SOURCE, SCALING_FLAG_MODE_VALID, SCALING_FLAG_OPTIONS2_VALID,
    SCALING_FLAG_OPTIONS_VALID, SCALING_FLAG_SKIP_420,
};
use crate::wire::{
    op, BayFeatures, BayStatus, DeviceFeature, DeviceUid, FirmwareType, MultiviewerViewMode,
    RcAction, RcKey, UnitCommandFlag, UnitCommandKind, UnitFlag, UnitPowerSave, V2ipDeviceSetting,
    V2ipFpgaFeature, V2ipPowerSaveLevel, V2ipPtpFlag, V2ipPtpLock, V2ipPtpMode, V2ipSdpClockMode,
    V2ipSdpClockState, V2ipSdpEncoding, V2ipSdpFlag, V2ipSdpMediaClock, V2ipSdpRefClock,
    V2ipTestPattern, V2ipTestcardFlag, V2ipToneMode, V2ipVlanFlag, PROTOCOL_VERSION,
    V2IP_DSCP_DEFAULT, V2IP_IR_PROFILE_NOT_SET, V2IP_PORT_ANC, V2IP_PORT_AUDIO, V2IP_PORT_VIDEO,
};

use crate::testing::{bay_config_rec, hello_payload, poisoned, uid_n, vlan_block, Cfg};

use super::Harness;

/// A registry whose single peer is a current OneIP unit.
fn command_device(n: u8) -> Harness {
    let mut h = Harness::new(n);
    h.hello(0x2F, "ONEIP", "CM0001", DeviceFeature::VIDEO_ROUTING);
    h
}

/// Builds the `V2IP_AUDIO` command header: a `u16` sub-opcode, two pad bytes
/// and the target uid.
fn audio_cmd(sub: u16, target: DeviceUid) -> Vec<u8> {
    let mut p = Vec::with_capacity(20);
    p.extend_from_slice(&sub.to_le_bytes());
    p.extend_from_slice(&[0, 0]);
    p.extend_from_slice(target.as_bytes());
    p
}

/// Builds the endpoint/value pair an audio command carries after its header.
fn audio_param(endpoint: u16, value: u32) -> [u8; 8] {
    let e = endpoint.to_le_bytes();
    let v = value.to_le_bytes();
    [e[0], e[1], 0, 0, v[0], v[1], v[2], v[3]]
}

/// Builds a multiviewer command body: target uid, sub-opcode, seven pad bytes
/// and the parameters.
fn mv_cmd(target: DeviceUid, sub: u8, args: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(24 + args.len());
    p.extend_from_slice(target.as_bytes());
    p.push(sub);
    p.extend_from_slice(&[0; 7]);
    p.extend_from_slice(args);
    p
}

/// Writes an address and port into a `v2ip_stream_addr` at `at`.
fn stream_addr(p: &mut [u8], at: usize, ip: &str, port: u16) {
    let addr: Ipv4Addr = ip.parse().expect("test address");
    p[at..at + 4].copy_from_slice(&addr.octets());
    p[at + 4..at + 6].copy_from_slice(&port.to_le_bytes());
}

// ---- routing ----

#[test]
fn a_set_route_addresses_its_bays_as_u16() {
    let mut h = command_device(40);

    // mbay_port_id is a u16, so both bays are two bytes and no_power_on lands
    // at 20. Reading them as bytes at 16 and 17 would put the sink's high byte
    // in the source.
    let mut p = vec![0u8; 21];
    p[0..12].copy_from_slice(b"P9SN00000001");
    p[16..18].copy_from_slice(&300u16.to_le_bytes()); // a sink bay above a byte
    p[18..20].copy_from_slice(&7u16.to_le_bytes());
    p[20] = 1;
    h.feed(op::MX_SET_ROUTE, &p);

    let request = h
        .events
        .iter()
        .find_map(|e| match e {
            Event::SetRouteRequested { request, .. } => Some(request.clone()),
            _ => None,
        })
        .expect("no route request");
    assert_eq!(request.serial, "P9SN00000001");
    assert_eq!(request.sink_bay, 300);
    assert_eq!(request.source_bay, 7);
    assert!(request.no_power_on);
    assert!(!request.audio_only);
}

#[test]
fn an_audio_set_route_has_no_power_on_byte() {
    let mut h = command_device(41);

    // AUDIO_SET_ROUTE addresses its target by serial like MX_SET_ROUTE, and is
    // as long, but a unit does not read the power-on byte.
    let mut p = vec![0u8; 21];
    p[0..12].copy_from_slice(b"P9SN00000002");
    p[16..18].copy_from_slice(&4u16.to_le_bytes());
    p[18..20].copy_from_slice(&2u16.to_le_bytes());
    p[20] = 1;
    h.feed(op::AUDIO_SET_ROUTE, &p[..20]);
    assert!(
        !h.saw(|e| matches!(e, Event::SetRouteRequested { .. })),
        "a unit drops one of 20 bytes"
    );
    h.feed(op::AUDIO_SET_ROUTE, &p);

    let request = h
        .events
        .iter()
        .find_map(|e| match e {
            Event::SetRouteRequested { request, .. } => Some(request.clone()),
            _ => None,
        })
        .expect("no route request");
    assert!(request.audio_only);
    assert_eq!((request.sink_bay, request.source_bay), (4, 2));
    assert!(!request.no_power_on);
}

// ---- infrared ----

#[test]
fn an_ir_capture_aligns_its_timestamp() {
    let mut h = command_device(42);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            3,
            0,
            0,
            "Input 1",
            "Sky",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );

    // mxr_ir_data is not packed, so the u32 timestamp aligns to 4 and two
    // padding bytes follow the port.
    let mut p = poisoned(24 + 8);
    p[0..2].copy_from_slice(&3u16.to_le_bytes());
    p[4..8].copy_from_slice(&0xAABB_CCDDu32.to_le_bytes());
    p[8..12].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    p[12..14].copy_from_slice(&2u16.to_le_bytes()); // timer resolution
    p[14..16].copy_from_slice(&38000u16.to_le_bytes()); // carrier frequency
                                                        // Four timings, two bytes each, which is the eight that follow.
    p[16..18].copy_from_slice(&4u16.to_le_bytes()); // timing count
    p[18..20].copy_from_slice(&0u16.to_le_bytes()); // repeat offset
    p[20] = 1; // status
    p[24..].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    h.feed(op::RC_IR, &p);

    let capture = h
        .events
        .iter()
        .find_map(|e| match e {
            Event::IrCaptured { capture, .. } => Some(capture.clone()),
            _ => None,
        })
        .expect("no capture");
    assert_eq!(capture.port, 3);
    assert_eq!(capture.timestamp, 0xAABB_CCDD);
    assert_eq!(capture.last_change, 0x1122_3344);
    assert_eq!(capture.meta.frequency, 38000);
    assert_eq!(capture.meta.nb_timings, 4);
    assert_eq!(capture.meta.status, 1);
    assert_eq!(capture.timings, [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn an_ir_capture_naming_no_port_belongs_to_the_senders_output() {
    let mut h = command_device(42);
    let mut bays = bay_config_rec(
        0,
        0,
        0,
        "Input 1",
        "",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    bays.extend(bay_config_rec(
        16,
        1,
        0,
        "Output 1",
        "Lounge",
        BayStatus::NONE,
        BayFeatures::HDMI_OUT,
    ));
    h.feed(op::SYS_BAY_CONFIG, &bays);

    let mut p = poisoned(24 + 4);
    p[0..2].copy_from_slice(&0xFFFFu16.to_le_bytes());
    p[16..18].copy_from_slice(&2u16.to_le_bytes()); // timing count
    p[24..].copy_from_slice(&[1, 2, 3, 4]);
    h.feed(op::RC_IR, &p);

    let (bay, capture) = h
        .events
        .iter()
        .find_map(|e| match e {
            Event::IrCaptured { bay, capture } => Some((*bay, capture.clone())),
            _ => None,
        })
        .expect("no capture");
    assert_eq!(bay.port, 16);
    assert_eq!(capture.port, 0xFFFF);
}

/// Both timing widths are read, and both reach a caller as the wider one.
///
/// The header counts timings rather than bytes, so what follows it is what says
/// which width arrived: the same count takes twice the room in the wider form.
/// A narrow list is widened rather than refused - the values are the device's
/// and only the encoding differs - so a caller gets one representation whatever
/// sent it. A frame carrying less than even the narrow form declares is
/// refused, and bytes behind a full list are not timings.
#[test]
fn an_ir_capture_reads_both_timing_widths() {
    let mut h = command_device(44);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            3,
            0,
            0,
            "Input 1",
            "Sky",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    let capture_of = |h: &Harness| {
        h.events.iter().find_map(|e| match e {
            Event::IrCaptured { capture, .. } => Some(capture.clone()),
            _ => None,
        })
    };
    let frame = |count: u16, tail: &[u8]| {
        let mut p = poisoned(24 + tail.len());
        p[0..2].copy_from_slice(&3u16.to_le_bytes());
        p[16..18].copy_from_slice(&count.to_le_bytes());
        p[24..].copy_from_slice(tail);
        p
    };

    // Four one-byte timings, which is what a sender predating the widening
    // appends. Each reaches the caller as the same value two bytes wide.
    h.feed(op::RC_IR, &frame(4, &[1, 2, 3, 4]));
    assert_eq!(
        capture_of(&h).expect("a narrow list was refused").timings,
        [1, 0, 2, 0, 3, 0, 4, 0],
        "a narrow list was not widened to the reported representation"
    );

    // The same count in the wider form is taken as it stands, and the eight
    // bytes behind the list are not timings.
    h.events.clear();
    h.feed(
        op::RC_IR,
        &frame(4, &[1, 0, 2, 0, 3, 0, 4, 0, 9, 9, 9, 9, 9, 9, 9, 9]),
    );
    assert_eq!(
        capture_of(&h).expect("a whole list was refused").timings,
        [1, 0, 2, 0, 3, 0, 4, 0],
        "bytes behind the list were read as timings"
    );

    // Less than even the narrow form declares is refused rather than truncated.
    h.events.clear();
    h.feed(op::RC_IR, &frame(4, &[1, 2, 3]));
    assert!(
        capture_of(&h).is_none(),
        "a list shorter than its own count was handed to a caller"
    );
}

/// A burst with no timings is not a capture.
///
/// The struct ends at 24 and a receiver measures one timing past it before it
/// reads a field, so a frame that stops at the struct is one nothing acted on
/// - and it carries no burst to hand a caller either.
#[test]
fn an_ir_frame_with_no_timings_is_not_a_capture() {
    let mut h = command_device(43);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            3,
            0,
            0,
            "Input 1",
            "Sky",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );

    let mut p = poisoned(24);
    p[0..2].copy_from_slice(&3u16.to_le_bytes());
    h.feed_proto(op::RC_IR, 0x19, &p);
    assert!(
        !h.saw(|e| matches!(e, Event::IrCaptured { .. })),
        "a frame that stops at the struct was reported as a burst"
    );
}

/// A blast request with no timings is not a request.
///
/// The addressed device measures the struct plus one timing before it looks at
/// anything else, so a request that stops at the struct asks it for nothing.
#[test]
fn an_ir_request_with_no_timings_is_not_a_request() {
    let mut h = command_device(44);
    let target = uid_n(45);

    let mut p = poisoned(36);
    p[0..16].copy_from_slice(target.as_bytes());
    h.feed(op::RC_IR_TX, &p);
    assert!(
        !h.saw(|e| matches!(e, Event::IrTransmitRequested { .. })),
        "a request that stops at the struct reached the caller"
    );
}

#[test]
fn ir_transmit_timings_start_at_the_struct_size() {
    let mut h = command_device(70);
    let target = uid_n(71);

    // mxr_tx_ir_data is unpacked and 4-aligned, so the firmware appends the
    // timings at sizeof = 36. Taking them from the end of the last field would
    // shift every u16 timing by two bytes.
    //
    // Poisoned so the padding at 18..20 and the struct tail at 33..36 are not
    // zero: a field read at the right offset but the wrong width shows here.
    let mut p = poisoned(36 + 6);
    p[0..16].copy_from_slice(target.as_bytes());
    p[16] = 1;
    p[17] = 2;
    p[20..24].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    p[24..26].copy_from_slice(&0u16.to_le_bytes()); // meta.timer_resolution
    p[26..28].copy_from_slice(&38000u16.to_le_bytes()); // meta.frequency
    p[28..30].copy_from_slice(&3u16.to_le_bytes()); // meta.nb_timings
    p[30..32].copy_from_slice(&0u16.to_le_bytes()); // meta.repeat_offset
    p[32] = 0; // meta.status
    p[36..].copy_from_slice(&[1, 0, 2, 0, 3, 0]);
    h.feed(op::RC_IR_TX, &p);

    let request = h
        .events
        .iter()
        .find_map(|e| match e {
            Event::IrTransmitRequested { request, .. } => Some(request.clone()),
            _ => None,
        })
        .expect("no transmit request");
    assert_eq!(request.target, target);
    assert_eq!((request.local_mode, request.local_bay), (1, 2));
    assert_eq!(request.timestamp, 0xDEAD_BEEF);
    assert_eq!(request.meta.frequency, 38000);
    assert_eq!(request.meta.nb_timings, 3);
    assert_eq!(
        request.timings,
        [1, 0, 2, 0, 3, 0],
        "the timings start at the struct size, not at the end of the last field"
    );

    // The count says how many timings there are, not the frame's length; a
    // unit blasts nothing from a frame short of them, or from one timing,
    // which is only the leading slot.
    for (count, taken) in [(2u16, true), (4, false), (1, false)] {
        h.events.clear();
        p[28..30].copy_from_slice(&count.to_le_bytes());
        h.feed(op::RC_IR_TX, &p);
        let got = h.events.iter().find_map(|e| match e {
            Event::IrTransmitRequested { request, .. } => Some(request.timings.len()),
            _ => None,
        });
        assert_eq!(
            got,
            taken.then_some(2 * usize::from(count)),
            "{count} timings"
        );
    }
}

// ---- EDID ----

#[test]
fn a_combined_edid_reply_carries_a_mode_per_record() {
    let mut h = command_device(44);

    // A combined reply is two 257-byte records, so the mode byte leads both
    // halves rather than one mode covering the pair.
    let mut p = vec![0u8; 2 * 257];
    p[0] = 0; // input
    p[1] = 0xAB;
    p[257] = 1; // output
    p[258] = 0xCD;
    h.feed(op::DEV_EDID, &p);

    let records: Vec<_> = h
        .events
        .iter()
        .filter_map(|e| match e {
            Event::EdidReceived { edid, .. } => Some(edid.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(records.len(), 2);
    assert!(!records[0].output);
    assert_eq!(records[0].data.len(), 256);
    assert_eq!(records[0].data[0], 0xAB);
    assert!(records[1].output);
    assert_eq!(records[1].data[0], 0xCD);
}

#[test]
fn an_edid_request_is_not_a_record() {
    let mut h = command_device(45);
    let target = uid_n(99);

    let mut p = target.as_bytes().to_vec();
    p.push(1);
    h.feed(op::DEV_EDID, &p);

    assert!(h.saw(
        |e| matches!(e, Event::EdidRequested { request, .. } if request.target == target && request.output)
    ));
    assert!(
        !h.saw(|e| matches!(e, Event::EdidReceived { .. })),
        "a 17-byte request also decoded as an EDID record"
    );
}

// ---- video wall ----

#[test]
fn a_video_wall_command_separates_a_clear_from_a_revert() {
    let mut h = command_device(46);
    let target = uid_n(77);

    let wall = |op: VideoWallOp, w: u16, h: u16| {
        // Poisoned, so the three pad bytes after the op byte are not zero.
        let mut p = poisoned(32);
        p[0..16].copy_from_slice(target.as_bytes());
        p[16..18].copy_from_slice(&1920u16.to_le_bytes());
        p[18..20].copy_from_slice(&0u16.to_le_bytes());
        p[20..22].copy_from_slice(&w.to_le_bytes());
        p[22..24].copy_from_slice(&h.to_le_bytes());
        p[24..26].copy_from_slice(&3840u16.to_le_bytes());
        p[26..28].copy_from_slice(&2160u16.to_le_bytes());
        p[28] = op.to_wire();
        p
    };
    let latest = |h: &Harness| -> VideoWallCommand {
        h.events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::VideoWallCommand { command, .. } => Some(*command),
                _ => None,
            })
            .expect("no wall command")
    };

    h.feed(op::V2IP_VIDEO_WALL, &wall(VideoWallOp::STORE, 1920, 1080));
    let got = latest(&h);
    assert_eq!(got.target, target);
    assert_eq!((got.pos_x, got.pos_y), (1920, 0));
    assert_eq!((got.width, got.height), (1920, 1080));
    assert_eq!((got.raster_w, got.raster_h), (3840, 2160));
    assert_eq!(got.op, VideoWallOp::STORE);
    assert!(got.has_window() && !got.is_cleared());

    // A zero width is the wire spelling of "clear the wall", not "unset".
    h.feed(op::V2IP_VIDEO_WALL, &wall(VideoWallOp::PREVIEW, 0, 0));
    assert!(latest(&h).is_cleared());

    // A revert zeroes the geometry and the receiver ignores it, so those zeros
    // are not a clear.
    h.feed(op::V2IP_VIDEO_WALL, &wall(VideoWallOp::REVERT, 0, 0));
    let got = latest(&h);
    assert!(!got.has_window());
    assert!(!got.is_cleared());
}

/// The length check is a floor, matching the device's.
///
/// A sink accepts a payload longer than the struct and ignores the tail, which
/// is the room the frame has to grow in. A decoder that demanded the exact
/// size would refuse traffic the sinks are already honouring, and would do it
/// on the wire rather than at a version boundary anyone could see coming.
#[test]
fn a_longer_video_wall_frame_is_read_and_its_tail_ignored() {
    let mut h = command_device(47);
    let target = uid_n(78);

    let mut p = poisoned(48);
    p[0..16].copy_from_slice(target.as_bytes());
    p[16..18].copy_from_slice(&64u16.to_le_bytes());
    p[18..20].copy_from_slice(&128u16.to_le_bytes());
    p[20..22].copy_from_slice(&1920u16.to_le_bytes());
    p[22..24].copy_from_slice(&1080u16.to_le_bytes());
    p[24..26].copy_from_slice(&3840u16.to_le_bytes());
    p[26..28].copy_from_slice(&2160u16.to_le_bytes());
    p[28] = VideoWallOp::STORE.to_wire();
    // Everything from 29 on stays poisoned: a field read past the struct picks
    // it up, and the assertions below are all inside the struct.
    h.feed(op::V2IP_VIDEO_WALL, &p);

    let got = h
        .events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::VideoWallCommand { command, .. } => Some(*command),
            _ => None,
        })
        .expect("a frame longer than the struct was dropped");
    assert_eq!(got.target, target);
    assert_eq!((got.pos_x, got.pos_y), (64, 128));
    assert_eq!((got.width, got.height), (1920, 1080));
    assert_eq!((got.raster_w, got.raster_h), (3840, 2160));
    assert_eq!(got.op, VideoWallOp::STORE);

    // The paired direction: one byte short of the struct is still dropped, so
    // the acceptance above is not one a decoder without any check would give.
    let before = h.events.len();
    h.feed(op::V2IP_VIDEO_WALL, &poisoned(31));
    assert_eq!(
        h.events.len(),
        before,
        "a payload shorter than the struct produced an event"
    );
}

// ---- remote control ----

#[test]
fn a_key_and_an_action_request_share_their_layout() {
    let mut h = command_device(47);
    let target = uid_n(88);

    let mk = |value: u16| {
        let mut p = vec![0u8; 20];
        p[0..16].copy_from_slice(target.as_bytes());
        p[16..18].copy_from_slice(&300u16.to_le_bytes());
        p[18..20].copy_from_slice(&value.to_le_bytes());
        p
    };
    h.feed(op::RC_TX_KEY, &mk(0x0041));
    h.feed(op::RC_TX_ACTION, &mk(RcAction::POWER_ON.to_wire()));

    assert!(h.saw(|e| matches!(e, Event::KeyTransmitRequested { request, .. }
        if request.target == target && request.local_bay == 300 && request.key == RcKey::from_wire(0x41))));
    assert!(h.saw(
        |e| matches!(e, Event::ActionTransmitRequested { request, .. }
        if request.local_bay == 300 && request.action == RcAction::POWER_ON)
    ));
}

#[test]
fn rc_settings_read_one_flag_byte() {
    let mut h = command_device(53);
    let sender = h.sender;

    let mut p = vec![0u8; 48];
    p[0..16].copy_from_slice(sender.as_bytes());
    p[16..20].copy_from_slice(&7u32.to_le_bytes()); // RC_TARGET_MX_REMOTE
    p[20..24].copy_from_slice(&[10, 8, 80, 30]);
    // CEC on, RC forwarded, status 3.
    p[24..26].copy_from_slice(&(1u16 | (1 << 2) | (3 << 4)).to_le_bytes());
    h.feed(op::RC_SETTINGS, &p);

    let s = h.device().rc_settings.clone().expect("no rc settings");
    assert_eq!(s.rc_target, 7);
    assert_eq!(s.ip, Some(Ipv4Addr::new(10, 8, 80, 30)));
    assert!(s.cec_enabled);
    assert!(!s.cec_auto_on);
    assert!(s.forward_rc);
    assert!(!s.forward_ir);
    assert_eq!(s.rc_status, 3);
}

/// A device reports its own remote-control settings and only management
/// changes them, so another peer's frame about it moves nothing.
#[test]
fn rc_settings_about_another_device_need_management_standing() {
    let mut h = command_device(54);
    let subject = h.sender;
    let settings_for = |forward_rc: bool| {
        let mut p = vec![0u8; 48];
        p[0..16].copy_from_slice(subject.as_bytes());
        p[16] = 1; // RC_TARGET_CEC
        p[24] = if forward_rc { 1 << 2 } else { 0 };
        p
    };
    h.feed(op::RC_SETTINGS, &settings_for(false));

    let peer = uid_n(79);
    h.feed_as(
        peer,
        op::SYS_HELLO,
        &hello_payload(
            0x28,
            "ONEIP",
            "CM0005",
            "4.8.0",
            DeviceFeature::VIDEO_ROUTING,
        ),
    );
    h.feed_as(peer, op::RC_SETTINGS, &settings_for(true));
    let s = h.state.device(subject).and_then(|d| d.rc_settings.clone());
    assert_eq!(
        s.map(|s| s.forward_rc),
        Some(false),
        "a peer without standing rewrote another device's settings"
    );

    let controller = uid_n(80);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x28, "Ctrl", "CTRL0004", "4.8.0", DeviceFeature::MANAGER),
    );
    h.feed_as(controller, op::RC_SETTINGS, &settings_for(true));
    let s = h.state.device(subject).and_then(|d| d.rc_settings.clone());
    assert_eq!(
        s.map(|s| s.forward_rc),
        Some(true),
        "management's write was dropped"
    );
}

#[test]
fn an_rc_status_name_starts_past_the_reserved_bits() {
    let mut h = command_device(72);
    let sender = h.sender;

    let mut p = vec![0u8; 48];
    p[0..16].copy_from_slice(sender.as_bytes());
    p[16..20].copy_from_slice(&7u32.to_le_bytes());
    p[20..24].copy_from_slice(&[10, 8, 80, 30]);
    p[24] = 1 | (1 << 3) | (5 << 4); // CEC on, IR forwarded, status 5
                                     // Byte 25 is dead space in the same bitfield container; a decoder reading
                                     // 24..26 as one little-endian u16 and shifting would pick this up.
    p[25] = 0xFF;
    p[28..37].copy_from_slice(b"Detecting");
    h.feed(op::RC_SETTINGS, &p);

    let s = h.device().rc_settings.clone().expect("no rc settings");
    assert!(s.cec_enabled);
    assert!(!s.cec_auto_on);
    assert!(!s.forward_rc);
    assert!(s.forward_ir);
    assert_eq!(s.rc_status, 5);
    assert_eq!(s.status_name, "Detecting");
}

/// Bytes 16..19 and 24..27 of three real `RC_SETTINGS` frames, from units all
/// configured for CEC.
///
/// The control method is one byte and the three that follow are padding the
/// firmware never clears, so they carry live stack content that differs per
/// frame. Reading the field as a u32 makes one unchanged setting decode as
/// three different values; the expectation below comes from the units' known
/// configuration, not from what the decoder produces.
const RC_SETTINGS_CAPTURES: [([u8; 4], [u8; 4]); 3] = [
    ([0x01, 0x73, 0x20, 0x28], [0x0f, 0x6f, 0x05, 0x28]),
    ([0x01, 0x6e, 0x1e, 0x28], [0x0f, 0x6f, 0x05, 0x28]),
    ([0x01, 0xb5, 0x1b, 0x28], [0x0f, 0x00, 0x00, 0x00]),
];

#[test]
fn rc_settings_padding_is_not_part_of_the_field() {
    for (index, (rc_target, flags)) in RC_SETTINGS_CAPTURES.iter().enumerate() {
        let mut h = command_device(90 + index as u8);
        let sender = h.sender;

        let mut p = vec![0u8; 48];
        p[0..16].copy_from_slice(sender.as_bytes());
        p[16..20].copy_from_slice(rc_target);
        p[20..24].copy_from_slice(&[10, 8, 80, 30]);
        p[24..28].copy_from_slice(flags);
        // status_name stays empty: firmware writes a NUL and returns for any
        // non-network target, so a CEC unit cannot legitimately report one.
        h.feed(op::RC_SETTINGS, &p);

        let s = h.device().rc_settings.clone().expect("no rc settings");
        // RC_TARGET_CEC, identical across all three despite the padding.
        assert_eq!(s.rc_target, 1, "capture {index} swallowed the padding");
        assert!(
            s.cec_enabled && s.cec_auto_on && s.forward_rc && s.forward_ir,
            "capture {index}: 0x0f should set all four flags"
        );
        assert_eq!(s.rc_status, 0, "capture {index}");
        assert_eq!(s.status_name, "", "capture {index}");
    }
}

// ---- device state ----

#[test]
fn setup_status_and_installer() {
    let mut h = command_device(48);

    h.feed(op::SETUP_STATUS, &[1]);
    assert_eq!(h.device().setup_done, Some(true));
    h.feed(op::SETUP_STATUS, &[0]);
    assert_eq!(h.device().setup_done, Some(false));
    h.feed(op::SETUP_STATUS, &[2]);
    assert_eq!(h.device().setup_done, Some(true), "any value but 0 is done");

    h.feed(op::SET_INSTALLER, &[0x34, 0x12]);
    assert_eq!(h.device().installer_id, Some(0x1234));
}

#[test]
fn a_filter_status_lists_every_uid_past_the_target() {
    let mut h = command_device(49);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            2,
            1,
            0,
            "Output 1",
            "TV",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );

    let (a, b) = (uid_n(61), uid_n(62));
    let mut p = h.sender.as_bytes().to_vec();
    p.extend_from_slice(a.as_bytes());
    p.extend_from_slice(b.as_bytes());
    h.feed(op::BAY_FILTER_STATUS, &p);

    assert_eq!(h.bay(2).filtered, [a, b]);
}

#[test]
fn power_save_arrives_in_both_forms() {
    let mut h = command_device(50);
    // Every unit takes these from management only.
    h.sender = h.controller();

    h.feed(op::V2IP_POWER_SAVE, &[1]);
    assert!(
        h.saw(|e| matches!(e, Event::PowerSaveRequested { request, .. }
        if request.target.is_none() && request.enabled))
    );

    let target = uid_n(55);
    let mut p = target.as_bytes().to_vec();
    p.push(0);
    h.feed(op::V2IP_POWER_SAVE, &p);
    assert!(
        h.saw(|e| matches!(e, Event::PowerSaveRequested { request, .. }
        if request.target == Some(target) && !request.enabled))
    );
}

#[test]
fn a_factory_reset_arrives_in_three_forms() {
    let mut h = command_device(51);
    // Every unit takes these from management only.
    h.sender = h.controller();
    let latest = |h: &Harness| {
        h.events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::FactoryResetRequested { request, .. } => Some(*request),
                _ => None,
            })
            .expect("no reset request")
    };

    h.feed(op::SYS_FACTORY_RESET, &[0xFF]);
    let got = latest(&h);
    assert!(got.all);
    assert_eq!(got.target, None);

    let target = uid_n(56);
    h.feed(op::SYS_FACTORY_RESET, target.as_bytes());
    let got = latest(&h);
    assert!(!got.all);
    assert_eq!(got.target, Some(target));

    // An empty payload addresses every unit too.
    h.feed(op::SYS_FACTORY_RESET, &[]);
    let got = latest(&h);
    assert!(got.all);
    assert_eq!(got.target, None);

    // A unit takes no other length, not even a uid with bytes behind it, so
    // nothing is reported for one.
    let mut grown = target.as_bytes().to_vec();
    grown.push(0);
    for p in [&[0x01, 0x02, 0x03][..], &[0xFF, 0xFF], &grown] {
        let before = h.events.len();
        h.feed(op::SYS_FACTORY_RESET, p);
        assert!(
            !h.events[before..]
                .iter()
                .any(|e| matches!(e, Event::FactoryResetRequested { .. })),
            "a {}-byte payload was read as a reset",
            p.len()
        );
    }
}

#[test]
fn a_reboot_arrives_in_three_forms() {
    let mut h = command_device(57);
    // Every unit takes these from management only.
    h.sender = h.controller();
    let latest = |h: &Harness| {
        h.events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::RebootRequested { request, .. } => Some(*request),
                _ => None,
            })
            .expect("no reboot request")
    };
    let target = uid_n(58);
    h.feed(op::SYS_REBOOT, target.as_bytes());
    assert_eq!(
        latest(&h),
        RebootRequest {
            all: false,
            target: Some(target)
        }
    );
    for every in [&[][..], &[0xFF]] {
        h.feed(op::SYS_REBOOT, every);
        assert_eq!(
            latest(&h),
            RebootRequest {
                all: true,
                target: None
            }
        );
    }
    let mut grown = target.as_bytes().to_vec();
    grown.push(0);
    for p in [&[0x01][..], &grown] {
        let before = h.events.len();
        h.feed(op::SYS_REBOOT, p);
        assert!(
            !h.events[before..]
                .iter()
                .any(|e| matches!(e, Event::RebootRequested { .. })),
            "a {}-byte payload was read as a reboot",
            p.len()
        );
    }
}

#[test]
fn a_payload_that_grew_at_the_back_is_still_read() {
    // A protocol update appends to an opcode's payload and leaves the fields
    // ahead of the addition where they were, which is the only way a newer
    // device stays readable by an older client. A handler that requires an
    // exact length reads such a frame as neither of the forms it knows, and
    // drops or misfiles the whole thing - fields it does understand included.
    // The symptom appears only once a device is upgraded, so it is asserted
    // here rather than left to the first field that gets added.
    let mut h = command_device(52);
    let target = uid_n(64);
    let grown = |base: &[u8]| {
        let mut p = base.to_vec();
        p.extend_from_slice(&[0x5A, 0x5B, 0x5C]);
        p
    };

    let mut record = vec![0u8; 257];
    record[0] = 1; // output
    record[1] = 0xAB;
    h.feed(op::DEV_EDID, &grown(&record));
    assert!(
        h.saw(|e| matches!(e, Event::EdidReceived { edid, .. }
        if edid.output && edid.data.len() == 256 && edid.data[0] == 0xAB)),
        "an EDID record with bytes appended was not read as a record"
    );

    let mut request = target.as_bytes().to_vec();
    request.push(1);
    h.feed(op::DEV_EDID, &grown(&request));
    assert!(
        h.saw(|e| matches!(e, Event::EdidRequested { request, .. }
        if request.target == target && request.output)),
        "an EDID request with bytes appended was not read as a request"
    );

    let mut power = target.as_bytes().to_vec();
    power.push(1);
    h.feed(op::V2IP_POWER_SAVE, &grown(&power));
    assert!(
        h.saw(|e| matches!(e, Event::PowerSaveRequested { request, .. }
        if request.target == Some(target) && request.enabled)),
        "an addressed power-save request with bytes appended lost its target"
    );
}

#[test]
fn a_reply_holds_as_many_edid_records_as_it_is_long() {
    // The count is not enumerated: the output flag leads every record, so a
    // reply carrying a third is three records rather than an unknown length.
    let mut h = command_device(53);
    let mut p = vec![0u8; 3 * 257];
    for (i, mark) in [0xA1u8, 0xA2, 0xA3].iter().enumerate() {
        p[i * 257] = u8::from(i == 1); // only the middle record is an output
        p[i * 257 + 1] = *mark;
    }
    h.feed(op::DEV_EDID, &p);

    let records: Vec<_> = h
        .events
        .iter()
        .filter_map(|e| match e {
            Event::EdidReceived { edid, .. } => Some(edid.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(records.len(), 3, "a three-record reply was not read");
    assert_eq!(
        records.iter().map(|r| r.data[0]).collect::<Vec<_>>(),
        [0xA1, 0xA2, 0xA3]
    );
    assert_eq!(
        records.iter().map(|r| r.output).collect::<Vec<_>>(),
        [false, true, false],
        "the flag leading each record was not read per record"
    );
}

/// A filter list names its sink, and a unit takes one about its own sink or
/// from management, and only as whole uids.
#[test]
fn a_filter_list_lands_on_the_sink_it_names() {
    let mut h = command_device(54);
    let sink = h.sender;
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            2,
            1,
            0,
            "Output 1",
            "TV",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    let list = |filtered: &[DeviceUid]| {
        let mut p = sink.as_bytes().to_vec();
        for uid in filtered {
            p.extend_from_slice(uid.as_bytes());
        }
        p
    };

    let (one, two) = (uid_n(65), uid_n(66));
    h.feed(op::BAY_FILTER_STATUS, &list(&[one]));
    assert_eq!(h.bay(2).filtered, [one]);

    let mut partial = list(&[two]);
    partial.extend_from_slice(&[0x5A, 0x5B, 0x5C]);
    h.feed(op::BAY_FILTER_STATUS, &partial);
    assert_eq!(h.bay(2).filtered, [one], "a partial uid was taken");

    // A peer that is not management changes nothing about another's sink.
    let peer = uid_n(67);
    h.feed_as(
        peer,
        op::SYS_HELLO,
        &hello_payload(0x2F, "ONEIP", "CM0002", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    h.feed_as(peer, op::BAY_FILTER_STATUS, &list(&[two]));
    assert_eq!(h.bay(2).filtered, [one], "a third party set the list");

    // Management does, and the list is the sink's rather than its own.
    let controller = uid_n(68);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2F, "Ctrl", "CTRL0001", "4.8.0", DeviceFeature::MANAGER),
    );
    h.feed_as(controller, op::BAY_FILTER_STATUS, &list(&[two]));
    assert_eq!(h.bay(2).filtered, [two], "management's list was lost");
}

/// A unit reads a rename only with its padding, and keeps 15 characters of a
/// name that fills the field.
#[test]
fn a_bay_name_is_read_as_a_unit_keeps_it() {
    let mut h = command_device(52);
    let controller = h.controller();
    h.sender = controller;
    let target = uid_n(57);

    let mut p = target.as_bytes().to_vec();
    p.extend_from_slice(&300u16.to_le_bytes());
    p.extend_from_slice(b"0123456789ABCDEF"); // fills the field
    h.feed(op::CHANGE_BAY_NAME, &p);
    assert!(
        !h.saw(|e| matches!(e, Event::BayNameChangeRequested { .. })),
        "a rename without its padding was taken"
    );

    p.extend_from_slice(&[0; 6]);
    h.feed(op::CHANGE_BAY_NAME, &p);
    assert!(
        h.saw(|e| matches!(e, Event::BayNameChangeRequested { change, .. }
        if change.target == target && change.port == 300 && change.name == "0123456789ABCDE"))
    );
}

// ---- audio ----

/// A controller, which may command the units' audio.
fn audio_controller(h: &mut Harness) -> DeviceUid {
    let controller = uid_n(0xC0);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2F, "Ctrl", "CTRL00C0", "4.8.0", DeviceFeature::MANAGER),
    );
    controller
}

#[test]
fn an_audio_select_input_names_its_sink_twice() {
    let mut h = command_device(60);
    let sender = h.sender;
    let source = uid_n(61);
    let controller = audio_controller(&mut h);

    // The body names the sink again at 20 with the source at 36. Decoding
    // those the other way round swaps source and sink.
    let mut p = audio_cmd(3, sender);
    p.extend_from_slice(sender.as_bytes());
    p.extend_from_slice(source.as_bytes());
    p.extend_from_slice(&[7, 0, 9, 0]); // sink endpoint 7, source endpoint 9
    h.feed_as(controller, op::V2IP_AUDIO, &p);

    let want = AudioChangeSource {
        source_uid: source,
        source_id: 9,
        target_uid: sender,
        target_id: 7,
    };
    assert!(h.saw(|e| matches!(e, Event::AudioSelectInput { change, .. } if *change == want)));
    assert_eq!(h.device().audio_select, Some(want));
}

/// An audio module on released firmware up to 4.4.2 selects an input with
/// an 8-byte body naming two endpoints of the unit the header names.
#[test]
fn an_older_audio_select_input_names_two_endpoints_of_one_unit() {
    let mut h = command_device(62);
    let unit = h.sender;
    let controller = audio_controller(&mut h);
    let mut p = audio_cmd(3, unit);
    p.extend_from_slice(&audio_param(4, 9));
    h.feed_as(controller, op::V2IP_AUDIO, &p);
    let want = AudioChangeSource {
        source_uid: unit,
        source_id: 9,
        target_uid: unit,
        target_id: 4,
    };
    assert_eq!(h.device().audio_select, Some(want));
}

#[test]
fn audio_endpoint_commands_carry_an_endpoint_and_a_value() {
    let mut h = command_device(64);
    let unit = h.sender;
    let controller = audio_controller(&mut h);
    let mut send = |sub: u16, endpoint: u16, value: u32| {
        let mut p = audio_cmd(sub, unit);
        p.extend_from_slice(&audio_param(endpoint, value));
        h.feed_as(controller, op::V2IP_AUDIO, &p);
    };
    send(1, 2, 1); // mute
    send(2, 3, 0); // trigger
    send(4, 4, 80); // volume
    send(6, 5, 1); // lock

    assert!(h.saw(|e| matches!(
        e,
        Event::AudioEndpointMute {
            endpoint: 2,
            muted: true,
            ..
        }
    )));
    assert!(h.saw(|e| matches!(
        e,
        Event::AudioEndpointTrigger {
            endpoint: 3,
            active: false,
            ..
        }
    )));
    assert!(h.saw(|e| matches!(
        e,
        Event::AudioEndpointVolume {
            endpoint: 4,
            volume: 80,
            ..
        }
    )));
    assert!(h.saw(|e| matches!(
        e,
        Event::AudioEndpointLock {
            endpoint: 5,
            locked: true,
            ..
        }
    )));

    // Each names the unit that must act, not the controller that asked, and
    // a peer that is not management asks nothing.
    assert!(h.saw(|e| matches!(e, Event::AudioEndpointMute { device, .. } if *device == unit)));
    let peer = uid_n(65);
    h.feed_as(
        peer,
        op::SYS_HELLO,
        &hello_payload(0x2F, "ONEIP", "CM0065", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    h.events.clear();
    let mut p = audio_cmd(1, unit);
    p.extend_from_slice(&audio_param(2, 0));
    h.feed_as(peer, op::V2IP_AUDIO, &p);
    assert!(!h.saw(|e| matches!(e, Event::AudioEndpointMute { .. })));
}

// ---- multiviewer ----

#[test]
fn every_multiviewer_sub_command_surfaces() {
    let mut h = command_device(74);
    let sender = h.sender;

    // Commands come from management; a unit takes them from no one else.
    h.feed(op::V2IP_MULTIVIEWER, &mv_cmd(sender, 1, &[1, 2, 3]));
    assert!(!h.saw(|e| matches!(e, Event::MultiviewerCommand { .. })));
    let controller = h.controller();
    for sub in 0..16u8 {
        h.feed_as(
            controller,
            op::V2IP_MULTIVIEWER,
            &mv_cmd(sender, sub, &[1, 2, 3]),
        );
    }

    let seen: Vec<u8> = h
        .events
        .iter()
        .filter_map(|e| match e {
            Event::MultiviewerCommand { command, .. } => Some(command.op),
            _ => None,
        })
        .collect();
    assert_eq!(seen, (0..16u8).collect::<Vec<_>>());
    assert!(
        h.saw(|e| matches!(e, Event::MultiviewerCommand { command, .. }
        if *command == MultiviewerCommand { target: sender, op: 15, params: vec![1, 2, 3] }))
    );
}

#[test]
fn an_unnamed_enum_value_reaches_the_caller_as_itself() {
    let mut h = command_device(73);
    h.hello(
        0x28,
        "ONEIP-MV",
        "MV9",
        DeviceFeature::V2IP_SINK | DeviceFeature::MULTIVIEWER,
    );

    // The 192 bytes a status report carries, naming its sender; a shorter
    // one is not decoded.
    let mut p = vec![0u8; 192];
    p[24..40].copy_from_slice(h.sender.as_bytes());
    p[169] = 200; // a view mode far beyond anything named
    h.feed(op::V2IP_MULTIVIEWER, &p);
    let status = h.device().multiviewer.clone().expect("no multiviewer");
    assert_eq!(status.view_mode, MultiviewerViewMode::from_wire(200));

    // A firmware type must not read back as a known one either.
    let mut fw = vec![0u8; 12 + 8];
    fw[0] = 42;
    fw[12..17].copy_from_slice(b"9.9.9");
    h.feed(op::FIRMWARE_VERSION, &fw);
    assert!(h
        .device()
        .firmware
        .contains_key(&FirmwareType::from_wire(42)));
}

// ---- statistics ----

#[test]
fn the_stats_blocks_are_twenty_and_forty_four() {
    let mut h = command_device(80);

    // fpga_tx_stats and fpga_rx_stats carry their ALIGN(8) before the struct
    // keyword, where GCC ignores it, so the blocks are 20 and 44 rather than 24
    // and 48. The 128-byte total is stable by accident, so this pins the block
    // boundaries by reading a field from each rather than the total.
    let mut p = vec![0u8; 128];
    p[0..4].copy_from_slice(&11u32.to_le_bytes()); // tx totals, video
    p[20..24].copy_from_slice(&22u32.to_le_bytes()); // tx per minute, video
    p[40..44].copy_from_slice(&33u32.to_le_bytes()); // rx totals, video total
    p[76..80].copy_from_slice(&44u32.to_le_bytes()); // rx totals, anc seq errors
    p[80..84].copy_from_slice(&u32::from(V2ipDecoderState::STARTING.to_wire()).to_le_bytes());
    p[84..88].copy_from_slice(&55u32.to_le_bytes()); // rx per minute, video total
    p[124..128].copy_from_slice(&u32::from(V2ipDecoderState::BAD.to_wire()).to_le_bytes());
    h.feed(op::V2IP_STATS, &p);

    let stats = h.device().v2ip_stats.expect("no stats");
    assert_eq!(stats.tx.video, 11);
    assert_eq!(stats.tx_per_minute.video, 22);
    assert_eq!(stats.rx.video_total, 33);
    assert_eq!(stats.rx.anc_seq_errors, 44);
    assert_eq!(stats.rx_per_minute.video_total, 55);
    assert_eq!(stats.rx.decoder_state, V2ipDecoderState::STARTING);
    assert_eq!(stats.rx_per_minute.decoder_state, V2ipDecoderState::BAD);
}

#[test]
fn a_stats_request_is_not_a_report() {
    // The opcode carries a request as well as a report, and the request is far
    // short of the counters. The length test that separates them also guards
    // the slicing that reads the counter blocks, so failing it is not a missed
    // reading but a panic on a frame a device legitimately sends - and this
    // client would take itself down decoding traffic it asked for.
    let mut h = command_device(89);
    let mut request = uid_n(70).as_bytes().to_vec();
    request.push(1); // enable

    h.feed(op::V2IP_STATS, &request);
    assert!(
        h.device().v2ip_stats.is_none(),
        "a request was read as a report"
    );

    // A payload one byte short of the counters is the other side of the same
    // gate: nothing about it says request, and it must still not be sliced.
    h.feed(op::V2IP_STATS, &[0u8; 127]);
    assert!(
        h.device().v2ip_stats.is_none(),
        "a truncated report was read as a whole one"
    );
}

#[test]
fn a_starting_decoder_is_not_a_verdict() {
    assert_eq!(V2ipDecoderState::STARTING.to_wire(), 3);
    for state in [V2ipDecoderState::UNKNOWN, V2ipDecoderState::STARTING] {
        assert!(!state.is_settled(), "{state} should not be a verdict");
    }
    for state in [V2ipDecoderState::HEALTHY, V2ipDecoderState::BAD] {
        assert!(state.is_settled(), "{state} should be a verdict");
    }
    assert_eq!(
        V2ipDecoderState::STARTING.to_string(),
        "Starting",
        "conflating a starting decoder with an unknown one loses the distinction"
    );
    assert_eq!(V2ipDecoderState::from_wire(9).to_string(), "state 9");
}

/// A statistics report with the decoder block appended, poisoned everywhere a
/// caller then writes nothing.
///
/// The counter blocks in front of it are left poisoned: the block is read from
/// the payload length rather than from anything in them, and a decode that
/// reached into them would read a number rather than a zero.
fn stats_with_decoder(valid: u8) -> Vec<u8> {
    let mut p = poisoned(152);
    p[128] = valid;
    p[129] = V2ipDecoderReason::FORMAT_MISMATCH.to_wire();
    p[130] = 0; // blocking
    p[131] = 0x77; // reserved, and never a colour depth
    p[132..134].copy_from_slice(&3840u16.to_le_bytes());
    p[134..136].copy_from_slice(&2160u16.to_le_bytes());
    p[136..138].copy_from_slice(&V2ipDecoderFormat::YCBCR_422.to_wire().to_le_bytes());
    p[138..140].copy_from_slice(&600u16.to_le_bytes());
    // Bit 20 is a cause this build does not name, and it is what makes the
    // word's width readable: every cause it does name fits in the low half.
    p[140..144].copy_from_slice(&((1u32 << 4) | (1u32 << 8) | (1u32 << 20)).to_le_bytes());
    p[144..148].copy_from_slice(&100_009u32.to_le_bytes());
    // The block's own tail padding, 20 bytes of fields rounded to 24. A device
    // sends it as zero, having cleared the payload buffer first, so this is
    // poison a parser must ignore rather than anything a sender puts there.
    p[148..152].copy_from_slice(&0xDEADBEEFu32.to_le_bytes());
    p
}

#[test]
fn an_idle_sink_keeps_every_cause_beneath_idle() {
    // A switched-off sink reports idle, and the word can carry causes beneath
    // it: what the decoder still observes is reported whether or not the sink
    // is on. Those bits are a reading, not a fault to escalate - idle outranks
    // them, and a caller testing a fault mask over the whole word would call a
    // sink somebody deliberately switched off broken. What this pins is that
    // the library reports the word as it arrived: suppressing the lower bits
    // here would answer that question for every caller, and answer it by
    // throwing away what the decoder saw.
    //
    // Which causes accompany idle is the sender's business and will change, so
    // this asserts the bits the fixture wrote rather than a word a device is
    // expected to produce.
    let mut h = command_device(88);
    let mut p = stats_with_decoder(1);
    p[129] = V2ipDecoderReason::IDLE.to_wire();
    p[140..144].copy_from_slice(
        &((1u32 << V2ipDecoderReason::NO_PACKETS.to_wire())
            | (1u32 << V2ipDecoderReason::NO_FORMAT.to_wire())
            | (1u32 << V2ipDecoderReason::IDLE.to_wire()))
        .to_le_bytes(),
    );
    h.feed(op::V2IP_STATS, &p);

    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no decoder reading");
    assert_eq!(d.reason, V2ipDecoderReason::IDLE, "idle did not win");
    for cause in [
        V2ipDecoderReason::NO_PACKETS,
        V2ipDecoderReason::NO_FORMAT,
        V2ipDecoderReason::IDLE,
    ] {
        assert!(
            d.has_cause(cause),
            "{cause} was dropped from a word that carried it"
        );
    }
    assert!(
        !d.has_cause(V2ipDecoderReason::PACKETS_DEGRADED),
        "a cause the word does not carry was reported"
    );
}

#[test]
fn the_decoder_block_is_read_at_its_own_offsets() {
    let mut h = command_device(81);
    let mut p = stats_with_decoder(1);
    // Every field distinct, and the counters in front of the block set so that
    // a decoder reading the block at the wrong base is visible as a counter
    // that moved.
    p[0..4].copy_from_slice(&11u32.to_le_bytes()); // tx totals, video
    p[40..44].copy_from_slice(&33u32.to_le_bytes()); // rx totals, video total
    p[80] = V2ipDecoderState::HEALTHY.to_wire();
    h.feed(op::V2IP_STATS, &p);

    let stats = h.device().v2ip_stats.expect("no stats");
    assert_eq!((stats.tx.video, stats.rx.video_total), (11, 33));
    assert_eq!(stats.rx.decoder_state, V2ipDecoderState::HEALTHY);

    let d = stats
        .decoder
        .reading()
        .expect("a valid decoder block read as no reading");
    assert_eq!(d.reason, V2ipDecoderReason::FORMAT_MISMATCH);
    assert!(
        !d.blocking,
        "the reserved byte beside it is set, and it is not the watchdog flag"
    );
    assert_eq!((d.width, d.height), (3840, 2160));
    assert_eq!(d.format, V2ipDecoderFormat::YCBCR_422);
    assert_eq!(d.updates, 600);
    assert_eq!(d.flags, (1u32 << 4) | (1u32 << 8) | (1u32 << 20));
    assert_eq!(d.blocked_count, 100_009);
    assert!(d.has_geometry());

    // The other direction, so that the flag above is read rather than always
    // false.
    p[130] = 1;
    h.feed(op::V2IP_STATS, &p);
    assert!(
        h.device()
            .v2ip_stats
            .expect("no stats")
            .decoder
            .reading()
            .expect("no reading")
            .blocking
    );
}

#[test]
fn a_report_that_stops_after_the_counters_carries_no_decoder_block() {
    let mut h = command_device(82);

    // What a sender predating the block sends. The bytes that would hold it are
    // absent rather than zero, so nothing here is a reading.
    let p = poisoned(128);
    h.feed(op::V2IP_STATS, &p);
    assert_eq!(
        h.device().v2ip_stats.expect("no stats").decoder,
        V2ipDecoderDetail::Absent
    );

    // And a longer report than this build knows still yields the block, since
    // a version adds to the tail.
    let mut long = stats_with_decoder(1);
    long.extend_from_slice(&poisoned(16));
    h.feed(op::V2IP_STATS, &long);
    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("a tail this build does not know cost it the block it does");
    assert_eq!((d.width, d.height), (3840, 2160));
}

#[test]
fn a_decoder_that_has_never_answered_offers_no_reading() {
    let mut h = command_device(83);

    // Everything behind `valid` still carries what a real reading would, which
    // is what a reader keying on any of it would report as a 4K picture.
    let p = stats_with_decoder(0);
    h.feed(op::V2IP_STATS, &p);
    assert_eq!(
        h.device().v2ip_stats.expect("no stats").decoder,
        V2ipDecoderDetail::NeverAnswered
    );
}

#[test]
fn geometry_says_there_is_no_signal_and_format_never_does() {
    let mut h = command_device(84);

    // A sink with nothing arriving: zero geometry beside a format of zero,
    // which is RGB and is exactly what a real RGB source reads as.
    let mut p = stats_with_decoder(1);
    p[129] = V2ipDecoderReason::NO_PACKETS.to_wire();
    p[132..136].copy_from_slice(&[0; 4]);
    p[136..138].copy_from_slice(&V2ipDecoderFormat::RGB.to_wire().to_le_bytes());
    h.feed(op::V2IP_STATS, &p);

    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("a sink with no stream reports, and this dropped the reading");
    assert_eq!(d.reason, V2ipDecoderReason::NO_PACKETS);
    assert_eq!(d.format, V2ipDecoderFormat::RGB);
    assert!(
        !d.has_geometry(),
        "nothing was recovered, and only the geometry says so"
    );

    // The other direction: a working stream carrying that same format. Both
    // halves pin the format to RGB rather than to each other, so the pair keeps
    // testing what it says it does even if one half is edited later. The reason
    // moves with the geometry because the wire ties them - an idle sink reports
    // no geometry - and the format is what stays put across both.
    let mut p = stats_with_decoder(1);
    p[136..138].copy_from_slice(&V2ipDecoderFormat::RGB.to_wire().to_le_bytes());
    h.feed(op::V2IP_STATS, &p);
    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no reading");
    assert_eq!(d.format, V2ipDecoderFormat::RGB);
    assert!(
        d.has_geometry(),
        "a working RGB stream read as no signal, which is what format 0 invites"
    );
}

#[test]
fn an_unnamed_format_is_not_an_unknown_colour_space() {
    let mut h = command_device(85);
    let mut p = stats_with_decoder(1);
    p[136..138].copy_from_slice(&255u16.to_le_bytes());
    p[129] = 200; // a cause no build of this library names
    h.feed(op::V2IP_STATS, &p);

    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no reading");
    assert_eq!(d.format, V2ipDecoderFormat::UNNAMED);
    assert_eq!(d.format.to_wire(), 255);
    assert_ne!(
        d.format.to_wire(),
        0xF,
        "the decoder's unnamed format is not a signal report's unknown colour space"
    );
    assert_eq!(d.reason, V2ipDecoderReason::from_wire(200));
    assert_eq!(d.reason.to_string(), "reason 200");

    // A format wider than a byte, which every value named here is not. Firmware
    // adds formats, and the field is two bytes whether or not one has used them.
    let mut p = stats_with_decoder(1);
    p[136..138].copy_from_slice(&0x0102u16.to_le_bytes());
    h.feed(op::V2IP_STATS, &p);
    assert_eq!(
        h.device()
            .v2ip_stats
            .expect("no stats")
            .decoder
            .reading()
            .expect("no reading")
            .format,
        V2ipDecoderFormat::from_wire(0x0102)
    );
}

#[test]
fn the_flags_word_names_every_cause_but_never_the_first() {
    let mut h = command_device(86);
    let mut p = stats_with_decoder(1);
    p[140..144].copy_from_slice(
        &((1u32 << V2ipDecoderReason::PTP_UNLOCKED.to_wire())
            | (1u32 << V2ipDecoderReason::DECODER_BLOCKED.to_wire()))
        .to_le_bytes(),
    );
    h.feed(op::V2IP_STATS, &p);

    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no reading");
    assert!(d.has_cause(V2ipDecoderReason::PTP_UNLOCKED));
    assert!(d.has_cause(V2ipDecoderReason::DECODER_BLOCKED));
    assert!(!d.has_cause(V2ipDecoderReason::NO_PACKETS));
    assert!(
        !d.has_cause(V2ipDecoderReason::OK),
        "bit 0 is unused, so ok is never among the causes"
    );
    assert!(
        !d.has_cause(V2ipDecoderReason::from_wire(200)),
        "a cause past the word's width is not in it"
    );
}

#[test]
fn an_idle_sink_reports_whatever_geometry_it_still_detects() {
    // Geometry is read before any cause is decided, so it answers what the
    // decoder currently detects and never whether the sink is on. A parser
    // that zeroed geometry under idle - or that inferred idle from a zero one
    // - would be reading a rank order into a field that has none, and both
    // directions are wrong. A doc comment saying so has no failing state,
    // which is why this is a test: the claim it defends was itself a
    // correction, and nothing else in the suite contradicts a parser that
    // reintroduces it.
    let mut h = command_device(91);
    let mut p = stats_with_decoder(1);
    p[129] = V2ipDecoderReason::IDLE.to_wire();
    p[140..144].copy_from_slice(&(1u32 << V2ipDecoderReason::IDLE.to_wire()).to_le_bytes());
    h.feed(op::V2IP_STATS, &p);

    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no decoder reading");
    assert_eq!(d.reason, V2ipDecoderReason::IDLE);
    assert_eq!(
        (d.width, d.height),
        (3840, 2160),
        "a switched-off sink had the geometry it still detects taken away"
    );
    assert!(
        d.has_geometry(),
        "idle was read as an answer about signal rather than about the sink"
    );

    // And the other direction: no geometry does not make a sink idle.
    let mut dark = stats_with_decoder(1);
    dark[129] = V2ipDecoderReason::NO_PACKETS.to_wire();
    dark[132..136].copy_from_slice(&[0, 0, 0, 0]);
    h.feed(op::V2IP_STATS, &dark);
    let d = h
        .device()
        .v2ip_stats
        .expect("no stats")
        .decoder
        .reading()
        .expect("no decoder reading");
    assert!(!d.has_geometry());
    assert_eq!(
        d.reason,
        V2ipDecoderReason::NO_PACKETS,
        "a dark decoder was reported as a switched-off sink"
    );
}

#[test]
fn a_video_wall_command_is_read_at_any_stamp() {
    // Deliberately no version floor. The module that owns this opcode never
    // reads the stamp - its gates are the target uid and the length - and its
    // answer to a MatrixOS too old to carry the opcode is to fail registration
    // at load, not to check a version per frame. A floor here would rest on
    // nothing that module could corroborate, and it fails in the direction that
    // costs: too low is free, too high drops every frame from a sender nobody
    // is testing against.
    let mut h = command_device(92);
    let mut p = poisoned(32);
    p[0..16].copy_from_slice(uid_n(92).as_bytes());

    for stamp in [0x00, 0x27, 0x28] {
        h.events.clear();
        h.feed_proto(op::V2IP_VIDEO_WALL, stamp, &p);
        assert!(
            h.saw(|e| matches!(e, Event::VideoWallCommand { .. })),
            "a wall command stamped {stamp:#04x} was dropped"
        );
    }
}

/// The decoder block is found by length, at whatever stamp a sender uses.
///
/// It was appended behind the counters, so every offset ahead of it is where it
/// has always been and a sender that predates it stops at the counters. Gating
/// it on a version drops the block from every sender the moment that version is
/// not the one being stamped - which is exactly what happened here: this client
/// floored on a row that was later reverted, and no sender will carry it again.
#[test]
fn a_decoder_block_is_found_by_length_at_any_stamp() {
    for stamp in [0x01, 0x13, 0x28, PROTOCOL_VERSION] {
        let mut h = command_device(90);
        h.feed_proto(op::V2IP_STATS, stamp, &stats_with_decoder(1));

        let stats = h.device().v2ip_stats.expect("the report was lost");
        assert!(
            stats.decoder.reading().is_some(),
            "the block was dropped at stamp {stamp:#06x}"
        );
    }
}

/// A frame stamped above the version this client knows is dropped, as a unit
/// drops it: a raised stamp marks a layout an older reader would misread.
#[test]
fn a_frame_stamped_above_this_clients_own_version_is_dropped() {
    let mut h = command_device(87);
    let p = stats_with_decoder(1);
    h.feed_proto(op::V2IP_STATS, PROTOCOL_VERSION + 1, &p);
    assert!(h.device().v2ip_stats.is_none());
    h.feed_proto(op::V2IP_STATS, 2, &p);
    assert!(
        h.device().v2ip_stats.is_none(),
        "the broken stamp 2 was read"
    );
    h.feed_proto(op::V2IP_STATS, PROTOCOL_VERSION, &p);
    assert!(h.device().v2ip_stats.is_some());
}

/// The value this fixture writes at payload offset `off`.
///
/// Distinct per offset, so a field read four bytes out returns a wrong number
/// rather than a neighbour holding the same one. Above `0xFFFF`, so a four-byte
/// read narrowed to two returns a wrong number as well. Those are separate
/// failure modes over one fixture, and small distinct values pin only the
/// first: every counter here fits four bytes, so a narrowed read of a small one
/// returns the same answer.
fn at(off: u32) -> u32 {
    0x0037_0000 + off
}

#[test]
fn every_counter_is_read_at_its_own_offset() {
    let mut h = command_device(88);

    // All four counter blocks at once. Asserting a field against the same
    // field of another block cannot catch a shift - two reads off one wrong
    // offset agree with each other - so every counter is checked against the
    // absolute value its own offset carries.
    let mut p = poisoned(152);
    for off in (0..128).step_by(4) {
        assert!(
            at(off as u32) > u32::from(u16::MAX),
            "a counter that fits in two bytes cannot catch a narrowed read"
        );
        p[off..off + 4].copy_from_slice(&at(off as u32).to_le_bytes());
    }
    p[80] = V2ipDecoderState::HEALTHY.to_wire();
    p[124] = V2ipDecoderState::BAD.to_wire();
    p[128] = 0; // the decoder block is not what this test is about
    h.feed(op::V2IP_STATS, &p);
    let s = h.device().v2ip_stats.expect("no stats");

    assert_eq!(
        (
            s.tx.video,
            s.tx.audio,
            s.tx.anc,
            s.tx.stream_down,
            s.tx.overflow
        ),
        (at(0), at(4), at(8), at(12), at(16))
    );
    assert_eq!(
        (
            s.tx_per_minute.video,
            s.tx_per_minute.audio,
            s.tx_per_minute.anc,
            s.tx_per_minute.stream_down,
            s.tx_per_minute.overflow
        ),
        (at(20), at(24), at(28), at(32), at(36))
    );
    for (block, base, state) in [
        (s.rx, 40, V2ipDecoderState::HEALTHY),
        (s.rx_per_minute, 84, V2ipDecoderState::BAD),
    ] {
        assert_eq!(
            (
                block.video_total,
                block.video_dropped,
                block.video_seq_errors,
                block.wdt_timeout,
                block.audio_total
            ),
            (
                at(base),
                at(base + 4),
                at(base + 8),
                at(base + 12),
                at(base + 16)
            ),
            "receive block at {base}"
        );
        assert_eq!(
            (
                block.audio_dropped,
                block.audio_seq_errors,
                block.anc_total,
                block.anc_dropped,
                block.anc_seq_errors
            ),
            (
                at(base + 20),
                at(base + 24),
                at(base + 28),
                at(base + 32),
                at(base + 36)
            ),
            "receive block at {base}"
        );
        assert_eq!(block.decoder_state, state, "receive block at {base}");
    }
}

#[test]
fn half_a_geometry_is_not_a_geometry() {
    let mut h = command_device(89);

    // One dimension zero is the only shape that separates "both were
    // recovered" from "either was", and no reading a sink sends has it: a
    // decoder that recovered a width recovered a height. It is here because
    // the two readings differ nowhere else.
    for (width, height) in [(0u16, 2160u16), (3840, 0)] {
        let mut p = stats_with_decoder(1);
        p[132..134].copy_from_slice(&width.to_le_bytes());
        p[134..136].copy_from_slice(&height.to_le_bytes());
        h.feed(op::V2IP_STATS, &p);
        let d = h
            .device()
            .v2ip_stats
            .expect("no stats")
            .decoder
            .reading()
            .expect("no reading");
        assert!(
            !d.has_geometry(),
            "{width}x{height} is half a geometry and was read as a whole one"
        );
    }
}

#[test]
fn the_primary_cause_is_not_derivable_from_the_flags_word() {
    let mut h = command_device(90);

    // `reason` cannot be computed from `flags`: it is the sender's fixed
    // priority order, which the numbering does not express. In the first
    // reading bit 1 is set and bit 7 is the reason; in the second bit 1 is the
    // reason while bit 3 is also set. So it is neither the lowest set bit nor
    // the highest, and a caller asking "is this cause present" has to read the
    // word rather than compare the byte.
    //
    // The first two are a teardown reported from a device - the switch, then
    // the silence after it - relayed here rather than captured, so they are
    // evidence of what a sink sends and not a frame this crate has seen. The
    // third is composed from the priority order rather than observed at all.
    let readings = [
        (
            V2ipDecoderReason::SWITCH_PENDING,
            0b1000_1010u32,
            [
                V2ipDecoderReason::NO_PACKETS,
                V2ipDecoderReason::NO_FORMAT,
                V2ipDecoderReason::SWITCH_PENDING,
            ],
        ),
        (
            V2ipDecoderReason::NO_PACKETS,
            0b0000_1010u32,
            [
                V2ipDecoderReason::NO_PACKETS,
                V2ipDecoderReason::NO_FORMAT,
                V2ipDecoderReason::NO_PACKETS,
            ],
        ),
        // The sharper case, and a standing one rather than a moment: the
        // transmitter bridge sits below every input-side cause, so a pipeline
        // rebuilding in a loop always names an input cause and carries bit 9
        // here alone. A caller reading the byte never sees the loop at all.
        (
            V2ipDecoderReason::NO_PACKETS,
            0b0010_0000_0010u32,
            [
                V2ipDecoderReason::NO_PACKETS,
                V2ipDecoderReason::TX_BRIDGE_UNLOCKED,
                V2ipDecoderReason::TX_BRIDGE_UNLOCKED,
            ],
        ),
    ];

    // The set has to contradict both derivations, or a parser implementing one
    // of them passes on the readings that happen not to catch it. Losing the
    // first reading leaves the other two agreeing with a lowest-set-bit answer,
    // so this guards the fixtures rather than the parser: it fires when the set
    // degrades, not only when the decode does.
    let bit_of = |r: V2ipDecoderReason| u32::from(r.to_wire());
    assert!(
        readings
            .iter()
            .any(|(r, flags, _)| bit_of(*r) != flags.trailing_zeros()),
        "no reading here contradicts reading the primary cause as the lowest set bit"
    );
    assert!(
        readings
            .iter()
            .any(|(r, flags, _)| bit_of(*r) != u32::BITS - 1 - flags.leading_zeros()),
        "no reading here contradicts reading the primary cause as the highest set bit"
    );

    for (reason, flags, present) in readings {
        let mut p = stats_with_decoder(1);
        p[129] = reason.to_wire();
        p[140..144].copy_from_slice(&flags.to_le_bytes());
        h.feed(op::V2IP_STATS, &p);
        let d = h
            .device()
            .v2ip_stats
            .expect("no stats")
            .decoder
            .reading()
            .expect("no reading");
        assert_eq!(d.reason, reason);
        for cause in present {
            assert!(
                d.has_cause(cause),
                "{cause} is set in {flags:#b} and unread"
            );
        }
        assert!(
            !d.has_cause(V2ipDecoderReason::DECODER_BLOCKED),
            "a cause absent from {flags:#b} was reported as applying"
        );
        assert!(
            !d.has_cause(V2ipDecoderReason::OK),
            "bit 0 is cleared by the sender, so ok is never a cause"
        );
    }
}

// ---- OneIP stream configuration ----

#[test]
fn a_manual_source_switch_and_a_config_sink_block_decode_alike() {
    let mut h = command_device(95);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            1,
            0,
            "Output 1",
            "TV",
            BayStatus::NONE,
            BayFeatures::V2IP_SINK_LOCAL,
        ),
    );

    // A manual switch: the uid, then video, audio and ancillary at 16, 24 and
    // 32, with an optional audio format at 40.
    let mut p = vec![0u8; 48];
    p[0..16].copy_from_slice(h.sender.as_bytes());
    stream_addr(&mut p, 16, "239.1.1.1", V2IP_PORT_VIDEO);
    stream_addr(&mut p, 24, "239.1.1.2", V2IP_PORT_AUDIO);
    stream_addr(&mut p, 32, "239.1.1.3", V2IP_PORT_ANC);
    p[40..44].copy_from_slice(&96000u32.to_le_bytes());
    p[44] = 6;
    let controller = h.controller();
    h.feed(op::V2IP_MANUAL_SRC_SWITCH, &p);
    assert!(h.device().v2ip_sink.is_none(), "taken from a unit");
    h.feed_as(controller, op::V2IP_MANUAL_SRC_SWITCH, &p[..39]);
    assert!(
        h.device().v2ip_sink.is_none(),
        "taken short of its anc port"
    );
    h.feed_as(controller, op::V2IP_MANUAL_SRC_SWITCH, &p);

    let sink = h.device().v2ip_sink.expect("no sink");
    assert_eq!(sink.addresses.video.ip, Ipv4Addr::new(239, 1, 1, 1));
    assert_eq!(sink.addresses.video.port, V2IP_PORT_VIDEO);
    assert_eq!(sink.addresses.audio.ip, Ipv4Addr::new(239, 1, 1, 2));
    assert_eq!(sink.addresses.anc.ip, Ipv4Addr::new(239, 1, 1, 3));
    let fmt = sink.audio_fmt.expect("no audio format");
    assert_eq!((fmt.sample_rate, fmt.channels), (96000, 6));

    // The same block appended to a device config, at 88 with its format at 112.
    let mut c = vec![0u8; 120];
    c[..88].copy_from_slice(&Cfg::addresses(h.sender, "239.2.2.2").bytes());
    stream_addr(&mut c, 88, "239.3.3.1", V2IP_PORT_VIDEO);
    stream_addr(&mut c, 96, "239.3.3.2", V2IP_PORT_AUDIO);
    stream_addr(&mut c, 104, "239.3.3.3", V2IP_PORT_ANC);
    c[112..116].copy_from_slice(&44100u32.to_le_bytes());
    c[116] = 2;
    // A 120-byte configuration is the layout from before the codec word, so it
    // only ever arrives from a sender stamping below the version that added it.
    h.feed_proto(op::V2IP_DEVICE_CFG, DEVICE_CFG_CAPTURE_PROTOCOL, &c);

    let sink = h.device().v2ip_sink.expect("no sink");
    assert_eq!(sink.addresses.video.ip, Ipv4Addr::new(239, 3, 3, 1));
    assert_eq!(sink.addresses.anc.ip, Ipv4Addr::new(239, 3, 3, 3));
    let fmt = sink.audio_fmt.expect("no audio format");
    assert_eq!((fmt.sample_rate, fmt.channels), (44100, 2));
}

/// Firmware without `CONFIG_INITIALISED`, which is every released build,
/// builds this frame from an uninitialised stack local and ORs its scaling
/// flags onto whatever was there, so none of its scaling is read, as a unit
/// reads none of it.
#[test]
fn scaling_from_a_sender_without_config_initialised_is_not_read() {
    let mut h = command_device(96);
    let sender = h.sender;

    let mut base = Cfg::addresses(sender, "239.1.2.3");
    base.mode = 16;
    base.refresh = 60;
    base.flags = SCALING_FLAG_MODE_VALID | SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING;
    h.feed(op::V2IP_DEVICE_CFG, &base.bytes());
    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(scaling.flags, 0);
    assert_eq!(scaling.configured_mode(), None);
    assert_eq!(scaling.auto_scaling(), None);
}

/// A real `V2IP_DEVICE_CFG`, captured off a live mesh.
///
/// The expected values below come from the sending unit's own configuration
/// and from firmware behaviour, not from what this decoder produces.
#[rustfmt::skip]
const DEVICE_CFG_CAPTURE: [u8; 120] = [
    0x27, 0x40, 0x01, 0x04, 0x85, 0xac, 0xb7, 0xaa, 0x3e, 0x7d, 0x2c, 0x67, 0xc6, 0x07, 0x00, 0xf5,
    0xea, 0xda, 0x44, 0xf4, 0x64, 0xc3, 0x00, 0x00, // source.video 234.218.68.244:50020
    0xea, 0xda, 0x44, 0xf5, 0x66, 0xc3, 0x00, 0x00, // source.audio 234.218.68.245:50022
    0xea, 0xda, 0x44, 0xf4, 0x65, 0xc3, 0x00, 0x00, // source.anc   234.218.68.244:50021
    0x5a, 0x90, 0x90, 0x90, 0x00, 0x00, 0x00, 0x00, // tx_rate 90, dscp SET|16 on all three
    0xea, 0xda, 0x44, 0xf6, 0x67, 0xc3, 0x00, 0x00, // audio_return 234.218.68.246:50023
    0x13, 0x20, 0x32, 0x00, 0xdf, 0x1b, 0x00, 0x10, // scaling: svd 19, 8bpp, 50Hz, flags 0xdf
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,             // tiling, uid zero: not carried
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0xea, 0xda, 0x44, 0xf4, 0x64, 0xc3, 0x00, 0x00, // sink.video
    0xea, 0xda, 0x44, 0xf5, 0x66, 0xc3, 0x00, 0x00, // sink.audio
    0xea, 0xda, 0x44, 0xf4, 0x65, 0xc3, 0x00, 0x00, // sink.anc
    0, 0, 0, 0, 0, 0, 0, 0,                         // sink_audio_fmt
];

/// The protocol the captured frame was stamped with.
///
/// Part of the capture, not a choice: the layout a frame carries is selected by
/// its stamp, so feeding these bytes under any other one describes a frame no
/// device has ever sent. A configuration this length is the form from before
/// the codec word, and every sender of it stamps below that word's version.
const DEVICE_CFG_CAPTURE_PROTOCOL: u16 = 0x12;

/// The unit the capture came from, as its own payload names it.
///
/// A configuration frame carries its subject in the first sixteen bytes, and a
/// device describing itself puts its own uid there. So the capture has to
/// arrive from this uid to be the report it is: fed from any other sender it is
/// a management write for a third device, which is a different frame with
/// different rules.
const DEVICE_CFG_CAPTURE_UID: DeviceUid = DeviceUid::from_array([
    0x27, 0x40, 0x01, 0x04, 0x85, 0xac, 0xb7, 0xaa, 0x3e, 0x7d, 0x2c, 0x67, 0xc6, 0x07, 0x00, 0xf5,
]);

/// A harness whose peer is the unit the capture was taken from.
fn capture_device() -> Harness {
    let mut h = Harness::new(0);
    h.sender = DEVICE_CFG_CAPTURE_UID;
    h.hello(0x28, "ONEIP", "CM0001", DeviceFeature::VIDEO_ROUTING);
    h
}

#[test]
fn a_captured_device_config_decodes_field_for_field() {
    let mut h = capture_device();
    h.feed_proto(
        op::V2IP_DEVICE_CFG,
        DEVICE_CFG_CAPTURE_PROTOCOL,
        &DEVICE_CFG_CAPTURE,
    );

    let details = h.device().v2ip_details.expect("no details");
    // v2ip_stream_source is 8 bytes: the port is a uint_fast16_t, four bytes on
    // ARM, so the two bytes after it belong to the port's field rather than to
    // the next one.
    assert_eq!(details.video.ip, Ipv4Addr::new(234, 218, 68, 244));
    assert_eq!(details.video.port, 50020);
    assert_eq!(details.audio.port, 50022);
    assert_eq!(details.anc.port, 50021);
    assert_eq!(details.arc.ip, Ipv4Addr::new(234, 218, 68, 246));
    assert_eq!(details.arc.port, 50023);
    assert_eq!(details.tx_rate, Some(90));

    // 0x90 is V2IP_DSCP_SET | 16, and 16 is CS2, the boot default.
    assert!(details.dscp.is_complete());
    assert_eq!(details.dscp.video, Some(V2IP_DSCP_DEFAULT));
    assert_eq!(details.dscp.audio, Some(V2IP_DSCP_DEFAULT));
    assert_eq!(details.dscp.anc, Some(V2IP_DSCP_DEFAULT));

    // Flags 0xdf carry junk in bits 2, 3, 4 and 6: this unit does not
    // announce that it initialises the configuration it broadcasts, so none
    // of its scaling is read.
    assert_eq!(details.scaling.flags, 0, "scaling read from a 0xdf frame");

    // The tiling block is zeroed, so its uid is zero: not carried, not a clear.
    assert_eq!(h.device().tiling, None);

    let sink = h.device().v2ip_sink.expect("no sink block");
    assert_eq!(sink.addresses.video.port, 50020);
    assert_eq!(sink.addresses.anc.port, 50021);
}

/// A sender that stops at the sink block reports no processor features.
///
/// The captured frame is exactly that sender, so this is a released shape
/// rather than a truncation invented for the test.
#[test]
fn a_frame_ending_at_the_sink_block_reports_no_processor_features() {
    let mut h = capture_device();
    h.feed_proto(
        op::V2IP_DEVICE_CFG,
        DEVICE_CFG_CAPTURE_PROTOCOL,
        &DEVICE_CFG_CAPTURE,
    );

    assert!(
        h.device().v2ip_sink.is_some(),
        "the sink block itself was lost"
    );
    assert_eq!(
        h.device().v2ip_features,
        None,
        "a frame with no processor word reported one"
    );
}

/// A real shipping `V2IP_DEVICE_CFG`, captured off a live mesh with the
/// processor word behind the sink block.
///
/// A different unit from `DEVICE_CFG_CAPTURE`, and the pair is what pins the
/// move: bytes 88..120 are the sink block both of them carry at 88, and the
/// feature mask is at 120 behind it rather than in front.
#[rustfmt::skip]
const DEVICE_CFG_CODEC_CAPTURE: [u8; 128] = [
    0x1A, 0x30, 0x01, 0x10, 0xE1, 0xDC, 0x01, 0xAA, 0x78, 0x7D, 0x10, 0x63, 0xC2, 0x07, 0x00, 0xF5,
    0xEA, 0x41, 0x6C, 0xC6, 0x64, 0xC3, 0x00, 0x00, // source.video 234.65.108.198:50020
    0xEA, 0x41, 0x6C, 0xC7, 0x66, 0xC3, 0x00, 0x00, // source.audio 234.65.108.199:50022
    0xEA, 0x41, 0x6C, 0xC6, 0x65, 0xC3, 0x00, 0x00, // source.anc   234.65.108.198:50021
    0x5A, 0x90, 0x90, 0x90, 0x00, 0x00, 0x00, 0x00, // tx_rate 90, dscp SET|16 on all three
    0xEA, 0x41, 0x6C, 0xC8, 0x67, 0xC3, 0x00, 0x00, // audio_return 234.65.108.200:50023
    0x00, 0xA0, 0x00, 0x00, 0xF2, 0x00, 0x00, 0x00, // scaling: mode 0xa000, refresh 0, flags 0xf2
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // tiling, uid zero: not carried
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xEA, 0x41, 0x6C, 0xC6, 0x64, 0xC3, 0x00, 0x00, // sink.video
    0xEA, 0x41, 0x6C, 0xC7, 0x66, 0xC3, 0x00, 0x00, // sink.audio
    0xEA, 0x41, 0x6C, 0xC6, 0x65, 0xC3, 0x00, 0x00, // sink.anc
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // sink_audio_fmt: no channels
    0x3F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // codec: all six feature bits
];

/// The stamp that capture carries. Nothing on this opcode is selected by it -
/// every block is found by length - but a fixture fed under a stamp its sender
/// does not use describes a frame no device sends.
const DEVICE_CFG_CODEC_PROTOCOL: u16 = 0x12;

/// The unit the longer capture came from, as its own payload names it.
const DEVICE_CFG_CODEC_UID: DeviceUid = DeviceUid::from_array([
    0x1A, 0x30, 0x01, 0x10, 0xE1, 0xDC, 0x01, 0xAA, 0x78, 0x7D, 0x10, 0x63, 0xC2, 0x07, 0x00, 0xF5,
]);

/// A harness whose peer is the unit the longer capture was taken from.
fn codec_capture_device() -> Harness {
    let mut h = Harness::new(0);
    h.sender = DEVICE_CFG_CODEC_UID;
    h.hello(0x27, "ONEIP", "CM0002", DeviceFeature::VIDEO_ROUTING);
    h
}

/// The processor word sits behind the sink block, and the sink block is where
/// it has always been.
///
/// Read the word at the sink block's offset and it comes out as that block's
/// video address instead - a large invented capability set rather than nothing.
#[test]
fn a_captured_processor_word_is_read_behind_the_sink_block() {
    let mut h = codec_capture_device();
    h.feed_proto(
        op::V2IP_DEVICE_CFG,
        DEVICE_CFG_CODEC_PROTOCOL,
        &DEVICE_CFG_CODEC_CAPTURE,
    );

    let features = h.device().v2ip_features.expect("no processor features");
    assert_eq!(features.bits(), 0x3F);
    assert!(features.has(V2ipFpgaFeature::RTOS));

    let sink = h.device().v2ip_sink.expect("no sink block");
    assert_eq!(sink.addresses.video.ip, Ipv4Addr::new(234, 65, 108, 198));
    assert_eq!(sink.addresses.video.port, 50020);
    assert_eq!(sink.addresses.audio.port, 50022);
    assert_eq!(sink.addresses.anc.port, 50021);
    assert_eq!(sink.audio_fmt, None, "a zero format block reports no audio");

    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(details.tx_rate, Some(90));
    assert_eq!(details.arc.ip, Ipv4Addr::new(234, 65, 108, 200));
    assert_eq!(details.dscp.video, Some(V2IP_DSCP_DEFAULT));
    // The unit does not announce that it initialises the frame, so its
    // scaling flags 0xf2 are not read.
    assert_eq!(details.scaling.flags, 0);
    assert_eq!(h.device().tiling, None, "a zero uid is not a window");
}

/// A full-length frame from a current sender can still carry no mask.
///
/// Observed on a unit that had just rebooted: every gate satisfied - 128 bytes,
/// current stamp, subject equal to sender - and the processor had simply not
/// answered its feature query yet, so the device had nothing to report. The
/// same unit reported a real mask a minute later. Length is therefore not a
/// promise that a mask is there, which is why zero reads as unknown and not as
/// a device that supports nothing.
#[test]
fn a_zero_mask_in_a_full_length_capture_is_still_unknown() {
    let mut just_booted = DEVICE_CFG_CODEC_CAPTURE;
    just_booted[120..128].fill(0);

    let mut h = codec_capture_device();
    h.feed_proto(op::V2IP_DEVICE_CFG, DEVICE_CFG_CODEC_PROTOCOL, &just_booted);

    assert_eq!(
        h.device().v2ip_features,
        None,
        "an unanswered processor was reported as supporting nothing"
    );
    // Everything else in the frame is the capture, and still lands.
    let sink = h.device().v2ip_sink.expect("no sink block");
    assert_eq!(sink.addresses.video.port, 50020);

    // And the mask lands once the processor answers.
    h.feed_proto(
        op::V2IP_DEVICE_CFG,
        DEVICE_CFG_CODEC_PROTOCOL,
        &DEVICE_CFG_CODEC_CAPTURE,
    );
    assert_eq!(
        h.device()
            .v2ip_features
            .expect("the answered mask was dropped")
            .bits(),
        0x3F
    );
}

/// A device that initialises its configuration reports the second options
/// group; one that does not has it discarded as the noise it is.
///
/// The bits sit where older firmware leaves uninitialised stack, and the
/// validity bit is what claims the device has these options at all - so junk
/// there would invent settings rather than misreport real ones.
#[test]
fn the_second_scaling_options_group_is_read_only_from_a_sender_that_means_it() {
    let mut h = Harness::new(106);
    h.hello(
        0x28,
        "ONEIP",
        "CM0003",
        DeviceFeature::VIDEO_ROUTING | DeviceFeature::CONFIG_INITIALISED,
    );
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    // What a factory unit broadcasts: auto scaling on, both options on, and no
    // mode configured.
    cfg.flags = SCALING_FLAG_OPTIONS_VALID
        | SCALING_FLAG_OPTIONS2_VALID
        | SCALING_FLAG_MATCH_SOURCE
        | SCALING_FLAG_SKIP_420
        | SCALING_FLAG_AUTO_SCALING;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());

    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(scaling.match_source(), Some(true));
    assert_eq!(scaling.skip_420(), Some(true));
    assert_eq!(scaling.auto_scaling(), Some(true));
    assert_eq!(scaling.configured_mode(), None, "no mode is configured");

    // The same byte from a sender that does not initialise its configuration.
    let mut h = command_device(107);
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.flags = SCALING_FLAG_OPTIONS2_VALID | SCALING_FLAG_MATCH_SOURCE;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());

    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(
        scaling.match_source(),
        None,
        "uninitialised stack was reported as a setting"
    );
    assert_eq!(scaling.skip_420(), None);
}

/// Knowing a device has these options is not taken back by a write that does
/// not mention them.
///
/// One validity bit covers both, and a controller writing any other field
/// sends it clear. Reading the capability off the latest frame would report a
/// device as lacking options it had already announced.
#[test]
fn a_later_write_does_not_unsay_the_second_options_group() {
    let mut h = Harness::new(108);
    h.hello(
        0x28,
        "ONEIP",
        "CM0004",
        DeviceFeature::VIDEO_ROUTING | DeviceFeature::CONFIG_INITIALISED,
    );
    let sender = h.sender;
    let mut cfg = Cfg::addresses(sender, "239.1.2.3");
    cfg.flags = SCALING_FLAG_OPTIONS2_VALID | SCALING_FLAG_MATCH_SOURCE;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());
    assert_eq!(
        h.device().v2ip_details.unwrap().scaling.match_source(),
        Some(true)
    );

    // An options-only write, carrying the first group's bit and not the second.
    let mut options = Cfg::addresses(sender, "239.1.2.3");
    options.flags = SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING;
    h.feed(op::V2IP_DEVICE_CFG, &options.bytes());

    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(
        scaling.match_source(),
        Some(true),
        "a write about another field unsaid what the device had reported"
    );
    assert_eq!(
        scaling.auto_scaling(),
        Some(true),
        "the write itself landed"
    );

    // And a frame that does carry the bit replaces both options together.
    let mut off = Cfg::addresses(sender, "239.1.2.3");
    off.flags = SCALING_FLAG_OPTIONS2_VALID | SCALING_FLAG_SKIP_420;
    h.feed(op::V2IP_DEVICE_CFG, &off.bytes());
    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(scaling.match_source(), Some(false));
    assert_eq!(scaling.skip_420(), Some(true));
}

/// A device stamps the word only when describing itself, so a write aimed at
/// one device says nothing about its processor.
///
/// Caching the zero a controller sends would report the subject as supporting
/// nothing, on the strength of a frame that never asked it.
#[test]
fn a_write_from_a_controller_leaves_processor_features_alone() {
    let mut h = command_device(104);
    let subject = h.sender;
    let mut own = Cfg::addresses(subject, "239.1.2.3");
    own.codec = 0x3F;
    h.feed(op::V2IP_DEVICE_CFG, &own.bytes_with_options());
    assert!(h.device().v2ip_features.is_some(), "nothing was cached");

    // A controller with management standing writes the same device's config.
    // Firmware leaves the word zero on a write aimed at someone else, so the
    // mask here is one no MatrixOS controller sends - and that is the point:
    // what makes the subject's features its own is who the frame is from, not
    // that every other sender happens to write a zero. A client on this
    // protocol that filled the field in would otherwise redefine a device's
    // capabilities from across the network.
    let controller = uid_n(77);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x28, "Ctrl", "CTRL0002", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut cfg = Cfg::addresses(subject, "239.9.9.9");
    cfg.codec = V2ipFpgaFeature::RTOS.bits();
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes_with_options());

    let features = h
        .state
        .device(subject)
        .expect("the subject is not registered")
        .v2ip_features
        .expect("a controller's write cleared the cached features");
    assert_eq!(
        features.bits(),
        0x3F,
        "a third party's frame rewrote the subject's processor features"
    );
    assert_eq!(
        h.state.device(controller).and_then(|d| d.v2ip_features),
        None,
        "the features landed on the sender instead"
    );
}

/// A controller writing a device's configuration has nothing to say about its
/// sink, and sends that block zeroed.
///
/// Caching those zeros would clear every reader's record of the sink's route on
/// each unrelated write, such as turning its automatic scaling off.
#[test]
fn a_write_from_a_controller_leaves_the_sink_route_alone() {
    let mut h = command_device(109);
    let subject = h.sender;
    let mut own = Cfg::addresses(subject, "239.1.2.3").bytes_with_options();
    own[88..92].copy_from_slice(&[239, 7, 8, 9]);
    own[92..96].copy_from_slice(&50020u32.to_le_bytes());
    h.feed(op::V2IP_DEVICE_CFG, &own);
    let reported = h.device().v2ip_sink.expect("no sink block");
    assert_eq!(reported.addresses.video.ip, Ipv4Addr::new(239, 7, 8, 9));

    let controller = uid_n(78);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(
            0x2F,
            "Ctrl",
            "CTRL0003",
            "4.8.0",
            DeviceFeature::MANAGER | DeviceFeature::CONFIG_INITIALISED,
        ),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = SCALING_FLAG_OPTIONS_VALID;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &write.bytes_with_options());

    let subject_record = h.state.device(subject).expect("subject vanished");
    assert!(
        subject_record
            .v2ip_details
            .is_some_and(|d| d.scaling.auto_scaling() == Some(false)),
        "the write itself did not land"
    );
    assert_eq!(
        subject_record.v2ip_sink,
        Some(reported),
        "a controller's zeroed sink block replaced the device's own report"
    );
}

/// Every device setting a unit has, as it reports them.
const ALL_SETTINGS: u32 = 0x7FF;

/// The device settings sit behind the processor word, each field at its own
/// offset.
///
/// Every field carries a distinct value, so one read at a neighbour's offset
/// shows, and the reserved bytes behind them are poisoned.
#[test]
fn device_settings_are_read_behind_the_processor_word() {
    let mut h = command_device(110);
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.codec = 0x3F;
    let on = V2ipDeviceSetting::SINK_CHECK_POWER
        | V2ipDeviceSetting::STATUS_LED
        | V2ipDeviceSetting::CEC_COMBO_INPUT;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_settings(ALL_SETTINGS, on.bits(), 0b101, 3, -1),
    );

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.valid.bits(), ALL_SETTINGS);
    assert_eq!(s.get(V2ipDeviceSetting::SINK_CHECK_POWER), Some(true));
    assert_eq!(s.get(V2ipDeviceSetting::SINK_OFF_NO_SIGNAL), Some(false));
    assert_eq!(s.get(V2ipDeviceSetting::STATUS_LED), Some(true));
    assert_eq!(s.get(V2ipDeviceSetting::NETWORK_LED), Some(false));
    assert_eq!(s.get(V2ipDeviceSetting::CEC_COMBO_INPUT), Some(true));
    assert_eq!(s.stored_ir_profiles(), Some(0b101));
    assert_eq!(s.ir_profile(), Some(3));
    assert_eq!(s.ir_profile_sink(), Some(-1), "the sign was lost");
    assert_eq!(
        h.device().v2ip_features.map(V2ipFpgaFeature::bits),
        Some(0x3F),
        "the block moved the processor word"
    );
}

/// The settings were appended, so a sender that predates them stops short of
/// them and one byte short of the block is not the block.
#[test]
fn device_settings_are_read_only_from_a_frame_long_enough_to_hold_them() {
    let mut h = command_device(111);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let whole = cfg.bytes_with_settings(ALL_SETTINGS, 0, 0, 0, 0);
    assert_eq!(whole.len(), 144);

    // A block that carries no setting says nothing, which is not a device
    // reporting that it has none.
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes_with_settings(0, 0, 0, 0, 0));
    assert_eq!(h.device().v2ip_settings, None);

    h.feed(op::V2IP_DEVICE_CFG, &whole[..143]);
    assert!(h.device().v2ip_details.is_some(), "the frame was dropped");
    assert_eq!(h.device().v2ip_settings, None);

    h.feed(op::V2IP_DEVICE_CFG, &whole);
    assert!(h.device().v2ip_settings.is_some());
}

/// A frame carrying some settings leaves the others as they were.
#[test]
fn a_frame_carrying_one_setting_keeps_the_rest() {
    let mut h = command_device(112);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let fan = V2ipDeviceSetting::FAN_QUIET;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_settings(ALL_SETTINGS, fan.bits(), 0b11, 2, 4),
    );
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_settings(V2ipDeviceSetting::STATUS_LED.bits(), 0, 0, 0, 0),
    );

    let s = h.device().v2ip_settings.expect("no settings");
    assert_eq!(s.get(V2ipDeviceSetting::STATUS_LED), Some(false));
    assert_eq!(
        s.get(fan),
        Some(true),
        "a setting the frame did not carry was changed"
    );
    assert_eq!(s.ir_profile(), Some(2));
    assert_eq!(s.ir_profile_sink(), Some(4));
    assert_eq!(s.stored_ir_profiles(), Some(0b11));
    assert_eq!(s.valid.bits(), ALL_SETTINGS);
}

/// The settings block of a 0x3C a unit sent about itself: every setting up
/// to the clock bit, the clock set, 15 idle minutes and no power save window.
const CAPTURED_SETTINGS: [u8; 48] = [
    0xFF, 0x3F, 0x00, 0x00, 0x1C, 0x20, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x0F, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// A captured settings block reads as the unit reported it. The zero
/// schedule leaves the schedule's offsets unpinned; the next test covers them.
#[test]
fn a_captured_settings_block_reads_as_the_unit_reported_it() {
    let mut h = command_device(114);
    let mut frame = Cfg::addresses(h.sender, "239.1.2.3").bytes_with_options();
    frame.extend_from_slice(&CAPTURED_SETTINGS);
    h.feed(op::V2IP_DEVICE_CFG, &frame);

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.valid.bits(), 0x3FFF);
    assert_eq!(s.get(V2ipDeviceSetting::CLOCK_SET), Some(true));
    assert_eq!(s.get(V2ipDeviceSetting::STATUS_LED), Some(true));
    assert_eq!(s.get(V2ipDeviceSetting::SINK_CHECK_POWER), Some(false));
    assert_eq!(s.stored_ir_profiles(), Some(7));
    assert_eq!(s.ir_profile(), Some(0));
    assert_eq!(s.ir_profile_sink(), Some(V2IP_IR_PROFILE_NOT_SET));
    assert_eq!(s.auto_power_save(), Some(15));
    let schedule = s.power_save_schedule().expect("the schedule was not read");
    assert_eq!((0..7).find_map(|d| schedule.window(d)), None);
}

/// Each day's start and end time sit at their own offset. Every time is
/// distinct, so one read from a neighbour's offset shows, and the reserved
/// bytes behind them are poisoned.
#[test]
fn the_power_save_schedule_is_read_day_by_day() {
    let mut h = command_device(115);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let schedule = V2ipPowerSaveSchedule {
        start: [1320, 1321, 1322, 1323, 1324, 60, 0],
        end: [420, 421, 422, 423, 424, 600, 0],
    };
    let valid = V2ipDeviceSetting::AUTO_POWER_SAVE | V2ipDeviceSetting::POWER_SAVE_SCHEDULE;
    let frame = cfg.bytes_with_power_save(valid.bits(), 0, 300, &schedule);
    assert_eq!(frame.len(), 176);
    h.feed(op::V2IP_DEVICE_CFG, &frame);

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.auto_power_save(), Some(300));
    assert_eq!(s.power_save_schedule(), Some(schedule));
    let read = s.power_save_schedule().expect("read above");
    assert_eq!(read.window(0), Some((1320, 420)), "past midnight");
    assert_eq!(read.window(6), None, "a day without a window");
    assert_eq!(read.window(7), None, "past Sunday");
}

/// A sender whose block ends at the idle minutes reports those, and a bit
/// claiming a schedule its frame is too short to hold is not a schedule.
#[test]
fn a_schedule_is_read_only_from_a_frame_long_enough_to_hold_it() {
    let mut h = command_device(116);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let valid = V2ipDeviceSetting::AUTO_POWER_SAVE | V2ipDeviceSetting::POWER_SAVE_SCHEDULE;
    let whole = cfg.bytes_with_power_save(
        valid.bits(),
        0,
        45,
        &V2ipPowerSaveSchedule {
            start: [60; 7],
            end: [120; 7],
        },
    );
    h.feed(op::V2IP_DEVICE_CFG, &whole[..171]);

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.auto_power_save(), Some(45));
    assert_eq!(s.power_save_schedule(), None);
}

/// A 0x3C carrying PTP settings: as [`Cfg::bytes_with_power_save`] with no
/// power save, then the mode, domain and priority1 at 172, 173 and 174. The
/// reserved byte behind them stays poisoned.
fn ptp_settings_frame(cfg: &Cfg, valid: V2ipDeviceSetting, ptp: [u8; 3]) -> Vec<u8> {
    let mut p = cfg.bytes_with_power_save(valid.bits(), 0, 0, &V2ipPowerSaveSchedule::default());
    p[172..175].copy_from_slice(&ptp);
    p
}

/// The PTP settings sit one byte each behind the schedule. Each value differs,
/// so one read from a neighbour's offset shows, and priority1 has its top bit
/// set, so a signed read shows too.
#[test]
fn the_ptp_settings_are_read_behind_the_schedule() {
    let mut h = command_device(118);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    h.feed(
        op::V2IP_DEVICE_CFG,
        &ptp_settings_frame(&cfg, V2ipDeviceSetting::PTP_SETTINGS, [2, 0x5A, 0x80]),
    );

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.ptp_mode(), Some(V2ipPtpMode::AUTO));
    assert_eq!(s.ptp_domain(), Some(0x5A));
    assert_eq!(s.ptp_priority1(), Some(0x80));
}

/// A bit claiming PTP settings its frame is too short to hold is not a
/// setting, and a sender that predates them reports none.
#[test]
fn ptp_settings_are_read_only_from_a_frame_long_enough_to_hold_them() {
    let mut h = command_device(119);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let valid = V2ipDeviceSetting::PTP_SETTINGS | V2ipDeviceSetting::AUTO_POWER_SAVE;
    let frame = ptp_settings_frame(&cfg, valid, [1, 3, 4]);
    h.feed(op::V2IP_DEVICE_CFG, &frame[..174]);

    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.auto_power_save(), Some(0), "the settings it holds");
    assert_eq!(s.ptp_mode(), None);
    assert_eq!(s.ptp_domain(), None);
    assert_eq!(s.ptp_priority1(), None);
}

/// A controller's PTP write is cached only within the ranges a device takes.
#[test]
fn a_controller_ptp_write_out_of_range_is_not_cached() {
    let mut h = command_device(120);
    let subject = h.sender;
    let cfg = Cfg::addresses(subject, "239.1.2.3");
    h.feed(
        op::V2IP_DEVICE_CFG,
        &ptp_settings_frame(&cfg, V2ipDeviceSetting::PTP_SETTINGS, [1, 3, 4]),
    );

    let controller = uid_n(83);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2A, "Ctrl", "CTRL0007", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    h.feed_as(
        controller,
        op::V2IP_DEVICE_CFG,
        &ptp_settings_frame(&write, V2ipDeviceSetting::PTP_SETTINGS, [3, 128, 9]),
    );

    let s = h
        .state
        .device(subject)
        .and_then(|d| d.v2ip_settings)
        .expect("the subject's settings are gone");
    assert_eq!(s.ptp_priority1(), Some(9), "the write itself did not land");
    assert_eq!(
        s.ptp_mode(),
        Some(V2ipPtpMode::FOLLOWER),
        "an unnamed mode was cached"
    );
    assert_eq!(s.ptp_domain(), Some(3), "a domain past the last was cached");
}

/// The power save level is the settings block's last byte, read only from a
/// frame that reaches it, and a controller's write of a level with no name is
/// not cached.
#[test]
fn the_power_save_level_is_the_last_byte_of_the_settings() {
    let mut h = command_device(128);
    let subject = h.sender;
    let cfg = Cfg::addresses(subject, "239.1.2.3");
    let valid = V2ipDeviceSetting::POWER_SAVE_LEVEL | V2ipDeviceSetting::AUTO_POWER_SAVE;
    let mut frame = ptp_settings_frame(&cfg, valid, [7, 7, 7]);
    frame[175] = 2;
    h.feed(op::V2IP_DEVICE_CFG, &frame[..175]);
    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.power_save_level(), None, "a frame that stops short of it");

    h.feed(op::V2IP_DEVICE_CFG, &frame);
    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(s.power_save_level(), Some(V2ipPowerSaveLevel::LOW));

    let controller = uid_n(85);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2C, "Ctrl", "CTRL0009", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    let mut frame = ptp_settings_frame(&write, valid, [0, 0, 0]);
    frame[175] = 4;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &frame);
    let s = h
        .state
        .device(subject)
        .and_then(|d| d.v2ip_settings)
        .expect("the subject's settings are gone");
    assert_eq!(
        s.power_save_level(),
        Some(V2ipPowerSaveLevel::LOW),
        "a level with no name was cached"
    );
}

/// Whether a device's clock is set is only the device's to say: a
/// controller's frame about it carrying the bit changes nothing.
#[test]
fn a_controller_write_does_not_set_a_device_clock() {
    let mut h = command_device(117);
    let subject = h.sender;
    let cfg = Cfg::addresses(subject, "239.1.2.3");
    let has = V2ipDeviceSetting::CLOCK_SET | V2ipDeviceSetting::AUTO_POWER_SAVE;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_power_save(has.bits(), 0, 10, &V2ipPowerSaveSchedule::default()),
    );

    let controller = uid_n(82);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2A, "Ctrl", "CTRL0006", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    h.feed_as(
        controller,
        op::V2IP_DEVICE_CFG,
        &write.bytes_with_power_save(
            has.bits(),
            has.bits(),
            20,
            &V2ipPowerSaveSchedule::default(),
        ),
    );

    let s = h
        .state
        .device(subject)
        .and_then(|d| d.v2ip_settings)
        .expect("the subject's settings are gone");
    assert_eq!(
        s.auto_power_save(),
        Some(20),
        "the write itself did not land"
    );
    assert_eq!(s.get(V2ipDeviceSetting::CLOCK_SET), Some(false));
}

/// A controller's write is cached as far as the device takes it.
///
/// The device applies a setting only if it has it and a profile only within
/// its range, and the list of stored profiles is its own. Caching more would
/// report a change the device never made.
#[test]
fn a_controller_write_is_cached_only_as_far_as_the_device_takes_it() {
    let mut h = command_device(113);
    let subject = h.sender;
    let cfg = Cfg::addresses(subject, "239.1.2.3");
    let has = V2ipDeviceSetting::SWITCHES
        | V2ipDeviceSetting::IR_PROFILE
        | V2ipDeviceSetting::IR_PROFILES;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_settings(has.bits(), 0, 0b101, 1, 0),
    );

    let controller = uid_n(81);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x28, "Ctrl", "CTRL0005", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    let carried = V2ipDeviceSetting::STATUS_LED
        | V2ipDeviceSetting::IR_PROFILE
        | V2ipDeviceSetting::IR_PROFILE_SINK
        | V2ipDeviceSetting::IR_PROFILES;
    h.feed_as(
        controller,
        op::V2IP_DEVICE_CFG,
        &write.bytes_with_settings(
            carried.bits(),
            V2ipDeviceSetting::STATUS_LED.bits(),
            0xFFFF,
            40,
            2,
        ),
    );

    let s = h
        .state
        .device(subject)
        .and_then(|d| d.v2ip_settings)
        .expect("the subject's settings are gone");
    assert_eq!(
        s.get(V2ipDeviceSetting::STATUS_LED),
        Some(true),
        "the write itself did not land"
    );
    assert_eq!(
        s.ir_profile(),
        Some(1),
        "an out-of-range profile was cached"
    );
    assert_eq!(
        s.ir_profile_sink(),
        None,
        "a setting the device does not have was cached"
    );
    assert_eq!(
        s.stored_ir_profiles(),
        Some(0b101),
        "a third party rewrote the profiles only the device knows"
    );
    assert_eq!(
        h.state.device(controller).and_then(|d| d.v2ip_settings),
        None,
        "the settings landed on the sender instead"
    );

    // The output port's range starts one lower, at "follow the global one".
    let sink_port = V2ipDeviceSetting::IR_PROFILE_SINK;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &cfg.bytes_with_settings(sink_port.bits(), 0, 0, 0, 5),
    );
    for (profile, cached) in [(-2, 5), (-1, -1)] {
        h.feed_as(
            controller,
            op::V2IP_DEVICE_CFG,
            &write.bytes_with_settings(sink_port.bits(), 0, 0, 0, profile),
        );
        let s = h.state.device(subject).and_then(|d| d.v2ip_settings);
        assert_eq!(
            s.and_then(|s| s.ir_profile_sink()),
            Some(cached),
            "a write of {profile} to the output port"
        );
    }
}

/// An empty mask is "not reported yet", not "supports nothing".
///
/// A processor that has yet to answer after boot and one too old to have any of
/// the optional commands send the same zero, so nothing distinguishes them and
/// the honest reading is that the device has not said.
#[test]
fn an_empty_processor_mask_is_not_a_capability_set() {
    let mut h = command_device(103);
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.codec = 0;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes_with_options());

    assert!(
        h.device().v2ip_details.is_some(),
        "the configuration itself was dropped"
    );
    assert_eq!(
        h.device().v2ip_features,
        None,
        "an empty mask was reported as a capability set"
    );

    // Once the processor answers, the mask lands.
    cfg.codec = V2ipFpgaFeature::RTOS.bits();
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes_with_options());
    let features = h.device().v2ip_features.expect("a real mask was dropped");
    assert!(features.has(V2ipFpgaFeature::RTOS));
}

/// A configuration from before the tiling window is decoded, not refused.
///
/// The window was appended, so every field ahead of it sits where it always
/// has and an older sender's frame is complete rather than truncated. Devices
/// emitting this form are still in the field, and reading it costs nothing:
/// the window is gated on its own length, so its absence stays absence rather
/// than becoming a window built from whatever followed the frame.
#[test]
fn a_configuration_from_before_the_tiling_window_is_still_read() {
    let mut h = command_device(102);
    let cfg = Cfg::addresses(h.sender, "239.4.5.6");
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes()[..64]);

    let details = h
        .device()
        .v2ip_details
        .expect("a complete older configuration was refused");
    assert_eq!(details.video.ip, Ipv4Addr::new(239, 4, 5, 6));
    assert_eq!(
        h.device().tiling,
        None,
        "a window came out of a frame that carries none"
    );

    // One byte short of that oldest whole form is a frame no sender emits.
    let mut h = command_device(105);
    let cfg = Cfg::addresses(h.sender, "239.4.5.6");
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes()[..63]);
    assert!(
        h.device().v2ip_details.is_none(),
        "a configuration shorter than any sender emits was read"
    );
}

#[test]
fn a_stamped_tiling_block_is_told_from_an_absent_one() {
    let mut h = capture_device();
    let target = uid_n(99);

    let mut p = DEVICE_CFG_CAPTURE;
    p[64..80].copy_from_slice(target.as_bytes());
    let feed = |h: &mut Harness, p: &[u8]| {
        h.feed_proto(op::V2IP_DEVICE_CFG, DEVICE_CFG_CAPTURE_PROTOCOL, p)
    };
    p[80..82].copy_from_slice(&1920u16.to_le_bytes());
    p[84..86].copy_from_slice(&3840u16.to_le_bytes());
    p[86..88].copy_from_slice(&2160u16.to_le_bytes());
    feed(&mut h, &p);

    let tiling = h.device().tiling.expect("no window");
    assert_eq!(tiling.target, target);
    assert_eq!(tiling.pos_x, 1920);
    assert_eq!((tiling.width, tiling.height), (3840, 2160));

    // A stamped uid with zero geometry is a real clear, and must still cache.
    p[80..88].fill(0);
    feed(&mut h, &p);
    let tiling = h.device().tiling.expect("a stamped clear was dropped");
    assert_eq!((tiling.width, tiling.height), (0, 0));

    // A zero-uid block must leave that cached clear alone.
    p[64..80].fill(0);
    p[84..86].copy_from_slice(&1234u16.to_le_bytes());
    feed(&mut h, &p);
    let tiling = h
        .device()
        .tiling
        .expect("an uncarried block cleared the cache");
    assert_eq!(tiling.width, 0);
}

/// Every field of a device's VLAN block is read at its own offset and width.
///
/// Composed from the block's declaration, not captured: no unit on hand
/// reports one yet. Each id has both bytes set and differs from the rest, so a
/// read at a neighbour's offset or a byte short shows, and the reserved bytes
/// behind them are poisoned.
#[test]
fn a_device_vlan_block_is_read_field_by_field() {
    let mut h = command_device(118);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let flags =
        (V2ipVlanFlag::VALID | V2ipVlanFlag::TRUNK | V2ipVlanFlag::PENDING | V2ipVlanFlag::HAS_SFP)
            .bits();
    let block = vlan_block(flags, 0x0123, [0x0456, 0x0789, 0x0ABC], 2, 3, 0x2D);
    let frame = cfg.bytes_with_vlan(&block);
    assert_eq!(frame.len(), 192);
    h.feed(op::V2IP_DEVICE_CFG, &frame);

    let vlan = h
        .device()
        .v2ip_vlan
        .expect("no VLAN configuration was read");
    assert_eq!(
        vlan,
        V2ipVlan {
            flags: V2ipVlanFlag::from_bits(flags),
            device: 0x0123,
            port: [0x0456, 0x0789, 0x0ABC],
            uplink: 2,
            active_uplink: 3,
            revert_s: 0x2D,
        }
    );
    assert!(vlan.trunk() && vlan.is_pending() && vlan.has_sfp());
    assert_eq!(vlan.pinned_uplink(), Some(1));
    assert_eq!(vlan.active_uplink(), Some(2));

    let changes = |h: &Harness| {
        h.events
            .iter()
            .filter(|e| matches!(e, Event::V2ipVlanChanged { .. }))
            .count()
    };
    assert_eq!(changes(&h), 1);
    h.feed(op::V2IP_DEVICE_CFG, &frame);
    assert_eq!(changes(&h), 1, "an unchanged report raised an event");
}

/// A block without its valid bit carries nothing, whatever its other bytes,
/// and neither does a frame too short to hold the whole block.
#[test]
fn a_vlan_block_is_read_only_when_valid_and_whole() {
    let mut h = command_device(119);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let mut junk = [0u8; 16];
    junk.copy_from_slice(&poisoned(16));
    junk[0] &= !(V2ipVlanFlag::VALID.bits() as u8);
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes_with_vlan(&junk));
    assert_eq!(h.device().v2ip_vlan, None, "a block without its valid bit");

    let whole = cfg.bytes_with_vlan(&vlan_block(1, 10, [20, 30, 40], 0, 1, 0));
    h.feed(op::V2IP_DEVICE_CFG, &whole[..191]);
    assert_eq!(h.device().v2ip_vlan, None, "a block cut short");
}

/// What a device runs is only the device's to say: a controller's write about
/// it, or the confirmation of one, changes nothing here. The write also
/// carries a setting, which shows the frame itself was taken.
#[test]
fn a_controller_frame_does_not_change_a_device_vlan() {
    let mut h = command_device(120);
    let subject = h.sender;
    let idle = V2ipDeviceSetting::AUTO_POWER_SAVE.bits();
    let with_vlan = |cfg: &Cfg, minutes: u16, block: &[u8; 16]| {
        let mut p = cfg.bytes_with_power_save(idle, 0, minutes, &V2ipPowerSaveSchedule::default());
        p.extend_from_slice(block);
        p
    };
    let reported = vlan_block(1, 10, [20, 30, 40], 0, 1, 0);
    h.feed(
        op::V2IP_DEVICE_CFG,
        &with_vlan(&Cfg::addresses(subject, "239.1.2.3"), 10, &reported),
    );

    let controller = uid_n(83);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2B, "Ctrl", "CTRL0007", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    let confirm = (V2ipVlanFlag::VALID | V2ipVlanFlag::CONFIRM).bits();
    h.feed_as(
        controller,
        op::V2IP_DEVICE_CFG,
        &with_vlan(&write, 20, &vlan_block(confirm, 11, [21, 31, 41], 1, 0, 0)),
    );

    let d = h.state.device(subject).expect("the subject is gone");
    assert_eq!(
        d.v2ip_settings.and_then(|s| s.auto_power_save()),
        Some(20),
        "the write itself did not land"
    );
    let vlan = d
        .v2ip_vlan
        .expect("the subject's VLAN configuration is gone");
    assert_eq!(vlan.device, 10);
    assert_eq!(
        h.state.device(controller).and_then(|d| d.v2ip_vlan),
        None,
        "the write was taken as the controller's own"
    );
}

/// A 0x3C carrying a PTP state behind an invalid VLAN block: `flags`, mode 2,
/// domain 0x15, portState 9 and lock 1 at 192..197, three reserved bytes left
/// poisoned, then the clock identity 0x11..0x18 and the grandmaster's
/// 0x21..0x28.
fn ptp_state_frame(cfg: &Cfg, flags: u8) -> Vec<u8> {
    let mut p = cfg.bytes_with_vlan(&[0; 16]);
    p.extend_from_slice(&[flags, 2, 0x15, 9, 1]);
    p.extend_from_slice(&poisoned(3));
    p.extend(0x11..=0x18u8);
    p.extend(0x21..=0x28u8);
    p
}

/// A device's PTP state is read field by field from behind its VLAN block.
#[test]
fn a_device_ptp_state_is_read_field_by_field() {
    let mut h = command_device(121);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let flags = (V2ipPtpFlag::VALID | V2ipPtpFlag::FOLLOWED).bits();
    h.feed(op::V2IP_DEVICE_CFG, &ptp_state_frame(&cfg, flags));

    let ptp = h.device().v2ip_ptp.expect("no PTP state was read");
    assert!(ptp.followed());
    assert_eq!(ptp.mode, V2ipPtpMode::AUTO);
    assert_eq!(ptp.domain, 0x15);
    assert_eq!(ptp.port_state, 9);
    assert_eq!(ptp.lock, V2ipPtpLock::LOCKING);
    assert_eq!(
        ptp.clock_identity,
        [0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18]
    );
    assert_eq!(
        ptp.grandmaster(),
        Some([0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28])
    );
}

/// A block without the valid bit says the device has no state now, replacing
/// what it reported before; a frame too short to hold the block says nothing.
#[test]
fn a_ptp_state_without_its_valid_bit_is_none() {
    let mut h = command_device(122);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let whole = ptp_state_frame(&cfg, V2ipPtpFlag::VALID.bits());
    h.feed(op::V2IP_DEVICE_CFG, &whole);
    assert!(h.device().v2ip_ptp.is_some());

    h.feed(op::V2IP_DEVICE_CFG, &whole[..whole.len() - 1]);
    assert!(h.device().v2ip_ptp.is_some(), "a short frame cleared it");

    h.feed(
        op::V2IP_DEVICE_CFG,
        &ptp_state_frame(&cfg, V2ipPtpFlag::FOLLOWED.bits()),
    );
    assert_eq!(h.device().v2ip_ptp, None);
}

/// Only the device can read its own video processor, so a controller's frame
/// about it carries no PTP state, whatever its bytes hold.
#[test]
fn a_controller_frame_does_not_change_a_device_ptp_state() {
    let mut h = command_device(123);
    let subject = h.sender;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &ptp_state_frame(
            &Cfg::addresses(subject, "239.1.2.3"),
            V2ipPtpFlag::VALID.bits(),
        ),
    );

    let controller = uid_n(84);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2C, "Ctrl", "CTRL0008", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &ptp_state_frame(&write, 0));

    let d = h.state.device(subject).expect("the subject is gone");
    assert!(d.v2ip_ptp.is_some(), "a controller's frame cleared it");
    assert_eq!(h.state.device(controller).and_then(|d| d.v2ip_ptp), None);
}

/// A 0x3C carrying PTP message settings: the PTP state frame with a settings
/// block carrying `valid`, then the message block at 216 with negative
/// intervals, so a read that loses the sign shows, a SAP expiry of 60 minutes
/// and a SAP interval of 3600 seconds, so a read of one byte of it shows.
fn ptp_messages_frame(cfg: &Cfg, valid: V2ipDeviceSetting, dscp: u8) -> Vec<u8> {
    let mut p = ptp_state_frame(cfg, V2ipPtpFlag::VALID.bits());
    p[128..132].copy_from_slice(&valid.bits().to_le_bytes());
    p.extend_from_slice(&[(-3i8) as u8, (-2i8) as u8, 1, 4, dscp, 60]);
    p.extend_from_slice(&3600u16.to_le_bytes());
    p
}

/// The SAP timings travel in the PTP message block and mean nothing in a
/// frame too short for it; the two SAP switches do not.
#[test]
fn sap_settings_are_read_from_the_message_block() {
    let mut h = command_device(131);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let sap = V2ipDeviceSetting::SAP_EXPIRE
        | V2ipDeviceSetting::SAP_LISTEN
        | V2ipDeviceSetting::SAP_ANNOUNCE
        | V2ipDeviceSetting::SAP_INTERVAL;
    let mut frame = ptp_messages_frame(&cfg, sap, 46);
    let on = V2ipDeviceSetting::SAP_LISTEN.bits();
    frame[132..136].copy_from_slice(&on.to_le_bytes());

    h.feed(op::V2IP_DEVICE_CFG, &frame[..223]);
    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(
        s.valid,
        V2ipDeviceSetting::SAP_LISTEN | V2ipDeviceSetting::SAP_ANNOUNCE,
        "a SAP timing without its block, or a switch lost with it"
    );
    assert_eq!(s.get(V2ipDeviceSetting::SAP_LISTEN), Some(true));
    assert_eq!(s.get(V2ipDeviceSetting::SAP_ANNOUNCE), Some(false));

    h.feed(op::V2IP_DEVICE_CFG, &frame);
    let m = h
        .device()
        .v2ip_settings
        .and_then(|s| s.ptp_messages())
        .expect("no SAP settings were read");
    assert_eq!((m.sap_expire_min, m.sap_interval_s), (60, 3600));
}

/// The PTP message settings are read from the block behind the PTP state,
/// and their bits mean nothing in a frame too short to hold it.
#[test]
fn ptp_message_settings_are_read_from_their_own_block() {
    let mut h = command_device(130);
    let cfg = Cfg::addresses(h.sender, "239.1.2.3");
    let valid = V2ipDeviceSetting::PTP_MESSAGES | V2ipDeviceSetting::AUTO_POWER_SAVE;
    let frame = ptp_messages_frame(&cfg, valid, 46);
    assert_eq!(frame.len(), 224);

    h.feed(op::V2IP_DEVICE_CFG, &frame[..223]);
    let s = h.device().v2ip_settings.expect("no settings were read");
    assert_eq!(
        s.ptp_messages(),
        None,
        "a frame that stops short of the block"
    );

    h.feed(op::V2IP_DEVICE_CFG, &frame);
    let m = h
        .device()
        .v2ip_settings
        .and_then(|s| s.ptp_messages())
        .expect("no PTP message settings were read");
    assert_eq!(
        (
            m.log_announce_interval,
            m.log_sync_interval,
            m.log_delay_req_interval
        ),
        (-3, -2, 1)
    );
    assert_eq!((m.announce_timeout, m.dscp), (4, 46));
}

/// A controller's write of a PTP DSCP past 63 is not cached; the rest of the
/// write is.
#[test]
fn a_controller_ptp_dscp_write_out_of_range_is_not_cached() {
    let mut h = command_device(131);
    let subject = h.sender;
    let has = V2ipDeviceSetting::PTP_MESSAGES;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &ptp_messages_frame(&Cfg::addresses(subject, "239.1.2.3"), has, 46),
    );

    let controller = uid_n(86);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x2E, "Ctrl", "CTRL0010", "4.8.0", DeviceFeature::MANAGER),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = 0;
    let mut frame = ptp_messages_frame(&write, has, 64);
    frame[216 + 3] = 9;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &frame);

    let m = h
        .state
        .device(subject)
        .and_then(|d| d.v2ip_settings)
        .and_then(|s| s.ptp_messages())
        .expect("the subject's settings are gone");
    assert_eq!(m.announce_timeout, 9, "the write itself did not land");
    assert_eq!(m.dscp, 46, "a DSCP past 63 was cached");
}

/// A sink announcing that it initialises its configuration, as `uid_n(n)`,
/// with a manual mode configured and auto scaling on.
fn sink_with_a_mode(n: u8, serial: &str) -> Harness {
    let mut h = Harness::new(n);
    h.hello(
        0x2B,
        "ONEIP",
        serial,
        DeviceFeature::V2IP_SINK | DeviceFeature::CONFIG_INITIALISED,
    );
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.mode = 16;
    cfg.refresh = 60;
    cfg.flags = SCALING_FLAG_MODE_VALID | SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());
    assert_eq!(
        scaling_of(&h, h.sender).configured_mode().map(|m| m.1),
        Some(60)
    );
    h
}

fn scaling_of(h: &Harness, uid: DeviceUid) -> crate::types::V2ipScalingSettings {
    h.state
        .device(uid)
        .and_then(|d| d.v2ip_details)
        .expect("no details")
        .scaling
}

/// A sink's own report carries its whole scaling state, so one with the
/// options and no mode says it no longer scales to a mode of its own.
#[test]
fn a_sinks_own_report_without_a_mode_turns_manual_scaling_off() {
    let mut h = sink_with_a_mode(121, "SC0001");
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.flags = SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING;
    let before = h.events.len();
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());

    let scaling = scaling_of(&h, h.sender);
    assert_eq!(
        scaling.configured_mode(),
        None,
        "the old mode is still held"
    );
    assert_eq!(scaling.auto_scaling(), Some(true));
    assert!(
        h.events[before..]
            .iter()
            .any(|e| matches!(e, Event::V2ipDetailsChanged { .. })),
        "turning the mode off raised no event"
    );
}

/// Without the whole state, a frame with no mode says nothing about the mode:
/// a report without the options bit, and a controller's options-only write.
#[test]
fn a_frame_that_is_not_the_whole_state_keeps_the_mode() {
    // No options bit.
    let mut h = sink_with_a_mode(122, "SC0002");
    let mut cfg = Cfg::addresses(h.sender, "239.1.2.3");
    cfg.flags = 0;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());
    assert_eq!(
        scaling_of(&h, h.sender).configured_mode().map(|m| m.1),
        Some(60)
    );

    // A controller's options-only write, which does land: it turns auto
    // scaling off.
    let mut h = sink_with_a_mode(124, "SC0003");
    let subject = h.sender;
    let controller = uid_n(84);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(
            0x2B,
            "Ctrl",
            "CTRL0008",
            "4.8.0",
            DeviceFeature::MANAGER | DeviceFeature::CONFIG_INITIALISED,
        ),
    );
    let mut write = Cfg::addresses(subject, "0.0.0.0");
    write.flags = SCALING_FLAG_OPTIONS_VALID;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &write.bytes());
    let scaling = scaling_of(&h, subject);
    assert_eq!(
        scaling.auto_scaling(),
        Some(false),
        "the write did not land"
    );
    assert_eq!(scaling.configured_mode().map(|m| m.1), Some(60));
}

/// A `V2IP_TESTCARD` frame, composed from the module's `tc_mesh_frame`
/// declaration rather than captured: the uid at 0, type 16, flags 17, pattern
/// 18, tone mode 19, colour 20, frequency 24, level 26, channels 27, rate 28,
/// period 32, lead 34, offset 36, beep 40, two reserved bytes left poisoned,
/// then frames 44, periods 48 and marks 52.
fn testcard_frame(target: DeviceUid, kind: u8) -> Vec<u8> {
    let mut p = poisoned(56);
    p[..16].copy_from_slice(target.as_bytes());
    p[16] = kind;
    p[17] = 0b0010_1011;
    p[18] = 2;
    p[19] = 3;
    p[20..24].copy_from_slice(&0xAB12_3456u32.to_le_bytes());
    p[24..26].copy_from_slice(&0x0457u16.to_le_bytes());
    p[26] = (-23i8) as u8;
    p[27] = 6;
    p[28..32].copy_from_slice(&96_000u32.to_le_bytes());
    p[32..34].copy_from_slice(&0x0312u16.to_le_bytes());
    p[34..36].copy_from_slice(&0x0211u16.to_le_bytes());
    p[36..40].copy_from_slice(&0x00AB_CDEFu32.to_le_bytes());
    p[40..42].copy_from_slice(&0x0765u16.to_le_bytes());
    p[44..48].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    p[48..52].copy_from_slice(&0x5566_7788u32.to_le_bytes());
    p[52..56].copy_from_slice(&0x99AA_BBCCu32.to_le_bytes());
    p
}

/// A sink's report of its test card is read field by field, against the sink
/// the frame names; every value is distinct and wider than a byte where its
/// field is, and the colour's unused top byte is junk.
#[test]
fn a_testcard_state_is_read_field_by_field() {
    let mut h = command_device(125);
    let sink = uid_n(126);
    h.feed_as(
        sink,
        op::SYS_HELLO,
        &hello_payload(0x2B, "ONEIP", "TC0001", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    // Answered to the device that asked, but heard by everyone.
    h.feed_as(sink, op::V2IP_TESTCARD, &testcard_frame(sink, 2));

    let tc = h
        .state
        .device(sink)
        .and_then(|d| d.v2ip_testcard)
        .expect("no test card was read");
    assert_eq!(
        tc,
        V2ipTestcard {
            flags: V2ipTestcardFlag::from_bits(0b0010_1011),
            pattern: V2ipTestPattern::FLAT,
            colour: 0x0012_3456,
            tone: V2ipTestTone {
                mode: V2ipToneMode::LINEUP,
                freq: 0x0457,
                level: -23,
                channels: 6,
                rate: 96_000,
            },
            sync: V2ipTestSync {
                period: 0x0312,
                lead: 0x0211,
                offset: 0x00AB_CDEF,
                beep_ms: 0x0765,
            },
            frames: 0x1122_3344,
            periods: 0x5566_7788,
            marks: 0x99AA_BBCC,
        }
    );
    assert!(tc.supported());
    assert!(tc.flags.has(V2ipTestcardFlag::SYNC_PENDING));

    let changes = |h: &Harness| {
        h.events
            .iter()
            .filter(|e| matches!(e, Event::V2ipTestcardChanged { .. }))
            .count()
    };
    assert_eq!(changes(&h), 1);
    h.feed_as(sink, op::V2IP_TESTCARD, &testcard_frame(sink, 2));
    assert_eq!(changes(&h), 1, "an unchanged report raised an event");
}

/// A request or a change addressed to a sink is not its report, and a frame
/// shorter than the whole struct is nothing.
#[test]
fn only_a_whole_testcard_state_is_recorded() {
    let mut h = command_device(127);
    let sink = uid_n(128);
    h.feed_as(
        sink,
        op::SYS_HELLO,
        &hello_payload(0x2B, "ONEIP", "TC0002", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    h.feed(op::V2IP_TESTCARD, &testcard_frame(sink, 0));
    h.feed(op::V2IP_TESTCARD, &testcard_frame(sink, 1));
    h.feed_as(sink, op::V2IP_TESTCARD, &testcard_frame(sink, 2)[..55]);
    // A state is taken only from the unit it describes, and only with a
    // pattern and tone mode a unit knows.
    h.feed(op::V2IP_TESTCARD, &testcard_frame(sink, 2));
    let mut odd = testcard_frame(sink, 2);
    odd[18] = 7;
    h.feed_as(sink, op::V2IP_TESTCARD, &odd);
    let mut odd = testcard_frame(sink, 2);
    odd[19] = 5;
    h.feed_as(sink, op::V2IP_TESTCARD, &odd);
    assert_eq!(h.state.device(sink).and_then(|d| d.v2ip_testcard), None);
}

/// A unit status report with every field distinct: counters above 0xFFFF so a
/// narrowed read shows, addresses whose four bytes differ so a reversed one
/// shows, nine temperatures claimed where six fit, and a message that fills
/// its 48 bytes with no terminator.
fn unit_status_report() -> Vec<u8> {
    let mut p = Vec::with_capacity(104);
    let flags = UnitFlag::DHCP | UnitFlag::BOOT_COUNT | UnitFlag::FAN_SPEED;
    for word in [
        flags.bits(),
        0x0001_0203,
        0x0002_0304,
        0x0003_0405,
        0x0004_0506,
        0x0005_0607,
    ] {
        p.extend_from_slice(&word.to_le_bytes());
    }
    for ip in [
        [10, 1, 2, 3],
        [255, 255, 254, 0],
        [10, 1, 2, 254],
        [8, 8, 4, 4],
        [9, 9, 9, 10],
    ] {
        p.extend_from_slice(&ip);
    }
    p.extend_from_slice(&0x0A0Bu16.to_le_bytes());
    p.extend_from_slice(&[55, 3, 17, 9]);
    p.extend_from_slice(&[41, -5i8 as u8, 60, 61, 62, 63]);
    p.extend_from_slice(&[b'm'; 48]);
    p
}

/// Every field of a unit status report sits at its own offset.
#[test]
fn a_unit_status_report_is_read_field_by_field() {
    let mut h = command_device(124);
    h.feed_proto(op::SYS_UNIT_STATUS, 0x2C, &unit_status_report());

    let s = h
        .device()
        .unit_status
        .clone()
        .expect("no unit status was read");
    assert_eq!(
        s.power_save,
        [UnitPowerSave::NONE; 4],
        "a report that predates them"
    );
    assert!(s.flags.has(UnitFlag::DHCP));
    assert_eq!(s.uptime, 0x0001_0203);
    assert_eq!(s.boot_count(), Some(0x0002_0304));
    assert_eq!(s.reboot_count, 0x0003_0405);
    assert_eq!(s.encoder_health, 0x0004_0506);
    assert_eq!(s.decoder_health, 0x0005_0607);
    assert_eq!(s.network.ip, Ipv4Addr::new(10, 1, 2, 3));
    assert_eq!(s.network.netmask, Ipv4Addr::new(255, 255, 254, 0));
    assert_eq!(s.network.gateway, Ipv4Addr::new(10, 1, 2, 254));
    assert_eq!(s.network.dns1, Ipv4Addr::new(8, 8, 4, 4));
    assert_eq!(s.network.dns2, Ipv4Addr::new(9, 9, 9, 10));
    assert_eq!(s.fan_rpm(), Some(0x0A0B));
    assert_eq!((s.fan_duty, s.status, s.net_revert_s), (55, 3, 17));
    assert_eq!(
        s.temperatures,
        [41, -5, 60, 61, 62, 63],
        "nine claimed, six fit"
    );
    assert_eq!(s.status_message, "m".repeat(48));
}

/// The report grows at the back, so a short one is read as far as it goes and
/// what it does not reach reads as zero.
#[test]
fn a_short_unit_status_report_is_read_as_far_as_it_goes() {
    let mut h = command_device(125);
    let report = unit_status_report();
    h.feed_proto(op::SYS_UNIT_STATUS, 0x2C, &report[..44]);

    let s = h
        .device()
        .unit_status
        .clone()
        .expect("no unit status was read");
    assert_eq!(s.network.dns2, Ipv4Addr::new(9, 9, 9, 10));
    assert_eq!(s.fan_rpm, 0);
    assert!(s.temperatures.is_empty());
    assert_eq!(s.status_message, "");
}

/// A command for one unit reaches the caller with its addresses, and one too
/// short to name a unit does not.
#[test]
fn a_unit_command_is_reported_with_its_network() {
    let mut h = command_device(126);
    let target = uid_n(127);
    let asked = |h: &Harness| {
        h.events.iter().find_map(|e| match e {
            Event::UnitCommandRequested { command, .. } => Some(*command),
            _ => None,
        })
    };

    let mut p = target.as_bytes().to_vec();
    p.extend_from_slice(&[2, UnitCommandFlag::DHCP.bits(), 0xA5, 0x5A]);
    h.feed_proto(op::SYS_UNIT_COMMAND, 0x2C, &p[..19]);
    assert_eq!(asked(&h), None, "a command too short to hold its fields");

    h.feed_proto(op::SYS_UNIT_COMMAND, 0x2C, &p);
    let c = asked(&h).expect("no command was reported");
    assert_eq!(c.target, target);
    assert_eq!(c.command, UnitCommandKind::NET_CONFIG);
    assert_eq!(c.flags, UnitCommandFlag::DHCP);
    assert_eq!(c.network, None, "a command without addresses");

    h.events.clear();
    for ip in [
        [10, 1, 2, 3],
        [255, 255, 254, 0],
        [10, 1, 2, 254],
        [8, 8, 4, 4],
        [9, 9, 9, 10],
    ] {
        p.extend_from_slice(&ip);
    }
    h.feed_proto(op::SYS_UNIT_COMMAND, 0x2C, &p);
    let n = asked(&h)
        .and_then(|c| c.network)
        .expect("the addresses were not read");
    assert_eq!(n.ip, Ipv4Addr::new(10, 1, 2, 3));
    assert_eq!(n.netmask, Ipv4Addr::new(255, 255, 254, 0));
    assert_eq!(n.gateway, Ipv4Addr::new(10, 1, 2, 254));
    assert_eq!(n.dns1, Ipv4Addr::new(8, 8, 4, 4));
    assert_eq!(n.dns2, Ipv4Addr::new(9, 9, 9, 10));

    h.events.clear();
    p[16] = UnitCommandKind::LINK.to_wire();
    h.feed_proto(op::SYS_UNIT_COMMAND, 0x2C, &p);
    let c = asked(&h).expect("no link was reported");
    assert_eq!(c.command, UnitCommandKind::LINK);
    assert_eq!(c.network, None, "a link's names read as addresses");
}

/// What a unit offers at each power save level follows its status message,
/// one byte per level from the lowest up.
#[test]
fn a_unit_reports_what_it_offers_at_each_power_save_level() {
    let mut h = command_device(129);
    let mut report = unit_status_report();
    report.extend_from_slice(&[0x01, 0x03, 0x05, 0x00]);
    h.feed_proto(op::SYS_UNIT_STATUS, 0x2C, &report);

    let s = h
        .device()
        .unit_status
        .clone()
        .expect("no unit status was read");
    assert_eq!(
        s.status_message,
        "m".repeat(48),
        "the message ran into the levels"
    );
    assert_eq!(
        s.power_save_level(V2ipPowerSaveLevel::REDUCED),
        UnitPowerSave::SUPPORTED
    );
    assert_eq!(
        s.power_save_level(V2ipPowerSaveLevel::LOW),
        UnitPowerSave::SUPPORTED | UnitPowerSave::INPUT_WAKE
    );
    assert_eq!(
        s.power_save_level(V2ipPowerSaveLevel::OFF),
        UnitPowerSave::SUPPORTED | UnitPowerSave::OUTPUT_WAKE
    );
    assert_eq!(
        s.power_save_level(V2ipPowerSaveLevel::NONE),
        UnitPowerSave::NONE
    );
}

/// A OneIP output's session description status: the header naming the output
/// with type 0, then every field distinct - a port with a high byte, a rate
/// above 0xFFFF, a group whose four bytes differ - and a name and layout that
/// fill their fields with no terminator.
fn sink_sdp_report(output: DeviceUid) -> Vec<u8> {
    let mut p = output.as_bytes().to_vec();
    p.extend_from_slice(&[0, 0, 0xA5, 0x5A]);
    p.extend_from_slice(&[0x07, 2, 2, 8, 97, 1, 1, 1, 3, 0xEE]);
    p.extend_from_slice(&5004u16.to_le_bytes());
    p.extend_from_slice(&96_000u32.to_le_bytes());
    p.extend_from_slice(&0x0102_0304u32.to_le_bytes());
    p.extend_from_slice(&[239, 1, 2, 3]);
    p.extend_from_slice(&[b'n'; 48]);
    p.extend_from_slice(&[b'l'; 8]);
    p
}

/// What an output plays from a session description is read field by field.
#[test]
fn a_sink_sdp_report_is_read_field_by_field() {
    let mut h = command_device(132);
    let sender = h.sender;
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &sink_sdp_report(sender));

    let s = h
        .device()
        .v2ip_sink_sdp
        .clone()
        .expect("no status was read");
    assert!(s.is_active());
    assert!(s.flags.has(V2ipSdpFlag::AUDIO_ONLY) && s.flags.has(V2ipSdpFlag::CLOCK));
    assert_eq!((s.screen, s.channels, s.payload_type), (2, 8, 97));
    assert_eq!(s.encoding, V2ipSdpEncoding::L24);
    assert_eq!(s.media_clock, V2ipSdpMediaClock::DIRECT);
    assert_eq!(s.ref_clock, V2ipSdpRefClock::PTP);
    assert_eq!(s.clock_mode, V2ipSdpClockMode::PTP);
    assert_eq!(s.clock_state, V2ipSdpClockState::TIMED);
    assert_eq!(s.port, 5004);
    assert_eq!(s.rate_hz, 96_000);
    assert_eq!(s.media_clock_offset, 0x0102_0304);
    assert_eq!(s.group, Ipv4Addr::new(239, 1, 2, 3));
    assert_eq!(s.name, "n".repeat(47));
    assert_eq!(s.layout, "l".repeat(7));
}

/// A session name is Latin-1, or UTF-8 when the unit took it from a third
/// party's announcement.
#[test]
fn a_sink_sdp_name_reads_latin1_and_utf8() {
    let mut h = command_device(133);
    let sender = h.sender;
    let mut report = sink_sdp_report(sender);
    report[44..92].fill(0);
    report[44..54].copy_from_slice(b"S\xE9ance \xC3\xA9t");
    report[92..100].copy_from_slice(b"\xC3\xA9\xE9\0\0\0\0\0");
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &report);
    let s = h
        .device()
        .v2ip_sink_sdp
        .clone()
        .expect("no status was read");
    assert_eq!(s.name, "S\u{e9}ance \u{e9}t");
    assert_eq!(s.layout, "\u{e9}\u{e9}");
}

/// A command for an output is no report about anyone, and a short report is
/// read as far as it goes.
#[test]
fn only_a_sink_sdp_status_is_a_report() {
    let mut h = command_device(133);
    let sender = h.sender;
    let mut command = sink_sdp_report(sender);
    command[16] = 4; // a status request
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &command);
    assert!(
        h.device().v2ip_sink_sdp.is_none(),
        "a command was taken as a report"
    );

    let report = sink_sdp_report(sender);
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &report[..20 + 12]);
    let s = h
        .device()
        .v2ip_sink_sdp
        .clone()
        .expect("no status was read");
    assert_eq!(s.port, 5004);
    assert_eq!(s.rate_hz, 0);
    assert_eq!(s.name, "");
}

/// Every status sets when one last arrived, including one identical to the
/// last; a command for the output sets nothing.
#[test]
fn every_sink_sdp_status_is_timed() {
    let mut h = command_device(134);
    let sender = h.sender;
    let report = sink_sdp_report(sender);
    let mut command = report.clone();
    command[16] = 4; // a status request
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &command);
    assert_eq!(h.device().v2ip_sink_sdp_received, None);

    let first = Instant::now();
    h.feed_full(sender, op::V2IP_SINK_SDP, 0x2E, &report, first);
    assert_eq!(h.device().v2ip_sink_sdp_received, Some(first));

    let again = first + Duration::from_secs(30);
    h.feed_full(sender, op::V2IP_SINK_SDP, 0x2E, &report, again);
    assert_eq!(
        h.device().v2ip_sink_sdp_received,
        Some(again),
        "an identical status was not timed"
    );
}

/// The blacklist carries multicast groups, four bytes each.
#[test]
fn a_blacklist_change_names_its_groups() {
    let mut h = command_device(59);
    h.feed(op::V2IP_BLIST_REGISTER, &[239, 1, 1, 1, 239, 2, 2, 2]);
    h.feed(op::V2IP_BLIST_UNREGISTER, &[239, 3, 3, 3]);
    let changes: Vec<_> = h
        .events
        .iter()
        .filter_map(|e| match e {
            Event::BlacklistChanged { change, .. } => Some(change.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        changes,
        [
            V2ipBlacklistChange {
                groups: vec![Ipv4Addr::new(239, 1, 1, 1), Ipv4Addr::new(239, 2, 2, 2)],
                registered: true,
            },
            V2ipBlacklistChange {
                groups: vec![Ipv4Addr::new(239, 3, 3, 3)],
                registered: false,
            },
        ]
    );

    // A unit takes nothing from an empty list or a partial group.
    h.events.clear();
    h.feed(op::V2IP_BLIST_REGISTER, &[]);
    h.feed(op::V2IP_BLIST_REGISTER, &[239, 1, 1, 1, 239]);
    assert!(!h.saw(|e| matches!(e, Event::BlacklistChanged { .. })));
}

/// One page of the description an output reports playing: the header naming
/// `uid` with type 5, then the whole length, the page's offset and length,
/// two reserved bytes, and the text.
fn description_page(uid: DeviceUid, total: u16, offset: u16, text: &[u8]) -> Vec<u8> {
    let mut p = uid.as_bytes().to_vec();
    p.extend_from_slice(&[5, 0xA5, 0x5A, 0xC3]);
    p.extend_from_slice(&total.to_le_bytes());
    p.extend_from_slice(&offset.to_le_bytes());
    p.extend_from_slice(&(text.len() as u16).to_le_bytes());
    p.extend_from_slice(&[0x96, 0x69]);
    p.extend_from_slice(text);
    p
}

fn descriptions(h: &Harness) -> Vec<Option<String>> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::V2ipSinkDescriptionChanged { description, .. } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

/// The description an output reports is put together from its pages and
/// reported once its last byte is in, and a status playing nothing clears it.
#[test]
fn an_output_reports_the_description_it_plays_in_pages() {
    let mut h = command_device(141);
    let uid = h.sender;
    let sdp: Vec<u8> = (0..1500).map(|i| b'a' + (i % 26) as u8).collect();
    h.feed_proto(
        op::V2IP_SINK_SDP,
        0x2E,
        &description_page(uid, 1500, 0, &sdp[..1024]),
    );
    assert!(h.device().v2ip_sink_description.is_none(), "reported early");
    h.feed_proto(
        op::V2IP_SINK_SDP,
        0x2E,
        &description_page(uid, 1500, 1024, &sdp[1024..]),
    );
    let want = String::from_utf8(sdp).expect("ascii");
    assert_eq!(h.device().v2ip_sink_description.as_deref(), Some(&*want));
    assert_eq!(descriptions(&h), [Some(want.clone())]);

    let mut playing = sink_sdp_report(uid);
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &playing);
    assert_eq!(h.device().v2ip_sink_description.as_deref(), Some(&*want));
    playing[20] &= !V2ipSdpFlag::ACTIVE.bits();
    h.feed_proto(op::V2IP_SINK_SDP, 0x2E, &playing);
    assert_eq!(h.device().v2ip_sink_description, None);
    assert_eq!(descriptions(&h), [Some(want), None]);
}

/// A page that does not continue the description drops the pages received,
/// and a description is started only at offset 0, by the output itself, for
/// 1 to 2048 bytes.
#[test]
fn a_description_page_out_of_turn_drops_the_pages() {
    let feed = |h: &mut Harness, p: &[u8]| h.feed_proto(op::V2IP_SINK_SDP, 0x2E, p);
    let mut h = command_device(142);
    let uid = h.sender;

    // Each case below would complete a description if the rule it breaks
    // were not checked, so none can pass on the back of another's drop.
    //
    // Out of order, then a page that would have continued it.
    feed(&mut h, &description_page(uid, 6, 0, b"ab"));
    feed(&mut h, &description_page(uid, 6, 4, b"cdef"));
    feed(&mut h, &description_page(uid, 6, 2, b"cdef"));
    // Another length.
    feed(&mut h, &description_page(uid, 6, 0, b"ab"));
    feed(&mut h, &description_page(uid, 4, 2, b"cd"));
    // Past the end of the description.
    feed(&mut h, &description_page(uid, 4, 0, b"ab"));
    feed(&mut h, &description_page(uid, 4, 2, b"cde"));
    // Started anywhere but 0, or with no room in the frame for its text.
    feed(&mut h, &description_page(uid, 1, 1, b"b"));
    let mut short = description_page(uid, 1, 0, b"ab");
    short.pop();
    feed(&mut h, &short);
    // Too long or empty a description, and a page naming someone else.
    feed(&mut h, &description_page(uid, 2049, 0, b"ab"));
    feed(&mut h, &description_page(uid, 0, 0, b""));
    feed(&mut h, &description_page(uid_n(0x77), 2, 0, b"ab"));
    // A page header cut short.
    feed(&mut h, &description_page(uid, 2, 0, b"ab")[..27]);
    assert!(descriptions(&h).is_empty(), "{:?}", h.events);

    // Restarting at 0 starts afresh.
    feed(&mut h, &description_page(uid, 4, 0, b"xx"));
    feed(&mut h, &description_page(uid, 4, 0, b"ab"));
    feed(&mut h, &description_page(uid, 4, 2, b"cd"));
    assert_eq!(descriptions(&h), [Some("abcd".to_owned())]);

    let mut h = command_device(143);
    let uid = h.sender;
    feed(&mut h, &description_page(uid, 2048, 0, &[b'z'; 1024]));
    feed(&mut h, &description_page(uid, 2048, 1024, &[b'z'; 1024]));
    assert_eq!(descriptions(&h), [Some("z".repeat(2048))]);
}

/// A description whose pages come more than 5 s apart is dropped.
#[test]
fn a_description_page_after_5s_drops_the_pages() {
    let mut h = command_device(144);
    let uid = h.sender;
    let start = Instant::now();
    let page = |offset, text: &[u8]| description_page(uid, 4, offset, text);
    h.feed_full(uid, op::V2IP_SINK_SDP, 0x2E, &page(0, b"ab"), start);
    h.feed_full(
        uid,
        op::V2IP_SINK_SDP,
        0x2E,
        &page(2, b"cd"),
        start + Duration::from_millis(5001),
    );
    assert!(descriptions(&h).is_empty());

    h.feed_full(uid, op::V2IP_SINK_SDP, 0x2E, &page(0, b"ab"), start);
    h.feed_full(
        uid,
        op::V2IP_SINK_SDP,
        0x2E,
        &page(2, b"cd"),
        start + Duration::from_secs(5),
    );
    assert_eq!(descriptions(&h), [Some("abcd".to_owned())]);
}

/// A unit says it can be located in bit 16 of its status flags, and that it
/// is being located in bit 17.
#[test]
fn a_unit_reports_whether_it_is_located() {
    let mut h = command_device(145);
    let report = |h: &mut Harness, flags: u32| {
        let mut p = flags.to_le_bytes().to_vec();
        p.resize(104, 0);
        h.feed_proto(op::SYS_UNIT_STATUS, 0x2C, &p);
        h.device()
            .unit_status
            .clone()
            .expect("no unit status")
            .flags
    };
    let f = report(&mut h, 1 << 16);
    assert!(f.has(UnitFlag::LOCATE_SUPPORTED) && !f.has(UnitFlag::LOCATE));
    let f = report(&mut h, 1 << 17);
    assert!(f.has(UnitFlag::LOCATE) && !f.has(UnitFlag::LOCATE_SUPPORTED));
}

/// A unit says it was offered a firmware upgrade in bit 18 of its status
/// flags, and that it is writing one in bit 19.
#[test]
fn a_unit_reports_its_upgrade() {
    let mut h = command_device(146);
    let report = |h: &mut Harness, flags: u32| {
        let mut p = flags.to_le_bytes().to_vec();
        p.resize(104, 0);
        h.feed_proto(op::SYS_UNIT_STATUS, 0x2C, &p);
        h.device()
            .unit_status
            .clone()
            .expect("no unit status")
            .flags
    };
    let f = report(&mut h, 1 << 18);
    assert!(f.has(UnitFlag::FIRMWARE_UPGRADE) && !f.has(UnitFlag::UPGRADE_INSTALLING));
    let f = report(&mut h, 1 << 19);
    assert!(f.has(UnitFlag::UPGRADE_INSTALLING) && !f.has(UnitFlag::FIRMWARE_UPGRADE));
}

/// A rename is taken only from management, as a unit takes it. An empty
/// name asks the owner to reset the bay, so only a rename for this client
/// itself reports one; every other receiver ignores it.
#[test]
fn a_rename_follows_the_receiver_rules() {
    let mut h = command_device(53);
    let target = uid_n(53);
    let rename = |target: DeviceUid, name: &str| {
        let mut p = target.as_bytes().to_vec();
        p.extend_from_slice(&2u16.to_le_bytes());
        let mut field = [0u8; 16];
        field[..name.len()].copy_from_slice(name.as_bytes());
        p.extend_from_slice(&field);
        p.extend_from_slice(&poisoned(6));
        p
    };
    let renamed = |h: &Harness| h.saw(|e| matches!(e, Event::BayNameChangeRequested { .. }));

    h.feed(op::CHANGE_BAY_NAME, &rename(target, "Kitchen"));
    assert!(
        !renamed(&h),
        "a rename from an ordinary peer of a current unit"
    );

    let controller = h.controller();
    h.feed_as(controller, op::CHANGE_BAY_NAME, &rename(target, ""));
    assert!(!renamed(&h), "an empty name for another unit");
    h.feed_as(controller, op::CHANGE_BAY_NAME, &rename(target, "Kitchen"));
    assert!(renamed(&h));

    h.events.clear();
    let own = h.state.uid;
    h.feed_as(controller, op::CHANGE_BAY_NAME, &rename(own, ""));
    assert!(
        h.saw(|e| matches!(e, Event::BayNameChangeRequested { change, .. }
        if change.target == own && change.name.is_empty())),
        "an empty name for this client was dropped"
    );
}

/// A rename of this client's own bay is judged against the controller this
/// client follows, as a unit judges one against its stored controller: that
/// controller or a management application may rename it, and a peer merely
/// announcing the controller role may not.
#[test]
fn a_rename_of_this_client_is_judged_against_its_controller() {
    let mut h = command_device(54);
    let own = h.state.uid;
    let plain =
        |name: &str, serial: &str, f: DeviceFeature| hello_payload(0x2F, name, serial, "4.8.0", f);
    let followed = uid_n(0xC5);
    let pretender = uid_n(0xC6);
    h.feed_as(
        followed,
        op::SYS_HELLO,
        &plain("Router", "RT0001", DeviceFeature::MESH),
    );
    h.feed_as(
        pretender,
        op::SYS_HELLO,
        &plain(
            "Other",
            "RT0002",
            DeviceFeature::MESH | DeviceFeature::MESH_MASTER,
        ),
    );
    let mut rename = own.as_bytes().to_vec();
    rename.extend_from_slice(&0u16.to_le_bytes());
    rename.extend_from_slice(&[0; 16]);
    rename.extend_from_slice(&poisoned(6));
    let renamed = |h: &Harness| h.saw(|e| matches!(e, Event::BayNameChangeRequested { .. }));

    h.feed_as(followed, op::CHANGE_BAY_NAME, &rename);
    assert!(
        !renamed(&h),
        "taken from a controller this client does not follow"
    );

    h.state.mesh_controller = followed;
    h.feed_as(pretender, op::CHANGE_BAY_NAME, &rename);
    assert!(!renamed(&h), "taken from a peer announcing the role");
    h.feed_as(followed, op::CHANGE_BAY_NAME, &rename);
    assert!(
        renamed(&h),
        "refused from the controller this client follows"
    );

    h.events.clear();
    let manager = h.controller();
    h.feed_as(manager, op::CHANGE_BAY_NAME, &rename);
    assert!(renamed(&h), "refused from a management application");
}
