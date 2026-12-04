//! Process-wide UDP discovery endpoint (port 22223) shared by the client scanner and the server.
//!
//! Exactly ONE socket per process owns the discovery port. A dedicated OS thread receives packets and
//! dispatches them by their `magic` field:
//! * `LANSHARE_BEACON_V3`  -> stored in a bounded cache read by `scan_lan_for_hosts`
//! * `LANSHARE_PROBE_V3`   -> forwarded to the running server (if hosting)
//! * `LANSHARE_REVCONN_V3` -> forwarded to the running server (if hosting)

use crate::protocol::{
    DiscoveryBeacon, DiscoveryProbe, ReverseConnectRequest, BEACON_MAGIC, DEFAULT_UDP_PORT,
    PROBE_MAGIC, REVERSE_MAGIC,
};
use crate::security::is_private_lan_ip;
use serde::Deserialize;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

fn lock_mutex<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

const MAX_CACHED_BEACONS: usize = 1024;
const MAX_BEACONS_PER_IP: usize = 8;
const MAX_UDP_PACKET_BYTES: usize = 1024;
const BEACON_CACHE_TTL: Duration = Duration::from_secs(300);

/// A beacon received from the network (AEAD-encrypted until decrypted with a Share-Ring secret).
#[derive(Debug, Clone)]
pub struct ReceivedBeacon {
    pub beacon: DiscoveryBeacon,
    pub src: IpAddr,
    pub src_port: u16,
    pub received_at: Instant,
}

/// Control packets forwarded to the active server.
#[derive(Debug)]
pub enum ControlPacket {
    Probe(DiscoveryProbe, SocketAddr),
    Reverse(ReverseConnectRequest, SocketAddr),
}

struct ServerRegistration {
    id: u64,
    tx: UnboundedSender<ControlPacket>,
    host_name: String,
    tcp_port: u16,
}

pub struct DiscoveryService {
    send_sock: UdpSocket,
    local_port: u16,
    control_sock: UdpSocket,
    control_port: u16,
    beacons: Mutex<HashMap<(IpAddr, u16), ReceivedBeacon>>,
    recent_ips: Mutex<HashMap<IpAddr, Instant>>,
    recent_addrs: Mutex<HashMap<SocketAddr, Instant>>,
    server: Mutex<Option<ServerRegistration>>,
    next_id: AtomicU64,
}

#[derive(Deserialize)]
struct MagicOnly {
    magic: String,
}

static SERVICE: OnceLock<Option<DiscoveryService>> = OnceLock::new();

/// Returns the process-wide discovery service, starting it on first use.
pub fn service() -> Option<&'static DiscoveryService> {
    SERVICE.get_or_init(DiscoveryService::start).as_ref()
}

