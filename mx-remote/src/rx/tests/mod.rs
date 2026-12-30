// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Receive-path tests and the fixtures they share.

mod clip;
mod commands;
mod handlers;
mod listing;
mod management;
mod mesh_bays;
mod mesh_metadata;
mod mesh_module;
mod osd;
mod paths;
mod power;
mod privacy;
mod proto28;
mod proxy;
mod signed;
mod sources;
mod state;
mod subsystems;
mod third_party;
mod tree;

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use crate::event::Event;
use crate::state::{Bay, Device, State};
use crate::testing::*;
use crate::wire::{DeviceFeature, DeviceUid, Opcode, PROTOCOL_VERSION};

use super::process_frame;

/// A registry fed by hand, collecting every event the handlers produce.
pub(super) struct Harness {
    pub(super) state: State,
    pub(super) events: Vec<Event>,
    pub(super) sender: DeviceUid,
}

impl Harness {
    /// Runs frame authentication holding a mesh key in `mode`, with no keyed
    /// peer: every frame fed after is plain from a stranger.
    #[cfg(feature = "auth")]
    pub(super) fn authenticate(&mut self, mode: crate::AuthMode) {
        use crate::auth::engine::{os_random, Engine};
        use crate::auth::store::{Epoch, Record};
        #[derive(Debug)]
        struct Nowhere;
        impl crate::AuthStore for Nowhere {
            fn load(&self) -> std::io::Result<Option<Vec<u8>>> {
                Ok(None)
            }
            fn save(&self, _: &[u8]) -> std::io::Result<()> {
                Ok(())
            }
            fn clear(&self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut engine = Engine::new(
            std::sync::Arc::new(Nowhere),
            self.state.uid,
            os_random,
            std::time::Instant::now(),
        );
        engine.set_record(Record {
            current: Some(Epoch {
                number: 1,
                key: [0xC0; 32],
            }),
            mode,
            ..Record::default()
        });
        self.state.auth = Some(std::sync::Arc::new(std::sync::Mutex::new(engine)));
    }

    /// A registry whose only known peer will be `uid_n(n)`.
    pub(super) fn new(n: u8) -> Self {
        Self {
            // A client uid no fixture uses, so nothing is mistaken for this
            // client's own frame and dropped.
            state: State::new(uid_n(0xFE)),
            events: Vec::new(),
            sender: uid_n(n),
        }
    }

    pub(super) fn feed(&mut self, op: Opcode, payload: &[u8]) {
        self.feed_as(self.sender, op, payload);
    }

    pub(super) fn feed_as(&mut self, sender: DeviceUid, op: Opcode, payload: &[u8]) {
        self.feed_full(sender, op, PROTOCOL_VERSION, payload, Instant::now());
    }

    /// Registers a controller, which units take commands for each other from,
    /// and returns its uid.
    pub(super) fn controller(&mut self) -> DeviceUid {
        let controller = uid_n(0xC1);
        self.feed_as(
            controller,
            crate::wire::op::SYS_HELLO,
            &hello_payload(0x2F, "Ctrl", "CTRL00C1", "4.8.0", DeviceFeature::MANAGER),
        );
        controller
    }

    /// Feeds an audio features or links report, naming its sender at 4 as a
    /// unit does.
    pub(super) fn feed_audio_report(&mut self, payload: &[u8]) {
        let mut p = payload.to_vec();
        p[4..20].copy_from_slice(self.sender.as_bytes());
        self.feed(crate::wire::op::V2IP_AUDIO, &p);
    }

    pub(super) fn feed_proto(&mut self, op: Opcode, protocol: u16, payload: &[u8]) {
        self.feed_full(self.sender, op, protocol, payload, Instant::now());
    }

    pub(super) fn feed_at(&mut self, op: Opcode, payload: &[u8], timestamp: Instant) {
        self.feed_full(self.sender, op, PROTOCOL_VERSION, payload, timestamp);
    }

    pub(super) fn feed_full(
        &mut self,
        sender: DeviceUid,
        op: Opcode,
        protocol: u16,
        payload: &[u8],
        timestamp: Instant,
    ) {
        let data = datagram(sender, op, protocol, payload);
        let address = Some(Ipv4Addr::new(10, 8, 8, 9));
        let events = process_frame(&mut self.state, &data, address, timestamp);
        self.events.extend(events);
    }

    /// Announces `sender` as a device with the given advertisement.
    pub(super) fn hello(&mut self, protocol: u16, name: &str, serial: &str, f: DeviceFeature) {
        let payload = hello_payload(protocol, name, serial, "4.8.0", f);
        self.feed(crate::wire::op::SYS_HELLO, &payload);
    }

    pub(super) fn device(&self) -> &Device {
        self.state
            .device(self.sender)
            .expect("device not registered")
    }

    pub(super) fn bay(&self, port: u16) -> &Bay {
        self.device().bay(port).expect("bay not registered")
    }

    /// Whether the device is fully described, judged now.
    pub(super) fn complete(&self) -> bool {
        self.device().configuration_complete(Instant::now())
    }

    /// Moves the device's registration `age` into the past, so a window
    /// measured from it has had that long to expire in.
    pub(super) fn age(&mut self, age: Duration) {
        let device = self
            .state
            .device_mut(self.sender)
            .expect("device not registered");
        device.first_seen = device
            .first_seen
            .checked_sub(age)
            .expect("the test clock cannot predate the process");
    }

    /// Whether an event matching `pred` was produced.
    pub(super) fn saw(&self, pred: impl Fn(&Event) -> bool) -> bool {
        self.events.iter().any(pred)
    }
}
