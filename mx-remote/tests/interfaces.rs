// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Clients on interfaces other than loopback, in a network namespace that
//! holds nothing but a pair of virtual interfaces wired to each other.
//!
//! Each test runs itself again under `unshare`, which needs no privilege, and
//! only that run opens a client. A host that makes no such namespace skips it.
#![cfg(target_os = "linux")]

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mx_remote::{Config, DeviceUid, Remote};
use socket2::{Domain, Socket, Type};

/// Set in the run inside the namespace.
const INSIDE: &str = "MXR_TEST_NAMESPACE";

/// How long a client gets to hear another. A hello goes every 5 s at most.
const HEARD: Duration = Duration::from_secs(12);

/// Runs a shell command, which has to succeed.
fn sh(command: &str) {
    let status = Command::new("sh").args(["-ec", command]).status();
    assert!(status.expect("no shell").success(), "failed: {command}");
}

/// Whether this is the run inside the namespace, with `va` and `vb` wired to
/// each other. Outside it, runs `test` there and reports how that went.
fn inside(test: &str) -> bool {
    if std::env::var_os(INSIDE).is_none() {
        let unshared = |args: &[&std::ffi::OsStr]| {
            let mut c = Command::new("unshare");
            c.arg("-rn").args(args).env(INSIDE, "1");
            c
        };
        let probe = "ip link add va type veth peer name vb";
        let made = unshared(&["sh".as_ref(), "-c".as_ref(), probe.as_ref()]).output();
        if !made.is_ok_and(|o| o.status.success()) {
            eprintln!("skipped: no network namespace with virtual interfaces here");
            return false;
        }
        let exe = std::env::current_exe().expect("this test has no path");
        let out = unshared(&[exe.as_os_str(), "--exact".as_ref(), test.as_ref()])
            .output()
            .expect("could not run in the namespace");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && text.contains("1 passed"),
            "in the namespace:\n{text}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        return false;
    }
    // Nothing may open on a host's own interfaces, whoever set the variable.
    let devices = std::fs::read_to_string("/proc/self/net/dev").expect("no interface list");
    let names: Vec<&str> = devices
        .lines()
        .skip(2)
        .filter_map(|l| l.split(':').next().map(str::trim))
        .collect();
    assert_eq!(names, ["lo"], "not in a namespace of its own");
    // Both ends are this host's, which otherwise drops what it sent itself.
    sh("ip link set lo up
        ip link add va type veth peer name vb
        for c in all default va vb; do
            echo 1 > /proc/sys/net/ipv4/conf/$c/accept_local
            echo 0 > /proc/sys/net/ipv4/conf/$c/rp_filter
        done
        ip link set va up
        ip link set vb address 02:00:00:00:00:0b up");
    true
}

fn uid(n: u8) -> DeviceUid {
    DeviceUid::from_array([n; 16])
}

/// A client on the interface named `interface`, not started.
fn client(n: u8, interface: &str, change: impl FnOnce(&mut Config)) -> Remote {
    let mut config = Config::default();
    config.uid = Some(uid(n));
    config.interface = Some(interface.to_owned());
    change(&mut config);
    Remote::new(config, Arc::new(())).expect("no client")
}

fn started(remote: Remote) -> Remote {
    remote.start().expect("the client did not start");
    remote
}

/// Whether `done` comes true in time.
fn within(time: Duration, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + time;
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
}

/// Takes what is broadcast to `address` alone.
fn broadcasts_to(address: Ipv4Addr) -> UdpSocket {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, None).expect("no socket");
    socket.set_reuse_address(true).expect("not shared");
    let at = SocketAddrV4::new(address, 8811);
    socket.bind(&at.into()).expect("not bound");
    socket.set_read_timeout(Some(HEARD)).expect("no timeout");
    socket.into()
}

/// The sender of the next frame `socket` takes.
fn sender(socket: &UdpSocket) -> Option<DeviceUid> {
    let mut buf = [0u8; 2048];
    let (n, _) = socket.recv_from(&mut buf).ok()?;
    let uid = <[u8; 16]>::try_from(buf[..n].get(4..20)?).ok()?;
    Some(DeviceUid::from_array(uid))
}

/// A name decides the broadcast address too, whatever address is given
/// beside it.
#[test]
fn a_named_interface_wins_over_an_address() {
    if !inside("a_named_interface_wins_over_an_address") {
        return;
    }
    sh("ip addr add 10.9.0.1/24 dev va; ip addr add 10.8.0.1/24 dev vb");
    let own_subnet = broadcasts_to(Ipv4Addr::new(10, 9, 0, 255));
    let named = started(client(1, "va", |c| {
        c.local_ip = Some(Ipv4Addr::new(10, 8, 0, 1));
    }));
    assert_eq!(sender(&own_subnet), Some(uid(1)));
    let peer = started(client(2, "vb", |_| {}));
    assert!(
        within(HEARD, || named.device(uid(2)).is_some()
            && peer.device(uid(1)).is_some()),
        "the two did not hear each other"
    );
}

/// An interface without an address carries a client both ways.
#[test]
fn an_interface_without_an_address_carries_a_client() {
    if !inside("an_interface_without_an_address_carries_a_client") {
        return;
    }
    sh("ip addr add 10.9.0.2/24 dev vb");
    let limited = broadcasts_to(Ipv4Addr::BROADCAST);
    let bare = started(client(1, "va", |_| {}));
    assert_eq!(sender(&limited), Some(uid(1)));
    let peer = started(client(2, "vb", |_| {}));
    assert!(
        within(HEARD, || bare.device(uid(2)).is_some()),
        "the client without an address heard nothing"
    );
    assert!(
        within(HEARD, || peer.device(uid(1)).is_some()),
        "the client without an address was not heard"
    );
    let missing = client(3, "absent0", |_| {});
    let error = missing.start().expect_err("started on no interface");
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

/// The source address of a hello is read, also after the interface it comes
/// in on was down.
#[test]
fn a_hello_is_captured_after_its_interface_was_down() {
    if !inside("a_hello_is_captured_after_its_interface_was_down") {
        return;
    }
    sh("ip addr add 10.9.0.1/24 dev va; ip addr add 10.9.1.1/24 dev vb");
    let remote = started(client(1, "va", |c| c.capture_hello_mac = true));
    let _peer = started(client(2, "vb", |_| {}));
    let mac = || remote.device(uid(2)).and_then(|d| d.mac).map(|m| m.0);
    let first = Some([2, 0, 0, 0, 0, 0x0B]);
    assert!(
        within(HEARD, || mac() == first),
        "not captured: {:?}",
        mac()
    );

    sh("ip link set va down; ip link set vb down
        ip link set vb address 02:00:00:00:00:0c; sleep 1
        ip link set va up; ip link set vb up");
    let second = Some([2, 0, 0, 0, 0, 0x0C]);
    assert!(within(HEARD, || mac() == second), "stopped at {:?}", mac());
}
