// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Coverage over the opcode handlers.
//!
//! A handler nothing exercises has every field unpinned by construction, which
//! neither an offset sweep nor a poisoned fixture reports: both measure tests
//! that run, and an unexercised handler does not.

use crate::event::Event;
use crate::types::{
    ArcStatus, P8ModelInfo, PowerStatus, TimeZone, AMP_TONE_HTTP_MAX, AMP_TONE_HTTP_MIN,
    VOLUME_UNCHANGED,
};
use crate::wire::{
    op, parse_bay_config, BayFeatures, BayStatus, DeviceFeature, EdidProfile, MxrSignalType,
    Opcode, RcAction, RcKey, RcType, PROTOCOL_VERSION, V2IP_PORT_VIDEO,
};
use std::net::Ipv4Addr;

use crate::testing::{bay_config_rec, field, hello_payload, poisoned, stream_rec, uid_n};

use super::Harness;

/// A matrix with two inputs and one amplified output.
fn bay_state(n: u8) -> Harness {
    let mut h = Harness::new(n);
    h.hello(0x2F, "FF88", "HD0001", DeviceFeature::VIDEO_ROUTING);
    let mut cfg = bay_config_rec(
        1,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    cfg.extend(bay_config_rec(
        2,
        1,
        0,
        "Output 1",
        "TV",
        BayStatus::NONE,
        BayFeatures::HDMI_OUT | BayFeatures::AUDIO_AMP_OUT,
    ));
    cfg.extend(bay_config_rec(
        3,
        0,
        1,
        "Input 2",
        "Blu-ray",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    ));
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    h
}

/// A remote-control key or action frame is read at the width its length says.
///
/// The bay id widened from one byte to two at protocol 6, but these opcodes'
/// table entries predate that and were never raised, so both forms go out
/// stamped 0x01 and the stamp cannot tell them apart. Every case below is fed
/// at that stamp, which is what a real device sends: a decoder selecting on
/// the stamp reads every one of them as the narrow form.
#[test]
fn an_action_names_what_the_unit_performs() {
    let mut h = bay_state(126);
    for (wire, action) in [
        (0u8, RcAction::POWER_TOGGLE),
        (1, RcAction::POWER_ON),
        (2, RcAction::POWER_OFF),
        (3, RcAction::VOLUME_UP),
        (4, RcAction::VOLUME_DOWN),
        (5, RcAction::VOLUME_MUTE),
    ] {
        h.feed_proto(op::RC_ACTION, 0x01, &[1, 0, wire, 0]);
        assert!(
            h.saw(|e| matches!(e, Event::ActionReceived { action: a, .. } if *a == action)),
            "{wire} did not read as {action:?}"
        );
    }
}

#[test]
fn a_key_or_action_frame_is_read_at_the_width_its_length_says() {
    let mut h = bay_state(126);

    // Four bytes: a u16 bay and a u16 value. The value is above 255 so that a
    // one-byte read of it cannot pass, and the bay is 1 so that the narrow
    // and wide reads of the bay agree - this case is about the value.
    h.feed_proto(op::RC_KEY, 0x01, &[1, 0, 0x00, 0x05]);
    assert!(
        h.saw(|e| matches!(e, Event::KeyPressed { key, .. } if *key == RcKey::from_wire(0x0500))),
        "a wide key was truncated to its low byte"
    );
    h.feed_proto(op::RC_ACTION, 0x01, &[1, 0, 0x00, 0x05]);
    assert!(
        h.saw(
            |e| matches!(e, Event::ActionReceived { action, .. } if *action
                == RcAction::from_wire(0x0500))
        ),
        "a wide action was truncated to its low byte"
    );

    // Three bytes: a u8 bay, and the value one byte earlier.
    h.feed_proto(op::RC_KEY, 0x01, &[3, 0x42, 0x00]);
    assert!(
        h.saw(|e| matches!(e, Event::KeyPressed { bay, key }
            if bay.port == 3 && *key == RcKey::from_wire(0x42))),
        "the superseded three-byte form did not decode"
    );
    h.feed_proto(op::RC_ACTION, 0x01, &[3, 0x42, 0x00]);
    assert!(
        h.saw(|e| matches!(e, Event::ActionReceived { bay, action }
            if bay.port == 3 && *action == RcAction::from_wire(0x42))),
        "the superseded three-byte form did not decode"
    );

    // The bay field carries sentinels above 255. Read one byte wide they
    // become 0xFF and 0xFE, which land inside the range of real output ports
    // and name a bay that exists - worse than truncating, because nothing
    // downstream can tell it was invented.
    for sentinel in [0xFFFFu16, 0xFFFE] {
        let mut p = sentinel.to_le_bytes().to_vec();
        p.extend_from_slice(&[0x41, 0x00]);
        h.feed_proto(op::RC_KEY, 0x01, &p);
    }
    assert!(
        !h.saw(|e| matches!(e, Event::KeyPressed { .. })
            && !matches!(e, Event::KeyPressed { bay, .. } if bay.port == 1 || bay.port == 3)),
        "a sentinel bay id decoded as a real port"
    );
}

/// No payload, at any length or stamp, takes a handler out of bounds.
///
/// A frame that does not parse is dropped, which means dropped rather than
/// panicked on: this runs in the receive thread, and a panic there takes the
/// client down over a datagram anybody on the segment can send. Every handler
/// bounds its own reads, but a length gate is easy to write in front of the
/// wrong thing, and the one on `V2IP_STATS` turned out to bound the slicing of
/// the counter blocks as well as the choice of layout - a fact no test saw
/// until it was looked for. This looks for all of them at once.
///
/// The sweep covers every opcode value rather than the declared ones, so an
/// opcode added without a handler is covered on the day it is declared. Three
/// byte patterns, because a poisoned payload and a zeroed one drive a
/// count-carrying field to different places, and an all-ones one drives it as
/// far as it goes.
#[test]
fn no_payload_length_takes_a_handler_out_of_bounds() {
    for opcode in 0u16..=0x60 {
        for stamp in [0x00, 0x11, PROTOCOL_VERSION] {
            // Rebuilt per stamp so a payload that registers something does not
            // change what a later length is read against.
            let mut h = bay_state(131);
            for len in 0..=200usize {
                for fill in [poisoned(len), vec![0u8; len], vec![0xFFu8; len]] {
                    h.events.clear();
                    h.feed_proto(Opcode(opcode), stamp, &fill);
                }
            }
        }
    }
}

/// The volume request has two layouts, and the header protocol is what
/// separates them: below 0x11 the target is a serial, from 0x11 a uid.
#[test]
fn a_volume_request_is_read_at_the_layout_its_stamp_says() {
    let mut h = bay_state(127);
    let sender = h.sender;

    // The superseded form: a serial rather than a uid, and a one-byte bay.
    // Padded to the current form's 24 bytes, so a decoder selecting on the
    // length reads it as the current layout.
    let mut legacy = vec![0u8; 24];
    field(&mut legacy, 0, 16, "HD0001");
    legacy[16..20].copy_from_slice(&[2, 33, 44, 1]);
    h.feed_proto(op::AUDIO_SET_VOLUME, 0x10, &legacy);
    let v = h.bay(2).audio_volume.expect("the old form did not decode");
    assert_eq!((v.volume_left, v.volume_right), (Some(33), Some(44)));
    assert_eq!((v.muted_left, v.muted_right), (Some(true), Some(false)));

    // The current form, for the paired direction: the two layouts put the
    // volume at different offsets, so a test on one alone would pass for a
    // decoder that had them the wrong way round.
    let mut current = sender.as_bytes().to_vec();
    current.extend_from_slice(&[2, 0, 55, 66, 2, 0, 0, 0]);
    h.feed_proto(op::AUDIO_SET_VOLUME, 0x11, &current);
    let v = h
        .bay(2)
        .audio_volume
        .expect("the current form did not decode");
    assert_eq!((v.volume_left, v.volume_right), (Some(55), Some(66)));
    assert_eq!((v.muted_left, v.muted_right), (Some(false), Some(true)));

    // A unit takes the current form only with its tail padding, so one that
    // stops at the mute byte changes nothing there and nothing here.
    let mut unpadded = sender.as_bytes().to_vec();
    unpadded.extend_from_slice(&[2, 0, 77, 88, 1]);
    h.feed_proto(op::AUDIO_SET_VOLUME, 0x11, &unpadded);
    let v = h.bay(2).audio_volume.expect("no volume");
    assert_eq!((v.volume_left, v.volume_right), (Some(55), Some(66)));

    // Nor does it take the old form without its mute byte.
    h.feed_proto(op::AUDIO_SET_VOLUME, 0x10, &legacy[..19]);
    let v = h.bay(2).audio_volume.expect("no volume");
    assert_eq!((v.volume_left, v.volume_right), (Some(55), Some(66)));
}

/// A volume request names the bay it is for, and a controller is not it.
#[test]
fn a_volume_request_lands_on_the_bay_it_names() {
    let mut h = bay_state(129);
    let target = h.sender;
    let controller = uid_n(200);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x28, "Ctrl", "CTRL0001", "4.8.0", DeviceFeature::MANAGER),
    );

    // The frame every fixture here had the sender address itself, which is the
    // one shape that cannot tell the two uids apart. A controller owns no bay
    // the request could be about, so filing under the sender loses the setting
    // entirely rather than putting it somewhere visible.
    let mut current = target.as_bytes().to_vec();
    current.extend_from_slice(&[2, 0, 55, 66, 2, 0, 0, 0]);
    h.feed_as(controller, op::AUDIO_SET_VOLUME, &current);

    let v = h
        .bay(2)
        .audio_volume
        .expect("the addressed bay never saw the request");
    assert_eq!((v.volume_left, v.volume_right), (Some(55), Some(66)));
    assert_eq!((v.muted_left, v.muted_right), (Some(false), Some(true)));

    // The superseded form names its target by serial rather than by uid, and
    // resolves to the same bay.
    let mut legacy = vec![0u8; 20];
    field(&mut legacy, 0, 16, "HD0001");
    legacy[16..].copy_from_slice(&[2, 33, 44, 1]);
    h.feed_full(
        controller,
        op::AUDIO_SET_VOLUME,
        0x10,
        &legacy,
        std::time::Instant::now(),
    );
    let v = h.bay(2).audio_volume.expect("no volume");
    assert_eq!((v.volume_left, v.volume_right), (Some(33), Some(44)));
}

