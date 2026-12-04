use super::*;

fn run_test_ui(
    ctx: &egui::Context,
    input: egui::RawInput,
    ui_fn: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut out = ctx.run_ui(input, ui_fn);
    out.textures_delta.clear();
    out
}

fn collect_shape_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(text_shape) => {
            out.push(text_shape.galley.text().to_string());
        }
        egui::epaint::Shape::Vec(shapes) => {
            for child in shapes {
                collect_shape_texts(child, out);
            }
        }
        _ => {}
    }
}

fn collect_rendered_texts(output: &egui::FullOutput) -> Vec<String> {
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect_shape_texts(&clipped.shape, &mut texts);
    }
    texts
}

#[test]
fn test_app_icon_loads_correctly() {
    let icon = app_icon().expect("App icon should load from embedded assets");
    assert_eq!(icon.width, 256);
    assert_eq!(icon.height, 256);
    assert_eq!(icon.rgba.len(), 256 * 256 * 4);
}

#[test]
fn test_palette_light_and_dark_contrast() {
    let light = AppPalette::new(false);
    assert!(!light.is_dark);
    assert_ne!(light.panel_bg, light.text_primary);
    // Light mode has light background and dark text
    assert!(light.panel_bg.r() > 200 && light.panel_bg.g() > 200 && light.panel_bg.b() > 200);
    assert!(
        light.text_primary.r() < 50 && light.text_primary.g() < 50 && light.text_primary.b() < 50
    );
    // Light mode browse hover highlight must have clear contrast
    assert_ne!(light.browse_row_hover_bg, light.panel_bg);
    assert!(light.browse_row_hover_bg.b() > light.browse_row_hover_bg.r() + 30);

    let dark = AppPalette::new(true);
    assert!(dark.is_dark);
    assert_ne!(dark.panel_bg, dark.text_primary);
    // Dark mode has dark background and light text
    assert!(dark.panel_bg.r() < 40 && dark.panel_bg.g() < 40 && dark.panel_bg.b() < 40);
    assert!(
        dark.text_primary.r() > 200 && dark.text_primary.g() > 200 && dark.text_primary.b() > 200
    );

    // ThemePreference defaults to Auto
    assert_eq!(ThemePreference::default(), ThemePreference::Auto);
}

#[test]
fn test_close_confirmation_and_active_download_warnings() {
    use crate::server::SharedFolderRegistry;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    let tokio_rt = tokio::runtime::Runtime::new().unwrap();
    let (server_log_tx, _server_log_rx) = tokio::sync::mpsc::unbounded_channel();
    let (prog_tx, _prog_rx) = tokio::sync::mpsc::unbounded_channel();
    let (_client_action_tx, client_action_rx) = std::sync::mpsc::channel();
    let (_prog_std_tx, prog_std_rx) = std::sync::mpsc::channel();
    let (_server_log_std_tx, server_log_std_rx) = std::sync::mpsc::channel();

    let mut app = LanShareApp {
        tokio_rt,
        theme_preference: ThemePreference::Auto,
        last_applied_dark: None,
        secret_confirmed: true,
        test_mode: false,
        mock_session: false,
        current_tab: AppTab::Host,
        show_about: false,
        focus_about_window: false,
        about_window_pos: None,
        ring_secret: "secret123".to_string(),
        show_secret_plain: false,
        local_ips: vec!["192.168.1.100".to_string()],
        host_folders: vec![],
        host_share_sizes: SharedPathSizeResolver::new(),
        host_error: None,
        server_handle: None,
        server_logs: VecDeque::new(),
        server_log_rx: server_log_std_rx,
        server_log_tx,
        client_ip: String::new(),
        client_port: 4433,
        direct_ip_input: String::new(),
        selected_peer_name: String::new(),
        client_dest_folder: std::env::temp_dir(),
        client_error: None,
        discovered_peers: vec![],
        is_scanning: false,
        scan_rx: None,
        client_connected: false,
        client_connection_lost: false,
        connected_via_direct_ip: false,
        client_handshake: None,
        client_stream: None,
        client_current_path: String::new(),
        client_file_list: vec![],
        client_loading: false,
        client_loading_started_at: None,
        client_action_rx,
        client_action_tx: _client_action_tx,
        next_queue_id: 1,
        download_queue: VecDeque::new(),
        active_queue_id: None,
        active_progress: None,
        progress_finished_at: None,
        active_eta_stabilizer: EtaStabilizer::new(),
        total_eta_stabilizer: EtaStabilizer::new(),
        upload_total_eta_stabilizer: UploadEtaTracker::new(),
        progress_rx: prog_std_rx,
        progress_tx: prog_tx,
        transfer_cancel_tx: None,
        client_logs: VecDeque::new(),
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

    // 1. Initially, no active share or transfers: no close confirmation needed
    assert!(!app.needs_close_confirmation());
    assert_eq!(app.active_server_downloads(), 0);

    // 2. Mock an active ServerHandle
    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_downloads = Arc::new(AtomicUsize::new(0));
    let handle = ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.100".to_string(),
        all_ips: vec!["192.168.1.100".to_string()],
        port: 4433,
        password: "secret123".to_string(),
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(vec![])),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(SharedFolderRegistry::new(vec![]))),
        log_tx,
        active_downloads: active_downloads.clone(),
        active_folder_downloads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        active_uploads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    };

    app.server_handle = Some(handle);

    // Hosting is active: close confirmation is required
    assert!(app.needs_close_confirmation());
    assert_eq!(app.active_server_downloads(), 0);

    // 3. A peer begins downloading from server
    active_downloads.store(1, Ordering::SeqCst);
    assert_eq!(app.active_server_downloads(), 1);
    assert!(app.needs_close_confirmation());

    // Stop server confirmation triggers when active downloads > 0
    if app.active_server_downloads() > 0 {
        app.show_stop_server_confirm_dialog = true;
    } else {
        app.stop_hosting_server();
    }
    assert!(app.show_stop_server_confirm_dialog);
    assert!(app.server_handle.is_some());

    // Confirming stop shuts down server
    app.show_stop_server_confirm_dialog = false;
    app.stop_hosting_server();
    assert!(app.server_handle.is_none());
    assert_eq!(app.active_server_downloads(), 0);

    // Peer finishes download
    active_downloads.store(0, Ordering::SeqCst);
    assert_eq!(app.active_server_downloads(), 0);

    // 4. Client download only (no hosting)
    assert!(!app.is_hosting_active());
    assert!(!app.has_active_client_downloads());
    assert!(!app.needs_close_confirmation());

    app.active_progress = Some(crate::client::TransferProgress {
        file_name: "test.iso".to_string(),
        bytes_done: 100,
        bytes_total: 1000,
        speed_mbps: 2.5,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        selected_target: "test.iso".to_string(),
        log_message: None,
    });
    assert!(app.has_active_client_downloads());
    assert!(app.needs_close_confirmation());

    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        app.show_close_confirm_dialog = true;
        app.render_close_confirm_modal(ui.ctx());
    });
}

#[test]
fn test_remove_last_host_folder_stops_sharing() {
    use crate::server::SharedFolderRegistry;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target");
    let pid = std::process::id();
    let dir_a = base.join(format!("lanshare_test_remove_last_a_{}", pid));
    let dir_b = base.join(format!("lanshare_test_remove_last_b_{}", pid));
    let _ = std::fs::remove_dir_all(&dir_a);
    let _ = std::fs::remove_dir_all(&dir_b);
    let _ = std::fs::create_dir_all(&dir_a);
    let _ = std::fs::create_dir_all(&dir_b);

    let mut app = create_test_app();
    app.host_folders = vec![dir_a.clone(), dir_b.clone()];

    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_downloads = Arc::new(AtomicUsize::new(0));

    let active_folder_downloads =
        Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));

    app.server_handle = Some(crate::server::ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.100".to_string(),
        all_ips: vec!["192.168.1.100".to_string()],
        port: 22222,
        password: "secret123".to_string(),
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(app.host_folders.clone())),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(SharedFolderRegistry::new(
            app.host_folders.clone(),
        ))),
        log_tx,
        active_downloads: active_downloads.clone(),
        active_folder_downloads: active_folder_downloads.clone(),
        active_uploads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });

    // If dir_a has an active transfer while dir_b does not, removing dir_a prompts first
    active_folder_downloads.write().unwrap().insert(
        crate::security::clean_path(&dir_a.canonicalize().unwrap()),
        1,
    );
    app.remove_host_folder(0);
    assert_eq!(app.host_folders, vec![dir_a.clone(), dir_b.clone()]);
    assert!(app.show_stop_server_confirm_dialog);
    assert_eq!(app.pending_remove_host_folder_idx, Some(0));

    // Reset, then remove dir_b (idle) without prompting while dir_a keeps transferring
    app.show_stop_server_confirm_dialog = false;
    app.pending_remove_host_folder_idx = None;
    app.remove_host_folder(1);
    assert_eq!(app.host_folders, vec![dir_a.clone()]);
    assert!(!app.show_stop_server_confirm_dialog);
    assert!(app.server_handle.is_some());
    assert!(app.host_error.is_none());

    // Clear dir_a's folder map entry, set global active_downloads = 1 to test last-folder guard
    active_folder_downloads.write().unwrap().clear();
    active_downloads.store(1, Ordering::SeqCst);
    app.remove_host_folder(0);
    assert_eq!(app.host_folders, vec![dir_a.clone()]);
    assert!(app.show_stop_server_confirm_dialog);
    assert_eq!(app.pending_remove_host_folder_idx, Some(0));
    assert!(app.server_handle.is_some());

    // Reset modal & active download, then remove last folder cleanly
    app.show_stop_server_confirm_dialog = false;
    app.pending_remove_host_folder_idx = None;
    active_downloads.store(0, Ordering::SeqCst);

    app.remove_host_folder(0);
    assert!(app.host_folders.is_empty());
    assert!(app.server_handle.is_none());
    assert!(app.host_error.is_none());

    let _ = std::fs::remove_dir_all(&dir_a);
    let _ = std::fs::remove_dir_all(&dir_b);
}

fn create_test_app() -> LanShareApp {
    let tokio_rt = tokio::runtime::Runtime::new().unwrap();
    let (server_log_tx, _server_log_rx) = tokio::sync::mpsc::unbounded_channel();
    let (prog_tx, _prog_rx) = tokio::sync::mpsc::unbounded_channel();
    let (_client_action_tx, client_action_rx) = std::sync::mpsc::channel();
    let (_prog_std_tx, prog_std_rx) = std::sync::mpsc::channel();
    let (_server_log_std_tx, server_log_std_rx) = std::sync::mpsc::channel();

    LanShareApp {
        tokio_rt,
        theme_preference: ThemePreference::Auto,
        last_applied_dark: None,
        secret_confirmed: false,
        test_mode: false,
        mock_session: false,
        current_tab: AppTab::Host,
        show_about: false,
        focus_about_window: false,
        about_window_pos: None,
        ring_secret: String::new(),
        show_secret_plain: false,
        local_ips: vec!["192.168.1.100".to_string()],
        host_folders: vec![],
        host_share_sizes: SharedPathSizeResolver::new(),
        host_error: None,
        server_handle: None,
        server_logs: VecDeque::new(),
        server_log_rx: server_log_std_rx,
        server_log_tx,
        client_ip: String::new(),
        client_port: 4433,
        direct_ip_input: String::new(),
        selected_peer_name: String::new(),
        client_dest_folder: std::env::temp_dir(),
        client_error: None,
        discovered_peers: vec![],
        is_scanning: false,
        scan_rx: None,
        client_connected: false,
        client_connection_lost: false,
        connected_via_direct_ip: false,
        client_handshake: None,
        client_stream: None,
        client_current_path: String::new(),
        client_file_list: vec![],
        client_loading: false,
        client_loading_started_at: None,
        client_action_rx,
        client_action_tx: _client_action_tx,
        next_queue_id: 1,
        download_queue: VecDeque::new(),
        active_queue_id: None,
        active_progress: None,
        progress_finished_at: None,
        active_eta_stabilizer: EtaStabilizer::new(),
        total_eta_stabilizer: EtaStabilizer::new(),
        upload_total_eta_stabilizer: UploadEtaTracker::new(),
        progress_rx: prog_std_rx,
        progress_tx: prog_tx,
        transfer_cancel_tx: None,
        client_logs: VecDeque::new(),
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
    }
}

