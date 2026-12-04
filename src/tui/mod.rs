#![allow(unused_imports)]

pub mod buffer;
mod input;
pub mod terminal;
mod views;

pub use buffer::*;
pub use terminal::*;
#[cfg(test)]
use views::TUI_SPINNER_FRAMES;

use crate::client::{self, ClientTlsStream, ConnectionContext, TransferProgress};
use crate::core::{
    complete_queued_download, compute_active_uploads_etas, compute_queue_etas, default_mock_peers,
    dirs_fallback, estimate_queued_item_eta, format_completed_timestamp, format_file_size,
    format_remaining_time, generate_random_password,
    has_active_client_downloads as core_has_active_client_downloads, mock_directory_entries,
    mock_folder_total_bytes, open_url, parse_host_and_port, queue_status_sort_rank,
    resolve_remote_folder_total_bytes, sort_peers_alphabetically, sort_shared_paths,
    spawn_next_queued_download, test_downloads_dir, ClientActionResult, EtaStabilizer, Local,
    QueueEtaSummary, QueueItemStatus, QueuedDownloadItem, SharedPathSizeResolver,
    SharedPathSizeStatus, UploadEtaTracker, GITHUB_RELEASES_URL, GITHUB_REPO_URL,
};
use crate::protocol::{
    DiscoveredPeer, FileEntry, HandshakeResponse, DEFAULT_TCP_PORT, MIN_SECRET_LEN,
};
use crate::security::{
    clean_display_path, clean_path, validate_shared_file, validate_shared_folder,
    validate_shared_path,
};
use crate::server::{self, ServerHandle, ServerLogEvent};
use arboard::Clipboard;
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::runtime::Runtime;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum TuiTab {
    Client,
    Host,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
pub enum ClientSection {
    #[default]
    Browse,
    Downloads,
    Logs,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
pub enum HostSection {
    #[default]
    Folders,
    Uploads,
    Logs,
}

pub struct LanShareTui {
    pub tokio_rt: Runtime,
    pub should_quit: bool,
    pub test_mode: bool,
    pub mock_session: bool,
    pub secret_confirmed: bool,
    pub current_tab: TuiTab,
    pub show_how_it_works: bool,
    pub active_prompt: Option<InputPrompt>,

    // Share-Ring Secret
    pub ring_secret: String,
    pub secret_cursor_idx: usize,
    pub show_secret_plain: bool,
    pub last_scanned_secret: String,
    pub last_auto_scan: Instant,
    pub local_ips: Vec<String>,

    // Host state
    pub host_folders: Vec<PathBuf>,
    pub host_share_sizes: SharedPathSizeResolver,
    pub selected_host_folder_idx: usize,
    pub host_error: Option<String>,
    pub server_handle: Option<ServerHandle>,
    pub server_logs: VecDeque<ServerLogEvent>,
    server_log_rx: Receiver<ServerLogEvent>,
    server_log_tx: tokio::sync::mpsc::UnboundedSender<ServerLogEvent>,
    pub show_server_logs: bool,

    // Client state
    pub client_ip: String,
    pub client_port: u16,
    pub selected_peer_name: String,
    pub client_dest_folder: PathBuf,
    pub client_error: Option<String>,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub is_scanning: bool,
    scan_rx: Option<Receiver<Vec<DiscoveredPeer>>>,

    // Connected Client Browsing Session
    pub client_connected: bool,
    pub client_connection_lost: bool,
    pub connected_via_direct_ip: bool,
    pub client_handshake: Option<HandshakeResponse>,
    client_stream: Option<ClientTlsStream>,
    pub client_current_path: String,
    pub client_file_list: Vec<FileEntry>,
    pub selected_file_idx: usize,
    pub file_scroll_offset: usize,
    pub client_loading: bool,
    pub client_loading_started_at: Option<Instant>,

    client_action_rx: Receiver<ClientActionResult>,
    client_action_tx: Sender<ClientActionResult>,

    // Multi-Item Download Queue & Progress
    next_queue_id: u64,
    pub download_queue: VecDeque<QueuedDownloadItem>,
    pub active_queue_id: Option<u64>,
    pub active_progress: Option<TransferProgress>,
    progress_finished_at: Option<Instant>,
    active_eta_stabilizer: EtaStabilizer,
    total_eta_stabilizer: EtaStabilizer,
    upload_total_eta_stabilizer: UploadEtaTracker,
    progress_rx: Receiver<TransferProgress>,
    progress_tx: tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    transfer_cancel_tx: Option<tokio::sync::watch::Sender<bool>>,

    // Client Accordion & Scroll State
    pub client_section: ClientSection,
    pub selected_queue_idx: usize,
    pub queue_scroll_offset: usize,
    pub log_scroll_offset: usize,
    pub last_browse_header_y: Option<usize>,
    pub last_downloads_header_y: Option<usize>,
    pub last_logs_header_y: Option<usize>,
    pub last_browse_header_range: Option<(usize, usize)>,
    pub last_downloads_header_range: Option<(usize, usize)>,
    pub last_logs_header_range: Option<(usize, usize)>,
    pub server_log_scroll_offset: usize,
    pub host_section: HostSection,
    pub upload_scroll_offset: usize,
    pub last_host_folders_header_range: Option<(usize, usize)>,
    pub last_host_uploads_header_range: Option<(usize, usize)>,
    pub last_host_logs_header_range: Option<(usize, usize)>,
    pub last_login_copy_bounds: Option<(usize, usize, usize)>,
    pub last_about_github_bounds: Option<(usize, usize, usize)>,
    pub last_about_updates_bounds: Option<(usize, usize, usize)>,

    // Client Activity Log (hidden by default)
    pub client_logs: VecDeque<String>,
    pub show_client_logs: bool,

    // Clipboard & Status Flash
    clipboard: Option<Clipboard>,
    pub status_flash: Option<(String, Instant)>,
    pub quit_confirmed: bool,
    pub stop_server_confirmed: bool,
}

impl LanShareTui {
    pub fn new(
        test_mode: bool,
        initial_secret: Option<String>,
        initial_host_folders: Vec<PathBuf>,
        autostart_host: bool,
    ) -> Self {
        let tokio_rt = Runtime::new().expect("Failed to initialize Tokio runtime");

        let (server_log_tokio_tx, mut server_log_tokio_rx) =
            tokio::sync::mpsc::unbounded_channel::<ServerLogEvent>();
        let (server_log_std_tx, server_log_std_rx) = channel::<ServerLogEvent>();

        tokio_rt.spawn(async move {
            while let Some(evt) = server_log_tokio_rx.recv().await {
                let _ = server_log_std_tx.send(evt);
            }
        });

        let (client_action_tx, client_action_rx) = channel::<ClientActionResult>();

        let (prog_tokio_tx, mut prog_tokio_rx) =
            tokio::sync::mpsc::unbounded_channel::<TransferProgress>();
        let (prog_std_tx, prog_std_rx) = channel::<TransferProgress>();

        tokio_rt.spawn(async move {
            while let Some(p) = prog_tokio_rx.recv().await {
                let _ = prog_std_tx.send(p);
            }
        });

        let default_download = if test_mode {
            let dir = test_downloads_dir();
            let _ = std::fs::create_dir_all(&dir);
            dir
        } else {
            dirs_fallback().join("Downloads")
        };

        let (ring_secret, secret_confirmed) = match initial_secret {
            Some(s) if s.trim().len() >= MIN_SECRET_LEN => (s.trim().to_string(), true),
            Some(s) => (s.trim().to_string(), false),
            None => (String::new(), false),
        };

        let local_ips = crate::network::get_all_local_lan_ips();
        let mut client_logs = VecDeque::new();
        let mut discovered_peers = Vec::new();

        if test_mode {
            discovered_peers = default_mock_peers();
            let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let entry = format!(
                "[{}] Test Mode active: 2 simulated hosts available. Press [p] (or ←/→) to select a computer!",
                ts
            );
            crate::core::spool_log_entry(&format!("[Client] {}", entry));
            client_logs.push_back(entry);
        }

        let mut valid_host_folders = Vec::new();
        let mut host_error = None;
        for f in initial_host_folders {
            match validate_shared_path(&f) {
                Ok(safe) => {
                    if !valid_host_folders.contains(&safe) {
                        valid_host_folders.push(safe);
                    }
                }
                Err(e) => host_error = Some(e),
            }
        }
        sort_shared_paths(&mut valid_host_folders);

        let current_tab = if autostart_host || !valid_host_folders.is_empty() {
            TuiTab::Host
        } else {
            TuiTab::Client
        };

        let mut app = Self {
            tokio_rt,
            should_quit: false,
            test_mode,
            mock_session: false,
            secret_confirmed,
            current_tab,
            show_how_it_works: false,
            active_prompt: None,

            ring_secret: ring_secret.clone(),
            secret_cursor_idx: ring_secret.chars().count(),
            show_secret_plain: false,
            last_scanned_secret: if test_mode {
                ring_secret
            } else {
                String::new()
            },
            last_auto_scan: Instant::now() - Duration::from_secs(10),
            local_ips,

            host_folders: valid_host_folders,
            host_share_sizes: SharedPathSizeResolver::new(),
            selected_host_folder_idx: 0,
            host_error,
            server_handle: None,
            server_logs: VecDeque::new(),
            server_log_rx: server_log_std_rx,
            server_log_tx: server_log_tokio_tx,
            show_server_logs: false,

            client_ip: String::new(),
            client_port: DEFAULT_TCP_PORT,
            selected_peer_name: String::new(),
            client_dest_folder: default_download,
            client_error: None,
            discovered_peers,
            is_scanning: false,
            scan_rx: None,

            client_connected: false,
            client_connection_lost: false,
            connected_via_direct_ip: false,
            client_handshake: None,
            client_stream: None,
            client_current_path: String::new(),
            client_file_list: Vec::new(),
            selected_file_idx: 0,
            file_scroll_offset: 0,
            client_loading: false,
            client_loading_started_at: None,

            client_action_rx,
            client_action_tx,

            next_queue_id: 1,
            download_queue: VecDeque::new(),
            active_queue_id: None,
            active_progress: None,
            progress_finished_at: None,
            active_eta_stabilizer: EtaStabilizer::new(),
            total_eta_stabilizer: EtaStabilizer::new(),
            upload_total_eta_stabilizer: UploadEtaTracker::new(),
            progress_rx: prog_std_rx,
            progress_tx: prog_tokio_tx,
            transfer_cancel_tx: None,

            client_section: ClientSection::Browse,
            selected_queue_idx: 0,
            queue_scroll_offset: 0,
            log_scroll_offset: 0,
            last_browse_header_y: None,
            last_downloads_header_y: None,
            last_logs_header_y: None,
            last_browse_header_range: None,
            last_downloads_header_range: None,
            last_logs_header_range: None,
            server_log_scroll_offset: 0,
            host_section: HostSection::Folders,
            upload_scroll_offset: 0,
            last_host_folders_header_range: None,
            last_host_uploads_header_range: None,
            last_host_logs_header_range: None,
            last_login_copy_bounds: None,
            last_about_github_bounds: None,
            last_about_updates_bounds: None,

            client_logs,
            show_client_logs: false,

            clipboard: None,
            status_flash: None,
            quit_confirmed: false,
            stop_server_confirmed: false,
        };

        crate::core::spool_log_session_start("TUI");

        if autostart_host && !app.host_folders.is_empty() {
            app.toggle_server();
        }

        app
    }

    pub(super) fn is_own_peer(&self, peer: &DiscoveredPeer) -> bool {
        if let Some(ref handle) = self.server_handle {
            if handle.is_running.load(std::sync::atomic::Ordering::Relaxed)
                && peer.port == handle.port
                && (self.local_ips.contains(&peer.ip)
                    || handle.all_ips.contains(&peer.ip)
                    || peer.ip == "127.0.0.1")
            {
                return true;
            }
        }
        false
    }

    pub(super) fn set_flash(&mut self, msg: impl Into<String>) {
        self.status_flash = Some((msg.into(), Instant::now()));
    }

    pub(super) fn copy_to_clipboard(&mut self, text: &str, label: &str) {
        if cfg!(test) {
            self.set_flash(format!("{} copied to clipboard!", label));
            return;
        }
        // Keep the arboard Clipboard handle alive on LanShareTui so X11/Wayland
        // selection ownership is not dropped right after copying.
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok();
        }
        if let Some(ref mut cb) = self.clipboard {
            if cb.set_text(text.to_string()).is_ok() {
                self.set_flash(format!("{} copied to clipboard!", label));
                return;
            }
        }
        self.clipboard = Clipboard::new().ok();
        if let Some(ref mut cb) = self.clipboard {
            if cb.set_text(text.to_string()).is_ok() {
                self.set_flash(format!("{} copied to clipboard!", label));
                return;
            }
        }
        self.set_flash(format!("{} = {}", label, text));
    }

    pub(super) fn get_clipboard_text(&mut self) -> Option<String> {
        if cfg!(test) {
            return None;
        }
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok();
        }
        self.clipboard.as_mut().and_then(|cb| cb.get_text().ok())
    }

    pub(super) fn insert_secret_char(&mut self, c: char) {
        let mut chars: Vec<char> = self.ring_secret.chars().collect();
        if self.secret_cursor_idx > chars.len() {
            self.secret_cursor_idx = chars.len();
        }
        chars.insert(self.secret_cursor_idx, c);
        self.secret_cursor_idx += 1;
        self.ring_secret = chars.into_iter().collect();
    }

    pub(super) fn replace_secret_str(&mut self, s: &str) {
        let clean: String = s
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        if clean.is_empty() {
            return;
        }
        self.ring_secret = clean;
        self.secret_cursor_idx = self.ring_secret.chars().count();
    }

    pub fn push_client_log(&mut self, entry: String) {
        crate::core::spool_log_entry(&format!("[Client] {}", entry));
        if self.client_logs.len() >= 500 {
            self.client_logs.pop_front();
        }
        self.client_logs.push_back(entry);
    }

    pub fn push_server_log(&mut self, evt: ServerLogEvent) {
        crate::core::spool_log_entry(&format!("[Server] [{}] {}", evt.timestamp, evt.message));
        if self.server_logs.len() >= 500 {
            self.server_logs.pop_front();
        }
        self.server_logs.push_back(evt);
    }

    pub fn poll_channels(&mut self) {
        while let Ok(evt) = self.server_log_rx.try_recv() {
            self.push_server_log(evt);
        }

        if let Some(ref rx) = self.scan_rx {
            if let Ok(mut peers) = rx.try_recv() {
                if self.test_mode {
                    for mp in default_mock_peers() {
                        if !peers.iter().any(|p| p.ip == mp.ip) {
                            peers.push(mp);
                        }
                    }
                }
                sort_peers_alphabetically(&mut peers);
                let connected_peer_missing = self.client_connected
                    && !self.mock_session
                    && !self.connected_via_direct_ip
                    && !peers.iter().any(|p| p.ip == self.client_ip);
                self.discovered_peers = peers;
                self.is_scanning = false;
                self.scan_rx = None;
                if connected_peer_missing {
                    self.mark_client_connection_lost();
                }
            }
        }

        while let Ok(prog) = self.progress_rx.try_recv() {
            if let Some(ref msg) = prog.log_message {
                let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                self.push_client_log(format!("[{}] {}", ts, msg));
            }
            if let Some(active_id) = self.active_queue_id {
                if let Some(item) = self.download_queue.iter_mut().find(|i| i.id == active_id) {
                    if prog.bytes_total > 0 {
                        item.total_bytes = Some(prog.bytes_total);
                    } else if prog.bytes_done > 0 {
                        item.total_bytes = Some(prog.bytes_done);
                    }
                }
            }
            if prog.is_finished {
                self.progress_finished_at = Some(Instant::now());
            } else {
                self.progress_finished_at = None;
            }
            self.active_progress = Some(prog);
        }

        if let Some(done_time) = self.progress_finished_at {
            if self.active_queue_id.is_none() && done_time.elapsed() > Duration::from_secs(4) {
                self.active_progress = None;
                self.active_eta_stabilizer.reset();
                self.progress_finished_at = None;
            }
        }

        if let Some((_msg, flash_time)) = &self.status_flash {
            if flash_time.elapsed() > Duration::from_secs(3) {
                self.status_flash = None;
            }
        }

        while let Ok(res) = self.client_action_rx.try_recv() {
            match res {
                ClientActionResult::Connected(mut stream, resp, ip, port) => {
                    if !self.client_ip.trim().is_empty()
                        && (ip != self.client_ip.trim() || port != self.client_port)
                    {
                        self.tokio_rt.spawn(async move {
                            let _ = stream.shutdown().await;
                        });
                        continue;
                    }
                    self.client_loading = false;
                    self.client_connected = true;
                    self.client_connection_lost = false;
                    self.mock_session = false;
                    self.client_ip = ip.clone();
                    self.client_port = port;
                    self.selected_peer_name = resp.server_name.clone();
                    if !self
                        .discovered_peers
                        .iter()
                        .any(|p| p.ip == ip && p.port == port)
                    {
                        self.discovered_peers.push(DiscoveredPeer {
                            host_name: resp.server_name.clone(),
                            ip: ip.clone(),
                            port,
                            last_seen: Instant::now(),
                        });
                        sort_peers_alphabetically(&mut self.discovered_peers);
                    }
                    self.client_handshake = Some(resp.clone());
                    self.client_stream = Some(stream);
                    self.client_current_path.clear();
                    self.selected_file_idx = 0;
                    self.file_scroll_offset = 0;
                    self.client_error = None;

                    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    self.push_client_log(format!(
                        "[{}] Connected to '{}' ({}) [Read-Only]",
                        ts, resp.server_name, ip
                    ));
                    self.refresh_client_listing();
                }
                ClientActionResult::ConnectFailed(err) => {
                    self.set_client_loading(false);
                    self.mock_session = false;
                    self.client_stream = None;
                    if self.client_connected || !self.client_file_list.is_empty() {
                        self.client_connection_lost = true;
                    }
                    self.client_error = Some(err.clone());
                    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    self.push_client_log(format!("[{}] Connection failed: {}", ts, err));
                }
                ClientActionResult::ListingLoaded(stream, loaded_path, entries, notice) => {
                    self.set_client_loading(false);
                    self.client_connection_lost = false;
                    self.client_stream = Some(stream);
                    let path_changed = self.client_current_path != loaded_path;
                    self.client_current_path = loaded_path;
                    self.client_file_list = entries;
                    if path_changed {
                        self.selected_file_idx = 0;
                        self.file_scroll_offset = 0;
                    } else if self.selected_file_idx >= self.client_file_list.len() {
                        self.selected_file_idx = self.client_file_list.len().saturating_sub(1);
                    }
                    self.client_error = notice;
                }
                ClientActionResult::ListingFailed(stream, err) => {
                    self.set_client_loading(false);
                    let is_transport_loss = stream.is_none();
                    self.client_stream = stream;
                    if is_transport_loss {
                        self.client_connection_lost = true;
                    }
                    self.client_error = Some(err.clone());
                    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    self.push_client_log(format!("[{}] Directory error: {}", ts, err));
                }
                ClientActionResult::FolderSizeResolved { id, total_bytes } => {
                    if let Some(item) = self.download_queue.iter_mut().find(|i| i.id == id) {
                        item.total_bytes = Some(total_bytes);
                        self.total_eta_stabilizer.reset();
                    }
                }
                ClientActionResult::QueueItemFinished { id, result } => {
                    let outcome = complete_queued_download(
                        &mut self.download_queue,
                        &mut self.active_queue_id,
                        &mut self.transfer_cancel_tx,
                        self.active_progress.as_ref(),
                        id,
                        &result,
                    );
                    if outcome.cancelled {
                        self.active_progress = None;
                        self.active_eta_stabilizer.reset();
                    } else if let Some(err) = outcome.error {
                        self.active_progress = None;
                        self.active_eta_stabilizer.reset();
                        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                        self.client_error = Some(err.clone());
                        self.push_client_log(format!("[{}] Transfer error: {}", ts, err));
                    } else {
                        self.progress_finished_at = Some(Instant::now());
                        self.set_flash(format!("Finished downloading '{}'", outcome.item_name));
                    }
                    self.active_eta_stabilizer.reset();
                    self.total_eta_stabilizer.reset();

                    self.start_next_queued_download();
                }
            }
        }

        // Note: Automatic periodic refresh is disabled. Use [s] to scan LAN manually.
    }

    pub fn trigger_lan_scan(&mut self) {
        if self.is_scanning {
            return;
        }
        let secret = self.ring_secret.trim().to_string();
        if secret.len() < MIN_SECRET_LEN {
            self.client_error = Some(format!(
                "Enter a LAN secret of at least {} characters to scan.",
                MIN_SECRET_LEN
            ));
            return;
        }
        self.client_error = None;
        self.is_scanning = true;
        self.last_auto_scan = Instant::now();
        let (tx, rx) = channel();
        self.scan_rx = Some(rx);

        self.tokio_rt.spawn(async move {
            let peers =
                client::scan_lan_for_hosts(Duration::from_millis(1500), Some(&secret)).await;
            let _ = tx.send(peers);
        });
    }

    pub(super) fn host_unavailable_message(&self) -> String {
        let host = if self.selected_peer_name.trim().is_empty() {
            if self.client_ip.trim().is_empty() {
                "Host".to_string()
            } else {
                self.client_ip.clone()
            }
        } else {
            self.selected_peer_name.clone()
        };
        format!("Host '{}' is no longer available (connection lost).", host)
    }

    pub(super) fn mark_client_connection_lost(&mut self) {
        self.client_connection_lost = true;
        self.client_stream = None;
        let msg = self.host_unavailable_message();
        self.client_error = Some(msg.clone());
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!("[{}] {}", ts, msg));
    }

    pub fn connect_mock_session(&mut self, host_label: &str, mock_ip: &str) {
        if let Some(mut old_stream) = self.client_stream.take() {
            self.tokio_rt.spawn(async move {
                let _ = old_stream.shutdown().await;
            });
        }
        self.client_connected = true;
        self.client_connection_lost = false;
        self.set_client_loading(false);
        self.connected_via_direct_ip = false;
        self.mock_session = true;
        self.client_ip = mock_ip.to_string();
        self.selected_peer_name = host_label.to_string();
        self.client_current_path.clear();
        self.selected_file_idx = 0;
        self.file_scroll_offset = 0;
        self.client_handshake = Some(HandshakeResponse {
            authenticated: true,
            server_name: host_label.to_string(),
            message: "Connected to simulated LAN host.".to_string(),
            server_auth_token: Vec::new(),
        });
        self.client_file_list = mock_directory_entries(mock_ip, "");
        self.client_error = None;
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!(
            "[{}] Connected to simulated LAN host '{}'.",
            ts, host_label
        ));
    }

    pub(super) fn set_client_loading(&mut self, loading: bool) {
        if loading {
            self.client_loading = true;
            self.client_loading_started_at
                .get_or_insert_with(Instant::now);
        } else {
            self.client_loading = false;
            self.client_loading_started_at = None;
        }
    }

    pub fn clear_errors(&mut self) {
        self.host_error = None;
        self.client_error = None;
    }

    pub fn trigger_connect(&mut self) {
        self.clear_errors();
        let ip = self.client_ip.trim().to_string();
        if self.test_mode
            && (ip.starts_with("mock://") || (ip.is_empty() && self.server_handle.is_none()))
        {
            let (label, target_ip) = if ip.contains("alice") {
                ("Alice-Laptop (Test Mode)", "mock://alice-laptop")
            } else {
                ("Mock-Gaming-PC (Test Mode)", "mock://gaming-pc")
            };
            self.connect_mock_session(label, target_ip);
            return;
        }

        if let Some(mut old_stream) = self.client_stream.take() {
            self.tokio_rt.spawn(async move {
                let _ = old_stream.shutdown().await;
            });
        }
        self.client_connected = false;
        self.client_connection_lost = false;
        self.mock_session = false;
        self.client_handshake = None;
        self.client_current_path.clear();
        self.client_file_list.clear();
        self.selected_file_idx = 0;
        self.file_scroll_offset = 0;

        let pwd = self.ring_secret.trim().to_string();
        let port = self.client_port;
        let tx = self.client_action_tx.clone();
        self.set_client_loading(true);

        self.tokio_rt.spawn(async move {
            match client::connect_to_host(&ip, port, &pwd).await {
                Ok((stream, resp)) => {
                    let _ = tx.send(ClientActionResult::Connected(stream, resp, ip, port));
                }
                Err(e) => {
                    let _ = tx.send(ClientActionResult::ConnectFailed(e));
                }
            }
        });
    }

    pub(super) fn request_listing_for_path(&mut self, target_path: String) {
        self.clear_errors();
        if self.mock_session {
            let path_changed = self.client_current_path != target_path;
            self.client_current_path = target_path;
            self.client_file_list =
                mock_directory_entries(&self.client_ip, &self.client_current_path);
            if path_changed {
                self.selected_file_idx = 0;
                self.file_scroll_offset = 0;
            } else if self.selected_file_idx >= self.client_file_list.len() {
                self.selected_file_idx = self.client_file_list.len().saturating_sub(1);
            }
            self.client_error = None;
            return;
        }

        if self.client_connection_lost {
            self.client_error = Some(self.host_unavailable_message());
            return;
        }

        if self.client_loading {
            return;
        }

        if let Some(mut stream) = self.client_stream.take() {
            let tx = self.client_action_tx.clone();
            self.client_current_path = target_path.clone();
            self.client_file_list.clear();
            self.selected_file_idx = 0;
            self.file_scroll_offset = 0;
            self.set_client_loading(true);

            self.tokio_rt.spawn(async move {
                match client::request_directory_listing_with_notice_checked(
                    &mut stream,
                    &target_path,
                )
                .await
                {
                    Ok((entries, notice)) => {
                        let _ = tx.send(ClientActionResult::ListingLoaded(
                            stream,
                            target_path,
                            entries,
                            notice,
                        ));
                    }
                    Err(e) => {
                        if e.connection_lost {
                            let _ = stream.shutdown().await;
                            let _ = tx.send(ClientActionResult::ListingFailed(None, e.message));
                        } else {
                            let _ =
                                tx.send(ClientActionResult::ListingFailed(Some(stream), e.message));
                        }
                    }
                }
            });
        } else if self.client_connected {
            self.mark_client_connection_lost();
        }
    }

    pub fn refresh_client_listing(&mut self) {
        self.request_listing_for_path(self.client_current_path.clone());
    }

    pub fn navigate_into(&mut self, folder_name: &str) {
        let target_path = if self.client_current_path.is_empty() {
            folder_name.to_string()
        } else {
            format!("{}/{}", self.client_current_path, folder_name)
        };
        self.request_listing_for_path(target_path);
    }

    pub fn navigate_up(&mut self) {
        if self.client_current_path.is_empty() {
            if self.client_connection_lost {
                self.client_error = Some(self.host_unavailable_message());
            } else {
                self.clear_errors();
            }
            return;
        }
        let target_path = if let Some(idx) = self.client_current_path.rfind('/') {
            self.client_current_path[..idx].to_string()
        } else {
            String::new()
        };
        self.request_listing_for_path(target_path);
    }

    pub fn disconnect_client(&mut self) {
        if let Some(mut stream) = self.client_stream.take() {
            self.tokio_rt.spawn(async move {
                let _ = stream.shutdown().await;
            });
        }
        self.client_connected = false;
        self.client_connection_lost = false;
        self.connected_via_direct_ip = false;
        self.mock_session = false;
        self.client_handshake = None;
        self.client_file_list.clear();
        self.selected_file_idx = 0;
        self.file_scroll_offset = 0;
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!("[{}] Disconnected from peer.", ts));
    }

    pub fn cancel_active_transfer(&mut self) {
        if let Some(tx) = self.transfer_cancel_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(active_id) = self.active_queue_id.take() {
            self.download_queue.retain(|i| i.id != active_id);
        }
        self.active_progress = None;
        self.active_eta_stabilizer.reset();
        self.total_eta_stabilizer.reset();
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.push_client_log(format!("[{}] Transfer cancelled by user.", ts));
        self.set_flash("Cancelled active transfer.");
    }

    pub fn enqueue_download(&mut self, entry: FileEntry) {
        if !self.mock_session
            && (self.client_connection_lost
                || (self.client_connected && !self.client_loading && self.client_stream.is_none()))
        {
            self.mark_client_connection_lost();
            return;
        }
        let remote_subpath = if self.client_current_path.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", self.client_current_path, entry.name)
        };

        if self.download_queue.iter().any(|i| {
            i.conn_ctx.ip == self.client_ip
                && i.remote_subpath == remote_subpath
                && matches!(
                    i.status,
                    QueueItemStatus::Pending | QueueItemStatus::Downloading
                )
        }) {
            self.set_flash(format!(
                "'{}' is already in the download queue.",
                entry.name
            ));
            return;
        }

        let id = self.next_queue_id;
        self.next_queue_id += 1;

        let peer_name = self
            .client_handshake
            .as_ref()
            .map(|h| h.server_name.clone())
            .unwrap_or_else(|| self.client_ip.clone());

        let total_bytes = if entry.is_dir {
            if self.mock_session {
                Some(mock_folder_total_bytes(&self.client_ip, &remote_subpath))
            } else {
                None
            }
        } else {
            Some(entry.size)
        };

        let conn_ctx = ConnectionContext {
            ip: self.client_ip.clone(),
            port: self.client_port,
            password: self.ring_secret.trim().to_string(),
            peer_name: Some(peer_name.clone()),
        };

        let item = QueuedDownloadItem {
            id,
            peer_name: peer_name.clone(),
            conn_ctx: conn_ctx.clone(),
            is_mock: self.mock_session,
            entry: entry.clone(),
            remote_subpath: remote_subpath.clone(),
            local_dest_dir: self.client_dest_folder.clone(),
            status: QueueItemStatus::Pending,
            started_at: None,
            elapsed_duration: None,
            completed_at: None,
            total_bytes,
        };

        self.download_queue.push_back(item);
        self.total_eta_stabilizer.reset();

        if entry.is_dir && !self.mock_session {
            let tx = self.client_action_tx.clone();
            self.tokio_rt.spawn(async move {
                if let Some(total_bytes) =
                    resolve_remote_folder_total_bytes(conn_ctx, remote_subpath).await
                {
                    let _ = tx.send(ClientActionResult::FolderSizeResolved { id, total_bytes });
                }
            });
        }

        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let kind = if entry.is_dir { "folder" } else { "file" };
        self.push_client_log(format!(
            "[{}] Queued {} '{}' from {}.",
            ts, kind, entry.name, peer_name
        ));
        self.set_flash(format!("Queued {} '{}'", kind, entry.name));

        if self.active_queue_id.is_none() {
            self.start_next_queued_download();
        }
    }

    pub(super) fn start_next_queued_download(&mut self) {
        spawn_next_queued_download(
            &self.tokio_rt,
            &mut self.download_queue,
            &mut self.active_queue_id,
            &mut self.transfer_cancel_tx,
            &self.client_action_tx,
            &self.progress_tx,
        );
    }

    pub fn cycle_peer(&mut self, forward: bool) {
        if self.discovered_peers.is_empty() {
            self.set_flash("No peers discovered yet. Press [s] to scan.");
            return;
        }
        let len = self.discovered_peers.len();
        let next_idx = match self.discovered_peers.iter().position(|p| {
            self.client_connected
                && !self.client_connection_lost
                && p.ip == self.client_ip
                && p.port == self.client_port
        }) {
            Some(cur_idx) => {
                if forward {
                    (cur_idx + 1) % len
                } else {
                    (cur_idx + len - 1) % len
                }
            }
            None => {
                if forward {
                    0
                } else {
                    len - 1
                }
            }
        };
        let peer = self.discovered_peers[next_idx].clone();
        self.connected_via_direct_ip = false;
        self.client_ip = peer.ip.clone();
        self.client_port = peer.port;
        self.selected_peer_name = peer.host_name.clone();
        self.trigger_connect();
    }

    pub fn active_server_downloads(&self) -> usize {
        self.server_handle
            .as_ref()
            .map(|h| {
                h.active_downloads
                    .load(std::sync::atomic::Ordering::Relaxed)
            })
            .unwrap_or(0)
    }

    pub fn has_active_client_downloads(&self) -> bool {
        core_has_active_client_downloads(
            self.active_progress.as_ref(),
            self.active_queue_id,
            &self.download_queue,
        )
    }

    pub fn is_hosting_active(&self) -> bool {
        self.server_handle
            .as_ref()
            .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false)
    }

    pub fn can_change_secret(&self) -> bool {
        !self.is_hosting_active() && !self.has_active_client_downloads()
    }

    pub fn needs_close_confirmation(&self) -> bool {
        self.is_hosting_active()
            || self.active_server_downloads() > 0
            || self.has_active_client_downloads()
    }

    pub fn toggle_server(&mut self) {
        let is_running = self
            .server_handle
            .as_ref()
            .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false);

        if is_running {
            self.clear_errors();
            let active_dl = self.active_server_downloads();
            if active_dl > 0 && !self.stop_server_confirmed {
                self.stop_server_confirmed = true;
                self.set_flash(format!(
                    "CRITICAL: Peer is downloading ({} active transfer{})! Press [S] again to abort transfer and stop sharing.",
                    active_dl,
                    if active_dl == 1 { "" } else { "s" }
                ));
                return;
            }

            self.stop_server_confirmed = false;
            let local_ips = self.local_ips.clone();
            let s_ip = self.server_handle.as_ref().map(|h| h.local_ip.clone());
            if let Some(handle) = self.server_handle.take() {
                let _ = handle.stop_sender.send(());
                if active_dl > 0 {
                    self.set_flash("Aborted peer transfer and stopped Share-Ring server.");
                } else {
                    self.set_flash("Stopped Share-Ring server.");
                }
            }
            self.discovered_peers.retain(|p| {
                !local_ips.contains(&p.ip) && s_ip.as_deref() != Some(&p.ip) && p.ip != "127.0.0.1"
            });
            return;
        }

        if self.host_folders.is_empty() {
            self.host_error =
                Some("Add at least one folder to share first (press [a]).".to_string());
            return;
        }
        if self.ring_secret.trim().len() < MIN_SECRET_LEN {
            self.host_error = Some(format!(
                "Share-Ring secret must be at least {} characters.",
                MIN_SECRET_LEN
            ));
            return;
        }

        let folders = self.host_folders.clone();
        let pwd = self.ring_secret.trim().to_string();
        let log_tx = self.server_log_tx.clone();

        match self
            .tokio_rt
            .block_on(server::start_server(folders, pwd, None, log_tx))
        {
            Ok(handle) => {
                if self.test_mode {
                    crate::core::spawn_mock_server_downloads(&self.tokio_rt, &handle);
                }
                self.host_error = None;
                self.set_flash(format!("Hosting read-only on {}", handle.local_ip));
                self.server_handle = Some(handle);
            }
            Err(e) => {
                self.host_error = Some(e.to_string());
            }
        }
    }

    pub(super) fn expand_tilde(input: &str) -> PathBuf {
        let trimmed = input.trim();
        if trimmed == "~" {
            return dirs_fallback();
        }
        if let Some(rest) = trimmed
            .strip_prefix("~/")
            .or_else(|| trimmed.strip_prefix(r"~\"))
        {
            return dirs_fallback().join(rest);
        }
        PathBuf::from(trimmed)
    }
}

pub fn run_tui(mut app: LanShareTui) -> io::Result<()> {
    let _guard = TerminalGuard::enter()?;
    let mut stdout = io::stdout();
    let mut last_frame = String::new();

    while !app.should_quit {
        app.poll_channels();

        let (cols, rows) = terminal_size();
        let mut screen = ScreenBuffer::new(cols, rows);
        app.render(&mut screen);
        let frame = screen.to_ansi_frame();

        if frame != last_frame {
            stdout.write_all(frame.as_bytes())?;
            stdout.flush()?;
            last_frame = frame;
        }

        let events = poll_key_events();
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(30));
        } else {
            for ev in events {
                app.handle_key(ev);
                if app.should_quit {
                    break;
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;
