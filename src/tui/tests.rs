use super::*;

#[test]
fn test_tui_render_and_navigation_in_test_mode() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    let mut buf = ScreenBuffer::new(110, 32);
    tui.render(&mut buf);
    let text = buf.to_plain_text();

    assert!(text.contains("LanShare TUI [TEST MODE]"));
    assert!(text.contains("•••••••••••••"));
    assert!(text.contains("[v] Show"));

    // Toggle [v] to reveal secret
    tui.handle_key(KeyEvent::Char('v'));
    let mut buf_v = ScreenBuffer::new(110, 32);
    tui.render(&mut buf_v);
    let text_v = buf_v.to_plain_text();
    assert!(text_v.contains("party-ring-42"));
    assert!(text_v.contains("[v] Hide"));

    // Initially no peer is selected even in test mode; peers are listed with [ ]
    assert!(!tui.client_connected);
    assert!(text_v.contains("[ ] 1. Alice-Laptop (Test Mode)"));
    assert!(text_v.contains("[ ] 2. Mock-Gaming-PC (Test Mode)"));
    assert!(text_v.contains("Press [p] (or ←/→) to select a computer above"));

    // First press of 'p' selects peer #1 (Alice-Laptop), second press selects peer #2 (Mock-Gaming-PC)
    tui.handle_key(KeyEvent::Char('p'));
    assert!(tui.client_connected);
    assert_eq!(tui.selected_peer_name, "Alice-Laptop (Test Mode)");

    tui.handle_key(KeyEvent::Char('p'));
    assert_eq!(tui.selected_peer_name, "Mock-Gaming-PC (Test Mode)");

    let mut buf_p = ScreenBuffer::new(110, 32);
    tui.render(&mut buf_p);
    let text_p = buf_p.to_plain_text();
    assert!(text_p.contains("[*] 2. Mock-Gaming-PC (Test Mode)"));
    assert!(text_p.contains("Games_Patches"));
    assert!(!text_p.contains("[Space/Ent]"));

    // Press Space to queue first item (Games_Patches folder)
    tui.handle_key(KeyEvent::Char(' '));
    assert_eq!(tui.download_queue.len(), 1);

    // Enter opens folders in Browse, and never queues a file for download
    let file_idx = tui
        .client_file_list
        .iter()
        .position(|e| !e.is_dir)
        .expect("mock host must list files");
    tui.selected_file_idx = file_idx;
    tui.handle_key(KeyEvent::Enter);
    assert_eq!(tui.download_queue.len(), 1);
    assert!(tui.client_current_path.is_empty());

    tui.selected_file_idx = 0; // Games_Patches folder
    tui.handle_key(KeyEvent::Enter);
    assert_eq!(tui.client_current_path, "Games_Patches");
    tui.handle_key(KeyEvent::Backspace);
    assert!(tui.client_current_path.is_empty());

    // Press '?' to open "How LanShare Works" modal
    tui.handle_key(KeyEvent::Char('?'));
    assert!(tui.show_how_it_works);
    let mut modal_buf = ScreenBuffer::new(110, 32);
    tui.render(&mut modal_buf);
    assert!(modal_buf.to_plain_text().contains("How LanShare Works"));

    // Close modal and switch to Host tab
    tui.handle_key(KeyEvent::Esc);
    assert!(!tui.show_how_it_works);
    tui.handle_key(KeyEvent::Tab);
    assert_eq!(tui.current_tab, TuiTab::Host);

    // Enter must not start or stop sharing on the Host tab
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.server_handle.is_none());
    assert!(tui.host_error.is_none());

    let mut host_buf = ScreenBuffer::new(110, 32);
    tui.render(&mut host_buf);
    let host_text = host_buf.to_plain_text();
    assert!(host_text.contains("Hosted folders are shared read-only on your LAN."));
    assert!(!host_text.contains("Auto-Stop Timer"));
    assert!(!host_text.contains("t:Timer"));
    assert!(host_text.contains("S:Start/Stop Sharing"));
}

#[test]
fn test_tui_secret_setup_screen_and_about_modal() {
    let mut tui = LanShareTui::new(false, None, Vec::new(), false);
    assert!(!tui.secret_confirmed);
    assert!(
        tui.ring_secret.is_empty(),
        "Ring secret should be empty by default on login screen"
    );
    assert_eq!(tui.secret_cursor_idx, 0);
    let mut buf = ScreenBuffer::new(100, 30);
    tui.render(&mut buf);
    let text = buf.to_plain_text();
    assert!(text.contains("Share-Ring Setup"));
    assert!(text.contains("Enter Share-Ring Secret"));
    assert!(text.contains("Join an existing ring by entering a secret others shared with you,"));
    assert!(text.contains("or create a new ring by typing a secret or pressing [Tab] for random."));
    assert!(text.contains("[Tab] Random Secret"));
    assert!(text.contains("[F2] Copy"));
    assert!(text.contains("[Ctrl+V / Shift+Ins] Paste (Replace)"));
    assert!(text.contains("[Ctrl+U] Clear"));

    // Press Tab to generate a random secret, then copy on login setup screen with F2, mouse click, Ctrl+Insert, Ctrl+Y
    tui.handle_key(KeyEvent::Tab);
    assert!(!tui.ring_secret.is_empty());
    let initial_secret = tui.ring_secret.clone();
    tui.handle_key(KeyEvent::F(2));
    assert_eq!(tui.ring_secret, initial_secret);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Share-Ring Secret copied to clipboard!"));

    tui.status_flash = None;
    tui.handle_key(KeyEvent::CtrlInsert);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Share-Ring Secret copied to clipboard!"));

    tui.status_flash = None;
    tui.handle_key(KeyEvent::CtrlY);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Share-Ring Secret copied to clipboard!"));

    tui.status_flash = None;
    let (btn_row, c_start, _) = tui
        .last_login_copy_bounds
        .expect("Login copy bounds must be recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: c_start,
        row: btn_row,
    });
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Share-Ring Secret copied to clipboard!"));

    // Ctrl+U clears the secret on login setup screen
    tui.handle_key(KeyEvent::CtrlU);
    assert!(tui.ring_secret.is_empty());
    assert_eq!(tui.secret_cursor_idx, 0);

    // Confirm with a valid secret (>= 10 chars)
    tui.ring_secret = "secret-123".to_string();
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.secret_confirmed);

    let mut buf2 = ScreenBuffer::new(100, 30);
    tui.render(&mut buf2);
    let text2 = buf2.to_plain_text();
    assert!(text2.contains("Browse LAN"));
    assert!(text2.contains("Share Files"));

    // Open About modal
    tui.handle_key(KeyEvent::Char('?'));
    assert!(tui.show_how_it_works);
    let mut modal_buf = ScreenBuffer::new(110, 32);
    tui.render(&mut modal_buf);
    let about_text = modal_buf.to_plain_text();
    assert!(about_text.contains("About LanShare"));
    assert!(about_text.contains("Jokke Heikkilä"));
    assert!(about_text.contains("github.com/jokkeheikkila/LanShare"));
    assert!(about_text.contains("github.com/jokkeheikkila/LanShare/releases"));

    // Clicking GitHub and Updates links in About modal opens them
    let (gh_row, gh_c0, _gh_c1) = tui
        .last_about_github_bounds
        .expect("GitHub link bounds recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: gh_c0 + 2,
        row: gh_row,
    });
    assert!(tui
        .status_flash
        .as_ref()
        .is_some_and(|(msg, _)| msg.contains("GitHub repository")));

    let (up_row, up_c0, _up_c1) = tui
        .last_about_updates_bounds
        .expect("Updates link bounds recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: up_c0 + 2,
        row: up_row,
    });
    assert!(tui
        .status_flash
        .as_ref()
        .is_some_and(|(msg, _)| msg.contains("GitHub Releases")));

    // Keyboard shortcut 'u' also triggers Updates link
    tui.status_flash = None;
    tui.handle_key(KeyEvent::Char('u'));
    assert!(tui
        .status_flash
        .as_ref()
        .is_some_and(|(msg, _)| msg.contains("GitHub Releases")));
}

