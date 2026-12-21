// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Reporting how the streams this client sends itself are encrypted.

use std::time::{Duration, Instant};

use super::{lock, ControlError, Remote, Shared};
use crate::types::V2ipPrivacy;
use crate::wire::{build_privacy_report, op, Addressee, SendError};

/// How often the report is repeated. A source has to report at least once a
/// minute; half that leaves room for one lost frame.
const REPEAT: Duration = Duration::from_secs(30);

/// The RTP one-byte header extension ids an element can carry.
const EXTENSION_IDS: std::ops::RangeInclusive<u8> = 1..=14;

/// The report this client repeats, and when it last went out.
#[derive(Debug, Default)]
pub(super) struct OwnPrivacy {
    report: Option<V2ipPrivacy>,
    sent: Option<Instant>,
}

impl OwnPrivacy {
    fn due(&self, now: Instant) -> bool {
        self.sent
            .map_or(true, |last| now.saturating_duration_since(last) >= REPEAT)
    }
}

impl Remote {
    /// Reports how the streams this client sends itself are encrypted, for
    /// the units playing them to decrypt: a source that is not a unit has to
    /// report what a unit reports.
    ///
    /// Sent at once, then every 30 s and whenever a peer asks, until
    /// replaced. `None` ends it: the streams last reported are reported once
    /// more as sent in the clear, and nothing is repeated after that.
    ///
    /// A unit matches an entry to the stream it plays by group and port, and
    /// keeps the report only of a client whose hello it has heard. It drops
    /// the report when that client restarts, or when the stream has been
    /// missing for 10 s.
    ///
    /// The caller keeps the values as a unit does: every change steps
    /// [`version`](crate::V2ipPrivacyStream::version), and every stream
    /// encrypted under one key has an
    /// [`iv`](crate::V2ipPrivacyStream::iv) of its own, new each time its
    /// counter starts again.
    ///
    /// Refused for an encrypted stream whose two header extension ids are
    /// equal or outside 1 to 14, and through a driver proxy. When sending
    /// fails the report is kept and tried again.
    pub fn announce_v2ip_privacy(&self, report: Option<V2ipPrivacy>) -> Result<(), ControlError> {
        self.shared.refuse_through_proxy()?;
        if let Some(r) = &report {
            for s in [&r.video, &r.audio, &r.anc] {
                let usable = EXTENSION_IDS.contains(&s.full_id)
                    && EXTENSION_IDS.contains(&s.short_id)
                    && s.full_id != s.short_id;
                if s.on && !usable {
                    return Err(ControlError::InvalidRequest(
                        "an encrypted stream takes two different header extension ids from 1 to 14",
                    ));
                }
            }
        }
        // Held over the send, so an older report never goes out after a
        // newer one.
        let mut own = lock(&self.shared.own_privacy);
        let last = std::mem::replace(&mut own.report, report);
        own.sent = None;
        match (report, last) {
            (Some(report), _) => {
                self.shared.send_privacy(&report)?;
                own.sent = Some(Instant::now());
            }
            (None, Some(last)) => self.shared.send_privacy(&in_the_clear(last))?,
            (None, None) => {}
        }
        Ok(())
    }
}

/// `report` with every stream sent in the clear.
fn in_the_clear(mut report: V2ipPrivacy) -> V2ipPrivacy {
    for s in [&mut report.video, &mut report.audio, &mut report.anc] {
        s.on = false;
        s.version = s.version.wrapping_add(1);
    }
    report
}

impl Shared {
    fn send_privacy(&self, report: &V2ipPrivacy) -> Result<(), SendError> {
        self.send(
            &Addressee::Broadcast,
            op::V2IP_PRIVACY,
            &build_privacy_report(self.uid, report),
        )?;
        Ok(())
    }

    /// Sends this client's own report, if it has one and it is due or
    /// `asked` for.
    pub(super) fn repeat_privacy(&self, now: Instant, asked: bool) {
        let mut own = lock(&self.own_privacy);
        let Some(report) = own.report else {
            return;
        };
        if (asked || own.due(now)) && self.send_privacy(&report).is_ok() {
            own.sent = Some(now);
        }
    }
}
