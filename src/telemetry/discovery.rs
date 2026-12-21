//! Finding the PS5 on the local network.
//!
//! GT7 answers a heartbeat on UDP port 33739 by streaming telemetry to the sender. Without a
//! configured address the heartbeat goes to the address found last time (remembered in
//! `state.json`) and to the broadcast address of every network interface (plus
//! 255.255.255.255, which some systems only send out on one interface). The first console that
//! answers is used and remembered.
//!
//! iOS lets an app broadcast only with a permission granted by Apple. There the heartbeat goes to
//! the addresses of the home network one by one, [`SCAN_STEP`] a second: only GT7 answers it.

use if_addrs::IfAddr;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

/// Network interfaces can change (Wi-Fi, VPN): re-read them this often while searching.
const REFRESH: Duration = Duration::from_secs(30);

/// Addresses asked per second when looking for the PS5 address by address
const SCAN_STEP: usize = 64;

#[derive(Default)]
pub struct Search {
    scan: bool,
    /// Address by address: where the next step starts
    next: usize,
    broadcast: Vec<Ipv4Addr>,
    refreshed: Option<Instant>,
}

impl Search {
    pub fn new(scan: bool) -> Self {
        Search { scan, ..Default::default() }
    }

    /// Heartbeat targets while searching: the remembered address first, then all broadcasts.
    pub fn targets(&mut self, remembered: Option<Ipv4Addr>) -> Vec<Ipv4Addr> {
        if self.refreshed.is_none_or(|t| t.elapsed() > REFRESH) {
            self.broadcast = if self.scan { neighbours() } else { broadcast_addresses() };
            self.refreshed = Some(Instant::now());
        }
        if self.scan && !self.broadcast.is_empty() {
            let n = self.broadcast.len();
            let step = (0..SCAN_STEP.min(n)).map(|i| self.broadcast[(self.next + i) % n]);
            let out = remembered.into_iter().chain(step).collect();
            self.next = (self.next + SCAN_STEP) % n;
            return out;
        }
        remembered.into_iter().chain(self.broadcast.iter().copied()).collect()
    }
}

/// Broadcast address of an interface (all host bits set).
fn directed(ip: Ipv4Addr, netmask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) | !u32::from(netmask))
}

/// The other addresses next to `ip` (its network, at most the 254 with the same first three parts).
fn around(ip: Ipv4Addr, prefix: u8) -> Vec<Ipv4Addr> {
    let mask = u32::MAX << (32 - prefix.clamp(24, 30) as u32);
    let net = u32::from(ip) & mask;
    (net + 1..net | !mask).map(Ipv4Addr::from).filter(|a| *a != ip).collect()
}

/// Every address around this device in private networks (not the mobile network: point to point).
fn neighbours() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_p2p && !i.name.starts_with("pdp_ip"))
        .filter_map(|i| match i.addr {
            IfAddr::V4(a) if a.ip.is_private() && a.prefixlen < 31 => Some(around(a.ip, a.prefixlen)),
            _ => None,
        })
        .flatten()
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn broadcast_addresses() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_p2p)
        .filter_map(|i| match i.addr {
            IfAddr::V4(a) if !a.ip.is_loopback() && !a.ip.is_link_local() && a.prefixlen < 31 => {
                Some(a.broadcast.unwrap_or_else(|| directed(a.ip, a.netmask)))
            }
            _ => None,
        })
        .collect();
    out.push(Ipv4Addr::BROADCAST);
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_by_address() {
        let me = Ipv4Addr::new(192, 168, 1, 20);
        let all = around(me, 24);
        assert_eq!(all.len(), 253);
        assert!(!all.contains(&me) && all.contains(&Ipv4Addr::new(192, 168, 1, 254)));
        assert_eq!(around(Ipv4Addr::new(10, 1, 2, 3), 8).len(), 253, "a large network: only around this device");
        assert_eq!(around(Ipv4Addr::new(192, 168, 1, 2), 30), [Ipv4Addr::new(192, 168, 1, 1)]);
        // Every address within a few seconds, the remembered one every time
        let ps5 = Ipv4Addr::new(192, 168, 1, 50);
        let mut s = Search { scan: true, next: 0, broadcast: all.clone(), refreshed: Some(Instant::now()) };
        let mut seen = std::collections::HashSet::new();
        for _ in 0..4 {
            let t = s.targets(Some(ps5));
            assert_eq!((t[0], t.len()), (ps5, SCAN_STEP + 1));
            seen.extend(t);
        }
        assert_eq!(seen.len(), all.len());
    }

    #[test]
    fn broadcast_targets() {
        assert_eq!(directed(Ipv4Addr::new(192, 168, 0, 117), Ipv4Addr::new(255, 255, 255, 0)), Ipv4Addr::new(192, 168, 0, 255));
        assert_eq!(directed(Ipv4Addr::new(10, 1, 2, 3), Ipv4Addr::new(255, 255, 0, 0)), Ipv4Addr::new(10, 1, 255, 255));
        let remembered = Ipv4Addr::new(192, 168, 0, 33);
        let t = Search::default().targets(Some(remembered));
        assert_eq!(t[0], remembered);
        assert!(t.contains(&Ipv4Addr::BROADCAST));
    }
}
