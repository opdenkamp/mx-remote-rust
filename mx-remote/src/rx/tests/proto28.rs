// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Decodes that protocol 0x28 pinned down: the per-field merge rules of the
//! OneIP device configuration, the paged reports, and the signal report.

use std::net::Ipv4Addr;
use std::time::Duration;

use crate::types::{
    BayVideoDetails, StreamKind, V2ipStreamSource, SCALING_FLAG_AUTO_SCALING,
    SCALING_FLAG_MODE_VALID, SCALING_FLAG_OPTIONS_VALID,
};
use crate::wire::{
    cstr, op, BayFeatures, BayStatus, DeviceFeature, MxrSignalType, BAY_CONFIG_SIZE, V2IP_DSCP_SET,
    V2IP_PORT_VIDEO,
};

use crate::state::CONFIG_GRACE;
use crate::testing::{bay_config_rec, hello_payload, link_rec, poisoned, stream_rec, uid_n, Cfg};

use super::Harness;

fn dscp(value: u8) -> u8 {
    V2IP_DSCP_SET | value
}

/// What an amplifier announces, which is what makes `is_amp` true and so puts
/// the device behind the link-configuration gate.
fn amp_features() -> DeviceFeature {
    DeviceFeature::AUDIO_ROUTING | DeviceFeature::VOLUME_CONTROL | DeviceFeature::AUDIO_AMPLIFIER
}

/// A OneIP source list of `count` records, short enough to be sent bare.
fn stream_rec_page(count: u8) -> Vec<u8> {
    let mut page = Vec::new();
    for n in 0..count {
        page.extend(stream_rec(
            uid_n(n),
            "239.9.1.1",
            "239.9.1.2",
            "239.9.1.3",
            V2IP_PORT_VIDEO,
        ));
    }
    page
}

fn v2ip_device(n: u8) -> Harness {
    let mut h = Harness::new(n);
    h.hello(0x28, "ONEIP-TX", "TX0001", DeviceFeature::V2IP_SOURCE);
    h
}

fn ip(s: &str) -> Ipv4Addr {
    s.parse().expect("test address")
}

#[test]
fn device_config_carries_dscp_and_rate() {
    let mut h = v2ip_device(20);
    let sender = h.sender;

    let mut full = Cfg::addresses(sender, "239.1.2.3");
    full.rate = 40;
    full.dscp_video = dscp(34);
    full.dscp_audio = dscp(46);
    full.dscp_anc = dscp(0);
    h.feed(op::V2IP_DEVICE_CFG, &full.bytes());

    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(details.tx_rate, Some(40));
    assert!(details.dscp.is_complete());
    // DSCP 0 is a legal marking: the set bit, not the value, says present.
    assert_eq!(
        (details.dscp.video, details.dscp.audio, details.dscp.anc),
        (Some(34), Some(46), Some(0))
    );

    // An address-only write: zeroed rate and DSCP bytes, which must leave the
    // cached rate and marking alone rather than clearing them.
    h.feed(
        op::V2IP_DEVICE_CFG,
        &Cfg::addresses(sender, "239.9.9.9").bytes(),
    );

    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(details.video.ip, ip("239.9.9.9"));
    assert_eq!(
        details.tx_rate,
        Some(40),
        "an address-only write cleared the rate"
    );
    assert!(details.dscp.is_complete());
    assert_eq!(details.dscp.audio, Some(46));

    // A marking for the video stream alone is not kept: a unit keeps the
    // three only together.
    let mut video_only = Cfg::addresses(sender, "239.9.9.9");
    video_only.dscp_video = dscp(10);
    h.feed(op::V2IP_DEVICE_CFG, &video_only.bytes());
    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(
        (details.dscp.video, details.dscp.audio),
        (Some(34), Some(46))
    );
}

#[test]
fn a_rate_only_write_keeps_the_addresses() {
    let mut h = v2ip_device(21);
    let sender = h.sender;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &Cfg::addresses(sender, "239.1.2.3").bytes(),
    );

    // A rate-only write zeroes every address block; the peer keeps the ones it
    // already had, so reporting 0.0.0.0 here would be wrong.
    let rate_only = Cfg {
        uid: sender,
        rate: 40,
        ..Cfg::default()
    };
    h.feed(op::V2IP_DEVICE_CFG, &rate_only.bytes());

    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(details.video.ip, ip("239.1.2.3"));
    assert_eq!(details.anc.ip, ip("239.1.2.3"));
    assert_eq!(details.tx_rate, Some(40));
}

#[test]
fn stream_source_validity() {
    let cases = [
        (
            "multicast with port",
            ip("239.1.2.3"),
            V2IP_PORT_VIDEO,
            true,
        ),
        ("unicast", ip("10.8.8.9"), V2IP_PORT_VIDEO, false),
        ("multicast, port 0", ip("239.1.2.3"), 0, false),
        ("zero", Ipv4Addr::UNSPECIFIED, 0, false),
    ];
    for (name, addr, port, want) in cases {
        let source = V2ipStreamSource {
            kind: StreamKind::Video,
            ip: addr,
            port,
        };
        assert_eq!(source.is_valid(), want, "{name}");
    }
}