#[test]
fn test_status_bar_messages_login_flow() {
    let mut app = create_test_app();
    let p = AppPalette::new(true);

    // 1. Initially empty secret on login
    app.secret_confirmed = false;
    app.ring_secret = String::new();
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "Enter Share-Ring secret to begin");
    assert_eq!(color, p.text_subtle);

    // 2. Secret too short (< MIN_SECRET_LEN chars)
    app.ring_secret = "abc".to_string();
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(
        msg,
        "Secret must be at least 10 characters (3 / 10 required)"
    );
    assert_eq!(color, p.accent_amber);

    // 3. Secret valid (>= 10 chars) - status bar remains clean without distracting filler text
    app.ring_secret = "secret1234".to_string();
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "");
    assert_eq!(color, p.text_subtle);
}

#[test]
fn test_status_bar_messages_main_flow_and_copy_flash() {
    let mut app = create_test_app();
    app.secret_confirmed = true;
    let p = AppPalette::new(true);

    // 1. Default state on main page is quiet (empty)
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "");
    assert_eq!(color, p.text_subtle);

    // 2. Secret copy indicator flash
    app.set_status_flash("Copied LAN Secret!");
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "✓ Copied LAN Secret to clipboard");
    assert_eq!(color, p.accent_green);

    // 3. Logs copy indicator flash
    app.set_status_flash("Copied Logs!");
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "✓ Copied Logs to clipboard");
    assert_eq!(color, p.accent_green);

    // 4. Queue duplicate warning flash
    app.set_status_flash("'test.iso' is already in the download queue.");
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "ℹ 'test.iso' is already in the download queue.");
    assert_eq!(color, p.accent_amber);

    // 5. Expired flash reverts to underlying status (clean / empty)
    app.clipboard_flash = Some((
        "Copied LAN Secret!".to_string(),
        Instant::now() - Duration::from_millis(3000),
    ));
    let (msg, _) = app.current_status_message(&p);
    assert_eq!(msg, "");

    // 6. Scanning status
    app.clipboard_flash = None;
    app.is_scanning = true;
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "Scanning local network for computers...");
    assert_eq!(color, p.accent_blue);
    app.is_scanning = false;

    // 7. Error status
    app.client_error = Some("Failed to reach peer".to_string());
    let (msg, color) = app.current_status_message(&p);
    assert_eq!(msg, "Error: Failed to reach peer");
    assert_eq!(color, p.accent_red);
    app.client_error = None;

    // 8. Active progress status
    app.active_progress = Some(TransferProgress {
        selected_target: "downloads".to_string(),
        file_name: "archive.zip".to_string(),
        current_file: 1,
        total_files: 1,
        bytes_done: 50_000_000,
        bytes_total: 100_000_000,
        speed_mbps: 25.0,
        is_finished: false,
        log_message: None,
    });
    let (msg, color) = app.current_status_message(&p);
    assert!(msg.starts_with("↓ Downloading archive.zip: 50%"));
    assert_eq!(color, p.accent_blue);

    // 9. Network waiting/interrupted status during active transfer shows in amber on status bar
    app.active_progress.as_mut().unwrap().file_name =
        "Network interrupted — waiting to reconnect (attempt 2, next retry in 2s)".to_string();
    let (msg, color) = app.current_status_message(&p);
    assert!(msg.contains("downloads (50%)"));
    assert!(msg.contains("Network interrupted"));
    assert_eq!(color, p.accent_amber);
}

#[test]
fn test_errors_clear_on_subsequent_user_actions() {
    let mut app = create_test_app();
    app.secret_confirmed = true;

    // 1. Navigating between tabs clears both host and client errors
    app.host_error = Some("Security Error: Cannot share home dir".to_string());
    app.client_error = Some("Failed to connect to 10.0.0.5".to_string());
    app.switch_tab(AppTab::Client);
    assert!(app.host_error.is_none());
    assert!(app.client_error.is_none());

    app.client_error = Some("Direct IP timed out".to_string());
    app.switch_tab(AppTab::Host);
    assert!(app.client_error.is_none());

    // 2. Stopping sharing clears stale host error
    app.host_error = Some("Some host validation error".to_string());
    app.stop_hosting_server();
    assert!(app.host_error.is_none());

    // 3. Scanning LAN clears stale direct IP / client errors
    app.client_error = Some("Connection refused".to_string());
    app.ring_secret = "secret1234".to_string();
    app.trigger_ring_scan();
    assert!(app.client_error.is_none());

    // 4. Starting a new connection clears stale errors
    app.client_error = Some("Previous direct IP failure".to_string());
    app.client_ip = "192.168.1.99".to_string();
    app.trigger_connect();
    assert!(app.client_error.is_none());

    // 5. Folder navigation / refresh clears stale errors
    app.client_error = Some("Listing failed".to_string());
    app.navigate_up();
    assert!(app.client_error.is_none());
}

#[test]
fn test_mini_vector_icons_render() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let folder_resp =
                LanShareApp::draw_mini_folder_icon(ui, Color32::from_rgb(37, 99, 235));
            assert_eq!(folder_resp.rect.width(), 15.0);
            assert_eq!(folder_resp.rect.height(), 12.0);

            LanShareApp::draw_mini_lock_icon(ui, Color32::GRAY);

            let dummy_rect =
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(24.0, 24.0));
            LanShareApp::draw_mini_eye_icon_in_rect(ui, dummy_rect, Color32::GRAY, true);
            LanShareApp::draw_mini_eye_icon_in_rect(ui, dummy_rect, Color32::GRAY, false);
            LanShareApp::draw_mini_copy_icon_in_rect(ui, dummy_rect, Color32::GRAY);
            LanShareApp::draw_mini_pencil_icon_in_rect(ui, dummy_rect, Color32::GRAY);
            LanShareApp::draw_mini_open_window_icon_in_rect(ui, dummy_rect, Color32::GRAY);
            LanShareApp::draw_mini_up_arrow_icon_in_rect(ui, dummy_rect, Color32::GRAY);
            LanShareApp::draw_mini_refresh_icon_in_rect(ui, dummy_rect, Color32::GRAY);

            let btn_resp = LanShareApp::draw_icon_button(ui, "Test tooltip", |ui, rect, color| {
                LanShareApp::draw_mini_copy_icon_in_rect(ui, rect, color);
            });
            assert_eq!(btn_resp.rect.width(), 28.0);
            assert_eq!(btn_resp.rect.height(), 26.0);
        });
    });
}

#[test]
fn test_ring_secret_frame_bounds_in_left_rail() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        // Secret is hidden by default when logged in
        assert!(!app.show_secret_plain);
        app.render_main_left_rail(ui);

        // Default generated secret (19 chars) must fit on a single line in the widened rail
        let default_gen = generate_random_password();
        let gen_display = format_secret_display(&default_gen, true, 20);
        assert!(
            !gen_display.contains('\n'),
            "Default generated secret must fit on a single line"
        );

        // Test with a long secret to verify multi-line wrapping
        app.ring_secret = "super-long-custom-shared-secret-key-1234".to_string();
        app.show_secret_plain = true;
        let display = format_secret_display(&app.ring_secret, app.show_secret_plain, 20);
        assert!(
            display.contains('\n'),
            "Long secret must wrap into multi-line display"
        );
        app.render_main_left_rail(ui);
    });
}

#[test]
fn test_gui_download_queue_panel_estimates() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        app.active_progress = Some(TransferProgress {
            selected_target: "Downloads".to_string(),
            file_name: "test.iso".to_string(),
            bytes_done: 50 * 1024 * 1024,
            bytes_total: 100 * 1024 * 1024,
            speed_mbps: 5.0,
            is_finished: false,
            current_file: 1,
            total_files: 1,
            log_message: None,
        });
        app.download_queue.push_back(QueuedDownloadItem {
            id: 1,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: 22222,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: "test.iso".to_string(),
                is_dir: false,
                size: 100 * 1024 * 1024,
                modified_timestamp: 0,
            },
            remote_subpath: "test.iso".to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status: QueueItemStatus::Downloading,
            started_at: Some(Instant::now()),
            elapsed_duration: None,
            completed_at: None,
            total_bytes: Some(100 * 1024 * 1024),
        });
        app.download_queue.push_back(QueuedDownloadItem {
            id: 2,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: 22222,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: "bundle.tar".to_string(),
                is_dir: false,
                size: 300 * 1024 * 1024,
                modified_timestamp: 0,
            },
            remote_subpath: "bundle.tar".to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status: QueueItemStatus::Pending,
            started_at: None,
            elapsed_duration: None,
            completed_at: None,
            total_bytes: Some(300 * 1024 * 1024),
        });
        app.download_queue.push_back(QueuedDownloadItem {
            id: 3,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: 22222,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: "finished.zip".to_string(),
                is_dir: false,
                size: 50 * 1024 * 1024,
                modified_timestamp: 0,
            },
            remote_subpath: "finished.zip".to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status: QueueItemStatus::Completed,
            started_at: None,
            elapsed_duration: Some(Duration::from_secs(12)),
            completed_at: Some(Local::now()),
            total_bytes: Some(50 * 1024 * 1024),
        });
        // Item 4: Completed folder with entry.size == 0, resolved via total_bytes
        app.download_queue.push_back(QueuedDownloadItem {
            id: 4,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: 22222,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: "AssetsFolder".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: 0,
            },
            remote_subpath: "AssetsFolder".to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status: QueueItemStatus::Completed,
            started_at: None,
            elapsed_duration: Some(Duration::from_secs(4)),
            completed_at: Some(Local::now()),
            total_bytes: Some(85 * 1024 * 1024),
        });

        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 200.0);
        });
        assert!(app.active_eta_stabilizer.current().is_some());
        assert_eq!(app.active_eta_stabilizer.current(), Some(10));
    });
}

#[test]
fn test_gui_download_queue_hides_duplicate_active_row() {
    let make_item = |id: u64, name: &str, status: QueueItemStatus| QueuedDownloadItem {
        id,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "secret".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: name.to_string(),
            is_dir: false,
            size: 100 * 1024 * 1024,
            modified_timestamp: 0,
        },
        remote_subpath: name.to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status,
        started_at: None,
        elapsed_duration: Some(Duration::from_secs(5)),
        completed_at: None,
        total_bytes: Some(100 * 1024 * 1024),
    };

    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.active_queue_id = Some(1);
    app.active_progress = Some(TransferProgress {
        selected_target: "movie.mkv".to_string(),
        file_name: "movie.mkv".to_string(),
        bytes_done: 50 * 1024 * 1024,
        bytes_total: 100 * 1024 * 1024,
        speed_mbps: 10.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    app.download_queue
        .push_back(make_item(1, "movie.mkv", QueueItemStatus::Downloading));
    app.download_queue
        .push_back(make_item(2, "next.zip", QueueItemStatus::Pending));

    let ctx = egui::Context::default();
    let active_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 220.0);
        });
    });
    let active_texts = collect_rendered_texts(&active_out);
    assert_eq!(
        active_texts
            .iter()
            .filter(|t| *t == "movie.mkv (Host-A)")
            .count(),
        1,
        "Active download must show target + server name once in progress section: {:?}",
        active_texts
    );
    assert!(
        !active_texts.iter().any(|t| t == "Active"),
        "Queue list must not render duplicate 'Active' badge while progress bar is shown: {:?}",
        active_texts
    );
    assert!(active_texts.iter().any(|t| t == "Queued"));
    assert!(active_texts.iter().any(|t| t == "next.zip (Host-A)"));

    // Network interruption messages must not render on the active target line (shown in status bar instead).
    app.active_progress.as_mut().unwrap().file_name =
        "Network interrupted — waiting to reconnect (attempt 1, next retry in 1s)".to_string();
    let waiting_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 220.0);
        });
    });
    let waiting_texts = collect_rendered_texts(&waiting_out);
    assert!(
        !waiting_texts
            .iter()
            .any(|t| t.contains("Network interrupted")),
        "Network error text must not overlap active download row: {:?}",
        waiting_texts
    );

    // Once the active download completes, it moves to Done in the queue list.
    app.active_queue_id = None;
    app.active_progress = None;
    app.download_queue[0].status = QueueItemStatus::Completed;
    let done_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 220.0);
        });
    });
    let done_texts = collect_rendered_texts(&done_out);
    assert!(done_texts.iter().any(|t| t == "Done"));
    assert!(done_texts.iter().any(|t| t == "movie.mkv (Host-A)"));
}