/// The value that means "leave this alone" is not a volume and not a mute.
///
/// A sender changing only the volume writes it into the mute byte. Read as a
/// bitmask it sets both channel bits, which says the opposite of what was
/// sent: a bay reported fully muted by a request that was declining to touch
/// mute at all.
#[test]
fn the_unchanged_value_is_not_read_as_a_setting() {
    let mut h = bay_state(128);
    let sender = h.sender;
    let vol = |bytes: &[u8; 8]| {
        let mut p = sender.as_bytes().to_vec();
        p.extend_from_slice(bytes);
        p
    };

    // Leave the bay unmuted. Muting it first would not do: "both channels
    // muted" is exactly what the unchanged value decodes to when it is read as
    // a bitmask, so the assertion below would hold whether or not the value
    // was understood.
    h.feed(op::AUDIO_SET_VOLUME, &vol(&[2, 0, 20, 20, 0, 0, 0, 0]));
    assert_eq!(
        h.bay(2).audio_volume.expect("no volume").muted(),
        Some(false)
    );

    h.feed(
        op::AUDIO_SET_VOLUME,
        &vol(&[2, 0, 70, 70, VOLUME_UNCHANGED, 0, 0, 0]),
    );
    let v = h.bay(2).audio_volume.expect("no volume");
    // The volume it did carry is applied, so this is not a frame being dropped.
    assert_eq!((v.volume_left, v.volume_right), (Some(70), Some(70)));
    // And the mute it declined to name is the one that was already there.
    assert_eq!(
        v.muted(),
        Some(false),
        "the unchanged value was read as a mute state"
    );

    // The paired direction: a frame that does name a mute state moves it, so
    // the assertion above is not one that would hold for a decoder ignoring
    // the mute byte altogether.
    h.feed(op::AUDIO_SET_VOLUME, &vol(&[2, 0, 70, 70, 3, 0, 0, 0]));
    assert_eq!(
        h.bay(2).audio_volume.expect("no volume").muted(),
        Some(true)
    );

    // The same value in a volume field is outside the percentage range and
    // drops out with it, leaving the volume that was there rather than 255.
    h.feed(
        op::AUDIO_SET_VOLUME,
        &vol(&[2, 0, VOLUME_UNCHANGED, VOLUME_UNCHANGED, 0, 0, 0, 0]),
    );
    let v = h.bay(2).audio_volume.expect("no volume");
    assert_eq!((v.volume_left, v.volume_right), (Some(70), Some(70)));
    assert_eq!(v.muted(), Some(false), "this frame did name a mute state");
}

/// The long form of a connect frame, composed from the documented layout: a field at a neighbour's offset or width reads a different value.
fn p8_connect(port: u8, connected: u8) -> Vec<u8> {
    let mut p = poisoned(96);
    p[0] = port;
    p[1] = connected;
    for (at, s) in [
        (4, "Pulse-Eight"),
        (20, "PROAMP8"),
        (37, "P8SN00001234"),
        (53, "1.4.2"),
    ] {
        p[at..at + 16].fill(0);
        p[at..at + s.len()].copy_from_slice(s.as_bytes());
    }
    p[36] = 7;
    p[72..76].copy_from_slice(&1i32.to_le_bytes());
    p[76..80].copy_from_slice(&3i32.to_le_bytes());
    p[80] = 1;
    p[81] = 0;
    p[84..88].copy_from_slice(&[10, 66, 0, 150]);
    p[88..92].copy_from_slice(&[255, 255, 254, 0]);
    p[92..96].copy_from_slice(&[10, 66, 0, 1]);
    p
}

#[test]
fn a_long_connect_frame_names_the_pulse_eight_device_on_the_bay_until_a_short_or_disconnect_one() {
    let mut h = bay_state(111);
    h.feed(op::DEV_CONNECT, &p8_connect(2, 1));
    assert_eq!(
        h.bay(2).p8_device,
        Some(P8ModelInfo {
            vendor: "Pulse-Eight".into(),
            model: "PROAMP8".into(),
            board_rev: 7,
            serial: "P8SN00001234".into(),
            version: "1.4.2".into(),
            remote_mode: 1,
            remote_bay: 3,
            loopback: true,
            hdmi: false,
            ip: Ipv4Addr::new(10, 66, 0, 150),
            mask: Ipv4Addr::new(255, 255, 254, 0),
            gateway: Ipv4Addr::new(10, 66, 0, 1),
        })
    );
    assert_eq!(h.bay(1).p8_device, None, "port 2 only");
    let mut short = p8_connect(2, 1);
    short.truncate(95);
    h.feed(op::DEV_CONNECT, &short);
    assert_eq!(h.bay(2).p8_device, None, "a frame too short to hold it");
    h.feed(op::DEV_CONNECT, &p8_connect(2, 1));
    h.feed(op::DEV_CONNECT, &p8_connect(2, 0));
    assert_eq!(h.bay(2).p8_device, None, "disconnected");
}

/// A unit tests these flags for truth, so 2 is as true as 1.
#[test]
fn a_flag_other_than_0_or_1_is_true() {
    let mut h = bay_state(112);
    h.feed(op::DEV_CONNECT, &[2, 2]);
    assert_eq!(h.bay(2).hpd_detected, Some(true));
    h.feed(op::DEV_POWER_CHANGE, &[2, 2]);
    assert_eq!(h.bay(2).power_status, Some(PowerStatus::On));

    let mut cables = vec![0u8; 88];
    cables[2] = 1 << 1;
    (cables[40], cables[52]) = (1, 2);
    let pairs = crate::rx::network::parse_modern(&cables)
        .expect("a report")
        .cable_status;
    let normal: Vec<bool> = pairs.iter().map(|p| p.polarity).collect();
    assert_eq!(normal, [true, true, false, false]);
}

/// Composed from the layout rather than captured, as is the one after it: they
/// show what is read, not what an older device sends.
#[test]
fn an_old_signal_report_has_its_text_to_the_end() {
    let mut h = bay_state(113);
    h.feed(op::DEV_SIGNAL_OLD, b"\x01\x021080p60 \xE9");
    assert_eq!(h.bay(1).signal_detected, Some(true));
    assert_eq!(h.bay(1).signal_type.as_deref(), Some("1080p60 é"));

    let before = (h.bay(2).signal_detected, h.bay(2).hpd_detected);
    h.feed(op::DEV_SIGNAL_OLD, b"\x02\x012160p30");
    assert_eq!(h.bay(2).signal_type.as_deref(), Some("2160p30"));
    let after = (h.bay(2).signal_detected, h.bay(2).hpd_detected);
    assert_eq!(after, before, "this form is for inputs");

    // Nothing is said by a frame without the flag, or of a text not there.
    h.feed(op::DEV_SIGNAL_OLD, &[1]);
    assert_eq!(h.bay(1).signal_detected, Some(true));
    h.feed(op::DEV_SIGNAL_OLD, &[1, 0]);
    assert_eq!(h.bay(1).signal_detected, Some(false));
    assert_eq!(h.bay(1).signal_type.as_deref(), Some("1080p60 é"));
}

/// The later form ends its text with a NUL and has a signal type behind it.
#[test]
fn an_old_signal_report_with_a_type_tells_of_a_display() {
    let mut h = bay_state(114);
    h.feed(op::DEV_SIGNAL_OLD, b"\x01\x011080p60\0XY");
    assert_eq!(h.bay(1).signal_detected, Some(true));
    assert_eq!(h.bay(1).signal_type.as_deref(), Some("1080p60"));
    assert_ne!(h.bay(2).hpd_detected, Some(true), "port 1 only");

    let before = h.bay(2).signal_detected;
    h.feed(op::DEV_SIGNAL_OLD, b"\x02\x012160p30\0XY");
    assert_eq!(h.bay(2).hpd_detected, Some(true));
    assert_eq!(h.bay(2).signal_detected, before, "a display is no signal");
    assert_eq!(h.bay(2).signal_type.as_deref(), Some("2160p30"));
}

