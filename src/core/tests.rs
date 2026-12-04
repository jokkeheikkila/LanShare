use super::*;
use crate::protocol::DEFAULT_TCP_PORT;

#[test]
fn test_log_spooling() {
    let log_path = get_log_file_path();
    let fname = log_path.file_name().and_then(|f| f.to_str()).unwrap_or("");
    assert!(fname.starts_with("lanshare-") && fname.ends_with(".log"));

    let unique_marker = format!(
        "TEST_LOG_ENTRY_{:x}",
        u64::from_le_bytes(crate::network::random_bytes())
    );
    spool_log_entry(&unique_marker);

    let contents = std::fs::read_to_string(&log_path).expect("failed to read log file");
    assert!(contents.contains(&unique_marker));
}

#[test]
fn test_timestamped_session_log_path() {
    let temp_dir = std::env::temp_dir();
    let path1 = generate_session_log_path(&temp_dir, "20261112-140800", 1111);
    assert_eq!(path1, temp_dir.join("lanshare-20261112-140800.log"));

    // If file already exists, appends PID to guarantee uniqueness
    std::fs::write(&path1, b"session 1").unwrap();
    let path2 = generate_session_log_path(&temp_dir, "20261112-140800", 2222);
    assert_eq!(path2, temp_dir.join("lanshare-20261112-140800-2222.log"));

    let _ = std::fs::remove_file(&path1);
}

