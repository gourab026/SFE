// SPDX-License-Identifier: MIT

//! Picks the address a phone on the same Wi-Fi or wired network can reach.

use std::{
    ffi::CStr,
    net::{IpAddr, Ipv4Addr},
};

pub(super) struct Interface {
    pub(super) name: String,
    pub(super) address: Ipv4Addr,
    pub(super) up: bool,
    pub(super) loopback: bool,
}

/// Home and office networks: 10/8, 172.16/12, 192.168/16, and link-local 169.254/16.
pub fn is_private(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local()
}

/// Only devices on a private network may connect.
pub(super) fn is_private_peer(peer: IpAddr) -> bool {
    match peer {
        IpAddr::V4(address) => is_private(address),
        IpAddr::V6(address) => address.to_ipv4_mapped().is_some_and(is_private),
    }
}

/// The private address of this computer's Wi-Fi or wired connection, if any.
pub fn private_address() -> Option<Ipv4Addr> {
    choose(&interfaces())
}

/// Wi-Fi first, then wired; VPNs, containers and virtual machines are left out
/// because a phone cannot reach them.
pub(super) fn choose(interfaces: &[Interface]) -> Option<Ipv4Addr> {
    interfaces
        .iter()
        .filter(|interface| {
            interface.up
                && !interface.loopback
                && is_private(interface.address)
                && !is_virtual(&interface.name)
        })
        .min_by_key(|interface| preference(&interface.name))
        .map(|interface| interface.address)
}

fn is_virtual(name: &str) -> bool {
    const VIRTUAL: [&str; 16] = [
        "docker",
        "br-",
        "veth",
        "virbr",
        "tun",
        "tap",
        "wg",
        "tailscale",
        "zt",
        "vboxnet",
        "vmnet",
        "lxc",
        "lxd",
        "podman",
        "cni",
        "flannel",
    ];
    VIRTUAL.iter().any(|prefix| name.starts_with(prefix))
}

fn preference(name: &str) -> u8 {
    if name.starts_with("wl") {
        0
    } else if name.starts_with("en") || name.starts_with("eth") {
        1
    } else {
        2
    }
}

#[expect(
    unsafe_code,
    reason = "the standard library has no list of network interfaces; getifaddrs is the libc call for it"
)]
fn interfaces() -> Vec<Interface> {
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs writes a list it allocated into `head`; it is freed below.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut cursor = head;
    while !cursor.is_null() {
        // SAFETY: `cursor` is a node of the list getifaddrs returned, which is not freed yet.
        let entry = unsafe { &*cursor };
        cursor = entry.ifa_next;
        if entry.ifa_addr.is_null() || entry.ifa_name.is_null() {
            continue;
        }
        // SAFETY: a non-null ifa_addr points to a socket address at least as large as sockaddr.
        if i32::from(unsafe { (*entry.ifa_addr).sa_family }) != libc::AF_INET {
            continue;
        }
        // SAFETY: the family is AF_INET, so the address is a sockaddr_in.
        let raw = unsafe {
            (*entry.ifa_addr.cast::<libc::sockaddr_in>())
                .sin_addr
                .s_addr
        };
        // SAFETY: ifa_name is a NUL-terminated interface name owned by the list.
        let name = unsafe { CStr::from_ptr(entry.ifa_name) };
        found.push(Interface {
            name: name.to_string_lossy().into_owned(),
            address: Ipv4Addr::from(u32::from_be(raw)),
            up: entry.ifa_flags & libc::IFF_UP as u32 != 0,
            loopback: entry.ifa_flags & libc::IFF_LOOPBACK as u32 != 0,
        });
    }
    // SAFETY: `head` came from getifaddrs and no reference into the list outlives this call.
    unsafe { libc::freeifaddrs(head) };
    found
}