/// A frame that stops before its flag says nothing, rather than "no".
#[test]
fn a_report_without_its_flag_is_ignored() {
    let mut h = bay_state(115);
    h.feed(op::DEV_CONNECT, &[2, 1]);
    h.feed(op::DEV_CONNECT, &[2]);
    assert_eq!(h.bay(2).hpd_detected, Some(true));
    h.feed(op::DEV_POWER_CHANGE, &[2, 1]);
    h.feed(op::DEV_POWER_CHANGE, &[2]);
    assert_eq!(h.bay(2).power_status, Some(PowerStatus::On));
}

#[test]
fn bay_targeted_handlers_reach_the_bay_they_name() {
    let mut h = bay_state(110);
    let sender = h.sender;

    // 0x04 DEV_CONNECT: an input reports signal, an output reports hot-plug.
    // The port and the flag differ and the other bay is asserted untouched, so
    // reading the port one byte over lands on the wrong bay rather than on the
    // same value.
    h.feed(op::DEV_CONNECT, &[2, 1]);
    assert_eq!(
        h.bay(2).hpd_detected,
        Some(true),
        "connect status did not set hot-plug on an output"
    );
    assert_ne!(
        h.bay(1).signal_detected,
        Some(true),
        "connect status for port 2 reached port 1"
    );

    // 0x05 DEV_POWER_CHANGE
    h.feed(op::DEV_POWER_CHANGE, &[2, 1]);
    assert_eq!(h.bay(2).power_status, Some(PowerStatus::On));
    assert_ne!(
        h.bay(1).power_status,
        Some(PowerStatus::On),
        "power change for port 2 reached port 1"
    );

    // 0x27 BAY_HIDE, addressed by uid then a u16 port, padded to 24, and
    // taken from management only
    let mut hide = sender.as_bytes().to_vec();
    hide.extend_from_slice(&[2, 0, 1, 0, 0, 0, 0, 0]);
    h.feed(op::BAY_HIDE, &hide);
    assert_ne!(h.bay(2).hidden, Some(true), "a unit hid a bay of its own");
    let controller = h.controller();
    h.feed_as(controller, op::BAY_HIDE, &hide[..23]);
    assert_ne!(h.bay(2).hidden, Some(true), "a hide short of its padding");
    h.feed_as(controller, op::BAY_HIDE, &hide);
    assert_eq!(h.bay(2).hidden, Some(true));

    // 0x14 AUDIO_SET_VOLUME: uid, u16 port, then volume and mute
    let mut vol = sender.as_bytes().to_vec();
    vol.extend_from_slice(&[2, 0, 40, 45, 0, 0, 0, 0]);
    h.feed(op::AUDIO_SET_VOLUME, &vol);
    let volume = h.bay(2).audio_volume.expect("volume not recorded");
    assert_eq!(
        (volume.volume_left, volume.volume_right),
        (Some(40), Some(45))
    );

    // 0x12 AUDIO_VOLUME_MUTE: the notification form, port as a single byte
    h.feed(op::AUDIO_VOLUME_MUTE, &[2, 55, 60, 0]);
    let volume = h.bay(2).audio_volume.expect("volume not recorded");
    assert_eq!(
        (volume.volume_left, volume.volume_right),
        (Some(55), Some(60))
    );

    // 0x0B RC_KEY and 0x0D RC_ACTION in their four-byte form
    h.feed(op::RC_KEY, &[1, 0, 0x41, 0x00]);
    assert!(h.saw(|e| matches!(e, Event::KeyPressed { key, .. } if *key == RcKey::from_wire(0x41))));
    h.feed(
        op::RC_ACTION,
        &[1, 0, RcAction::POWER_ON.to_wire() as u8, 0],
    );
    assert!(h.saw(
        |e| matches!(e, Event::ActionReceived { action, .. } if *action == RcAction::POWER_ON)
    ));

    // 0x11 AUDIO_CLIP
    h.feed(op::AUDIO_CLIP, &[2, 1]);
    assert!(h.saw(
        |e| matches!(e, Event::AudioClipped { clip, .. } if clip.port == 2 && clip.clip == 1)
    ));

    // 0x39 BAY_STATUS: a u16 port, then mxr_cfg_signal, which is a 14-byte
    // description followed by a 2-byte signal type. The type bytes are
    // non-zero here, so a description read past 14 picks them up.
    let mut st = poisoned(32);
    st[0..2].copy_from_slice(&1u16.to_le_bytes());
    st[2..16].copy_from_slice(b"1080p60 444 8b"); // exactly 14: no terminator
    st[16] = 0x13;
    st[17] = 0x20; // signal type, not part of the description
    st[20..24].copy_from_slice(&BayStatus::SIGNAL_DETECTED.bits().to_le_bytes());
    st[24..28].copy_from_slice(&BayFeatures::HDMI_IN.bits().to_le_bytes());
    h.feed(op::BAY_STATUS, &st);
    assert_eq!(h.bay(1).signal_detected, Some(true));
    assert_eq!(h.bay(1).features, BayFeatures::HDMI_IN);
    assert_eq!(h.bay(1).signal_type.as_deref(), Some("1080p60 444 8b"));

    // The port is two bytes wide, and no bay can sit above 255, so a status
    // frame naming port 257 belongs to no bay at all. Either half of that port
    // read on its own lands on bay 1 and applies this description to it.
    st[0] = 1;
    st[1] = 1;
    st[2..16].copy_from_slice(b"480i60 422 12 ");
    h.feed(op::BAY_STATUS, &st);
    assert_eq!(
        h.bay(1).signal_type.as_deref(),
        Some("1080p60 444 8b"),
        "a status frame for port 257 reached port 1"
    );
}

/// 0x39 BAY_STATUS packs one 32-byte record per bay, so a frame reports every
/// bay it holds rather than the first alone. The padding behind each record's
/// 28 bytes of fields is poisoned, and the middle record names a port no bay
/// sits on, which skips that record without ending the frame.
#[test]
fn a_bay_status_frame_reports_every_bay_it_holds() {
    let mut h = bay_state(117);
    let record = |port: u16, desc: &[u8; 14], status: BayStatus, features: BayFeatures| {
        let mut r = poisoned(32);
        r[0..2].copy_from_slice(&port.to_le_bytes());
        r[2..16].copy_from_slice(desc);
        r[20..24].copy_from_slice(&status.bits().to_le_bytes());
        r[24..28].copy_from_slice(&features.bits().to_le_bytes());
        r
    };
    let mut frame = record(
        1,
        b"1080p60 444 8b",
        BayStatus::SIGNAL_DETECTED,
        BayFeatures::HDMI_IN,
    );
    frame.extend(record(
        9,
        b"480i60 422 12 ",
        BayStatus::SIGNAL_DETECTED,
        BayFeatures::HDMI_IN,
    ));
    frame.extend(record(
        3,
        b"2160p50 420 10",
        BayStatus::SIGNAL_DETECTED,
        BayFeatures::HDMI_IN,
    ));
    h.feed(op::BAY_STATUS, &frame);

    assert_eq!(h.bay(1).signal_type.as_deref(), Some("1080p60 444 8b"));
    assert_eq!(
        h.bay(3).signal_type.as_deref(),
        Some("2160p50 420 10"),
        "a record behind the first was not read"
    );
    assert_eq!(h.bay(3).signal_detected, Some(true));
}

/// A unit with the bays [`route_frame`]s here name: inputs on 6 and 8, an
/// output on 16.
fn route_unit(n: u8) -> Harness {
    let mut h = Harness::new(n);
    h.hello(0x28, "V2IP", "RT0008", DeviceFeature::V2IP_SINK);
    let mut cfg = Vec::new();
    for (port, mode, name, features) in [
        (6, 0, "In 6", BayFeatures::HDMI_IN),
        (8, 0, "In 8", BayFeatures::HDMI_IN),
        (16, 1, "Out 16", BayFeatures::HDMI_OUT),
    ] {
        cfg.extend(bay_config_rec(
            port,
            mode,
            0,
            name,
            name,
            BayStatus::NONE,
            features,
        ));
    }
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    h
}

/// An 0x08 MX_ROUTE as a unit sends it: the sink's port, the video source's
/// twice, a zero byte, then the audio source's, each a little-endian `u16`.
fn route_frame(sink: u16, video: u16, audio: u16) -> Vec<u8> {
    let mut f = Vec::new();
    f.extend_from_slice(&sink.to_le_bytes());
    f.extend_from_slice(&video.to_le_bytes());
    f.extend_from_slice(&video.to_le_bytes());
    f.push(0);
    f.extend_from_slice(&audio.to_le_bytes());
    f
}