fn count_vertical_scrollbar_tracks(output: &egui::FullOutput) -> usize {
    fn count_in_shape(shape: &egui::epaint::Shape) -> usize {
        match shape {
            egui::epaint::Shape::Rect(rect_shape) => {
                let size = rect_shape.rect.size();
                if (size.x - 10.0).abs() < 1.5 && size.y > 40.0 {
                    1
                } else {
                    0
                }
            }
            egui::epaint::Shape::Vec(shapes) => shapes.iter().map(count_in_shape).sum(),
            _ => 0,
        }
    }

    output.shapes.iter().map(|c| count_in_shape(&c.shape)).sum()
}

#[test]
fn test_cancel_all_keeps_done_and_downloads_panel_visible() {
    let make_item = |id: u64, name: &str, status: QueueItemStatus| QueuedDownloadItem {
        id,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "secret".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: name.to_string(),
            is_dir: false,
            size: 1024,
            modified_timestamp: 0,
        },
        remote_subpath: name.to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status,
        started_at: None,
        elapsed_duration: Some(Duration::from_secs(2)),
        completed_at: None,
        total_bytes: Some(1024),
    };

    // Case 1: Active + Queued + Done -> Cancel All removes Active & Queued, keeps Done.
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.active_queue_id = Some(2);
    app.active_progress = Some(TransferProgress {
        selected_target: "active.bin".to_string(),
        file_name: "active.bin".to_string(),
        bytes_done: 512,
        bytes_total: 1024,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    app.download_queue
        .push_back(make_item(1, "done.zip", QueueItemStatus::Completed));
    app.download_queue
        .push_back(make_item(2, "active.bin", QueueItemStatus::Downloading));
    app.download_queue
        .push_back(make_item(3, "queued.tar", QueueItemStatus::Pending));

    app.cancel_all_downloads();
    assert!(app.active_progress.is_none());
    assert!(app.active_queue_id.is_none());
    assert_eq!(app.download_queue.len(), 1);
    assert_eq!(app.download_queue[0].entry.name, "done.zip");
    assert_eq!(app.download_queue[0].status, QueueItemStatus::Completed);

    let ctx = egui::Context::default();
    let out_with_done = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let texts_with_done = collect_rendered_texts(&out_with_done);
    assert!(
        texts_with_done
            .iter()
            .any(|t| t == "Downloads — Active: 0 | Queued: 0 | Done: 1"),
        "{:?}",
        texts_with_done
    );
    assert!(texts_with_done.iter().any(|t| t == "done.zip (Host-A)"));

    // Case 2: Only Active + Queued (0 Done) -> Cancel All empties queue but keeps Downloads section visible.
    let mut app_empty = create_test_app();
    app_empty.secret_confirmed = true;
    app_empty.active_queue_id = Some(10);
    app_empty.active_progress = Some(TransferProgress {
        selected_target: "only_active.bin".to_string(),
        file_name: "only_active.bin".to_string(),
        bytes_done: 128,
        bytes_total: 1024,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    app_empty.download_queue.push_back(make_item(
        10,
        "only_active.bin",
        QueueItemStatus::Downloading,
    ));
    app_empty
        .download_queue
        .push_back(make_item(11, "only_queued.bin", QueueItemStatus::Pending));

    app_empty.cancel_all_downloads();
    assert!(app_empty.download_queue.is_empty());

    let out_empty_panel = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app_empty.render_client_browser_panel(ui);
        });
    });
    let texts_empty_panel = collect_rendered_texts(&out_empty_panel);
    assert!(
        texts_empty_panel
            .iter()
            .any(|t| t == "Downloads — Active: 0 | Queued: 0 | Done: 0"),
        "Downloads panel must stay visible after Cancel All even with 0 items: {:?}",
        texts_empty_panel
    );
}

#[test]
fn test_scrollbars_hidden_when_empty_and_visible_when_populated() {
    // Browse panel: no host selected -> no scrollbar; host selected -> visible scrollbar.
    let mut app_no_host = create_test_app();
    app_no_host.secret_confirmed = true;
    let ctx_browse_empty = egui::Context::default();
    let _ = run_test_ui(&ctx_browse_empty, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app_no_host.render_client_browser_panel(ui);
        });
    });
    let browse_empty_out = run_test_ui(&ctx_browse_empty, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app_no_host.render_client_browser_panel(ui);
        });
    });
    assert_eq!(
        count_vertical_scrollbar_tracks(&browse_empty_out),
        0,
        "Browse scrollbar must be hidden until a host is selected"
    );

    let mut app_with_host = create_test_app();
    app_with_host.secret_confirmed = true;
    app_with_host.client_connected = true;
    app_with_host.client_file_list = vec![FileEntry {
        name: "sample.txt".to_string(),
        is_dir: false,
        size: 100,
        modified_timestamp: 1700000000,
    }];
    let ctx_browse_host = egui::Context::default();
    let _ = run_test_ui(&ctx_browse_host, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app_with_host.render_client_browser_panel(ui);
        });
    });
    let browse_host_out = run_test_ui(&ctx_browse_host, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app_with_host.render_client_browser_panel(ui);
        });
    });
    assert!(
        count_vertical_scrollbar_tracks(&browse_host_out) >= 1,
        "Browse scrollbar must be visible once a host is selected"
    );

    // Activity Log window: no log lines -> no scrollbar; with log lines -> visible scrollbar.
    let mut app_empty_logs = create_test_app();
    app_empty_logs.show_log_window = true;
    let ctx_logs_empty = egui::Context::default();
    let _ = run_test_ui(&ctx_logs_empty, Default::default(), |ui| {
        app_empty_logs.render_log_window(ui.ctx());
    });
    let log_empty_out = run_test_ui(&ctx_logs_empty, Default::default(), |ui| {
        app_empty_logs.render_log_window(ui.ctx());
    });
    assert_eq!(
        count_vertical_scrollbar_tracks(&log_empty_out),
        0,
        "Log window scrollbar must be hidden when there are no log lines"
    );

    let mut app_with_logs = create_test_app();
    app_with_logs.show_log_window = true;
    app_with_logs
        .client_logs
        .push_back("Sample client log entry".to_string());
    let ctx_logs_pop = egui::Context::default();
    let _ = run_test_ui(&ctx_logs_pop, Default::default(), |ui| {
        app_with_logs.render_log_window(ui.ctx());
    });
    let log_populated_out = run_test_ui(&ctx_logs_pop, Default::default(), |ui| {
        app_with_logs.render_log_window(ui.ctx());
    });
    assert!(
        count_vertical_scrollbar_tracks(&log_populated_out) >= 1,
        "Log window scrollbar must be visible when log lines exist"
    );
}

#[test]
fn test_gui_eta_stabilizer_active_download() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        app.active_queue_id = Some(10);
        app.active_progress = Some(TransferProgress {
            selected_target: "LargeFile.zip".to_string(),
            file_name: "LargeFile.zip".to_string(),
            bytes_done: 0,
            bytes_total: 300 * 1024 * 1024,
            speed_mbps: 1.0, // 300s remaining = 5m (> 2m)
            is_finished: false,
            current_file: 1,
            total_files: 1,
            log_message: None,
        });

        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 200.0);
        });

        // Initial render caches 300s (5m)
        assert_eq!(app.active_eta_stabilizer.current(), Some(300));

        // Instantaneous speed fluctuation on next frame (speed drops to 0.5 MB/s -> 600s)
        // Stabilizer should ignore fluctuation within the 4s slow-polling window:
        if let Some(ref mut p) = app.active_progress {
            p.speed_mbps = 0.5;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 200.0);
        });
        assert_eq!(
            app.active_eta_stabilizer.current(),
            Some(300),
            "ETA should hold cached value and not jump"
        );

        // When ETA drops under 1 minute (e.g. 50 MB at 1 MB/s = 50s):
        if let Some(ref mut p) = app.active_progress {
            p.bytes_done = 250 * 1024 * 1024;
            p.speed_mbps = 1.0;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 200.0);
        });
        assert_eq!(
            app.active_eta_stabilizer.current(),
            Some(50),
            "ETA should immediately transition to under 1m countdown"
        );
    });
}

#[test]
fn test_render_client_view_and_direct_ip_tip() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        app.client_connected = true;
        app.client_ip = "192.168.1.50".to_string();
        app.discovered_peers = vec![
            DiscoveredPeer {
                host_name: "Office-PC".to_string(),
                ip: "192.168.1.50".to_string(),
                port: DEFAULT_TCP_PORT,
                last_seen: Instant::now(),
            },
            DiscoveredPeer {
                host_name: "Alice-Laptop".to_string(),
                ip: "mock://alice".to_string(),
                port: DEFAULT_TCP_PORT,
                last_seen: Instant::now(),
            },
        ];
        app.render_client_view(ui);
    });
}

#[test]
fn test_render_client_browser_with_folders_and_hover_underline() {
    let ctx = egui::Context::default();
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_file_list = vec![
        FileEntry {
            name: "Documents".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 1600000000,
        },
        FileEntry {
            name: "photo.jpg".to_string(),
            is_dir: false,
            size: 1024 * 1024,
            modified_timestamp: 1600000000,
        },
    ];
    // Hover over Name, Size, and Modified cells and verify cursor remains Default (arrow), never Text (I-beam)
    let size_x = app.browse_col_name_w + 50.0;
    let date_x = app.browse_col_name_w + BROWSE_COL_SIZE_W + 70.0;
    for x in [50.0_f32, size_x, date_x] {
        for y in [115.0_f32, 130.0, 145.0, 160.0] {
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(egui::pos2(x, y))],
                ..Default::default()
            };
            let out = run_test_ui(&ctx, input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    app.render_client_browser_panel(ui);
                });
            });
            assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Default);
        }
    }
}

#[test]
fn test_download_header_row_baseline_and_icon_alignment() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let prompt_galley = egui::WidgetText::from(
                RichText::new("Save downloads to:").size(13.5),
            )
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            let path_galley = egui::WidgetText::from(
                RichText::new(r"C:\Users\Demo\Downloads")
                    .size(13.5)
                    .strong(),
            )
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );

            let row_rect = egui::Rect::from_min_size(
                egui::pos2(20.0, 40.0),
                egui::vec2(500.0, 24.0),
            );
            let btn_size = egui::vec2(28.0, 26.0);
            let (prompt_pos, path_pos, pencil_rect) = LanShareApp::compute_download_header_layout(
                row_rect,
                &prompt_galley,
                &path_galley,
                8.0,
                btn_size,
            );

            let prompt_baseline = prompt_pos.y + LanShareApp::galley_baseline_y(&prompt_galley);
            let path_baseline = path_pos.y + LanShareApp::galley_baseline_y(&path_galley);
            assert!(
                (prompt_baseline - path_baseline).abs() < 0.01,
                "Expected shared baseline: prompt={prompt_baseline}, path={path_baseline}"
            );

            let prompt_ink_center =
                prompt_pos.y + LanShareApp::galley_ink_center_y(&prompt_galley);
            assert!(
                (prompt_ink_center - pencil_rect.center().y).abs() < 0.01,
                "Expected prompt visual center ({prompt_ink_center}) to match pencil button center ({})",
                pencil_rect.center().y
            );
            assert_eq!(pencil_rect.size(), btn_size);
            assert_eq!(path_pos.x, row_rect.left() + prompt_galley.size().x + 8.0);
            assert_eq!(pencil_rect.left(), path_pos.x + path_galley.size().x + 8.0);
        });
    });
}

