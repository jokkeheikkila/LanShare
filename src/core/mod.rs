use crate::client::{self, ClientTlsStream, ConnectionContext, TransferProgress};
use crate::protocol::{
    ClientCommand, DiscoveredPeer, FileEntry, HandshakeResponse, ServerCommandResponse,
};
use crate::security::{is_symlink_or_reparse, sanitize_client_relative_path};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use walkdir::WalkDir;

pub mod eta;
pub mod mock;
pub mod time;

pub use eta::*;
pub use mock::*;
pub use time::*;

/// Results posted by background client network and download worker tasks to the UI loop.
pub enum ClientActionResult {
    Connected(ClientTlsStream, HandshakeResponse, String, u16),
    ConnectFailed(String),
    ListingLoaded(ClientTlsStream, String, Vec<FileEntry>, Option<String>),
    ListingFailed(Option<ClientTlsStream>, String),
    QueueItemFinished { id: u64, result: Result<(), String> },
    FolderSizeResolved { id: u64, total_bytes: u64 },
}

/// Outcome summary produced when a queued download finishes or is cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueCompletionInfo {
    pub item_name: String,
    pub cancelled: bool,
    pub error: Option<String>,
}

/// Stably orders shared paths so folders always appear before individual files.
pub fn sort_shared_paths(paths: &mut [PathBuf]) {
    paths.sort_by_key(|p| !p.is_dir());
}

pub const MAX_SHARED_SIZE_WALK_ENTRIES: usize = 100_000;
pub const MAX_SESSION_LOG_BYTES: u64 = 10 * 1024 * 1024;

/// Computes the byte size of a safe shared file or directory without following symlinks.
/// Caps directory walk at [`MAX_SHARED_SIZE_WALK_ENTRIES`] entries so folders with millions
/// of files do not spin a background thread indefinitely.
pub fn compute_shared_path_size(path: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if is_symlink_or_reparse(&meta) {
        return None;
    }
    if meta.is_file() {
        return Some(meta.len());
    }
    if !meta.is_dir() {
        return None;
    }

    let mut total = 0u64;
    let mut visited = 0usize;
    for entry in WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            std::fs::symlink_metadata(e.path())
                .map(|m| !is_symlink_or_reparse(&m))
                .unwrap_or(false)
        })
        .filter_map(|e| e.ok())
    {
        visited += 1;
        if visited > MAX_SHARED_SIZE_WALK_ENTRIES {
            break;
        }
        if let Ok(m) = std::fs::symlink_metadata(entry.path()) {
            if !is_symlink_or_reparse(&m) && m.is_file() {
                total = total.saturating_add(m.len());
            }
        }
    }
    Some(total)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedPathSizeStatus {
    Ready(u64),
    Calculating,
    Unavailable,
}

#[derive(Clone, Copy, Debug)]
enum SharedSizeCacheEntry {
    Calculating,
    Ready(Option<u64>),
}

/// Non-blocking cache/resolver for local shared folder and file sizes shown in Host UIs.
#[derive(Clone, Default)]
pub struct SharedPathSizeResolver {
    cache: Arc<RwLock<HashMap<PathBuf, SharedSizeCacheEntry>>>,
}

fn cache_read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

fn cache_write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|e| e.into_inner())
}

