// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! Peer mode over real sockets, against a stand-in controller on loopback:
//! pairing, the join, a frame each way, `INFO`, and `LEAVE` on close.
//!
//! Each stand-in binds its own loopback address on the proxy port and the
//! clients every address on it, so each takes only what is sent to it.
//! Linux-only: other hosts give no 127.0.0.2.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::crypto::{
    controller_proof, driver_proof, open, paired_proof, pairing_key, public_key, seal, session_key,
    Key,
};
use super::{ProxyConfig, ProxyJoinStatus};
use crate::raw::FrameHeader;
use crate::runtime::tests::hello_datagram;
use crate::testing::uid_n;
use crate::wire::DeviceUid;
use crate::{Config, EventHandler, Remote};

const CONTROLLER: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
const PORT: u16 = 18830;
/// The drivers' X25519 secret, and the stand-in controller's.
const SECRET: [u8; 32] = [0x5C; 32];
const CONTROLLER_SECRET: [u8; 32] = [0x3A; 32];

/// The stand-in controller's public key.
fn pc() -> [u8; 32] {
    public_key(&CONTROLLER_SECRET)
}

/// The pairing key of `driver` with the stand-in controller `uplink`.
fn key(driver: DeviceUid, uplink: DeviceUid) -> Key {
    pairing_key(&SECRET, &pc(), driver, uplink).expect("a pairing key")
}

#[derive(Default)]
struct Statuses(Mutex<Vec<ProxyJoinStatus>>);

impl EventHandler for Statuses {
    fn on_proxy_join_status(&self, status: ProxyJoinStatus) {
        self.0.lock().expect("only pushed to").push(status);
    }
}

fn proxy(sender: DeviceUid, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0; FrameHeader::LEN];
    FrameHeader {
        protocol: 0x36,
        sender,
        opcode: 0x59,
        payload_len: payload.len() as u16,
    }
    .write_into(&mut f);
    f.extend_from_slice(payload);
    f
}

/// What the stand-in reads next, skipping nothing: `None` once nothing
/// arrives for two seconds.
fn next(socket: &UdpSocket) -> Option<(Vec<u8>, SocketAddrV4)> {
    let mut buf = vec![0u8; 2048];
    match socket.recv_from(&mut buf) {
        Ok((n, std::net::SocketAddr::V4(from))) => Some((buf[..n].to_vec(), from)),
        _ => None,
    }
}