#[test]
fn test_cancel_download_removes_from_queue_and_autostart_sharing() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.ring_secret = "secret1234".to_string();

    // 1. Queue a download and start it
    app.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "secret".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: "test.iso".to_string(),
            is_dir: false,
            size: 100 * 1024 * 1024,
            modified_timestamp: 0,
        },
        remote_subpath: "test.iso".to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status: QueueItemStatus::Downloading,
        started_at: Some(Instant::now()),
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(100 * 1024 * 1024),
    });
    app.active_queue_id = Some(1);

    // Cancel the active transfer: should immediately be removed from queue
    app.cancel_active_transfer();
    assert!(app.download_queue.is_empty());
    assert!(app.active_queue_id.is_none());

    // 2. Autostart sharing when first folder is added
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            // When host_folders is empty, render_host_tab should not display Start Sharing button
            app.render_host_tab(ui);
        });
    });

    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target");
    let temp_share = base.join(format!("lanshare_autostart_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&temp_share);
    app.host_folders.push(temp_share.clone());
    assert!(app.server_handle.is_none());
    app.start_hosting_server();
    assert!(app.server_handle.is_some());
    app.stop_hosting_server();
    assert!(app.server_handle.is_none());
    assert!(!app.host_folders.is_empty());

    // When stopped but folders exist (explicitly stopped), render_host_tab shows Start Sharing button
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });

    let _ = std::fs::remove_dir_all(&temp_share);
}

#[test]
fn test_ring_secret_change_disabled_when_hosting_or_downloading() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc;

    let mut app = create_test_app();
    app.secret_confirmed = true;

    // 1. Initially idle: changing secret is allowed
    assert!(app.can_change_secret());

    // 2. Active client download via active_progress: changing secret disabled
    app.active_progress = Some(TransferProgress {
        selected_target: "Downloads".to_string(),
        file_name: "test.iso".to_string(),
        bytes_done: 1024,
        bytes_total: 2048,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    assert!(app.has_active_client_downloads());
    assert!(!app.can_change_secret());

    // 3. Finished progress: allowed again
    app.active_progress.as_mut().unwrap().is_finished = true;
    assert!(!app.has_active_client_downloads());
    assert!(app.can_change_secret());

    // 4. Active download via active_queue_id: disabled
    app.active_queue_id = Some(42);
    assert!(app.has_active_client_downloads());
    assert!(!app.can_change_secret());
    app.active_queue_id = None;
    assert!(app.can_change_secret());

    // 5. Active download via pending/downloading queue item: disabled
    app.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Peer".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.5".to_string(),
            port: 22222,
            password: "pass".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: "file.bin".to_string(),
            is_dir: false,
            size: 100,
            modified_timestamp: 0,
        },
        remote_subpath: "file.bin".to_string(),
        local_dest_dir: std::path::PathBuf::from("/tmp"),
        status: QueueItemStatus::Pending,
        started_at: None,
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(100),
    });
    assert!(app.has_active_client_downloads());
    assert!(!app.can_change_secret());

    app.download_queue.clear();
    assert!(app.can_change_secret());

    // 6. Hosting active: disabled
    let (stop_tx, _) = tokio::sync::oneshot::channel();
    let (log_tx, _) = tokio::sync::mpsc::unbounded_channel();
    app.server_handle = Some(ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.10".to_string(),
        all_ips: vec!["192.168.1.10".to_string()],
        port: 22222,
        password: "secret".to_string(),
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(vec![])),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(
            crate::server::SharedFolderRegistry::new(vec![]),
        )),
        log_tx,
        active_downloads: Arc::new(AtomicUsize::new(0)),
        active_folder_downloads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        active_uploads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });
    assert!(app.is_hosting_active());
    assert!(!app.can_change_secret());
}

#[test]
fn test_shared_folders_link_and_hover_highlight() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        app.host_folders.push(PathBuf::from("/tmp/test_share_a"));
        app.host_folders.push(PathBuf::from("/tmp/test_share_b"));

        // Set remove hover on first folder
        app.hovered_host_remove_idx = Some(0);

        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });
}

#[test]
fn test_browse_table_download_hover_highlight() {
    let ctx = egui::Context::default();
    configure_readable_style(&ctx, true);
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_file_list = vec![
        FileEntry {
            name: "Massive_Assets_25k_Files".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 1700000000,
        },
        FileEntry {
            name: "document.pdf".to_string(),
            is_dir: false,
            size: 1024 * 1024,
            modified_timestamp: 1700000000,
        },
    ];

    // Frame 1: let Grid measure layout and locate row 0's Download button
    let raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 800.0),
        )),
        ..Default::default()
    };
    let warmup = run_test_ui(&ctx, raw_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let mut dl_centers = Vec::new();
    fn collect_dl_centers(shape: &egui::epaint::Shape, out: &mut Vec<egui::Pos2>) {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == "Download" => {
                out.push(egui::Rect::from_min_size(t.pos, t.galley.size()).center());
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_dl_centers(s, out);
                }
            }
            _ => {}
        }
    }
    for c in &warmup.shapes {
        collect_dl_centers(&c.shape, &mut dl_centers);
    }
    assert!(!dl_centers.is_empty(), "Expected Download button in warmup");

    // Frame 2 & 3: hover pointer over row 0's Download button -> hover index updates and paints
    let hover_input = egui::RawInput {
        screen_rect: raw_input.screen_rect,
        events: vec![egui::Event::PointerMoved(dl_centers[0])],
        ..Default::default()
    };
    let _ = run_test_ui(&ctx, hover_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let output = run_test_ui(&ctx, hover_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    assert_eq!(app.hovered_browse_download_idx, Some(0));

    let expected_color = app.palette(&ctx).browse_row_hover_bg;
    let expected_max_w = app.browse_col_name_w
        + BROWSE_COL_SIZE_W
        + BROWSE_COL_DATE_W
        + BROWSE_COL_ACTION_W
        + (3.0 * 16.0)
        - 6.0;
    let mut hover_rects = Vec::new();
    let mut dl_btn_rects = Vec::new();
    let mut dl_btn_bg_rects = Vec::new();
    let hover_center = dl_centers[0];
    fn collect_rects(
        shape: &egui::epaint::Shape,
        color: Color32,
        hover_center: egui::Pos2,
        out: &mut Vec<egui::Rect>,
        dl: &mut Vec<egui::Rect>,
        dl_bg: &mut Vec<egui::Rect>,
    ) {
        match shape {
            egui::epaint::Shape::Rect(r) if r.fill == color => out.push(r.rect),
            egui::epaint::Shape::Rect(r)
                if r.rect.width() >= 70.0
                    && r.rect.width() <= 90.0
                    && r.rect.height() >= 20.0
                    && r.rect.height() <= 40.0
                    && r.rect.contains(hover_center) =>
            {
                dl_bg.push(r.rect);
            }
            egui::epaint::Shape::Text(t) if t.galley.text() == "Download" => {
                dl.push(egui::Rect::from_min_size(t.pos, t.galley.size()));
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_rects(s, color, hover_center, out, dl, dl_bg);
                }
            }
            _ => {}
        }
    }
    for c in &output.shapes {
        collect_rects(
            &c.shape,
            expected_color,
            hover_center,
            &mut hover_rects,
            &mut dl_btn_rects,
            &mut dl_btn_bg_rects,
        );
    }
    assert_eq!(hover_rects.len(), 1);
    assert!(
        !dl_btn_bg_rects.is_empty(),
        "Expected background rect for hovered Download button"
    );
    assert!(
        (hover_rects[0].min.y - dl_btn_bg_rects[0].min.y).abs() < 0.5
            && (hover_rects[0].max.y - dl_btn_bg_rects[0].max.y).abs() < 0.5,
        "Highlight row y-range ({:?}) must match button height & alignment ({:?})",
        hover_rects[0].y_range(),
        dl_btn_bg_rects[0].y_range()
    );
    assert!(
        (hover_rects[0].width() - expected_max_w).abs() < 1.0,
        "Browse hover highlight width ({}) must stop at table content ({}) rather than spanning wide panel",
        hover_rects[0].width(),
        expected_max_w
    );
    assert!(
        hover_rects[0].right() <= dl_btn_rects[0].right() + 12.0,
        "Highlight right ({}) must not extend past Download button ({})",
        hover_rects[0].right(),
        dl_btn_rects[0].right() + 12.0
    );
}

#[test]
fn test_browse_table_resizable_columns() {
    let ctx = egui::Context::default();
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_file_list = vec![
        FileEntry {
            name: "sample_extremely_long_filename_that_exceeds_normal_column_width_to_test_truncation.txt".to_string(),
            is_dir: false,
            size: 4096,
            modified_timestamp: 1700000000,
        },
        FileEntry {
            name: "Long_Folder_Name_That_Should_Truncate".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 1700000000,
        },
    ];

    assert_eq!(app.browse_col_name_w, 260.0);
    assert_eq!(BROWSE_COL_SIZE_W, 85.0);
    assert_eq!(BROWSE_COL_DATE_W, 135.0);

    let dl_conn = ConnectionContext {
        ip: "192.168.1.20".to_string(),
        port: 4433,
        password: "test-secret-ring".to_string(),
        peer_name: Some("Host-A".to_string()),
    };
    app.active_queue_id = Some(1);
    app.active_progress = Some(TransferProgress {
        selected_target: "movie.mkv".to_string(),
        file_name: "movie.mkv".to_string(),
        bytes_done: 500_000_000,
        bytes_total: 1_000_000_000,
        speed_mbps: 100.0,
        current_file: 1,
        total_files: 1,
        log_message: None,
        is_finished: false,
    });
    app.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Host-A".to_string(),
        conn_ctx: dl_conn,
        is_mock: true,
        entry: FileEntry {
            name: "movie.mkv".to_string(),
            is_dir: false,
            size: 1_000_000_000,
            modified_timestamp: 0,
        },
        remote_subpath: "movie.mkv".to_string(),
        local_dest_dir: std::env::temp_dir(),
        status: QueueItemStatus::Downloading,
        started_at: Some(Instant::now() - Duration::from_secs(5)),
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(1_000_000_000),
    });

    let collect_speed_x = |out: &egui::FullOutput| -> f32 {
        fn walk(shape: &egui::epaint::Shape) -> Option<f32> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text().contains("MB/s") => Some(t.pos.x),
                egui::epaint::Shape::Vec(v) => v.iter().find_map(walk),
                _ => None,
            }
        }
        out.shapes
            .iter()
            .find_map(|c| walk(&c.shape))
            .expect("Missing Active Downloads speed text")
    };

    let raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..Default::default()
    };

    // Render with narrow Name column
    app.browse_col_name_w = 120.0;
    let out_narrow = run_test_ui(&ctx, raw_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    assert_eq!(app.browse_col_name_w, 120.0);

    // Render with very wide Name column exceeding panel width -> Active Downloads must NOT move
    app.browse_col_name_w = 1100.0;
    let out_wide = run_test_ui(&ctx, raw_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    assert_eq!(app.browse_col_name_w, 1100.0);

    let speed_x_narrow = collect_speed_x(&out_narrow);
    let speed_x_wide = collect_speed_x(&out_wide);
    assert!(
        (speed_x_narrow - speed_x_wide).abs() < 0.5,
        "Resizing Browse Name column must not shift Active Downloads columns ({} vs {})",
        speed_x_narrow,
        speed_x_wide
    );
}

#[test]
fn test_visible_scroll_style_properties() {
    let style = LanShareApp::visible_scroll_style();
    assert!(
        !style.floating,
        "Scrollbar must be solid/non-floating to avoid overlapping and auto-hiding"
    );
    assert_eq!(style.bar_width, 10.0);
    assert!(
        style.foreground_color,
        "Must use foreground contrast color for thumb visibility"
    );
    assert_eq!(
        style.dormant_handle_opacity, 1.0,
        "Handle must remain 100% visible even when dormant"
    );
    assert_eq!(
        style.dormant_background_opacity, 1.0,
        "Track must remain 100% visible even when dormant"
    );

    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.secret_confirmed = true;
        app.client_connected = true;
        app.client_file_list = vec![FileEntry {
            name: "file.txt".to_string(),
            is_dir: false,
            size: 1024,
            modified_timestamp: 1700000000,
        }];
        app.host_folders.push(PathBuf::from("/tmp/share"));
        app.show_log_window = true;
        app.client_logs.push_back("Log line 1".to_string());
        app.download_queue.push_back(QueuedDownloadItem {
            id: 1,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: 22222,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: "queued.zip".to_string(),
                is_dir: false,
                size: 2048,
                modified_timestamp: 0,
            },
            remote_subpath: "queued.zip".to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status: QueueItemStatus::Pending,
            started_at: None,
            elapsed_duration: None,
            completed_at: None,
            total_bytes: None,
        });

        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
            app.render_download_queue_panel(ui, 160.0);
            app.render_host_tab(ui);
        });
        app.render_log_window(ui.ctx());
    });
}

