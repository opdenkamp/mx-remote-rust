// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! A OneIP controller announcing its driver proxy on the customer network.

use crate::event::Event;
use crate::state::State;

use super::Rx;

/// The sub-op of a `PROXY` announcement: the only one sent to every device
/// unprotected and unasked.
pub(crate) const PROXY_ANNOUNCE: u8 = 0;

/// The proxy version whose announcement carries the controller's public
/// key.
const KEYED_VERSION: u8 = 2;

/// Marks a known device as a proxy controller when it announces its proxy:
/// sub-op 0, a version byte, and in version 2 the controller's public key.
/// Any version counts: a controller this client cannot join answers the
/// join with its own refusal.
///
/// The announcement is no keep-alive, as a unit takes no frame past its
/// opcode table as one, and the mark proves nothing: anyone on the network
/// can announce under any uid.
pub(super) fn announce(state: &mut State, rx: &Rx<'_>, ev: &mut Vec<Event>) {
    let Some(device) = state.device_mut(rx.sender()) else {
        return;
    };
    if let [PROXY_ANNOUNCE, version, rest @ ..] = rx.frame.payload() {
        let key = match *version {
            KEYED_VERSION => rest.get(..32).and_then(|k| k.try_into().ok()),
            _ => None,
        };
        device.proxy_announced(rx.timestamp, key, ev);
    }
}
