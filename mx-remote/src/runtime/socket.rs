// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What only a real socket can answer: that two clients on one host both get
//! every frame, that an announcement reaches the wire rather than merely
//! passing the gate, and that what arrives on the wire reaches the registry.
//!
//! A scratch group and port throughout, deliberately not the MX Remote ones, so
//! these never put a frame on a live AV network. Each test gets a group of its
//! own as well as a port: membership is a property of the interface, so a group
//! another test still holds is delivered to every socket bound to the port
//! whether this one joined it or not.
//!
//! Every test here proves the host with sockets this library did not build
//! before it asks anything of one it did. That is what separates "this host
//! does not loop multicast back" from "the library never sent, never joined or
//! never decoded", and the second is the only one these tests exist to find.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use socket2::{Domain, SockAddr, Socket, Type};

use crate::testing::uid_n;
use crate::wire::{op, HEADER_LEN};

use super::schedule::{HELLO_BASE, HELLO_JITTER};
use super::tests::hello_datagram;
use super::*;

/// A group and a port, unique to one test. See the module documentation for
/// why the group cannot be shared.
#[derive(Clone, Copy)]
struct Scratch {
    group: Ipv4Addr,
    port: u16,
}

const FANOUT: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 99),
    port: 18812,
};
const TO_THE_WIRE: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 98),
    port: 18813,
};
const RE_ARM: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 97),
    port: 18814,
};
const FROM_THE_WIRE: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 96),
    port: 18815,
};
const UNBLOCKED: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 95),
    port: 18816,
};
/// Where the host is proved for the test that then asks something of a group
/// nothing else has joined. Looping multicast back is a property of the
/// interface rather than of one group, so proving it here settles it there.
const LOOPBACK_PROOF: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 94),
    port: 18817,
};

const PATHS: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 93),
    port: 18818,
};

/// The port of the arrival test, which sends unicast only and so needs no
/// group.
const ARRIVAL_PORT: u16 = 18820;

const ANNOUNCED_ONLY: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 92),
    port: 18823,
};
const ANNOUNCED_LATER: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 91),
    port: 18824,
};

const RELAYED: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 90),
    port: 18825,
};

const ANNOUNCED_UID: Scratch = Scratch {
    group: Ipv4Addr::new(239, 255, 77, 89),
    port: 18826,
};

/// How long a test waits for a datagram it expects to arrive.
const DELIVERY: Duration = Duration::from_secs(2);

/// How long a frame sent right after another may still take to arrive.
const SETTLE: Duration = Duration::from_millis(300);

/// What the probe carries. Not a frame: nothing under test should decode it.
const PING: &[u8] = b"ping";

fn conn(at: Scratch) -> Option<Conn> {
    Conn::open(at.group, at.port, Some(Ipv4Addr::LOCALHOST), None).ok()
}

/// Reports that the host could not answer the question, which the harness has
/// no way to say for itself.
///
/// Every early return here is one of these, and every one is about the host.
/// Once the probe has landed, silence is the library's and is asserted on.
fn skipped(why: &str) {
    eprintln!("skipped: {why}");
}

fn opcode_of(frame: &[u8]) -> Option<u16> {
    frame
        .get(20..22)
        .and_then(|b| <[u8; 2]>::try_from(b).ok())
        .map(u16::from_le_bytes)
}

/// A sender and a listener that owe this library nothing.
///
/// The listener joins the group itself, so between them they answer one
/// question: does this host loop multicast back on this interface? A library
/// that sent nothing, joined nothing or decoded nothing would otherwise be able
/// to hide behind a negative answer.
struct Probe {
    sender: UdpSocket,
    listener: UdpSocket,
    group: SocketAddrV4,
}