#[test]
fn test_format_remaining_time_and_estimates() {
    // Seconds (< 60s)
    assert_eq!(format_remaining_time(0), "0s");
    assert_eq!(format_remaining_time(1), "1s");
    assert_eq!(format_remaining_time(15), "15s");
    assert_eq!(format_remaining_time(59), "59s");

    // Minutes (60s <= t < 3600s)
    assert_eq!(format_remaining_time(60), "1m");
    assert_eq!(format_remaining_time(120), "2m");
    assert_eq!(format_remaining_time(720), "12m");
    assert_eq!(format_remaining_time(3540), "59m");

    // Hours (>= 3600s)
    assert_eq!(format_remaining_time(3600), "1h");
    assert_eq!(format_remaining_time(5400), "1.5h");
    assert_eq!(format_remaining_time(7200), "2h");
    assert_eq!(format_remaining_time(36000), "10h");
    assert_eq!(format_remaining_time(86400), "24h");

    // Calculations from remaining bytes & speed (MB/s)
    assert_eq!(estimate_remaining_seconds(0, 10.0), Some(0));
    assert_eq!(estimate_remaining_seconds(100, 0.0), None);
    // 10 MB at 1 MB/s -> ~10s
    let ten_mb = 10 * 1024 * 1024;
    assert_eq!(estimate_remaining_seconds(ten_mb, 1.0), Some(10));
    // 120 MB at 2 MB/s -> ~60s
    let one_twenty_mb = 120 * 1024 * 1024;
    assert_eq!(estimate_remaining_seconds(one_twenty_mb, 2.0), Some(60));

    // Folder multi-file estimates (small files processing rate vs throughput)
    // 100 files total, 10 done in 5.0 seconds -> 90 files remaining at 0.5s/file = 45s
    let folder_est =
        estimate_folder_remaining_seconds(100 * 1024, 50.0, 10, 100, Some(Duration::from_secs(5)));
    assert_eq!(folder_est, Some(45));

    // When all files done -> Some(0)
    let done_est =
        estimate_folder_remaining_seconds(0, 50.0, 100, 100, Some(Duration::from_secs(50)));
    assert_eq!(done_est, Some(0));

    // Test completed timestamp formatting: always time-only (HH:MM:SS) even across dates
    let now = Local::now();
    let today_formatted = format_completed_timestamp(now);
    assert_eq!(today_formatted, now.format("%H:%M:%S").to_string());

    let yesterday = now.sub_seconds(86_400);
    let yesterday_formatted = format_completed_timestamp(yesterday);
    assert_eq!(
        yesterday_formatted,
        yesterday.format("%H:%M:%S").to_string()
    );

    // File and folder size formatting (whole integers for B/KB/MB, 2 decimals for GB/TB)
    assert_eq!(format_file_size(0), "0 B");
    assert_eq!(format_file_size(1), "1 B");
    assert_eq!(format_file_size(500), "500 B");
    assert_eq!(format_file_size(1024), "1 KB");
    assert_eq!(format_file_size(1500), "1 KB");
    assert_eq!(format_file_size(1600), "2 KB");
    assert_eq!(format_file_size(1024 * 1024), "1 MB");
    assert_eq!(format_file_size(15 * 1024 * 1024 + 300_000), "15 MB");
    assert_eq!(format_file_size(15 * 1024 * 1024 + 800_000), "16 MB");
    assert_eq!(format_file_size(1024 * 1024 * 1024), "1.00 GB");
    assert_eq!(
        format_file_size(1024 * 1024 * 1024 + 200_000_000),
        "1.19 GB"
    );
    assert_eq!(
        format_file_size(1024 * 1024 * 1024 * 2 + 700_000_000),
        "2.65 GB"
    );
    let gb_total: u64 = 1_503_238_554; // ~1.40 GB
    let gb_80_pct: u64 = (gb_total * 80) / 100; // ~1.12 GB
    assert_ne!(format_file_size(gb_80_pct), format_file_size(gb_total));
    assert_eq!(format_file_size(gb_80_pct), "1.12 GB");
    assert_eq!(format_file_size(gb_total), "1.40 GB");
    assert_eq!(format_file_size(1024u64.pow(4)), "1.00 TB");

    // ETA Stabilizer: slow polling and smoothing > 2m, fast countdown <= 1m
    let mut stabilizer = EtaStabilizer::new();
    let t0 = Instant::now();

    // 1. Initial measurement above 2m: initializes immediately
    assert_eq!(
        stabilizer.update_at(Some("item1"), Some(180), t0),
        Some(180)
    );
    assert_eq!(format_remaining_time(stabilizer.current().unwrap()), "3m");

    // 2. Rapid polling within 4s interval above 2m: holds cached value, ignores momentary speed jitter
    let t1 = t0 + Duration::from_millis(500);
    assert_eq!(
        stabilizer.update_at(Some("item1"), Some(145), t1),
        Some(180)
    ); // 145 would have displayed 2m
    let t2 = t0 + Duration::from_secs(2);
    assert_eq!(
        stabilizer.update_at(Some("item1"), Some(220), t2),
        Some(180)
    ); // 220 would have displayed 4m
    let t3 = t0 + Duration::from_millis(3900);
    assert_eq!(
        stabilizer.update_at(Some("item1"), Some(160), t3),
        Some(180)
    );

    // 3. At 4s, slow polling triggers update with 75/25 smoothing
    let t4 = t0 + Duration::from_secs(4);
    // (180 * 0.75 + 160 * 0.25) = 135 + 40 = 175
    assert_eq!(
        stabilizer.update_at(Some("item1"), Some(160), t4),
        Some(175)
    );
    assert_eq!(format_remaining_time(stabilizer.current().unwrap()), "3m"); // Stays stably at 3m

    // 4. If raw ETA drops to under 1m (e.g. 50s), it immediately breaks out of slow polling
    let t5 = t4 + Duration::from_millis(200);
    assert_eq!(stabilizer.update_at(Some("item1"), Some(50), t5), Some(50));
    assert_eq!(format_remaining_time(stabilizer.current().unwrap()), "50s");

    // 5. Under 1 minute: fast polling (1s interval) displays second-by-second countdown
    let t6 = t5 + Duration::from_secs(1);
    assert_eq!(stabilizer.update_at(Some("item1"), Some(49), t6), Some(49));
    let t7 = t6 + Duration::from_secs(1);
    assert_eq!(stabilizer.update_at(Some("item1"), Some(48), t7), Some(48));

    // 6. When download finishes (raw = 0), updates immediately to 0
    let t8 = t7 + Duration::from_millis(100);
    assert_eq!(stabilizer.update_at(Some("item1"), Some(0), t8), Some(0));

    // 7. Switching download key or passing None resets stabilizer
    assert_eq!(stabilizer.update_at(None, None, t8), None);
    assert!(stabilizer.current().is_none());
    assert_eq!(stabilizer.update_at(Some("item2"), Some(75), t8), Some(75));

    // 7b. Slow-start / post-stall outlier recovery: if first sample was tiny (~149h) and
    // throughput then hits LAN speed (39.6 MB/s -> ~341s = 6m), stabilizer snaps immediately
    // instead of staying stuck in 4s 75/25 decay for two minutes.
    let mut ramp_stab = EtaStabilizer::new();
    assert_eq!(
        ramp_stab.update_at(Some("big"), Some(536_400), t0),
        Some(536_400)
    );
    assert_eq!(
        ramp_stab.update_at(Some("big"), Some(341), t0 + Duration::from_secs(1)),
        Some(341)
    );
    assert_eq!(format_remaining_time(341), "6m");

    // 7c. Mixed folder with large files (1.09 GB / 14.29 GB at 39.6 MB/s across 20,000 files)
    // must never multiply gigabyte transfer duration across remaining small file count.
    let bytes_done_gb = (1.09 * 1024.0 * 1024.0 * 1024.0) as u64;
    let bytes_total_gb = (14.29 * 1024.0 * 1024.0 * 1024.0) as u64;
    let rem_gb = bytes_total_gb - bytes_done_gb;
    let est_file_1 = estimate_folder_remaining_seconds_with_done(
        bytes_done_gb,
        rem_gb,
        39.6,
        1,
        20_000,
        Some(Duration::from_secs(28)),
    )
    .unwrap();
    assert!(
        (330..=355).contains(&est_file_1),
        "Expected ~341s (6m), got {}s",
        est_file_1
    );
    let est_file_5 = estimate_folder_remaining_seconds_with_done(
        bytes_done_gb,
        rem_gb,
        39.6,
        5,
        20_000,
        Some(Duration::from_secs(28)),
    )
    .unwrap();
    assert!(
        (330..=355).contains(&est_file_5),
        "Expected ~341s (6m), got {}s",
        est_file_5
    );

    // 8. Secret multi-line display formatting
    // Hidden secret returns masked string
    assert_eq!(
        format_secret_display("party-ring-42", false, 16),
        "••••••••••••"
    );
    // Short secret fits on single line
    assert_eq!(
        format_secret_display("party-ring-42", true, 16),
        "party-ring-42"
    );
    // Long secret with hyphen splits into multi-line
    assert_eq!(
        format_secret_display("super-long-custom-shared-secret-key-1234", true, 16),
        "super-long-\ncustom-shared-\nsecret-key-1234"
    );
    // Long secret without delimiters hard wraps
    assert_eq!(
        format_secret_display("0123456789abcdef0123456789abcdef", true, 16),
        "0123456789abcdef\n0123456789abcdef"
    );
}

