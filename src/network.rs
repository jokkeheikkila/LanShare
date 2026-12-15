use ring::rand::SecureRandom;
use ring::{aead, digest, hmac, pbkdf2};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as RustlsError, ServerConfig, SignatureScheme,
};
use std::collections::{HashSet, VecDeque};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

pub const MAX_FRAME_SIZE: usize = 16 * 1024 * 1024;
const PBKDF2_ITERATIONS: u32 = 100_000;

/// Fills a fixed-size array with cryptographically strong random bytes from the OS CSPRNG.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    static RNG: OnceLock<ring::rand::SystemRandom> = OnceLock::new();
    let rng = RNG.get_or_init(ring::rand::SystemRandom::new);
    let mut buf = [0u8; N];
    rng.fill(&mut buf).expect("OS CSPRNG failure");
    buf
}

type SubkeyPair = (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>);
type KeyCacheEntry = ([u8; 32], Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>);
type DerivedKeyCache = Mutex<VecDeque<KeyCacheEntry>>;

fn secret_cache_lookup_id(trimmed_secret: &str) -> [u8; 32] {
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(b"LANSHARE-KEY-CACHE-LOOKUP-V1:");
    ctx.update(trimmed_secret.as_bytes());
    let d = ctx.finish();
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

fn derive_secret_subkeys(secret: &str) -> SubkeyPair {
    let trimmed = secret.trim();
    let lookup_id = secret_cache_lookup_id(trimmed);
    static KEY_CACHE: OnceLock<DerivedKeyCache> = OnceLock::new();
    let cache = KEY_CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(8)));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, discovery_key, tls_key)) = guard.iter().find(|(id, _, _)| *id == lookup_id)
        {
            return (discovery_key.clone(), tls_key.clone());
        }
    }

    let iters = NonZeroU32::new(PBKDF2_ITERATIONS).expect("non-zero PBKDF2 iterations");
    let mut discovery_key = Zeroizing::new([0u8; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        b"LANSHARE-V2-UDP-DISCOVERY-KDF-SALT",
        trimmed.as_bytes(),
        &mut *discovery_key,
    );
    let mut tls_key = Zeroizing::new([0u8; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        b"LANSHARE-V2-TLS-AUTH-KDF-SALT",
        trimmed.as_bytes(),
        &mut *tls_key,
    );

    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= 8 {
        guard.pop_front();
    }
    guard.push_back((lookup_id, discovery_key.clone(), tls_key.clone()));
    (discovery_key, tls_key)
}

/// Computes the TLS exporter buffer for channel binding with the given RFC 5705 / RFC 8446 label.
pub fn compute_tls_exporter_with_label<Data>(
    conn: &rustls::ConnectionCommon<Data>,
    label: &[u8],
) -> Result<[u8; 32], String> {
    let mut exporter_buf = [0u8; 32];
    conn.export_keying_material(&mut exporter_buf, label, None)
        .map_err(|e| format!("Failed to export TLS keying material: {}", e))?;
    Ok(exporter_buf)
}

/// Computes the TLS exporter buffer for client-to-server channel binding.
pub fn compute_tls_exporter<Data>(
    conn: &rustls::ConnectionCommon<Data>,
) -> Result<[u8; 32], String> {
    compute_tls_exporter_with_label(conn, b"EXPORTER-lanshare-auth-v1")
}

/// Computes a client-to-server channel-bound authentication token bound to the underlying TLS session (RFC 5705 / RFC 8446)
/// using HMAC-SHA256 keyed by the PBKDF2-stretched TLS subkey.
pub fn compute_tls_auth_token<Data>(
    conn: &rustls::ConnectionCommon<Data>,
    password: &str,
) -> Result<Vec<u8>, String> {
    let exporter_buf = compute_tls_exporter(conn)?;
    let (_, tls_key) = derive_secret_subkeys(password);
    let key = hmac::Key::new(hmac::HMAC_SHA256, tls_key.as_ref());
    let tag = hmac::sign(&key, &exporter_buf);
    Ok(tag.as_ref().to_vec())
}

/// Verifies a client-to-server channel-bound authentication token in constant time using HMAC-SHA256.
pub fn verify_tls_auth_token<Data>(
    conn: &rustls::ConnectionCommon<Data>,
    password: &str,
    auth_token: &[u8],
) -> bool {
    if password.trim().is_empty() || auth_token.is_empty() {
        return false;
    }
    let exporter_buf = match compute_tls_exporter(conn) {
        Ok(b) => b,
        Err(_) => return false,
    };
    let (_, tls_key) = derive_secret_subkeys(password);
    let key = hmac::Key::new(hmac::HMAC_SHA256, tls_key.as_ref());
    hmac::verify(&key, &exporter_buf, auth_token).is_ok()
}

/// Computes a server-to-client channel-bound authentication token bound to the TLS session
/// using a distinct exporter label (`"EXPORTER-lanshare-server-auth-v1"`), proving to the client
/// that the server also possesses the Share-Ring secret.
pub fn compute_tls_server_auth_token<Data>(
    conn: &rustls::ConnectionCommon<Data>,
    password: &str,
) -> Result<Vec<u8>, String> {
    let exporter_buf = compute_tls_exporter_with_label(conn, b"EXPORTER-lanshare-server-auth-v1")?;
    let (_, tls_key) = derive_secret_subkeys(password);
    let key = hmac::Key::new(hmac::HMAC_SHA256, tls_key.as_ref());
    let tag = hmac::sign(&key, &exporter_buf);
    Ok(tag.as_ref().to_vec())
}

/// Verifies a server-to-client channel-bound authentication token in constant time using HMAC-SHA256.
pub fn verify_tls_server_auth_token<Data>(
    conn: &rustls::ConnectionCommon<Data>,
    password: &str,
    server_auth_token: &[u8],
) -> bool {
    if password.trim().is_empty() || server_auth_token.is_empty() {
        return false;
    }
    let exporter_buf =
        match compute_tls_exporter_with_label(conn, b"EXPORTER-lanshare-server-auth-v1") {
            Ok(b) => b,
            Err(_) => return false,
        };
    let (_, tls_key) = derive_secret_subkeys(password);
    let key = hmac::Key::new(hmac::HMAC_SHA256, tls_key.as_ref());
    hmac::verify(&key, &exporter_buf, server_auth_token).is_ok()
}

/// Encrypts a V3 UDP discovery/control payload with `CHACHA20_POLY1305` keyed by the
/// PBKDF2-stretched UDP discovery subkey, binding `aad_magic` as Authenticated Associated Data.
pub fn seal_discovery_payload(
    aad_magic: &str,
    plaintext: &[u8],
    secret: &str,
) -> ([u8; 12], Vec<u8>) {
    let (discovery_key, _) = derive_secret_subkeys(secret);
    let unbound = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, discovery_key.as_ref())
        .expect("32-byte ChaCha20-Poly1305 key");
    let key = aead::LessSafeKey::new(unbound);
    let nonce_bytes: [u8; 12] = random_bytes();
    let nonce = aead::Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = plaintext.to_vec();
    key.seal_in_place_append_tag(nonce, aead::Aad::from(aad_magic.as_bytes()), &mut in_out)
        .expect("AEAD seal_in_place_append_tag");
    (nonce_bytes, in_out)
}