/// A multicast sender pinned to the interface the library will use, so what it
/// sends reaches the same place the library is listening.
fn sender(at: Scratch) -> Option<(UdpSocket, SocketAddrV4)> {
    let local = Ipv4Addr::LOCALHOST;
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, None).ok()?;
    socket
        .bind(&SockAddr::from(SocketAddrV4::new(local, 0)))
        .ok()?;
    socket.set_multicast_if_v4(&local).ok()?;
    socket.set_multicast_loop_v4(true).ok()?;
    Some((socket.into(), SocketAddrV4::new(at.group, at.port)))
}

impl Probe {
    fn open(at: Scratch) -> Option<Self> {
        let local = Ipv4Addr::LOCALHOST;
        let (sender, group) = sender(at)?;

        let listener = Socket::new(Domain::IPV4, Type::DGRAM, None).ok()?;
        listener.set_reuse_address(true).ok()?;
        listener
            .bind(&SockAddr::from(SocketAddrV4::new(
                Ipv4Addr::UNSPECIFIED,
                at.port,
            )))
            .ok()?;
        listener.join_multicast_v4(&at.group, &local).ok()?;
        listener.set_read_timeout(Some(DELIVERY)).ok()?;

        Some(Self {
            sender,
            listener: listener.into(),
            group,
        })
    }

    fn send(&self, data: &[u8]) -> bool {
        self.sender.send_to(data, self.group).is_ok()
    }

    /// Reads one datagram, or `None` once nothing has arrived for [`DELIVERY`].
    fn recv(&self) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; 2048];
        let (n, _) = self.listener.recv_from(&mut buf).ok()?;
        buf.truncate(n);
        Some(buf)
    }

    /// Whether this host loops multicast back on this interface.
    fn host_loops_back(&self) -> bool {
        self.send(PING) && self.recv().is_some()
    }
}

/// Guards the receive path against `SO_REUSEPORT`.
///
/// `SO_REUSEADDR` gives every socket bound to the same address a copy of each
/// datagram. `SO_REUSEPORT` instead puts them in a reuseport group and hashes
/// each datagram to exactly one member, multicast included - so a second client
/// on the same host would silently take half of this one's frames.
#[test]
fn two_clients_on_one_host_each_get_every_frame() {
    const SENT: usize = 20;

    let Some(a) = conn(FANOUT) else {
        return skipped("no usable multicast interface");
    };
    let b = conn(FANOUT).expect("a second client could not bind alongside the first");

    for (which, c) in [("first", &a), ("second", &b)] {
        assert_eq!(c.multicast_ttl().ok(), Some(64), "units use 64 hops");
        assert_eq!(
            c.reuse_port().ok(),
            Some(false),
            "the {which} socket is in a reuseport group: receive would be split \
             with any other client on this host"
        );
    }

    let Some(probe) = Probe::open(FANOUT) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }

    // The probe's own ping is already in both buffers; it is not one of the
    // twenty being counted.
    for c in [&a, &b] {
        while c.recv_within(Duration::from_millis(50)).is_some() {}
    }

    let readers: Vec<_> = [a, b]
        .into_iter()
        .map(|c| {
            std::thread::spawn(move || {
                let mut got = 0;
                while c.recv_within(Duration::from_millis(700)).is_some() {
                    got += 1;
                }
                got
            })
        })
        .collect();

    for _ in 0..SENT {
        assert!(
            probe.send(PING),
            "the probe reached its own listener, so this send must go too"
        );
        std::thread::sleep(Duration::from_millis(2));
    }

    let counts: Vec<usize> = readers
        .into_iter()
        .map(|r| r.join().expect("a reader thread panicked"))
        .collect();
    assert!(
        counts.iter().all(|&n| n == SENT),
        "receive is partitioned rather than fanned out: {counts:?} of {SENT} sent"
    );
}

