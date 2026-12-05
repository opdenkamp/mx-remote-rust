// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Replay protection for signed frames, per sender.
//!
//! A sender signs under a random session, counting frames from 1. A receiver
//! keeps, per sender uid: the session, the highest counter taken, a 64-bit
//! window of the counters below it, and the last four frames it verified.
//! Nothing is persisted: a restart forgets every sender and relearns each one
//! through CHALLENGE and RESPONSE.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::crypto::FRAME_TAG_LEN;
use super::msg::ChallengeNonce;
use crate::wire::DeviceUid;

/// How long the other endpoint's copy of a verified frame passes, its tag
/// checked again, rather than being dropped as a replay.
pub(crate) const COPY_WINDOW: Duration = Duration::from_millis(100);

/// How long an unanswered CHALLENGE stands before another goes out.
pub(crate) const CHALLENGE_RETRY: Duration = Duration::from_secs(2);

/// Counters within this distance below the highest are still taken once.
const WINDOW_BITS: u32 = 64;

const RECENT: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Recent {
    counter: u32,
    tag: [u8; FRAME_TAG_LEN],
    at: Instant,
}

#[derive(Clone, Debug)]
struct Sender {
    session: u32,
    highest: u32,
    /// Bit `n` set: counter `highest - n` was taken. Bit 0 is `highest`.
    window: u64,
    recent: [Option<Recent>; RECENT],
    next_recent: usize,
}

impl Sender {
    fn learnt(session: u32, counter: u32) -> Self {
        Self {
            session,
            highest: counter,
            window: u64::MAX,
            recent: [None; RECENT],
            next_recent: 0,
        }
    }

    fn seen(&self, counter: u32) -> bool {
        if counter > self.highest {
            return false;
        }
        let diff = self.highest - counter;
        diff >= WINDOW_BITS || self.window & (1u64 << diff) != 0
    }

    fn take(&mut self, counter: u32, tag: &[u8], now: Instant) {
        if counter > self.highest {
            let shift = counter - self.highest;
            self.window = if shift >= WINDOW_BITS {
                0
            } else {
                self.window << shift
            };
            self.highest = counter;
        }
        self.window |= 1u64 << (self.highest - counter);
        let mut t = [0u8; FRAME_TAG_LEN];
        t.copy_from_slice(tag);
        self.recent[self.next_recent] = Some(Recent {
            counter,
            tag: t,
            at: now,
        });
        self.next_recent = (self.next_recent + 1) % RECENT;
    }

    fn copy_of_recent(&self, counter: u32, tag: &[u8], now: Instant) -> bool {
        self.recent.iter().flatten().any(|r| {
            r.counter == counter
                && super::crypto::ct_eq(&r.tag, tag)
                && now.saturating_duration_since(r.at) <= COPY_WINDOW
        })
    }
}

/// What to do with a signed frame under a key this unit holds, before its tag
/// has been checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Precheck {
    /// The other endpoint's copy of a frame just verified: check its tag, and
    /// pass it on rather than drop it as a replay.
    Copy,
    /// Already taken, or too far below the highest: drop it unchecked.
    Replay,
    /// A known session: check the tag, then [`Replay::accept`] it.
    Verify,
    /// A session not yet learnt: check the tag, then [`Replay::unknown`].
    Unknown,
}

/// What became of a verified frame from a session not yet learnt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unknown {
    /// It answered this unit's CHALLENGE: the session is learnt and the frame
    /// consumed. Send the sender a directed discover so it re-sends its state.
    Learnt,
    /// Dropped; send the sender this CHALLENGE.
    Challenge(ChallengeNonce),
    /// Dropped; a CHALLENGE to this sender is already standing.
    Dropped,
}

#[derive(Clone, Copy, Debug)]
struct Outstanding {
    nonce: ChallengeNonce,
    sent: Instant,
}

/// The replay state of every sender this unit has verified a frame from.
#[derive(Debug, Default)]
pub(crate) struct Replay {
    senders: HashMap<DeviceUid, Sender>,
    challenges: HashMap<DeviceUid, Outstanding>,
}

impl Replay {
    pub(crate) fn precheck(
        &self,
        sender: DeviceUid,
        session: u32,
        counter: u32,
        tag: &[u8],
        now: Instant,
    ) -> Precheck {
        match self.senders.get(&sender) {
            Some(s) if s.session == session => {
                if s.copy_of_recent(counter, tag, now) {
                    Precheck::Copy
                } else if s.seen(counter) {
                    Precheck::Replay
                } else {
                    Precheck::Verify
                }
            }
            _ => Precheck::Unknown,
        }
    }

    /// Takes a frame [`Precheck::Verify`] allowed, once its tag verified.
    pub(crate) fn accept(&mut self, sender: DeviceUid, counter: u32, tag: &[u8], now: Instant) {
        if let Some(s) = self.senders.get_mut(&sender) {
            s.take(counter, tag, now);
        }
    }