#[test]
fn device_config_rejects_unusable_addresses() {
    let mut h = v2ip_device(22);
    let sender = h.sender;
    h.feed(
        op::V2IP_DEVICE_CFG,
        &Cfg::addresses(sender, "239.1.2.3").bytes(),
    );

    // A unicast video address fails the firmware's stream check, so the whole
    // source block is dropped rather than half-applied.
    let mut unicast = Cfg::addresses(sender, "239.4.5.6");
    unicast.video_ip = "10.8.8.9";
    h.feed(op::V2IP_DEVICE_CFG, &unicast.bytes());
    assert_eq!(
        h.device().v2ip_details.expect("no details").anc.ip,
        ip("239.1.2.3")
    );

    // So does a multicast address with no port.
    let mut no_port = Cfg::addresses(sender, "239.4.5.6");
    no_port.anc_port = 0;
    h.feed(op::V2IP_DEVICE_CFG, &no_port.bytes());
    assert_eq!(
        h.device().v2ip_details.expect("no details").video.ip,
        ip("239.1.2.3")
    );
}

#[test]
fn scaling_merges_per_field() {
    // A sender announcing that it initialises the frame, without which none
    // of its scaling is read.
    let mut h = Harness::new(23);
    h.hello(
        0x2F,
        "ONEIP-RX",
        "RX0001",
        DeviceFeature::V2IP_SINK | DeviceFeature::CONFIG_INITIALISED,
    );
    let sender = h.sender;

    let mut both = Cfg::addresses(sender, "239.1.2.3");
    both.mode = 16;
    both.refresh = 60;
    both.flags = SCALING_FLAG_MODE_VALID | SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING;
    h.feed(op::V2IP_DEVICE_CFG, &both.bytes());

    // Writes from a controller, which is what writes a part of the scaling;
    // its own announcement is what makes its scaling fields count.
    let controller = uid_n(24);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &crate::testing::hello_payload(
            0x2F,
            "Ctrl",
            "CTRL0023",
            "4.8.0",
            DeviceFeature::MANAGER | DeviceFeature::CONFIG_INITIALISED,
        ),
    );

    // An options-only write carries no mode, so the peer keeps its resolution.
    let options_only = Cfg {
        uid: sender,
        flags: SCALING_FLAG_OPTIONS_VALID,
        ..Cfg::default()
    };
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &options_only.bytes());

    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(scaling.mode.svd(), 16);
    assert_eq!(scaling.refresh, 60);
    // The options branch replaces the whole options bit, so this does clear
    // auto-scaling.
    assert_eq!(scaling.flags & SCALING_FLAG_AUTO_SCALING, 0);

    // A mode-only write leaves the options alone.
    let mode_only = Cfg {
        uid: sender,
        mode: 31,
        refresh: 50,
        flags: SCALING_FLAG_MODE_VALID,
        ..Cfg::default()
    };
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &mode_only.bytes());

    let scaling = h.device().v2ip_details.expect("no details").scaling;
    assert_eq!(scaling.mode.svd(), 31);
    assert_eq!(scaling.refresh, 50);
    assert_ne!(scaling.flags & SCALING_FLAG_OPTIONS_VALID, 0);
}

#[test]
fn undefined_scaling_flag_bits_are_dropped() {
    let mut h = v2ip_device(28);
    let sender = h.sender;

    // Only three bits of this byte are defined. Firmware that does not
    // initialise the frame builds it over an uninitialised stack local, so the
    // rest is noise and must not reach the cache even on a first report.
    let mut noisy = Cfg::addresses(sender, "239.1.2.3");
    noisy.flags = 0xFF;
    h.feed(op::V2IP_DEVICE_CFG, &noisy.bytes());

    let flags = h.device().v2ip_details.expect("no details").scaling.flags;
    assert_eq!(
        flags & !(SCALING_FLAG_MODE_VALID | SCALING_FLAG_OPTIONS_VALID | SCALING_FLAG_AUTO_SCALING),
        0,
        "undefined flag bits reached the cache: {flags:#04x}"
    );
}

#[test]
fn a_partial_dscp_is_no_marking() {
    let mut h = v2ip_device(24);
    let sender = h.sender;

    // Firmware stores all three bytes behind the video byte's set bit, but
    // applies a marking only when all three carry one.
    let mut c = Cfg::addresses(sender, "239.1.2.3");
    c.dscp_video = dscp(34);
    c.dscp_audio = dscp(46);
    h.feed(op::V2IP_DEVICE_CFG, &c.bytes());

    let dscp = h.device().v2ip_details.expect("no details").dscp;
    assert!(!dscp.is_complete());
    assert_eq!(dscp.anc, None);
}

#[test]
fn bay_config_pages_merge() {
    let mut h = Harness::new(22);
    h.hello(0x28, "FF88", "PG0001", DeviceFeature::VIDEO_ROUTING);

    // A device splits its bays across frames sized against the payload it can
    // send; the second page must not displace the first.
    let mut page = bay_config_rec(
        1,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    page.extend(bay_config_rec(
        2,
        0,
        1,
        "Input 2",
        "Blu-ray",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    ));
    h.feed(op::SYS_BAY_CONFIG, &page);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            3,
            1,
            0,
            "Output 1",
            "TV",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );

    for port in [1, 2, 3] {
        assert!(
            h.device().bay(port).is_some(),
            "bay on port {port} missing after a paged config"
        );
    }
}