/// The last layer of the send path: that an announcement actually reaches the
/// socket.
///
/// The transmit tap sits inside the send, after the protocol gate and before
/// the write, so it proves what would be sent and not that anything was.
/// Between the tap and the wire sit a missing-socket check and the socket call,
/// and "reported success for a frame never written" is a real failure - the
/// Python port had exactly that, from a length comparison that could never
/// match.
#[test]
fn an_announcement_reaches_the_wire() {
    let Some(probe) = Probe::open(TO_THE_WIRE) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }

    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(210)),
            target_ip: Some(TO_THE_WIRE.group),
            port: Some(TO_THE_WIRE.port),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");

    // Bounded by a deadline rather than by silence: the client keeps
    // announcing and re-discovering, so a run that never sees a hello would
    // otherwise never stop hearing anything either.
    let deadline = Instant::now() + DELIVERY;
    let mut seen = Vec::new();
    while Instant::now() < deadline && !seen.contains(&op::SYS_HELLO.0) {
        let Some(frame) = probe.recv() else { break };
        assert!(
            frame.len() >= HEADER_LEN,
            "received {} bytes, too short for a frame",
            frame.len()
        );
        seen.extend(opcode_of(&frame));
    }
    remote.close();

    assert!(
        seen.contains(&op::SYS_HELLO.0),
        "the client started but nothing it announced reached the socket; saw {seen:x?}"
    );
}

/// The last layer of the receive path: that a datagram on the wire reaches the
/// registry.
///
/// Every other test enters at `process_datagram`, one level below the receive
/// thread. Without this, deleting the decode from that loop - or the group join
/// from the socket - leaves the whole suite green, because the pieces work and
/// the client hears nothing. It is the only test that asks for delivery on a
/// group it has not joined itself, which is what leaves the client's own join
/// as the thing being tested.
#[test]
fn a_frame_on_the_wire_reaches_the_registry() {
    let Some(probe) = Probe::open(LOOPBACK_PROOF) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }
    // On its own group, where the client's socket is the only member: a
    // listener of this test's own would join the group on the interface and
    // deliver to the client whether the client joined or not.
    let (sender, group) = sender(FROM_THE_WIRE).expect("the probe was pinned, so this pins too");

    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(230)),
            target_ip: Some(FROM_THE_WIRE.group),
            port: Some(FROM_THE_WIRE.port),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");

    let peer = uid_n(231);
    let hello = hello_datagram(peer, "Peer", "WR0001");
    let deadline = Instant::now() + DELIVERY;
    let mut seen = None;
    while Instant::now() < deadline && seen.is_none() {
        sender
            .send_to(&hello, group)
            .expect("the probe reached its own listener, so this send must go too");
        std::thread::sleep(Duration::from_millis(50));
        seen = remote.device(peer);
    }
    remote.close();

    let device = seen.expect(
        "this host loops multicast back, so the frame was either never delivered to \
         the client's socket or never decoded",
    );
    assert_eq!(device.serial, "WR0001");
}

/// The other direction of the re-arm: a send that succeeds must consume the
/// interval, or the probe loop would announce on every tick. Needs a real
/// socket, since the failure path is what a client without one exercises.
#[test]
fn a_successful_announcement_re_arms_the_timer() {
    let Some(conn) = conn(RE_ARM) else {
        return skipped("no usable multicast interface");
    };
    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(220)),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    lock(&remote.shared.tx).set_conn(Some(conn));
    lock(&remote.shared.schedule).set_hello_timer(None, Duration::ZERO);

    remote.shared.announce();

    let (last, interval) = lock(&remote.shared.schedule).hello_timer();
    assert!(
        last.is_some_and(|t| t <= Instant::now()),
        "a successful send did not record the announcement"
    );
    assert!(
        (HELLO_BASE..=HELLO_BASE + HELLO_JITTER).contains(&interval),
        "interval after a successful send = {interval:?}, want it re-drawn in range"
    );
}

