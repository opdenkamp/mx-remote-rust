// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Pairs with a controller of the keys as a management application, then
//! reports the mesh keys it holds and every frame-authentication event.
//!
//! The controller must first allow this client's uid to pair, which is an
//! installer action there: with the claim code this prints, or without one
//! when `nocode` opens this client's no-code window. The record is kept in
//! `store`, and the uid it is paired to in `store.uid`, so a second run
//! starts paired.
//!
//! Usage: `cargo run --features auth --example auth_pair <interface-address>
//! <controller-uid> <store> [seconds] [nocode]`

use std::net::Ipv4Addr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use mx_remote::{AuthEvent, Config, DeviceUid, EventHandler, FileAuthStore, Remote};

static CLIENT: OnceLock<Arc<Remote>> = OnceLock::new();

struct Printer;

impl EventHandler for Printer {
    fn on_auth(&self, event: AuthEvent) {
        println!("event: {event:?}");
        if event == AuthEvent::Changed {
            if let Some(status) = CLIENT.get().and_then(|c| c.auth_status()) {
                println!(
                    "  mode {:?}, epoch {}, controller {}, {} keyed peers, {} frames verified",
                    status.mode,
                    status.epoch,
                    status.controller.map_or("none".to_owned(), |c| format!(
                        "{} ({})",
                        c.uid, c.fingerprint
                    )),
                    status.peers.len(),
                    status.verified_frames,
                );
            }
        }
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, address, controller, store, rest @ ..] = &args[..] else {
        eprintln!(
            "usage: auth_pair <interface-address> <controller-uid> <store> [seconds] [nocode]"
        );
        std::process::exit(2);
    };
    let address: Ipv4Addr = address.parse().expect("an IPv4 address");
    let controller: DeviceUid = controller.parse().expect("a dotted-hex uid");
    let seconds: u64 = rest.first().map_or(120, |s| s.parse().expect("seconds"));

    let mut config = Config::default();
    config.local_ip = Some(address);
    config.auth = Some(Arc::new(FileAuthStore::new(store)));
    // Its own identifier beside the record: the keys are paired to it.
    config.uid_path = Some(format!("{store}.uid").into());
    let remote = Arc::new(Remote::new(config, Arc::new(Printer))?);
    let _ = CLIENT.set(Arc::clone(&remote));

    remote.auth_public_key().expect("auth is configured");
    let fingerprint = remote.auth_status().and_then(|s| s.fingerprint);
    println!("uid {}", remote.uid());
    println!("fingerprint {}", fingerprint.unwrap_or_default());
    if let Some(code) = remote.auth_claim_code().expect("auth is configured") {
        println!("claim code {code}");
        if rest.get(1).is_some_and(|a| a == "nocode") {
            remote.auth_allow_no_code().expect("unpaired");
            println!("pairing without the code allowed for 10 minutes");
        }
    }
    remote.auth_expect_pairing(Some(controller));
    remote.start()?;

    std::thread::sleep(Duration::from_secs(seconds));
    if let Some(s) = remote.auth_status() {
        println!(
            "final: mode {:?}, epoch {} (next {}), {} frames verified",
            s.mode, s.epoch, s.next_epoch, s.verified_frames
        );
        for peer in &s.peers {
            println!("  keyed peer {}  {}", peer.uid, peer.fingerprint);
        }
    }
    remote.close();
    Ok(())
}