impl DiscoveryService {
    #[cfg(test)]
    fn new_isolated_for_test() -> Self {
        let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind test udp socket");
        let port = sock.local_addr().unwrap().port();
        let control_sock = sock.try_clone().expect("clone test udp socket");
        Self {
            send_sock: sock,
            local_port: port,
            control_sock,
            control_port: port,
            beacons: Mutex::new(HashMap::new()),
            recent_ips: Mutex::new(HashMap::new()),
            recent_addrs: Mutex::new(HashMap::new()),
            server: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    fn spawn_recv_thread(name: &str, recv_sock: UdpSocket) -> Option<()> {
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match recv_sock.recv_from(&mut buf) {
                        Ok((len, src)) => {
                            if let Some(svc) = service() {
                                svc.handle_packet(&buf[..len], src);
                            }
                        }
                        // Windows reports ICMP "port unreachable" as WSAECONNRESET on the next recv;
                        // back off briefly instead of spinning.
                        Err(_) => std::thread::sleep(Duration::from_millis(10)),
                    }
                }
            })
            .ok()
            .map(|_| ())
    }

    fn start() -> Option<Self> {
        let sock = Self::bind_discovery_socket()?;
        let local_port = sock.local_addr().ok()?.port();
        let recv_sock = sock.try_clone().ok()?;

        // Exclusive per-instance UDP control socket so multiple LanShare processes on the same host
        // can each receive unicast probes and ReverseConnectRequest packets without SO_REUSEPORT/SO_REUSEADDR hijacking.
        let control_sock = Self::bind_control_socket().or_else(|| sock.try_clone().ok())?;
        let control_port = control_sock.local_addr().ok()?.port();

        Self::spawn_recv_thread("lanshare-discovery", recv_sock)?;
        if control_port != local_port {
            if let Ok(ctrl_recv) = control_sock.try_clone() {
                let _ = Self::spawn_recv_thread("lanshare-discovery-ctrl", ctrl_recv);
            }
        }

        Some(Self {
            send_sock: sock,
            local_port,
            control_sock,
            control_port,
            beacons: Mutex::new(HashMap::new()),
            recent_ips: Mutex::new(HashMap::new()),
            recent_addrs: Mutex::new(HashMap::new()),
            server: Mutex::new(None),
            next_id: AtomicU64::new(1),
        })
    }

    fn bind_control_socket() -> Option<UdpSocket> {
        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )
        .ok()?;
        let _ = socket.set_broadcast(true);
        let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0);
        socket.bind(&socket2::SockAddr::from(addr)).ok()?;
        Some(socket.into())
    }

    fn bind_discovery_socket() -> Option<UdpSocket> {
        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )
        .ok()?;
        let _ = socket.set_reuse_address(true);
        #[cfg(all(
            unix,
            not(any(
                target_os = "solaris",
                target_os = "illumos",
                target_os = "cygwin",
                target_os = "nuttx",
                target_os = "wasi"
            ))
        ))]
        {
            let _ = socket.set_reuse_port(true);
        }
        let _ = socket.set_broadcast(true);
        let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DEFAULT_UDP_PORT);
        if socket.bind(&socket2::SockAddr::from(addr)).is_err() {
            let fallback = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0);
            socket.bind(&socket2::SockAddr::from(fallback)).ok()?;
        }
        let std_sock: std::net::UdpSocket = socket.into();
        Some(std_sock)
    }

    pub fn record_authenticated_peer_ip(&self, ip: IpAddr) {
        if !is_private_lan_ip(&ip) {
            return;
        }
        let mut map = lock_mutex(&self.recent_ips);
        if map.len() >= 256 {
            map.retain(|_, time| time.elapsed() < Duration::from_secs(120));
        }
        if map.len() < 256 || map.contains_key(&ip) {
            map.insert(ip, Instant::now());
        }
    }

    pub fn record_authenticated_peer_addr(&self, addr: SocketAddr) {
        if !is_private_lan_ip(&addr.ip()) || addr.port() < 1024 {
            return;
        }
        self.record_authenticated_peer_ip(addr.ip());
        let mut map = lock_mutex(&self.recent_addrs);
        if map.len() >= 256 {
            map.retain(|_, time| time.elapsed() < Duration::from_secs(120));
        }
        if map.len() < 256 || map.contains_key(&addr) {
            map.insert(addr, Instant::now());
        }
    }

    fn handle_packet(&self, data: &[u8], src: SocketAddr) {
        if data.is_empty()
            || data.len() > MAX_UDP_PACKET_BYTES
            || !is_private_lan_ip(&src.ip())
            || src.port() < 1024
        {
            return;
        }
        let Ok(header) = serde_json::from_slice::<MagicOnly>(data) else {
            return;
        };

        match header.magic.as_str() {
            BEACON_MAGIC => {
                if let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(data) {
                    if beacon.ciphertext.is_empty() {
                        return;
                    }
                    let mut map = lock_mutex(&self.beacons);
                    let key = (src.ip(), src.port());
                    if !map.contains_key(&key) {
                        // Enforce per-IP quota first so a single noisy/rogue LAN host sending from
                        // many ephemeral source ports cannot evict other legitimate hosts' beacons.
                        let ip_count = map.keys().filter(|(ip, _)| *ip == src.ip()).count();
                        if ip_count >= MAX_BEACONS_PER_IP {
                            map.retain(|(ip, _), b| {
                                *ip != src.ip() || b.received_at.elapsed() < BEACON_CACHE_TTL
                            });
                            let ip_count_after =
                                map.keys().filter(|(ip, _)| *ip == src.ip()).count();
                            if ip_count_after >= MAX_BEACONS_PER_IP {
                                if let Some(oldest_for_ip) = map
                                    .iter()
                                    .filter(|((ip, _), _)| *ip == src.ip())
                                    .min_by_key(|(_, b)| b.received_at)
                                    .map(|(k, _)| *k)
                                {
                                    map.remove(&oldest_for_ip);
                                }
                            }
                        }

                        if map.len() >= MAX_CACHED_BEACONS {
                            map.retain(|_, b| b.received_at.elapsed() < BEACON_CACHE_TTL);
                            if map.len() >= MAX_CACHED_BEACONS {
                                if let Some(oldest_key) = map
                                    .iter()
                                    .min_by_key(|(_, b)| b.received_at)
                                    .map(|(k, _)| *k)
                                {
                                    map.remove(&oldest_key);
                                }
                            }
                        }
                    }
                    map.insert(
                        key,
                        ReceivedBeacon {
                            beacon,
                            src: src.ip(),
                            src_port: src.port(),
                            received_at: Instant::now(),
                        },
                    );
                }
            }
            PROBE_MAGIC => {
                if let Ok(probe) = serde_json::from_slice::<DiscoveryProbe>(data) {
                    self.forward(ControlPacket::Probe(probe, src));
                }
            }
            REVERSE_MAGIC => {
                if let Ok(req) = serde_json::from_slice::<ReverseConnectRequest>(data) {
                    self.forward(ControlPacket::Reverse(req, src));
                }
            }
            _ => {}
        }
    }

    fn forward(&self, pkt: ControlPacket) {
        if let Some(reg) = lock_mutex(&self.server).as_ref() {
            let _ = reg.tx.send(pkt);
        }
    }

    /// Sends a datagram from the shared discovery socket (errors are ignored; UDP is best-effort).
    pub fn send_to(&self, data: &[u8], target: SocketAddr) {
        let _ = self.send_sock.send_to(data, target);
    }

    /// Sends a datagram from both the shared discovery socket (`:22223`) and the exclusive
    /// control socket, matching firewall pinholes opened on either source port.
    pub fn send_from_both(&self, data: &[u8], target: SocketAddr) {
        let _ = self.send_sock.send_to(data, target);
        if self.control_port != self.local_port {
            let _ = self.control_sock.send_to(data, target);
        }
    }

    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    pub fn control_port(&self) -> u16 {
        self.control_port
    }

    /// Returns beacons received at or after `since`.
    pub fn beacons_since(&self, since: Instant) -> Vec<ReceivedBeacon> {
        lock_mutex(&self.beacons)
            .values()
            .filter(|b| b.received_at >= since)
            .cloned()
            .collect()
    }

    /// Returns true if a recent (within `BEACON_CACHE_TTL`) AEAD-verified beacon from `(ip, tcp_port)`
    /// matching `secret` exists in the discovery cache.
    pub fn has_verified_beacon(&self, ip: IpAddr, tcp_port: u16, secret: &str) -> bool {
        let clean = secret.trim();
        if clean.is_empty() {
            return false;
        }
        lock_mutex(&self.beacons).values().any(|b| {
            b.src == ip
                && b.src_port >= 1024
                && b.received_at.elapsed() < BEACON_CACHE_TTL
                && b.beacon
                    .decrypt(clean)
                    .map(|p| p.port == tcp_port)
                    .unwrap_or(false)
        })
    }

    /// Returns the UDP source port last seen on AEAD-verified beacons from `(ip, tcp_port)` for `secret`
    /// (preferring a dedicated per-instance control port `!= 22223` when present), falling back to `22223`.
    /// Prevents unauthenticated or different-key LAN packets from hijacking Reverse TCP.
    pub fn peer_udp_port_for_secret(&self, ip: IpAddr, tcp_port: u16, secret: &str) -> u16 {
        let clean = secret.trim();
        if clean.is_empty() {
            return DEFAULT_UDP_PORT;
        }
        lock_mutex(&self.beacons)
            .values()
            .filter(|b| {
                b.src == ip
                    && b.src_port >= 1024
                    && b.beacon
                        .decrypt(clean)
                        .map(|p| p.port == tcp_port)
                        .unwrap_or(false)
            })
            .max_by_key(|b| (b.src_port != DEFAULT_UDP_PORT, b.received_at))
            .map(|b| b.src_port)
            .unwrap_or(DEFAULT_UDP_PORT)
    }

    /// Unique `(ip, udp_port)` endpoints of recently heard beacons whose AEAD payload is verified for `secret`.
    pub fn recent_beacon_udp_targets_for_secret(
        &self,
        within: Duration,
        secret: &str,
    ) -> Vec<SocketAddr> {
        let clean = secret.trim();
        if clean.is_empty() {
            return Vec::new();
        }
        let mut addrs: Vec<SocketAddr> = lock_mutex(&self.beacons)
            .values()
            .filter(|b| {
                b.received_at.elapsed() < within
                    && b.src_port >= 1024
                    && b.beacon.decrypt(clean).is_some()
            })
            .map(|b| SocketAddr::new(b.src, b.src_port))
            .collect();
        addrs.sort();
        addrs.dedup();
        addrs
    }

    /// Source IPs of any authenticated peers seen recently (used to keep firewall pinholes open).
    pub fn recent_peer_ips(&self, within: Duration) -> Vec<IpAddr> {
        let mut ips: Vec<IpAddr> = lock_mutex(&self.recent_ips)
            .iter()
            .filter(|(_, time)| time.elapsed() < within)
            .map(|(ip, _)| *ip)
            .collect();
        ips.sort();
        ips.dedup();
        ips
    }

    /// Source `SocketAddr`s of authenticated peers seen recently (preserves per-instance UDP ports).
    pub fn recent_peer_addrs(&self, within: Duration) -> Vec<SocketAddr> {
        let mut addrs: Vec<SocketAddr> = lock_mutex(&self.recent_addrs)
            .iter()
            .filter(|(_, time)| time.elapsed() < within)
            .map(|(addr, _)| *addr)
            .collect();
        addrs.sort();
        addrs.dedup();
        addrs
    }

    /// Registers the running server so it receives probes / reverse-connect requests.
    /// Returns an id that must be passed to `unregister_server`.
    pub fn register_server(
        &self,
        tx: UnboundedSender<ControlPacket>,
        host_name: String,
        tcp_port: u16,
    ) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        *lock_mutex(&self.server) = Some(ServerRegistration {
            id,
            tx,
            host_name,
            tcp_port,
        });
        id
    }

    /// Unregisters the server only if it is still the one identified by `id`.
    pub fn unregister_server(&self, id: u64) {
        let mut guard = lock_mutex(&self.server);
        if guard.as_ref().map(|r| r.id) == Some(id) {
            *guard = None;
        }
    }

    /// Host name and TCP port of the server running in this process, if any.
    pub fn local_server(&self) -> Option<(String, u16)> {
        lock_mutex(&self.server)
            .as_ref()
            .map(|r| (r.host_name.clone(), r.tcp_port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discovery_service_registration_and_unregistration() {
        let svc = service().expect("discovery service should start");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let id = svc.register_server(tx, "TestHost".to_string(), 22222);

        let local = svc.local_server();
        assert_eq!(local, Some(("TestHost".to_string(), 22222)));

        svc.unregister_server(id);
        assert_eq!(svc.local_server(), None);
    }

    #[test]
    fn test_discovery_service_tracks_per_instance_udp_ports() {
        let svc = service().expect("discovery service should start");
        assert_ne!(svc.control_port(), 0);

        let beacon1 = DiscoveryBeacon::new("MultiHost".to_string(), 22222, "ring-a-secret");
        let beacon2 = DiscoveryBeacon::new("MultiHost".to_string(), 43867, "ring-b-secret");
        let ip: IpAddr = "192.168.0.199".parse().unwrap();

        svc.handle_packet(
            &serde_json::to_vec(&beacon1).unwrap(),
            SocketAddr::new(ip, 50101),
        );
        svc.handle_packet(
            &serde_json::to_vec(&beacon2).unwrap(),
            SocketAddr::new(ip, 50102),
        );

        assert!(svc.has_verified_beacon(ip, 22222, "ring-a-secret"));
        assert!(svc.has_verified_beacon(ip, 43867, "ring-b-secret"));
        assert!(!svc.has_verified_beacon(ip, 43867, "ring-a-secret"));
        assert!(!svc.has_verified_beacon(ip, 55555, "ring-b-secret"));

        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 22222, "ring-a-secret"),
            50101
        );
        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 43867, "ring-b-secret"),
            50102
        );
        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 55555, "ring-b-secret"),
            DEFAULT_UDP_PORT
        );

        // Rogue / wrong-secret beacon claiming the same (ip, tcp_port) from another UDP source port
        // must NOT hijack peer_udp_port_for_secret or recent_beacon_udp_targets_for_secret.
        let rogue_beacon = DiscoveryBeacon::new("MultiHost".to_string(), 43867, "wrong-secret");
        svc.handle_packet(
            &serde_json::to_vec(&rogue_beacon).unwrap(),
            SocketAddr::new(ip, 59999),
        );
        // Privileged UDP source port (< 1024) is ignored completely
        svc.handle_packet(
            &serde_json::to_vec(&beacon2).unwrap(),
            SocketAddr::new(ip, 53),
        );

        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 43867, "ring-b-secret"),
            50102
        );
        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 43867, "wrong-secret"),
            59999
        );
        assert_eq!(
            svc.peer_udp_port_for_secret(ip, 43867, "unknown-secret"),
            DEFAULT_UDP_PORT
        );
        let verified_targets =
            svc.recent_beacon_udp_targets_for_secret(Duration::from_secs(60), "ring-b-secret");
        assert!(verified_targets.contains(&SocketAddr::new(ip, 50102)));
        assert!(!verified_targets.contains(&SocketAddr::new(ip, 59999)));
        assert!(!verified_targets.contains(&SocketAddr::new(ip, 53)));
    }

    #[test]
    fn test_discovery_cache_evicts_oldest_when_at_capacity() {
        let svc = DiscoveryService::new_isolated_for_test();
        let beacon = DiscoveryBeacon::new("LanPartyHost".to_string(), 22222, "lan-party-secret");
        let bytes = serde_json::to_vec(&beacon).unwrap();

        for i in 0..(MAX_CACHED_BEACONS + 32) {
            let b2 = ((i / 250) % 250 + 1) as u8;
            let b3 = (i % 250 + 1) as u8;
            let ip: IpAddr = Ipv4Addr::new(10, 99, b2, b3).into();
            let port = 40000 + (i as u16 % 10000);
            svc.handle_packet(&bytes, SocketAddr::new(ip, port));
        }

        let cache_len = lock_mutex(&svc.beacons).len();
        assert!(cache_len <= MAX_CACHED_BEACONS);

        // The most recently inserted peer must be retained, not dropped
        let last_idx = MAX_CACHED_BEACONS + 31;
        let last_ip: IpAddr = Ipv4Addr::new(
            10,
            99,
            ((last_idx / 250) % 250 + 1) as u8,
            (last_idx % 250 + 1) as u8,
        )
        .into();
        assert!(svc.has_verified_beacon(last_ip, 22222, "lan-party-secret"));
    }

    #[test]
    fn test_single_rogue_ip_cannot_evict_other_peers_beacons() {
        let svc = DiscoveryService::new_isolated_for_test();
        let legit_ip: IpAddr = Ipv4Addr::new(192, 168, 50, 10).into();
        let legit_beacon = DiscoveryBeacon::new("LegitPeer".to_string(), 22222, "good-ring-secret");
        svc.handle_packet(
            &serde_json::to_vec(&legit_beacon).unwrap(),
            SocketAddr::new(legit_ip, 22223),
        );
        assert!(svc.has_verified_beacon(legit_ip, 22222, "good-ring-secret"));

        // Single rogue IP floods 1,200 bogus beacons from distinct ephemeral UDP ports
        let rogue_ip: IpAddr = Ipv4Addr::new(192, 168, 50, 250).into();
        let bogus = DiscoveryBeacon::new("Spammer".to_string(), 22222, "spammer-secret");
        let bogus_bytes = serde_json::to_vec(&bogus).unwrap();
        for p in 0..1200u16 {
            svc.handle_packet(&bogus_bytes, SocketAddr::new(rogue_ip, 20_000 + p));
        }

        // Legitimate peer's beacon remains intact and rogue IP is capped at MAX_BEACONS_PER_IP
        assert!(svc.has_verified_beacon(legit_ip, 22222, "good-ring-secret"));
        let rogue_entries = lock_mutex(&svc.beacons)
            .keys()
            .filter(|(ip, _)| *ip == rogue_ip)
            .count();
        assert!(rogue_entries <= MAX_BEACONS_PER_IP);
    }
}