/// A local sink switched to source 8, then a split route taking video from 6
/// and audio from 8.
///
/// The split frame is the one that pins anything: packed as bytes rather than
/// u16s, its audio reads 6 instead of 8. Video is not pinned - it equals the
/// selected input in both frames, so a read from 2 or 4 agrees - and neither is
/// any width, since every port here is below 256.
#[test]
fn a_route_decodes_to_the_bays_it_names() {
    for (video, audio) in [(8, 8), (6, 8)] {
        let raw = route_frame(16, video, audio);
        let mut h = route_unit(117);
        h.feed(op::MX_ROUTE, &raw);
        let sink = h.bay(16);
        assert_eq!(sink.video_source.map(|b| b.port), Some(video), "{raw:02X?}");
        assert_eq!(
            sink.effective_audio_source().map(|b| b.port),
            Some(audio),
            "{raw:02X?}"
        );
    }
}

/// A route flagged as made on the output's own unit is reported each time,
/// the same route again included, and after its sources are applied; an
/// unflagged one, one from a unit before the flag, and one for an input are
/// not.
#[test]
fn a_route_made_on_the_unit_is_reported_every_time() {
    let mut h = route_unit(118);
    let own = |h: &super::Harness| {
        h.events
            .iter()
            .filter(|e| matches!(e, Event::OwnRouteReported { bay } if bay.port == 16))
            .count()
    };
    let route = |video: u8, flags: Option<u8>| {
        let mut rt = vec![0x10, 0x00, video, 0x00, video, 0x00, 0x00, 0x08, 0x00];
        rt.extend(flags);
        rt
    };
    h.feed(op::MX_ROUTE, &route(6, Some(1)));
    assert_eq!(own(&h), 1);
    assert_eq!(h.bay(16).video_source.map(|b| b.port), Some(6));
    let at = h
        .events
        .iter()
        .position(|e| matches!(e, Event::OwnRouteReported { .. }))
        .expect("reported");
    let applied = h
        .events
        .iter()
        .position(|e| matches!(e, Event::VideoSourceChanged { .. }))
        .expect("applied");
    assert!(applied < at, "reported before its sources were applied");

    h.feed(op::MX_ROUTE, &route(6, Some(1)));
    assert_eq!(own(&h), 2, "the same route again is reported again");
    for (what, raw) in [
        ("an unflagged route", route(8, Some(0))),
        ("other flags", route(6, Some(0xFE))),
        ("a 9-byte route", route(6, None)),
    ] {
        h.feed(op::MX_ROUTE, &raw);
        assert_eq!(own(&h), 2, "{what} was reported");
    }
    let mut input = route(6, Some(1));
    input[0] = 6;
    h.feed(op::MX_ROUTE, &input);
    assert!(
        !h.events
            .iter()
            .any(|e| matches!(e, Event::OwnRouteReported { bay } if bay.port == 6)),
        "an input was reported"
    );
}

#[test]
fn routing_and_device_handlers() {
    let mut h = bay_state(111);
    let sender = h.sender;

    // 0x08 MX_ROUTE, packed with u16 ports: sink at 0, selected at 2, video at
    // 4, scrambled at 6, audio at 7. Selected is deliberately a different bay
    // from video, so decoding it as the video source is visible.
    let mut rt = poisoned(9);
    rt[0..2].copy_from_slice(&2u16.to_le_bytes()); // sink
    rt[2..4].copy_from_slice(&2u16.to_le_bytes()); // selected: not the shown input
    rt[4..6].copy_from_slice(&1u16.to_le_bytes()); // video
    rt[7..9].copy_from_slice(&3u16.to_le_bytes()); // audio: a different bay again
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).video_source.map(|b| b.port), Some(1));
    assert_eq!(h.bay(2).effective_audio_source().map(|b| b.port), Some(3));

    // 0x15 SYS_TEMPERATURE: a count then that many signed readings, -55
    // for a sensor that failed
    h.feed(op::SYS_TEMPERATURE, &[3, 41, 0xF6, 0xC9]);
    assert_eq!(h.device().temperatures, vec![41, -10, -55]);

    // 0x40 V2IP_TILING addressed at a known device caches as its window
    let mut tl = sender.as_bytes().to_vec();
    tl.resize(24, 0);
    tl[16..18].copy_from_slice(&640u16.to_le_bytes());
    tl[20..22].copy_from_slice(&1920u16.to_le_bytes());
    tl[22..24].copy_from_slice(&1080u16.to_le_bytes());
    h.feed(op::V2IP_TILING, &tl);
    assert!(
        h.device().tiling.is_none(),
        "taken from a unit, not management"
    );
    let controller = h.controller();
    h.feed_as(controller, op::V2IP_TILING, &tl);
    let tiling = h.device().tiling.expect("tiling not recorded");
    assert_eq!(
        (tiling.pos_x, tiling.width, tiling.height),
        (640, 1920, 1080)
    );
}

#[test]
fn command_handlers_reach_their_events() {
    let mut h = bay_state(113);
    let target = uid_n(114);

    h.feed(op::SYS_DISCOVER, &[]);
    h.feed(op::V2IP_DETECT_BAYS, &[]);
    // A unit takes an upgrade only from management.
    let manager = h.controller();
    h.feed_as(manager, op::V2IP_UPGRADE_FPGA, &[]);
    h.feed(op::SYS_MONITORING_PULSE, &[]);
    assert!(h.saw(|e| matches!(e, Event::DiscoverRequest { .. })));
    assert!(h.saw(|e| matches!(e, Event::DetectBaysRequested { .. })));
    assert!(h.saw(|e| matches!(e, Event::UpgradeFpgaRequested { .. })));
    assert!(h.saw(|e| matches!(e, Event::MonitoringPulse { .. })));

    h.feed(op::SYS_REBOOT, target.as_bytes());
    assert!(h.saw(
        |e| matches!(e, Event::RebootRequested { request, .. } if request.target == Some(target))
    ));

    let mut ep = target.as_bytes().to_vec();
    ep.extend_from_slice(&EdidProfile::UHD_4K.to_wire().to_le_bytes());
    ep.resize(24, 0);
    h.feed(op::BAY_EDID_PROFILE, &ep);
    assert!(h.saw(
        |e| matches!(e, Event::EdidProfileChangeRequested { change, .. }
        if change.target == target && change.profile == EdidProfile::UHD_4K)
    ));

    h.feed(op::V2IP_LINK_REMOTE, target.as_bytes());
    assert!(h.saw(|e| matches!(e, Event::V2ipLinkChanged { target: t, .. } if *t == target)));
}

/// A discover carrying a uid asks only that device, so one naming another
/// device is no request to this client. Any other length asks every device.
#[test]
fn a_discover_naming_another_device_is_not_a_request() {
    let mut h = bay_state(115);
    let asked = |h: &Harness| h.saw(|e| matches!(e, Event::DiscoverRequest { .. }));

    h.feed(op::SYS_DISCOVER, uid_n(116).as_bytes());
    assert!(!asked(&h), "a discover naming another device");
    assert!(
        !h.state.hello_requested,
        "answered one naming another device"
    );

    let own = h.state.uid;
    h.feed(op::SYS_DISCOVER, own.as_bytes());
    assert!(asked(&h), "a discover naming this client");
    assert!(
        h.state.hello_requested,
        "a discover is answered with a hello"
    );

    // A discover from a unit not yet heard from is answered too.
    h.state.hello_requested = false;
    h.feed_as(uid_n(117), op::SYS_DISCOVER, &[]);
    assert!(
        h.state.hello_requested,
        "a new unit's discover went unanswered"
    );

    h.events.clear();
    let mut longer = uid_n(116).as_bytes().to_vec();
    longer.push(0);
    h.feed(op::SYS_DISCOVER, &longer);
    assert!(
        asked(&h),
        "a discover that is not exactly a uid asks every device"
    );
}