/// Decrypts and authenticates a V3 UDP discovery/control payload with `CHACHA20_POLY1305`
/// in constant time against the user's Share-Ring secret and `aad_magic`.
pub fn open_discovery_payload(
    aad_magic: &str,
    nonce_bytes: &[u8; 12],
    ciphertext: &[u8],
    secret: &str,
) -> Option<Vec<u8>> {
    if secret.trim().is_empty() || ciphertext.len() < aead::CHACHA20_POLY1305.tag_len() {
        return None;
    }
    let (discovery_key, _) = derive_secret_subkeys(secret);
    let unbound = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, discovery_key.as_ref()).ok()?;
    let key = aead::LessSafeKey::new(unbound);
    let nonce = aead::Nonce::assume_unique_for_key(*nonce_bytes);
    let mut in_out = ciphertext.to_vec();
    let plain = key
        .open_in_place(nonce, aead::Aad::from(aad_magic.as_bytes()), &mut in_out)
        .ok()?;
    Some(plain.to_vec())
}

/// Returns the current system clock as Unix epoch seconds.
pub fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Verifies that a UDP packet's Unix epoch timestamp falls within `±UDP_MAX_CLOCK_SKEW_SECS`.
pub fn is_fresh_udp_timestamp(timestamp_secs: u64) -> bool {
    timestamp_secs > 0
        && current_unix_secs().abs_diff(timestamp_secs) <= crate::protocol::UDP_MAX_CLOCK_SKEW_SECS
}

/// Installs the process-default `ring`-backed `rustls` crypto provider.
/// LanShare intentionally uses `ring` (avoiding `aws-lc-sys`/CMake build requirements);
/// `rustls 0.23.47+` marks `ring::default_provider` deprecated only because `ring` does not
/// include post-quantum key exchange, which is acceptable for ephemeral LAN TLS 1.3.
#[allow(deprecated)]
pub fn install_default_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[allow(deprecated)]
fn ring_tls_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Computes the SHA-256 fingerprint of the remote peer's leaf TLS certificate, if present.
pub fn peer_certificate_sha256<Data>(conn: &rustls::ConnectionCommon<Data>) -> Option<[u8; 32]> {
    let cert = conn.peer_certificates()?.first()?;
    let d = digest::digest(&digest::SHA256, cert.as_ref());
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    Some(out)
}