impl SharedPathSizeResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_request(
        &self,
        path: &Path,
        on_ready: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> SharedPathSizeStatus {
        {
            let guard = cache_read(&self.cache);
            if let Some(entry) = guard.get(path) {
                return match entry {
                    SharedSizeCacheEntry::Calculating => SharedPathSizeStatus::Calculating,
                    SharedSizeCacheEntry::Ready(Some(bytes)) => SharedPathSizeStatus::Ready(*bytes),
                    SharedSizeCacheEntry::Ready(None) => SharedPathSizeStatus::Unavailable,
                };
            }
        }

        let meta = match std::fs::symlink_metadata(path) {
            Ok(m) if !is_symlink_or_reparse(&m) => m,
            _ => {
                let mut guard = cache_write(&self.cache);
                guard.insert(path.to_path_buf(), SharedSizeCacheEntry::Ready(None));
                return SharedPathSizeStatus::Unavailable;
            }
        };

        if meta.is_file() {
            let len = meta.len();
            let mut guard = cache_write(&self.cache);
            guard.insert(path.to_path_buf(), SharedSizeCacheEntry::Ready(Some(len)));
            return SharedPathSizeStatus::Ready(len);
        }

        if cfg!(test) {
            let total = compute_shared_path_size(path);
            let mut guard = cache_write(&self.cache);
            guard.insert(path.to_path_buf(), SharedSizeCacheEntry::Ready(total));
            return match total {
                Some(bytes) => SharedPathSizeStatus::Ready(bytes),
                None => SharedPathSizeStatus::Unavailable,
            };
        }

        {
            let mut guard = cache_write(&self.cache);
            if let Some(existing) = guard.get(path) {
                return match existing {
                    SharedSizeCacheEntry::Calculating => SharedPathSizeStatus::Calculating,
                    SharedSizeCacheEntry::Ready(Some(bytes)) => SharedPathSizeStatus::Ready(*bytes),
                    SharedSizeCacheEntry::Ready(None) => SharedPathSizeStatus::Unavailable,
                };
            }
            guard.insert(path.to_path_buf(), SharedSizeCacheEntry::Calculating);
        }

        let path_owned = path.to_path_buf();
        let cache = self.cache.clone();
        std::thread::spawn(move || {
            let total = compute_shared_path_size(&path_owned);
            {
                let mut guard = cache_write(&cache);
                if guard.contains_key(&path_owned) {
                    guard.insert(path_owned, SharedSizeCacheEntry::Ready(total));
                }
            }
            if let Some(cb) = on_ready {
                cb();
            }
        });

        SharedPathSizeStatus::Calculating
    }

    pub fn invalidate(&self, path: &Path) {
        let mut guard = cache_write(&self.cache);
        guard.remove(path);
    }

    pub fn clear(&self) {
        let mut guard = cache_write(&self.cache);
        guard.clear();
    }
}

/// Sorts discovered LAN peers in-place case-insensitively by host name, then IP and TCP port.
pub fn sort_peers_alphabetically(peers: &mut [DiscoveredPeer]) {
    peers.sort_by(|a, b| {
        a.host_name
            .to_lowercase()
            .cmp(&b.host_name.to_lowercase())
            .then_with(|| a.ip.cmp(&b.ip))
            .then_with(|| a.port.cmp(&b.port))
    });
}

/// Parses a user-entered Direct IP/hostname string (supporting `host`, `host:port`, `[ipv6]:port`, or bare `ipv6`).
pub fn parse_host_and_port(input: &str, default_port: u16) -> (String, u16) {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((host, after)) = rest.split_once(']') {
            if let Some(port_str) = after.strip_prefix(':') {
                if let Ok(port) = port_str.parse::<u16>() {
                    if port > 0 {
                        return (host.to_string(), port);
                    }
                }
            }
            return (host.to_string(), default_port);
        }
    }
    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if !host.contains(':') {
            if let Ok(port) = port_str.parse::<u16>() {
                if port > 0 {
                    return (host.to_string(), port);
                }
            }
        }
    }
    (trimmed.to_string(), default_port)
}

/// Returns display ordering priority for queue entries (`Downloading` -> `Pending` -> `Failed` -> `Completed` -> `Cancelled`).
pub fn queue_status_sort_rank(status: &QueueItemStatus) -> u8 {
    match status {
        QueueItemStatus::Downloading => 0,
        QueueItemStatus::Pending => 1,
        QueueItemStatus::Failed(_) => 2,
        QueueItemStatus::Completed => 3,
        QueueItemStatus::Cancelled => 4,
    }
}

/// Reports whether a client session currently has an active or pending download.
pub fn has_active_client_downloads(
    active_progress: Option<&TransferProgress>,
    active_queue_id: Option<u64>,
    download_queue: &VecDeque<QueuedDownloadItem>,
) -> bool {
    active_progress.map(|p| !p.is_finished).unwrap_or(false)
        || active_queue_id.is_some()
        || download_queue.iter().any(|i| {
            matches!(
                i.status,
                QueueItemStatus::Downloading | QueueItemStatus::Pending
            )
        })
}