#[test]
fn test_activity_log_window_filters_and_spooling_link() {
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        let mut app = create_test_app();
        app.show_log_window = true;
        assert_eq!(app.log_source_filter, LogSourceFilter::All);

        app.client_logs
            .push_back("Downloaded 'test.bin' (1 MB)".to_string());
        app.server_logs.push_back(ServerLogEvent {
            timestamp: "12:00:00".to_string(),
            message: "Peer connected".to_string(),
            is_error: false,
        });

        // Render with All filter
        app.render_log_window(ui.ctx());

        // Switch to Client filter
        app.log_source_filter = LogSourceFilter::Client;
        app.render_log_window(ui.ctx());

        // Switch to Server filter
        app.log_source_filter = LogSourceFilter::Server;
        app.render_log_window(ui.ctx());
    });
}

#[test]
fn test_connection_loss_preserves_files_and_blocks_navigation_and_actions() {
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_ip = "192.168.1.50".to_string();
    app.selected_peer_name = "Office-PC".to_string();
    app.client_current_path = "Docs".to_string();
    app.client_file_list = vec![
        FileEntry {
            name: "SubFolder".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 1700000000,
        },
        FileEntry {
            name: "report.pdf".to_string(),
            is_dir: false,
            size: 2048,
            modified_timestamp: 1700000000,
        },
    ];
    app.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Office-PC".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.50".to_string(),
            port: DEFAULT_TCP_PORT,
            password: "secret".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: app.client_file_list[1].clone(),
        remote_subpath: "Docs/report.pdf".to_string(),
        local_dest_dir: std::env::temp_dir(),
        status: QueueItemStatus::Completed,
        started_at: None,
        elapsed_duration: Some(Duration::from_secs(1)),
        completed_at: Some(Local::now()),
        total_bytes: Some(2048),
    });

    // 1. If connected via Direct IP, a UDP scan returning empty must not kill the session
    app.connected_via_direct_ip = true;
    let (scan_tx, scan_rx) = std::sync::mpsc::channel();
    scan_tx.send(Vec::new()).unwrap();
    app.scan_rx = Some(scan_rx);
    app.poll_scan_results();
    assert!(!app.client_connection_lost);

    // 2. If discovered via LAN scan and host disappears on next scan:
    //    connection becomes lost, but files, path, and downloads remain visible
    app.connected_via_direct_ip = false;
    let (scan_tx2, scan_rx2) = std::sync::mpsc::channel();
    scan_tx2.send(Vec::new()).unwrap();
    app.scan_rx = Some(scan_rx2);
    app.poll_scan_results();

    assert!(app.client_connection_lost);
    assert!(app.client_error.is_some());
    assert!(app.client_error.as_deref().unwrap().contains("Office-PC"));
    assert_eq!(app.client_current_path, "Docs");
    assert_eq!(app.client_file_list.len(), 2);
    assert_eq!(app.download_queue.len(), 1);

    // 3. Navigating into folder, navigating up, refreshing, or queueing downloads
    //    when unavailable must NOT append/change path or queue items, and must show error
    app.clear_errors();
    app.navigate_into("SubFolder");
    assert_eq!(app.client_current_path, "Docs");
    assert!(app.client_error.is_some());

    app.clear_errors();
    app.navigate_up();
    assert_eq!(app.client_current_path, "Docs");
    assert!(app.client_error.is_some());

    app.clear_errors();
    app.refresh_client_listing();
    assert!(app.client_error.is_some());

    app.clear_errors();
    let new_file = FileEntry {
        name: "other.bin".to_string(),
        is_dir: false,
        size: 100,
        modified_timestamp: 1700000000,
    };
    app.enqueue_download(new_file);
    assert_eq!(app.download_queue.len(), 1);
    assert!(app.client_error.is_some());

    // 4. ListingFailed with transport loss marks unavailable and preserves view
    app.client_connection_lost = false;
    let _ = app.client_action_tx.send(ClientActionResult::ListingFailed(
        None,
        "Host is not responding (connection timed out)".to_string(),
    ));
    app.poll_client_action_results();
    assert!(app.client_connection_lost);
    assert_eq!(app.client_current_path, "Docs");
    assert_eq!(app.client_file_list.len(), 2);

    // 5. ConnectFailed while file list is displayed preserves file list & marks lost
    let _ = app.client_action_tx.send(ClientActionResult::ConnectFailed(
        "Connection refused".to_string(),
    ));
    app.poll_client_action_results();
    assert!(app.client_connection_lost);
    assert_eq!(app.client_file_list.len(), 2);
    assert_eq!(app.download_queue.len(), 1);

    // 6. Browser panel still renders safely with file list in unavailable state
    let ctx = egui::Context::default();
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });

    // 7. Reconnecting clears connection lost state
    app.connect_mock_session("Office-PC", "mock://office-pc");
    assert!(!app.client_connection_lost);
    assert!(app.client_error.is_none());
}

#[test]
fn test_clipboard_login_copy_and_host_header_fixed_height() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc;

    let ctx = egui::Context::default();
    let mut app = create_test_app();
    assert!(app.ring_secret.is_empty());
    app.ring_secret = generate_random_password();
    let expected_secret = app.ring_secret.clone();

    // 1. Login dialog renders with guidance text and copy_to_clipboard emits CopyText
    let out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_initial_secret_dialog(ui);
        });
        app.copy_to_clipboard(ui.ctx(), &expected_secret, "LAN Secret");
    });
    let rendered = collect_rendered_texts(&out).join("\n");
    assert!(rendered.contains("Enter Share-Ring Secret"));
    assert!(rendered.contains("Join an existing ring by entering a secret others shared with you,"));
    assert!(rendered.contains("or create a new ring by typing or generating one."));
    assert!(out.platform_output.commands.iter().any(|cmd| {
        matches!(cmd, egui::OutputCommand::CopyText(txt) if txt == &expected_secret)
    }));
    let (msg, _) = app.current_status_message(&AppPalette::new(true));
    assert_eq!(msg, "✓ Copied LAN Secret to clipboard");
    assert!(!app.secret_confirmed);

    // Pressing Enter on login screen even when text field is not focused (e.g. after clicking Random) confirms secret
    // and does not auto-select any peer even when peers are present on the ring
    app.test_mode = true;
    app.client_connected = true;
    app.client_ip = "mock://gaming-pc".to_string();
    let mut enter_input = egui::RawInput::default();
    enter_input.events.push(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: Some(egui::Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let _ = run_test_ui(&ctx, enter_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_initial_secret_dialog(ui);
        });
    });
    assert!(app.secret_confirmed);
    assert!(!app.client_connected);
    assert!(app.client_ip.is_empty());
    assert!(app.client_file_list.is_empty());
    assert_eq!(app.discovered_peers.len(), 2);
    app.test_mode = false;

    // 2. Host tab keeps identical height across stopped & active sharing states
    app.current_tab = AppTab::Host;

    let mut stopped_card_h = 0.0_f32;
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let resp = ui.vertical(|ui| {
                app.render_host_tab(ui);
            });
            stopped_card_h = resp.response.rect.height();
        });
    });

    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    app.server_handle = Some(ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.100".to_string(),
        all_ips: vec!["192.168.1.100".to_string()],
        port: 4433,
        password: expected_secret,
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(vec![])),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(
            crate::server::SharedFolderRegistry::new(vec![]),
        )),
        log_tx,
        active_downloads: Arc::new(AtomicUsize::new(0)),
        active_folder_downloads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        active_uploads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });

    let mut active_card_h = 0.0_f32;
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let resp = ui.vertical(|ui| {
                app.render_host_tab(ui);
            });
            active_card_h = resp.response.rect.height();
        });
    });

    assert!(
        (stopped_card_h - active_card_h).abs() < 0.5,
        "Host header/layout must not resize when Stop Sharing appears ({} vs {})",
        stopped_card_h,
        active_card_h
    );
}

#[test]
fn test_about_link_uses_default_cursor_and_stays_centered() {
    let ctx = egui::Context::default();
    let app = create_test_app();
    let p = app.palette(&ctx);

    let mut link_rect = egui::Rect::NOTHING;
    let _ = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                link_rect = LanShareApp::render_about_link(
                    ui,
                    &p,
                    "Check for updates (GitHub Releases)",
                    GITHUB_RELEASES_URL,
                )
                .rect;
            });
        });
    });

    let hover_input = egui::RawInput {
        events: vec![egui::Event::PointerMoved(link_rect.center())],
        ..Default::default()
    };
    let out = run_test_ui(&ctx, hover_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                let _ = LanShareApp::render_about_link(
                    ui,
                    &p,
                    "Check for updates (GitHub Releases)",
                    GITHUB_RELEASES_URL,
                );
            });
        });
    });
    assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Default);
}

#[test]
fn test_centered_viewport_position_and_multi_instance_peer_selection() {
    // 1. Centering helper computes screen center on primary monitor and app center on secondary monitor
    let inner = Vec2::new(540.0, 535.0);
    let ctx_primary = egui::Context::default();
    let mut raw_primary = egui::RawInput::default();
    raw_primary
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .monitor_size = Some(Vec2::new(1920.0, 1080.0));
    raw_primary
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .outer_rect = Some(egui::Rect::from_min_size(
        egui::pos2(50.0, 40.0),
        Vec2::new(1220.0, 800.0),
    ));
    let _ = run_test_ui(&ctx_primary, raw_primary, |_| {});
    let pos_primary = LanShareApp::centered_viewport_position(&ctx_primary, inner)
        .expect("expected centered position");
    assert!((pos_primary.x - 690.0).abs() < 0.01);
    assert!((pos_primary.y - 272.5).abs() < 0.01);

    let ctx_secondary = egui::Context::default();
    let mut raw_secondary = egui::RawInput::default();
    raw_secondary
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .monitor_size = Some(Vec2::new(1920.0, 1080.0));
    raw_secondary
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .outer_rect = Some(egui::Rect::from_min_size(
        egui::pos2(2100.0, 100.0),
        Vec2::new(1220.0, 800.0),
    ));
    let _ = run_test_ui(&ctx_secondary, raw_secondary, |_| {});
    let pos_secondary = LanShareApp::centered_viewport_position(&ctx_secondary, inner)
        .expect("expected secondary monitor centered position");
    // outer center = (2710, 500) -> minus half inner (270, 267.5) = (2440, 232.5)
    assert!((pos_secondary.x - 2440.0).abs() < 0.01);
    assert!((pos_secondary.y - 232.5).abs() < 0.01);

    // 2. Multiple instances sharing the same IP are rendered with distinct ports and selected independently
    let ui_ctx = egui::Context::default();
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_ip = "192.168.0.199".to_string();
    app.client_port = 43867;
    app.discovered_peers = vec![
        DiscoveredPeer {
            host_name: "SameHost".to_string(),
            ip: "192.168.0.199".to_string(),
            port: 22222,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "SameHost".to_string(),
            ip: "192.168.0.199".to_string(),
            port: 43867,
            last_seen: Instant::now(),
        },
    ];

    let out = run_test_ui(&ui_ctx, Default::default(), |ui| {
        app.render_client_view(ui);
    });

    let mut texts = Vec::new();
    fn collect_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_texts(s, out);
                }
            }
            _ => {}
        }
    }
    for c in &out.shapes {
        collect_texts(&c.shape, &mut texts);
    }
    assert!(texts.iter().any(|t| t == "192.168.0.199:22222"));
    assert!(texts.iter().any(|t| t == "192.168.0.199:43867"));

    let p = app.palette(&ui_ctx);
    let mut active_bg_rects = 0usize;
    fn count_rect_fill(shape: &egui::epaint::Shape, fill: Color32, count: &mut usize) {
        match shape {
            egui::epaint::Shape::Rect(r) => {
                if r.fill == fill {
                    *count += 1;
                }
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    count_rect_fill(s, fill, count);
                }
            }
            _ => {}
        }
    }
    for c in &out.shapes {
        count_rect_fill(&c.shape, p.tab_active_bg, &mut active_bg_rects);
    }
    assert_eq!(
        active_bg_rects, 1,
        "Only the selected (ip, port) instance should be highlighted"
    );
}