/// Computes an HMAC-SHA256 Share-Ring discovery probe tag over `(nonce, timestamp_secs, label)`
/// keyed by the PBKDF2-stretched UDP discovery subkey.
pub fn compute_ring_probe_tag(
    label: &str,
    nonce: &[u8; 16],
    timestamp_secs: u64,
    secret: &str,
) -> Vec<u8> {
    let (discovery_key, _) = derive_secret_subkeys(secret);
    let key = hmac::Key::new(hmac::HMAC_SHA256, discovery_key.as_ref());
    let mut msg = Vec::with_capacity(64 + label.len());
    msg.extend_from_slice(b"LANSHARE-RING-PROBE-V3:");
    msg.extend_from_slice(nonce);
    msg.push(b':');
    msg.extend_from_slice(&timestamp_secs.to_be_bytes());
    msg.push(b':');
    msg.extend_from_slice(label.as_bytes());
    let tag = hmac::sign(&key, &msg);
    tag.as_ref().to_vec()
}

/// Verifies a UDP probe's Share-Ring tag in constant time against `(nonce, timestamp_secs, label)`
/// and the user's Share-Ring secret.
pub fn verify_ring_probe_tag(
    label: &str,
    nonce: &[u8; 16],
    timestamp_secs: u64,
    secret: &str,
    ring_tag: &[u8],
) -> bool {
    if secret.trim().is_empty() || ring_tag.is_empty() {
        return false;
    }
    let (discovery_key, _) = derive_secret_subkeys(secret);
    let key = hmac::Key::new(hmac::HMAC_SHA256, discovery_key.as_ref());
    let mut msg = Vec::with_capacity(64 + label.len());
    msg.extend_from_slice(b"LANSHARE-RING-PROBE-V3:");
    msg.extend_from_slice(nonce);
    msg.push(b':');
    msg.extend_from_slice(&timestamp_secs.to_be_bytes());
    msg.push(b':');
    msg.extend_from_slice(label.as_bytes());
    hmac::verify(&key, &msg, ring_tag).is_ok()
}

/// Returns the local computer name (Windows or Linux).
pub fn get_computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("HOSTNAME")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "LanShareHost".to_string())
}

/// Converts an IPv4 CIDR prefix length (`1..=30`) into an `Ipv4Addr` subnet mask.
/// Returns `None` for `0` or host/point-to-point prefixes (`>= 31`).
pub fn prefix_len_to_netmask(prefix_len: u8) -> Option<Ipv4Addr> {
    if !(1..=30).contains(&prefix_len) {
        return None;
    }
    let mask = !0u32 << (32 - prefix_len);
    Some(Ipv4Addr::from(mask))
}

/// Computes the true IPv4 directed subnet broadcast address (`ip | !netmask`) for an interface.
/// Returns `None` for point-to-point or host-only masks (`/31`, `/32`, or invalid `0.0.0.0` masks).
pub fn compute_directed_broadcast(ip: Ipv4Addr, netmask: Ipv4Addr) -> Option<Ipv4Addr> {
    let mask_u32 = u32::from(netmask);
    // Reject 0.0.0.0, /31 (0xFFFFFFFE), and /32 (0xFFFFFFFF), and require contiguous leading 1s
    if mask_u32 == 0 || mask_u32 >= 0xFFFF_FFFE {
        return None;
    }
    let inv = !mask_u32;
    if (inv & (inv + 1)) != 0 {
        return None;
    }
    let bcast = Ipv4Addr::from(u32::from(ip) | inv);
    if bcast == ip || bcast.is_loopback() {
        return None;
    }
    Some(bcast)
}

/// Checks whether two IPv4 addresses belong to the same subnet under `netmask`.
pub fn ipv4_in_same_subnet(a: Ipv4Addr, b: Ipv4Addr, netmask: Ipv4Addr) -> bool {
    let mask = u32::from(netmask);
    if mask == 0 {
        return false;
    }
    (u32::from(a) & mask) == (u32::from(b) & mask)
}

/// Structure representing an active broadcast-capable local IPv4 interface and its netmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalIpv4Subnet {
    pub ip: Ipv4Addr,
    pub netmask: Ipv4Addr,
    pub broadcast: Ipv4Addr,
}

/// Returns true if an adapter/interface name matches known virtual hypervisor, container, or tunnel
/// bridges (e.g., VMware `VMnet1`/`VMnet8`, VirtualBox Host-Only, Hyper-V/WSL `vEthernet`, Docker).
pub fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("vmware")
        || lower.contains("vmnet")
        || lower.contains("virtualbox")
        || lower.contains("vboxnet")
        || lower.contains("vethernet")
        || lower.contains("hyper-v")
        || lower.contains("wsl")
        || lower.contains("docker")
        || lower.starts_with("br-")
        || lower.starts_with("virbr")
        || lower.starts_with("veth")
        || lower.contains("loopback")
}