#[test]
fn test_tui_add_folder_modal_resolving_and_typo_correction() {
    let mut tui = LanShareTui::new(
        false,
        Some("secret-test-ring".to_string()),
        Vec::new(),
        false,
    );
    tui.current_tab = TuiTab::Host;

    // Press 'a' to open Add Folder modal
    tui.handle_key(KeyEvent::Char('a'));
    assert!(tui.active_prompt.is_some());
    let prompt = tui.active_prompt.as_ref().unwrap();
    assert_eq!(prompt.kind, InputPromptKind::AddHostFolder);

    // Type a path with a typo that does not exist
    for c in "/nonexistent/typo_dir_12345".chars() {
        tui.handle_key(KeyEvent::Char(c));
    }

    // Render modal: live resolving should detect it cannot resolve the path
    let mut buf = ScreenBuffer::new(100, 30);
    tui.render(&mut buf);
    let plain = buf.to_plain_text();
    assert!(plain.contains("Cannot resolve path"));

    // Press Enter: Window should NOT hide! It must stay open for typo correction.
    tui.handle_key(KeyEvent::Enter);
    assert!(
        tui.active_prompt.is_some(),
        "Modal window must remain open on resolution error"
    );
    assert!(
        tui.active_prompt.as_ref().unwrap().error.is_some(),
        "Error must be populated inside the modal prompt"
    );

    // Verify the rendered modal still displays the error in the window
    let mut buf2 = ScreenBuffer::new(100, 30);
    tui.render(&mut buf2);
    let plain2 = buf2.to_plain_text();
    assert!(plain2.contains("Cannot resolve path"));
    assert!(plain2.contains("/nonexistent/typo_dir_12345"));
    assert!(plain2.contains("[F2] Copy  [Ctrl+V/Shift+Ins] Paste"));

    // Correct the typo using Ctrl+U to clear and type a valid path
    tui.handle_key(KeyEvent::CtrlU);
    assert!(tui.active_prompt.as_ref().unwrap().value.is_empty());

    let base = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("target");
    let valid_test_dir = base.join(format!("lanshare_tui_test_dir_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&valid_test_dir);
    let valid_str = valid_test_dir.to_string_lossy().to_string();

    for c in valid_str.chars() {
        tui.handle_key(KeyEvent::Char(c));
    }

    // Render modal: live resolving should show "Resolves to:"
    let mut buf3 = ScreenBuffer::new(100, 30);
    tui.render(&mut buf3);
    let plain3 = buf3.to_plain_text();
    assert!(plain3.contains("Resolves to:"));

    // Press Enter: now it succeeds, modal closes, and folder is added!
    tui.handle_key(KeyEvent::Enter);
    assert!(
        tui.active_prompt.is_none(),
        "Modal window should close upon successful add"
    );
    assert_eq!(tui.host_folders.len(), 1);

    let _ = std::fs::remove_dir_all(&valid_test_dir);
}

#[test]
fn test_tui_cursor_navigation_and_editing_in_prompt() {
    let mut prompt = InputPrompt::new(
        InputPromptKind::AddHostFolder,
        "Add Folder".to_string(),
        "Hint".to_string(),
        "hello".to_string(),
    );
    assert_eq!(prompt.cursor_idx, 5);

    // Move left twice -> cursor at 3 (under second 'l')
    prompt.move_left();
    prompt.move_left();
    assert_eq!(prompt.cursor_idx, 3);

    // Insert character 'X' -> "helXlo", cursor at 4
    prompt.insert_char('X');
    assert_eq!(prompt.value, "helXlo");
    assert_eq!(prompt.cursor_idx, 4);

    // Move right once -> cursor at 5
    prompt.move_right();
    assert_eq!(prompt.cursor_idx, 5);

    // Move home -> cursor at 0
    prompt.move_home();
    assert_eq!(prompt.cursor_idx, 0);

    // Insert string (paste) at start
    prompt.insert_str("start-");
    assert_eq!(prompt.value, "start-helXlo");
    assert_eq!(prompt.cursor_idx, 6);

    // Delete current char ('h')
    prompt.delete_current();
    assert_eq!(prompt.value, "start-elXlo");
    assert_eq!(prompt.cursor_idx, 6);

    // Backspace deletes '-'
    prompt.delete_backspace();
    assert_eq!(prompt.value, "startelXlo");
    assert_eq!(prompt.cursor_idx, 5);

    // Move end
    prompt.move_end();
    assert_eq!(prompt.cursor_idx, prompt.value.chars().count());
}

#[test]
fn test_tui_secret_dialog_cursor_and_paste() {
    let mut tui = LanShareTui::new(false, None, Vec::new(), false);
    tui.ring_secret = "secret".to_string();
    tui.secret_cursor_idx = 6;

    // Move left 3 times
    tui.handle_key(KeyEvent::Left);
    tui.handle_key(KeyEvent::Left);
    tui.handle_key(KeyEvent::Left);
    assert_eq!(tui.secret_cursor_idx, 3);

    // Type '1'
    tui.handle_key(KeyEvent::Char('1'));
    assert_eq!(tui.ring_secret, "sec1ret");
    assert_eq!(tui.secret_cursor_idx, 4);

    // Paste replaces existing secret text cleanly and moves cursor to end
    tui.handle_key(KeyEvent::Paste("new-pasted-secret".to_string()));
    assert_eq!(tui.ring_secret, "new-pasted-secret");
    assert_eq!(tui.secret_cursor_idx, "new-pasted-secret".chars().count());

    // Move Home
    tui.handle_key(KeyEvent::Home);
    assert_eq!(tui.secret_cursor_idx, 0);

    // Move End
    tui.handle_key(KeyEvent::End);
    assert_eq!(tui.secret_cursor_idx, tui.ring_secret.chars().count());
}

#[test]
fn test_parse_key_bytes_paste_and_arrows() {
    // Arrow keys
    assert_eq!(parse_key_bytes(b"\x1b[D"), Some(KeyEvent::Left));
    assert_eq!(parse_key_bytes(b"\x1b[C"), Some(KeyEvent::Right));
    assert_eq!(parse_key_bytes(b"\x1b[H"), Some(KeyEvent::Home));
    assert_eq!(parse_key_bytes(b"\x1b[F"), Some(KeyEvent::End));

    // Function keys F1-F5 (SS3, xterm CSI tilde, Kitty CSI P/Q/R/S) and legacy Insert combos
    assert_eq!(parse_key_bytes(b"\x1bOP"), Some(KeyEvent::F(1)));
    assert_eq!(parse_key_bytes(b"\x1b[11~"), Some(KeyEvent::F(1)));
    assert_eq!(parse_key_bytes(b"\x1b[1P"), Some(KeyEvent::F(1)));
    assert_eq!(parse_key_bytes(b"\x1bOQ"), Some(KeyEvent::F(2)));
    assert_eq!(parse_key_bytes(b"\x1b[12~"), Some(KeyEvent::F(2)));
    assert_eq!(parse_key_bytes(b"\x1b[1Q"), Some(KeyEvent::F(2)));
    assert_eq!(parse_key_bytes(b"\x1bOR"), Some(KeyEvent::F(3)));
    assert_eq!(parse_key_bytes(b"\x1b[13~"), Some(KeyEvent::F(3)));
    assert_eq!(parse_key_bytes(b"\x1b[1R"), Some(KeyEvent::F(3)));
    assert_eq!(parse_key_bytes(b"\x1bOS"), Some(KeyEvent::F(4)));
    assert_eq!(parse_key_bytes(b"\x1b[14~"), Some(KeyEvent::F(4)));
    assert_eq!(parse_key_bytes(b"\x1b[1S"), Some(KeyEvent::F(4)));
    assert_eq!(parse_key_bytes(b"\x1b[15~"), Some(KeyEvent::F(5)));
    assert_eq!(parse_key_bytes(b"\x1b[2;5~"), Some(KeyEvent::CtrlInsert));
    assert_eq!(parse_key_bytes(b"\x1b[2;6~"), Some(KeyEvent::CtrlInsert));
    assert_eq!(parse_key_bytes(b"\x1b[2^"), Some(KeyEvent::CtrlInsert));
    assert_eq!(
        parse_key_bytes(b"\x1b[57348;5u"),
        Some(KeyEvent::CtrlInsert)
    );
    assert_eq!(parse_key_bytes(b"\x1b[2;2~"), Some(KeyEvent::ShiftInsert));
    assert_eq!(parse_key_bytes(b"\x1b[2~"), Some(KeyEvent::ShiftInsert));
    assert_eq!(parse_key_bytes(b"\x1b[2$"), Some(KeyEvent::ShiftInsert));
    assert_eq!(parse_key_bytes(&[22]), Some(KeyEvent::CtrlV));
    assert_eq!(parse_key_bytes(&[25]), Some(KeyEvent::CtrlY));

    // Bracketed paste
    let bracketed = b"\x1b[200~my_shared_folder_path\x1b[201~";
    assert_eq!(
        parse_key_bytes(bracketed),
        Some(KeyEvent::Paste("my_shared_folder_path".to_string()))
    );

    // Fast typing multiple bytes in a single read produces individual Char events (not Paste)
    let fast_typed = b"192.168";
    assert_eq!(
        parse_key_events(fast_typed),
        vec![
            KeyEvent::Char('1'),
            KeyEvent::Char('9'),
            KeyEvent::Char('2'),
            KeyEvent::Char('.'),
            KeyEvent::Char('1'),
            KeyEvent::Char('6'),
            KeyEvent::Char('8'),
        ]
    );

    // Chained arrows + characters in a single buffer parse individually in order
    assert_eq!(
        parse_key_events(b"\x1b[D\x1b[Cab"),
        vec![
            KeyEvent::Left,
            KeyEvent::Right,
            KeyEvent::Char('a'),
            KeyEvent::Char('b'),
        ]
    );
}

#[test]
fn test_tui_quit_confirmation_when_hosting_or_downloading() {
    use crate::server::{ServerHandle, SharedFolderRegistry};
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc;

    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);

    // 1. Initially without hosting, pressing 'q' quits immediately
    tui.handle_key(KeyEvent::Char('q'));
    assert!(tui.should_quit);

    // Reset
    tui.should_quit = false;

    // 2. Mock active ServerHandle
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
    tui.server_handle = Some(handle);

    // Pressing 'q' while hosting is active does NOT quit immediately
    tui.handle_key(KeyEvent::Char('q'));
    assert!(!tui.should_quit);
    assert!(tui.quit_confirmed);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("hosting is active"));

    // Pressing another key resets confirmation
    tui.handle_key(KeyEvent::Char('1'));
    assert!(!tui.quit_confirmed);

    // 3. Now simulate active peer download
    active_downloads.store(1, std::sync::atomic::Ordering::SeqCst);
    tui.handle_key(KeyEvent::Char('q'));
    assert!(!tui.should_quit);
    assert!(tui.quit_confirmed);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("CRITICAL: Peer downloading"));

    // Pressing 'q' again confirms and quits
    tui.handle_key(KeyEvent::Char('q'));
    assert!(tui.should_quit);

    // 4. Client download only (no hosting active)
    tui.server_handle = None;
    tui.should_quit = false;
    tui.quit_confirmed = false;
    assert!(!tui.needs_close_confirmation());

    tui.active_progress = Some(crate::client::TransferProgress {
        selected_target: "downloads".to_string(),
        file_name: "test.iso".to_string(),
        bytes_done: 100,
        bytes_total: 1000,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });
    assert!(tui.has_active_client_downloads());
    assert!(tui.needs_close_confirmation());

    // Pressing 'q' does not quit immediately, warns about downloads
    tui.handle_key(KeyEvent::Char('q'));
    assert!(!tui.should_quit);
    assert!(tui.quit_confirmed);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("File downloads currently in progress"));

    // Pressing another key resets confirmation
    tui.handle_key(KeyEvent::Char('m'));
    assert!(!tui.quit_confirmed);

    // Pressing 'q' again warns, next 'q' confirms and quits
    tui.handle_key(KeyEvent::Char('q'));
    assert!(tui.quit_confirmed);
    assert!(!tui.should_quit);
    tui.handle_key(KeyEvent::Char('q'));
    assert!(tui.should_quit);
}

