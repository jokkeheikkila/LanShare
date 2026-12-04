use serde::{Deserialize, Serialize};
use std::net::IpAddr;

pub const DEFAULT_TCP_PORT: u16 = 22222;
pub const DEFAULT_UDP_PORT: u16 = 22223;
pub const MIN_SECRET_LEN: usize = 10;
pub const UDP_MAX_CLOCK_SKEW_SECS: u64 = 90;
pub const BEACON_MAGIC: &str = "LANSHARE_BEACON_V3";
pub const PROBE_MAGIC: &str = "LANSHARE_PROBE_V3";
pub const REVERSE_MAGIC: &str = "LANSHARE_REVCONN_V3";

/// Inner encrypted metadata of a V3 `DiscoveryBeacon`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BeaconPayload {
    pub host_name: String,
    pub port: u16,
}

/// V3 UDP Beacon broadcasted or sent via unicast by the server for LAN discovery.
/// Encrypts `(host_name, port)` with `CHACHA20_POLY1305` keyed by a PBKDF2-stretched discovery
/// subkey so passive sniffers on the LAN see only opaque random ciphertext.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub magic: String,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

impl DiscoveryBeacon {
    pub fn new(host_name: String, port: u16, secret: &str) -> Self {
        let payload = BeaconPayload { host_name, port };
        let plain = serde_json::to_vec(&payload).expect("serialize BeaconPayload");
        let (nonce, ciphertext) =
            crate::network::seal_discovery_payload(BEACON_MAGIC, &plain, secret);
        Self {
            magic: BEACON_MAGIC.to_string(),
            nonce,
            ciphertext,
        }
    }

    pub fn decrypt(&self, secret: &str) -> Option<BeaconPayload> {
        if self.magic != BEACON_MAGIC {
            return None;
        }
        let plain = crate::network::open_discovery_payload(
            BEACON_MAGIC,
            &self.nonce,
            &self.ciphertext,
            secret,
        )?;
        let payload: BeaconPayload = serde_json::from_slice(&plain).ok()?;
        if payload.port < 1024 {
            return None;
        }
        Some(payload)
    }
}

/// Active UDP discovery probe sent by a scanning client so hosts with the matching LAN secret
/// immediately reply via unicast (with a small random jitter delay to avoid reply implosion).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryProbe {
    pub magic: String,
    pub nonce: [u8; 16],
    #[serde(default)]
    pub timestamp_secs: u64,
    pub ring_tag: Vec<u8>,
}

impl DiscoveryProbe {
    pub fn new(secret: &str) -> Self {
        let nonce: [u8; 16] = crate::network::random_bytes();
        let timestamp_secs = crate::network::current_unix_secs();
        let ring_tag =
            crate::network::compute_ring_probe_tag(PROBE_MAGIC, &nonce, timestamp_secs, secret);
        Self {
            magic: PROBE_MAGIC.to_string(),
            nonce,
            timestamp_secs,
            ring_tag,
        }
    }

    pub fn verify(&self, secret: &str) -> bool {
        self.magic == PROBE_MAGIC
            && crate::network::is_fresh_udp_timestamp(self.timestamp_secs)
            && crate::network::verify_ring_probe_tag(
                PROBE_MAGIC,
                &self.nonce,
                self.timestamp_secs,
                secret,
                &self.ring_tag,
            )
    }
}

/// Inner encrypted metadata of a V3 `ReverseConnectRequest`.
/// Binds `timestamp_secs`, `client_ip`, and `target_ip` inside the ChaCha20-Poly1305 ciphertext
/// to defeat passive UDP packet replay and source-IP spoofing across hosts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReverseConnectPayload {
    pub client_name: String,
    pub tcp_port: u16,
    #[serde(default)]
    pub timestamp_secs: u64,
    #[serde(default)]
    pub client_ip: Option<IpAddr>,
    #[serde(default)]
    pub target_ip: Option<IpAddr>,
}

impl ReverseConnectPayload {
    /// Verifies that the authenticated payload's `client_ip` and `target_ip` match the actual
    /// packet source IP and one of this host's local LAN/loopback addresses.
    pub fn matches_endpoints(&self, packet_src_ip: IpAddr, local_host_ips: &[String]) -> bool {
        if let Some(expected_client) = self.client_ip {
            let same_ip = expected_client == packet_src_ip
                || (expected_client.is_loopback() && packet_src_ip.is_loopback());
            if !same_ip {
                return false;
            }
        }
        if let Some(expected_target) = self.target_ip {
            if expected_target.is_loopback() {
                if !packet_src_ip.is_loopback() {
                    return false;
                }
            } else {
                let target_str = expected_target.to_string();
                let matches_local = local_host_ips.iter().any(|ip| ip == &target_str)
                    || crate::network::detect_outbound_ip_for(packet_src_ip)
                        == Some(expected_target);
                if !matches_local {
                    return false;
                }
            }
        }
        true
    }
}