/// Sending must not wait on the receive thread.
///
/// That thread spends nearly all of its time parked in the kernel, waiting out
/// a read timeout. Were it to hold the transmit lock while it waited, every
/// send would queue behind it for up to that timeout - which no test of what
/// reaches the wire would notice, because everything still arrives, late.
#[test]
fn a_send_does_not_wait_for_the_receive_thread() {
    const SENDS: u32 = 10;
    /// Well under one read timeout, and far under the many that a send
    /// queueing behind each read would cost.
    const BUDGET: Duration = Duration::from_millis(500);

    let Some(conn) = conn(UNBLOCKED) else {
        return skipped("no usable multicast interface");
    };
    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(240)),
            target_ip: Some(UNBLOCKED.group),
            port: Some(UNBLOCKED.port),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    lock(&remote.shared.tx).set_conn(Some(conn));
    remote
        .spawn_workers(None)
        .expect("the worker threads could not start");
    // Long enough for the receive thread to reach the read it parks in.
    std::thread::sleep(Duration::from_millis(50));

    let started = Instant::now();
    for _ in 0..SENDS {
        remote.discover().expect("the socket is open");
    }
    let elapsed = started.elapsed();
    remote.close();

    assert!(
        elapsed < BUDGET,
        "{SENDS} sends took {elapsed:?}, so each one waited on the receive thread"
    );
}

/// A datagram's path is where it was sent: one to the group came by
/// multicast, and one to this host on the same port by broadcast, as a unit
/// judges it by the frame's destination hardware address.
#[test]
fn a_datagram_s_path_is_where_it_was_sent() {
    let Some(probe) = Probe::open(PATHS) else {
        return skipped("no interface to probe multicast on");
    };
    if !probe.host_loops_back() {
        return skipped("this host does not loop multicast back");
    }
    let Some(c) = conn(PATHS) else {
        return skipped("the scratch port could not be bound");
    };
    let path_of = |payload: &[u8]| {
        let mut buf = vec![0u8; 2048];
        let deadline = Instant::now() + DELIVERY;
        while Instant::now() < deadline {
            if let Ok(Some((data, _, path))) = c.recv(&mut buf) {
                if data == payload {
                    return Some(path);
                }
            }
        }
        None
    };

    let unicast = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback socket binds");
    unicast
        .send_to(b"unicast", (Ipv4Addr::LOCALHOST, PATHS.port))
        .expect("a loopback send goes");
    assert_eq!(path_of(b"unicast"), Some(Path::Broadcast));

    assert!(probe.send(b"multicast"));
    assert_eq!(path_of(b"multicast"), Some(Path::Multicast));
}

/// A selected interface is the only one datagrams are taken from: an
/// endpoint on `lo` takes a datagram that arrived there, and one that arrived
/// on any other interface is dropped, though the socket is bound to every
/// address.
///
/// Only the first half has a socket: a test never opens one off loopback, so
/// the drop is pinned on the rule the receive path applies to each datagram's
/// arrival index.
#[test]
fn a_datagram_on_another_interface_is_dropped() {
    let c = Conn::open(
        Ipv4Addr::LOCALHOST,
        ARRIVAL_PORT,
        Some(Ipv4Addr::LOCALHOST),
        None,
    )
    .expect("the arrival port binds");
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback socket binds");
    sender
        .send_to(PING, (Ipv4Addr::LOCALHOST, ARRIVAL_PORT))
        .expect("a loopback send goes");
    let mut buf = vec![0u8; 2048];
    let deadline = Instant::now() + DELIVERY;
    let mut taken = false;
    while Instant::now() < deadline && !taken {
        taken = matches!(c.recv(&mut buf), Ok(Some((data, _, _))) if data == PING);
    }
    assert!(taken, "dropped on its own interface");

    let lo = crate::wire::index_holding(Ipv4Addr::LOCALHOST).expect("lo has an index");
    assert!(crate::wire::arrived_on(Some(lo), lo));
    assert!(
        !crate::wire::arrived_on(Some(lo), lo + 1),
        "taken from another interface"
    );
    assert!(
        crate::wire::arrived_on(None, lo + 1),
        "no interface selected took nothing"
    );
}

