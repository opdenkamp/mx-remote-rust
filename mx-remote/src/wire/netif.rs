// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions

//! What the host's network interfaces offer: addresses, broadcast addresses
//! and indices.

use std::io;
use std::net::Ipv4Addr;

/// One IPv4 address on one interface.
struct Interface {
    name: String,
    index: Option<u32>,
    address: Ipv4Addr,
    netmask: Ipv4Addr,
}

/// Every non-loopback IPv4 address the host has.
fn interfaces() -> Vec<Interface> {
    every_interface()
        .into_iter()
        .filter(|i| !i.address.is_loopback())
        .collect()
}

/// Every IPv4 address the host has, loopback included.
#[cfg(not(target_os = "espidf"))]
fn every_interface() -> Vec<Interface> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(ref v4) => Some(Interface {
                name: i.name.clone(),
                index: i.index,
                address: v4.ip,
                netmask: v4.netmask,
            }),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect()
}

/// Every IPv4 address the application last reported with
/// [`set_host_interfaces`].
#[cfg(target_os = "espidf")]
fn every_interface() -> Vec<Interface> {
    host::reported()
        .into_iter()
        .map(|i| Interface {
            name: i.name,
            index: i.index,
            address: i.address,
            netmask: i.netmask,
        })
        .collect()
}

#[cfg(target_os = "espidf")]
pub use host::{set_host_interfaces, HostInterface};

/// The interfaces an ESP-IDF application reports, which stand in for the
/// enumeration ESP-IDF does not offer.
#[cfg(target_os = "espidf")]
mod host {
    use std::net::Ipv4Addr;
    use std::sync::Mutex;

    /// One IPv4 address on one of the host's interfaces.
    #[derive(Clone, Debug, PartialEq, Eq)]
    #[non_exhaustive]
    pub struct HostInterface {
        /// The interface's name, as a client's interface option names it.
        pub name: String,
        /// The interface's index, `None` when it has none.
        pub index: Option<u32>,
        /// The address.
        pub address: Ipv4Addr,
        /// The address's netmask.
        pub netmask: Ipv4Addr,
    }

    impl HostInterface {
        /// Describes one address on one interface.
        pub fn new(
            name: impl Into<String>,
            index: Option<u32>,
            address: Ipv4Addr,
            netmask: Ipv4Addr,
        ) -> Self {
            Self {
                name: name.into(),
                index,
                address,
                netmask,
            }
        }
    }

    static REPORTED: Mutex<Vec<HostInterface>> = Mutex::new(Vec::new());

    /// Replaces the host's interfaces with `interfaces`.
    ///
    /// ESP-IDF offers no enumeration of its network interfaces, so the
    /// application reports them, from its IP events, before it starts a client
    /// and whenever an address changes. Until it does, the host has no address
    /// and a client that names no local address cannot start.
    pub fn set_host_interfaces(interfaces: Vec<HostInterface>) {
        *REPORTED.lock().unwrap_or_else(|e| e.into_inner()) = interfaces;
    }

    pub(super) fn reported() -> Vec<HostInterface> {
        REPORTED.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The non-loopback IPv4 addresses that can be used as a local address.
///
/// The order is the host's own, which no interface property justifies reading
/// as a preference; a caller with more than one address to choose from should
/// choose.
pub fn valid_addresses() -> Vec<Ipv4Addr> {
    interfaces().into_iter().map(|i| i.address).collect()
}

/// Every IPv4 address the host has, loopback included: every address a
/// datagram this host sent can come from.
pub(crate) fn host_addresses() -> Vec<Ipv4Addr> {
    every_interface().into_iter().map(|i| i.address).collect()
}

/// The address to use when the caller named none.
///
/// The first address the host enumerates, which on a multi-homed machine is
/// arbitrary. It is picked anyway rather than refused, because the single-homed
/// case is both the common one and unambiguous.
#[cfg(not(test))]
pub(crate) fn default_local_ip() -> io::Result<Ipv4Addr> {
    interfaces().first().map(|i| i.address).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "the host has no non-loopback IPv4 address",
        )
    })
}

/// Refuses the host's choice in this crate's own tests, which name loopback:
/// the address it picks is off loopback by construction.
#[cfg(test)]
pub(crate) fn default_local_ip() -> io::Result<Ipv4Addr> {
    panic!("a test asked for the host's interface, off loopback")
}

/// The interface named `name`: its first non-loopback address, or its
/// loopback one when that is all it has.
fn named(name: &str) -> Option<Interface> {
    let mut every = every_interface();
    every.sort_by_key(|i| i.address.is_loopback());
    every.into_iter().find(|i| i.name == name)
}

/// The directed broadcast address of the interface holding `local`.
///
/// Directed rather than 255.255.255.255 so that the frame leaves by the chosen
/// interface: a limited broadcast is routed by the host, which puts it back
/// under exactly the decision naming an interface was meant to settle.
pub(crate) fn broadcast_address(local: Ipv4Addr) -> io::Result<Ipv4Addr> {
    every_interface()
        .into_iter()
        .find(|i| i.address == local)
        .map(|i| {
            let (a, m) = (i.address.octets(), i.netmask.octets());
            Ipv4Addr::new(a[0] | !m[0], a[1] | !m[1], a[2] | !m[2], a[3] | !m[3])
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                format!("no interface holds {local}"),
            )
        })
}

/// The kernel index of the named interface.
///
/// The enumeration lists addresses, so it misses an interface without one.
/// Linux, where such an interface can be used, is asked for it by name.
pub(crate) fn index_of(name: &str) -> io::Result<u32> {
    let index = named(name).and_then(|i| i.index);
    #[cfg(target_os = "linux")]
    let index = index.or_else(|| nix::net::if_::if_nametoindex(name).ok());
    index.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("no interface named {name:?}, or it has no IPv4 address"),
        )
    })
}

/// The first non-loopback IPv4 address of the named interface, or its
/// loopback address when that is all it has.
///
/// An interface can carry discovery without having an address of its own, so
/// this returns `None` rather than an error for one that has none.
pub(crate) fn address_of(name: &str) -> Option<Ipv4Addr> {
    named(name).map(|i| i.address)
}

/// The kernel index of the interface holding `address`, loopback included.
#[cfg(target_os = "linux")]
pub(crate) fn index_holding(address: Ipv4Addr) -> io::Result<u32> {
    every_interface()
        .into_iter()
        .find(|i| i.address == address)
        .and_then(|i| i.index)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                format!("no interface holds {address}"),
            )
        })
}

/// The name of the interface holding `address`.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn name_holding(address: Ipv4Addr) -> Option<String> {
    every_interface()
        .into_iter()
        .find(|i| i.address == address)
        .map(|i| i.name)
}