/// 0x1F V2IP_SOURCE_SWITCH: a sink is told which groups to subscribe to, and
/// the sources are resolved back to the bays advertising those addresses.
#[test]
fn v2ip_source_switch_resolves_the_advertising_bay() {
    let mut h = Harness::new(120);
    let src = h.sender;
    h.hello(0x28, "ONEIP-TX", "TX9", DeviceFeature::V2IP_SOURCE);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            0,
            0,
            "Input 1",
            "Apple TV",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    h.feed(
        op::SYS_BAY_V2IP_SOURCES,
        &stream_rec(src, "239.5.5.1", "239.5.5.2", "239.5.5.3", V2IP_PORT_VIDEO),
    );

    let sink = uid_n(121);
    h.feed_as(
        sink,
        op::SYS_HELLO,
        &hello_payload(0x2F, "ONEIP-RX", "RX9", "4.8.0", DeviceFeature::V2IP_SINK),
    );
    h.feed_as(
        sink,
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

    // Switches come from management, as units take them from no one else.
    let controller = h.controller();
    let mut p = sink.as_bytes().to_vec();
    p.extend_from_slice(&[239, 5, 5, 1]); // video group
    p.extend_from_slice(&[239, 5, 5, 2]); // audio group
    h.feed_as(sink, op::V2IP_SOURCE_SWITCH, &p);
    assert_eq!(
        h.state
            .bay(crate::wire::BayUid::new(sink, 1))
            .and_then(|b| b.video_source),
        None,
        "taken from a unit"
    );
    h.feed_as(controller, op::V2IP_SOURCE_SWITCH, &p);

    let out = h
        .state
        .bay(crate::wire::BayUid::new(sink, 1))
        .expect("sink bay");
    assert_eq!(
        out.video_source.map(|b| b.device),
        Some(src),
        "video source did not resolve to the advertising device"
    );

    // Audio routed apart from the video, by a switch naming no video.
    let other = uid_n(124);
    h.feed_as(
        other,
        op::SYS_HELLO,
        &hello_payload(
            0x28,
            "ONEIP-TX",
            "TX10",
            "4.8.0",
            DeviceFeature::V2IP_SOURCE,
        ),
    );
    h.feed_as(
        other,
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            0,
            0,
            "Input 1",
            "Radio",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    h.feed_as(
        other,
        op::SYS_BAY_V2IP_SOURCES,
        &stream_rec(
            other,
            "239.6.6.1",
            "239.6.6.2",
            "239.6.6.3",
            V2IP_PORT_VIDEO,
        ),
    );
    let mut p = sink.as_bytes().to_vec();
    p.extend_from_slice(&[0, 0, 0, 0]);
    p.extend_from_slice(&[239, 6, 6, 2]);
    h.feed_as(controller, op::V2IP_SOURCE_SWITCH, &p);
    let audio = |h: &Harness| {
        h.state
            .bay(crate::wire::BayUid::new(sink, 1))
            .and_then(|b| b.effective_audio_source())
            .map(|b| b.device)
    };
    assert_eq!(audio(&h), Some(other));
    assert_eq!(
        h.state
            .bay(crate::wire::BayUid::new(sink, 1))
            .and_then(|b| b.video_source)
            .map(|b| b.device),
        Some(src),
        "a switch naming no video moved the video"
    );

    // A switch naming no audio has the audio follow the video again.
    h.events.clear();
    let mut p = sink.as_bytes().to_vec();
    p.extend_from_slice(&[239, 5, 5, 1]);
    p.extend_from_slice(&[0, 0, 0, 0]);
    h.feed_as(controller, op::V2IP_SOURCE_SWITCH, &p);
    assert_eq!(audio(&h), Some(src), "the audio kept its separate route");
    assert!(
        h.saw(
            |e| matches!(e, Event::AudioSourceChanged { source: Some(b), .. }
            if b.device == src)
        ),
        "the audio moved without saying so"
    );
}

/// An output a OneIP reports as showing nothing loses its source.
#[test]
fn a_route_to_nothing_clears_the_source() {
    let mut h = bay_state(125);
    let mut rt = poisoned(9);
    rt[0..2].copy_from_slice(&2u16.to_le_bytes()); // sink
    rt[4..6].copy_from_slice(&1u16.to_le_bytes()); // video
    rt[7..9].copy_from_slice(&0xFFFFu16.to_le_bytes()); // no audio
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).video_source.map(|b| b.port), Some(1));

    h.events.clear();
    rt[4..6].copy_from_slice(&0xFFFEu16.to_le_bytes());
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).video_source, None);
    assert!(h.saw(|e| matches!(e, Event::VideoSourceChanged { source: None, .. })));
    assert!(
        h.saw(|e| matches!(e, Event::AudioSourceChanged { source: None, .. })),
        "audio following the video did not report moving with it"
    );

    // An invalid port is not a route to nothing.
    h.feed(op::MX_ROUTE, &{
        let mut p = rt.clone();
        p[4..6].copy_from_slice(&1u16.to_le_bytes());
        p
    });
    rt[4..6].copy_from_slice(&0xFFFFu16.to_le_bytes());
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).video_source.map(|b| b.port), Some(1));
}

/// Audio a OneIP reports as having no source follows the video again.
#[test]
fn audio_with_no_source_follows_the_video() {
    let mut h = bay_state(126);
    let mut rt = poisoned(9);
    rt[0..2].copy_from_slice(&2u16.to_le_bytes()); // sink
    rt[4..6].copy_from_slice(&1u16.to_le_bytes()); // video
    rt[7..9].copy_from_slice(&3u16.to_le_bytes()); // audio of its own
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).effective_audio_source().map(|b| b.port), Some(3));

    h.events.clear();
    rt[7..9].copy_from_slice(&0xFFFEu16.to_le_bytes());
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).audio_source, None);
    assert_eq!(h.bay(2).effective_audio_source().map(|b| b.port), Some(1));
    assert!(h.saw(|e| matches!(
        e,
        Event::AudioSourceChanged { source: Some(b), .. } if b.port == 1
    )));

    // An invalid port leaves the audio where it is.
    rt[7..9].copy_from_slice(&3u16.to_le_bytes());
    h.feed(op::MX_ROUTE, &rt);
    rt[7..9].copy_from_slice(&0xFFFFu16.to_le_bytes());
    h.feed(op::MX_ROUTE, &rt);
    assert_eq!(h.bay(2).effective_audio_source().map(|b| b.port), Some(3));
}

/// Target 8 routes remote control inside the bay's own device.
#[test]
fn an_internal_remote_control_target_is_named() {
    let mut rec = poisoned(crate::wire::BAY_CONFIG_SIZE);
    rec[4] = 0x80; // high nibble: the remote-control target
    let c = parse_bay_config(&rec).expect("record did not parse");
    assert_eq!(c.rc_type, RcType::INTERNAL);
    assert_eq!(c.rc_type.to_string(), "Internal");
}

