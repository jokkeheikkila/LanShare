use super::{format_file_size, sort_peers_alphabetically, Local};
use crate::client::TransferProgress;
use crate::protocol::{DiscoveredPeer, FileEntry, DEFAULT_TCP_PORT};
use crate::security::{ensure_safe_client_dest_path, sanitize_client_relative_path};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn default_mock_peers() -> Vec<DiscoveredPeer> {
    let mut list = vec![
        DiscoveredPeer {
            host_name: "Mock-Gaming-PC (Test Mode)".to_string(),
            ip: "mock://gaming-pc".to_string(),
            port: DEFAULT_TCP_PORT,
            last_seen: Instant::now(),
        },
        DiscoveredPeer {
            host_name: "Alice-Laptop (Test Mode)".to_string(),
            ip: "mock://alice-laptop".to_string(),
            port: DEFAULT_TCP_PORT,
            last_seen: Instant::now(),
        },
    ];
    sort_peers_alphabetically(&mut list);
    list
}

pub fn mock_directory_entries(mock_ip: &str, subpath: &str) -> Vec<FileEntry> {
    let clean = subpath.trim_matches('/');
    let now_ts = 1_730_000_000u64;

    if mock_ip.contains("alice") {
        return match clean {
            "" => vec![
                FileEntry {
                    name: "Design_Assets".to_string(),
                    is_dir: true,
                    size: 0,
                    modified_timestamp: now_ts - 1200,
                },
                FileEntry {
                    name: "Shared_Notes.md".to_string(),
                    is_dir: false,
                    size: 24_576,
                    modified_timestamp: now_ts - 400,
                },
                FileEntry {
                    name: "Demo_Reel_1080p.mp4".to_string(),
                    is_dir: false,
                    size: 92 * 1024 * 1024,
                    modified_timestamp: now_ts - 800,
                },
            ],
            "Design_Assets" => vec![
                FileEntry {
                    name: "ui_mockups.fig".to_string(),
                    is_dir: false,
                    size: 18 * 1024 * 1024,
                    modified_timestamp: now_ts - 1500,
                },
                FileEntry {
                    name: "icons_pack.zip".to_string(),
                    is_dir: false,
                    size: 6 * 1024 * 1024,
                    modified_timestamp: now_ts - 1400,
                },
            ],
            _ => Vec::new(),
        };
    }

    match clean {
        "" => vec![
            FileEntry {
                name: "Games_Patches".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 3600,
            },
            FileEntry {
                name: "LAN_Party_Photos".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 7200,
            },
            FileEntry {
                name: "Maps_And_Mods".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 10800,
            },
            FileEntry {
                name: "Massive_Assets_25k_Files".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 500,
            },
            FileEntry {
                name: "Huge_Files_Archive".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 300,
            },
            FileEntry {
                name: "HighRes_Wallpaper_Pack.zip".to_string(),
                is_dir: false,
                size: 128 * 1024 * 1024,
                modified_timestamp: now_ts - 1800,
            },
            FileEntry {
                name: "Soundtrack_Mix.flac".to_string(),
                is_dir: false,
                size: 64 * 1024 * 1024,
                modified_timestamp: now_ts - 2400,
            },
            FileEntry {
                name: "Tournament_Brackets.pdf".to_string(),
                is_dir: false,
                size: 4_404_019,
                modified_timestamp: now_ts - 900,
            },
            FileEntry {
                name: "Server_Rules.txt".to_string(),
                is_dir: false,
                size: 12_480,
                modified_timestamp: now_ts - 600,
            },
        ],
        "Games_Patches" => vec![
            FileEntry {
                name: "balance_update.pak".to_string(),
                is_dir: false,
                size: 89_653_248,
                modified_timestamp: now_ts - 4000,
            },
            FileEntry {
                name: "patch_v1.4_hotfix.bin".to_string(),
                is_dir: false,
                size: 47_185_920,
                modified_timestamp: now_ts - 3800,
            },
            FileEntry {
                name: "changelog.txt".to_string(),
                is_dir: false,
                size: 8_192,
                modified_timestamp: now_ts - 3600,
            },
        ],
        "LAN_Party_Photos" => vec![
            FileEntry {
                name: "Day_1".to_string(),
                is_dir: true,
                size: 0,
                modified_timestamp: now_ts - 8000,
            },
            FileEntry {
                name: "group_banner.png".to_string(),
                is_dir: false,
                size: 10_276_044,
                modified_timestamp: now_ts - 7200,
            },
        ],
        "LAN_Party_Photos/Day_1" => vec![
            FileEntry {
                name: "setup_01.jpg".to_string(),
                is_dir: false,
                size: 6_815_744,
                modified_timestamp: now_ts - 8400,
            },
            FileEntry {
                name: "setup_02.jpg".to_string(),
                is_dir: false,
                size: 7_444_889,
                modified_timestamp: now_ts - 8200,
            },
            FileEntry {
                name: "team_photo.png".to_string(),
                is_dir: false,
                size: 14_889_779,
                modified_timestamp: now_ts - 8000,
            },
        ],
        "Maps_And_Mods" => vec![
            FileEntry {
                name: "custom_arena_v2.map".to_string(),
                is_dir: false,
                size: 33_554_432,
                modified_timestamp: now_ts - 12000,
            },
            FileEntry {
                name: "hd_textures.pak".to_string(),
                is_dir: false,
                size: 157_286_400,
                modified_timestamp: now_ts - 11000,
            },
        ],
        "Massive_Assets_25k_Files" => (1..=25_000)
            .map(|i| FileEntry {
                name: format!("asset_{:05}.bin", i),
                is_dir: false,
                size: 512 + ((i as u64 * 47) % 8192),
                modified_timestamp: now_ts - (i as u64 % 86400),
            })
            .collect(),
        "Huge_Files_Archive" => vec![
            FileEntry {
                name: "Linux_Enterprise_Server.iso".to_string(),
                is_dir: false,
                size: 4_700_000_000,
                modified_timestamp: now_ts - 5000,
            },
            FileEntry {
                name: "Raw_4K_Video_Footage.tar".to_string(),
                is_dir: false,
                size: 14_500_000_000,
                modified_timestamp: now_ts - 4200,
            },
            FileEntry {
                name: "Database_Backup_Full.dump".to_string(),
                is_dir: false,
                size: 42_000_000_000,
                modified_timestamp: now_ts - 2100,
            },
            FileEntry {
                name: "Virtual_Lab_Cluster.vmdk".to_string(),
                is_dir: false,
                size: 85_000_000_000,
                modified_timestamp: now_ts - 1000,
            },
        ],
        _ => Vec::new(),
    }
}

