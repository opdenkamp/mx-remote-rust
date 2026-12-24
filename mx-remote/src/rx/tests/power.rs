// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The power state of a display: what a command makes of it, and what its
//! unit's reports do until the display got there.

use std::time::{Duration, Instant};

use crate::event::Event;
use crate::testing::{bay_config_rec, uid_n};
use crate::types::PowerStatus::{self, Off, On, Unknown};
use crate::wire::{op, BayFeatures, BayStatus, BayUid, DeviceFeature};

use super::Harness;

const OUTPUT: u16 = 2;

/// An output whose display was last reported off, long enough ago to have
/// settled, and a clock in seconds from then.
struct Display {
    h: Harness,
    start: Instant,
}

impl Display {
    fn new() -> Self {
        let mut h = Harness::new(1);
        h.hello(0x2F, "NEO", "NEO001", DeviceFeature::VIDEO_ROUTING);
        let mut d = Self {
            start: Instant::now(),
            h,
        };
        let status = BayStatus::CEC_DETECTED | BayStatus::POWERED_OFF;
        let features = BayFeatures::HDMI_OUT;
        d.h.feed(
            op::SYS_BAY_CONFIG,
            &bay_config_rec(2, 1, 0, "Output 1", "TV", status, features),
        );
        d.start += Duration::from_secs(60);
        d.tick(0);
        d.h.events.clear();
        d
    }

    fn at(&self, seconds: u64) -> Instant {
        self.start + Duration::from_secs(seconds)
    }

    fn command(&mut self, seconds: u64, power: PowerStatus) {
        let now = self.at(seconds);
        let bay = self.h.state.bay_mut(BayUid::new(uid_n(1), OUTPUT));
        let bay = bay.expect("bay not registered");
        bay.command_power(power, now, &mut self.h.events);
    }

    /// The unit's bay status, in which a display that answers no CEC has no
    /// power.
    fn status(&mut self, seconds: u64, power: PowerStatus) {
        let status = match power {
            On => BayStatus::CEC_DETECTED | BayStatus::POWERED_ON,
            Off => BayStatus::CEC_DETECTED | BayStatus::POWERED_OFF,
            Unknown => BayStatus::NONE,
        };
        let mut p = vec![0u8; 32];
        p[0..2].copy_from_slice(&OUTPUT.to_le_bytes());
        p[20..24].copy_from_slice(&status.bits().to_le_bytes());
        p[24..28].copy_from_slice(&BayFeatures::HDMI_OUT.bits().to_le_bytes());
        self.h.feed_at(op::BAY_STATUS, &p, self.at(seconds));
    }

    /// The unit's report of a power change.
    fn change(&mut self, seconds: u64, on: bool) {
        let p = [2, u8::from(on)];
        self.h.feed_at(op::DEV_POWER_CHANGE, &p, self.at(seconds));
    }

    fn tick(&mut self, seconds: u64) {
        let now = self.at(seconds);
        let device = self.h.state.device_mut(uid_n(1)).expect("no device");
        device.check_powers(now, &mut self.h.events);
    }

    /// The power changes and the transition changes since the last call.
    fn seen(&mut self) -> (Vec<PowerStatus>, Vec<Option<PowerStatus>>) {
        let mut seen = (Vec::new(), Vec::new());
        for event in self.h.events.drain(..) {
            match event {
                Event::PowerChanged { power, .. } => seen.0.push(power),
                Event::PowerTransitionChanged { transition, .. } => seen.1.push(transition),
                _ => {}
            }
        }
        seen
    }
}

#[test]
fn a_command_shows_at_once_and_an_old_report_does_not_undo_it() {
    let mut d = Display::new();
    d.command(0, On);
    assert_eq!(d.seen(), (vec![On], vec![Some(On)]));
    d.status(1, Off);
    d.status(5, Unknown);
    d.status(19, Off);
    d.tick(19);
    assert_eq!(d.seen(), (vec![], vec![]), "before the unit reported it");
    d.change(19, true);
    assert_eq!(d.seen(), (vec![], vec![None]), "the unit reported it");
}

#[test]
fn a_command_the_unit_never_reports_ends_at_its_last_report() {
    let mut d = Display::new();
    d.command(0, On);
    d.status(1, Off);
    d.seen();
    d.tick(19);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.tick(20);
    assert_eq!(d.seen(), (vec![Off], vec![None]));

    d.command(30, On);
    d.status(31, Unknown);
    d.seen();
    d.tick(50);
    assert_eq!(d.seen(), (vec![Unknown], vec![None]));
}

/// The report that comes after the time is over counts as one without a
/// command, without the state from before in between.
#[test]
fn a_late_report_makes_one_change_at_most() {
    let mut d = Display::new();
    d.command(0, On);
    d.seen();
    d.status(21, On);
    assert_eq!(d.seen(), (vec![], vec![None]));
}

#[test]
fn a_display_that_stops_answering_after_the_change_keeps_its_power() {
    let mut d = Display::new();
    d.command(0, On);
    d.change(10, true);
    d.seen();
    d.status(11, Unknown);
    // Reported again, it gets no more time.
    d.status(25, On);
    d.status(26, Unknown);
    d.tick(29);
    assert_eq!(d.seen(), (vec![], vec![]), "20 seconds from the report");
    d.tick(30);
    assert_eq!(d.seen(), (vec![Unknown], vec![]));
}

