#![allow(unused_imports)]

mod actions;
mod browse;
mod host;
mod icons;
mod modals;
mod navigation;
pub mod theme;

use theme::configure_readable_style;
pub use theme::{app_icon, AppPalette, ThemePreference};

use crate::client::{self, ClientTlsStream, ConnectionContext, TransferProgress};
use crate::core::{
    complete_queued_download, compute_active_uploads_etas, compute_queue_etas, default_mock_peers,
    dirs_fallback, estimate_queued_item_eta, format_completed_timestamp, format_file_size,
    format_remaining_time, format_secret_display, generate_random_password,
    has_active_client_downloads as core_has_active_client_downloads, mock_directory_entries,
    mock_folder_total_bytes, open_file_in_default_app, open_folder_in_explorer, open_url,
    parse_host_and_port, queue_status_sort_rank, resolve_remote_folder_total_bytes,
    reveal_file_in_explorer, sort_peers_alphabetically, sort_shared_paths,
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
use eframe::egui::{
    self, Color32, CornerRadius, FontId, RichText, ScrollArea, Stroke, TextStyle, Vec2,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::runtime::Runtime;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum AppTab {
    Client,
    Host,
}

pub const BROWSE_COL_SIZE_W: f32 = 85.0;
pub const BROWSE_COL_DATE_W: f32 = 135.0;
pub const BROWSE_COL_ACTION_W: f32 = 84.0;
pub const DEFAULT_TRANSFER_SECTION_HEIGHT: f32 = 276.0;
pub const MIN_WINDOW_INNER_SIZE: [f32; 2] = [1140.0, 640.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSourceFilter {
    All,
    Client,
    Server,
}

pub struct LanShareApp {
    tokio_rt: Runtime,

    // Theme (Auto reflects OS mode)
    theme_preference: ThemePreference,
    last_applied_dark: Option<bool>,

    // Two-Stage Startup Flow
    secret_confirmed: bool,

    // Single-User Test / Mock Mode
    test_mode: bool,
    mock_session: bool,

    // Active Tab (Browse LAN on left, Share Folders on right)
    current_tab: AppTab,

    // About Modal
    show_about: bool,
    focus_about_window: bool,
    about_window_pos: Option<egui::Pos2>,

    // Shared LAN Secret (used for both discovering computers and sharing folders)
    ring_secret: String,
    show_secret_plain: bool,
    local_ips: Vec<String>,

    // --- Host State ---
    host_folders: Vec<PathBuf>,
    host_share_sizes: SharedPathSizeResolver,
    host_error: Option<String>,
    server_handle: Option<ServerHandle>,
    server_logs: VecDeque<ServerLogEvent>,
    server_log_rx: Receiver<ServerLogEvent>,
    server_log_tx: tokio::sync::mpsc::UnboundedSender<ServerLogEvent>,

    // --- Client State ---
    client_ip: String,
    client_port: u16,
    direct_ip_input: String,
    selected_peer_name: String,
    client_dest_folder: PathBuf,
    client_error: Option<String>,
    discovered_peers: Vec<DiscoveredPeer>,
    is_scanning: bool,
    scan_rx: Option<Receiver<Vec<DiscoveredPeer>>>,

    // Connected Client Browsing Session
    client_connected: bool,
    client_connection_lost: bool,
    connected_via_direct_ip: bool,
    client_handshake: Option<HandshakeResponse>,
    client_stream: Option<ClientTlsStream>,
    client_current_path: String,
    client_file_list: Vec<FileEntry>,
    client_loading: bool,
    client_loading_started_at: Option<Instant>,

    // Async Channel for Client actions
    client_action_rx: Receiver<ClientActionResult>,
    client_action_tx: Sender<ClientActionResult>,

    // Multi-Item Download Queue & Active Transfer Progress
    next_queue_id: u64,
    download_queue: VecDeque<QueuedDownloadItem>,
    active_queue_id: Option<u64>,
    active_progress: Option<TransferProgress>,
    progress_finished_at: Option<Instant>,
    active_eta_stabilizer: EtaStabilizer,
    total_eta_stabilizer: EtaStabilizer,
    upload_total_eta_stabilizer: UploadEtaTracker,
    progress_rx: Receiver<TransferProgress>,
    progress_tx: tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    transfer_cancel_tx: Option<tokio::sync::watch::Sender<bool>>,

    // Client Activity Log
    client_logs: VecDeque<String>,

    // Dedicated Activity Log Window
    show_log_window: bool,
    focus_log_window: bool,
    log_window_pos: Option<egui::Pos2>,
    log_auto_scroll: bool,
    log_source_filter: LogSourceFilter,

    // Clipboard Handle & Status Flash
    clipboard: Option<Clipboard>,
    clipboard_flash: Option<(String, Instant)>,

    // Window Close Confirmation State
    show_close_confirm_dialog: bool,
    close_confirmed: bool,

    // Server Stop Confirmation State
    show_stop_server_confirm_dialog: bool,
    pending_remove_host_folder_idx: Option<usize>,

    // Adjustable Transfer Queue Section Heights
    download_section_height: f32,
    upload_section_height: f32,

    // Resizable Browse Table Name Column Width
    browse_col_name_w: f32,

    // Interactive Hover Link & Directory Highlight State
    hovered_browse_download_idx: Option<usize>,
    hovered_host_remove_idx: Option<usize>,
}

impl LanShareApp {
    pub fn new(cc: &eframe::CreationContext<'_>, test_mode: bool) -> Self {
        Self::with_secret(cc, test_mode, None)
    }

    pub fn with_secret(
        cc: &eframe::CreationContext<'_>,
        test_mode: bool,
        cli_secret: Option<String>,
    ) -> Self {
        let is_initial_dark = match cc.egui_ctx.system_theme() {
            Some(egui::Theme::Dark) => true,
            Some(egui::Theme::Light) => false,
            None => cc.egui_ctx.theme() == egui::Theme::Dark,
        };
        configure_readable_style(&cc.egui_ctx, is_initial_dark);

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

        let (ring_secret, secret_confirmed) = match cli_secret {
            Some(s) if s.trim().len() >= MIN_SECRET_LEN => (s.trim().to_string(), true),
            Some(s) => (s, false),
            None => (String::new(), false),
        };
        let local_ips = crate::network::get_all_local_lan_ips();
        let mut client_logs = VecDeque::new();
        let mut discovered_peers = Vec::new();

        if test_mode {
            discovered_peers = default_mock_peers();
            let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let entry = format!("[{}] Test Mode active with 2 simulated LAN computers.", ts);
            crate::core::spool_log_entry(&format!("[Client] {}", entry));
            client_logs.push_back(entry);
        }

        crate::core::spool_log_session_start("GUI");

        let mut app = Self {
            tokio_rt,
            theme_preference: ThemePreference::Auto,
            last_applied_dark: Some(is_initial_dark),
            secret_confirmed,
            test_mode,
            mock_session: false,
            current_tab: AppTab::Client,
            show_about: false,
            focus_about_window: false,
            about_window_pos: None,

            ring_secret,
            show_secret_plain: false,
            local_ips,

            host_folders: Vec::new(),
            host_share_sizes: SharedPathSizeResolver::new(),
            host_error: None,
            server_handle: None,
            server_logs: VecDeque::new(),
            server_log_rx: server_log_std_rx,
            server_log_tx: server_log_tokio_tx,

            client_ip: String::new(),
            client_port: DEFAULT_TCP_PORT,
            direct_ip_input: String::new(),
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

            client_logs,
            show_log_window: false,
            focus_log_window: false,
            log_window_pos: None,
            log_auto_scroll: true,
            log_source_filter: LogSourceFilter::All,

            clipboard: None,
            clipboard_flash: None,

            show_close_confirm_dialog: false,
            close_confirmed: false,
            show_stop_server_confirm_dialog: false,
            pending_remove_host_folder_idx: None,

            download_section_height: DEFAULT_TRANSFER_SECTION_HEIGHT,
            upload_section_height: DEFAULT_TRANSFER_SECTION_HEIGHT,

            browse_col_name_w: 260.0,

            hovered_browse_download_idx: None,
            hovered_host_remove_idx: None,
        };
        if app.secret_confirmed {
            app.trigger_ring_scan();
        }
        app
    }

    pub fn set_status_flash(&mut self, msg: impl Into<String>) {
        self.clipboard_flash = Some((msg.into(), Instant::now()));
    }

    pub fn clear_errors(&mut self) {
        self.host_error = None;
        self.client_error = None;
    }

    fn switch_tab(&mut self, tab: AppTab) {
        self.current_tab = tab;
        self.clear_errors();
    }

    pub(super) fn copy_to_clipboard(&mut self, ctx: &egui::Context, text: &str, label: &str) {
        ctx.copy_text(text.to_string());
        if !cfg!(test) {
            // Keep the arboard Clipboard handle alive on the app struct so X11/Wayland
            // selection ownership is not dropped right after copying.
            if self.clipboard.is_none() {
                self.clipboard = Clipboard::new().ok();
            }
            if let Some(ref mut cb) = self.clipboard {
                let _ = cb.set_text(text.to_string());
            }
        }
        self.set_status_flash(format!("Copied {}!", label));
    }

    pub fn effective_dark_mode(&self, ctx: &egui::Context) -> bool {
        match self.theme_preference {
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
            ThemePreference::Auto => match ctx.system_theme() {
                Some(egui::Theme::Dark) => true,
                Some(egui::Theme::Light) => false,
                None => ctx.theme() == egui::Theme::Dark,
            },
        }
    }

    pub fn palette(&self, ctx: &egui::Context) -> AppPalette {
        AppPalette::new(self.effective_dark_mode(ctx))
    }

    pub(super) fn cycle_theme(&mut self, ctx: &egui::Context) {
        self.theme_preference = match self.theme_preference {
            ThemePreference::Auto => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::Light,
            ThemePreference::Light => ThemePreference::Auto,
        };
        let is_dark = self.effective_dark_mode(ctx);
        configure_readable_style(ctx, is_dark);
        self.last_applied_dark = Some(is_dark);
    }

    pub fn current_status_message(&self, p: &AppPalette) -> (String, Color32) {
        if let Some((ref msg, time)) = self.clipboard_flash {
            if time.elapsed() < Duration::from_millis(2500) {
                if msg.starts_with("Copied ") {
                    let target = msg.trim_start_matches("Copied ").trim_end_matches('!');
                    return (format!("✓ Copied {} to clipboard", target), p.accent_green);
                } else if msg.contains("already in") {
                    return (format!("ℹ {}", msg), p.accent_amber);
                } else {
                    return (format!("✓ {}", msg), p.accent_green);
                }
            }
        }

        if !self.secret_confirmed {
            let secret_len = self.ring_secret.trim().len();
            if secret_len == 0 {
                (
                    "Enter Share-Ring secret to begin".to_string(),
                    p.text_subtle,
                )
            } else if secret_len < MIN_SECRET_LEN {
                (
                    format!(
                        "Secret must be at least {} characters ({} / {} required)",
                        MIN_SECRET_LEN, secret_len, MIN_SECRET_LEN
                    ),
                    p.accent_amber,
                )
            } else {
                (String::new(), p.text_subtle)
            }
        } else if let Some(ref err) = self.client_error {
            (format!("Error: {}", err), p.accent_red)
        } else if let Some(ref err) = self.host_error {
            (format!("Error: {}", err), p.accent_red)
        } else if let Some(ref prog) = self.active_progress {
            let pct = if prog.bytes_total > 0 {
                ((prog.bytes_done as f64 / prog.bytes_total as f64) * 100.0).clamp(0.0, 100.0)
                    as u32
            } else {
                0
            };
            if crate::core::is_transfer_waiting_status(&prog.file_name) {
                (
                    format!("{} ({}%): {}", prog.selected_target, pct, prog.file_name),
                    p.accent_amber,
                )
            } else if crate::core::is_transfer_verifying_status(&prog.file_name) {
                (prog.file_name.clone(), p.accent_amber)
            } else {
                (
                    format!(
                        "↓ Downloading {}: {}% ({})",
                        prog.file_name,
                        pct,
                        format_file_size(prog.bytes_done)
                    ),
                    p.accent_blue,
                )
            }
        } else if self.is_scanning {
            (
                "Scanning local network for computers...".to_string(),
                p.accent_blue,
            )
        } else if crate::core::should_show_loading_spinner(
            self.client_loading,
            self.client_loading_started_at,
        ) {
            ("Loading folder contents...".to_string(), p.accent_blue)
        } else if self.server_handle.is_some() {
            let count = self.host_folders.len();
            let folder_word = if count == 1 { "folder" } else { "folders" };
            (
                format!("● Hosting active (sharing {} {})", count, folder_word),
                p.accent_green,
            )
        } else {
            (String::new(), p.text_subtle)
        }
    }

    pub(super) fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.palette(&ctx);
        let border_color = p.border;

        egui::Panel::bottom("app_status_bar")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(p.card_secondary_bg)
                    .stroke(Stroke::new(1.0_f32, border_color))
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 14,
                        top: 5,
                        bottom: 5,
                    }),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Right side: Theme toggle and About link (Theme on left, About on right)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let about_link = ui.add(
                            egui::Label::new(
                                RichText::new("About")
                                    .size(12.0)
                                    .underline()
                                    .color(p.text_muted),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if about_link.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if about_link.clicked() {
                            self.show_about = true;
                            self.focus_about_window = true;
                            let id = egui::ViewportId::from_hash_of("about_viewport");
                            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
                            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
                        }
                        let _ = about_link.on_hover_text("About LanShare");

                        ui.add_space(6.0);
                        ui.label(RichText::new("•").size(11.0).color(p.text_subtle));
                        ui.add_space(6.0);

                        let theme_label = match self.theme_preference {
                            ThemePreference::Auto => {
                                if p.is_dark {
                                    "Theme: Auto (Dark)"
                                } else {
                                    "Theme: Auto (Light)"
                                }
                            }
                            ThemePreference::Dark => "Theme: Dark",
                            ThemePreference::Light => "Theme: Light",
                        };
                        let theme_link = ui.add(
                            egui::Label::new(
                                RichText::new(theme_label)
                                    .size(12.0)
                                    .underline()
                                    .color(p.text_muted),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if theme_link.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if theme_link.clicked() {
                            self.cycle_theme(&ctx);
                        }
                        let _ = theme_link.on_hover_text("Switch theme (Auto reflects OS mode)");

                        ui.add_space(10.0);

                        // Left side: Status indicators, secret copy confirmation, and general status
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let (status_text, status_color) = self.current_status_message(&p);
                            if !status_text.is_empty() {
                                let is_strong = status_text.starts_with('✓')
                                    || status_text.starts_with("Error:");
                                let text =
                                    RichText::new(status_text).size(12.0).color(status_color);
                                let text = if is_strong { text.strong() } else { text };
                                ui.add(egui::Label::new(text).truncate());
                            }
                        });
                    });
                });
            });
    }

    pub(super) fn is_local_peer(&self, peer: &DiscoveredPeer) -> bool {
        if peer.ip == "127.0.0.1" || self.local_ips.contains(&peer.ip) {
            return true;
        }
        if let Some(ref handle) = self.server_handle {
            if handle.local_ip == peer.ip || handle.all_ips.contains(&peer.ip) {
                return true;
            }
        }
        false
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

    pub fn is_hosting_active(&self) -> bool {
        self.server_handle
            .as_ref()
            .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false)
    }

    pub fn has_active_client_downloads(&self) -> bool {
        core_has_active_client_downloads(
            self.active_progress.as_ref(),
            self.active_queue_id,
            &self.download_queue,
        )
    }

    pub fn can_change_secret(&self) -> bool {
        !self.is_hosting_active() && !self.has_active_client_downloads()
    }

    pub fn needs_close_confirmation(&self) -> bool {
        self.is_hosting_active()
            || self.active_server_downloads() > 0
            || self.has_active_client_downloads()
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

    pub(super) fn poll_scan_results(&mut self) {
        if let Some(ref rx) = self.scan_rx {
            if let Ok(mut peers) = rx.try_recv() {
                // Ensure local server is present if hosting (Fixes Issue 2)
                if let Some(ref handle) = self.server_handle {
                    let my_name = crate::network::get_computer_name();
                    if !peers
                        .iter()
                        .any(|p| self.is_local_peer(p) && p.port == handle.port)
                    {
                        peers.push(DiscoveredPeer {
                            host_name: my_name,
                            ip: handle.local_ip.clone(),
                            port: handle.port,
                            last_seen: Instant::now(),
                        });
                    }
                }

                sort_peers_alphabetically(&mut peers);
                let connected_peer_missing = self.client_connected
                    && !self.mock_session
                    && !self.connected_via_direct_ip
                    && !peers
                        .iter()
                        .any(|p| p.ip == self.client_ip && p.port == self.client_port);
                self.discovered_peers = peers;
                self.is_scanning = false;
                self.scan_rx = None;
                if connected_peer_missing {
                    self.mark_client_connection_lost();
                }
            }
        }
    }

    pub(super) fn poll_client_action_results(&mut self) {
        while let Ok(action) = self.client_action_rx.try_recv() {
            match action {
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
                    self.client_handshake = Some(resp);
                    self.client_stream = Some(stream);
                    self.client_error = None;
                    self.client_current_path.clear();
                    self.refresh_client_listing();
                }
                ClientActionResult::ConnectFailed(err) => {
                    self.set_client_loading(false);
                    self.mock_session = false;
                    self.client_stream = None;
                    if self.client_connected || !self.client_file_list.is_empty() {
                        // Preserve existing file list and downloads in read-only unavailable state
                        self.client_connection_lost = true;
                    } else {
                        self.client_connected = false;
                        self.client_connection_lost = false;
                    }
                    self.client_error = Some(err);
                }
                ClientActionResult::ListingLoaded(stream, loaded_path, entries, notice) => {
                    self.set_client_loading(false);
                    self.client_connection_lost = false;
                    self.client_stream = Some(stream);
                    self.client_current_path = loaded_path;
                    self.client_file_list = entries;
                    self.client_error = notice;
                }
                ClientActionResult::ListingFailed(stream, err) => {
                    self.set_client_loading(false);
                    let is_transport_loss = stream.is_none();
                    self.client_stream = stream;
                    if is_transport_loss {
                        self.client_connection_lost = true;
                    }
                    self.client_error = Some(err);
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
                    if let Some(err) = outcome.error {
                        self.client_error = Some(err);
                    }
                    self.active_eta_stabilizer.reset();
                    self.total_eta_stabilizer.reset();
                    self.start_next_queued_download();
                }
                ClientActionResult::FolderSizeResolved { id, total_bytes } => {
                    if let Some(item) = self
                        .download_queue
                        .iter_mut()
                        .find(|i| i.id == id && i.status == QueueItemStatus::Pending)
                    {
                        item.total_bytes = Some(total_bytes);
                        self.total_eta_stabilizer.reset();
                    }
                }
            }
        }
    }
}