/// An interface this client only announces itself on gets the hello, less
/// the features that invite a unit to act on it, from a socket of its own
/// rather than the endpoint on the protocol port. It gets no
/// `CONTROLLER_STATE` hello, which the endpoint does send.
///
/// The announced interface is the one the endpoint is on too, so the same
/// listener hears both, told apart by the port they come from.
#[test]
fn an_interface_only_announced_on_gets_the_hello_alone() {
    let Some(probe) = Probe::open(ANNOUNCED_ONLY) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }
    let Some(interface) = crate::wire::name_holding(Ipv4Addr::LOCALHOST) else {
        return skipped("the loopback interface has no name");
    };

    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(211)),
            target_ip: Some(ANNOUNCED_ONLY.group),
            port: Some(ANNOUNCED_ONLY.port),
            osd_sync: true,
            dedicated_controller: true,
            announce_interfaces: vec![interface],
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");

    let features_of = |frame: &[u8]| {
        frame
            .get(HEADER_LEN + 50..HEADER_LEN + 54)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(|b| DeviceFeature::from_bits(u32::from_le_bytes(b)))
    };
    let mut endpoint_hello = None;
    let mut announced_hello = None;
    let mut announced_by = None;
    let mut endpoint_controller = false;
    let mut announced_controller = false;
    let mut buf = vec![0u8; 2048];
    let deadline = Instant::now() + DELIVERY;
    // The announcing socket would send its copy of a frame right after the
    // endpoint's, so once the endpoint's arrived, a short wait settles it.
    let mut settled: Option<Instant> = None;
    while Instant::now() < settled.unwrap_or(deadline) {
        let Ok((n, from)) = probe.listener.recv_from(&mut buf) else {
            break;
        };
        let frame = &buf[..n];
        let by_endpoint = from.port() == ANNOUNCED_ONLY.port;
        match opcode_of(frame) {
            Some(o) if o == op::SYS_HELLO.0 && by_endpoint => endpoint_hello = features_of(frame),
            Some(o) if o == op::SYS_HELLO.0 => {
                announced_hello = features_of(frame);
                announced_by = frame.get(4..20).map(<[u8]>::to_vec);
            }
            Some(o) if o == op::CONTROLLER_STATE.0 && by_endpoint => endpoint_controller = true,
            Some(o) if o == op::CONTROLLER_STATE.0 => announced_controller = true,
            _ => {}
        }
        if settled.is_none()
            && endpoint_hello.is_some()
            && announced_hello.is_some()
            && endpoint_controller
        {
            settled = Some(Instant::now() + SETTLE);
            let _ = probe.listener.set_read_timeout(Some(SETTLE));
        }
    }
    remote.close();

    let endpoint = endpoint_hello.expect("the endpoint's own hello arrived");
    assert!(
        endpoint.has(DeviceFeature::OSD_SYNC) && endpoint.has(DeviceFeature::MANAGER),
        "the endpoint's hello carries what is left out elsewhere: {endpoint}"
    );
    let announced = announced_hello.expect("no hello from the announcing socket");
    assert!(
        !announced.has(DeviceFeature::OSD_SYNC) && !announced.has(DeviceFeature::MANAGER),
        "the announced hello invites units to act on this client: {announced}"
    );
    assert!(
        announced.has(DeviceFeature::CONFIG_INITIALISED),
        "the announced hello lost what it should keep: {announced}"
    );
    assert_eq!(
        announced_by.as_deref(),
        Some(uid_n(211).as_bytes().as_slice()),
        "without an announce uid, the announced hello goes under this client's own"
    );
    assert!(
        endpoint_controller,
        "no CONTROLLER_STATE hello from the endpoint"
    );
    assert!(
        !announced_controller,
        "the announcing socket sent a CONTROLLER_STATE hello, which keeps a unit there from \
         taking another controller"
    );
}