    /// Handles a frame [`Precheck::Unknown`] gave, once its tag verified.
    ///
    /// `response` is the nonce when the frame is a RESPONSE addressed to this
    /// unit. `fresh` makes a challenge nonce, and is called only when a
    /// CHALLENGE goes out.
    pub(crate) fn unknown(
        &mut self,
        sender: DeviceUid,
        session: u32,
        counter: u32,
        response: Option<&ChallengeNonce>,
        now: Instant,
        fresh: impl FnOnce() -> ChallengeNonce,
    ) -> Unknown {
        if let (Some(nonce), Some(out)) = (response, self.challenges.get(&sender)) {
            if super::crypto::ct_eq(nonce, &out.nonce) {
                self.challenges.remove(&sender);
                self.senders
                    .insert(sender, Sender::learnt(session, counter));
                return Unknown::Learnt;
            }
        }
        match self.challenges.get(&sender) {
            Some(out) if now.saturating_duration_since(out.sent) < CHALLENGE_RETRY => {
                Unknown::Dropped
            }
            _ => {
                let nonce = fresh();
                self.challenges
                    .insert(sender, Outstanding { nonce, sent: now });
                Unknown::Challenge(nonce)
            }
        }
    }

    /// Forgets every sender: the key changed hands, or this unit forgot its keys.
    pub(crate) fn clear(&mut self) {
        self.senders.clear();
        self.challenges.clear();
    }
}

/// Limits how often this unit answers CHALLENGE: at most two a second per
/// challenger and sixteen a second in all.
#[derive(Debug, Default)]
pub(crate) struct ResponseLimit {
    per: HashMap<DeviceUid, Vec<Instant>>,
    all: Vec<Instant>,
}

const PER_CHALLENGER: usize = 2;
const IN_ALL: usize = 16;
const PER: Duration = Duration::from_secs(1);

