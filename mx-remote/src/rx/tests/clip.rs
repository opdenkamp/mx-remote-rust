// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The audio clip level kept for an amplifier's output, and what drops it.
//!
//! The payloads are composed from the layout the handler reads, a port and a
//! level of one byte each: they rule out a slip, not a shared misreading.

use std::time::{Duration, Instant};

use crate::event::Event;
use crate::runtime::BayInfo;
use crate::testing::{bay_config_rec, hello_payload};
use crate::wire::{op, BayFeatures, BayStatus, BayUid, DeviceFeature};

use super::Harness;

const PLAIN: DeviceFeature = DeviceFeature::AUDIO_AMPLIFIER;

/// Longer than any device may be silent before it counts as offline.
const SILENCE: Duration = Duration::from_secs(120);

/// An amplifier with outputs on ports 9 and 10.
fn amp() -> Harness {
    let mut h = Harness::new(61);
    h.hello(0x27, "PROAMP8", "PA0001", PLAIN);
    for (port, name) in [(9, "Output 1"), (10, "Output 2")] {
        let rec = bay_config_rec(
            port,
            1,
            port - 9,
            name,
            name,
            BayStatus::NONE,
            BayFeatures::AUDIO_AMP_OUT,
        );
        h.feed(op::SYS_BAY_CONFIG, &rec);
    }
    h.events.clear();
    h
}

fn info(h: &Harness, port: u16) -> BayInfo {
    BayInfo::of(&h.state, h.bay(port))
}

/// The changes announced for output 1, and that none was for another bay.
fn changes(h: &Harness) -> Vec<Option<u8>> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::AudioClipChanged { bay, level } => {
                assert_eq!(*bay, BayUid::new(h.sender, 9));
                Some(*level)
            }
            _ => None,
        })
        .collect()
}

fn reports(h: &Harness) -> Vec<u8> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::AudioClipped { clip, .. } => Some(clip.clip),
            _ => None,
        })
        .collect()
}

/// An amplifier whose output 1 is clipping, with no event pending.
fn clipping() -> Harness {
    let mut h = amp();
    h.feed(op::AUDIO_CLIP, &[9, 3]);
    assert_eq!(info(&h, 9).clip_level, Some(3));
    h.events.clear();
    h
}

#[test]
fn a_clip_level_is_kept_per_output() {
    let mut h = amp();
    assert_eq!(info(&h, 9).clip_level, None);
    assert!(!info(&h, 9).is_clipping());

    // The levels are kept as they arrive, unknown ones included.
    for level in [3, 3, 0xFE, 0, 0] {
        h.feed(op::AUDIO_CLIP, &[9, level]);
        assert_eq!(info(&h, 9).clip_level, Some(level));
        assert_eq!(info(&h, 9).is_clipping(), level != 0);
    }
    assert_eq!(info(&h, 10).clip_level, None, "taken for another output");
    assert_eq!(changes(&h), [Some(3), Some(0xFE), Some(0)]);
    assert_eq!(reports(&h), [3, 3, 0xFE, 0, 0], "every report is announced");
}

/// A first report of zero is news: nothing was known before it.
#[test]
fn a_first_report_of_no_clipping_is_a_change() {
    let mut h = amp();
    h.feed(op::AUDIO_CLIP, &[9, 0]);
    assert_eq!(info(&h, 9).clip_level, Some(0));
    assert_eq!(changes(&h), [Some(0)]);
}

#[test]
fn a_short_report_and_an_unknown_port_change_nothing() {
    let mut h = clipping();
    h.feed(op::AUDIO_CLIP, &[9]);
    h.feed(op::AUDIO_CLIP, &[11, 1]);
    assert_eq!(info(&h, 9).clip_level, Some(3));
    assert!(h.events.is_empty(), "{:?}", h.events);
}

#[test]
fn a_plain_hello_keeps_the_clip_level() {
    let mut h = clipping();
    h.hello(0x27, "PROAMP8", "PA0001", PLAIN);
    assert_eq!(info(&h, 9).clip_level, Some(3));
    assert_eq!(changes(&h), []);
}

#[test]
fn going_offline_drops_the_clip_level() {
    let mut h = clipping();
    let sender = h.sender;
    let device = h.state.device_mut(sender).expect("registered");
    let mut ev = Vec::new();
    device.check_online(Instant::now(), &mut ev);
    assert_eq!(ev, [], "still online");
    device.check_online(Instant::now() + SILENCE, &mut ev);
    h.events = ev;
    assert_eq!(info(&h, 9).clip_level, None);
    assert!(!info(&h, 9).is_clipping());
    assert_eq!(changes(&h), [None]);
    assert_eq!(reports(&h), [], "dropping a level is no report");
}

/// Feeds a hello with `features` twice, `silence` from now, and requires the
/// first alone to drop the level.
fn hello_drops(features: DeviceFeature, silence: Duration) {
    let mut h = clipping();
    let hello = hello_payload(0x27, "PROAMP8", "PA0001", "4.8.0", features);
    let at = Instant::now() + silence;
    for _ in 0..2 {
        h.feed_at(op::SYS_HELLO, &hello, at);
        assert_eq!(info(&h, 9).clip_level, None);
        assert_eq!(changes(&h), [None], "announced once");
    }
    assert_eq!(reports(&h), [], "dropping a level is no report");
}

/// The hello comes before anything noticed the silence.
#[test]
fn a_hello_after_a_silence_drops_the_clip_level() {
    hello_drops(PLAIN, SILENCE);
}

#[test]
fn a_flipped_reboot_toggle_drops_the_clip_level() {
    hello_drops(PLAIN | DeviceFeature::BOOT_BIT, Duration::ZERO);
}

#[test]
fn an_announced_reboot_drops_the_clip_level() {
    hello_drops(PLAIN | DeviceFeature::STATUS_REBOOT, Duration::ZERO);
}

/// Only a hello brings a device back, so its report is announced and leaves
/// no level.
#[test]
fn a_report_from_an_offline_device_is_not_kept() {
    let mut h = amp();
    h.feed_at(op::AUDIO_CLIP, &[9, 3], Instant::now() + SILENCE);
    assert_eq!(info(&h, 9).clip_level, None);
    assert_eq!(reports(&h), [3]);
    assert_eq!(changes(&h), []);
}

/// A report that arrived while its device was online, and is handled once it
/// has gone offline, leaves no level either.
#[test]
fn a_report_handled_too_late_is_not_kept() {
    let mut h = amp();
    let sender = h.sender;
    let long_ago = Instant::now()
        .checked_sub(SILENCE)
        .expect("the test clock cannot predate the process");
    let device = h.state.device_mut(sender).expect("registered");
    device.last_ping = long_ago;
    device.check_online(Instant::now(), &mut Vec::new());
    assert!(!device.online);
    h.feed_at(op::AUDIO_CLIP, &[9, 3], long_ago);
    assert_eq!(info(&h, 9).clip_level, None);
}