#[test]
fn test_gui_active_upload_indicators_nav_badges_and_queue_eta_sync() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    let ctx = egui::Context::default();
    let mut app = create_test_app();
    let folder = std::env::temp_dir().join("lanshare_gui_upload_test_dir");
    let _ = std::fs::create_dir_all(&folder);
    app.host_folders = vec![folder.clone()];

    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_downloads = Arc::new(AtomicUsize::new(1));
    let active_uploads = Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));
    active_uploads.write().unwrap().insert(
        1,
        crate::server::ActiveUploadInfo {
            id: 1,
            peer: "192.168.1.55".to_string(),
            folder_root: folder.clone(),
            file_name: "movie_cut.mkv".to_string(),
            bytes_sent: 1_500_000_000,
            total_size: 2_000_000_000,
            speed_mbps: 100.0,
            started_at: Instant::now(),
        },
    );
    app.server_handle = Some(ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.10".to_string(),
        all_ips: vec!["192.168.1.10".to_string()],
        port: 4433,
        password: "test-secret-ring".to_string(),
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(vec![folder.clone()])),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(
            crate::server::SharedFolderRegistry::new(vec![folder.clone()]),
        )),
        log_tx,
        active_downloads,
        active_folder_downloads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        active_uploads,
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });

    let collect_all_text = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    };

    // 1. Host tab shows active upload badge on shared folder + active upload row with GB decimal sizes
    app.current_tab = AppTab::Host;
    let wide_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 600.0),
        )),
        ..Default::default()
    };
    let host_out = run_test_ui(&ctx, wide_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });
    let host_texts = collect_all_text(&host_out.shapes);
    assert!(host_texts.iter().any(|t| t.contains("↑ 1 uploading")));
    assert!(host_texts
        .iter()
        .any(|t| t.contains("Uploads — Active: 1 | Total ETA:")));
    assert!(host_texts.iter().any(|t| t.contains("movie_cut.mkv")));
    assert!(host_texts
        .iter()
        .any(|t| t.contains("1.40 GB / 1.86 GB") || t.contains("GB /")));

    let find_bar_rect = |shapes: &[egui::epaint::ClippedShape], y_center: f32| -> egui::Rect {
        fn walk(shape: &egui::epaint::Shape, y_center: f32) -> Option<egui::Rect> {
            match shape {
                egui::epaint::Shape::Rect(r)
                    if r.rect.width() > 300.0
                        && r.rect.height() >= 10.0
                        && r.rect.height() <= 30.0
                        && r.rect.y_range().contains(y_center) =>
                {
                    Some(r.rect)
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, y_center)),
                _ => None,
            }
        }
        shapes
            .iter()
            .find_map(|c| walk(&c.shape, y_center))
            .expect("Missing Active Upload ProgressBar rect")
    };

    let row_texts: Vec<(String, egui::Rect)> = {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in &host_out.shapes {
            walk(&c.shape, &mut out);
        }
        out
    };
    let uploads_header_bottom = row_texts
        .iter()
        .find(|(t, _)| t.contains("Uploads — Active: 1 | Total ETA:"))
        .map(|(_, r)| r.bottom())
        .expect("Missing Uploads section header");
    let find_row_text_rect = |needle: &str| -> egui::Rect {
        row_texts
            .iter()
            .find(|(t, r)| t.contains(needle) && r.center().y > uploads_header_bottom)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| {
                panic!(
                    "Missing text shape matching '{}' below {} in {:?}",
                    needle,
                    uploads_header_bottom,
                    row_texts
                        .iter()
                        .filter(|(_, r)| r.center().y > uploads_header_bottom)
                        .collect::<Vec<_>>()
                )
            })
    };
    let speed_rect = find_row_text_rect("MB/s");
    let eta_rect = find_row_text_rect("ETA:");
    let size_rect = find_row_text_rect("1.40 GB / 1.86 GB");
    let bar_rect = find_bar_rect(&host_out.shapes, speed_rect.center().y);
    assert!(
        bar_rect.width() > 500.0 && (speed_rect.left() - bar_rect.right()) <= 24.0,
        "Active upload ProgressBar right ({}) must sit close to Speed ({})",
        bar_rect.right(),
        speed_rect.left()
    );
    assert!(
        size_rect.right() <= 1185.0 && (size_rect.left() - eta_rect.right()) <= 24.0,
        "Active upload ETA right ({}) must sit close to Size ({:?})",
        eta_rect.right(),
        size_rect
    );

    // 2. Left navigation tab buttons render active download and upload badges
    let p = app.palette(&ctx);
    let nav_out = run_test_ui(&ctx, Default::default(), |ui| {
        let _ = LanShareApp::render_nav_tab_button(
            ui,
            &p,
            "Browse LAN",
            true,
            Some(("↓ 2", Color32::LIGHT_BLUE, "Active download")),
        );
        let _ = LanShareApp::render_nav_tab_button(
            ui,
            &p,
            "Share Files",
            false,
            Some(("↑ 1", Color32::LIGHT_GREEN, "Active upload")),
        );
    });
    let nav_texts = collect_all_text(&nav_out.shapes);
    assert!(nav_texts.iter().any(|t| t.contains("↓ 2")));
    assert!(nav_texts.iter().any(|t| t.contains("↑ 1")));

    // 3. Queue ETA matches Active ETA with no pending items, then jumps immediately when pending item added
    app.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.20".to_string(),
            port: 4433,
            password: "test-secret-ring".to_string(),
            peer_name: Some("Host-A".to_string()),
        },
        is_mock: true,
        entry: FileEntry {
            name: "iso_image.iso".to_string(),
            is_dir: false,
            size: 1_500_000_000,
            modified_timestamp: 0,
        },
        remote_subpath: "iso_image.iso".to_string(),
        local_dest_dir: folder.clone(),
        status: QueueItemStatus::Downloading,
        started_at: Some(Instant::now() - Duration::from_secs(5)),
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(1_500_000_000),
    });
    app.active_queue_id = Some(1);
    app.active_progress = Some(TransferProgress {
        selected_target: "iso_image.iso".to_string(),
        file_name: "iso_image.iso".to_string(),
        bytes_done: 1_000_000_000,
        bytes_total: 1_500_000_000,
        speed_mbps: 10.0,
        current_file: 1,
        total_files: 1,
        log_message: None,
        is_finished: false,
    });

    let q1_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 300.0);
        });
    });
    let q1_texts = collect_all_text(&q1_out.shapes);
    let active_1 = q1_texts
        .iter()
        .find(|t| t.contains("ETA:") && !t.contains("Total ETA:"))
        .expect("Active ETA should render")
        .clone();
    let active_eta_val = active_1
        .split("ETA:")
        .nth(1)
        .unwrap_or("")
        .split('|')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    assert!(!active_eta_val.is_empty());
    let total_1 = q1_texts
        .iter()
        .find(|t| t.contains("Total ETA:"))
        .expect("Total ETA should render")
        .clone();
    assert!(
        total_1.contains(&format!("Total ETA: {}", active_eta_val)),
        "Expected Total ETA ({}) to match active ETA ({})",
        total_1,
        active_1
    );

    // Add pending mock folder via enqueue_download -> Total ETA increases immediately on very next render
    app.mock_session = true;
    app.client_ip = "192.168.1.20".to_string();
    app.client_port = 4433;
    app.enqueue_download(FileEntry {
        name: "Documents".to_string(),
        is_dir: true,
        size: 0,
        modified_timestamp: 0,
    });
    let q2_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_download_queue_panel(ui, 300.0);
        });
    });
    let q2_texts = collect_all_text(&q2_out.shapes);
    let total_2 = q2_texts
        .iter()
        .find(|t| t.contains("Total ETA:"))
        .expect("Updated Total ETA should render")
        .clone();
    assert_ne!(
        total_1, total_2,
        "Total ETA must update immediately after enqueue"
    );

    assert!(
        !q2_texts.iter().any(|t| t.contains("(Total:")),
        "Active download row must not duplicate Total ETA shown in the header"
    );

    // Under readable GUI styling (13pt monospace), ETA and size progress keep clear, compact spacing
    configure_readable_style(&ctx, true);
    let q_styled_out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 400.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                app.render_download_queue_panel(ui, 300.0);
            });
        },
    );
    let find_styled_rect = |needle: &str| -> egui::Rect {
        fn walk(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Rect> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with(needle) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, needle)),
                _ => None,
            }
        }
        q_styled_out
            .shapes
            .iter()
            .find_map(|c| walk(&c.shape, needle))
            .unwrap_or_else(|| panic!("Missing styled active download text '{needle}'"))
    };
    let active_eta_rect = find_styled_rect("ETA:");
    let active_size_text = format!(
        "{} / {}",
        format_file_size(1_000_000_000),
        format_file_size(1_500_000_000)
    );
    let active_size_rect = find_styled_rect(&active_size_text);
    let eta_to_size_gap = active_size_rect.left() - active_eta_rect.right();
    assert!(
        (8.0..=60.0).contains(&eta_to_size_gap),
        "Size progress ('{}', left={}) should sit cleanly next to ETA (right={}), gap={}",
        active_size_text,
        active_size_rect.left(),
        active_eta_rect.right(),
        eta_to_size_gap
    );

    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn test_gui_host_switch_and_folder_loading_clear_list_and_icon_buttons() {
    let ctx = egui::Context::default();
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.ring_secret = "party-ring-42".to_string();

    // Populate previous host view
    app.client_connected = true;
    app.client_ip = "192.168.1.10".to_string();
    app.client_port = 4433;
    app.client_current_path = "OldHostDir/Nested".to_string();
    app.client_file_list = vec![FileEntry {
        name: "old_host_file.iso".to_string(),
        is_dir: false,
        size: 1024,
        modified_timestamp: 0,
    }];

    let collect_all_text = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    };

    // 1. Connected browser toolbar uses pure icon buttons (no "⬆ Up" or "Refresh" text labels)
    let connected_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let connected_texts = collect_all_text(&connected_out.shapes);
    assert!(connected_texts.iter().any(|t| t == "old_host_file.iso"));
    assert!(!connected_texts.iter().any(|t| t.contains("⬆ Up")));
    assert!(!connected_texts.iter().any(|t| t == "Refresh"));

    // 2. Switching to another host clears old host files immediately and shows loading spinner animation
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = listener.local_addr().unwrap().port();
    app.select_and_connect_peer(&DiscoveredPeer {
        host_name: "New-Host".to_string(),
        ip: "127.0.0.1".to_string(),
        port: busy_port,
        last_seen: Instant::now(),
    });
    assert!(app.client_loading);
    assert!(!app.client_connected);
    assert!(app.client_current_path.is_empty());
    assert!(app.client_file_list.is_empty());

    let count_spinner_arcs = |shapes: &[egui::epaint::ClippedShape]| -> usize {
        fn walk(shape: &egui::epaint::Shape, count: &mut usize) {
            match shape {
                egui::epaint::Shape::Path(p) if p.points.len() >= 10 => *count += 1,
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        walk(s, count);
                    }
                }
                _ => {}
            }
        }
        let mut count = 0usize;
        for c in shapes {
            walk(&c.shape, &mut count);
        }
        count
    };

    // Immediately after switching hosts (<250ms), stale files are cleared without flashing spinner
    let immediate_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let immediate_texts = collect_all_text(&immediate_out.shapes);
    assert!(!immediate_texts.iter().any(|t| t == "old_host_file.iso"));
    assert!(!immediate_texts
        .iter()
        .any(|t| t.contains("Connecting to host")));
    assert!(!crate::core::should_show_loading_spinner(
        app.client_loading,
        app.client_loading_started_at
    ));
    assert_eq!(count_spinner_arcs(&immediate_out.shapes), 0);

    // Once loading exceeds the 250ms debounce threshold, spinner animation appears
    app.client_loading_started_at =
        Some(Instant::now() - crate::core::LOADING_SPINNER_DELAY - Duration::from_millis(50));
    let switching_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let switching_texts = collect_all_text(&switching_out.shapes);
    assert!(!switching_texts.iter().any(|t| t == "old_host_file.iso"));
    assert!(!switching_texts
        .iter()
        .any(|t| t.contains("Populating list")));
    assert!(switching_texts
        .iter()
        .any(|t| t.contains("Connecting to host")));
    assert!(count_spinner_arcs(&switching_out.shapes) >= 1);

    // 3. Same when already connected and folder navigation (e.g. Up) is in flight
    app.client_connected = true;
    app.set_client_loading(false);
    app.set_client_loading(true);
    app.client_current_path = "SubDir".to_string();
    app.client_file_list.clear();
    let nav_immediate_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let nav_immediate_texts = collect_all_text(&nav_immediate_out.shapes);
    assert!(!nav_immediate_texts
        .iter()
        .any(|t| t.contains("(Folder is empty)")));
    let nav_baseline_arcs = count_spinner_arcs(&nav_immediate_out.shapes);

    app.client_loading_started_at =
        Some(Instant::now() - crate::core::LOADING_SPINNER_DELAY - Duration::from_millis(50));
    let nav_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let nav_texts = collect_all_text(&nav_out.shapes);
    assert!(!nav_texts.iter().any(|t| t.contains("Populating list")));
    assert!(!nav_texts.iter().any(|t| t.contains("(Folder is empty)")));
    assert!(count_spinner_arcs(&nav_out.shapes) > nav_baseline_arcs);
    drop(listener);
}