#[test]
fn the_opposite_power_counts_at_once_after_the_change() {
    let mut d = Display::new();
    d.command(0, On);
    d.change(5, true);
    d.seen();
    d.change(6, false);
    assert_eq!(d.seen(), (vec![Off], vec![]));
    d.status(7, Unknown);
    d.tick(25);
    assert_eq!(
        d.seen(),
        (vec![], vec![]),
        "a change of its own settles too"
    );
    d.tick(26);
    assert_eq!(d.seen(), (vec![Unknown], vec![]));
}

#[test]
fn a_change_without_a_command_settles_too() {
    let mut d = Display::new();
    d.status(0, On);
    assert_eq!(d.seen(), (vec![On], vec![]));
    d.status(3, Unknown);
    d.status(13, On);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.status(20, Unknown);
    assert_eq!(d.seen(), (vec![Unknown], vec![]));
}

#[test]
fn a_settled_power_reported_again_does_not_settle_again() {
    let mut d = Display::new();
    d.status(0, Off);
    d.status(1, Unknown);
    assert_eq!(d.seen(), (vec![Unknown], vec![]));
}

#[test]
fn a_command_for_the_power_reported_is_confirmed_at_once() {
    let mut d = Display::new();
    d.command(0, Off);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.status(1, On);
    assert_eq!(d.seen(), (vec![On], vec![]), "an opposite report counts");
}

/// The unit still reports the state from before both commands.
#[test]
fn a_command_that_takes_back_an_unconfirmed_one_waits_for_the_unit() {
    let mut d = Display::new();
    d.command(0, On);
    d.seen();
    d.command(2, Off);
    assert_eq!(d.seen(), (vec![Off], vec![Some(Off)]));
    d.status(3, On);
    assert_eq!(d.seen(), (vec![], vec![]), "the first command's effect");
    d.change(4, false);
    assert_eq!(d.seen(), (vec![], vec![None]));
}

/// A display commanded off and reported off, two seconds in.
fn commanded_off() -> Display {
    let mut d = Display::new();
    d.status(0, On);
    d.command(0, Off);
    d.change(2, false);
    d.seen();
    d
}

#[test]
fn a_false_on_after_a_commanded_off_is_not_shown() {
    let mut d = commanded_off();
    d.change(9, true);
    d.status(12, On);
    // The time to settle ends in between, which shows the last report.
    d.tick(23);
    d.change(23, false);
    d.tick(60);
    assert_eq!(d.seen(), (vec![], vec![]));
}

#[test]
fn an_on_that_lasts_after_a_commanded_off_shows_after_15_seconds() {
    let mut d = commanded_off();
    d.change(5, true);
    d.status(12, On);
    d.tick(19);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.tick(20);
    assert_eq!(d.seen(), (vec![On], vec![]));
    d.change(21, false);
    d.change(22, true);
    assert_eq!(d.seen(), (vec![Off, On], vec![]), "believed from then on");
}

/// The time runs from the first report of the display on, and past the window
/// that report came in.
#[test]
fn a_repeated_on_ends_the_doubt_without_the_clock() {
    let mut d = commanded_off();
    d.change(31, true);
    d.status(33, On);
    d.status(45, On);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.status(46, On);
    assert_eq!(d.seen(), (vec![On], vec![]));
}

#[test]
fn an_on_that_was_taken_back_is_doubted_anew() {
    let mut d = commanded_off();
    d.change(5, true);
    d.change(10, false);
    d.change(15, true);
    d.tick(29);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.tick(30);
    assert_eq!(d.seen(), (vec![On], vec![]));
}

#[test]
fn an_on_counts_at_once_30_seconds_after_the_off() {
    let mut d = commanded_off();
    d.status(20, Off);
    d.change(32, true);
    assert_eq!(d.seen(), (vec![On], vec![]));
}

#[test]
fn an_on_is_believed_after_an_off_that_was_not_commanded() {
    let mut d = Display::new();
    d.status(0, On);
    d.change(2, false);
    d.change(5, true);
    assert_eq!(d.seen(), (vec![On, Off, On], vec![]));
}

#[test]
fn a_new_command_ends_the_doubt() {
    let mut d = commanded_off();
    d.change(5, true);
    d.command(6, On);
    assert_eq!(d.seen(), (vec![On], vec![]));
    d.change(7, false);
    d.change(8, true);
    assert_eq!(d.seen(), (vec![Off, On], vec![]));
}

/// The last report is then one without a power, not that the display is on.
#[test]
fn a_display_that_stops_answering_ends_the_doubt() {
    let mut d = commanded_off();
    d.change(5, true);
    d.status(6, Unknown);
    d.tick(21);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.tick(22);
    assert_eq!(d.seen(), (vec![Unknown], vec![]));
}

/// The unit never confirms the second command, so the last report counts
/// again, as one that is no change.
#[test]
fn a_doubt_from_before_a_command_does_not_outlive_it() {
    let mut d = commanded_off();
    d.change(5, true);
    d.command(6, Off);
    assert_eq!(d.seen(), (vec![], vec![Some(Off)]));
    d.tick(26);
    d.status(27, Unknown);
    assert_eq!(d.seen(), (vec![On, Unknown], vec![None]));
}

#[test]
fn a_second_off_command_keeps_the_doubt() {
    let mut d = commanded_off();
    d.command(4, Off);
    d.change(9, true);
    assert_eq!(d.seen(), (vec![], vec![]));
    d.tick(24);
    assert_eq!(d.seen(), (vec![On], vec![]));
}