/// A unit takes bay configuration only as whole records, and bay status
/// records up to the last whole one.
#[test]
fn bay_records_are_taken_whole() {
    let mut h = Harness::new(144);
    h.hello(0x2F, "FF88", "HD0005", DeviceFeature::VIDEO_ROUTING);
    let mut cfg = bay_config_rec(
        1,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    cfg.push(0);
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    assert!(h.device().bay(1).is_none(), "a frame with a partial record");
    h.feed(op::SYS_BAY_CONFIG, &cfg[..cfg.len() - 1]);
    assert!(h.device().bay(1).is_some());

    let record = |port: u16| {
        let mut st = poisoned(32);
        st[0..2].copy_from_slice(&port.to_le_bytes());
        st[20..24].copy_from_slice(&BayStatus::HIDDEN.bits().to_le_bytes());
        st
    };
    let mut st = record(1);
    st.extend_from_slice(&record(1)[..24]);
    st[52..56].copy_from_slice(&0u32.to_le_bytes()); // the partial one shows nothing
    h.feed(op::BAY_STATUS, &st);
    assert_eq!(h.bay(1).hidden, Some(true), "a partial record was applied");
}

/// A record with an empty name describes no bay: a unit sends one, all zero,
/// for an input it cannot number, and it does not land on port 0.
#[test]
fn a_record_without_a_name_is_dropped() {
    let mut h = Harness::new(142);
    h.hello(0x2F, "FF88", "HD0002", DeviceFeature::VIDEO_ROUTING);
    let mut cfg = bay_config_rec(
        0,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    cfg.extend([0u8; crate::wire::BAY_CONFIG_SIZE]);
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    assert_eq!(h.bay(0).user_name(), "Apple TV");
    assert!(h.bay(0).is_input());
}

/// The record's mode says which way a bay faces, whatever its features say.
#[test]
fn a_bay_faces_the_way_its_record_says() {
    let mut h = Harness::new(143);
    h.hello(0x2F, "FF88", "HD0003", DeviceFeature::VIDEO_ROUTING);
    let mut cfg = bay_config_rec(
        4,
        1,
        0,
        "Output 1",
        "IR only",
        BayStatus::NONE,
        BayFeatures::IR_IN,
    );
    cfg.extend(bay_config_rec(
        5,
        0,
        0,
        "Input 1",
        "",
        BayStatus::NONE,
        BayFeatures::IR_OUT,
    ));
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    assert!(h.bay(4).is_output() && !h.bay(4).is_input());
    assert!(h.bay(5).is_input() && !h.bay(5).is_output());
}

/// The bay descriptor underpins most of the read API - names, ports, sources,
/// EDID profile, remote-control target, status and features all come from this
/// one record. Every field gets a distinct value, so reading any of them at a
/// neighbour's offset changes the result.
#[test]
fn bay_config_decodes_every_field() {
    // Packed: port 0, mode 1, bay 2, a 2-byte union at 3, name 5, user name
    // 21, mxr_cfg_signal 37 (a 14-byte description then a 2-byte type),
    // status 53, features 57. 61 bytes.
    let mut rec = poisoned(crate::wire::BAY_CONFIG_SIZE);
    rec[0] = 7; // port
    rec[1] = 1; // mode: output
    rec[2] = 3; // bay number
    rec[3] = 11; // video source, or the low byte of the EDID/RC union
    rec[4] = 22; // audio source, or its high byte
    rec[5..21].copy_from_slice(b"0123456789ABCDEF"); // fills the field, of which a unit keeps 15
    rec[21..37].copy_from_slice(b"LivingRoomTV1234"); // and so does this
    rec[37..51].copy_from_slice(b"1080p60 444 8b"); // exactly 14: no terminator either
    rec[51..53].copy_from_slice(&0x2013u16.to_le_bytes());
    rec[53..57].copy_from_slice(&BayStatus::HIDDEN.bits().to_le_bytes());
    rec[57..61].copy_from_slice(&BayFeatures::HDMI_OUT.bits().to_le_bytes());

    let c = parse_bay_config(&rec).expect("record did not parse");
    assert_eq!((c.port, c.modenum, c.bay), (7, 1, 3));
    assert_eq!((c.video_source, c.audio_source), (11, 22));
    // The same two bytes are a 12-bit EDID profile and a 4-bit remote-control
    // target on a source bay.
    assert_eq!(
        c.edid_profile,
        EdidProfile::from_wire((22 & 0x0F) << 8 | 11)
    );
    assert_eq!(c.rc_type, RcType::from_wire(1));
    assert_eq!(c.bay_name, "0123456789ABCDE");
    assert_eq!(c.user_name, "LivingRoomTV123");
    // The description stops at 14; the two bytes after it are the signal type.
    assert_eq!(c.signal_type, "1080p60 444 8b");
    assert_eq!(c.signal_mode.svd(), 0x13);
    assert_eq!(c.signal_mode.bpp(), Some(8));
    assert_eq!(c.status, BayStatus::HIDDEN);
    assert_eq!(c.features, BayFeatures::HDMI_OUT);
}

/// The same record reaching a bay through the dispatcher.
#[test]
fn bay_config_reaches_the_bay() {
    let mut h = Harness::new(130);
    h.hello(0x28, "FF88", "BC0001", DeviceFeature::VIDEO_ROUTING);

    let mut rec = bay_config_rec(
        9,
        1,
        2,
        "Output 9",
        "Kitchen",
        BayStatus::HIDDEN,
        BayFeatures::HDMI_OUT,
    );
    rec[37..51].copy_from_slice(b"2160p50 420 10");
    rec[51..53].copy_from_slice(&0x4062u16.to_le_bytes()); // svd 98, bpp index 2 = 10
    h.feed(op::SYS_BAY_CONFIG, &rec);

    let bay = h.bay(9);
    assert_eq!(bay.user_name(), "Kitchen");
    assert_eq!(bay.port_name, "Output 9");
    assert_eq!(bay.hidden, Some(true));
    assert_eq!(bay.features, BayFeatures::HDMI_OUT);
    assert_eq!(bay.signal_type.as_deref(), Some("2160p50 420 10"));
    assert_eq!(bay.signal_mode.svd(), 98);
    assert_eq!(bay.signal_mode.bpp(), Some(10));
    assert_eq!(bay.arc, ArcStatus::Inactive);
    assert_eq!(bay.signal_mode, MxrSignalType::from_wire(0x4062));
}

/// An amplifier with one zone on the given port.
fn amp_state(n: u8, port: u8) -> Harness {
    let mut h = Harness::new(n);
    h.hello(0x28, "ProAmp8", "AMP0001", DeviceFeature::AUDIO_AMPLIFIER);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            port,
            1,
            0,
            "Zone 4",
            "Kitchen",
            BayStatus::NONE,
            BayFeatures::AUDIO_AMP_OUT,
        ),
    );
    h
}

/// Amp zone settings, laid out from the C declaration. Every field gets a
/// distinct value, and the delays exceed 65535 samples - the range a reading
/// that took the two padding bytes as part of the value could not represent.
#[test]
fn amp_zone_settings_decode() {
    let mut h = amp_state(140, 4);
    let sender = h.sender;

    const DELAY_L: u32 = 96_000; // 2s at 48kHz
    const DELAY_R: u32 = 144_000; // 3s
    let mut p = poisoned(56);
    p[0..16].copy_from_slice(sender.as_bytes());
    p[16..18].copy_from_slice(&4u16.to_le_bytes()); // zone
    p[18..22].copy_from_slice(&[200, 201, 12, 220]);
    p[24..28].copy_from_slice(&DELAY_L.to_le_bytes());
    p[28..32].copy_from_slice(&DELAY_R.to_le_bytes());
    p[32..37].copy_from_slice(&[130, 131, 1, 2, 33]);
    p[40..44].copy_from_slice(&900u32.to_le_bytes());
    p[44..49].copy_from_slice(&[120, 121, 122, 123, 124]);
    p[49..54].copy_from_slice(&[140, 141, 142, 143, 144]);
    h.feed(op::AMP_ZONE_SETTINGS, &p);

    let s = h.bay(4).amp_settings.expect("no amp settings");
    assert!(
        h.saw(|e| matches!(e, Event::AmpZoneSettingsChanged { .. })),
        "event did not fire"
    );
    assert_eq!((s.gain_left, s.gain_right), (200, 201));
    assert_eq!((s.volume_min, s.volume_max), (12, 220));
    assert_eq!(
        (s.delay_left, s.delay_right),
        (DELAY_L, DELAY_R),
        "padding read as part of the delay?"
    );
    assert_eq!((s.bass, s.treble), (130, 131));
    assert_eq!((s.bridged, s.power_mode, s.power_level), (1, 2, 33));
    assert_eq!(s.power_timeout, 900);
    assert_eq!(s.eq_left, [120, 121, 122, 123, 124]);
    assert_eq!(s.eq_right, [140, 141, 142, 143, 144]);
}

/// 0x3E: a target uid, then the Dolby mode byte and a flags byte.
#[test]
fn amp_dolby_decode() {
    let mut h = Harness::new(141);
    h.hello(0x28, "ProAmp8", "AMP0002", DeviceFeature::AUDIO_AMPLIFIER);
    let sender = h.sender;

    let mut p = poisoned(24);
    p[0..16].copy_from_slice(sender.as_bytes());
    p[16] = 2; // four-zone Dolby mode
    p[17] = 0x1 | 0x4; // upmix and upmix active; Dolby not detected
    h.feed(op::AMP_DOLBY_STATE, &p);

    let d = h.device().dolby_settings.expect("no dolby settings");
    assert_eq!(d.mode, 2);
    assert!(d.pcm_upmix && !d.dolby_detected && d.pcm_upmix_active);

    // A frame short of the struct changed nothing on the amp, and its flag
    // byte would otherwise fall back to zero and report every flag clear.
    let mut short = poisoned(18);
    short[0..16].copy_from_slice(sender.as_bytes());
    short[16] = 1;
    short[17] = 0x2;
    h.feed(op::AMP_DOLBY_STATE, &short);
    let d = h.device().dolby_settings.expect("no dolby settings");
    assert_eq!(
        d.mode, 2,
        "a frame short of the struct replaced the settings"
    );
}

/// 0x3E flag bit 3 is the volume backup from protocol 0x39. An amplifier
/// sets it only in its own report, which leaves the target zero; it ignores
/// the bit in an addressed request, and below 0x39 the bit is not its.
#[test]
fn amp_volume_backup_is_read_from_a_report_from_0x39() {
    let report = |flags: u8| {
        let mut p = vec![0; 24];
        p[16] = 1;
        p[17] = flags;
        p
    };

    let mut h = Harness::new(143);
    h.hello(0x39, "ProAmp8", "AMP0003", DeviceFeature::AUDIO_AMPLIFIER);
    assert_eq!(h.device().amp_volume_backup, None);
    h.feed(op::AMP_DOLBY_STATE, &report(0x8 | 0x1));
    assert_eq!(h.device().amp_volume_backup, Some(true));
    h.feed(op::AMP_DOLBY_STATE, &report(0x1));
    assert_eq!(h.device().amp_volume_backup, Some(false));

    let mut request = report(0x8);
    request[0..16].copy_from_slice(h.sender.as_bytes());
    h.feed(op::AMP_DOLBY_STATE, &request);
    assert_eq!(
        h.device().amp_volume_backup,
        Some(false),
        "an addressed request set the volume backup"
    );

    let mut h = Harness::new(144);
    h.hello(0x38, "ProAmp8", "AMP0004", DeviceFeature::AUDIO_AMPLIFIER);
    h.feed(op::AMP_DOLBY_STATE, &report(0x8));
    assert_eq!(h.device().amp_volume_backup, None);
}