pub fn collect_mock_folder_files(
    mock_ip: &str,
    subpath: &str,
    rel_prefix: &str,
    out: &mut Vec<(String, u64)>,
) {
    for entry in mock_directory_entries(mock_ip, subpath) {
        let child_sub = if subpath.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", subpath.trim_matches('/'), entry.name)
        };
        let child_rel = if rel_prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", rel_prefix, entry.name)
        };
        if entry.is_dir {
            collect_mock_folder_files(mock_ip, &child_sub, &child_rel, out);
        } else {
            out.push((child_rel, entry.size));
        }
    }
}

/// Returns true when `TransferProgress.file_name` indicates waiting for network or host recovery.
pub fn is_transfer_waiting_status(status: &str) -> bool {
    status.starts_with("Network interrupted") || status.starts_with("Waiting for network/host")
}

/// Returns true when `TransferProgress.file_name` indicates SHA-256 resume verification is running.
pub fn is_transfer_verifying_status(status: &str) -> bool {
    status.starts_with("Verifying ")
}

/// Simulation timing and dummy outage controls for `--test` client downloads.
#[derive(Clone, Copy, Debug)]
pub struct MockClientDownloadConfig {
    pub step_sleep_ms: u64,
    pub batch_sleep_ms: u64,
    pub simulate_interruptions: bool,
    pub outage_retry_delays: [Duration; 2],
}

impl Default for MockClientDownloadConfig {
    fn default() -> Self {
        Self {
            step_sleep_ms: if cfg!(test) { 1 } else { 65 },
            batch_sleep_ms: 15,
            simulate_interruptions: !cfg!(test),
            outage_retry_delays: [Duration::from_millis(1200), Duration::from_millis(2000)],
        }
    }
}

struct MockOutageParams<'a> {
    mock_ip: &'a str,
    selected_target: &'a str,
    file_name: &'a str,
    bytes_done: u64,
    bytes_total: u64,
    resume_offset_bytes: u64,
    current_file: usize,
    total_files: usize,
}

