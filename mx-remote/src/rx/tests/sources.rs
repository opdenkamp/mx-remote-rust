// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Which inputs an output can take its video and its audio from.

use crate::testing::{bay_config_rec, hello_payload, poisoned, uid_n};
use crate::types::AudioFeatures;
use crate::wire::{op, BayFeatures, BayStatus, BayUid, DeviceFeature, DeviceUid};

use super::Harness;

/// The endpoint the audio input of [`device`] carries.
const FED: u8 = 3;
/// The endpoint the output of [`device`] carries.
const FEEDS: u8 = 7;

const VIDEO: u16 = 0;
const HIDDEN: u16 = 1;
const AUDIO: u16 = 2;
const OUTPUT: u16 = 8;

/// Registers a device with a video input, a hidden one, an audio one and an
/// output, whose last two carry the endpoints [`FED`] and [`FEEDS`].
fn device(h: &mut Harness, uid: DeviceUid) {
    h.feed_as(
        uid,
        op::SYS_HELLO,
        &hello_payload(0x2F, "NEO", "NEO001", "4.8.0", DeviceFeature::VIDEO_ROUTING),
    );
    let mut cfg = Vec::new();
    for (port, mode, bay, name, status, features) in [
        (
            VIDEO,
            0,
            0,
            "Input 1",
            BayStatus::NONE,
            BayFeatures::HDMI_IN,
        ),
        (
            HIDDEN,
            0,
            1,
            "Input 2",
            BayStatus::HIDDEN,
            BayFeatures::HDMI_IN,
        ),
        (
            AUDIO,
            0,
            2,
            "Input 3",
            BayStatus::NONE,
            BayFeatures::AUDIO_DIG_IN,
        ),
        (
            OUTPUT,
            1,
            0,
            "Output 1",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    ] {
        cfg.extend(bay_config_rec(
            u8::try_from(port).expect("a small port"),
            mode,
            bay,
            name,
            name,
            status,
            features,
        ));
    }
    h.feed_as(uid, op::SYS_BAY_CONFIG, &cfg);
    for (port, endpoint) in [(AUDIO, FED), (OUTPUT, FEEDS)] {
        let bay = h.state.bay_mut(BayUid::new(uid, port));
        bay.expect("bay not registered").audio_endpoint = Some(endpoint);
    }
}

/// Has `uid` report that its audio input is fed by the output of `from`.
fn feed_audio(h: &mut Harness, uid: DeviceUid, from: DeviceUid) {
    let mut p = poisoned(52);
    p[0..2].copy_from_slice(&0u16.to_le_bytes()); // the FEATURES sub-opcode
    p[4..20].copy_from_slice(uid.as_bytes());
    p[28..30].copy_from_slice(&1u16.to_le_bytes()); // endpoint count
    p[36] = FED;
    p[37] = 1;
    p[44..48].copy_from_slice(&AudioFeatures::INPUT.bits().to_le_bytes());
    p.extend_from_slice(&[1, 0, 0, 0]); // one link
    p.extend_from_slice(&[FED, FEEDS, 0, 0]);
    p.extend_from_slice(from.as_bytes());
    h.feed_as(uid, op::V2IP_AUDIO, &p);
}

fn bays(uid: DeviceUid, ports: &[u16]) -> Vec<BayUid> {
    ports.iter().map(|&p| BayUid::new(uid, p)).collect()
}

#[test]
fn an_output_takes_the_inputs_of_its_device_that_are_not_hidden() {
    let mut h = Harness::new(1);
    let own = uid_n(1);
    let output = BayUid::new(own, OUTPUT);
    assert!(h.state.available_sources(output, false).is_empty());

    device(&mut h, own);
    device(&mut h, uid_n(2));
    assert_eq!(
        h.state.available_sources(output, false),
        bays(own, &[VIDEO])
    );
    assert_eq!(
        h.state.available_sources(output, true),
        bays(own, &[VIDEO, AUDIO])
    );
    let input = BayUid::new(own, VIDEO);
    assert!(h.state.available_sources(input, true).is_empty());
}

#[test]
fn a_linked_audio_input_brings_in_what_feeds_it() {
    let mut h = Harness::new(1);
    let (amp, receiver) = (uid_n(1), uid_n(2));
    device(&mut h, amp);
    device(&mut h, receiver);
    feed_audio(&mut h, amp, receiver);

    let output = BayUid::new(amp, OUTPUT);
    let mut expected = bays(amp, &[VIDEO]);
    expected.extend(bays(receiver, &[VIDEO, AUDIO]));
    expected.extend(bays(amp, &[AUDIO]));
    assert_eq!(h.state.available_sources(output, true), expected);
    assert_eq!(
        h.state.available_sources(output, false),
        bays(amp, &[VIDEO]),
        "an audio link carries no video"
    );
}

#[test]
fn audio_links_in_a_loop_list_each_source_once() {
    let mut h = Harness::new(1);
    let (a, b) = (uid_n(1), uid_n(2));
    device(&mut h, a);
    device(&mut h, b);
    feed_audio(&mut h, a, b);
    feed_audio(&mut h, b, a);

    let mut expected = bays(a, &[VIDEO]);
    expected.extend(bays(b, &[VIDEO, AUDIO]));
    expected.extend(bays(a, &[AUDIO]));
    let output = BayUid::new(a, OUTPUT);
    assert_eq!(h.state.available_sources(output, true), expected);
}

/// A link that comes back through a second output of the first device meets
/// that device's inputs again.
#[test]
fn a_source_reached_two_ways_is_listed_once() {
    let mut h = Harness::new(1);
    let (a, b) = (uid_n(1), uid_n(2));
    device(&mut h, a);
    device(&mut h, b);
    h.feed_as(
        a,
        op::SYS_BAY_CONFIG,
        &bay_config_rec(
            9,
            1,
            1,
            "Output 2",
            "2",
            BayStatus::NONE,
            BayFeatures::HDMI_OUT,
        ),
    );
    // The endpoint `b` is fed by is on that output.
    for (port, endpoint) in [(OUTPUT, None), (9, Some(FEEDS))] {
        let bay = h.state.bay_mut(BayUid::new(a, port));
        bay.expect("bay not registered").audio_endpoint = endpoint;
    }
    feed_audio(&mut h, a, b);
    feed_audio(&mut h, b, a);

    let expected =
        [(a, VIDEO), (b, VIDEO), (a, AUDIO), (b, AUDIO)].map(|(uid, port)| BayUid::new(uid, port));
    let output = BayUid::new(a, OUTPUT);
    assert_eq!(h.state.available_sources(output, true), expected);
}

/// A mesh bay is described by the unit it stands for, which is what says
/// whether it is hidden.
#[test]
fn a_mesh_input_is_listed_unless_its_unit_hides_it() {
    let mut h = Harness::new(1);
    let (receiver, source) = (uid_n(1), uid_n(2));
    h.hello(0x2F, "ONEIP", "RX0001", DeviceFeature::V2IP_SINK);
    let sink = BayFeatures::HDMI_OUT | BayFeatures::V2IP_SINK_LOCAL;
    h.feed(
        op::SYS_BAY_CONFIG,
        &bay_config_rec(127, 1, 0, "Output 1", "TV", BayStatus::NONE, sink),
    );
    let mut page = poisoned(8);
    page[0..2].copy_from_slice(&((1u16 << 1) | 1).to_le_bytes()); // one input
    page[2..4].copy_from_slice(&1u16.to_le_bytes()); // its port
    page.extend_from_slice(source.as_bytes());
    h.feed(op::V2IP_BAY_MAPPINGS, &page);
    h.feed_as(
        source,
        op::SYS_HELLO,
        &hello_payload(0x2F, "ONEIP", "TX0001", "4.8.0", DeviceFeature::V2IP_SOURCE),
    );

    let output = BayUid::new(receiver, 127);
    for (status, expected) in [
        (BayStatus::NONE, bays(receiver, &[1])),
        (BayStatus::HIDDEN, Vec::new()),
    ] {
        let local = BayFeatures::HDMI_IN | BayFeatures::V2IP_SOURCE_LOCAL;
        h.feed_as(
            source,
            op::SYS_BAY_CONFIG,
            &bay_config_rec(0, 0, 0, "Input 1", "Player", status, local),
        );
        assert_eq!(h.state.available_sources(output, false), expected);
    }
}