/// The amp allocates the whole struct and writes through a struct pointer, so
/// the wire image carries the compiler's padding and 2-byte tail. A frame of
/// only the 54 bytes the fields occupy is not one the amp sends.
#[test]
fn amp_zone_settings_require_the_full_struct() {
    let mut h = amp_state(142, 4);
    let sender = h.sender;

    let mut short = poisoned(55);
    short[0..16].copy_from_slice(sender.as_bytes());
    short[16..18].copy_from_slice(&4u16.to_le_bytes());
    short[18] = 200;
    h.feed(op::AMP_ZONE_SETTINGS, &short);
    assert!(h.bay(4).amp_settings.is_none(), "a short frame was decoded");
}

/// An amp leaves the payload target zeroed and identifies itself in the frame
/// header, so the fallback to the sender is the normal path rather than an
/// edge case.
#[test]
fn amp_settings_with_a_zero_target_use_the_sender() {
    let mut h = amp_state(143, 2);

    let mut p = poisoned(56);
    p[0..16].fill(0); // target left zero, as the amp sends it
    p[16..18].copy_from_slice(&2u16.to_le_bytes());
    p[18] = 190;
    p[19] = 191;
    p[24..28].copy_from_slice(&48_000u32.to_le_bytes());
    h.feed(op::AMP_ZONE_SETTINGS, &p);

    let s = h
        .bay(2)
        .amp_settings
        .expect("a zero target should resolve to the sender");
    assert_eq!((s.gain_left, s.delay_left), (190, 48_000));
}

/// A tone byte outside the amp's HTTP bounds still decodes: the mesh receive
/// path copies these through without a range check, so the wire can carry any
/// value and this library reports what arrived rather than what one device's
/// own API would have accepted.
#[test]
fn amp_tone_outside_the_http_bounds_is_not_clamped() {
    let mut h = amp_state(144, 1);
    let sender = h.sender;

    let mut p = poisoned(56);
    p[0..16].copy_from_slice(sender.as_bytes());
    p[16..18].copy_from_slice(&1u16.to_le_bytes());
    p[32] = AMP_TONE_HTTP_MAX + 12; // above what the HTTP API allows
    p[33] = AMP_TONE_HTTP_MIN - 12; // below it
    h.feed(op::AMP_ZONE_SETTINGS, &p);

    let s = h.bay(1).amp_settings.expect("no amp settings");
    assert_eq!(
        (s.bass, s.treble),
        (AMP_TONE_HTTP_MAX + 12, AMP_TONE_HTTP_MIN - 12),
        "tone should be reported unclamped"
    );
}

/// The 0x22 layout reorders the struct and is the only form this decodes: the
/// three older ones are extensions of each other and are read elsewhere.
#[test]
fn network_status_layouts() {
    use crate::rx::network::parse_modern;
    use crate::types::MacAddress;
    use std::net::Ipv4Addr;

    // The later 0x22 form: name at 4, MAC at 21.
    let mut late = poisoned(144);
    late[0..2].copy_from_slice(&4u16.to_le_bytes());
    late[2..4].copy_from_slice(&((1u16 << 3) | (1 << 6)).to_le_bytes()); // igmp + uplink
    field(&mut late, 4, 17, "UTP PoE+");
    late[21..27].copy_from_slice(&[0x02, 0x00, 0x00, 0x00, 0x00, 0x28]);
    late[28..32].copy_from_slice(&[192, 0, 2, 28]);
    late[32..36].copy_from_slice(&[192, 0, 2, 254]);

    let s = parse_modern(&late).expect("late form did not parse");
    assert_eq!((s.port, s.name.as_str()), (4, "UTP PoE+"));
    assert_eq!(
        s.mac_address,
        Some(MacAddress([0x02, 0x00, 0x00, 0x00, 0x00, 0x28]))
    );
    assert_eq!(s.ip, Some(Ipv4Addr::new(192, 0, 2, 28)));
    assert_eq!(s.querier, Some(Ipv4Addr::new(192, 0, 2, 254)));
    let mut no_querier = late.clone();
    no_querier[32..36].fill(0);
    let s = parse_modern(&no_querier).expect("did not parse");
    assert_eq!(s.querier, None, "0.0.0.0 is no querier");

    // A payload whose feature word runs past a byte is still this layout:
    // the field was widened so it could, and nothing about a set high byte
    // makes a report older.
    let mut wide_features = late.clone();
    wide_features[3] = 0x01;
    let s = parse_modern(&wide_features).expect("a wide feature word did not parse");
    assert_eq!(
        (s.port, s.name.as_str()),
        (4, "UTP PoE+"),
        "a set high byte on the feature word moved the fields"
    );
}

/// The feature word marks the uplink at bit 6, and the status word's third
/// byte marks a link carrying video at bit 4, next to the speed and duplex.
#[test]
fn network_status_reads_the_uplink_and_video_link_bits() {
    use crate::rx::network::parse_modern;

    let mut p = poisoned(144);
    p[0..2].copy_from_slice(&3u16.to_le_bytes());
    p[2..4].copy_from_slice(&(1u16 << 6).to_le_bytes());
    p[38] = 4 | (1 << 3) | (1 << 4);
    let s = parse_modern(&p).expect("did not parse");
    assert!(s.uplink, "the uplink bit");
    assert!(s.video_link, "the video link bit");
    assert_eq!(s.link_speed, crate::wire::UtpLinkSpeed::SPEED_1G);

    p[2..4].copy_from_slice(&(1u16 << 4).to_le_bytes());
    p[38] = 4 | (1 << 3) | (1 << 5);
    let s = parse_modern(&p).expect("did not parse");
    assert!(!s.uplink, "an internal port");
    assert!(!s.video_link, "a neighbouring bit");
}

/// The legacy struct grew by appending, so a field only exists from the version
/// that added it, and each form is measured at its own size.
///
/// The sizes are what this pins: a device stamping 0x12 sends 144 bytes and one
/// stamping 0x06 sends 136, so a single floor set at the largest form drops
/// every report older than the newest. Each frame here is the length its own
/// stamp produces rather than a buffer long enough for all three.
#[test]
fn network_status_legacy_gating() {
    use crate::rx::network::parse_legacy;
    use std::net::Ipv4Addr;

    let fill = |len: usize| {
        let mut d = poisoned(len);
        field(&mut d, 112, 16, "UTP PoE+");
        if len >= 140 {
            d[132..136].copy_from_slice(&[192, 0, 2, 28]);
            d[136..140].copy_from_slice(&[192, 0, 2, 254]);
        }
        if len >= 152 {
            d[140..146].copy_from_slice(&[0x02, 0x00, 0x00, 0x00, 0x00, 0x28]);
        }
        d
    };

    let s = parse_legacy(&fill(152), 0x21).expect("0x21 form did not parse");
    assert_eq!(s.name, "UTP PoE+");
    assert_eq!(s.ip, Some(Ipv4Addr::new(192, 0, 2, 28)));
    assert!(s.mac_address.is_some());

    // At 0x12 the struct ends before the MAC, so the frame is eight bytes
    // shorter and offset 140 is not part of it.
    let s = parse_legacy(&fill(144), 0x12).expect("0x12 form did not parse");
    assert_eq!(
        s.ip,
        Some(Ipv4Addr::new(192, 0, 2, 28)),
        "0x12 should still carry an address"
    );
    assert_eq!(s.mac_address, None, "0x12 predates the MAC");

    // At 0x06 there are no addresses either, and the frame is shorter again.
    let s = parse_legacy(&fill(136), 0x06).expect("0x06 form did not parse");
    assert_eq!((s.ip, s.querier, s.mac_address), (None, None, None));
    assert_eq!(s.name, "UTP PoE+");

    // A form measured against the next one up is refused outright.
    assert!(
        parse_legacy(&fill(144), 0x21).is_none(),
        "a 0x12-length frame passed the 0x21 floor"
    );
}

/// A 0x4B a mesh controller sends: the IANA name in a 48-byte field, then
/// the POSIX rule in a 64-byte one.
fn time_zone_frame() -> Vec<u8> {
    let mut f = vec![0; 112];
    field(&mut f, 0, 48, "Europe/Amsterdam");
    field(&mut f, 48, 64, "<+01>-1<+02>,M3.5.0,M10.5.0/3");
    f
}

/// The time zone a controller announces is read field by field, and a repeat
/// of the same one is not a change.
#[test]
fn a_time_zone_reads_as_the_controller_announced_it() {
    let mut h = Harness::new(139);
    h.hello(0x2A, "ONEIP", "TZ0001", DeviceFeature::V2IP_SINK);
    let frame = time_zone_frame();
    assert_eq!(frame.len(), 112);
    h.feed(op::TIME_ZONE, &frame);
    h.feed(op::TIME_ZONE, &frame);

    let tz = h.device().time_zone.clone().expect("no time zone was read");
    assert_eq!(tz.zone, "Europe/Amsterdam");
    assert_eq!(tz.rule, "<+01>-1<+02>,M3.5.0,M10.5.0/3");
    let changes = h
        .events
        .iter()
        .filter(|e| matches!(e, Event::TimeZoneChanged { .. }))
        .count();
    assert_eq!(changes, 1, "a repeat was reported as a change");

    h.feed(op::TIME_ZONE, &frame[..111]);
    assert_eq!(h.device().time_zone, Some(tz), "a short frame was read");
}