/// Starts the next `Pending` item in `download_queue` when no item is currently active.
pub fn spawn_next_queued_download(
    tokio_rt: &tokio::runtime::Runtime,
    download_queue: &mut VecDeque<QueuedDownloadItem>,
    active_queue_id: &mut Option<u64>,
    transfer_cancel_tx: &mut Option<tokio::sync::watch::Sender<bool>>,
    action_tx: &Sender<ClientActionResult>,
    prog_tx: &tokio::sync::mpsc::UnboundedSender<TransferProgress>,
) {
    if active_queue_id.is_some() {
        return;
    }

    let next_item = download_queue
        .iter_mut()
        .find(|i| i.status == QueueItemStatus::Pending)
        .map(|i| {
            i.status = QueueItemStatus::Downloading;
            i.started_at = Some(Instant::now());
            i.clone()
        });

    let Some(item) = next_item else {
        return;
    };

    *active_queue_id = Some(item.id);
    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    *transfer_cancel_tx = Some(cancel_tx);

    let tx = action_tx.clone();
    let prog_tx = prog_tx.clone();

    tokio_rt.spawn(async move {
        let item_id = item.id;
        let res = execute_queued_download(item, prog_tx, cancel_rx).await;
        let _ = tx.send(ClientActionResult::QueueItemFinished {
            id: item_id,
            result: res,
        });
    });
}