/// A stand-in controller's socket at `address` on `port`, sharing the port
/// as the clients' does.
fn stand_in(address: Ipv4Addr, port: u16) -> Option<UdpSocket> {
    use socket2::{Domain, Protocol, SockAddr, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
    socket.set_reuse_address(true).ok()?;
    socket
        .bind(&SockAddr::from(SocketAddrV4::new(address, port)))
        .ok()?;
    let socket: UdpSocket = socket.into();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("a timeout");
    Some(socket)
}

/// A started peer, as `driver`, of the controller `uplink` at `address` on
/// `port`, paired with it.
fn peer(
    driver: DeviceUid,
    uplink: DeviceUid,
    address: Ipv4Addr,
    port: u16,
) -> (Remote, Arc<Statuses>) {
    peer_pinning(driver, uplink, address, port, Some(pc()))
}

/// A started peer, as `driver`, of the controller `uplink` at `address` on
/// `port`, with `controller_key` pinned.
fn peer_pinning(
    driver: DeviceUid,
    uplink: DeviceUid,
    address: Ipv4Addr,
    port: u16,
    controller_key: Option<[u8; 32]>,
) -> (Remote, Arc<Statuses>) {
    let statuses = Arc::new(Statuses::default());
    let mut config = ProxyConfig::new(address, uplink, SECRET, "driver");
    config.controller_key = controller_key;
    config.port = port;
    let remote = Remote::new(
        Config {
            uid: Some(driver),
            local_ip: Some(Ipv4Addr::LOCALHOST),
            proxy: Some(config),
            ..Config::default()
        },
        Arc::clone(&statuses) as Arc<dyn EventHandler>,
    )
    .expect("a peer");
    remote.start().expect("the peer starts");
    (remote, statuses)
}

/// Takes the `JOIN` that reached `controller` from `driver`, asserting it
/// came from the proxy port, and answers it through to a `RESULT 0` with a
/// 60 s lease, as `uplink`. Returns where the client is and the nonces.
fn accept_join(
    controller: &UdpSocket,
    port: u16,
    driver: DeviceUid,
    uplink: DeviceUid,
) -> (SocketAddrV4, [u8; 16], [u8; 16]) {
    let (join, peer) = next(controller).expect("no JOIN");
    assert_eq!(peer.port(), port, "the JOIN came from another port");
    assert_eq!(&join[24..26], &[1, 2], "not a JOIN");
    let nd: [u8; 16] = join[26..42].try_into().expect("a nonce");
    let nc = [0x3C; 16];
    let mut challenge = vec![2];
    challenge.extend_from_slice(&nd);
    challenge.extend_from_slice(&nc);
    controller
        .send_to(&proxy(uplink, &challenge), peer)
        .expect("sent");

    let (proof, _) = next(controller).expect("no PROOF");
    assert_eq!(
        &proof[24 + 33..24 + 65],
        &driver_proof(&key(driver, uplink), &nd, &nc, driver, uplink)[..]
    );
    let mut result = vec![4, 0, 0, 60];
    result.extend_from_slice(&nd);
    result.extend_from_slice(&nc);
    result.extend_from_slice(&controller_proof(
        &key(driver, uplink),
        &nd,
        &nc,
        driver,
        uplink,
        60,
    ));
    controller
        .send_to(&proxy(uplink, &result), peer)
        .expect("sent");
    (peer, nd, nc)
}

/// `inner` as the controller `uplink` seals it for `driver` at `counter`.
fn sealed(
    driver: DeviceUid,
    uplink: DeviceUid,
    (nd, nc): ([u8; 16], [u8; 16]),
    counter: u64,
    inner: &[u8],
) -> Vec<u8> {
    let c2d = session_key(&key(driver, uplink), &nd, &nc, driver, uplink, b"c2d");
    let mut f = proxy(uplink, &[0; 9]);
    f[22..24].copy_from_slice(&((9 + inner.len() + 16) as u16).to_le_bytes());
    f[24] = 6;
    f[25..33].copy_from_slice(&counter.to_be_bytes());
    let s = seal(&c2d, counter, &f, inner);
    f.extend_from_slice(&s);
    f
}

/// Waits up to two seconds for `done`.
fn wait_for(done: impl Fn() -> bool) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && !done() {
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

#[test]
fn a_peer_joins_and_trades_frames_with_its_controller() {
    let controller = stand_in(CONTROLLER, PORT).expect("127.0.0.2 binds");
    let (driver, uplink, mesh, unit) = (uid_n(250), uid_n(251), uid_n(252), uid_n(253));
    let (remote, statuses) = peer(driver, uplink, CONTROLLER, PORT);
    let (peer, nd, nc) = accept_join(&controller, PORT, driver, uplink);

    // The client's hello and a discover, sealed, follow the join at once:
    // the discover at start went nowhere, and the next is a minute off.
    let d2c = session_key(&key(driver, uplink), &nd, &nc, driver, uplink, b"d2c");
    let joined_at = std::time::Instant::now();
    let mut hello = None;
    let mut discover = None;
    while let Some((data, _)) = next(&controller) {
        let inner = open(
            &d2c,
            u64::from_be_bytes(data[25..33].try_into().expect("8")),
            &data[..33],
            &data[33..],
        )
        .expect("a frame from the client that does not open");
        let header = FrameHeader::parse_accepted(&inner).expect("a frame");
        assert_eq!(header.sender, driver);
        if header.opcode == 0 && hello.is_none() {
            hello = Some(joined_at.elapsed());
        }
        if header.opcode == 1 && discover.is_none() {
            discover = Some(joined_at.elapsed());
        }
        if hello.is_some() && discover.is_some() {
            break;
        }
    }
    let soon = Duration::from_millis(500);
    assert!(
        hello.is_some_and(|t| t < soon),
        "no hello at once after the join: {hello:?}"
    );
    assert!(
        discover.is_some_and(|t| t < soon),
        "no discover at once after the join: {discover:?}"
    );

    // The controller relays INFO and a unit's hello.
    let c2d = session_key(&key(driver, uplink), &nd, &nc, driver, uplink, b"c2d");
    let sealed = |counter: u64, inner: &[u8]| {
        let mut f = proxy(uplink, &[0; 9]);
        f[22..24].copy_from_slice(&((9 + inner.len() + 16) as u16).to_le_bytes());
        f[24] = 6;
        f[25..33].copy_from_slice(&counter.to_be_bytes());
        let s = seal(&c2d, counter, &f, inner);
        f.extend_from_slice(&s);
        f
    };
    let mut info = proxy(uplink, &[7, 2]);
    info.extend_from_slice(mesh.as_bytes());
    info[22..24].copy_from_slice(&18u16.to_le_bytes());
    controller.send_to(&sealed(1, &info), peer).expect("sent");
    controller
        .send_to(&sealed(2, &hello_datagram(unit, "unit", "EP0253")), peer)
        .expect("sent");
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && remote.device(unit).is_none() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let seen = remote.device(unit).and_then(|d| d.address);
    let mesh_uid = remote.proxy_mesh_uid();
    let joined = remote.proxy_joined();

    remote.close();
    let mut left = false;
    while let Some((data, _)) = next(&controller) {
        if let Some(inner) = open(
            &d2c,
            u64::from_be_bytes(data[25..33].try_into().expect("8")),
            &data[..33],
            &data[33..],
        ) {
            left |= inner == proxy(driver, &[5]);
        }
        if left {
            break;
        }
    }

    assert!(joined, "not joined");
    assert_eq!(
        statuses.0.lock().expect("read").first(),
        Some(&ProxyJoinStatus::Joined {
            lease: Duration::from_secs(60)
        })
    );
    assert_eq!(
        seen,
        Some(CONTROLLER),
        "the relayed unit is not at the controller's address"
    );
    assert_eq!(mesh_uid, Some(mesh));
    assert!(left, "no LEAVE on close");
}

/// Clients in one process, each joining its own controller on the same
/// port, all join, and one closing leaves the others receiving: the
/// controllers answer the proxy port, and every client hears what arrives
/// there.
#[test]
fn peers_in_one_process_share_the_proxy_port() {
    const PORT: u16 = 18831;
    let addresses = [2, 3, 4].map(|n| Ipv4Addr::new(127, 0, 0, n));
    let controllers = addresses.map(|a| stand_in(a, PORT).expect("a loopback address binds"));
    let uids = [(240, 241), (242, 243), (244, 245)].map(|(d, u)| (uid_n(d), uid_n(u)));
    let peers: Vec<_> = (0..3)
        .map(|i| peer(uids[i].0, uids[i].1, addresses[i], PORT))
        .collect();
    let joins: Vec<_> = (0..3)
        .map(|i| accept_join(&controllers[i], PORT, uids[i].0, uids[i].1))
        .collect();
    assert!(
        wait_for(|| peers.iter().all(|(r, _)| r.proxy_joined())),
        "not all joined"
    );
    for (_, statuses) in &peers {
        assert_eq!(
            statuses.0.lock().expect("read").first(),
            Some(&ProxyJoinStatus::Joined {
                lease: Duration::from_secs(60)
            })
        );
    }

    peers[0].0.close();
    let unit = uid_n(246);
    let (driver, uplink) = uids[1];
    let (to, nd, nc) = joins[1];
    controllers[1]
        .send_to(
            &sealed(
                driver,
                uplink,
                (nd, nc),
                1,
                &hello_datagram(unit, "unit", "EP0246"),
            ),
            to,
        )
        .expect("sent");
    let heard = wait_for(|| peers[1].0.device(unit).is_some());
    for (remote, _) in &peers {
        remote.close();
    }
    assert!(heard, "a peer stopped hearing when another closed");
}

/// An unpaired peer asks to pair from the proxy port, takes the stand-in's
/// approval, reports the key to keep, and joins with it.
#[test]
fn an_unpaired_peer_pairs_and_joins() {
    const PORT: u16 = 18832;
    let address = Ipv4Addr::new(127, 0, 0, 5);
    let controller = stand_in(address, PORT).expect("a loopback address binds");
    let (driver, uplink) = (uid_n(247), uid_n(248));
    let (remote, statuses) = peer_pinning(driver, uplink, address, PORT, None);

    let (request, from) = next(&controller).expect("no PAIR_REQUEST");
    assert_eq!(from.port(), PORT, "the request came from another port");
    assert_eq!(&request[24..26], &[8, 2], "not a PAIR_REQUEST");
    assert_eq!(&request[26..58], &public_key(&SECRET)[..]);
    let mut approval = vec![9, 0];
    approval.extend_from_slice(&pc());
    approval.extend_from_slice(&paired_proof(&key(driver, uplink), driver, uplink));
    controller
        .send_to(&proxy(uplink, &approval), from)
        .expect("sent");

    // Requests may still be in flight; the JOIN follows them.
    let mut join = None;
    while let Some((frame, from)) = next(&controller) {
        if frame[24] == 1 {
            join = Some((frame, from));
            break;
        }
    }
    let (join, from) = join.expect("no JOIN after the approval");
    assert_eq!(&join[24..26], &[1, 2], "not a JOIN");
    let paired = statuses.0.lock().expect("read").clone();
    remote.close();
    assert_eq!(
        paired.first(),
        Some(&ProxyJoinStatus::Paired {
            controller_key: pc()
        })
    );
    assert_eq!(from.port(), PORT);
}