fn format_mock_delay(d: Duration) -> String {
    if d.as_secs() >= 1 {
        format!("{}s", d.as_secs())
    } else {
        format!("{}ms", d.as_millis().max(1))
    }
}

async fn wait_mock_step_or_cancel(
    delay: Duration,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    if *cancel_rx.borrow() {
        return Err("Transfer cancelled by user.".to_string());
    }
    tokio::select! {
        _ = cancel_rx.changed() => Err("Transfer cancelled by user.".to_string()),
        _ = tokio::time::sleep(delay) => Ok(()),
    }
}

async fn simulate_mock_network_outage(
    params: &MockOutageParams<'_>,
    retry_delays: [Duration; 2],
    prog_tx: &tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<Duration, String> {
    let outage_start = Instant::now();
    let stages = [
        (
            "Network interrupted",
            format!("Connection reset by peer during '{}'", params.file_name),
            retry_delays[0],
        ),
        (
            "Waiting for network/host",
            "Host unreachable".to_string(),
            retry_delays[1],
        ),
    ];

    for (idx, (prefix, reason, delay)) in stages.iter().enumerate() {
        let attempt = idx + 1;
        let delay_label = format_mock_delay(*delay);
        let _ = prog_tx.send(TransferProgress {
            selected_target: params.selected_target.to_string(),
            file_name: format!(
                "{} ({}). Reconnecting in {} (attempt #{})...",
                prefix, params.mock_ip, delay_label, attempt
            ),
            bytes_done: params.bytes_done,
            bytes_total: params.bytes_total,
            speed_mbps: 0.0,
            is_finished: false,
            current_file: params.current_file,
            total_files: params.total_files,
            log_message: Some(format!(
                "[Mock] {} ({}). Retrying in {} (attempt #{}) — {}",
                prefix, params.mock_ip, delay_label, attempt, reason
            )),
        });
        wait_mock_step_or_cancel(*delay, cancel_rx).await?;
    }

    let _ = prog_tx.send(TransferProgress {
        selected_target: params.selected_target.to_string(),
        file_name: params.file_name.to_string(),
        bytes_done: params.bytes_done,
        bytes_total: params.bytes_total,
        speed_mbps: 0.0,
        is_finished: false,
        current_file: params.current_file,
        total_files: params.total_files,
        log_message: Some(format!(
            "[Mock] Reconnected to '{}' — resuming '{}' from {}",
            params.mock_ip,
            params.file_name,
            format_file_size(params.resume_offset_bytes)
        )),
    });

    Ok(outage_start.elapsed())
}

pub async fn simulate_mock_download(
    mock_ip: &str,
    entry: FileEntry,
    subpath: String,
    dest_dir: PathBuf,
    prog_tx: tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    cancel_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    simulate_mock_download_with_config(
        mock_ip,
        entry,
        subpath,
        dest_dir,
        prog_tx,
        cancel_rx,
        MockClientDownloadConfig::default(),
    )
    .await
}

/// Runs a simulated `--test` client download using the supplied timing and outage config.
pub async fn simulate_mock_download_with_config(
    mock_ip: &str,
    entry: FileEntry,
    subpath: String,
    dest_dir: PathBuf,
    prog_tx: tokio::sync::mpsc::UnboundedSender<TransferProgress>,
    mut cancel_rx: tokio::sync::watch::Receiver<bool>,
    config: MockClientDownloadConfig,
) -> Result<(), String> {
    let selected_target = entry.name.clone();

    let files: Vec<(String, PathBuf, u64)> = if entry.is_dir {
        let base_folder = sanitize_client_relative_path(&dest_dir, &entry.name)?;
        let mut rel_files = Vec::new();
        collect_mock_folder_files(mock_ip, &subpath, "", &mut rel_files);
        let mut list = Vec::new();
        for (rel, sz) in rel_files {
            let local_path = sanitize_client_relative_path(&base_folder, &rel)?;
            list.push((rel, local_path, sz));
        }
        list
    } else {
        let local_path = sanitize_client_relative_path(&dest_dir, &entry.name)?;
        vec![(entry.name.clone(), local_path, entry.size)]
    };

    let total_folder_bytes: u64 = if entry.is_dir {
        files.iter().map(|(_, _, sz)| *sz).sum()
    } else {
        entry.size
    };
    let mut folder_bytes_done = 0u64;

    let total_files = files.len().max(1);
    let mut paused_duration = Duration::ZERO;
    let mut outage_triggered = false;

    if total_files > 500 {
        // High-throughput simulation for massive batch folder transfers (e.g. 25,000 small files)
        let batch_size = 25;
        let start_instant = Instant::now();
        for (idx, (file_name, local_path, total_size)) in files.iter().enumerate() {
            let file_index = idx + 1;
            if *cancel_rx.borrow() {
                return Err("Transfer cancelled by user.".to_string());
            }

            folder_bytes_done += *total_size;

            let is_batch_end = file_index % batch_size == 0 || file_index == total_files;
            if is_batch_end {
                wait_mock_step_or_cancel(
                    Duration::from_millis(config.batch_sleep_ms),
                    &mut cancel_rx,
                )
                .await?;

                let elapsed_secs = start_instant
                    .elapsed()
                    .saturating_sub(paused_duration)
                    .as_secs_f32()
                    .max(0.001);
                let speed_mbps =
                    ((folder_bytes_done as f32 / (1024.0 * 1024.0)) / elapsed_secs).max(0.1);
                let _ = prog_tx.send(TransferProgress {
                    selected_target: selected_target.clone(),
                    file_name: file_name.clone(),
                    bytes_done: folder_bytes_done,
                    bytes_total: total_folder_bytes,
                    speed_mbps,
                    is_finished: false,
                    current_file: file_index,
                    total_files,
                    log_message: None,
                });

                if config.simulate_interruptions
                    && !outage_triggered
                    && file_index >= total_files / 2
                    && file_index < total_files
                {
                    outage_triggered = true;
                    paused_duration += simulate_mock_network_outage(
                        &MockOutageParams {
                            mock_ip,
                            selected_target: &selected_target,
                            file_name,
                            bytes_done: folder_bytes_done,
                            bytes_total: total_folder_bytes,
                            resume_offset_bytes: folder_bytes_done,
                            current_file: file_index,
                            total_files,
                        },
                        config.outage_retry_delays,
                        &prog_tx,
                        &mut cancel_rx,
                    )
                    .await?;
                }
            }

            // Write sample files to disk without cluttering the filesystem with tens of thousands of inodes
            if file_index <= 5 || file_index == total_files {
                ensure_safe_client_dest_path(local_path)?;
                let placeholder = format!(
                    "LanShare simulated test file: {}\nSimulated size: {} bytes\n",
                    file_name, total_size
                );
                let _ = tokio::fs::write(local_path, placeholder.as_bytes()).await;
            }
        }
    } else {
        let sleep_ms = config.step_sleep_ms;
        // Realistic simulated LAN transfer speed cap: ~75 MB/s (restricts huge files from finishing instantly)
        let max_speed_bytes_per_sec = 75 * 1024 * 1024u64;
        let max_step_bytes = (max_speed_bytes_per_sec * sleep_ms) / 1000;
        let start_instant = Instant::now();
        let mid_file_idx = total_files.div_ceil(2).max(1);

        for (idx, (file_name, local_path, total_size)) in files.iter().enumerate() {
            let file_index = idx + 1;
            let size = (*total_size).max(1024);

            ensure_safe_client_dest_path(local_path)?;

            // Restrict speed for large/huge files so simulation runs at realistic LAN speeds (~75 MB/s)
            let min_steps = 18u64;
            let step_bytes = (size / min_steps).min(max_step_bytes).max(1024);
            let mut steps = size.div_ceil(step_bytes);
            steps = steps.max(min_steps);
            if cfg!(test) {
                steps = steps.min(20);
            }
            let mid_step = (steps / 2).max(1);

            for step in 1..=steps {
                wait_mock_step_or_cancel(Duration::from_millis(sleep_ms), &mut cancel_rx).await?;

                let file_step_done = if step == steps {
                    *total_size
                } else {
                    (*total_size).min(step_bytes * step)
                };
                let elapsed_secs = start_instant
                    .elapsed()
                    .saturating_sub(paused_duration)
                    .as_secs_f32()
                    .max(0.001);
                let cur_bytes_done = if entry.is_dir {
                    folder_bytes_done + file_step_done
                } else {
                    file_step_done
                };
                let speed_mbps =
                    ((cur_bytes_done as f32 / (1024.0 * 1024.0)) / elapsed_secs).max(0.1);
                let is_last_step = step == steps;
                let is_all_finished = is_last_step && file_index == total_files && !entry.is_dir;

                let (bytes_done, bytes_total) = if entry.is_dir {
                    let rep_tot = if total_folder_bytes > 0 {
                        total_folder_bytes
                    } else {
                        total_files as u64
                    };
                    let rep_done = if total_folder_bytes > 0 {
                        folder_bytes_done + file_step_done
                    } else {
                        file_index as u64
                    };
                    (rep_done, rep_tot)
                } else {
                    (file_step_done, *total_size)
                };

                let _ = prog_tx.send(TransferProgress {
                    selected_target: selected_target.clone(),
                    file_name: file_name.clone(),
                    bytes_done,
                    bytes_total,
                    speed_mbps,
                    is_finished: is_all_finished,
                    current_file: file_index,
                    total_files,
                    log_message: if is_last_step && !entry.is_dir {
                        Some(format!(
                            "[Mock] Downloaded '{}' ({})",
                            file_name,
                            format_file_size(*total_size)
                        ))
                    } else {
                        None
                    },
                });

                if config.simulate_interruptions
                    && !outage_triggered
                    && file_index == mid_file_idx
                    && step == mid_step
                {
                    outage_triggered = true;
                    paused_duration += simulate_mock_network_outage(
                        &MockOutageParams {
                            mock_ip,
                            selected_target: &selected_target,
                            file_name,
                            bytes_done,
                            bytes_total,
                            resume_offset_bytes: file_step_done,
                            current_file: file_index,
                            total_files,
                        },
                        config.outage_retry_delays,
                        &prog_tx,
                        &mut cancel_rx,
                    )
                    .await?;
                }
            }

            if entry.is_dir {
                folder_bytes_done += *total_size;
            }

            // Write lightweight placeholder file in test download folder
            let placeholder = format!(
                "LanShare simulated test file: {}\nSimulated size: {} bytes\n",
                file_name, total_size
            );
            let _ = tokio::fs::write(local_path, placeholder.as_bytes()).await;
        }
    }

    if entry.is_dir {
        let final_bytes = if total_folder_bytes > 0 {
            total_folder_bytes
        } else {
            total_files as u64
        };
        let _ = prog_tx.send(TransferProgress {
            selected_target,
            file_name: format!("Folder '{}' (all files complete)", entry.name),
            bytes_done: final_bytes,
            bytes_total: final_bytes,
            speed_mbps: 0.0,
            is_finished: true,
            current_file: total_files,
            total_files,
            log_message: Some(format!(
                "[Mock] Finished downloading folder '{}' ({} files total)",
                entry.name, total_files
            )),
        });
    }

    Ok(())
}

/// Computes the total byte size of a simulated mock folder recursively.
pub fn mock_folder_total_bytes(mock_ip: &str, subpath: &str) -> u64 {
    let clean = subpath.trim_matches('/');
    let mut total = 0u64;
    let mut stack = vec![clean.to_string()];
    while let Some(dir) = stack.pop() {
        for entry in mock_directory_entries(mock_ip, &dir) {
            if entry.is_dir {
                let child = if dir.is_empty() {
                    entry.name
                } else {
                    format!("{}/{}", dir, entry.name)
                };
                stack.push(child);
            } else {
                total = total.saturating_add(entry.size);
            }
        }
    }
    total
}

pub(super) const MOCK_FRIEND_DOWNLOADS: &[(&str, &str, u64)] = &[
    (
        "Alice-Laptop (192.168.1.42)",
        "vacation_highlights.mp4",
        6_400_000_000,
    ),
    (
        "Bob-Deck (192.168.1.77)",
        "party_playlist.zip",
        1_450_000_000,
    ),
    (
        "Charlie-Workstation (192.168.1.105)",
        "4k_raw_footage_bundle.tar.zst",
        14_800_000_000,
    ),
    (
        "Diana-Mini (192.168.1.63)",
        "retro_pixel_pack.tar.gz",
        720_000_000,
    ),
    (
        "Eve-MacBook (192.168.1.91)",
        "full_studio_backup.iso",
        9_200_000_000,
    ),
    (
        "Frank-LinuxBox (192.168.1.118)",
        "weekend_photos_raw.zip",
        3_850_000_000,
    ),
];

/// Timing configuration for simulated friend downloads in `--test` mode.
#[derive(Clone, Copy, Debug)]
pub struct MockDownloadConfig {
    pub initial_delay: std::time::Duration,
    pub transfer_duration: std::time::Duration,
    /// When set, derives realistic transfer duration from `size_bytes / (speed * 1 MiB/s)`
    /// (clamped to 4–120s) instead of using the fixed `transfer_duration`.
    pub simulated_speed_mbps: Option<f32>,
    /// Number of concurrent mock friend uploads running in parallel (`>= 1`).
    pub concurrent_workers: usize,
    pub between_delay: std::time::Duration,
    pub max_events: Option<usize>,
    pub simulate_interruptions: bool,
    pub interruption_delay: std::time::Duration,
}

impl Default for MockDownloadConfig {
    fn default() -> Self {
        Self {
            initial_delay: std::time::Duration::from_millis(900),
            transfer_duration: std::time::Duration::from_secs(12),
            simulated_speed_mbps: Some(65.0),
            concurrent_workers: 3,
            between_delay: std::time::Duration::from_millis(2500),
            max_events: None,
            simulate_interruptions: true,
            interruption_delay: std::time::Duration::from_millis(2500),
        }
    }
}

pub(super) fn effective_mock_transfer_duration(
    size_bytes: u64,
    config: &MockDownloadConfig,
) -> std::time::Duration {
    if let Some(speed_mbps) = config.simulated_speed_mbps.filter(|s| *s > 0.0) {
        let secs = (size_bytes as f64) / (speed_mbps as f64 * 1024.0 * 1024.0);
        std::time::Duration::from_secs_f64(secs.clamp(4.0, 120.0))
    } else {
        config.transfer_duration
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MockTransferOutcome {
    Completed,
    ServerStopped,
    ShareRemoved,
}

fn push_mock_server_log(
    log_tx: &tokio::sync::mpsc::UnboundedSender<crate::server::ServerLogEvent>,
    message: String,
    is_error: bool,
) {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
    let _ = log_tx.send(crate::server::ServerLogEvent {
        timestamp,
        message,
        is_error,
    });
}

async fn wait_mock_delay(
    duration: std::time::Duration,
    is_running: &std::sync::atomic::AtomicBool,
    registry_notify_rx: &mut tokio::sync::watch::Receiver<u64>,
    wake_on_registry_change: bool,
) -> bool {
    let deadline = tokio::time::Instant::now() + duration;
    let slice = std::time::Duration::from_millis(100);
    loop {
        if !is_running.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return true;
        }
        let step = (deadline - now).min(slice);
        if wake_on_registry_change {
            tokio::select! {
                _ = tokio::time::sleep(step) => {}
                res = registry_notify_rx.changed() => {
                    if res.is_ok() {
                        return is_running.load(std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        } else {
            tokio::time::sleep(step).await;
        }
    }
}

async fn wait_mock_transfer(
    duration: std::time::Duration,
    is_running: &std::sync::atomic::AtomicBool,
    shared_folders: &std::sync::RwLock<Vec<std::path::PathBuf>>,
    root: &std::path::Path,
    registry_notify_rx: &mut tokio::sync::watch::Receiver<u64>,
    progress_range: Option<(&crate::server::ActiveDownloadGuard, u64, u64, f32)>,
) -> MockTransferOutcome {
    let start = tokio::time::Instant::now();
    let deadline = start + duration;
    let slice = std::time::Duration::from_millis(100);
    loop {
        if !is_running.load(std::sync::atomic::Ordering::Relaxed) {
            return MockTransferOutcome::ServerStopped;
        }
        let still_shared = shared_folders
            .read()
            .map(|list| list.iter().any(|p| p == root))
            .unwrap_or(false);
        if !still_shared {
            return MockTransferOutcome::ShareRemoved;
        }
        let now = tokio::time::Instant::now();
        if let Some((guard, from_bytes, to_bytes, speed_mbps)) = progress_range {
            let frac = if duration.is_zero() {
                1.0
            } else {
                (now.saturating_duration_since(start).as_secs_f64() / duration.as_secs_f64())
                    .clamp(0.0, 1.0)
            };
            let current = from_bytes + ((to_bytes.saturating_sub(from_bytes)) as f64 * frac) as u64;
            guard.update_progress(current, speed_mbps);
        }
        if now >= deadline {
            return MockTransferOutcome::Completed;
        }
        let step = (deadline - now).min(slice);
        tokio::select! {
            _ = tokio::time::sleep(step) => {}
            _ = registry_notify_rx.changed() => {}
        }
    }
}

fn push_mock_abort_log(
    log_tx: &tokio::sync::mpsc::UnboundedSender<crate::server::ServerLogEvent>,
    outcome: MockTransferOutcome,
    file_label: &str,
    peer: &str,
) -> bool {
    match outcome {
        MockTransferOutcome::Completed => false,
        MockTransferOutcome::ServerStopped => {
            push_mock_server_log(
                log_tx,
                format!("Server stopped: aborted download stream of '{file_label}' to {peer}"),
                true,
            );
            true
        }
        MockTransferOutcome::ShareRemoved => {
            push_mock_server_log(
                log_tx,
                format!("Share removed: aborted download stream of '{file_label}' to {peer}"),
                true,
            );
            false
        }
    }
}

struct MockServerTransferCtx<'a> {
    config: MockDownloadConfig,
    simulate_drop: bool,
    peer: &'a str,
    file_label: &'a str,
    size_label: &'a str,
    size_bytes: u64,
    guard: &'a crate::server::ActiveDownloadGuard,
    is_running: &'a std::sync::atomic::AtomicBool,
    shared_folders: &'a std::sync::RwLock<Vec<std::path::PathBuf>>,
    root: &'a std::path::Path,
    registry_notify_rx: &'a mut tokio::sync::watch::Receiver<u64>,
    log_tx: &'a tokio::sync::mpsc::UnboundedSender<crate::server::ServerLogEvent>,
}

async fn run_single_mock_server_transfer(ctx: MockServerTransferCtx<'_>) -> bool {
    let transfer_duration = effective_mock_transfer_duration(ctx.size_bytes, &ctx.config);
    let first_phase = if ctx.simulate_drop {
        transfer_duration / 2
    } else {
        transfer_duration
    };
    let total_secs = transfer_duration.as_secs_f64().max(0.05);
    let sim_speed = (ctx.size_bytes as f64 / (1024.0 * 1024.0 * total_secs)) as f32;
    let mid_bytes = if ctx.simulate_drop {
        ctx.size_bytes / 2
    } else {
        ctx.size_bytes
    };

    let outcome = wait_mock_transfer(
        first_phase,
        ctx.is_running,
        ctx.shared_folders,
        ctx.root,
        ctx.registry_notify_rx,
        Some((ctx.guard, 0, mid_bytes, sim_speed)),
    )
    .await;
    if outcome != MockTransferOutcome::Completed {
        return push_mock_abort_log(ctx.log_tx, outcome, ctx.file_label, ctx.peer);
    }

    if ctx.simulate_drop {
        ctx.guard.update_progress(mid_bytes, 0.0);
        push_mock_server_log(
            ctx.log_tx,
            format!(
                "{} network interrupted while downloading '{}' (connection reset at 50%); waiting to resume...",
                ctx.peer, ctx.file_label
            ),
            true,
        );
        let outage_outcome = wait_mock_transfer(
            ctx.config.interruption_delay,
            ctx.is_running,
            ctx.shared_folders,
            ctx.root,
            ctx.registry_notify_rx,
            None,
        )
        .await;
        if outage_outcome != MockTransferOutcome::Completed {
            return push_mock_abort_log(ctx.log_tx, outage_outcome, ctx.file_label, ctx.peer);
        }

        push_mock_server_log(
            ctx.log_tx,
            format!("{} reconnected and resumed '{}'", ctx.peer, ctx.file_label),
            false,
        );

        let second_phase = transfer_duration.saturating_sub(first_phase);
        let resume_outcome = wait_mock_transfer(
            second_phase,
            ctx.is_running,
            ctx.shared_folders,
            ctx.root,
            ctx.registry_notify_rx,
            Some((ctx.guard, mid_bytes, ctx.size_bytes, sim_speed)),
        )
        .await;
        if resume_outcome != MockTransferOutcome::Completed {
            return push_mock_abort_log(ctx.log_tx, resume_outcome, ctx.file_label, ctx.peer);
        }
    }

    push_mock_server_log(
        ctx.log_tx,
        format!(
            "{} finished downloading '{}' ({})",
            ctx.peer, ctx.file_label, ctx.size_label
        ),
        false,
    );
    false
}

/// Runs simulated friend downloads from currently shared folders across `concurrent_workers`.
pub fn run_mock_server_downloads(
    handle: &crate::server::ServerHandle,
    config: MockDownloadConfig,
) -> impl std::future::Future<Output = ()> + Send + 'static {
    let is_running = handle.is_running.clone();
    let shared_folders = handle.shared_folders.clone();
    let log_tx = handle.log_tx.clone();
    let active_downloads = handle.active_downloads.clone();
    let active_folder_downloads = handle.active_folder_downloads.clone();
    let active_uploads = handle.active_uploads.clone();
    let registry_notify_tx = handle.registry_notify_tx.clone();

    async move {
        let workers = config.concurrent_workers.max(1);
        let next_idx = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let emitted_total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let mut join_set = tokio::task::JoinSet::new();
        for worker_id in 0..workers {
            let is_running = is_running.clone();
            let shared_folders = shared_folders.clone();
            let log_tx = log_tx.clone();
            let active_downloads = active_downloads.clone();
            let active_folder_downloads = active_folder_downloads.clone();
            let active_uploads = active_uploads.clone();
            let mut registry_notify_rx = registry_notify_tx.subscribe();
            let next_idx = next_idx.clone();
            let emitted_total = emitted_total.clone();

            join_set.spawn(async move {
                let stagger = config.initial_delay
                    + std::time::Duration::from_millis((worker_id as u64) * 900);
                if !wait_mock_delay(stagger, &is_running, &mut registry_notify_rx, false).await {
                    return;
                }

                loop {
                    if !is_running.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    if let Some(limit) = config.max_events {
                        if emitted_total.load(std::sync::atomic::Ordering::Relaxed) >= limit {
                            break;
                        }
                    }

                    let folders = shared_folders.read().map(|g| g.clone()).unwrap_or_default();
                    if folders.is_empty() {
                        if !wait_mock_delay(
                            config.between_delay,
                            &is_running,
                            &mut registry_notify_rx,
                            true,
                        )
                        .await
                        {
                            break;
                        }
                        continue;
                    }

                    let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let root = folders[idx % folders.len()].clone();
                    let (peer, dummy_file, size_bytes) =
                        MOCK_FRIEND_DOWNLOADS[idx % MOCK_FRIEND_DOWNLOADS.len()];
                    let simulate_drop =
                        config.simulate_interruptions && (idx + 1).is_multiple_of(2);

                    let folder_label = root
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("shared");
                    let file_label = format!("{folder_label}/{dummy_file}");
                    let size_label = format_file_size(size_bytes);

                    let guard = crate::server::ActiveDownloadGuard::new(
                        active_downloads.clone(),
                        active_folder_downloads.clone(),
                        active_uploads.clone(),
                        root.clone(),
                        peer.to_string(),
                        file_label.clone(),
                        0,
                        size_bytes,
                    );
                    push_mock_server_log(
                        &log_tx,
                        format!("{peer} started downloading '{file_label}' ({size_label})"),
                        false,
                    );

                    let should_stop = run_single_mock_server_transfer(MockServerTransferCtx {
                        config,
                        simulate_drop,
                        peer,
                        file_label: &file_label,
                        size_label: &size_label,
                        size_bytes,
                        guard: &guard,
                        is_running: &is_running,
                        shared_folders: &shared_folders,
                        root: &root,
                        registry_notify_rx: &mut registry_notify_rx,
                        log_tx: &log_tx,
                    })
                    .await;

                    drop(guard);
                    if should_stop {
                        break;
                    }
                    let done_events =
                        emitted_total.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if let Some(limit) = config.max_events {
                        if done_events >= limit {
                            break;
                        }
                    }

                    if !wait_mock_delay(
                        config.between_delay,
                        &is_running,
                        &mut registry_notify_rx,
                        false,
                    )
                    .await
                    {
                        break;
                    }
                }
            });
        }

        while join_set.join_next().await.is_some() {}
    }
}

/// Spawns simulated friend downloads onto the provided Tokio runtime for `--test` hosting.
pub fn spawn_mock_server_downloads(
    rt: &tokio::runtime::Runtime,
    handle: &crate::server::ServerHandle,
) {
    rt.spawn(run_mock_server_downloads(
        handle,
        MockDownloadConfig::default(),
    ));
}
