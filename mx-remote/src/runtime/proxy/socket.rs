// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! The proxy socket the peers of one process share.
//!
//! A controller answers a driver on the proxy port only, so every peer in a
//! process listens on that one port. Two sockets bound to it each get only
//! some of the datagrams, so the peers share one socket per port. One thread
//! reads it and hands every datagram to every peer, and each link takes only
//! its own controller's frames.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use socket2::{Domain, Protocol, SockAddr, Socket, Type};

use super::super::lock;

/// A datagram from the proxy port, and the address it came from.
pub(super) type Datagram = (Ipv4Addr, Vec<u8>);

/// How long the reader waits for a datagram before checking whether any
/// peer still holds the socket.
const READ_TIMEOUT: Duration = Duration::from_millis(500);

struct Inner {
    socket: UdpSocket,
    port: u16,
    /// Every peer holding the socket, by id, and where its datagrams go.
    owners: Mutex<Vec<(usize, Sender<Datagram>)>>,
}

/// The open proxy sockets, one per port.
static SOCKETS: Mutex<Vec<Arc<Inner>>> = Mutex::new(Vec::new());
static NEXT_OWNER: AtomicUsize = AtomicUsize::new(0);

/// One peer's hold on the shared socket of a port. The socket closes once no
/// peer holds it.
pub(super) struct ProxySocket {
    inner: Arc<Inner>,
    id: usize,
}

impl ProxySocket {
    /// Holds the socket on `port`, binding it if no peer holds it yet.
    /// Every datagram it reads arrives on the receiver returned.
    pub(super) fn open(port: u16) -> io::Result<(Self, Receiver<Datagram>)> {
        let mut sockets = lock(&SOCKETS);
        let inner = match sockets.iter().find(|s| s.port == port) {
            Some(inner) => Arc::clone(inner),
            None => {
                let inner = Arc::new(Inner {
                    socket: bind(port)?,
                    port,
                    owners: Mutex::new(Vec::new()),
                });
                let reader = Arc::clone(&inner);
                std::thread::Builder::new()
                    .name("mxr-proxy-read".to_owned())
                    .spawn(move || read(&reader))?;
                sockets.push(Arc::clone(&inner));
                inner
            }
        };
        let id = NEXT_OWNER.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        lock(&inner.owners).push((id, tx));
        Ok((Self { inner, id }, rx))
    }

    /// Sends `datagram` to the proxy port at `address`.
    pub(super) fn send_to(&self, datagram: &[u8], address: Ipv4Addr) -> io::Result<usize> {
        #[cfg(test)]
        crate::wire::loopback_only(address);
        self.inner
            .socket
            .send_to(datagram, SocketAddrV4::new(address, self.inner.port))
    }
}

impl Drop for ProxySocket {
    fn drop(&mut self) {
        lock(&self.inner.owners).retain(|(id, _)| *id != self.id);
    }
}

fn bind(port: u16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.bind(&SockAddr::from(SocketAddrV4::new(
        Ipv4Addr::UNSPECIFIED,
        port,
    )))?;
    socket.set_read_timeout(Some(READ_TIMEOUT))?;
    Ok(socket.into())
}

/// Reads `inner` and hands every datagram to every owner, until no owner is
/// left or the socket fails. Either way the socket leaves [`SOCKETS`], so
/// the next peer binds afresh; on a failure the owners' receivers close.
fn read(inner: &Arc<Inner>) {
    let mut buf = vec![0u8; 65535];
    loop {
        match inner.socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(from))) => {
                for (_, owner) in lock(&inner.owners).iter() {
                    let _ = owner.send((*from.ip(), buf[..n].to_vec()));
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => {
                let mut sockets = lock(&SOCKETS);
                sockets.retain(|s| !Arc::ptr_eq(s, inner));
                lock(&inner.owners).clear();
                return;
            }
        }
        // Under the registry's lock, which a new owner holds while it joins,
        // so none joins a socket that is closing.
        let mut sockets = lock(&SOCKETS);
        if lock(&inner.owners).is_empty() {
            sockets.retain(|s| !Arc::ptr_eq(s, inner));
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::RecvTimeoutError;

    const WAIT: Duration = Duration::from_secs(2);

    fn open_on(port: u16) -> bool {
        lock(&SOCKETS).iter().any(|s| s.port == port)
    }

    fn send(port: u16, data: &[u8]) {
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback socket");
        sender
            .send_to(data, (Ipv4Addr::LOCALHOST, port))
            .expect("sent");
    }

    /// 0.0.0.0 as a destination is this host, so the datagram, sent, would
    /// reach nothing beyond it either.
    #[test]
    #[should_panic(expected = "off loopback")]
    fn a_test_sends_to_no_controller_off_loopback() {
        let (socket, _) = ProxySocket::open(18841).expect("opens");
        let _ = socket.send_to(b"x", Ipv4Addr::UNSPECIFIED);
    }

    /// Every owner hears every datagram, and one that lets go hears no more
    /// while the others still do.
    #[test]
    fn every_owner_hears_every_datagram() {
        const PORT: u16 = 18833;
        let (a, from_a) = ProxySocket::open(PORT).expect("opens");
        let (_b, from_b) = ProxySocket::open(PORT).expect("opens");
        send(PORT, b"one");
        let one = Ok((Ipv4Addr::LOCALHOST, b"one".to_vec()));
        assert_eq!(from_a.recv_timeout(WAIT), one);
        assert_eq!(from_b.recv_timeout(WAIT), one);

        drop(a);
        send(PORT, b"two");
        assert_eq!(
            from_b.recv_timeout(WAIT),
            Ok((Ipv4Addr::LOCALHOST, b"two".to_vec()))
        );
        assert_eq!(
            from_a.recv_timeout(Duration::ZERO),
            Err(RecvTimeoutError::Disconnected)
        );
    }

    /// The socket closes once no owner holds it, freeing the port, and the
    /// next owner binds afresh.
    #[test]
    fn the_socket_closes_once_no_owner_holds_it() {
        const PORT: u16 = 18834;
        let (only, _) = ProxySocket::open(PORT).expect("opens");
        assert!(open_on(PORT));
        drop(only);
        let deadline = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < deadline && open_on(PORT) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!open_on(PORT), "still open with no owner");
        drop(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)).expect("the port is free"));

        let (again, from_again) = ProxySocket::open(PORT).expect("opens again");
        send(PORT, b"three");
        assert_eq!(
            from_again.recv_timeout(WAIT),
            Ok((Ipv4Addr::LOCALHOST, b"three".to_vec()))
        );
        drop(again);
    }
}