#[test]
fn test_tui_stop_server_confirmation_and_clean_ip_display() {
    use crate::server::{ServerHandle, SharedFolderRegistry};
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc;

    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.current_tab = TuiTab::Host;

    // Before sharing starts, Host IP and [Y] Copy IP still render and copy cleanly
    tui.local_ips = vec!["192.168.1.100".to_string()];
    let mut stopped_buf = ScreenBuffer::new(110, 32);
    tui.render(&mut stopped_buf);
    let stopped_text = stopped_buf.to_plain_text();
    assert!(stopped_text.contains("Host IP: 192.168.1.100"));
    assert!(stopped_text.contains("[Y] Copy IP"));
    tui.handle_key(KeyEvent::Char('Y'));
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Host IP copied to clipboard!"));

    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_downloads = Arc::new(AtomicUsize::new(0));
    let handle = ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.100".to_string(),
        all_ips: vec![
            "192.168.1.100".to_string(),
            "10.0.0.1".to_string(),
            "100.64.0.1".to_string(),
        ],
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
    tui.server_handle = Some(handle);

    // Render host tab: verifies only local_ip is shown, NOT extra all_ips (VPN/virtual IPs)
    let mut buf = ScreenBuffer::new(110, 32);
    tui.render(&mut buf);
    let host_text = buf.to_plain_text();
    assert!(host_text.contains("Host IP: 192.168.1.100"));
    assert!(!host_text.contains("10.0.0.1"));
    assert!(!host_text.contains("100.64.0.1"));

    // Simulate active download
    active_downloads.store(1, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(tui.active_server_downloads(), 1);

    // Press 'S' to stop sharing: requires confirmation because of active download
    tui.handle_key(KeyEvent::Char('S'));
    assert!(tui.server_handle.is_some());
    assert!(tui.stop_server_confirmed);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("CRITICAL: Peer is downloading"));

    // Verify host tab UI shows the alert
    let mut alert_buf = ScreenBuffer::new(110, 32);
    tui.render(&mut alert_buf);
    let alert_text = alert_buf.to_plain_text();
    assert!(alert_text.contains("ALERT: Someone is downloading"));
    assert!(alert_text.contains("ABORT transfer & STOP sharing"));

    // Press another key resets confirmation
    tui.handle_key(KeyEvent::Char('a'));
    assert!(!tui.stop_server_confirmed);
    tui.active_prompt = None; // Dismiss add folder prompt

    // Enter must not stop sharing; confirm with 'S' instead
    tui.handle_key(KeyEvent::Enter);
    assert!(!tui.stop_server_confirmed);
    assert!(tui.server_handle.is_some());

    // Re-trigger confirmation and confirm with 'S'
    tui.handle_key(KeyEvent::Char('S'));
    assert!(tui.stop_server_confirmed);
    tui.handle_key(KeyEvent::Char('S'));
    assert!(!tui.stop_server_confirmed);
    assert!(tui.server_handle.is_none());
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Aborted peer transfer"));
}

