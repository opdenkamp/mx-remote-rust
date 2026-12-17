// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! A client without frame authentication on a mesh that signs.

use std::net::Ipv4Addr;
use std::time::Instant;

use crate::rx::process_frame;
use crate::state::State;
use crate::testing::*;
use crate::wire::{op, DeviceFeature, PROTOCOL_VERSION};

/// Whether a client without authentication registers the unit whose hello,
/// stamped `protocol`, arrives with `trailer` bytes after its payload.
fn registers(protocol: u16, trailer: usize) -> bool {
    let unit = uid_n(7);
    let payload = hello_payload(0x2F, "Unit", "UNIT0007", "4.8.0", DeviceFeature::default());
    let mut data = datagram(unit, op::SYS_HELLO, protocol, &payload);
    data.extend(std::iter::repeat(0xA5).take(trailer));
    let mut state = State::new(uid_n(0xFE));
    let _ = process_frame(
        &mut state,
        &data,
        Some(Ipv4Addr::new(10, 8, 8, 7)),
        Instant::now(),
    );
    state.device(unit).is_some()
}

/// A signed frame is read with its signature unchecked when it is not
/// sealed, and dropped when it is sealed or its trailer is cut.
#[test]
fn a_client_without_auth_reads_unsealed_signed_frames() {
    let stamp = PROTOCOL_VERSION;
    assert!(registers(stamp, 0), "plain");
    assert!(registers(0x8000 | stamp, 28), "signed");
    assert!(!registers(0x8000 | 0x4000 | stamp, 28), "sealed");
    assert!(
        !registers(0x4000 | stamp, 28),
        "sealed without the signed flag"
    );
    assert!(!registers(0x8000 | stamp, 27), "a byte of the trailer cut");
    assert!(!registers(0x8000 | stamp, 0), "no trailer");
}

/// A flagged frame too short for a trailer is dropped.
#[test]
fn a_flagged_frame_too_short_for_a_trailer_is_dropped() {
    let data = datagram(uid_n(7), op::SYS_HELLO, 0x8000 | PROTOCOL_VERSION, &[]);
    let mut state = State::new(uid_n(0xFE));
    for len in 4..data.len() {
        assert!(process_frame(&mut state, &data[..len], None, Instant::now()).is_empty());
    }
}
