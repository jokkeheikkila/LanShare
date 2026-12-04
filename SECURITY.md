# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| 1.3.x   | Yes       |
| 1.2.x   | Yes       |
| 1.1.x   | Yes       |
| 1.0.x   | Yes       |
| < 1.0.0 | No        |

## Reporting a Vulnerability

If you discover a security vulnerability in LanShare, please **do not** open a public GitHub issue with exploit details.

Instead, report it privately via GitHub Security Advisories (**Security -> Advisories -> Report a vulnerability** on the repository) and include:

1. A description of the vulnerability and affected component (e.g., discovery, TLS authentication, path sanitization, or transfer integrity).
2. Minimal steps to reproduce or a proof of concept.
3. The LanShare version, OS, and configuration involved.

You can expect an acknowledgment and initial triage update before any fix is published or coordinated for disclosure.

## Security Model & Threat Assumptions

- **Local-Network Scope**: LanShare rejects connections to public/non-private IP addresses and is designed strictly for private LANs and private overlay networks (`100.64.0.0/10`, `fc00::/7`). It is a peer-to-peer shared-secret tool and does not provide individual user accounts, SSO/RBAC, or centralized enterprise SIEM governance.
- **Encrypted V3 Discovery & Replay Protection**:
  - Share-Ring secrets require at least **10 characters** and derive independent subkeys via **PBKDF2-HMAC-SHA256** (`100,000` rounds, domain-separated salts), held in `zeroize`-protected memory buffers and indexed only by salted SHA-256 lookup digests.
  - V3 UDP discovery beacons and reverse-connect requests encrypt their metadata (`host_name`, `port`, `client_name`, `tcp_port`) with **ChaCha20-Poly1305** AEAD so passive LAN observers see zero plaintext hostnames or ports.
  - Discovery probes and reverse-connect requests bind Unix epoch timestamps (`±90s` freshness window) and endpoint IP addresses (`client_ip`, `target_ip`) with time-bounded nonce replay caches and per-IP beacon cache quotas (`MAX_BEACONS_PER_IP = 8`).
- **Mutual TLS 1.3 & Session Pinning**:
  - All browsing and file transfers use **TLS 1.3** (`rustls 0.23` + `ring`, TLS 1.2 disabled) with domain-separated RFC 8446 TLS keying material exporters (`EXPORTER-lanshare-auth-v1` and `EXPORTER-lanshare-server-auth-v1`) verified in constant time via HMAC-SHA256.
  - Active transfers pin the remote host's leaf certificate SHA-256 fingerprint across DHCP IP reassignments.
- **File, Transfer & Terminal Integrity**:
  - Remote and local paths enforce strict sanitization (blocking `..` traversal, control characters, Windows reserved device names, trailing dots/spaces, and symlinks/reparse points) plus `O_NOFOLLOW` (Unix) and `FILE_FLAG_OPEN_REPARSE_POINT` (Windows) handle verification.
  - Downloads stream into `<filename>.lanshare.part` staging files with **whole-file SHA-256** verification (including cryptographic prefix/existing-file verification before resuming or skipping) and atomic rename upon completion.
  - All peer-supplied strings and disk log entries strip ASCII C0/DEL and Unicode C1 control characters to prevent ANSI/OSC terminal escape injection and log forging.
- **Automation Best Practices**: Prefer `--secret-env <VAR>`, `LANSHARE_SECRET`, or `--secret-stdin` over `-s`/`--secret <SECRET>` so secrets do not appear in process listings or shell history.

## Verifying Release Downloads

Every tagged GitHub Release publishes `SHA256SUMS.txt` alongside cryptographic **GitHub SLSA Build Provenance** attestations (and SignPath Authenticode signatures on Windows once configured):

```bash
# 1. Verify SHA-256 checksum
sha256sum -c SHA256SUMS.txt --ignore-missing

# 2. Verify cryptographic GitHub Actions SLSA build provenance
gh attestation verify lanshare-gui-linux-x64 --repo jokkeheikkila/LanShare
```