#[test]
fn test_tui_accordion_sections_scrolling_and_mouse() {
    // 1. Mouse parsing
    assert_eq!(
        parse_key_bytes(b"\x1b[<64;20;10M"),
        Some(KeyEvent::ScrollUp)
    );
    assert_eq!(
        parse_key_bytes(b"\x1b[<65;20;10M"),
        Some(KeyEvent::ScrollDown)
    );
    assert_eq!(
        parse_key_bytes(b"\x1b[<0;15;6M"),
        Some(KeyEvent::MouseClick { col: 14, row: 5 })
    );
    assert_eq!(parse_key_bytes(b"\x1b[<0;15;6m"), None);

    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    assert_eq!(tui.client_section, ClientSection::Browse);
    // Select a peer so Browse has files to scroll
    tui.handle_key(KeyEvent::Char('p'));
    tui.handle_key(KeyEvent::Char('p'));

    // Render Browse section expanded
    let mut buf = ScreenBuffer::new(100, 30);
    tui.render(&mut buf);
    let text1 = buf.to_plain_text();
    assert!(text1.contains("▼ Remote Files"));
    assert!(text1.contains("▶ [d] Downloads:"));
    assert!(text1.contains("▶ [l] Activity Log:"));

    // Mouse scroll in Browse section moves selected_file_idx
    assert_eq!(tui.selected_file_idx, 0);
    tui.handle_key(KeyEvent::ScrollDown);
    assert_eq!(tui.selected_file_idx, 1);
    tui.handle_key(KeyEvent::ScrollUp);
    assert_eq!(tui.selected_file_idx, 0);

    // Press 'd' to open Downloads section
    tui.handle_key(KeyEvent::Char('d'));
    assert_eq!(tui.client_section, ClientSection::Downloads);

    let mut buf2 = ScreenBuffer::new(100, 30);
    tui.render(&mut buf2);
    let text2 = buf2.to_plain_text();
    assert!(text2.contains("▶ [b] Remote Files:"));
    assert!(text2.contains("▼ Download Queue"));
    assert!(text2.contains("▶ [l] Activity Log:"));

    // Press 'Esc' returns to Browse
    tui.handle_key(KeyEvent::Esc);
    assert_eq!(tui.client_section, ClientSection::Browse);
    assert!(!tui.should_quit);

    // Press 'l' opens Logs section
    tui.handle_key(KeyEvent::Char('l'));
    assert_eq!(tui.client_section, ClientSection::Logs);

    let mut buf3 = ScreenBuffer::new(100, 30);
    tui.render(&mut buf3);
    let text3 = buf3.to_plain_text();
    assert!(text3.contains("▶ [b] Remote Files:"));
    assert!(text3.contains("▶ [d] Downloads:"));
    assert!(text3.contains("▼ Client Activity Log"));

    // Mouse scroll in Logs section adjusts log_scroll_offset
    assert_eq!(tui.log_scroll_offset, 0);
    tui.handle_key(KeyEvent::ScrollUp);
    assert_eq!(tui.log_scroll_offset, 1);
    tui.handle_key(KeyEvent::ScrollDown);
    assert_eq!(tui.log_scroll_offset, 0);

    // Press 'b' returns to Browse
    tui.handle_key(KeyEvent::Char('b'));
    assert_eq!(tui.client_section, ClientSection::Browse);

    // Mouse click on collapsed header expands it
    let dl_y = tui
        .last_downloads_header_y
        .expect("Downloads header Y must be recorded");
    tui.handle_key(KeyEvent::MouseClick { col: 5, row: dl_y });
    assert_eq!(tui.client_section, ClientSection::Downloads);

    // Return to browse
    tui.handle_key(KeyEvent::Esc);
    assert_eq!(tui.client_section, ClientSection::Browse);

    // Click on bottom border (dl_y + 1) of collapsed Downloads frame also expands it
    tui.handle_key(KeyEvent::MouseClick {
        col: 10,
        row: dl_y + 1,
    });
    assert_eq!(tui.client_section, ClientSection::Downloads);

    let log_y = tui
        .last_logs_header_y
        .expect("Logs header Y must be recorded");
    tui.handle_key(KeyEvent::MouseClick { col: 5, row: log_y });
    assert_eq!(tui.client_section, ClientSection::Logs);

    let browse_y = tui
        .last_browse_header_y
        .expect("Browse header Y must be recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: 5,
        row: browse_y,
    });
    assert_eq!(tui.client_section, ClientSection::Browse);
}

#[test]
fn test_tui_host_tab_logs_minimize_maximize_and_scroll() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.current_tab = TuiTab::Host;
    for i in 1..=30 {
        tui.server_logs.push_back(ServerLogEvent {
            timestamp: format!("12:00:{:02}", i),
            message: format!("Server event #{}", i),
            is_error: false,
        });
    }

    // Default: Folders maximized, Activity Log minimized summary visible at bottom
    let mut buf = ScreenBuffer::new(110, 32);
    tui.render(&mut buf);
    let text1 = buf.to_plain_text();
    assert!(text1.contains("▼ Folders to Share on LAN"));
    assert!(text1.contains("▶ [l] Activity Log:"));
    assert!(!tui.show_server_logs);

    // Press 'l' to maximize Server Activity Log (Folders minimizes)
    tui.handle_key(KeyEvent::Char('l'));
    assert!(tui.show_server_logs);
    let mut buf2 = ScreenBuffer::new(110, 32);
    tui.render(&mut buf2);
    let text2 = buf2.to_plain_text();
    assert!(text2.contains("▶ [l/f] Folders to Share:"));
    assert!(text2.contains("▼ Server Activity Log"));

    // Scroll server logs up/down with wheel or arrows
    assert_eq!(tui.server_log_scroll_offset, 0);
    tui.handle_key(KeyEvent::ScrollUp);
    assert_eq!(tui.server_log_scroll_offset, 1);
    tui.handle_key(KeyEvent::ScrollDown);
    assert_eq!(tui.server_log_scroll_offset, 0);

    // Mouse click on collapsed Folders header collapses logs back
    let (folders_start, _) = tui
        .last_host_folders_header_range
        .expect("Host folders header range must be recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: 5,
        row: folders_start,
    });
    assert!(!tui.show_server_logs);

    // Mouse click on collapsed Activity Log header expands logs again
    let (logs_start, _) = tui
        .last_host_logs_header_range
        .expect("Host logs header range must be recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: 5,
        row: logs_start,
    });
    assert!(tui.show_server_logs);

    // Enter must NOT toggle sharing while server logs are expanded; 'S' toggles it
    assert!(tui.host_error.is_none());
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.host_error.is_none());
    tui.handle_key(KeyEvent::Char('S'));
    assert!(tui.host_error.is_some());
    tui.host_error = None;

    // Esc collapses logs back to Folders without quitting
    tui.handle_key(KeyEvent::Esc);
    assert!(!tui.show_server_logs);
    assert!(!tui.should_quit);
}