/// Updates queue bookkeeping when a download worker completes, fails, or is cancelled by the user.
pub fn complete_queued_download(
    download_queue: &mut VecDeque<QueuedDownloadItem>,
    active_queue_id: &mut Option<u64>,
    transfer_cancel_tx: &mut Option<tokio::sync::watch::Sender<bool>>,
    active_progress: Option<&TransferProgress>,
    id: u64,
    result: &Result<(), String>,
) -> QueueCompletionInfo {
    *transfer_cancel_tx = None;
    if *active_queue_id == Some(id) {
        *active_queue_id = None;
    }

    let (cancelled, error) = match result {
        Ok(()) => (false, None),
        Err(e) if e.contains("cancelled") => (true, None),
        Err(e) => (false, Some(e.clone())),
    };

    let mut info = QueueCompletionInfo {
        item_name: String::new(),
        cancelled,
        error,
    };

    if let Some(item) = download_queue.iter_mut().find(|i| i.id == id) {
        if let Some(start) = item.started_at {
            item.elapsed_duration = Some(start.elapsed());
        }
        if item.total_bytes.is_none() {
            if let Some(prog) = active_progress {
                if prog.bytes_total > 0 {
                    item.total_bytes = Some(prog.bytes_total);
                } else if prog.bytes_done > 0 {
                    item.total_bytes = Some(prog.bytes_done);
                }
            }
        }
        info.item_name = item.entry.name.clone();
        match result {
            Ok(()) => {
                item.status = QueueItemStatus::Completed;
                item.completed_at = Some(Local::now());
            }
            Err(e) if e.contains("cancelled") => {
                item.status = QueueItemStatus::Cancelled;
            }
            Err(e) => {
                item.status = QueueItemStatus::Failed(e.clone());
            }
        }
    }

    if info.cancelled {
        download_queue.retain(|i| i.id != id);
    }

    info
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueItemStatus {
    Pending,
    Downloading,
    Completed,
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct QueuedDownloadItem {
    pub id: u64,
    pub peer_name: String,
    pub conn_ctx: ConnectionContext,
    pub is_mock: bool,
    pub entry: FileEntry,
    pub remote_subpath: String,
    pub local_dest_dir: PathBuf,
    pub status: QueueItemStatus,
    pub started_at: Option<Instant>,
    pub elapsed_duration: Option<Duration>,
    pub completed_at: Option<LocalDateTime>,
    pub total_bytes: Option<u64>,
}

/// Executes a single queued download item (either mock or real TLS session) and reports progress.
pub async fn execute_queued_download(
    item: QueuedDownloadItem,
    prog_tx: tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    cancel_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    if item.is_mock {
        simulate_mock_download(
            &item.conn_ctx.ip,
            item.entry,
            item.remote_subpath,
            item.local_dest_dir,
            prog_tx,
            cancel_rx,
        )
        .await
    } else {
        let mut ctx = item.conn_ctx;
        if ctx.peer_name.is_none()
            && !item.peer_name.trim().is_empty()
            && item.peer_name.trim().parse::<std::net::IpAddr>().is_err()
        {
            ctx.peer_name = Some(item.peer_name.clone());
        }
        let target_label = item.entry.name.clone();
        let total_bytes = item.total_bytes.unwrap_or(item.entry.size);
        let policy = client::ReconnectPolicy::default();
        let mut cancel_rx_conn = cancel_rx.clone();

        match client::connect_with_wait(
            &mut ctx,
            policy,
            Some(&prog_tx),
            client::ReconnectProgressContext {
                selected_target: &target_label,
                bytes_done: 0,
                bytes_total: total_bytes,
                file_index: 1,
                total_files: 1,
                after_drop: false,
            },
            &mut cancel_rx_conn,
        )
        .await
        {
            Ok((mut dl_stream, _)) => {
                let dl_res = if item.entry.is_dir {
                    client::download_folder_recursively_with_policy(
                        &mut dl_stream,
                        Some(&mut ctx),
                        policy,
                        &item.remote_subpath,
                        &item.local_dest_dir,
                        Some(prog_tx),
                        cancel_rx,
                    )
                    .await
                } else {
                    match sanitize_client_relative_path(&item.local_dest_dir, &item.entry.name) {
                        Ok(dest_file) => {
                            client::download_single_file_with_policy(
                                &mut dl_stream,
                                Some(&mut ctx),
                                policy,
                                &target_label,
                                &item.remote_subpath,
                                &dest_file,
                                Some(prog_tx),
                                1,
                                1,
                                cancel_rx,
                                None,
                            )
                            .await
                        }
                        Err(e) => Err(format!("Unsafe filename from server: {}", e)),
                    }
                };
                let _ = dl_stream.shutdown().await;
                dl_res
            }
            Err(e) => Err(e),
        }
    }
}

pub fn validate_cli_secret(raw: String) -> Result<String, String> {
    let trimmed = raw.trim().to_string();
    if trimmed.len() < crate::protocol::MIN_SECRET_LEN {
        return Err(format!(
            "Share-Ring secret must be at least {} characters.",
            crate::protocol::MIN_SECRET_LEN
        ));
    }
    Ok(trimmed)
}

pub fn read_secret_from_env(var_name: &str) -> Result<String, String> {
    let val = std::env::var(var_name)
        .map_err(|_| format!("Environment variable '{}' is not set.", var_name))?;
    validate_cli_secret(val)
}

pub fn read_secret_from_stdin() -> Result<String, String> {
    use std::io::BufRead;
    let mut line = String::new();
    let stdin = std::io::stdin();
    stdin
        .lock()
        .read_line(&mut line)
        .map_err(|e| format!("Failed to read secret from stdin: {}", e))?;
    validate_cli_secret(line)
}

pub fn generate_random_password() -> String {
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    // Largest multiple of 31 fitting in a byte (248 = 8 * 31) for unbiased rejection sampling.
    const LIMIT: u8 = 248;

    let mut groups = Vec::with_capacity(4);
    for _ in 0..4 {
        let mut group = String::with_capacity(4);
        while group.len() < 4 {
            let buf: [u8; 8] = crate::network::random_bytes();
            for &b in &buf {
                if b < LIMIT && group.len() < 4 {
                    group.push(CHARS[(b as usize) % CHARS.len()] as char);
                }
            }
        }
        groups.push(group);
    }
    groups.join("-")
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if bytes == 0 {
        return "0 B".to_string();
    }

    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.0} MB", (bytes as f64 / MB as f64).round())
    } else if bytes >= KB {
        format!("{:.0} KB", (bytes as f64 / KB as f64).round())
    } else {
        format!("{} B", bytes)
    }
}