#[test]
fn link_pages_merge() {
    let mut h = Harness::new(23);
    h.hello(0x28, "FF88", "PG0002", DeviceFeature::VIDEO_ROUTING);
    let mut cfg = bay_config_rec(
        1,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    for (port, name) in [(2u8, "Output 1"), (3, "Output 2")] {
        cfg.extend(bay_config_rec(
            port,
            1,
            0,
            name,
            "TV",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ));
    }
    h.feed(op::SYS_BAY_CONFIG, &cfg);

    // The first page carries two records, so a stride read at anything but the
    // record width shifts the second one's fields; the second page is what
    // proves the first is not replaced.
    let mut page = link_rec(1, "AMP00001", "Zone 1", 0);
    page.extend(link_rec(2, "AMP00001", "Zone 2", 0));
    h.feed(op::SYS_LINKS, &page);
    h.feed(op::SYS_LINKS, &link_rec(3, "AMP00001", "Zone 3", 0));

    let sender = h.sender;
    for (port, want) in [(1u16, "Zone 1"), (2, "Zone 2"), (3, "Zone 3")] {
        let key = h
            .state
            .link_key(crate::wire::BayUid::new(sender, port))
            .expect("no link key");
        let link = h
            .state
            .links
            .get(key)
            .expect("link lost after a second page");
        assert_eq!(link.linked_bay, want, "port {port}");
    }
}

/// A bay that owns no link record does not hold the configuration open.
///
/// A link record describes one of the sender's own ports, and most of a OneIP
/// device's bays are proxies for streams that live on other devices. The
/// fourteen-bay transceiver below reports two records, for its local input and
/// its local output, and that is its whole list.
#[test]
fn a_bay_with_no_link_record_of_its_own_still_completes_the_list() {
    let mut h = Harness::new(28);
    h.hello(
        0x28,
        "ONEIP-TRX",
        "PG0003",
        DeviceFeature::V2IP_SOURCE | DeviceFeature::V2IP_SINK,
    );

    // One local input and one local output, then twelve bays standing for
    // streams on other devices.
    let mut cfg = bay_config_rec(
        0,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    cfg.extend(bay_config_rec(
        1,
        1,
        0,
        "Output 1",
        "TV",
        BayStatus::NONE,
        BayFeatures::HDMI_OUT,
    ));
    for port in 2u8..14 {
        cfg.extend(bay_config_rec(
            port,
            0,
            0,
            "Remote",
            "Elsewhere",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ));
    }
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    h.feed(op::SYS_BAY_V2IP_SOURCES, &stream_rec_page(14));

    let mut page = link_rec(0, "AMP00001", "Zone 1", 0);
    page.extend(link_rec(1, "AMP00001", "Zone 2", 0));
    h.feed(op::SYS_LINKS, &page);
    assert!(
        h.complete(),
        "twelve bays that own no record were waited for"
    );
}

/// A list cut to one payload is the whole of what the device reports.
///
/// A device with more records than fit in a page sends what fits and no second
/// page, so the last bays never account for themselves: the eighteen-bay
/// amplifier below reports seventeen records and stops.
#[test]
fn a_cut_link_list_completes_the_configuration() {
    let mut h = Harness::new(29);
    h.hello(0x28, "ProAmp8", "PG0004", amp_features());

    let mut cfg = Vec::new();
    for port in 1u8..=18 {
        cfg.extend(bay_config_rec(
            port,
            1,
            0,
            "Zone",
            "Hall",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ));
    }
    h.feed(op::SYS_BAY_CONFIG, &cfg);

    let mut page = Vec::new();
    for port in 1u8..=17 {
        page.extend(link_rec(port, "AMP00001", "Zone", 0));
    }
    h.feed(op::SYS_LINKS, &page);
    assert!(
        h.complete(),
        "the bay left out of a cut list held the configuration open"
    );
}

/// Waiting for the links ends; waiting for the bays does not.
///
/// What a device withholds reaches a caller as what it does not have, so a wait
/// with no end reports no fault - it removes the device. A link is safe to stop
/// waiting for because an unreported one reads as no link, which is what a link
/// coming up later looks like anyway. A bay is not: a caller names things after
/// one and persists the name, so a bay arriving after completion has already
/// been named for a placeholder.
#[test]
fn the_links_stop_being_waited_for_and_the_bays_never_do() {
    let mut h = Harness::new(30);
    h.hello(0x28, "ProAmp8", "PG0005", amp_features());
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            1,
            0,
            "Zone 1",
            "Hall",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    assert!(
        !h.complete(),
        "inside the window the links are still awaited"
    );

    h.age(CONFIG_GRACE + Duration::from_secs(1));
    assert!(h.complete(), "past the window they are not");

    // The same window, against a device that has sent no bays at all.
    let mut h = Harness::new(31);
    h.hello(0x28, "ProAmp8", "PG0006", amp_features());
    h.age(CONFIG_GRACE + Duration::from_secs(1));
    assert!(
        !h.complete(),
        "the window stood in for the primary bay list"
    );
}

/// Another hello does not restart the window.
///
/// A device announces itself every few seconds, so a window measured from the
/// last hello is one that never closes and a device withholding its links stays
/// undescribed for as long as the client runs.
#[test]
fn the_window_is_not_restarted_by_another_hello() {
    let mut h = Harness::new(33);
    h.hello(0x28, "ProAmp8", "PG0008", amp_features());
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            1,
            0,
            "Zone 1",
            "Hall",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    h.age(CONFIG_GRACE + Duration::from_secs(1));
    assert!(h.complete());

    h.hello(0x28, "ProAmp8", "PG0008", amp_features());
    assert!(
        h.complete(),
        "the announcement the device keeps sending reopened the window"
    );
}

/// A page naming only bays this client has not seen still reports the list.
///
/// The record is dropped, as a device drops the same frame, and the sender
/// re-sends. What the page establishes is that the device answered at all,
/// which is the whole of what the link configuration can establish: most of a
/// OneIP device's bays own no record either way.
#[test]
fn a_page_of_unknown_bays_still_reports_the_link_configuration() {
    let mut h = Harness::new(34);
    h.hello(0x28, "ProAmp8", "PG0009", amp_features());

    // Before any bay is known, so every record in it names an unknown bay.
    h.feed(op::SYS_LINKS, &link_rec(7, "AMP00001", "Zone 7", 0));
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            1,
            1,
            0,
            "Zone 1",
            "Hall",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    assert!(
        h.complete(),
        "a page whose records landed nowhere was not counted as the list"
    );
}

/// Nor does the window stand in for a OneIP device's source list.
#[test]
fn the_window_does_not_release_the_v2ip_source_list() {
    let mut h = Harness::new(32);
    h.hello(
        0x28,
        "ONEIP-TRX",
        "PG0007",
        DeviceFeature::V2IP_SOURCE | DeviceFeature::V2IP_SINK,
    );
    let mut cfg = bay_config_rec(
        0,
        0,
        0,
        "Input 1",
        "Apple TV",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    );
    cfg.extend(bay_config_rec(
        1,
        1,
        0,
        "Output 1",
        "TV",
        BayStatus::NONE,
        BayFeatures::HDMI_OUT,
    ));
    h.feed(op::SYS_BAY_CONFIG, &cfg);
    h.age(CONFIG_GRACE + Duration::from_secs(1));
    assert!(!h.complete(), "the source list was not waited for");

    h.feed(op::SYS_BAY_V2IP_SOURCES, &stream_rec_page(2));
    assert!(h.complete());
}

#[test]
fn a_name_filling_its_field_stops_at_the_field_edge() {
    let mut h = Harness::new(24);

    // A 16-character name fills the field with no room for a terminator;
    // reading it must stop at the edge, not run into the serial that follows.
    let full = "0123456789ABCDEF";
    h.hello(0x28, full, "SN0001", DeviceFeature::VIDEO_ROUTING);

    assert_eq!(h.device().name(), full);
    assert_eq!(h.device().serial(), "SN0001");
}

#[test]
fn a_byte_past_ascii_is_its_latin1_character() {
    assert_eq!(cstr(b"Zone \xff1"), "Zone \u{ff}1");
    assert_eq!(
        cstr(&[0u8; 16]),
        "",
        "an all-NUL field should decode to the empty string"
    );
}

#[test]
fn signal_status_decodes_the_video_and_bay_blocks() {
    let mut h = Harness::new(25);
    h.hello(0x28, "ONEIP-RX", "SS0001", DeviceFeature::VIDEO_ROUTING);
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

    let mut p = poisoned(112);
    p[2] = 1 << 1; // support flags: the stream block is valid
    p[40] = 16; // video svd
    p[41] = 0; // colour space: RGB
    p[42] = 8; // colour depth
               // The frame rate is a u16 at offset 8 of the video block, so a rate above
               // 255Hz must not wrap into the low byte.
    p[48..50].copy_from_slice(&300u16.to_le_bytes());
    p[50..54].copy_from_slice(&594_000_000u32.to_le_bytes()); // TMDS clock
    p[100..102].copy_from_slice(&2u16.to_le_bytes()); // reporting port
    p[102..106].copy_from_slice(&BayStatus::SIGNAL_DETECTED.bits().to_le_bytes());
    // mxr_signal_type: svd 16, colour 1, bpp index 2 (ten bits)
    p[106] = 16;
    p[107] = 1 | (2 << 5);
    p[108..112].copy_from_slice(&148_500_000u32.to_le_bytes());
    h.feed(op::BAY_SIGNAL_STATUS, &p);

    let d = h.bay(2).signal_details.expect("no signal details");
    assert_eq!(d.frame_rate, 300.0);
    assert_eq!(d.tmds_clock, 594_000_000);
    assert_eq!(d.clock_rate, 148_500_000);
    assert!(d.status.has(BayStatus::SIGNAL_DETECTED));
    assert_eq!(d.scaling.svd(), 16);
    assert_eq!(d.scaling.colour_space(), 1);
    // The depth is an index, not a bit count: 2 stands for 10.
    assert_eq!(d.scaling.bpp(), Some(10));
    assert!(d.scaling.is_set());
}

/// A caller names the signal from its parts, so they are read where the description is built from.
#[test]
fn signal_status_hands_over_the_signal_s_mode_size_and_flags() {
    let mut h = Harness::new(26);
    h.hello(0x28, "ONEIP-TX", "SS0002", DeviceFeature::VIDEO_ROUTING);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            0,
            0,
            0,
            "Input 1",
            "Player",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    let report = |support: u8, flags: u8, svd: u8| {
        let mut p = poisoned(112);
        p[2] = support;
        p[3] = flags;
        p[40] = svd;
        p[41] = 3;
        p[42] = 10;
        p[48..50].copy_from_slice(&50u16.to_le_bytes());
        p[58..60].copy_from_slice(&1680u16.to_le_bytes());
        p[68..70].copy_from_slice(&1050u16.to_le_bytes());
        p[100..102].copy_from_slice(&0u16.to_le_bytes());
        p
    };
    let detected_valid = 0b11;
    let interlaced_hdr = (1 << 1) | (1 << 4);

    h.feed(
        op::BAY_SIGNAL_STATUS,
        &report(detected_valid, interlaced_hdr, 20),
    );
    let video = h.bay(0).signal_details.and_then(|d| d.video);
    assert_eq!(
        video,
        Some(BayVideoDetails {
            svd: 20,
            width: 1920,
            height: 1080,
            colour: 3,
            bpp: 10,
            interlaced: true,
            hdr: true,
        })
    );

    h.feed(op::BAY_SIGNAL_STATUS, &report(detected_valid, 1 << 4, 0));
    let video = h.bay(0).signal_details.and_then(|d| d.video);
    assert_eq!(
        video.map(|v| (v.svd, v.width, v.height, v.interlaced, v.hdr)),
        Some((0, 1680, 1050, false, true)),
        "no mode: the measured size"
    );

    h.feed(op::BAY_SIGNAL_STATUS, &report(1, 0, 16));
    assert_eq!(
        h.bay(0).signal_details.and_then(|d| d.video),
        None,
        "detected but not valid"
    );
}

/// A mode's CTA-861 timing: the horizontal total, active, front porch, back
/// porch and sync, then the same five vertically.
struct Timing {
    h: [u16; 5],
    v: [u16; 5],
}

/// 1920x1080p60, CTA-861 mode 16.
const MODE_16: Timing = Timing {
    h: [2200, 1920, 88, 148, 44],
    v: [1125, 1080, 4, 36, 5],
};

/// 3840x2160p60, CTA-861 mode 97.
const MODE_97: Timing = Timing {
    h: [4400, 3840, 176, 296, 88],
    v: [2250, 2160, 8, 72, 10],
};

/// A signal report in the layout a OneIP unit sends, made up: a detected,
/// valid stream at 59.94 Hz with its audio infoframe and 48 kHz two-channel
/// L-PCM, in mode `svd` of colour space `colour` at 8 bpp, timed as `timing`
/// at `tmds` Hz, from the bay on `port` with status `status`, scaling word
/// `scaling` and clock `clock`.
#[allow(clippy::too_many_arguments)]
fn signal_report(
    port: u16,
    svd: u8,
    colour: u8,
    tmds: u32,
    timing: &Timing,
    status: u32,
    scaling: u16,
    clock: u32,
) -> [u8; 112] {
    let mut p = [0u8; 112];
    p[0] = 0x01;
    p[2] = 0xFF; // every block claimed
    p[3] = 0x08 | 0x20; // non-integer clock
    p[24] = 0x01;
    p[25] = 0x01; // infoframe: coding type 0, two channels
    p[34] = 1; // L-PCM
    p[35] = 2;
    p[36..40].copy_from_slice(&48_000u32.to_le_bytes());
    p[40] = svd;
    p[41] = colour;
    p[42] = 8;
    p[48..50].copy_from_slice(&60u16.to_le_bytes());
    p[50..54].copy_from_slice(&tmds.to_le_bytes());
    for (i, v) in timing.h.iter().chain(&timing.v).enumerate() {
        p[56 + 2 * i..58 + 2 * i].copy_from_slice(&v.to_le_bytes());
    }
    p[100..102].copy_from_slice(&port.to_le_bytes());
    p[102..106].copy_from_slice(&status.to_le_bytes());
    p[106..108].copy_from_slice(&scaling.to_le_bytes());
    p[108..112].copy_from_slice(&clock.to_le_bytes());
    p
}

/// The input bay's report: 1080p60 in RGB, no scaling, at the mode's
/// 148.5 MHz.
fn input_report() -> [u8; 112] {
    signal_report(0, 16, 1, 148_500_000, &MODE_16, 0x0081_0188, 0, 148_500_000)
}

/// The output bay's report: 2160p60 in 4:2:0 at 594 MHz, a display driven,
/// no scaling stamped with bpp index 5, at a 297 MHz clock.
fn output_report() -> [u8; 112] {
    signal_report(
        16,
        97,
        3,
        594_000_000,
        &MODE_97,
        0x0081_0198,
        0xA000,
        297_000_000,
    )
}

/// A unit with the two bays the reports name: an input on port 0 and an
/// output on port 16.
fn two_bay_unit() -> Harness {
    let mut h = Harness::new(27);
    h.hello(0x28, "ONEIP", "SR0001", DeviceFeature::V2IP_SOURCE);
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            0,
            0,
            0,
            "Input 1",
            "Apple TV",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
    );
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            16,
            1,
            0,
            "Output 1",
            "TV",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    h
}

#[test]
fn an_input_report_decodes_to_the_mode_it_names() {
    let mut h = two_bay_unit();
    h.feed(op::BAY_SIGNAL_STATUS, &input_report());

    let d = h.bay(0).signal_details.expect("no signal details");
    // CTA-861 mode 16 is 1920x1080p60, whose pixel clock is 148.5MHz. The
    // clock is read from the video block and the mode from the bay block, so
    // the pair agreeing is what pins both.
    assert_eq!(d.tmds_clock, 148_500_000);
    // Sent as 60 with the non-integer-clock flag set, never as a fraction.
    assert_eq!(d.frame_rate, 59.94);
    assert_eq!(d.status, BayStatus::from_bits(0x0081_0188));
    assert!(d.status.has(BayStatus::SIGNAL_DETECTED));
    // Hot-plug detect is asserted by a display, so an input bay never reports
    // it. Read as an ordinal rather than a bitmask, 0x00810188 names nothing.
    assert!(!d.status.has(BayStatus::HPD_DETECTED));

    let audio = d.audio.expect("no audio block");
    assert_eq!(audio.format, 1); // L-PCM
    assert_eq!(audio.channels, 2);
    assert_eq!(audio.sample_rate, 48_000);
    assert_eq!(audio.coding, Some(0));

    // An input bay scales nothing, and says so with a plain zero.
    assert!(!d.scaling.is_set());
}

/// Compressed audio leaves the stream's channel count at zero, and the
/// infoframe's count stands in for it. Without an infoframe there is none.
#[test]
fn an_iec61937_report_takes_its_channels_from_the_infoframe() {
    let mut h = two_bay_unit();
    let mut report = input_report();
    report[24 + 1] = 0x05; // infoframe: coding type 0, channel count 6
    report[24 + 10] = 3; // IEC 61937
    report[24 + 11] = 0; // no stream channel count
    h.feed(op::BAY_SIGNAL_STATUS, &report);
    let audio = h
        .bay(0)
        .signal_details
        .and_then(|d| d.audio)
        .expect("no audio block");
    assert_eq!((audio.format, audio.channels), (3, 6));

    report[2] &= !(1 << 4); // the infoframe support flag
    h.feed(op::BAY_SIGNAL_STATUS, &report);
    let audio = h
        .bay(0)
        .signal_details
        .and_then(|d| d.audio)
        .expect("no audio block");
    assert_eq!(audio.channels, 0, "no infoframe to stand in");
}

#[test]
fn an_output_report_decodes_to_the_mode_it_names() {
    let mut h = two_bay_unit();
    h.feed(op::BAY_SIGNAL_STATUS, &output_report());

    let d = h.bay(16).signal_details.expect("no signal details");
    // Mode 97 is 3840x2160p60 at 594MHz.
    assert_eq!(d.tmds_clock, 594_000_000);
    assert_eq!(d.frame_rate, 59.94);
    assert_eq!(d.clock_rate, 297_000_000);
    assert_eq!(d.status, BayStatus::from_bits(0x0081_0198));
    // A display plugged in and being driven: the pair that separates "nothing
    // plugged in" from "no picture".
    assert!(d.status.has(BayStatus::HPD_DETECTED));
    assert!(d.status.has(BayStatus::SIGNAL_DETECTED));

    let audio = d.audio.expect("no audio block");
    assert_eq!(audio.format, 1);
    assert_eq!(audio.channels, 2);
    assert_eq!(audio.sample_rate, 48_000);

    // Nothing configured, said the other way: the word is zeroed and stamped
    // with the bpp index that names no depth.
    assert_eq!(d.scaling.bpp_index(), 5);
    assert!(!d.scaling.is_set());
    // The bay the report is filed under comes from the bay block, not from the
    // frame: the input bay this unit also has must not have moved.
    assert!(h.bay(0).signal_details.is_none());
}

/// A bay with nothing on it is described the way firmware describes one.
///
/// A device sends its own signal description in its bay configuration and this
/// library builds one from a signal report; both land in the same field, so a
/// second spelling would show a caller two states where there is one.
#[test]
fn a_bay_with_no_signal_is_described_as_firmware_describes_it() {
    let mut h = two_bay_unit();
    let mut p = input_report();
    p[2] &= !(1 << 1); // a stream that is detected but not valid
    h.feed(op::BAY_SIGNAL_STATUS, &p);
    assert_eq!(h.bay(0).signal_type.as_deref(), Some("invalid signal"));

    p[2] &= !1; // no stream at all
    p[102] &= !(1 << 3); // and the bay's status says so
    h.feed(op::BAY_SIGNAL_STATUS, &p);
    assert_eq!(h.bay(0).signal_type.as_deref(), Some("no signal"));
    assert_eq!(h.bay(0).signal_detected, Some(false));
}

#[test]
fn a_report_without_the_audio_bit_carries_no_audio() {
    let mut h = two_bay_unit();
    let mut p = input_report();
    // Support flags with the audio block and the infoframe both unclaimed.
    p[2] &= !((1 << 4) | (1 << 5));
    h.feed(op::BAY_SIGNAL_STATUS, &p);

    let d = h.bay(0).signal_details.expect("no signal details");
    assert!(d.audio.is_none(), "the block was not claimed");
}

#[test]
fn a_source_sending_no_infoframe_claims_no_coding() {
    let mut h = two_bay_unit();
    let mut p = input_report();
    // The audio block stays claimed; only the infoframe bit goes.
    p[2] &= !(1 << 4);
    h.feed(op::BAY_SIGNAL_STATUS, &p);

    let audio = h
        .bay(0)
        .signal_details
        .expect("details")
        .audio
        .expect("audio");
    // The rest of the block is still read.
    assert_eq!(audio.sample_rate, 48_000);
    // Zero is a coding type a source can claim, so "did not say" is not it.
    assert_eq!(audio.coding, None);
}

#[test]
fn a_short_signal_report_is_dropped() {
    let mut h = Harness::new(26);
    h.hello(0x28, "ONEIP-RX", "SS0002", DeviceFeature::VIDEO_ROUTING);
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

    // The bay block naming the reporting bay is not there, so the report
    // cannot be attributed to a bay at all.
    h.feed(op::BAY_SIGNAL_STATUS, &[0u8; 68]);
    assert!(
        h.bay(2).signal_details.is_none(),
        "a short report was decoded"
    );
}

#[test]
fn the_unset_depth_sentinel_is_not_a_depth() {
    let unset = MxrSignalType::from_wire(5 << 13);
    assert!(!unset.is_set());
    assert_eq!(unset.to_string(), "unset");
    for (index, want) in [(1u16, 8u8), (2, 10), (3, 12), (4, 16)] {
        let signal = MxrSignalType::from_wire(index << 13);
        assert_eq!(signal.bpp(), Some(want), "depth index {index}");
    }
    // Index 0 is the firmware's "no depth", which is not a depth of zero.
    assert_eq!(MxrSignalType::from_wire(0).bpp(), None);
}

#[test]
fn every_amp_opcode_stamps_under_the_amp_cap() {
    // A ProAmp8 caps at 0x22 and drops any frame stamped above its own cap, so
    // the opcodes it handles must stay under it.
    for opcode in [
        op::SYS_HELLO,
        op::SYS_DISCOVER,
        op::RC_SETTINGS,
        op::V2IP_DEVICE_CFG,
        op::V2IP_MANUAL_SRC_SWITCH,
        op::AUDIO_SET_VOLUME,
        op::AMP_ZONE_SETTINGS,
        op::AMP_DOLBY_STATE,
    ] {
        let stamped = crate::wire::protocol_for(opcode);
        assert!(
            stamped <= 0x22,
            "opcode {:#04x} stamps {stamped:#04x}",
            opcode.0
        );
    }
    assert_eq!(crate::wire::protocol_for(op::V2IP_VIDEO_WALL), 0x28);
}

#[test]
fn a_datagram_longer_or_shorter_than_its_header_says_is_dropped() {
    // A unit takes a datagram only when it is exactly as long as its header
    // says, so one carrying more yields nothing, not even its declared part.
    let mut h = Harness::new(27);
    h.hello(0x28, "FF88", "PB0001", DeviceFeature::VIDEO_ROUTING);

    let mut data = super::datagram(
        h.sender,
        op::SYS_BAY_CONFIG,
        0x01,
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
    // A second record beyond what the header declares.
    data.extend(bay_config_rec(
        2,
        0,
        1,
        "Input 2",
        "Blu-ray",
        BayStatus::NONE,
        BayFeatures::HDMI_IN,
    ));
    let events = crate::rx::process_frame(&mut h.state, &data, None, std::time::Instant::now());
    h.events.extend(events);

    assert!(h.device().bay(1).is_none(), "a padded datagram was read");
    assert!(h.device().bay(2).is_none());

    // Nor one cut short of what it declares.
    let whole = super::datagram(
        h.sender,
        op::SYS_BAY_CONFIG,
        0x01,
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
    let events = crate::rx::process_frame(
        &mut h.state,
        &whole[..whole.len() - 1],
        None,
        std::time::Instant::now(),
    );
    h.events.extend(events);
    assert!(h.device().bay(1).is_none(), "a truncated datagram was read");
    let events = crate::rx::process_frame(&mut h.state, &whole, None, std::time::Instant::now());
    h.events.extend(events);
    assert!(h.device().bay(1).is_some());
    assert_eq!(BAY_CONFIG_SIZE, 61);
}

/// A configuration a management client writes for another device belongs to
/// that device.
///
/// The payload names its subject in the first sixteen bytes, and every receiver
/// on the network resolves it from there: equal to the sender it is a device
/// describing itself, and different it is a write for the device it names. A
/// receiver that read the sender instead would file a controller's write to a
/// transceiver against the controller, leaving the transceiver's record as it
/// was and the controller's describing hardware it is not.
#[test]
fn a_managed_write_lands_on_the_device_it_names() {
    let mut h = v2ip_device(30);
    let sink = h.sender;
    let controller = uid_n(31);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(0x28, "Ctrl", "CTRL0001", "4.8.0", DeviceFeature::MANAGER),
    );

    let mut cfg = Cfg::addresses(sink, "239.1.2.3");
    cfg.rate = 40;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes());

    let named = h
        .state
        .device(sink)
        .expect("the device the write names is not registered")
        .v2ip_details
        .expect("the write did not reach the device it names");
    assert_eq!(named.tx_rate, Some(40));
    assert_eq!(named.video.ip, ip("239.1.2.3"));

    assert!(
        h.state
            .device(controller)
            .expect("the controller is not registered")
            .v2ip_details
            .is_none(),
        "the write was filed against the sender rather than its subject"
    );
}

/// A device describing itself is still read as its own.
///
/// The subject and the sender are the same uid on every report a device sends
/// about itself, which is the case the network is mostly made of. Resolving by
/// subject has to leave it alone.
#[test]
fn a_device_describing_itself_is_read_as_its_own() {
    let mut h = v2ip_device(32);
    let sender = h.sender;

    let mut cfg = Cfg::addresses(sender, "239.4.5.6");
    cfg.rate = 30;
    h.feed(op::V2IP_DEVICE_CFG, &cfg.bytes());

    let details = h.device().v2ip_details.expect("no details");
    assert_eq!(details.tx_rate, Some(30));
    assert_eq!(details.video.ip, ip("239.4.5.6"));
}

/// A device that is not management cannot write another device's configuration.
///
/// A receiver takes a write for a third party only from a sender it treats as
/// management, so a record moved on any other sender's say-so is a record this
/// client holds and the network does not.
#[test]
fn a_write_for_another_device_from_an_ordinary_peer_is_dropped() {
    let mut h = v2ip_device(33);
    let sink = h.sender;
    let peer = uid_n(34);
    h.feed_as(
        peer,
        op::SYS_HELLO,
        &hello_payload(0x28, "OneIP", "TX0002", "4.8.0", DeviceFeature::V2IP_SOURCE),
    );

    let mut cfg = Cfg::addresses(sink, "239.7.8.9");
    cfg.rate = 40;
    h.feed_as(peer, op::V2IP_DEVICE_CFG, &cfg.bytes());

    assert!(
        h.state
            .device(sink)
            .expect("the named device is not registered")
            .v2ip_details
            .is_none(),
        "a peer with no management standing moved another device's record"
    );
    assert!(
        h.state
            .device(peer)
            .expect("the peer is not registered")
            .v2ip_details
            .is_none(),
        "the write was filed against the sender"
    );
}

/// A controller's write is trusted through the bit a controller actually sets.
///
/// The two kinds of writer announce themselves differently and neither implies
/// the other: an external application sets the manager bit, and a device
/// controlling its mesh sets the master bit instead. Testing only the first
/// would refuse every write that comes from a controller, which is the ordinary
/// case rather than an unusual one.
#[test]
fn a_mesh_controllers_write_lands_on_the_device_it_names() {
    let mut h = v2ip_device(35);
    let sink = h.sender;
    let controller = uid_n(36);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(
            0x28,
            "OneIP",
            "CTRL0002",
            "4.8.0",
            DeviceFeature::MESH_MASTER | DeviceFeature::VIDEO_ROUTING,
        ),
    );

    let mut cfg = Cfg::addresses(sink, "239.2.3.4");
    cfg.rate = 60;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes());

    let named = h
        .state
        .device(sink)
        .expect("the named device is not registered")
        .v2ip_details
        .expect("a controller's write did not reach the device it names");
    assert_eq!(named.tx_rate, Some(60));
}