#[test]
fn test_hosts_sorted_alphabetically() {
    let mut tui = LanShareTui::new(false, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.discovered_peers = vec![
        DiscoveredPeer {
            host_name: "Zebra-PC".to_string(),
            ip: "192.168.1.50".to_string(),
            port: 22222,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "Apple-MacBook".to_string(),
            ip: "192.168.1.20".to_string(),
            port: 22222,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "bravo-desktop".to_string(),
            ip: "192.168.1.30".to_string(),
            port: 22222,
            last_seen: Instant::now(),
        },
    ];

    let mut buf = ScreenBuffer::new(100, 30);
    tui.render(&mut buf);
    let text = buf.to_plain_text();

    // Verifies order: Apple-MacBook -> bravo-desktop -> Zebra-PC
    let apple_pos = text
        .find("Apple-MacBook")
        .expect("Apple-MacBook must be listed");
    let bravo_pos = text
        .find("bravo-desktop")
        .expect("bravo-desktop must be listed");
    let zebra_pos = text.find("Zebra-PC").expect("Zebra-PC must be listed");

    assert!(apple_pos < bravo_pos);
    assert!(bravo_pos < zebra_pos);
}

#[test]
fn test_tui_download_queue_estimates() {
    let mut tui = LanShareTui::new(false, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.active_progress = Some(TransferProgress {
        selected_target: "Downloads".to_string(),
        file_name: "test.iso".to_string(),
        bytes_done: 50 * 1024 * 1024,
        bytes_total: 100 * 1024 * 1024,
        speed_mbps: 5.0, // 5 MB/s -> 50 MB remaining / 5 MB/s = 10s
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    });

    tui.download_queue.push_back(QueuedDownloadItem {
        id: 1,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "party-ring-42".to_string(),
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

    // 300 MB pending item -> at 5 MB/s = 60s -> 1m
    tui.download_queue.push_back(QueuedDownloadItem {
        id: 2,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "party-ring-42".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: "big_data.tar".to_string(),
            is_dir: false,
            size: 300 * 1024 * 1024,
            modified_timestamp: 0,
        },
        remote_subpath: "big_data.tar".to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status: QueueItemStatus::Pending,
        started_at: None,
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(300 * 1024 * 1024),
    });

    // 40 MB completed item that took 45s
    tui.download_queue.push_back(QueuedDownloadItem {
        id: 3,
        peer_name: "Host-A".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.10".to_string(),
            port: 22222,
            password: "party-ring-42".to_string(),
            peer_name: None,
        },
        is_mock: false,
        entry: FileEntry {
            name: "finished_docs.pdf".to_string(),
            is_dir: false,
            size: 40 * 1024 * 1024,
            modified_timestamp: 0,
        },
        remote_subpath: "finished_docs.pdf".to_string(),
        local_dest_dir: PathBuf::from("/tmp"),
        status: QueueItemStatus::Completed,
        started_at: None,
        elapsed_duration: Some(Duration::from_secs(45)),
        completed_at: Some(Local::now()),
        total_bytes: Some(40 * 1024 * 1024),
    });

    // 1. Expanded view: check queue title has Total ETA and rows have item estimates & elapsed time
    tui.client_section = ClientSection::Downloads;
    let mut buf = ScreenBuffer::new(120, 30);
    tui.render(&mut buf);
    let text = buf.to_plain_text();

    assert!(text.contains("Total ETA:"));
    assert!(text.contains("ETA: 10s"));
    assert!(text.contains("ETA: 1m"));
    assert!(text.contains("took 45s"));
    let now_h = Local::now().format("%H:");
    assert!(
        text.contains(&now_h),
        "Done item in TUI must contain finished timestamp"
    );

    let active_pos = text.find("[ACTIVE]").expect("Active item must be present");
    let pending_pos = text
        .find("[PENDING]")
        .expect("Pending item must be present");
    let done_pos = text.find("[DONE]").expect("Done item must be present");
    assert!(
        active_pos < pending_pos,
        "Active item must be listed before Pending"
    );
    assert!(
        pending_pos < done_pos,
        "Pending item must be listed before Done"
    );

    // 2. Collapsed view: check summary line contains active ETA and Total ETA
    tui.client_section = ClientSection::Browse;
    let mut buf2 = ScreenBuffer::new(120, 30);
    tui.render(&mut buf2);
    let text2 = buf2.to_plain_text();

    assert!(text2.contains("ETA: 10s"));
    assert!(text2.contains("Total:"));

    // 3. Expanded view: changing ETA/file index/folder size does not shift filenames horizontally
    tui.client_section = ClientSection::Downloads;
    tui.download_queue[1].entry.is_dir = true;
    tui.download_queue[1].total_bytes = Some(250 * 1024 * 1024 * 1024);
    tui.active_progress.as_mut().unwrap().current_file = 1;
    tui.active_progress.as_mut().unwrap().total_files = 120;
    tui.active_progress.as_mut().unwrap().speed_mbps = 5.0;
    let mut buf_a = ScreenBuffer::new(140, 30);
    tui.render(&mut buf_a);
    let text_a = buf_a.to_plain_text();

    tui.active_progress.as_mut().unwrap().current_file = 115;
    tui.active_progress.as_mut().unwrap().speed_mbps = 120.0;
    let mut buf_b = ScreenBuffer::new(140, 30);
    tui.render(&mut buf_b);
    let text_b = buf_b.to_plain_text();

    let pending_line_a = text_a
        .lines()
        .find(|l| l.contains("big_data.tar"))
        .expect("Pending row missing in frame A");
    let pending_line_b = text_b
        .lines()
        .find(|l| l.contains("big_data.tar"))
        .expect("Pending row missing in frame B");
    let done_line_a = text_a
        .lines()
        .find(|l| l.contains("finished_docs.pdf"))
        .expect("Done row missing in frame A");
    let char_col = |line: &str, needle: &str| {
        line.find(needle)
            .map(|byte_idx| line[..byte_idx].chars().count())
    };
    assert_eq!(
        char_col(pending_line_a, "big_data.tar"),
        char_col(pending_line_b, "big_data.tar"),
        "Large folder queue filename column must stay aligned when ETA changes: '{pending_line_a}' vs '{pending_line_b}'"
    );
    assert_eq!(
        char_col(pending_line_a, "|"),
        char_col(done_line_a, "|"),
        "Pending and Done queue '|' separator must stay aligned: '{pending_line_a}' vs '{done_line_a}'"
    );

    let active_line_a = text_a
        .lines()
        .find(|l| l.contains("File ("))
        .expect("Active line missing in frame A");
    let active_line_b = text_b
        .lines()
        .find(|l| l.contains("File ("))
        .expect("Active line missing in frame B");
    assert_eq!(
        char_col(active_line_a, "— test.iso"),
        char_col(active_line_b, "— test.iso"),
        "Active download filename position must not shift when speed/ETA/file-index change: '{active_line_a}' vs '{active_line_b}'"
    );
}

#[test]
fn test_tui_secret_change_disabled_when_hosting_or_downloading() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);

    // 1. Idle: 'e' opens prompt, 'r' randomizes
    assert!(tui.can_change_secret());
    tui.handle_key(KeyEvent::Char('e'));
    assert!(tui.active_prompt.is_some());
    assert_eq!(
        tui.active_prompt.as_ref().unwrap().kind,
        InputPromptKind::EditSecret
    );
    tui.active_prompt = None;

    let original_secret = tui.ring_secret.clone();
    tui.handle_key(KeyEvent::Char('r'));
    assert_ne!(tui.ring_secret, original_secret);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Generated new random"));

    // 2. Active client download: 'e' and 'r' are blocked
    tui.active_queue_id = Some(99);
    assert!(tui.has_active_client_downloads());
    assert!(!tui.can_change_secret());

    let cur_secret = tui.ring_secret.clone();
    tui.handle_key(KeyEvent::Char('e'));
    assert!(tui.active_prompt.is_none());
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Wait for downloads to finish"));

    tui.handle_key(KeyEvent::Char('r'));
    assert_eq!(tui.ring_secret, cur_secret);
    assert!(tui
        .status_flash
        .as_ref()
        .unwrap()
        .0
        .contains("Wait for downloads to finish"));

    tui.active_queue_id = None;
    assert!(tui.can_change_secret());
}