/// Interfaces named while running are announced on at once.
#[test]
fn an_interface_named_while_running_is_announced_on() {
    let Some(probe) = Probe::open(ANNOUNCED_LATER) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }
    let Some(interface) = crate::wire::name_holding(Ipv4Addr::LOCALHOST) else {
        return skipped("the loopback interface has no name");
    };

    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(212)),
            target_ip: Some(ANNOUNCED_LATER.group),
            port: Some(ANNOUNCED_LATER.port),
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");
    remote.set_announce_interfaces(vec![interface]);

    let mut buf = vec![0u8; 2048];
    let mut announced = false;
    let deadline = Instant::now() + DELIVERY;
    while Instant::now() < deadline && !announced {
        let Ok((n, from)) = probe.listener.recv_from(&mut buf) else {
            break;
        };
        announced =
            from.port() != ANNOUNCED_LATER.port && opcode_of(&buf[..n]) == Some(op::SYS_HELLO.0);
    }
    remote.close();

    assert!(announced, "no hello from the announcing socket");
}

/// Records every frame handed on whole.
#[derive(Default)]
struct Relayed(std::sync::Mutex<Vec<(Vec<u8>, crate::raw::Direction, crate::raw::Endpoint)>>);

impl Relayed {
    fn taken(&self) -> Vec<(Vec<u8>, crate::raw::Direction, crate::raw::Endpoint)> {
        self.0.lock().expect("only locked to push or read").clone()
    }
}

impl EventHandler for Relayed {
    fn on_mesh_frame(
        &self,
        frame: &[u8],
        direction: crate::raw::Direction,
        endpoint: crate::raw::Endpoint,
    ) {
        self.0.lock().expect("only locked to push or read").push((
            frame.to_vec(),
            direction,
            endpoint,
        ));
    }
}

/// The mesh is handed on whole through real sockets: a frame this client
/// wrote as sent, once written, the hello and any other; a frame from
/// another host as received; and
/// neither a raw frame this client relayed, which reaches the wire unchanged,
/// nor anything from this host, the copy of the hello on an announce
/// interface included.
///
/// Every sender here is on this host, so a frame from another host is
/// stood in for by taking this host's addresses as none.
#[test]
fn the_mesh_is_handed_on_whole() {
    use crate::raw::{Direction, Endpoint, RawEndpoints};

    let Some(probe) = Probe::open(RELAYED) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }
    let Some(interface) = crate::wire::name_holding(Ipv4Addr::LOCALHOST) else {
        return skipped("the loopback interface has no name");
    };

    let relayed = Arc::new(Relayed::default());
    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(uid_n(240)),
            target_ip: Some(RELAYED.group),
            port: Some(RELAYED.port),
            announce_interfaces: vec![interface],
            ..Config::default()
        },
        Arc::clone(&relayed) as Arc<dyn EventHandler>,
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");

    let mut buf = vec![0u8; 2048];
    let mut heard = |wanted: &dyn Fn(&[u8], u16) -> bool| {
        let deadline = Instant::now() + DELIVERY;
        while Instant::now() < deadline {
            let Ok((n, from)) = probe.listener.recv_from(&mut buf) else {
                return None;
            };
            if wanted(&buf[..n], from.port()) {
                return Some(buf[..n].to_vec());
            }
        }
        None
    };

    let hello =
        heard(&|frame, port| port == RELAYED.port && opcode_of(frame) == Some(op::SYS_HELLO.0))
            .expect("the client's hello never reached the wire");
    let announced =
        heard(&|frame, port| port != RELAYED.port && opcode_of(frame) == Some(op::SYS_HELLO.0))
            .expect("no hello from the announcing socket");
    let discover =
        heard(&|frame, port| port == RELAYED.port && opcode_of(frame) == Some(op::SYS_DISCOVER.0))
            .expect("the client's discover never reached the wire");

    let driver = hello_datagram(uid_n(241), "driver", "EP0241");
    remote
        .send_raw(&driver, RawEndpoints::Group)
        .expect("the raw frame was not written");
    let wire = heard(&|frame, _| frame == driver.as_slice());
    std::thread::sleep(SETTLE);
    let before = relayed.taken();

    lock(&remote.shared.own_addresses).set(Vec::new(), Instant::now() + Duration::from_secs(3600));
    let peer = hello_datagram(uid_n(242), "unit", "EP0242");
    assert!(probe.send(&peer), "the probe reached its listener before");
    let deadline = Instant::now() + DELIVERY;
    while Instant::now() < deadline && !relayed.taken().iter().any(|(frame, _, _)| *frame == peer) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let after = relayed.taken();
    remote.close();

    assert!(
        before.contains(&(hello.clone(), Direction::Sent, Endpoint::Group)),
        "the hello written was not handed on as sent"
    );
    assert!(
        before.contains(&(discover, Direction::Sent, Endpoint::Group)),
        "the discover written was not handed on as sent"
    );
    assert_eq!(
        wire.as_deref(),
        Some(driver.as_slice()),
        "the raw frame changed on the wire"
    );
    let from_host: Vec<_> = before
        .iter()
        .filter(|(frame, direction, _)| *direction == Direction::Received || *frame == driver)
        .map(|(frame, direction, _)| (opcode_of(frame), *direction))
        .collect();
    assert_eq!(
        from_host,
        vec![],
        "handed on from this host, the relayed frame or the announced hello {:x?}",
        announced.get(20..22)
    );
    assert!(
        after.contains(&(peer, Direction::Received, Endpoint::Group)),
        "a frame from another host was not handed on as received"
    );
}