#[test]
fn test_downloads_and_uploads_always_visible_with_compact_default_and_resize() {
    let mut app = create_test_app();
    app.secret_confirmed = true;
    assert!((app.download_section_height - DEFAULT_TRANSFER_SECTION_HEIGHT).abs() < 0.1);
    assert!((app.upload_section_height - DEFAULT_TRANSFER_SECTION_HEIGHT).abs() < 0.1);
    assert!(app.download_section_height >= 260.0);
    assert!(app.upload_section_height >= 260.0);

    let ctx = egui::Context::default();
    let desktop_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1220.0, 800.0),
        )),
        ..Default::default()
    };
    let browse_out = run_test_ui(&ctx, desktop_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let browse_texts = collect_rendered_texts(&browse_out);
    assert!(
        browse_texts
            .iter()
            .any(|t| t == "Downloads — Active: 0 | Queued: 0 | Done: 0"),
        "{:?}",
        browse_texts
    );
    assert!(
        browse_texts
            .iter()
            .any(|t| t == "No active or queued downloads."),
        "{:?}",
        browse_texts
    );

    let host_out_default = run_test_ui(&ctx, desktop_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });
    let host_texts = collect_rendered_texts(&host_out_default);
    assert!(
        host_texts.iter().any(|t| t == "Uploads — Active: 0"),
        "{:?}",
        host_texts
    );
    assert!(
        host_texts.iter().any(|t| t == "No active uploads."),
        "{:?}",
        host_texts
    );

    // Verify resizing upload_section_height moves the rendered Uploads panel header both up and down
    let find_uploads_header_y = |out: &egui::FullOutput| -> f32 {
        out.shapes
            .iter()
            .find_map(|c| {
                if let egui::epaint::Shape::Text(t) = &c.shape {
                    if t.galley.job.text == "Uploads — Active: 0" {
                        return Some(t.pos.y);
                    }
                }
                None
            })
            .expect("Uploads header must be rendered")
    };
    let header_y_default = find_uploads_header_y(&host_out_default);
    app.upload_section_height = 420.0;
    let host_out_tall = run_test_ui(&ctx, desktop_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });
    let header_y_tall = find_uploads_header_y(&host_out_tall);
    assert!(
        header_y_tall < header_y_default - 60.0,
        "Growing upload_section_height should move Uploads header upward ({} vs {})",
        header_y_tall,
        header_y_default
    );

    app.upload_section_height = 92.0;
    let host_out_short = run_test_ui(&ctx, desktop_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_host_tab(ui);
        });
    });
    let header_y_short = find_uploads_header_y(&host_out_short);
    assert!(
        header_y_short > header_y_default + 100.0,
        "Shrinking upload_section_height should move Uploads header downward ({} vs {})",
        header_y_short,
        header_y_default
    );
}

#[test]
fn test_browse_uniform_buttons_and_queue_left_cross_and_padded_cols() {
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_ip = "mock://host".to_string();
    app.client_port = 4433;
    app.client_file_list = vec![
        FileEntry {
            name: "active.iso".to_string(),
            is_dir: false,
            size: 100 * 1024 * 1024,
            modified_timestamp: 0,
        },
        FileEntry {
            name: "queued.zip".to_string(),
            is_dir: false,
            size: 50 * 1024 * 1024,
            modified_timestamp: 0,
        },
        FileEntry {
            name: "fresh.tar".to_string(),
            is_dir: false,
            size: 20 * 1024 * 1024,
            modified_timestamp: 0,
        },
    ];

    let make_item = |id: u64, name: &str, size: u64, status: QueueItemStatus| QueuedDownloadItem {
        id,
        peer_name: "MockHost".to_string(),
        conn_ctx: ConnectionContext {
            ip: "mock://host".to_string(),
            port: 4433,
            password: "secret".to_string(),
            peer_name: Some("MockHost".to_string()),
        },
        is_mock: true,
        entry: FileEntry {
            name: name.to_string(),
            is_dir: false,
            size,
            modified_timestamp: 0,
        },
        remote_subpath: name.to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status,
        started_at: None,
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(size),
    };

    let ctx = egui::Context::default();
    let collect_button_rect = |out: &egui::FullOutput, label: &str| -> egui::Rect {
        fn find_text(s: &egui::epaint::Shape, label: &str) -> Option<(egui::Pos2, egui::Vec2)> {
            match s {
                egui::epaint::Shape::Text(t) if t.galley.job.text == label => {
                    Some((t.pos, t.galley.size()))
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|c| find_text(c, label)),
                _ => None,
            }
        }
        fn find_btn_rect(s: &egui::epaint::Shape, center: egui::Pos2) -> Option<egui::Rect> {
            match s {
                egui::epaint::Shape::Rect(r)
                    if r.rect.width() >= 60.0
                        && r.rect.width() <= 100.0
                        && r.rect.height() >= 18.0
                        && r.rect.height() <= 28.0
                        && r.rect.contains(center) =>
                {
                    Some(r.rect)
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|c| find_btn_rect(c, center)),
                _ => None,
            }
        }
        let (pos, sz) = out
            .shapes
            .iter()
            .find_map(|c| find_text(&c.shape, label))
            .unwrap_or_else(|| panic!("Missing button label {label}"));
        let center = pos + sz * 0.5;
        out.shapes
            .iter()
            .find_map(|c| find_btn_rect(&c.shape, center))
            .unwrap_or_else(|| panic!("Missing background rect for button {label}"))
    };

    // 1. Idle state -> "Download" button + uniform row background (no alternating stripes)
    let idle_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let download_rect = collect_button_rect(&idle_out, "Download");
    fn count_row_stripes(s: &egui::epaint::Shape) -> usize {
        match s {
            egui::epaint::Shape::Rect(r)
                if r.rect.width() >= 400.0
                    && r.rect.height() >= 18.0
                    && r.rect.height() <= 36.0
                    && r.fill != Color32::TRANSPARENT =>
            {
                1
            }
            egui::epaint::Shape::Vec(v) => v.iter().map(count_row_stripes).sum(),
            _ => 0,
        }
    }
    let stripe_count: usize = idle_out
        .shapes
        .iter()
        .map(|c| count_row_stripes(&c.shape))
        .sum();
    assert_eq!(
        stripe_count, 0,
        "Browse table rows must not alternate background"
    );

    // 2. Active + Queued + Queue state -> Active / Queued / Queue must match Download size
    app.active_queue_id = Some(1);
    app.active_progress = Some(TransferProgress {
        selected_target: "active.iso".to_string(),
        file_name: "active.iso".to_string(),
        bytes_done: 50 * 1024 * 1024,
        bytes_total: 100 * 1024 * 1024,
        speed_mbps: 10.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    app.download_queue.push_back(make_item(
        1,
        "active.iso",
        100 * 1024 * 1024,
        QueueItemStatus::Downloading,
    ));
    app.download_queue.push_back(make_item(
        2,
        "queued.zip",
        50 * 1024 * 1024,
        QueueItemStatus::Pending,
    ));
    app.download_queue.push_back(make_item(
        3,
        "much_longer_queued_archive_name.tar",
        1_500_000_000,
        QueueItemStatus::Pending,
    ));

    let busy_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.render_client_browser_panel(ui);
        });
    });
    let active_rect = collect_button_rect(&busy_out, "Active");
    let queued_rect = collect_button_rect(&busy_out, "Queued");
    let queue_rect = collect_button_rect(&busy_out, "Queue");
    for (name, r) in [
        ("Active", active_rect),
        ("Queued", queued_rect),
        ("Queue", queue_rect),
    ] {
        assert!(
            (r.width() - download_rect.width()).abs() < 0.5,
            "{name} width {} != Download width {}",
            r.width(),
            download_rect.width()
        );
        assert!(
            (r.height() - download_rect.height()).abs() < 0.5,
            "{name} height {} != Download height {}",
            r.height(),
            download_rect.height()
        );
    }

    // 3. Download queue cross button sits on the left before aligned Queued/Done badges,
    // no 'Folder' indicator is shown, Done shows only completion time (no 'Took'), ETA sits
    // compactly near Size, and long names extend near ETA before truncating with '...'
    let mut done_item = make_item(
        4,
        "finished.tar",
        200 * 1024 * 1024,
        QueueItemStatus::Completed,
    );
    done_item.elapsed_duration = Some(Duration::from_secs(12));
    done_item.completed_at = Some(Local::now());
    app.download_queue.push_back(done_item);
    if let Some(long_item) = app.download_queue.iter_mut().find(|i| i.id == 3) {
        long_item.entry.is_dir = true;
        long_item.entry.name =
            "extremely_long_folder_name_to_force_ellipsis_before_eta".to_string();
    }
    let q_out = run_test_ui(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.allocate_ui(egui::vec2(560.0, 260.0), |ui| {
                app.render_download_queue_panel(ui, 240.0);
            });
        });
    });
    struct PlacedText {
        text: String,
        pos: egui::Pos2,
        size: egui::Vec2,
    }
    let mut text_positions: Vec<PlacedText> = Vec::new();
    fn collect_pos(s: &egui::epaint::Shape, out: &mut Vec<PlacedText>) {
        match s {
            egui::epaint::Shape::Text(t) => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                out.push(PlacedText {
                    text: t.galley.job.text.clone(),
                    pos: rect.min,
                    size: rect.size(),
                });
            }
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|c| collect_pos(c, out)),
            _ => {}
        }
    }
    q_out
        .shapes
        .iter()
        .for_each(|c| collect_pos(&c.shape, &mut text_positions));

    assert!(
        !text_positions.iter().any(|t| t.text.contains("Folder")),
        "Queue must omit Folder indicator to save horizontal space"
    );
    assert!(
        !text_positions.iter().any(|t| t.text.contains("Took")),
        "Done rows must omit 'Took' duration and show only completion time"
    );
    let expected_hh = Local::now().format("%H:").to_string();
    assert!(
        text_positions
            .iter()
            .any(|t| t.text.starts_with(&expected_hh) && t.pos.y > 80.0),
        "Done row must render completion time-only HH:MM:SS"
    );
    let cross_xs: Vec<f32> = text_positions
        .iter()
        .filter(|t| t.text == "✖")
        .map(|t| t.pos.x)
        .collect();
    let queued_xs: Vec<f32> = text_positions
        .iter()
        .filter(|t| t.text == "Queued")
        .map(|t| t.pos.x)
        .collect();
    let done_xs: Vec<f32> = text_positions
        .iter()
        .filter(|t| t.text == "Done")
        .map(|t| t.pos.x)
        .collect();
    let row_name_pos = text_positions
        .iter()
        .find(|t| t.text.starts_with("queued.zip"))
        .map(|t| t.pos.x)
        .expect("queued.zip must render");
    assert!(!cross_xs.is_empty());
    assert_eq!(queued_xs.len(), 2);
    assert_eq!(done_xs.len(), 1);
    assert!(cross_xs[0] < queued_xs[0]);
    assert!(
        (queued_xs[0] - done_xs[0]).abs() < 0.5,
        "Queued ({}) and Done ({}) badges must start at same X",
        queued_xs[0],
        done_xs[0]
    );
    assert!(queued_xs[0] < row_name_pos);

    let queue_eta_xs: Vec<f32> = text_positions
        .iter()
        .filter(|t| t.text.starts_with("ETA:") && t.pos.y > 80.0)
        .map(|t| t.pos.x)
        .collect();
    assert_eq!(queue_eta_xs.len(), 2);
    assert!(
        (queue_eta_xs[0] - queue_eta_xs[1]).abs() < 0.5,
        "Queued ETA columns must align vertically: {:?}",
        queue_eta_xs
    );

    let long_row_right = text_positions
        .iter()
        .find(|t| t.text.starts_with("extremely_long_folder_name"))
        .map(|t| t.pos.x + t.size.x)
        .expect("truncated long row must render");
    assert!(
        long_row_right <= queue_eta_xs[0] - 8.0 && (queue_eta_xs[0] - long_row_right) <= 40.0,
        "Long filename ({}) must extend close to ETA ({}) without wasting excessive horizontal space",
        long_row_right,
        queue_eta_xs[0]
    );

    let queue_size_rights: Vec<f32> = text_positions
        .iter()
        .filter(|t| (t.text.ends_with("MB") || t.text.ends_with("GB")) && t.pos.y > 80.0)
        .map(|t| t.pos.x + t.size.x)
        .collect();
    assert_eq!(queue_size_rights.len(), 3);
    assert!(
        queue_size_rights
            .windows(2)
            .all(|w| (w[0] - w[1]).abs() < 0.5),
        "Queued & Done Size columns must align on right edge: {:?}",
        queue_size_rights
    );
}