#[test]
fn test_tui_connection_loss_preserves_view_and_blocks_navigation() {
    let mut tui = LanShareTui::new(false, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.client_connected = true;
    tui.client_ip = "192.168.1.44".to_string();
    tui.selected_peer_name = "Studio-PC".to_string();
    tui.client_current_path = "Projects".to_string();
    tui.client_file_list = vec![
        FileEntry {
            name: "SubFolder".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 1700000000,
        },
        FileEntry {
            name: "clip.mov".to_string(),
            is_dir: false,
            size: 512,
            modified_timestamp: 1700000000,
        },
    ];

    // Scan completes without Studio-PC
    let (scan_tx, scan_rx) = std::sync::mpsc::channel();
    scan_tx.send(Vec::new()).unwrap();
    tui.scan_rx = Some(scan_rx);
    tui.poll_channels();

    assert!(tui.client_connection_lost);
    assert!(tui.client_error.is_some());
    assert_eq!(tui.client_current_path, "Projects");
    assert_eq!(tui.client_file_list.len(), 2);

    // Folder navigation must not append path and must keep error
    tui.clear_errors();
    tui.navigate_into("SubFolder");
    assert_eq!(tui.client_current_path, "Projects");
    assert!(tui.client_error.is_some());

    // Enqueue download must be blocked
    tui.clear_errors();
    let entry = tui.client_file_list[1].clone();
    tui.enqueue_download(entry);
    assert!(tui.download_queue.is_empty());
    assert!(tui.client_error.is_some());

    // Rendered TUI keeps Remote Files view visible with HOST UNAVAILABLE banner
    let mut buf = ScreenBuffer::new(120, 30);
    tui.render(&mut buf);
    let text = buf.to_plain_text();
    assert!(text.contains("HOST UNAVAILABLE"));
    assert!(text.contains("SubFolder"));
    assert!(text.contains("clip.mov"));
}

#[test]
fn test_tui_fast_typing_preserves_direct_ip_and_secret() {
    // 1. Secret setup screen fast typing (multi-byte bursts must append, not clear)
    let mut tui = LanShareTui::new(true, None, Vec::new(), false);
    assert!(!tui.secret_confirmed);
    tui.handle_key(KeyEvent::CtrlU);
    for chunk in [b"party" as &[u8], b"-ring-", b"2026"] {
        for ev in parse_key_events(chunk) {
            tui.handle_key(ev);
        }
    }
    assert_eq!(tui.ring_secret, "party-ring-2026");

    // Enter main screen and open Direct IP modal
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.secret_confirmed);
    tui.handle_key(KeyEvent::Char('i'));
    assert!(matches!(
        tui.active_prompt,
        Some(InputPrompt {
            kind: InputPromptKind::DirectIp,
            ..
        })
    ));

    // 2. Direct IP fast typing (multi-byte bursts + backspace must edit cleanly, not clear)
    for chunk in [b"192.1" as &[u8], b"68.1.", b"49\x7f2"] {
        for ev in parse_key_events(chunk) {
            tui.handle_key(ev);
        }
    }
    let prompt = tui.active_prompt.as_ref().unwrap();
    assert_eq!(prompt.value, "192.168.1.42");
}

#[test]
fn test_tui_client_error_renders_in_computers_panel_and_no_browse_collapse() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.client_error = Some("Connection refused by 192.168.1.42".to_string());

    let mut buf = ScreenBuffer::new(120, 30);
    tui.render(&mut buf);
    let text = buf.to_plain_text();

    // No non-functional [b] Collapse hint in expanded Remote Files header
    assert!(text.contains("▼ Remote Files"));
    assert!(!text.contains("[b] Collapse"));

    // Connection error renders above Remote Files (inside Computers on LAN)
    let err_pos = text
        .find("[!] Connection refused by 192.168.1.42")
        .expect("client_error should be rendered");
    let remote_pos = text
        .find("▼ Remote Files")
        .expect("Remote Files header should be rendered");
    assert!(
        err_pos < remote_pos,
        "connection error must appear inside Computers on LAN above Remote Files"
    );
}