impl eframe::App for LanShareApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Intercept window close request when shares or transfers are active
        if ctx.input(|i| i.viewport().close_requested())
            && !self.close_confirmed
            && self.needs_close_confirmation()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.show_close_confirm_dialog = true;
        }

        let is_dark = self.effective_dark_mode(&ctx);
        if self.last_applied_dark != Some(is_dark) {
            configure_readable_style(&ctx, is_dark);
            self.last_applied_dark = Some(is_dark);
        }

        if self.active_progress.is_some()
            || self.active_queue_id.is_some()
            || self.active_server_downloads() > 0
            || self.client_loading
            || self.clipboard_flash.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.is_scanning {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Drain server logs (capped at 500 entries in memory, spooled to disk)
        while let Ok(evt) = self.server_log_rx.try_recv() {
            self.push_server_log(evt);
        }

        // Check if server auto-stopped
        if let Some(ref handle) = self.server_handle {
            if !handle.is_running.load(std::sync::atomic::Ordering::Relaxed) {
                let local_ips = self.local_ips.clone();
                let s_ip = handle.local_ip.clone();
                let s_port = handle.port;
                self.server_handle = None;
                self.discovered_peers.retain(|p| {
                    !((local_ips.contains(&p.ip) || p.ip == s_ip || p.ip == "127.0.0.1")
                        && p.port == s_port)
                });
            }
        }

        // Note: Automatic periodic refresh is intentionally disabled.
        // LAN scanning runs only when the user clicks "Scan LAN".

        // Drain manual LAN scan results
        self.poll_scan_results();

        // Drain transfer progress
        while let Ok(p) = self.progress_rx.try_recv() {
            if let Some(ref msg) = p.log_message {
                let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                self.push_client_log(format!("[{}] {}", ts, msg));
            }

            if let Some(active_id) = self.active_queue_id {
                if let Some(item) = self.download_queue.iter_mut().find(|i| i.id == active_id) {
                    if p.bytes_total > 0 {
                        item.total_bytes = Some(p.bytes_total);
                    } else if p.bytes_done > 0 {
                        item.total_bytes = Some(p.bytes_done);
                    }
                }
            }

            if p.is_finished {
                self.active_progress = Some(p);
                self.progress_finished_at = Some(Instant::now());
            } else {
                self.active_progress = Some(p);
                self.progress_finished_at = None;
            }
        }

        // Drain client action results
        self.poll_client_action_results();

        if self.active_queue_id.is_none() {
            self.start_next_queued_download();
        }

        if self.active_queue_id.is_none() {
            if let Some(t) = self.progress_finished_at {
                if t.elapsed() >= Duration::from_millis(3500) {
                    self.active_progress = None;
                    self.active_eta_stabilizer.reset();
                    self.progress_finished_at = None;
                }
            }
        }

        // Drag & Drop handling on Share Folders tab (accepts folders and individual files)
        if !ctx.input(|i| i.raw.dropped_files.is_empty()) {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if self.current_tab == AppTab::Host {
                self.clear_errors();
                let paths: Vec<PathBuf> = dropped
                    .into_iter()
                    .map(|f| f.path().to_path_buf())
                    .collect();
                self.add_host_paths(paths, validate_shared_path);
            }
        }

        self.render_about_modal(&ctx);
        self.render_log_window(&ctx);
        self.render_close_confirm_modal(&ctx);
        self.render_stop_server_confirm_modal(&ctx);

        // Unified Status Bar rendered across bottom of entire window (consistent across login and main views)
        self.render_status_bar(ui);

        if let Some((_, time)) = self.clipboard_flash {
            if time.elapsed() >= Duration::from_millis(2500) {
                self.clipboard_flash = None;
            }
        }

        if !self.secret_confirmed {
            let p = self.palette(&ctx);
            let panel_bg = p.panel_bg;

            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&ctx.global_style()).fill(panel_bg))
                .show(ui, |ui| {
                    self.render_initial_secret_dialog(ui);
                });
            return;
        }

        self.render_main_left_rail(ui);

        match self.current_tab {
            AppTab::Client => self.render_client_view(ui),
            AppTab::Host => self.render_host_central_panel(ui),
        }
    }
}

#[cfg(test)]
mod tests;