/// Formats a Share-Ring secret for display in constrained-width UI panels.
/// If `is_plain` is false, returns masked bullet characters ("••••••••••••").
/// If `is_plain` is true and secret exceeds `max_line_len`, wraps it across multiple lines
/// preferring delimiter breaks (`-`, `_`, ` `) or hard wrapping without altering the underlying secret.
pub fn format_secret_display(secret: &str, is_plain: bool, max_line_len: usize) -> String {
    if !is_plain {
        return "••••••••••••".to_string();
    }
    if secret.len() <= max_line_len {
        return secret.to_string();
    }
    let mut lines = Vec::new();
    let mut remaining = secret;
    while !remaining.is_empty() {
        if remaining.len() <= max_line_len {
            lines.push(remaining.to_string());
            break;
        }
        let chunk = &remaining[..max_line_len];
        let split_at = if let Some(last_break) = chunk.rfind(['-', '_', ' ']) {
            if last_break >= max_line_len / 2 {
                last_break + 1
            } else {
                max_line_len
            }
        } else {
            max_line_len
        };
        lines.push(remaining[..split_at].trim_end().to_string());
        remaining = remaining[split_at..].trim_start();
    }
    lines.join("\n")
}

/// Fetches the recursive byte size of a queued remote folder over a short-lived manifest query.
pub async fn resolve_remote_folder_total_bytes(
    conn_ctx: ConnectionContext,
    subpath: String,
) -> Option<u64> {
    let (mut stream, _) = client::connect_to_host(&conn_ctx.ip, conn_ctx.port, &conn_ctx.password)
        .await
        .ok()?;
    let cmd = ClientCommand::GetDirectoryManifest { subpath };
    let cmd_bytes = serde_json::to_vec(&cmd).ok()?;
    tokio::time::timeout(
        Duration::from_secs(10),
        crate::network::write_frame(&mut stream, &cmd_bytes),
    )
    .await
    .ok()?
    .ok()?;
    let mut total_bytes = 0u64;
    loop {
        let resp_bytes = tokio::time::timeout(
            Duration::from_secs(10),
            crate::network::read_frame(&mut stream),
        )
        .await
        .ok()?
        .ok()?;
        match serde_json::from_slice::<ServerCommandResponse>(&resp_bytes).ok()? {
            ServerCommandResponse::DirectoryManifest {
                files, has_more, ..
            } => {
                for f in files {
                    total_bytes = total_bytes.saturating_add(f.file_size);
                }
                if !has_more {
                    break;
                }
            }
            _ => {
                let _ = stream.shutdown().await;
                return None;
            }
        }
    }
    let _ = stream.shutdown().await;
    Some(total_bytes)
}

pub fn dirs_fallback() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return PathBuf::from(profile);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home);
        }
    }
    if cfg!(unix) {
        PathBuf::from("/tmp")
    } else {
        PathBuf::from(r"C:\")
    }
}

/// Returns an isolated per-process downloads directory used only in Test Mode / unit tests.
pub fn test_downloads_dir() -> PathBuf {
    std::env::temp_dir().join(format!("lanshare-test-downloads-{}", std::process::id()))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn spawn_desktop_open(target: &std::ffi::OsStr, err_context: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut xdg = Command::new("xdg-open");
    xdg.arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match xdg.spawn() {
        Ok(_) => Ok(()),
        Err(_) => {
            let mut gio = Command::new("gio");
            gio.arg("open")
                .arg(target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            gio.spawn()
                .map(|_| ())
                .map_err(|e| format!("Failed to open {}: {}", err_context, e))
        }
    }
}

/// Reveals and selects a file inside the native file manager without executing it
/// (Explorer `/select,` on Windows, Finder `-R` on macOS, parent directory on Linux/Unix).
pub fn reveal_file_in_explorer(path: &std::path::Path) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let clean = crate::security::clean_display_path(path).replace('"', "");
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", clean))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to reveal file in Explorer: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to reveal file in Finder: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let parent = path.parent().unwrap_or(path);
        open_folder_in_explorer(parent)
    }
}

/// Opens a directory in the native file explorer / manager (Explorer on Windows, xdg-open on Linux, Finder on macOS).
pub fn open_folder_in_explorer(path: &std::path::Path) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }

    if !path.exists() {
        let _ = std::fs::create_dir_all(path);
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Explorer: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Finder: {}", e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        spawn_desktop_open(path.as_os_str(), "file manager")
    }
}

pub const GITHUB_REPO_URL: &str = "https://github.com/jokkeheikkila/LanShare";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/jokkeheikkila/LanShare/releases";