#[test]
fn test_tui_active_uploads_nav_badges_and_large_gb_formatting() {
    use crate::server::SharedFolderRegistry;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc;

    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.secret_confirmed = true;
    tui.current_tab = TuiTab::Host;

    let folder = std::env::temp_dir().join("lanshare_tui_upload_test_dir");
    let _ = std::fs::create_dir_all(&folder);
    tui.host_folders = vec![folder.clone()];

    let (stop_tx, _stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, _log_rx) = tokio::sync::mpsc::unbounded_channel();
    let active_downloads = Arc::new(AtomicUsize::new(1));
    let active_uploads = Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));
    // 1.50 GiB sent of 2.00 GiB total (distinct decimal GB values, not "2 GB / 2 GB")
    let sent_bytes: u64 = 1610612736;
    let total_bytes: u64 = 2147483648;
    active_uploads.write().unwrap().insert(
        1,
        crate::server::ActiveUploadInfo {
            id: 1,
            peer: "192.168.1.77".to_string(),
            folder_root: folder.clone(),
            file_name: "backup.tar".to_string(),
            bytes_sent: sent_bytes,
            total_size: total_bytes,
            speed_mbps: 100.0,
            started_at: Instant::now(),
        },
    );
    tui.server_handle = Some(ServerHandle {
        is_running: Arc::new(AtomicBool::new(true)),
        local_ip: "192.168.1.10".to_string(),
        all_ips: vec!["192.168.1.10".to_string()],
        port: 4433,
        password: "party-ring-42".to_string(),
        stop_sender: stop_tx,
        shared_folders: Arc::new(std::sync::RwLock::new(vec![folder.clone()])),
        duration_hours: None,
        registry: Arc::new(std::sync::RwLock::new(SharedFolderRegistry::new(vec![
            folder.clone(),
        ]))),
        log_tx,
        active_downloads,
        active_folder_downloads: Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
        active_uploads,
        registry_notify_tx: tokio::sync::watch::channel(0u64).0,
    });

    // Also add an active client download to exercise both tab indicators
    tui.download_queue.push_back(QueuedDownloadItem {
        id: 10,
        peer_name: "Peer-1".to_string(),
        conn_ctx: ConnectionContext {
            ip: "192.168.1.20".to_string(),
            port: 4433,
            password: "party-ring-42".to_string(),
            peer_name: Some("Peer-1".to_string()),
        },
        is_mock: true,
        entry: FileEntry {
            name: "vm.img".to_string(),
            is_dir: false,
            size: 1_500_000_000,
            modified_timestamp: 0,
        },
        remote_subpath: "vm.img".to_string(),
        local_dest_dir: folder.clone(),
        status: QueueItemStatus::Downloading,
        started_at: Some(Instant::now() - Duration::from_secs(4)),
        elapsed_duration: None,
        completed_at: None,
        total_bytes: Some(1_500_000_000),
    });
    tui.active_queue_id = Some(10);
    tui.active_progress = Some(TransferProgress {
        selected_target: "vm.img".to_string(),
        file_name: "vm.img".to_string(),
        bytes_done: 1_000_000_000,
        bytes_total: 1_500_000_000,
        speed_mbps: 10.0,
        current_file: 1,
        total_files: 1,
        log_message: None,
        is_finished: false,
    });

    let mut buf = ScreenBuffer::new(120, 30);
    tui.render(&mut buf);
    let host_text = buf.to_plain_text();
    assert!(host_text.contains("[1] Browse LAN ● ↓1"));
    assert!(host_text.contains("[2] Share Files ● ↑1"));
    assert!(host_text.contains("[↑ 1 uploading]"));
    assert!(host_text.contains("▶ [u] Uploads: 1 active | Total ETA:"));
    assert!(host_text.contains("backup.tar"));
    assert!(host_text.contains("ETA:"));
    assert!(!host_text.contains("▼ Uploads — Active: 1"));

    // Press 'u' to expand Active Uploads accordion and inspect detailed GB progress & Total ETA
    tui.handle_key(KeyEvent::Char('u'));
    assert_eq!(tui.host_section, HostSection::Uploads);
    let mut ubuf = ScreenBuffer::new(120, 30);
    tui.render(&mut ubuf);
    let uploads_text = ubuf.to_plain_text();
    assert!(uploads_text.contains("▼ Uploads — Active: 1 | Total ETA:"));
    assert!(uploads_text.contains("backup.tar"));
    assert!(uploads_text.contains("1.50 GB / 2.00 GB"));
    let upload_row = uploads_text
        .lines()
        .find(|l| l.contains("backup.tar"))
        .expect("Upload row should render");
    assert!(
        upload_row.find("ETA:").unwrap() < upload_row.find("backup.tar").unwrap(),
        "Upload ETA must appear left of filename so changing filenames do not shift metrics: {upload_row}"
    );

    // With multiple active uploads and section collapsed, say 'multiple' without showing individual filenames
    tui.server_handle
        .as_ref()
        .unwrap()
        .active_uploads
        .write()
        .unwrap()
        .insert(
            2,
            crate::server::ActiveUploadInfo {
                id: 2,
                peer: "192.168.1.88".to_string(),
                folder_root: folder.clone(),
                file_name: "second.iso".to_string(),
                bytes_sent: 100_000_000,
                total_size: 900_000_000,
                speed_mbps: 50.0,
                started_at: Instant::now(),
            },
        );
    tui.handle_key(KeyEvent::Char('f'));
    assert_eq!(tui.host_section, HostSection::Folders);
    let mut multi_buf = ScreenBuffer::new(120, 30);
    tui.render(&mut multi_buf);
    let multi_text = multi_buf.to_plain_text();
    assert!(
        multi_text.contains("▶ [u] Uploads: 2 active (multiple) | Total ETA:"),
        "{}",
        multi_text
    );
    assert!(!multi_text.contains("backup.tar"));
    assert!(!multi_text.contains("second.iso"));

    // Switch to Client Downloads panel and verify Total ETA consistency & immediate enqueue update
    tui.current_tab = TuiTab::Client;
    tui.client_section = ClientSection::Downloads;
    let mut cbuf1 = ScreenBuffer::new(120, 30);
    tui.render(&mut cbuf1);
    let ctext1 = cbuf1.to_plain_text();
    let active_eta_val = ctext1
        .split("ETA:")
        .nth(1)
        .and_then(|s| s.split(['—', '|', '\n']).next())
        .map(|s| s.trim().to_string())
        .expect("Active ETA should render");
    assert!(!active_eta_val.is_empty());
    let total_eta_line_1 = ctext1
        .lines()
        .find(|l| l.contains("Total ETA:"))
        .expect("Total ETA should render")
        .to_string();
    assert!(
        total_eta_line_1.contains(&format!("Total ETA: {}", active_eta_val)),
        "Total ETA ({}) should match active ETA ({})",
        total_eta_line_1,
        active_eta_val
    );

    tui.enqueue_download(FileEntry {
        name: "extra_pack.bin".to_string(),
        is_dir: false,
        size: 100_000_000,
        modified_timestamp: 0,
    });
    let mut cbuf2 = ScreenBuffer::new(120, 30);
    tui.render(&mut cbuf2);
    let ctext2 = cbuf2.to_plain_text();
    let total_eta_line_2 = ctext2
        .lines()
        .find(|l| l.contains("Total ETA:"))
        .expect("Updated Total ETA should render")
        .to_string();
    assert_ne!(
        total_eta_line_1, total_eta_line_2,
        "Total ETA must update immediately after enqueue"
    );

    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn test_tui_host_switch_and_folder_loading_clear_list_and_show_populating() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.secret_confirmed = true;

    // Seed previous host session and files
    tui.client_connected = true;
    tui.client_ip = "192.168.1.10".to_string();
    tui.client_port = 4433;
    tui.selected_peer_name = "Old-Host".to_string();
    tui.client_current_path = "OldDir/Nested".to_string();
    tui.client_file_list = vec![FileEntry {
        name: "stale_prev_host.bin".to_string(),
        is_dir: false,
        size: 2048,
        modified_timestamp: 0,
    }];

    // Switching to a new host clears stale host files immediately and renders a loading spinner icon
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = listener.local_addr().unwrap().port();
    tui.discovered_peers = vec![
        DiscoveredPeer {
            host_name: "Old-Host".to_string(),
            ip: "192.168.1.10".to_string(),
            port: 4433,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "New-Host".to_string(),
            ip: "127.0.0.1".to_string(),
            port: busy_port,
            last_seen: Instant::now(),
        },
    ];
    tui.cycle_peer(true);
    assert!(tui.client_loading);
    assert!(!tui.client_connected);
    assert!(tui.client_current_path.is_empty());
    assert!(tui.client_file_list.is_empty());

    // Immediately on switch (<250ms), stale files are cleared without flashing spinner
    let mut buf_fast = ScreenBuffer::new(120, 30);
    tui.render(&mut buf_fast);
    let text_fast = buf_fast.to_plain_text();
    assert!(!text_fast.contains("stale_prev_host.bin"));
    assert!(!TUI_SPINNER_FRAMES.iter().any(|f| text_fast.contains(f)));

    // Once loading exceeds the 250ms delay, spinner animation renders
    tui.client_loading_started_at =
        Some(Instant::now() - crate::core::LOADING_SPINNER_DELAY - Duration::from_millis(50));
    let mut buf1 = ScreenBuffer::new(120, 30);
    tui.render(&mut buf1);
    let text1 = buf1.to_plain_text();
    assert!(TUI_SPINNER_FRAMES.iter().any(|f| text1.contains(f)));
    assert!(!text1.contains("Populating list"));
    assert!(!text1.contains("stale_prev_host.bin"));

    // Navigating/refreshing while connected also renders spinner only after 250ms, never "(This folder is empty)"
    tui.client_connected = true;
    tui.set_client_loading(false);
    tui.set_client_loading(true);
    tui.client_current_path = "Docs".to_string();
    tui.client_file_list.clear();
    let mut buf2_fast = ScreenBuffer::new(120, 30);
    tui.render(&mut buf2_fast);
    let text2_fast = buf2_fast.to_plain_text();
    assert!(!text2_fast.contains("(This folder is empty)"));
    assert!(!TUI_SPINNER_FRAMES.iter().any(|f| text2_fast.contains(f)));

    tui.client_loading_started_at =
        Some(Instant::now() - crate::core::LOADING_SPINNER_DELAY - Duration::from_millis(50));
    let mut buf2 = ScreenBuffer::new(120, 30);
    tui.render(&mut buf2);
    let text2 = buf2.to_plain_text();
    assert!(TUI_SPINNER_FRAMES.iter().any(|f| text2.contains(f)));
    assert!(!text2.contains("Populating list"));
    assert!(!text2.contains("(This folder is empty)"));
    drop(listener);
}