#[test]
fn test_gui_shared_files_and_folders_ordering_and_sizes() {
    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target")
        .join(format!("lanshare_gui_share_files_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("folder_one");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::write(dir_a.join("inside.bin"), vec![1u8; 4096]).unwrap();
    let solo_file = base.join("solo_notes.txt");
    std::fs::write(&solo_file, vec![2u8; 2048]).unwrap();

    let ctx = egui::Context::default();
    configure_readable_style(&ctx, false);
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.ring_secret = String::new(); // Prevent spawning server in this layout unit test
    app.current_tab = AppTab::Host;

    app.add_host_paths(vec![solo_file.clone()], validate_shared_file);
    app.add_host_paths(vec![dir_a.clone()], validate_shared_folder);
    assert_eq!(app.host_folders.len(), 2);
    assert!(
        app.host_folders[0].is_dir(),
        "Folders must sort before files"
    );
    assert!(app.host_folders[1].is_file(), "Files must follow folders");

    let out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                app.render_host_tab(ui);
            });
        },
    );
    let texts = collect_rendered_texts(&out);
    assert!(texts.iter().any(|t| t == "Add Folder(s)..."));
    assert!(texts.iter().any(|t| t == "Add File(s)..."));
    assert!(texts.iter().any(|t| t.contains("folder_one")));
    assert!(texts.iter().any(|t| t.contains("solo_notes.txt")));
    assert!(
        texts.iter().any(|t| t.contains("4 KB")),
        "Expected shared folder size (4 KB) in host share list: {:?}",
        texts
    );
    assert!(
        texts.iter().any(|t| t.contains("2 KB")),
        "Expected shared file size (2 KB) in host share list: {:?}",
        texts
    );

    // Removing the shared file while an active upload is running shows "Cancel (Keep File)"
    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_dl = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1));
    app.server_handle = Some(ServerHandle {
        is_running: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        local_ip: "192.168.1.100".to_string(),
        all_ips: vec!["192.168.1.100".to_string()],
        port: 22222,
        password: "secret-ring-1234".to_string(),
        stop_sender: stop_tx,
        shared_folders: std::sync::Arc::new(std::sync::RwLock::new(app.host_folders.clone())),
        duration_hours: None,
        registry: std::sync::Arc::new(std::sync::RwLock::new(
            crate::server::SharedFolderRegistry::new(app.host_folders.clone()),
        )),
        log_tx,
        active_downloads: active_dl,
        active_folder_downloads: std::sync::Arc::new(std::sync::RwLock::new(
            std::collections::HashMap::new(),
        )),
        active_uploads: std::sync::Arc::new(std::sync::RwLock::new(
            std::collections::HashMap::new(),
        )),
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });
    app.pending_remove_host_folder_idx = Some(1);
    app.show_stop_server_confirm_dialog = true;
    let modal_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 700.0),
        )),
        ..Default::default()
    };
    let _ = run_test_ui(&ctx, modal_input.clone(), |ui| {
        app.render_stop_server_confirm_modal(ui.ctx());
    });
    let modal_out = run_test_ui(&ctx, modal_input, |ui| {
        app.render_stop_server_confirm_modal(ui.ctx());
    });
    let modal_texts = collect_rendered_texts(&modal_out);
    assert!(
        modal_texts.iter().any(|t| t == "Cancel (Keep File)"),
        "Expected 'Cancel (Keep File)' button label: {:?}",
        modal_texts
    );
    assert!(
        modal_texts.iter().any(|t| t.contains("from this file")),
        "Expected 'from this file' alert text: {:?}",
        modal_texts
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_gui_light_theme_browse_buttons_visible_and_no_horizontal_stretch() {
    let ctx = egui::Context::default();
    configure_readable_style(&ctx, false);
    let light = AppPalette::new(false);
    assert_ne!(
        ctx.global_style().visuals.widgets.inactive.weak_bg_fill,
        light.card_bg,
        "Light theme button fill must contrast with white card background"
    );

    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.client_connected = true;
    app.client_file_list = vec![
        FileEntry {
            name: "Extremely_Long_Shared_File_Name_To_Truncate_Cleanly_Without_Horizontal_Scroll_Bar_0001.bin".to_string(),
            is_dir: false,
            size: 10 * 1024 * 1024,
            modified_timestamp: 1700000000,
        },
    ];

    let find_download_btn_rect =
        |out: &egui::FullOutput| -> (egui::Rect, Option<egui::epaint::RectShape>) {
            fn find_text_rect(shape: &egui::epaint::Shape) -> Option<egui::Rect> {
                match shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == "Download" => {
                        Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    egui::epaint::Shape::Vec(v) => v.iter().find_map(find_text_rect),
                    _ => None,
                }
            }
            let text_rect = out
                .shapes
                .iter()
                .find_map(|c| find_text_rect(&c.shape))
                .expect("Missing Download button text");
            fn find_bg_rect(
                shape: &egui::epaint::Shape,
                center: egui::Pos2,
            ) -> Option<egui::epaint::RectShape> {
                match shape {
                    egui::epaint::Shape::Rect(r)
                        if r.rect.contains(center)
                            && r.fill != Color32::TRANSPARENT
                            && r.rect.width() >= 50.0
                            && r.rect.width() <= 140.0
                            && r.rect.height() >= 16.0
                            && r.rect.height() <= 44.0 =>
                    {
                        Some(r.clone())
                    }
                    egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| find_bg_rect(s, center)),
                    _ => None,
                }
            }
            let bg = out
                .shapes
                .iter()
                .find_map(|c| find_bg_rect(&c.shape, text_rect.center()));
            (text_rect, bg)
        };

    // 1. Wide browse_col_name_w on narrow 600px frame -> Action stays inside panel (< 600px), no horizontal overflow
    app.browse_col_name_w = 1000.0;
    let narrow_out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 600.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                app.render_client_browser_panel(ui);
            });
        },
    );
    let (dl_rect_narrow, dl_bg_narrow) = find_download_btn_rect(&narrow_out);
    assert!(
        dl_rect_narrow.right() <= 600.0,
        "Browse Action column ({}) must fit inside 600px viewport without horizontal scrollbar",
        dl_rect_narrow.right()
    );
    let dl_bg = dl_bg_narrow.expect("White-theme Download button must paint visible background");
    assert_ne!(
        dl_bg.fill, light.card_bg,
        "White-theme Download button fill must contrast with white card_bg"
    );
    assert!(
        dl_bg.stroke.width >= 1.0 && dl_bg.stroke.color != Color32::TRANSPARENT,
        "White-theme Download button must draw a visible border"
    );

    // 2. Large 1920px frame with default 260px Name width -> Action column must NOT auto-stretch to right side
    app.browse_col_name_w = 260.0;
    let huge_out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1920.0, 1080.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                app.render_client_browser_panel(ui);
            });
        },
    );
    let (dl_rect_huge, _) = find_download_btn_rect(&huge_out);
    assert!(
        dl_rect_huge.right() < 750.0,
        "Browse Action column ({}) must stay compact near Name column on wide screens",
        dl_rect_huge.right()
    );

    // 3. Full window at MIN_WINDOW_INNER_SIZE keeps Browse Download button visible inside viewport
    let min_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(MIN_WINDOW_INNER_SIZE[0], MIN_WINDOW_INNER_SIZE[1]),
        )),
        ..Default::default()
    };
    let _ = run_test_ui(&ctx, min_input.clone(), |ui| {
        app.render_main_left_rail(ui);
        app.render_client_view(ui);
    });
    let min_out = run_test_ui(&ctx, min_input, |ui| {
        app.render_main_left_rail(ui);
        app.render_client_view(ui);
    });
    let (dl_rect_min, _) = find_download_btn_rect(&min_out);
    assert!(
        dl_rect_min.right() <= MIN_WINDOW_INNER_SIZE[0],
        "Browse Download button ({}) must remain visible at minimum window width {}",
        dl_rect_min.right(),
        MIN_WINDOW_INNER_SIZE[0]
    );
}

#[test]
fn test_host_tab_has_no_outer_window_scrollbar() {
    let ctx = egui::Context::default();
    configure_readable_style(&ctx, false);
    let mut app = create_test_app();
    app.secret_confirmed = true;
    app.current_tab = AppTab::Host;
    app.host_folders.push(PathBuf::from("/tmp/share_a"));

    let min_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(MIN_WINDOW_INNER_SIZE[0], MIN_WINDOW_INNER_SIZE[1]),
        )),
        events: vec![egui::Event::PointerMoved(egui::pos2(
            MIN_WINDOW_INNER_SIZE[0] - 4.0,
            MIN_WINDOW_INNER_SIZE[1] * 0.5,
        ))],
        ..Default::default()
    };
    let mut central_bottom_y = 0.0_f32;
    let _ = run_test_ui(&ctx, min_input.clone(), |ui| {
        app.render_status_bar(ui);
        app.render_main_left_rail(ui);
        app.render_host_central_panel(ui);
    });
    let out = run_test_ui(&ctx, min_input, |ui| {
        app.render_status_bar(ui);
        app.render_main_left_rail(ui);
        app.render_host_central_panel(ui);
        central_bottom_y = ui.ctx().globally_used_rect().bottom();
    });

    fn find_tall_edge_bar(shape: &egui::epaint::Shape, win_w: f32) -> Option<egui::Rect> {
        match shape {
            egui::epaint::Shape::Rect(r)
                if r.rect.right() >= win_w - 16.0
                    && r.rect.width() <= 20.0
                    && r.rect.height() >= 300.0 =>
            {
                Some(r.rect)
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| find_tall_edge_bar(s, win_w)),
            _ => None,
        }
    }
    let edge_scrollbar = out
        .shapes
        .iter()
        .find_map(|c| find_tall_edge_bar(&c.shape, MIN_WINDOW_INNER_SIZE[0]));
    assert!(
        edge_scrollbar.is_none(),
        "Share Files page must not render a whole-window edge scrollbar: {:?}",
        edge_scrollbar
    );
    assert!(
        central_bottom_y <= MIN_WINDOW_INNER_SIZE[1] + 1.0,
        "Share Files page content bottom ({}) must fit inside window height ({})",
        central_bottom_y,
        MIN_WINDOW_INNER_SIZE[1]
    );
}