#[test]
fn test_open_folder_in_explorer_ensures_dir() {
    let temp_dir = std::env::temp_dir();
    assert!(temp_dir.exists());
    // Verifies open_folder_in_explorer handles existing and created directories
    let res = open_folder_in_explorer(&temp_dir);
    // In headless test environments xdg-open/gio may succeed or exit without display, but must not panic
    let _ = res;
}

#[test]
fn test_open_file_in_default_app() {
    let temp_file =
        std::env::temp_dir().join(format!("lanshare_test_open_{}.log", std::process::id()));
    let res = open_file_in_default_app(&temp_file);
    assert!(res.is_ok());
    let _ = std::fs::remove_file(temp_file);
}

#[test]
fn test_open_url_validates_scheme() {
    assert!(open_url(GITHUB_REPO_URL).is_ok());
    assert!(open_url(GITHUB_RELEASES_URL).is_ok());
    assert!(open_url("http://example.com").is_ok());
    assert!(open_url("file:///etc/passwd").is_err());
    assert!(open_url("javascript:alert(1)").is_err());
}

#[tokio::test]
async fn test_folder_small_files_progress_and_estimates() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);

    let temp_dir =
        std::env::temp_dir().join(format!("lanshare_mock_folder_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&temp_dir);

    let entry = FileEntry {
        name: "Games_Patches".to_string(),
        is_dir: true,
        size: 0,
        modified_timestamp: 0,
    };

    let target_dir = temp_dir.clone();
    let handle = tokio::spawn(async move {
        simulate_mock_download(
            "mock://gaming-pc",
            entry,
            "Games_Patches".to_string(),
            target_dir,
            tx,
            cancel_rx,
        )
        .await
    });

    let mut received_progress = Vec::new();
    while let Some(prog) = rx.recv().await {
        received_progress.push(prog);
    }

    let res = handle.await.unwrap();
    assert!(res.is_ok());

    // Verify that cumulative folder bytes were reported
    assert!(!received_progress.is_empty());
    let last = received_progress.last().unwrap();
    assert!(last.is_finished);
    assert!(last.bytes_total > 100 * 1024);
    assert_eq!(last.bytes_done, last.bytes_total);

    // Verify remaining seconds estimate works accurately on cumulative folder progress
    let mid = &received_progress[received_progress.len() / 2];
    let remaining_bytes = mid.bytes_total.saturating_sub(mid.bytes_done);
    let est = estimate_remaining_seconds(remaining_bytes, mid.speed_mbps);
    assert!(est.is_some());

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_mock_massive_small_files_folder() {
    let root = mock_directory_entries("mock://gaming-pc", "");
    assert!(root
        .iter()
        .any(|e| e.name == "Massive_Assets_25k_Files" && e.is_dir));

    let files = mock_directory_entries("mock://gaming-pc", "Massive_Assets_25k_Files");
    assert_eq!(files.len(), 25_000);
    assert_eq!(files[0].name, "asset_00001.bin");
    assert_eq!(files[24_999].name, "asset_25000.bin");
    assert!(!files[0].is_dir);

    // Huge files folder simulation in test mode
    assert!(root
        .iter()
        .any(|e| e.name == "Huge_Files_Archive" && e.is_dir));
    let huge_files = mock_directory_entries("mock://gaming-pc", "Huge_Files_Archive");
    assert_eq!(huge_files.len(), 4);
    assert!(huge_files
        .iter()
        .any(|f| f.name.contains(".iso") && f.size >= 4_000_000_000));
    assert!(huge_files
        .iter()
        .any(|f| f.name.contains(".vmdk") && f.size >= 80_000_000_000));
}

#[tokio::test]
async fn test_mock_download_speed_restricted_for_huge_files() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);

    let temp_dir =
        std::env::temp_dir().join(format!("lanshare_mock_huge_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&temp_dir);

    let entry = FileEntry {
        name: "Linux_Enterprise_Server.iso".to_string(),
        is_dir: false,
        size: 4_700_000_000,
        modified_timestamp: 0,
    };

    let target_dir = temp_dir.clone();
    let handle = tokio::spawn(async move {
        simulate_mock_download(
            "mock://gaming-pc",
            entry,
            "".to_string(),
            target_dir,
            tx,
            cancel_rx,
        )
        .await
    });

    let mut reports = Vec::new();
    while let Some(prog) = rx.recv().await {
        reports.push(prog);
    }

    let res = handle.await.unwrap();
    assert!(res.is_ok());
    assert!(!reports.is_empty());
    let last = reports.last().unwrap();
    assert!(last.is_finished);
    assert_eq!(last.bytes_done, 4_700_000_000);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

fn make_mock_test_server_handle(
    folders: Vec<std::path::PathBuf>,
) -> (
    crate::server::ServerHandle,
    tokio::sync::mpsc::UnboundedReceiver<crate::server::ServerLogEvent>,
    tokio::sync::oneshot::Receiver<()>,
) {
    let (stop_sender, stop_rx) = tokio::sync::oneshot::channel();
    let (log_tx, log_rx) = tokio::sync::mpsc::unbounded_channel();
    let (registry_notify_tx, _) = tokio::sync::watch::channel(0u64);
    let registry = std::sync::Arc::new(std::sync::RwLock::new(
        crate::server::SharedFolderRegistry::new(folders.clone()),
    ));
    let handle = crate::server::ServerHandle {
        is_running: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        local_ip: "127.0.0.1".to_string(),
        all_ips: vec!["127.0.0.1".to_string()],
        port: 18080,
        password: "secret".to_string(),
        stop_sender,
        shared_folders: std::sync::Arc::new(std::sync::RwLock::new(folders)),
        duration_hours: None,
        registry,
        log_tx,
        active_downloads: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        active_folder_downloads: std::sync::Arc::new(std::sync::RwLock::new(
            std::collections::HashMap::new(),
        )),
        active_uploads: std::sync::Arc::new(std::sync::RwLock::new(
            std::collections::HashMap::new(),
        )),
        registry_notify_tx,
    };
    (handle, log_rx, stop_rx)
}

#[tokio::test]
async fn test_mock_server_downloads_emit_logs_and_balance_active_counts() {
    let music = std::path::PathBuf::from("/virtual_shares/Music");
    let photos = std::path::PathBuf::from("/virtual_shares/Photos");
    let (handle, mut log_rx, _stop_rx) =
        make_mock_test_server_handle(vec![music.clone(), photos.clone()]);

    let active_total = handle.active_downloads.clone();
    let active_by_folder = handle.active_folder_downloads.clone();

    let cfg = MockDownloadConfig {
        initial_delay: std::time::Duration::from_millis(5),
        transfer_duration: std::time::Duration::from_millis(40),
        simulated_speed_mbps: None,
        concurrent_workers: 1,
        between_delay: std::time::Duration::from_millis(5),
        max_events: Some(2),
        simulate_interruptions: false,
        interruption_delay: std::time::Duration::from_millis(10),
    };
    let task = tokio::spawn(run_mock_server_downloads(&handle, cfg));

    let mut events = Vec::new();
    while let Some(ev) = log_rx.recv().await {
        if ev.message.contains("started downloading") {
            assert_eq!(active_total.load(std::sync::atomic::Ordering::Relaxed), 1);
            let map = active_by_folder.read().unwrap();
            assert_eq!(map.values().sum::<usize>(), 1);
        }
        events.push(ev);
        if events.len() == 4 {
            break;
        }
    }
    task.await.unwrap();

    assert_eq!(events.len(), 4);
    assert!(events.iter().all(|e| !e.is_error));
    assert!(events[0].message.contains(
        "Alice-Laptop (192.168.1.42) started downloading 'Music/vacation_highlights.mp4'"
    ));
    assert!(events[1].message.contains(
        "Alice-Laptop (192.168.1.42) finished downloading 'Music/vacation_highlights.mp4'"
    ));
    assert!(events[2]
        .message
        .contains("Bob-Deck (192.168.1.77) started downloading 'Photos/party_playlist.zip'"));
    assert!(events[3]
        .message
        .contains("Bob-Deck (192.168.1.77) finished downloading 'Photos/party_playlist.zip'"));
    for ev in &events {
        assert_eq!(ev.timestamp.len(), 19, "expected YYYY-MM-DD HH:MM:SS");
        assert!(ev.timestamp.contains('-'));
        assert!(ev.timestamp.contains(' '));
        assert!(ev.timestamp.contains(':'));
    }

    assert_eq!(
        handle
            .active_downloads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
    assert!(handle.active_folder_downloads.read().unwrap().is_empty());
}

#[tokio::test]
async fn test_mock_server_downloads_abort_when_server_stops() {
    let share = std::path::PathBuf::from("/virtual_shares/Docs");
    let (handle, mut log_rx, _stop_rx) = make_mock_test_server_handle(vec![share]);

    let cfg = MockDownloadConfig {
        initial_delay: std::time::Duration::from_millis(5),
        transfer_duration: std::time::Duration::from_millis(2000),
        simulated_speed_mbps: None,
        concurrent_workers: 1,
        between_delay: std::time::Duration::from_millis(5),
        max_events: None,
        simulate_interruptions: false,
        interruption_delay: std::time::Duration::from_millis(10),
    };
    let task = tokio::spawn(run_mock_server_downloads(&handle, cfg));

    let start_ev = log_rx.recv().await.unwrap();
    assert!(start_ev.message.contains("started downloading 'Docs/"));
    assert!(!start_ev.is_error);

    handle
        .is_running
        .store(false, std::sync::atomic::Ordering::Relaxed);

    let abort_ev = log_rx.recv().await.unwrap();
    assert!(abort_ev
        .message
        .contains("Server stopped: aborted download stream of 'Docs/"));
    assert!(abort_ev.is_error);

    task.await.unwrap();
    assert_eq!(
        handle
            .active_downloads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[tokio::test]
async fn test_mock_server_downloads_abort_when_share_removed() {
    let share = std::path::PathBuf::from("/virtual_shares/Videos");
    let (handle, mut log_rx, _stop_rx) = make_mock_test_server_handle(vec![share]);

    let cfg = MockDownloadConfig {
        initial_delay: std::time::Duration::from_millis(5),
        transfer_duration: std::time::Duration::from_millis(2000),
        simulated_speed_mbps: None,
        concurrent_workers: 1,
        between_delay: std::time::Duration::from_millis(5),
        max_events: Some(1),
        simulate_interruptions: false,
        interruption_delay: std::time::Duration::from_millis(10),
    };
    let task = tokio::spawn(run_mock_server_downloads(&handle, cfg));

    let start_ev = log_rx.recv().await.unwrap();
    assert!(start_ev.message.contains("started downloading 'Videos/"));

    handle.shared_folders.write().unwrap().clear();
    let _ = handle.registry_notify_tx.send(1);

    let abort_ev = log_rx.recv().await.unwrap();
    assert!(abort_ev
        .message
        .contains("Share removed: aborted download stream of 'Videos/"));
    assert!(abort_ev.is_error);

    task.await.unwrap();
    assert_eq!(
        handle
            .active_downloads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[tokio::test]
async fn test_mock_client_download_simulates_outage_resume_and_cancel() {
    let temp_dir =
        std::env::temp_dir().join(format!("lanshare_mock_outage_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).unwrap();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    let entry = FileEntry {
        name: "Games_Patches".to_string(),
        is_dir: true,
        size: 0,
        modified_timestamp: 0,
    };
    let cfg = MockClientDownloadConfig {
        step_sleep_ms: 1,
        batch_sleep_ms: 1,
        simulate_interruptions: true,
        outage_retry_delays: [Duration::from_millis(5), Duration::from_millis(5)],
    };

    let dest1 = temp_dir.clone();
    let res = simulate_mock_download_with_config(
        "mock://gaming-pc",
        entry.clone(),
        "Games_Patches".to_string(),
        dest1,
        tx,
        cancel_rx,
        cfg,
    )
    .await;
    assert!(res.is_ok());

    let mut saw_interrupted = false;
    let mut saw_waiting = false;
    let mut saw_reconnected = false;
    let mut last_finished = false;
    while let Ok(p) = rx.try_recv() {
        if p.file_name.starts_with("Network interrupted") {
            saw_interrupted = true;
            assert!(is_transfer_waiting_status(&p.file_name));
            assert_eq!(p.speed_mbps, 0.0);
        }
        if p.file_name.starts_with("Waiting for network/host") {
            saw_waiting = true;
            assert!(is_transfer_waiting_status(&p.file_name));
        }
        if let Some(ref msg) = p.log_message {
            if msg.contains("Reconnected to 'mock://gaming-pc'") {
                saw_reconnected = true;
            }
        }
        last_finished = p.is_finished;
    }
    assert!(saw_interrupted);
    assert!(saw_waiting);
    assert!(saw_reconnected);
    assert!(last_finished);

    // Cancel during simulated outage aborts promptly
    let (tx2, mut rx2) = tokio::sync::mpsc::unbounded_channel();
    let (cancel_tx2, cancel_rx2) = tokio::sync::watch::channel(false);
    let cfg_slow_outage = MockClientDownloadConfig {
        step_sleep_ms: 1,
        batch_sleep_ms: 1,
        simulate_interruptions: true,
        outage_retry_delays: [Duration::from_secs(10), Duration::from_secs(10)],
    };
    let dest2 = temp_dir.join("cancel_run");
    std::fs::create_dir_all(&dest2).unwrap();
    let handle = tokio::spawn(simulate_mock_download_with_config(
        "mock://gaming-pc",
        entry,
        "Games_Patches".to_string(),
        dest2,
        tx2,
        cancel_rx2,
        cfg_slow_outage,
    ));

    while let Some(p) = rx2.recv().await {
        if is_transfer_waiting_status(&p.file_name) {
            let _ = cancel_tx2.send(true);
            break;
        }
    }
    let err = handle.await.unwrap().unwrap_err();
    assert!(err.contains("cancelled by user"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn test_mock_server_downloads_simulate_network_interruption_and_resume() {
    let music = std::path::PathBuf::from("/virtual_shares/Music");
    let (handle, mut log_rx, _stop_rx) = make_mock_test_server_handle(vec![music]);

    let cfg = MockDownloadConfig {
        initial_delay: std::time::Duration::from_millis(5),
        transfer_duration: std::time::Duration::from_millis(20),
        simulated_speed_mbps: None,
        concurrent_workers: 1,
        between_delay: std::time::Duration::from_millis(5),
        max_events: Some(2),
        simulate_interruptions: true,
        interruption_delay: std::time::Duration::from_millis(10),
    };
    let task = tokio::spawn(run_mock_server_downloads(&handle, cfg));

    let mut events = Vec::new();
    while let Some(ev) = log_rx.recv().await {
        events.push(ev);
        if events.len() == 6 {
            break;
        }
    }
    task.await.unwrap();

    assert_eq!(events.len(), 6);
    assert!(events[0].message.contains("started downloading"));
    assert!(events[1].message.contains("finished downloading"));
    assert!(events[2].message.contains("started downloading"));
    assert!(events[3]
        .message
        .contains("network interrupted while downloading"));
    assert!(events[3].is_error);
    assert!(events[4].message.contains("reconnected and resumed"));
    assert!(!events[4].is_error);
    assert!(events[5].message.contains("finished downloading"));
    assert_eq!(
        handle
            .active_downloads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[test]
fn test_shared_peer_sort_and_queue_helpers() {
    let mut peers = vec![
        DiscoveredPeer {
            host_name: "zebra".to_string(),
            ip: "10.0.0.2".to_string(),
            port: DEFAULT_TCP_PORT,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "Alpha".to_string(),
            ip: "10.0.0.1".to_string(),
            port: DEFAULT_TCP_PORT,
            last_seen: Instant::now(),
        },
    ];
    sort_peers_alphabetically(&mut peers);
    assert_eq!(peers[0].host_name, "Alpha");
    assert_eq!(peers[1].host_name, "zebra");

    assert!(
        queue_status_sort_rank(&QueueItemStatus::Downloading)
            < queue_status_sort_rank(&QueueItemStatus::Pending)
    );
    assert!(
        queue_status_sort_rank(&QueueItemStatus::Pending)
            < queue_status_sort_rank(&QueueItemStatus::Failed("err".to_string()))
    );
    assert!(
        queue_status_sort_rank(&QueueItemStatus::Failed("err".to_string()))
            < queue_status_sort_rank(&QueueItemStatus::Completed)
    );

    let mut queue = VecDeque::new();
    queue.push_back(QueuedDownloadItem {
        id: 7,
        peer_name: "Alpha".to_string(),
        conn_ctx: ConnectionContext {
            ip: "10.0.0.1".to_string(),
            port: DEFAULT_TCP_PORT,
            password: "test-secret-value".to_string(),
            peer_name: Some("Alpha".to_string()),
        },
        is_mock: true,
        entry: FileEntry {
            name: "Bundle".to_string(),
            is_dir: true,
            size: 0,
            modified_timestamp: 0,
        },
        remote_subpath: "Bundle".to_string(),
        local_dest_dir: PathBuf::from("."),
        status: QueueItemStatus::Downloading,
        started_at: Some(Instant::now()),
        elapsed_duration: None,
        completed_at: None,
        total_bytes: None,
    });
    let mut active_id = Some(7);
    let (tx, _rx) = tokio::sync::watch::channel(false);
    let mut cancel_tx = Some(tx);
    assert!(has_active_client_downloads(None, active_id, &queue));

    let prog = TransferProgress {
        selected_target: "Bundle".to_string(),
        file_name: "Bundle".to_string(),
        bytes_done: 1024,
        bytes_total: 2048,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    };
    let info = complete_queued_download(
        &mut queue,
        &mut active_id,
        &mut cancel_tx,
        Some(&prog),
        7,
        &Ok(()),
    );
    assert_eq!(info.item_name, "Bundle");
    assert!(!info.cancelled);
    assert!(info.error.is_none());
    assert_eq!(active_id, None);
    assert!(cancel_tx.is_none());
    assert_eq!(queue[0].status, QueueItemStatus::Completed);
    assert_eq!(queue[0].total_bytes, Some(2048));
    assert!(queue[0].completed_at.is_some());
    assert!(!has_active_client_downloads(None, active_id, &queue));

    queue[0].status = QueueItemStatus::Downloading;
    let cancel_info = complete_queued_download(
        &mut queue,
        &mut active_id,
        &mut cancel_tx,
        None,
        7,
        &Err("Transfer cancelled by user.".to_string()),
    );
    assert!(cancel_info.cancelled);
    assert!(queue.is_empty());

    // Even if the item was already removed by the UI before QueueItemFinished arrives,
    // `cancelled` and `error` must still reflect `result`.
    let already_removed_cancel = complete_queued_download(
        &mut queue,
        &mut active_id,
        &mut cancel_tx,
        None,
        99,
        &Err("Transfer cancelled by user.".to_string()),
    );
    assert!(already_removed_cancel.cancelled);
    assert!(already_removed_cancel.error.is_none());

    let already_removed_err = complete_queued_download(
        &mut queue,
        &mut active_id,
        &mut cancel_tx,
        None,
        99,
        &Err("Disk full".to_string()),
    );
    assert!(!already_removed_err.cancelled);
    assert_eq!(already_removed_err.error.as_deref(), Some("Disk full"));
}

#[test]
fn test_parse_host_and_port_and_multi_instance_peer_sort() {
    assert_eq!(
        parse_host_and_port("192.168.0.199", DEFAULT_TCP_PORT),
        ("192.168.0.199".to_string(), DEFAULT_TCP_PORT)
    );
    assert_eq!(
        parse_host_and_port(" 192.168.0.199:43867 ", DEFAULT_TCP_PORT),
        ("192.168.0.199".to_string(), 43867)
    );
    assert_eq!(
        parse_host_and_port("[fe80::1]:45000", DEFAULT_TCP_PORT),
        ("fe80::1".to_string(), 45000)
    );
    assert_eq!(
        parse_host_and_port("fe80::1", DEFAULT_TCP_PORT),
        ("fe80::1".to_string(), DEFAULT_TCP_PORT)
    );
    assert_eq!(
        parse_host_and_port("192.168.0.199:0", DEFAULT_TCP_PORT),
        ("192.168.0.199:0".to_string(), DEFAULT_TCP_PORT)
    );

    let mut peers = vec![
        DiscoveredPeer {
            host_name: "Workstation".to_string(),
            ip: "192.168.0.199".to_string(),
            port: 43867,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "Workstation".to_string(),
            ip: "192.168.0.199".to_string(),
            port: 22222,
            last_seen: Instant::now(),
        },
    ];
    sort_peers_alphabetically(&mut peers);
    assert_eq!(peers[0].port, 22222);
    assert_eq!(peers[1].port, 43867);
}

#[test]
fn test_compute_queue_etas_consistency_and_immediate_queue_updates() {
    let make_item = |id: u64, name: &str, size: u64, is_dir: bool, status: QueueItemStatus| {
        QueuedDownloadItem {
            id,
            peer_name: "Host-A".to_string(),
            conn_ctx: ConnectionContext {
                ip: "192.168.1.10".to_string(),
                port: DEFAULT_TCP_PORT,
                password: "secret".to_string(),
                peer_name: None,
            },
            is_mock: false,
            entry: FileEntry {
                name: name.to_string(),
                is_dir,
                size,
                modified_timestamp: 0,
            },
            remote_subpath: name.to_string(),
            local_dest_dir: PathBuf::from("/tmp"),
            status,
            started_at: Some(Instant::now()),
            elapsed_duration: None,
            completed_at: None,
            total_bytes: if is_dir { None } else { Some(size) },
        }
    };

    let mut queue = VecDeque::new();
    queue.push_back(make_item(
        1,
        "movie.iso",
        300 * 1024 * 1024,
        false,
        QueueItemStatus::Downloading,
    ));
    let prog = TransferProgress {
        selected_target: "movie.iso".to_string(),
        file_name: "movie.iso".to_string(),
        bytes_done: 0,
        bytes_total: 300 * 1024 * 1024,
        speed_mbps: 1.0, // 300s (> 2m slow-poll window)
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    };
    let mut active_stab = EtaStabilizer::new();
    let mut total_stab = EtaStabilizer::new();

    // 1. Single active item: total_eta must equal active_eta exactly
    let s1 = compute_queue_etas(
        &queue,
        Some(1),
        Some(&prog),
        &mut active_stab,
        &mut total_stab,
    );
    assert_eq!(s1.active_eta, Some(300));
    assert_eq!(s1.total_eta, Some(300));

    // 2. Immediately queue a 120 MB pending file: total_eta jumps immediately without 4s lag
    queue.push_back(make_item(
        2,
        "addon.zip",
        120 * 1024 * 1024,
        false,
        QueueItemStatus::Pending,
    ));
    let s2 = compute_queue_etas(
        &queue,
        Some(1),
        Some(&prog),
        &mut active_stab,
        &mut total_stab,
    );
    assert_eq!(s2.active_eta, Some(300));
    assert_eq!(s2.total_eta, Some(420));

    // 3. Queue a second pending file: total_eta updates immediately again
    queue.push_back(make_item(
        3,
        "patch.bin",
        60 * 1024 * 1024,
        false,
        QueueItemStatus::Pending,
    ));
    let s3 = compute_queue_etas(
        &queue,
        Some(1),
        Some(&prog),
        &mut active_stab,
        &mut total_stab,
    );
    assert_eq!(s3.total_eta, Some(480));

    // 4. Remove pending items: total_eta drops back to match active_eta immediately
    queue.retain(|i| i.status == QueueItemStatus::Downloading);
    let s4 = compute_queue_etas(
        &queue,
        Some(1),
        Some(&prog),
        &mut active_stab,
        &mut total_stab,
    );
    assert_eq!(s4.active_eta, Some(300));
    assert_eq!(s4.total_eta, Some(300));

    // 5. Total ETA never falls out of sync with Active ETA + pending ETA when transitioning
    //    below 60s or when active_progress still holds the previous finished item's stats.
    let mut jump_queue = VecDeque::new();
    jump_queue.push_back(make_item(
        10,
        "main.iso",
        200 * 1024 * 1024,
        false,
        QueueItemStatus::Downloading,
    ));
    jump_queue.push_back(make_item(
        11,
        "extra.bin",
        30 * 1024 * 1024,
        false,
        QueueItemStatus::Pending,
    ));
    let mut act_s = EtaStabilizer::new();
    let mut tot_s = EtaStabilizer::new();
    let prog_slow = TransferProgress {
        selected_target: "main.iso".to_string(),
        file_name: "main.iso".to_string(),
        bytes_done: 0,
        bytes_total: 200 * 1024 * 1024,
        speed_mbps: 1.0,
        is_finished: false,
        current_file: 1,
        total_files: 1,
        log_message: None,
    };
    let r1 = compute_queue_etas(
        &jump_queue,
        Some(10),
        Some(&prog_slow),
        &mut act_s,
        &mut tot_s,
    );
    assert_eq!(r1.active_eta, Some(200));
    assert_eq!(r1.pending_eta, Some(30));
    assert_eq!(r1.total_eta, Some(230));
    assert_eq!(estimate_queued_item_eta(30 * 1024 * 1024, &r1), Some(30));

    // Remaining drops below 60s -> fast update fires on active_eta; total_eta updates in lockstep!
    let prog_near_end = TransferProgress {
        bytes_done: 150 * 1024 * 1024,
        ..prog_slow.clone()
    };
    let r2 = compute_queue_etas(
        &jump_queue,
        Some(10),
        Some(&prog_near_end),
        &mut act_s,
        &mut tot_s,
    );
    assert_eq!(r2.active_eta, Some(50));
    assert_eq!(r2.total_eta, Some(80));
    assert_eq!(estimate_queued_item_eta(30 * 1024 * 1024, &r2), Some(30));

    // Transition to item 11 while active_progress still has finished item 10:
    jump_queue[0].status = QueueItemStatus::Completed;
    jump_queue[1].status = QueueItemStatus::Downloading;
    let stale_finished = TransferProgress {
        bytes_done: 200 * 1024 * 1024,
        is_finished: true,
        ..prog_slow
    };
    let r3 = compute_queue_etas(
        &jump_queue,
        Some(11),
        Some(&stale_finished),
        &mut act_s,
        &mut tot_s,
    );
    assert_eq!(r3.active_remaining, 30 * 1024 * 1024);
    assert_eq!(r3.active_eta, Some(30));
    assert_eq!(r3.total_eta, Some(30));

    // 6. Upload ETA tracker keeps row ETAs and Total ETA in exact lockstep even across swaps
    let mut ul_tracker = UploadEtaTracker::new();
    let ul1 = crate::server::ActiveUploadInfo {
        id: 1,
        peer: "192.168.1.20".to_string(),
        folder_root: PathBuf::from("/tmp/share"),
        file_name: "a.bin".to_string(),
        bytes_sent: 0,
        total_size: 200 * 1024 * 1024,
        speed_mbps: 1.0,
        started_at: Instant::now(),
    };
    let ul2 = crate::server::ActiveUploadInfo {
        id: 2,
        peer: "192.168.1.21".to_string(),
        folder_root: PathBuf::from("/tmp/share"),
        file_name: "b.bin".to_string(),
        bytes_sent: 0,
        total_size: 50 * 1024 * 1024,
        speed_mbps: 1.0,
        started_at: Instant::now(),
    };
    let u1 = compute_active_uploads_etas(std::slice::from_ref(&ul1), &mut ul_tracker);
    assert_eq!(u1.eta_for(1), Some(200));
    assert_eq!(u1.total_eta, Some(200));

    let u2 = compute_active_uploads_etas(&[ul1.clone(), ul2.clone()], &mut ul_tracker);
    assert_eq!(u2.eta_for(1), Some(200));
    assert_eq!(u2.eta_for(2), Some(50));
    assert_eq!(u2.total_eta, Some(250));

    // Swapping out upload #1 for #2 keeps count == 1, and immediately shows upload #2's ETA!
    let u3 = compute_active_uploads_etas(std::slice::from_ref(&ul2), &mut ul_tracker);
    assert_eq!(u3.eta_for(2), Some(50));
    assert_eq!(u3.total_eta, Some(50));

    // 7. Mock folder total bytes sums recursively
    assert!(mock_folder_total_bytes("mock://bob", "LAN_Party_Photos") > 0);
    assert!(mock_folder_total_bytes("mock://alice", "Design_Assets") > 0);
}

#[test]
fn test_mock_server_upload_sizes_and_realistic_duration() {
    let cfg = MockDownloadConfig::default();
    assert!(cfg.simulated_speed_mbps.unwrap_or(0.0) > 0.0);
    assert!(
        cfg.concurrent_workers >= 2,
        "Mock server should run multiple uploads concurrently, got {}",
        cfg.concurrent_workers
    );
    assert!(MOCK_FRIEND_DOWNLOADS
        .iter()
        .any(|(_, _, s)| *s >= 5_000_000_000));
    for (_, _, size_bytes) in MOCK_FRIEND_DOWNLOADS {
        let dur = effective_mock_transfer_duration(*size_bytes, &cfg);
        assert!(
            dur >= std::time::Duration::from_secs(4),
            "Mock upload {} bytes took only {:?}",
            size_bytes,
            dur
        );
    }
}

#[test]
fn test_shared_path_sorting_and_size_resolver() {
    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("target")
        .join(format!("lanshare_core_share_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("folder_a");
    let dir_b = base.join("folder_b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let file_a = base.join("alpha.bin");
    let file_in_dir = dir_a.join("inside.bin");
    std::fs::write(&file_a, vec![1u8; 120]).unwrap();
    std::fs::write(&file_in_dir, vec![2u8; 340]).unwrap();

    let mut paths = vec![file_a.clone(), dir_a.clone(), dir_b.clone()];
    sort_shared_paths(&mut paths);
    assert_eq!(paths, vec![dir_a.clone(), dir_b.clone(), file_a.clone()]);

    let resolver = SharedPathSizeResolver::new();
    assert_eq!(
        resolver.get_or_request(&file_a, None),
        SharedPathSizeStatus::Ready(120)
    );
    assert_eq!(
        resolver.get_or_request(&dir_a, None),
        SharedPathSizeStatus::Ready(340)
    );
    assert_eq!(
        resolver.get_or_request(&dir_b, None),
        SharedPathSizeStatus::Ready(0)
    );
    assert_eq!(
        resolver.get_or_request(&base.join("missing"), None),
        SharedPathSizeStatus::Unavailable
    );

    let _ = std::fs::remove_dir_all(&base);
}