#[test]
fn test_tui_host_uploads_section_collapsed_by_default_and_toggles() {
    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.secret_confirmed = true;
    tui.current_tab = TuiTab::Host;

    // Default: Folders expanded; Uploads & Logs collapsed at bottom
    let mut buf = ScreenBuffer::new(120, 30);
    tui.render(&mut buf);
    let plain = buf.to_plain_text();
    assert!(plain.contains("▼ Folders to Share on LAN"), "{}", plain);
    assert!(
        plain.contains("▶ [u] Uploads: (No active uploads)"),
        "{}",
        plain
    );
    assert!(!plain.contains("No active uploads."), "{}", plain);

    // Press 'u' to expand Uploads
    tui.handle_key(KeyEvent::Char('u'));
    assert_eq!(tui.host_section, HostSection::Uploads);
    let mut buf_open = ScreenBuffer::new(120, 30);
    tui.render(&mut buf_open);
    let open_plain = buf_open.to_plain_text();
    assert!(
        open_plain.contains("▼ Uploads — Active: 0"),
        "{}",
        open_plain
    );
    assert!(open_plain.contains("No active uploads."), "{}", open_plain);

    // Press Esc or click collapsed Folders bar to collapse back to Folders
    tui.handle_key(KeyEvent::Esc);
    assert_eq!(tui.host_section, HostSection::Folders);

    // Mouse click on collapsed Uploads bar expands Uploads
    let (up_start, _) = tui
        .last_host_uploads_header_range
        .expect("Host uploads header range must be recorded");
    tui.handle_key(KeyEvent::MouseClick {
        col: 5,
        row: up_start,
    });
    assert_eq!(tui.host_section, HostSection::Uploads);
}

#[test]
fn test_tui_add_file_shares_after_folders_and_shows_sizes() {
    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target")
        .join(format!("lanshare_tui_share_file_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let share_dir = base.join("alpha_folder");
    std::fs::create_dir_all(&share_dir).unwrap();
    std::fs::write(share_dir.join("sub.bin"), vec![1u8; 4096]).unwrap();
    let share_file = base.join("single_doc.bin");
    std::fs::write(&share_file, vec![2u8; 2048]).unwrap();

    let mut tui = LanShareTui::new(true, Some("party-ring-42".to_string()), Vec::new(), false);
    tui.secret_confirmed = true;
    tui.current_tab = TuiTab::Host;

    // 1. Add individual file first via 'F'
    tui.handle_key(KeyEvent::Char('F'));
    assert_eq!(
        tui.active_prompt.as_ref().map(|p| p.kind),
        Some(InputPromptKind::AddHostFile)
    );
    for c in share_file.to_string_lossy().chars() {
        tui.handle_key(KeyEvent::Char(c));
    }
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.active_prompt.is_none());
    assert_eq!(tui.host_folders.len(), 1);

    // 2. Add folder next via 'a' -> folder must sort ahead of file
    tui.handle_key(KeyEvent::Char('a'));
    assert_eq!(
        tui.active_prompt.as_ref().map(|p| p.kind),
        Some(InputPromptKind::AddHostFolder)
    );
    for c in share_dir.to_string_lossy().chars() {
        tui.handle_key(KeyEvent::Char(c));
    }
    tui.handle_key(KeyEvent::Enter);
    assert!(tui.active_prompt.is_none());
    assert_eq!(tui.host_folders.len(), 2);
    assert!(tui.host_folders[0].is_dir(), "Folders must precede files");
    assert!(tui.host_folders[1].is_file(), "Files must follow folders");

    let mut buf = ScreenBuffer::new(140, 30);
    tui.render(&mut buf);
    let plain = buf.to_plain_text();
    let dir_pos = plain.find("[DIR]").expect("Missing [DIR] tag");
    let file_pos = plain.find("[FILE]").expect("Missing [FILE] tag");
    assert!(dir_pos < file_pos, "Shared folder must render before file");
    assert!(
        plain.contains("(4 KB)"),
        "Expected folder size (4 KB) in TUI shares list: {}",
        plain
    );
    assert!(
        plain.contains("(2 KB)"),
        "Expected file size (2 KB) in TUI shares list: {}",
        plain
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_tui_screen_buffer_strips_ansi_and_osc_escape_sequences() {
    let mut buf = ScreenBuffer::new(80, 20);
    buf.draw_text(
        0,
        0,
        70,
        "SafePeer\x1b]52;c;ZWNobyBwd25lZA==\x07_File.zip",
        Color::White,
        Color::Black,
        false,
    );
    let plain = buf.to_plain_text();
    let ansi = buf.to_ansi_frame();
    assert!(plain.contains("SafePeer"));
    assert!(!ansi.contains("\x1b]52;"));
    assert!(!ansi.contains('\x07'));
}