#[cfg(target_os = "windows")]
fn windows_shell_open(target: &std::ffi::OsStr, kind: &str) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOWNORMAL: i32 = 1;
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `op` and `file` are valid NUL-terminated UTF-16 buffers kept alive across the call;
    // unused pointer arguments and `hwnd` are intentionally null.
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc > 32 {
        Ok(())
    } else {
        Err(format!(
            "Failed to open {} (ShellExecuteW code {})",
            kind, rc
        ))
    }
}

fn open_in_os(target: &std::ffi::OsStr, kind: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_shell_open(target, kind)
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open {}: {}", kind, e))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        spawn_desktop_open(target, kind)
    }
}

pub fn open_file_in_default_app(path: &std::path::Path) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }

    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path);
    }

    open_in_os(path.as_os_str(), "file")
}

/// Opens an `http://` or `https://` URL in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http:// and https:// URLs are supported.".to_string());
    }
    if cfg!(test) {
        return Ok(());
    }
    open_in_os(std::ffi::OsStr::new(url), "URL")
}

static LOG_FILE_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub(super) const MAX_RETAINED_LOGS: usize = 10;

fn get_writable_log_dir() -> PathBuf {
    let dir = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(dirs_fallback)
            .join("LanShare")
            .join("logs")
    } else if let Some(xdg_state) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(xdg_state).join("lanshare").join("logs")
    } else {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(dirs_fallback);
        home.join(".local")
            .join("state")
            .join("lanshare")
            .join("logs")
    };

    if std::fs::create_dir_all(&dir).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        return dir;
    }

    std::env::temp_dir().join("lanshare-logs")
}

pub(super) fn prune_old_logs(base_dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(base_dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("lanshare-") && n.ends_with(".log"))
        })
        .collect();
    if logs.len() <= MAX_RETAINED_LOGS {
        return;
    }
    logs.sort();
    let excess = logs.len() - MAX_RETAINED_LOGS;
    for old in logs.into_iter().take(excess) {
        let _ = std::fs::remove_file(old);
    }
}

/// Generates a session-specific timestamped log filename.
///
/// Format: `lanshare-YYYYMMDD-HHMMSS.log` (or `lanshare-YYYYMMDD-HHMMSS-<pid>.log` if duplicate).
pub fn generate_session_log_path(base_dir: &std::path::Path, ts: &str, pid: u32) -> PathBuf {
    let candidate = base_dir.join(format!("lanshare-{}.log", ts));
    if !candidate.exists() {
        candidate
    } else {
        base_dir.join(format!("lanshare-{}-{}.log", ts, pid))
    }
}

/// Returns the path to this session's persistent log file inside the OS user state/log directory.
pub fn get_log_file_path() -> PathBuf {
    LOG_FILE_PATH
        .get_or_init(|| {
            let base_dir = get_writable_log_dir();
            let _ = std::fs::create_dir_all(&base_dir);
            prune_old_logs(&base_dir);
            let ts = Local::now().format("%Y%m%d-%H%M%S");
            let pid = std::process::id();
            generate_session_log_path(&base_dir, &ts, pid)
        })
        .clone()
}

/// Appends a single sanitized line to the persistent log file on disk (capped at [`MAX_SESSION_LOG_BYTES`]).
/// Control and ANSI escape characters are stripped to prevent log forging and terminal escape injection.
pub fn spool_log_entry(line: &str) {
    let clean = crate::security::sanitize_terminal_text(line);
    let path = get_log_file_path();
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() >= MAX_SESSION_LOG_BYTES {
            return;
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{}", clean);
    }
}

/// Writes a prominent session start banner whenever LanShare starts up.
pub fn spool_log_session_start(mode: &str) {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    let version = env!("CARGO_PKG_VERSION");
    let pid = std::process::id();
    let rule = "============================================================";
    let header = format!(
        "[Session Started] {} | LanShare v{} ({}) [PID: {}]",
        ts,
        crate::security::sanitize_terminal_text(version),
        crate::security::sanitize_terminal_text(mode),
        pid
    );
    spool_log_entry("");
    spool_log_entry(rule);
    spool_log_entry(&header);
    spool_log_entry(rule);
}

#[cfg(test)]
mod tests;