/// A controller that has no time zone announces an empty one, and that
/// replaces the zone it announced before.
#[test]
fn an_empty_time_zone_replaces_the_announced_one() {
    let mut h = Harness::new(141);
    h.hello(0x2B, "ONEIP", "TZ0002", DeviceFeature::V2IP_SINK);
    h.feed(op::TIME_ZONE, &time_zone_frame());
    h.feed(op::TIME_ZONE, &[0; 112]);

    assert_eq!(h.device().time_zone, Some(TimeZone::default()));
    let changes = h
        .events
        .iter()
        .filter(|e| matches!(e, Event::TimeZoneChanged { .. }))
        .count();
    assert_eq!(changes, 2, "clearing the zone was not reported");
}

/// A 0x4D a mesh controller sends: seconds since 1970 as a little-endian u32.
#[test]
fn a_time_reads_as_seconds_since_1970() {
    let mut h = Harness::new(140);
    h.hello(0x2A, "ONEIP", "TM0001", DeviceFeature::V2IP_SINK);
    h.feed(op::TIME, &[0x67, 0x45, 0x23, 0x71]);
    assert_eq!(h.device().clock.map(|(utc, _)| utc), Some(0x7123_4567));

    h.feed(op::TIME, &[0xFF, 0x45, 0x23]);
    assert_eq!(
        h.device().clock.map(|(utc, _)| utc),
        Some(0x7123_4567),
        "a short frame was read"
    );
}

/// A `BAY_CONTENT` report: the input's port as a little-endian `u16`, then
/// each field as a NUL-terminated key and value.
fn content_report(port: u16, fields: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut p = port.to_le_bytes().to_vec();
    for (key, value) in fields {
        p.extend_from_slice(key);
        p.push(0);
        p.extend_from_slice(value);
        p.push(0);
    }
    p
}

/// The content of an input, as `(key, value)` pairs.
fn content_of(h: &Harness, port: u16) -> Vec<(String, String)> {
    h.bay(port)
        .content
        .iter()
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect()
}

fn pairs(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// An input's content is read in the order its unit sends it, onto the port
/// the frame names, and a change is announced once.
#[test]
fn bay_content_is_read_in_order_onto_its_port() {
    let mut h = bay_state(140);
    let report = content_report(3, &[(b"name", b"BBC One"), (b"number", b"101")]);
    h.feed(op::BAY_CONTENT, &report);

    let expected = pairs(&[("name", "BBC One"), ("number", "101")]);
    assert_eq!(content_of(&h, 3), expected);
    assert!(content_of(&h, 1).is_empty());
    let changed = |h: &Harness| {
        h.events
            .iter()
            .filter(|e| matches!(e, Event::ContentChanged { bay, .. } if bay.port == 3))
            .count()
    };
    assert_eq!(changed(&h), 1);

    h.feed(op::BAY_CONTENT, &report);
    assert_eq!(changed(&h), 1, "an unchanged report was announced");

    // The port's high byte is part of it: 0x0103 is not input 3.
    h.feed(
        op::BAY_CONTENT,
        &content_report(0x0103, &[(b"name", b"ITV")]),
    );
    assert_eq!(content_of(&h, 3), expected);

    // A report with no fields withdraws what the input showed.
    h.feed(op::BAY_CONTENT, &content_report(3, &[]));
    assert!(content_of(&h, 3).is_empty());
    assert_eq!(changed(&h), 2);

    // Too short to name a port.
    h.feed(op::BAY_CONTENT, &[3]);
    assert!(content_of(&h, 3).is_empty());

    // No unit has content for a port of 12 or above.
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            12,
            0,
            12,
            "Input 13",
            "",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    h.feed(op::BAY_CONTENT, &content_report(12, &[(b"name", b"ITV")]));
    assert!(content_of(&h, 12).is_empty());
}

/// A field is cleaned as a receiving unit cleans it, dropped only when that
/// leaves nothing or repeats a key, and the rest of the report is still read.
#[test]
fn bay_content_is_cleaned_as_a_unit_cleans_it() {
    let mut h = bay_state(141);
    let v = |n: usize, tail: &[u8]| [vec![b'v'; n], tail.to_vec()].concat();
    let (long_key, long, cut2, cut3, cut4, whole) = (
        [b'K'; 32],
        v(300, b""),
        v(254, "\u{e9}".as_bytes()),
        v(253, "\u{20ac}".as_bytes()),
        v(252, "\u{1f600}".as_bytes()),
        v(253, "\u{e9}".as_bytes()),
    );
    let mut report = content_report(
        1,
        &[
            (b"name", b"BBC One"),
            (b"", b"no key"),
            (b"empty", b""),
            (b"name", b"duplicate"),
            (b"na me", b"the same key once cleaned"),
            (b"\"\\", b"a key of nothing allowed"),
            (b"ctl", b"a\tb\"c\\d\x7F"),
            (&long_key, b"long key"),
            (b"long", &long),
            (b"cut2", &cut2),
            (b"cut3", &cut3),
            (b"cut4", &cut4),
            (b"whole", &whole),
            (b"bad", b"a\xFFb"),
            (b"stray", b"\x80\x80x"),
            (b"overlong", b"\xC0\xAFy"),
            (b"surrogate", b"\xED\xA0\x80z"),
            (b"short", b"\xE2\x82w"),
            (b"none", b"\xFF\xFE"),
            (b"latin1", b"Entr\xE9e"),
            (b"c1", b"\xC2\x85\x85"),
            (b"sub_id-2", b"kept"),
        ],
    );
    report.extend_from_slice(b"cut\0short");
    h.feed(op::BAY_CONTENT, &report);

    let utf8 = |b: Vec<u8>| String::from_utf8(b).expect("a test value");
    let key31 = "K".repeat(31);
    let expected = [
        ("name", "BBC One".to_owned()),
        ("ctl", "ab\"c\\d".to_owned()),
        (key31.as_str(), "long key".to_owned()),
        ("long", "v".repeat(255)),
        ("cut2", utf8(cut2.clone())),
        ("cut3", format!("{}?", "v".repeat(253))),
        ("cut4", format!("{}?", "v".repeat(252))),
        ("whole", utf8(whole.clone())),
        // A byte that starts no valid UTF-8 character is Latin-1, and a C1
        // control is dropped.
        ("bad", "a\u{ff}b".to_owned()),
        ("stray", "x".to_owned()),
        ("overlong", "\u{c0}\u{af}y".to_owned()),
        ("surrogate", "\u{ed}\u{a0}z".to_owned()),
        ("short", "\u{e2}w".to_owned()),
        ("none", "\u{ff}\u{fe}".to_owned()),
        ("latin1", "Entr\u{e9}e".to_owned()),
        ("sub_id-2", "kept".to_owned()),
    ];
    let expected: Vec<(&str, &str)> = expected.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_eq!(content_of(&h, 1), pairs(&expected));
}

/// A device that lost its settings reports its bays' default names and
/// hidden flags; the ones held stay until the bit clears, while a bay first
/// heard then takes what it is sent.
#[test]
fn a_bay_keeps_its_name_and_hidden_flag_while_settings_are_lost() {
    let mut h = Harness::new(145);
    h.hello(0x2F, "FF88", "HD0006", DeviceFeature::VIDEO_ROUTING);
    let cfg = |port: u8, name: &str, status: BayStatus| {
        bay_config_rec(port, 0, 0, "Input 1", name, status, BayFeatures::HDMI_IN)
    };
    h.feed(op::SYS_BAY_CONFIG, &cfg(1, "Apple TV", BayStatus::HIDDEN));
    assert_eq!(h.bay(1).user_name(), "Apple TV");
    assert_eq!(h.bay(1).hidden, Some(true));

    h.feed(
        op::SYS_BAY_CONFIG,
        &cfg(1, "Input 1", BayStatus::SETTINGS_LOST),
    );
    assert_eq!(h.bay(1).user_name(), "Apple TV", "a default name taken");
    assert_eq!(h.bay(1).hidden, Some(true), "a default hidden flag taken");
    let mut st = poisoned(32);
    st[0..2].copy_from_slice(&1u16.to_le_bytes());
    st[20..24].copy_from_slice(&BayStatus::SETTINGS_LOST.bits().to_le_bytes());
    h.feed(op::BAY_STATUS, &st);
    assert_eq!(h.bay(1).hidden, Some(true), "a status word's default taken");

    h.feed(
        op::SYS_BAY_CONFIG,
        &cfg(2, "Blu-ray", BayStatus::SETTINGS_LOST),
    );
    assert_eq!(h.bay(2).user_name(), "Blu-ray", "a new bay took no name");

    h.feed(op::SYS_BAY_CONFIG, &cfg(1, "Input 1", BayStatus::NONE));
    assert_eq!(h.bay(1).user_name(), "Input 1", "the bit cleared");
    assert_eq!(h.bay(1).hidden, Some(false));
}