/// Authenticated and AEAD-encrypted UDP request sent by a client when direct TCP connection to a
/// local LAN host is blocked by the host's firewall.
/// Prompts the host to initiate an outbound TCP connection back to the client's listener port.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReverseConnectRequest {
    pub magic: String,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

impl ReverseConnectRequest {
    pub fn new(client_name: String, tcp_port: u16, secret: &str) -> Self {
        let payload = ReverseConnectPayload {
            client_name,
            tcp_port,
            timestamp_secs: crate::network::current_unix_secs(),
            client_ip: None,
            target_ip: None,
        };
        let plain = serde_json::to_vec(&payload).expect("serialize ReverseConnectPayload");
        let (nonce, ciphertext) =
            crate::network::seal_discovery_payload(REVERSE_MAGIC, &plain, secret);
        Self {
            magic: REVERSE_MAGIC.to_string(),
            nonce,
            ciphertext,
        }
    }

    pub fn new_for_target(
        client_name: String,
        tcp_port: u16,
        target_ip: IpAddr,
        secret: &str,
    ) -> Self {
        let client_ip = crate::network::detect_outbound_ip_for(target_ip)
            .filter(crate::security::is_private_lan_ip);
        let payload = ReverseConnectPayload {
            client_name,
            tcp_port,
            timestamp_secs: crate::network::current_unix_secs(),
            client_ip,
            target_ip: Some(target_ip),
        };
        let plain = serde_json::to_vec(&payload).expect("serialize ReverseConnectPayload");
        let (nonce, ciphertext) =
            crate::network::seal_discovery_payload(REVERSE_MAGIC, &plain, secret);
        Self {
            magic: REVERSE_MAGIC.to_string(),
            nonce,
            ciphertext,
        }
    }

    pub fn decrypt(&self, secret: &str) -> Option<ReverseConnectPayload> {
        if self.magic != REVERSE_MAGIC {
            return None;
        }
        let plain = crate::network::open_discovery_payload(
            REVERSE_MAGIC,
            &self.nonce,
            &self.ciphertext,
            secret,
        )?;
        let payload: ReverseConnectPayload = serde_json::from_slice(&plain).ok()?;
        if payload.tcp_port < 1024
            || !crate::network::is_fresh_udp_timestamp(payload.timestamp_secs)
        {
            return None;
        }
        Some(payload)
    }
}

/// Discovered peer information displayed in the client UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub host_name: String,
    pub ip: String,
    pub port: u16,
    pub last_seen: std::time::Instant,
}

/// Metadata for a file or directory entry in the remote browser.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_timestamp: u64, // Unix epoch timestamp in seconds
}

/// Initial handshake request from client using channel-bound auth token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeRequest {
    pub auth_token: Vec<u8>,
    pub client_name: String,
}

/// Handshake response from server (strictly read-only share).
/// Includes `server_auth_token` bound to the TLS session using a distinct exporter label
/// so the client can mutually authenticate that the server knows the Share-Ring secret.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeResponse {
    pub authenticated: bool,
    pub server_name: String,
    pub message: String,
    #[serde(default)]
    pub server_auth_token: Vec<u8>,
}

/// Read-only requests that a client can send over the authenticated TLS connection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientCommand {
    /// List directory contents at `subpath` (relative to shared root, empty for root).
    ListDirectory { subpath: String },
    /// Request to download a single file at `subpath` with optional resume offset and prefix SHA-256.
    DownloadFile {
        subpath: String,
        resume_offset: u64,
        #[serde(default)]
        resume_sha256: Option<[u8; 32]>,
    },
    /// Request recursive manifest of a directory at `subpath` to download entire folder.
    GetDirectoryManifest { subpath: String },
}

/// Server response header before raw streams or structured payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerCommandResponse {
    DirectoryListing {
        current_path: String,
        entries: Vec<FileEntry>,
        #[serde(default)]
        notice: Option<String>,
    },
    DirectoryManifest {
        root_folder_name: String,
        files: Vec<ManifestFileEntry>,
        #[serde(default)]
        has_more: bool,
    },
    DownloadReady {
        file_name: String,
        remaining_size: u64,
        total_size: u64,
        start_offset: u64,
        #[serde(default)]
        has_digest_trailer: bool,
        #[serde(default)]
        full_file_digest: bool,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFileEntry {
    pub relative_path: String, // e.g. "sub/doc.txt"
    pub file_size: u64,
}