/// Queries the OS routing table via an unbound UDP connect to determine the outbound local IP
/// address used to reach `target` (never transmits any packets on the wire).
pub fn detect_outbound_ip_for(target: IpAddr) -> Option<IpAddr> {
    let bind_addr = match target {
        IpAddr::V4(_) => "0.0.0.0:0",
        IpAddr::V6(_) => "[::]:0",
    };
    let sock = std::net::UdpSocket::bind(bind_addr).ok()?;
    sock.connect(SocketAddr::new(target, 9)).ok()?;
    Some(sock.local_addr().ok()?.ip())
}

/// Queries the OS routing table via an unbound UDP connect to determine the primary default-route
/// outbound IPv4 LAN address (never transmits any packets on the wire).
fn detect_primary_route_ipv4() -> Option<Ipv4Addr> {
    match detect_outbound_ip_for(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)))
        .or_else(|| detect_outbound_ip_for(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))))?
    {
        IpAddr::V4(ipv4)
            if !ipv4.is_loopback() && crate::security::is_private_lan_ip(&IpAddr::V4(ipv4)) =>
        {
            Some(ipv4)
        }
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct LocalIpv4Interface {
    name: String,
    ip: Ipv4Addr,
    netmask: Option<Ipv4Addr>,
    broadcast_capable: bool,
}

#[cfg(unix)]
fn enumerate_local_ipv4_interfaces() -> Vec<LocalIpv4Interface> {
    let mut list = Vec::new();
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` initializes `ifap` with a linked list of interface structures
    // allocated by libc, which we traverse read-only and free via `freeifaddrs` before returning.
    unsafe {
        if libc::getifaddrs(&mut ifap) != 0 || ifap.is_null() {
            return list;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            let flags = ifa.ifa_flags as libc::c_int;
            let is_up = (flags & libc::IFF_UP) != 0;
            let is_bcast = (flags & libc::IFF_BROADCAST) != 0;
            let is_loopback = (flags & libc::IFF_LOOPBACK) != 0;
            let is_p2p = (flags & libc::IFF_POINTOPOINT) != 0;

            if is_up
                && !is_loopback
                && !ifa.ifa_addr.is_null()
                && (*ifa.ifa_addr).sa_family as libc::c_int == libc::AF_INET
            {
                let if_name = if !ifa.ifa_name.is_null() {
                    std::ffi::CStr::from_ptr(ifa.ifa_name)
                        .to_string_lossy()
                        .into_owned()
                } else {
                    String::new()
                };
                let addr_in = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let ip = Ipv4Addr::from(u32::from_be(addr_in.sin_addr.s_addr));
                let netmask = if !ifa.ifa_netmask.is_null()
                    && (*ifa.ifa_netmask).sa_family as libc::c_int == libc::AF_INET
                {
                    let mask_in = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                    Some(Ipv4Addr::from(u32::from_be(mask_in.sin_addr.s_addr)))
                } else {
                    None
                };

                if !ip.is_loopback() {
                    list.push(LocalIpv4Interface {
                        name: if_name,
                        ip,
                        netmask,
                        broadcast_capable: is_bcast && !is_p2p,
                    });
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifap);
    }
    list
}

#[cfg(windows)]
fn enumerate_local_ipv4_interfaces() -> Vec<LocalIpv4Interface> {
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    unsafe fn pwstr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    let mut list = Vec::new();
    let mut buf_len: u32 = 16 * 1024;
    // Allocate as `Vec<u64>` to guarantee 8-byte alignment required by `IP_ADAPTER_ADDRESSES_LH`.
    let mut raw_buf: Vec<u64> = Vec::new();

    for _ in 0..4 {
        raw_buf.resize((buf_len as usize).div_ceil(8), 0);
        // SAFETY: `raw_buf` is 8-byte aligned and holds at least `buf_len` bytes;
        // `GetAdaptersAddresses` writes linked `IP_ADAPTER_ADDRESSES_LH` entries into `raw_buf`.
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                0,
                std::ptr::null(),
                raw_buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut buf_len,
            )
        };
        if rc == ERROR_SUCCESS {
            let mut cur = raw_buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `GetAdaptersAddresses` returned `ERROR_SUCCESS`, so the linked list of
            // `IP_ADAPTER_ADDRESSES_LH` and `IP_ADAPTER_UNICAST_ADDRESS_LH` nodes within `raw_buf` is valid.
            unsafe {
                while !cur.is_null() {
                    let adapter = &*cur;
                    if adapter.OperStatus == IfOperStatusUp
                        && adapter.IfType != IF_TYPE_SOFTWARE_LOOPBACK
                    {
                        let friendly = pwstr_to_string(adapter.FriendlyName);
                        let desc = pwstr_to_string(adapter.Description);
                        let combined_name = if desc.is_empty() {
                            friendly
                        } else {
                            format!("{} ({})", friendly, desc)
                        };
                        let broadcast_capable = adapter.IfType != IF_TYPE_TUNNEL;

                        let mut uni = adapter.FirstUnicastAddress;
                        while !uni.is_null() {
                            let u_ref = &*uni;
                            let sa = u_ref.Address.lpSockaddr;
                            if !sa.is_null() && (*sa).sa_family == AF_INET {
                                let sin = &*(sa.cast::<SOCKADDR_IN>());
                                let ip = Ipv4Addr::from(sin.sin_addr.S_un.S_addr.to_ne_bytes());
                                if !ip.is_loopback() {
                                    let netmask = prefix_len_to_netmask(u_ref.OnLinkPrefixLength);
                                    list.push(LocalIpv4Interface {
                                        name: combined_name.clone(),
                                        ip,
                                        netmask,
                                        broadcast_capable,
                                    });
                                }
                            }
                            uni = u_ref.Next;
                        }
                    }
                    cur = adapter.Next;
                }
            }
            break;
        } else if rc != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }

    list
}

#[cfg(not(any(unix, windows)))]
fn enumerate_local_ipv4_interfaces() -> Vec<LocalIpv4Interface> {
    Vec::new()
}

/// Queries active broadcast-capable private IPv4 interfaces and their true subnet masks.
/// Skips loopback, point-to-point/tunnel (VPN), virtual hypervisor bridges (VMware/VirtualBox/Docker), and down interfaces.
pub fn get_local_ipv4_subnets() -> Vec<LocalIpv4Subnet> {
    let mut subnets = Vec::new();
    let mut fallback_virtual = Vec::new();
    let primary_ip = detect_primary_route_ipv4();

    for iface in enumerate_local_ipv4_interfaces() {
        if iface.broadcast_capable && (iface.ip.is_private() || iface.ip.is_link_local()) {
            let Some(netmask) = iface.netmask else {
                continue;
            };
            let Some(broadcast) = compute_directed_broadcast(iface.ip, netmask) else {
                continue;
            };
            let entry = LocalIpv4Subnet {
                ip: iface.ip,
                netmask,
                broadcast,
            };
            if is_virtual_interface_name(&iface.name) && primary_ip != Some(iface.ip) {
                if !fallback_virtual
                    .iter()
                    .any(|s: &LocalIpv4Subnet| s.ip == iface.ip)
                {
                    fallback_virtual.push(entry);
                }
            } else if !subnets.iter().any(|s: &LocalIpv4Subnet| s.ip == iface.ip) {
                subnets.push(entry);
            }
        }
    }

    if subnets.is_empty() {
        fallback_virtual
    } else {
        subnets
    }
}

/// Returns true if `target_ip` is on the same L2 IPv4 subnet as any local broadcast interface,
/// or is loopback (`127.0.0.0/8` / `::1`).
pub fn is_same_local_subnet(target_ip: IpAddr) -> bool {
    if target_ip.is_loopback() {
        return true;
    }
    if let IpAddr::V4(target_v4) = target_ip {
        for sub in get_local_ipv4_subnets() {
            if ipv4_in_same_subnet(sub.ip, target_v4, sub.netmask) {
                return true;
            }
        }
    }
    false
}

/// Structure representing a local network interface and its deduplicated target broadcast addresses.
#[derive(Debug, Clone)]
pub struct BroadcastBinding {
    pub bind_ip: Ipv4Addr,
    pub targets: Vec<SocketAddr>,
}

/// Reads active private LAN IPv4 addresses on our local non-virtual subnets from the OS ARP cache
/// (`/proc/net/arp` on Linux), capped at 16 neighbors.
/// Sending a single unicast UDP probe to active local ARP neighbors punches Linux `nf_conntrack`
/// (`ufw`/`firewalld`) stateful firewall pinholes even when the remote peer's firewall drops
/// inbound broadcast UDP (`:22223`) while allowing TCP (`:22222`).
pub fn get_local_arp_neighbors_capped(max_neighbors: usize) -> Vec<Ipv4Addr> {
    let mut neighbors = Vec::new();
    let local_subnets = get_local_ipv4_subnets();
    if local_subnets.is_empty() {
        return neighbors;
    }

    if let Ok(content) = std::fs::read_to_string("/proc/net/arp") {
        for line in content.lines().skip(1) {
            if neighbors.len() >= max_neighbors {
                break;
            }
            let mut parts = line.split_whitespace();
            let Some(ip_str) = parts.next() else { continue };
            let _hw_type = parts.next();
            let flags = parts.next().unwrap_or("");
            // Skip incomplete ARP entries (0x0)
            if flags == "0x0" {
                continue;
            }
            if let Ok(ipv4) = ip_str.parse::<Ipv4Addr>() {
                if !ipv4.is_loopback()
                    && (ipv4.is_private() || ipv4.is_link_local())
                    && !local_subnets.iter().any(|s| s.ip == ipv4)
                    && local_subnets
                        .iter()
                        .any(|s| ipv4_in_same_subnet(s.ip, ipv4, s.netmask))
                    && !neighbors.contains(&ipv4)
                {
                    neighbors.push(ipv4);
                }
            }
        }
    }

    neighbors
}

/// Retrieves local IPv4 broadcast bindings using each interface's real subnet broadcast address.
/// Emits 1 directed broadcast target per unique physical broadcast domain (plus a single `255.255.255.255`
/// limited broadcast fallback if no subnet broadcast could be determined).
pub fn get_broadcast_bindings(port: u16) -> Vec<BroadcastBinding> {
    let mut bindings = Vec::new();
    let mut seen_targets = HashSet::new();

    for sub in get_local_ipv4_subnets() {
        let target = SocketAddr::V4(SocketAddrV4::new(sub.broadcast, port));
        if seen_targets.insert(target) {
            bindings.push(BroadcastBinding {
                bind_ip: sub.ip,
                targets: vec![target],
            });
        }
    }

    if bindings.is_empty() {
        let limited = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, port));
        if seen_targets.insert(limited) {
            bindings.push(BroadcastBinding {
                bind_ip: Ipv4Addr::UNSPECIFIED,
                targets: vec![limited],
            });
        }
    }

    bindings
}

/// Returns a prioritized list of local LAN IP addresses:
/// 1. OS default-route primary physical LAN IP first (`detect_primary_route_ipv4`),
/// 2. Non-virtual physical RFC 1918 LAN adapters (`192.168.x.x`, `10.x.x.x`, `172.16-31.x.x`),
/// 3. CGNAT / Tailscale (`100.64.0.0/10`),
/// 4. Virtual hypervisor adapters (`VMware`, `VirtualBox`, `vEthernet`, `WSL`, `Docker`) last so `all_ips[0]`
///    always displays the real physical LAN IP while `all_ips.contains(...)` still recognizes local virtual IPs.
pub fn get_all_local_lan_ips() -> Vec<String> {
    let primary_ip = detect_primary_route_ipv4();

    let mut candidates: Vec<(Ipv4Addr, bool)> = Vec::new();
    for iface in enumerate_local_ipv4_interfaces() {
        let ip = IpAddr::V4(iface.ip);
        if !iface.ip.is_loopback() && crate::security::is_private_lan_ip(&ip) {
            let is_virt = is_virtual_interface_name(&iface.name);
            if let Some(existing) = candidates.iter_mut().find(|(c_ip, _)| *c_ip == iface.ip) {
                // If any non-virtual adapter owns this IP, mark it non-virtual
                existing.1 = existing.1 && is_virt;
            } else {
                candidates.push((iface.ip, is_virt));
            }
        }
    }

    if let Some(p_ip) = primary_ip {
        if !candidates.iter().any(|(c_ip, _)| *c_ip == p_ip) {
            candidates.push((p_ip, false));
        }
    }

    if candidates.is_empty() {
        return vec!["127.0.0.1".to_string()];
    }

    candidates.sort_by_key(|(ipv4, is_virt)| {
        let is_primary = primary_ip == Some(*ipv4) && !*is_virt;
        let oct = ipv4.octets();
        let subnet_rank = if oct[0] == 192 && oct[1] == 168 {
            0
        } else if oct[0] == 10 {
            1
        } else if oct[0] == 172 && (16..=31).contains(&oct[1]) {
            2
        } else if oct[0] == 100 && (64..=127).contains(&oct[1]) {
            3
        } else {
            4
        };
        (!is_primary, *is_virt, subnet_rank)
    });

    candidates
        .into_iter()
        .map(|(ipv4, _)| ipv4.to_string())
        .collect()
}

/// Generates an in-memory ephemeral self-signed certificate and private key.
pub fn generate_ephemeral_tls() -> Result<
    (Vec<CertificateDer<'static>>, PrivateKeyDer<'static>),
    Box<dyn std::error::Error + Send + Sync>,
> {
    let subject_alt_names = vec!["localhost".to_string(), "lanshare.local".to_string()];
    let certified_key = rcgen::generate_simple_self_signed(subject_alt_names)?;

    let cert_der = CertificateDer::from(certified_key.cert.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(certified_key.signing_key.serialize_der().into());

    Ok((vec![cert_der], key_der))
}

/// Builds a ServerConfig using the ephemeral certificate and ring crypto provider.
pub fn make_server_tls_config(
    certs: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<ServerConfig, Box<dyn std::error::Error + Send + Sync>> {
    let mut config = ServerConfig::builder_with_provider(ring_tls_provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    config.alpn_protocols = vec![b"lanshare".to_vec()];
    Ok(config)
}

/// Custom verifier to trust ephemeral self-signed server certificates on the LAN.
/// The session is password-protected at the application handshake level.
#[derive(Debug)]
struct DangerNoVerify;

impl ServerCertVerifier for DangerNoVerify {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Err(RustlsError::General(
            "TLS 1.2 is disabled; TLS 1.3 is required.".to_string(),
        ))
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ED25519,
        ]
    }
}

/// Builds a ClientConfig configured to accept ephemeral self-signed LAN certificates.
pub fn make_client_tls_config() -> ClientConfig {
    let mut config = ClientConfig::builder_with_provider(ring_tls_provider())
        .with_safe_default_protocol_versions()
        .expect("ring crypto provider supports default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(DangerNoVerify))
        .with_no_client_auth();
    config.alpn_protocols = vec![b"lanshare".to_vec()];
    config
}

/// Sends a 4-byte big-endian length-prefixed payload.
pub async fn write_frame<W: AsyncWrite + Unpin>(writer: &mut W, data: &[u8]) -> io::Result<()> {
    if data.len() > MAX_FRAME_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Frame payload exceeds 16MB limit",
        ));
    }
    let len = data.len() as u32;
    writer.write_u32(len).await?;
    writer.write_all(data).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads a 4-byte big-endian length-prefixed payload (max 16 MB frame).
pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Vec<u8>> {
    let len = reader.read_u32().await? as usize;
    if len > MAX_FRAME_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Frame payload exceeds 16MB limit",
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_v3_aead_discovery_seal_and_open() {
        let plain = b"{\"host_name\":\"Gaming-PC\",\"port\":22222}";
        let (nonce, ciphertext) =
            seal_discovery_payload("LANSHARE_BEACON_V3", plain, "lan-party-42");

        // Ciphertext must not contain plaintext hostname
        assert!(!String::from_utf8_lossy(&ciphertext).contains("Gaming-PC"));

        let opened = open_discovery_payload(
            "LANSHARE_BEACON_V3",
            &nonce,
            &ciphertext,
            "  lan-party-42  ",
        );
        assert_eq!(opened.as_deref(), Some(&plain[..]));

        // Wrong secret, wrong AAD magic, or tampered ciphertext must fail
        assert!(
            open_discovery_payload("LANSHARE_BEACON_V3", &nonce, &ciphertext, "wrong-secret")
                .is_none()
        );
        assert!(
            open_discovery_payload("LANSHARE_REVCONN_V3", &nonce, &ciphertext, "lan-party-42")
                .is_none()
        );

        let mut tampered = ciphertext.clone();
        tampered[0] ^= 0xFF;
        assert!(
            open_discovery_payload("LANSHARE_BEACON_V3", &nonce, &tampered, "lan-party-42")
                .is_none()
        );
    }

    #[test]
    fn test_ring_probe_hmac_verification() {
        let nonce = [7u8; 16];
        let ts = current_unix_secs();
        let tag = compute_ring_probe_tag("LANSHARE_PROBE_V3", &nonce, ts, "lan-party-42");
        assert!(verify_ring_probe_tag(
            "LANSHARE_PROBE_V3",
            &nonce,
            ts,
            "lan-party-42",
            &tag
        ));
        assert!(verify_ring_probe_tag(
            "LANSHARE_PROBE_V3",
            &nonce,
            ts,
            "  lan-party-42  ",
            &tag
        ));
        assert!(!verify_ring_probe_tag(
            "LANSHARE_PROBE_V3",
            &nonce,
            ts + 1,
            "lan-party-42",
            &tag
        ));
        assert!(!verify_ring_probe_tag(
            "LANSHARE_PROBE_V3",
            &nonce,
            ts,
            "wrong-secret",
            &tag
        ));
        assert!(!verify_ring_probe_tag(
            "OTHER_LABEL",
            &nonce,
            ts,
            "lan-party-42",
            &tag
        ));
    }

    #[test]
    fn test_compute_directed_broadcast_and_subnet_matching() {
        // /24 subnet
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(192, 168, 1, 42),
                Ipv4Addr::new(255, 255, 255, 0)
            ),
            Some(Ipv4Addr::new(192, 168, 1, 255))
        );
        // /16 corporate or large LAN party subnet (must NOT be 10.20.1.255!)
        assert_eq!(
            compute_directed_broadcast(Ipv4Addr::new(10, 20, 1, 42), Ipv4Addr::new(255, 255, 0, 0)),
            Some(Ipv4Addr::new(10, 20, 255, 255))
        );
        // /20 subnet
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(172, 16, 18, 99),
                Ipv4Addr::new(255, 255, 240, 0)
            ),
            Some(Ipv4Addr::new(172, 16, 31, 255))
        );
        // /22 subnet
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(192, 168, 4, 10),
                Ipv4Addr::new(255, 255, 252, 0)
            ),
            Some(Ipv4Addr::new(192, 168, 7, 255))
        );
        // /25 subnet
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(192, 168, 1, 10),
                Ipv4Addr::new(255, 255, 255, 128)
            ),
            Some(Ipv4Addr::new(192, 168, 1, 127))
        );
        // /31 and /32 point-to-point/host masks must return None
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(10, 0, 0, 1),
                Ipv4Addr::new(255, 255, 255, 254)
            ),
            None
        );
        assert_eq!(
            compute_directed_broadcast(
                Ipv4Addr::new(10, 0, 0, 1),
                Ipv4Addr::new(255, 255, 255, 255)
            ),
            None
        );
        assert_eq!(
            compute_directed_broadcast(Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(0, 0, 0, 0)),
            None
        );

        // Prefix length conversion (Windows OnLinkPrefixLength -> netmask)
        assert_eq!(prefix_len_to_netmask(0), None);
        assert_eq!(prefix_len_to_netmask(31), None);
        assert_eq!(prefix_len_to_netmask(32), None);
        assert_eq!(
            prefix_len_to_netmask(16),
            Some(Ipv4Addr::new(255, 255, 0, 0))
        );
        assert_eq!(
            prefix_len_to_netmask(22),
            Some(Ipv4Addr::new(255, 255, 252, 0))
        );
        assert_eq!(
            prefix_len_to_netmask(24),
            Some(Ipv4Addr::new(255, 255, 255, 0))
        );

        // Subnet matching
        let mask_22 = Ipv4Addr::new(255, 255, 252, 0);
        assert!(ipv4_in_same_subnet(
            Ipv4Addr::new(10, 0, 4, 5),
            Ipv4Addr::new(10, 0, 7, 250),
            mask_22
        ));
        assert!(!ipv4_in_same_subnet(
            Ipv4Addr::new(10, 0, 4, 5),
            Ipv4Addr::new(10, 0, 8, 1),
            mask_22
        ));
    }

    #[test]
    fn test_virtual_interface_name_detection() {
        assert!(is_virtual_interface_name("VMware Network Adapter VMnet8"));
        assert!(is_virtual_interface_name("VMware Network Adapter VMnet1"));
        assert!(is_virtual_interface_name("vmnet8"));
        assert!(is_virtual_interface_name(
            "vEthernet (WSL (Hyper-V firewall))"
        ));
        assert!(is_virtual_interface_name("VirtualBox Host-Only Network"));
        assert!(is_virtual_interface_name("docker0"));
        assert!(is_virtual_interface_name("virbr0"));
        assert!(!is_virtual_interface_name("Ethernet"));
        assert!(!is_virtual_interface_name("Wi-Fi"));
        assert!(!is_virtual_interface_name("enp5s0"));
        assert!(!is_virtual_interface_name("wlan0"));
    }

    #[tokio::test]
    async fn test_mutual_tls_auth_tokens_and_domain_separation() {
        install_default_tls_provider();
        let (certs, key) = generate_ephemeral_tls().unwrap();
        let server_cfg = Arc::new(make_server_tls_config(certs, key).unwrap());
        let client_cfg = Arc::new(make_client_tls_config());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server_task = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let acceptor = tokio_rustls::TlsAcceptor::from(server_cfg);
            acceptor.accept(tcp).await.unwrap()
        });

        let tcp_client = tokio::net::TcpStream::connect(addr).await.unwrap();
        let connector = tokio_rustls::TlsConnector::from(client_cfg);
        let sname = ServerName::try_from("lanshare.local").unwrap().to_owned();
        let client_tls = connector.connect(sname, tcp_client).await.unwrap();
        let server_tls = server_task.await.unwrap();

        let secret = "ring-secret-99";
        let client_tok = compute_tls_auth_token(client_tls.get_ref().1, secret).unwrap();
        let server_tok = compute_tls_server_auth_token(server_tls.get_ref().1, secret).unwrap();

        // Client and server tokens must be distinct (domain-separated exporter labels)
        assert_ne!(client_tok, server_tok);

        // Server verifies client token, client verifies server token
        assert!(verify_tls_auth_token(
            server_tls.get_ref().1,
            secret,
            &client_tok
        ));
        assert!(verify_tls_server_auth_token(
            client_tls.get_ref().1,
            secret,
            &server_tok
        ));

        // Replaying client token as server token (or vice-versa) must fail
        assert!(!verify_tls_server_auth_token(
            client_tls.get_ref().1,
            secret,
            &client_tok
        ));
        assert!(!verify_tls_auth_token(
            server_tls.get_ref().1,
            secret,
            &server_tok
        ));

        // Wrong secret or empty token must fail
        assert!(!verify_tls_server_auth_token(
            client_tls.get_ref().1,
            "wrong",
            &server_tok
        ));
        assert!(!verify_tls_server_auth_token(
            client_tls.get_ref().1,
            secret,
            &[]
        ));
    }
}