/// A controller a device names is trusted for that device even while it
/// announces neither bit.
///
/// A device sets the master bit only while it is both controlling its mesh and
/// has bays mapped, so one promoted before it has any announces nothing while
/// still being the controller its mesh obeys. What closes that window is the
/// controller uid the devices in the mesh report.
#[test]
fn a_controller_a_device_names_is_trusted_for_that_device() {
    let mut h = v2ip_device(37);
    let sink = h.sender;
    let controller = uid_n(38);
    h.feed_as(
        controller,
        op::SYS_HELLO,
        &hello_payload(
            0x28,
            "OneIP",
            "CTRL0003",
            "4.8.0",
            DeviceFeature::VIDEO_ROUTING,
        ),
    );

    // Before the sink says who it follows, a sender with neither bit is a
    // stranger and its write for the sink is dropped.
    let mut cfg = Cfg::addresses(sink, "239.3.4.5");
    cfg.rate = 60;
    h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes());
    assert!(
        h.state
            .device(sink)
            .expect("the named device is not registered")
            .v2ip_details
            .is_none(),
        "a sender nothing has vouched for moved another device's record"
    );

    // The sub-opcode at 0, the controller uid at 4.
    let mut mesh = poisoned(40);
    mesh[0] = 0xFF;
    mesh[4..20].copy_from_slice(controller.as_bytes());
    h.feed(op::MESH_OPERATION, &mesh);

    h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes());
    let named = h
        .state
        .device(sink)
        .expect("the named device is not registered")
        .v2ip_details
        .expect("the controller the device names was not trusted for it");
    assert_eq!(named.tx_rate, Some(60));
}

/// In enforced mode a plain write from management to another device carries
/// no authority, and the record it names is left as it was.
#[cfg(feature = "auth")]
#[test]
fn an_enforced_mesh_takes_no_plain_managed_write() {
    for (mode, taken) in [
        (crate::AuthMode::Signing, true),
        (crate::AuthMode::Enforced, false),
    ] {
        let mut h = v2ip_device(30);
        let sink = h.sender;
        let controller = uid_n(31);
        h.feed_as(
            controller,
            op::SYS_HELLO,
            &hello_payload(0x28, "Ctrl", "CTRL0001", "4.8.0", DeviceFeature::MANAGER),
        );
        h.authenticate(mode);
        let mut cfg = Cfg::addresses(sink, "239.1.2.3");
        cfg.rate = 40;
        h.feed_as(controller, op::V2IP_DEVICE_CFG, &cfg.bytes());
        let written = h.state.device(sink).and_then(|d| d.v2ip_details).is_some();
        assert_eq!(written, taken, "{mode:?}");
    }
}