impl ResponseLimit {
    /// Whether a RESPONSE to `challenger` may go out now; counts it if so.
    pub(crate) fn allow(&mut self, challenger: DeviceUid, now: Instant) -> bool {
        let recent = |t: &Instant| now.saturating_duration_since(*t) < PER;
        self.all.retain(recent);
        self.per.retain(|_, v| {
            v.retain(recent);
            !v.is_empty()
        });
        let mine = self.per.get(&challenger).map_or(0, Vec::len);
        if mine >= PER_CHALLENGER || self.all.len() >= IN_ALL {
            return false;
        }
        self.per.entry(challenger).or_default().push(now);
        self.all.push(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: DeviceUid = DeviceUid::from_array([1; 16]);
    const B: DeviceUid = DeviceUid::from_array([2; 16]);
    const TAG: [u8; 16] = [7; 16];
    const NONCE: ChallengeNonce = [9; 16];

    /// A replay state that has learnt `A` at `session` with highest `h`.
    fn learnt(session: u32, h: u32, now: Instant) -> Replay {
        let mut r = Replay::default();
        assert_eq!(
            r.unknown(A, session, 1, None, now, || NONCE),
            Unknown::Challenge(NONCE)
        );
        assert_eq!(
            r.unknown(A, session, h, Some(&NONCE), now, || unreachable!()),
            Unknown::Learnt
        );
        r
    }

    fn tag(n: u8) -> [u8; 16] {
        [n; 16]
    }

    /// The RESPONSE marks the whole window seen, so nothing at or below its
    /// counter is taken from that session afterwards.
    #[test]
    fn a_learnt_session_takes_only_counters_above_the_response() {
        let t = Instant::now();
        let r = learnt(5, 100, t);
        for c in [1, 36, 37, 99, 100] {
            assert_eq!(r.precheck(A, 5, c, &TAG, t), Precheck::Replay, "{c}");
        }
        assert_eq!(r.precheck(A, 5, 101, &TAG, t), Precheck::Verify);
        assert_eq!(r.precheck(A, 6, 101, &TAG, t), Precheck::Unknown);
        assert_eq!(r.precheck(B, 5, 101, &TAG, t), Precheck::Unknown);
    }

    /// Bit 0 is the highest itself: H-63 is the oldest counter still taken,
    /// once, and H-64 is out.
    #[test]
    fn the_window_edge() {
        let t = Instant::now();
        let mut r = learnt(5, 1, t);
        r.accept(A, 1000, &tag(1), t);
        assert_eq!(r.precheck(A, 5, 1000, &TAG, t), Precheck::Replay);
        assert_eq!(r.precheck(A, 5, 937, &TAG, t), Precheck::Verify);
        assert_eq!(r.precheck(A, 5, 936, &TAG, t), Precheck::Replay);
        r.accept(A, 937, &tag(2), t);
        assert_eq!(r.precheck(A, 5, 937, &TAG, t), Precheck::Replay);
        assert_eq!(r.precheck(A, 5, 938, &TAG, t), Precheck::Verify);
        assert_eq!(r.precheck(A, 5, 999, &TAG, t), Precheck::Verify);
    }

    /// A counter above the highest slides the window by the difference; a
    /// jump of 64 or more clears it.
    #[test]
    fn the_window_slides() {
        let t = Instant::now();
        let mut r = learnt(5, 1, t);
        r.accept(A, 10, &tag(1), t);
        r.accept(A, 8, &tag(2), t);
        r.accept(A, 12, &tag(3), t);
        assert_eq!(r.precheck(A, 5, 8, &TAG, t), Precheck::Replay);
        assert_eq!(r.precheck(A, 5, 9, &TAG, t), Precheck::Verify);
        assert_eq!(r.precheck(A, 5, 10, &TAG, t), Precheck::Replay);
        assert_eq!(r.precheck(A, 5, 11, &TAG, t), Precheck::Verify);

        r.accept(A, 12 + 64, &tag(4), t);
        assert_eq!(r.precheck(A, 5, 13, &TAG, t), Precheck::Verify);
        assert_eq!(r.precheck(A, 5, 12, &TAG, t), Precheck::Replay);
    }

    /// The last counter a session can carry is still taken.
    #[test]
    fn the_last_counter_is_taken() {
        let t = Instant::now();
        let mut r = learnt(5, u32::MAX - 1, t);
        assert_eq!(r.precheck(A, 5, u32::MAX, &TAG, t), Precheck::Verify);
        r.accept(A, u32::MAX, &tag(1), t);
        assert_eq!(r.precheck(A, 5, u32::MAX, &TAG, t), Precheck::Replay);
    }

    /// The other endpoint's copy of a verified frame passes unchecked within
    /// 100 ms of the first, and only with the same tag.
    #[test]
    fn the_copy_shortcut() {
        let t = Instant::now();
        let mut r = learnt(5, 1, t);
        r.accept(A, 2, &tag(1), t);
        assert_eq!(r.precheck(A, 5, 2, &tag(1), t), Precheck::Copy);
        let at_limit = t + COPY_WINDOW;
        assert_eq!(r.precheck(A, 5, 2, &tag(1), at_limit), Precheck::Copy);
        let late = at_limit + Duration::from_millis(1);
        assert_eq!(r.precheck(A, 5, 2, &tag(1), late), Precheck::Replay);
        assert_eq!(r.precheck(A, 5, 2, &tag(9), t), Precheck::Replay);
    }

    /// Only the last four verified frames qualify for the shortcut.
    #[test]
    fn the_copy_shortcut_remembers_four_frames() {
        let t = Instant::now();
        let mut r = learnt(5, 1, t);
        for c in 2..=6 {
            r.accept(A, c, &tag(c as u8), t);
        }
        assert_eq!(r.precheck(A, 5, 2, &tag(2), t), Precheck::Replay);
        for c in 3..=6 {
            assert_eq!(r.precheck(A, 5, c, &tag(c as u8), t), Precheck::Copy, "{c}");
        }
    }

    /// One CHALLENGE stands per sender; another goes out after 2 s, with a new
    /// nonce, and only the newest is answered.
    #[test]
    fn one_challenge_stands_per_sender() {
        let t = Instant::now();
        let mut r = Replay::default();
        assert_eq!(
            r.unknown(A, 5, 1, None, t, || [1; 16]),
            Unknown::Challenge([1; 16])
        );
        let soon = t + CHALLENGE_RETRY - Duration::from_millis(1);
        assert_eq!(
            r.unknown(A, 5, 2, None, soon, || unreachable!()),
            Unknown::Dropped
        );
        assert_eq!(
            r.unknown(B, 5, 2, None, soon, || [2; 16]),
            Unknown::Challenge([2; 16])
        );
        let later = t + CHALLENGE_RETRY;
        assert_eq!(
            r.unknown(A, 5, 3, None, later, || [3; 16]),
            Unknown::Challenge([3; 16])
        );
        assert_eq!(
            r.unknown(A, 5, 4, Some(&[1; 16]), later, || [4; 16]),
            Unknown::Dropped
        );
        assert_eq!(
            r.unknown(A, 5, 4, Some(&[3; 16]), later, || unreachable!()),
            Unknown::Learnt
        );
    }

    /// A RESPONSE with no CHALLENGE standing does not teach a session.
    #[test]
    fn an_unasked_response_is_not_taken() {
        let t = Instant::now();
        let mut r = Replay::default();
        assert_eq!(
            r.unknown(A, 5, 1, Some(&NONCE), t, || [1; 16]),
            Unknown::Challenge([1; 16])
        );
        assert_eq!(r.precheck(A, 5, 2, &TAG, t), Precheck::Unknown);
    }

    #[test]
    fn responses_are_limited() {
        let t = Instant::now();
        let mut l = ResponseLimit::default();
        assert!(l.allow(A, t));
        assert!(l.allow(A, t));
        assert!(!l.allow(A, t));
        assert!(l.allow(A, t + PER));

        let mut l = ResponseLimit::default();
        for i in 0..IN_ALL {
            assert!(l.allow(DeviceUid::from_array([i as u8 + 10; 16]), t), "{i}");
        }
        assert!(!l.allow(B, t));
    }
}