/// The hello on an announce interface goes under the announce identifier,
/// and the one on the endpoint under this client's own.
#[test]
fn an_announce_interface_hears_the_announce_uid() {
    let Some(probe) = Probe::open(ANNOUNCED_UID) else {
        return skipped("the probe cannot be pinned to a multicast interface");
    };
    if !probe.host_loops_back() {
        return skipped("no multicast loopback delivery");
    }
    let Some(interface) = crate::wire::name_holding(Ipv4Addr::LOCALHOST) else {
        return skipped("the loopback interface has no name");
    };

    let (own, alias) = (uid_n(254), uid_n(255));
    let remote = Remote::new(
        Config {
            local_ip: Some(Ipv4Addr::LOCALHOST),
            uid: Some(own),
            announce_uid: Some(alias),
            target_ip: Some(ANNOUNCED_UID.group),
            port: Some(ANNOUNCED_UID.port),
            announce_interfaces: vec![interface],
            ..Config::default()
        },
        Arc::new(()),
    )
    .expect("a client given its own uid reads nothing from disk");
    remote
        .start()
        .expect("the client could not open its socket");

    let sender_of = |frame: &[u8]| {
        frame
            .get(4..20)
            .and_then(|b| <[u8; 16]>::try_from(b).ok())
            .map(DeviceUid::from_array)
    };
    let mut endpoint_hello = None;
    let mut announced_hello = None;
    let mut buf = vec![0u8; 2048];
    let deadline = Instant::now() + DELIVERY;
    while Instant::now() < deadline && (endpoint_hello.is_none() || announced_hello.is_none()) {
        let Ok((n, from)) = probe.listener.recv_from(&mut buf) else {
            break;
        };
        let frame = &buf[..n];
        if opcode_of(frame) != Some(op::SYS_HELLO.0) {
            continue;
        }
        if from.port() == ANNOUNCED_UID.port {
            endpoint_hello = sender_of(frame);
        } else {
            announced_hello = sender_of(frame);
        }
    }
    remote.close();

    assert_eq!(endpoint_hello, Some(own), "the endpoint's hello");
    assert_eq!(announced_hello, Some(alias), "the announced hello");
}
