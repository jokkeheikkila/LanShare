use super::{LocalDateTime, QueueItemStatus, QueuedDownloadItem};
use crate::client::TransferProgress;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Formats an estimated remaining duration in either seconds, minutes, or hours.
/// Examples:
/// - Under 60 seconds: "45s"
/// - Under 60 minutes: "12m"
/// - 60 minutes or more: "1.5h" or "2h"
pub fn format_remaining_time(seconds: u64) -> String {
    if seconds < 60 {
        format!("{}s", seconds)
    } else if seconds < 3600 {
        let mins = (seconds as f64 / 60.0).round() as u64;
        format!("{}m", mins.max(1))
    } else {
        let hours = seconds as f64 / 3600.0;
        if hours >= 10.0 {
            format!("{:.0}h", hours.round())
        } else {
            let rounded = (hours * 10.0).round() / 10.0;
            if rounded.fract() == 0.0 {
                format!("{:.0}h", rounded)
            } else {
                format!("{:.1}h", rounded)
            }
        }
    }
}

/// Formats a completed download timestamp as local time (`HH:MM:SS`).
pub fn format_completed_timestamp(dt: LocalDateTime) -> String {
    dt.format("%H:%M:%S").to_string()
}

/// Calculates estimated remaining seconds given bytes remaining and speed in MB/s (MiB/s).
pub fn estimate_remaining_seconds(remaining_bytes: u64, speed_mbps: f32) -> Option<u64> {
    if speed_mbps > 0.001 && remaining_bytes > 0 {
        let bytes_per_sec = speed_mbps as f64 * 1024.0 * 1024.0;
        let secs = (remaining_bytes as f64 / bytes_per_sec).round() as u64;
        Some(secs.max(1))
    } else if remaining_bytes == 0 {
        Some(0)
    } else {
        None
    }
}

/// Calculates estimated remaining seconds for single and multi-file transfers, taking into
/// account byte transfer throughput as well as per-file processing rate when many small files are transferred.
pub fn estimate_folder_remaining_seconds(
    remaining_bytes: u64,
    speed_mbps: f32,
    current_file: usize,
    total_files: usize,
    elapsed_duration: Option<Duration>,
) -> Option<u64> {
    estimate_folder_remaining_seconds_with_done(
        0,
        remaining_bytes,
        speed_mbps,
        current_file,
        total_files,
        elapsed_duration,
    )
}

/// Calculates estimated remaining seconds for single and multi-file transfers, discounting
/// already-transferred byte duration so multi-gigabyte files never inflate per-file overhead
/// estimates across remaining small files.
pub fn estimate_folder_remaining_seconds_with_done(
    bytes_done: u64,
    remaining_bytes: u64,
    speed_mbps: f32,
    current_file: usize,
    total_files: usize,
    elapsed_duration: Option<Duration>,
) -> Option<u64> {
    const SMALL_FILE_AVG_THRESHOLD: u64 = 256 * 1024;
    const MAX_PER_FILE_OVERHEAD_SECS: f64 = 1.0;

    let byte_eta = estimate_remaining_seconds(remaining_bytes, speed_mbps);
    // Require at least 2 files visited (at least 1 file completed) before extrapolating per-file rate;
    // while `current_file == 1` is still streaming, 0 file transitions have completed.
    if total_files > 1 && current_file >= 2 {
        if let Some(elapsed) = elapsed_duration {
            let elapsed_secs = elapsed.as_secs_f64();
            if elapsed_secs >= 0.2 {
                let remaining_files = total_files.saturating_sub(current_file);
                if remaining_files == 0 && remaining_bytes == 0 {
                    return Some(0);
                }
                let avg_done_file_bytes = bytes_done / (current_file as u64);
                let use_small_file_rate =
                    byte_eta.is_none() || avg_done_file_bytes < SMALL_FILE_AVG_THRESHOLD;
                if use_small_file_rate {
                    let est_byte_secs = if bytes_done > 0 && speed_mbps > 0.001 {
                        let bytes_per_sec = speed_mbps as f64 * 1024.0 * 1024.0;
                        bytes_done as f64 / bytes_per_sec
                    } else {
                        0.0
                    };
                    let overhead_secs = (elapsed_secs - est_byte_secs).max(0.0);
                    let raw_per_file = overhead_secs / current_file as f64;
                    let time_per_file = if byte_eta.is_some() {
                        raw_per_file.min(MAX_PER_FILE_OVERHEAD_SECS)
                    } else {
                        raw_per_file
                    };
                    let file_eta = (remaining_files as f64 * time_per_file).round() as u64;
                    return match byte_eta {
                        Some(b_eta) => {
                            Some(
                                b_eta
                                    .max(file_eta)
                                    .max(if remaining_files > 0 { 1 } else { 0 }),
                            )
                        }
                        None => {
                            if remaining_files > 0 {
                                Some(file_eta.max(1))
                            } else {
                                Some(0)
                            }
                        }
                    };
                }
            }
        }
    }
    byte_eta
}

/// Smooths and throttles estimated time of arrival (ETA) calculation.
/// Above 2 minutes (> 120s): uses slower polling (4s interval) with heavy EMA smoothing (75/25)
/// so that the displayed ETA does not oscillate or flicker between adjacent minutes.
/// Between 1 and 2 minutes (61s..=120s): uses moderate polling (2s interval) with 50/50 smoothing.
/// Under 1 minute (<= 60s): updates frequently (1s interval) for smooth second-by-second countdown.
#[derive(Debug, Clone, Default)]
pub struct EtaStabilizer {
    current_key: Option<String>,
    cached_eta: Option<u64>,
    last_update: Option<Instant>,
}

impl EtaStabilizer {
    pub fn new() -> Self {
        Self {
            current_key: None,
            cached_eta: None,
            last_update: None,
        }
    }

    pub fn reset(&mut self) {
        self.current_key = None;
        self.cached_eta = None;
        self.last_update = None;
    }

    pub fn update(&mut self, key: Option<&str>, raw_eta: Option<u64>) -> Option<u64> {
        self.update_at(key, raw_eta, Instant::now())
    }

    pub fn update_at(
        &mut self,
        key: Option<&str>,
        raw_eta: Option<u64>,
        now: Instant,
    ) -> Option<u64> {
        let (Some(key), Some(raw)) = (key, raw_eta) else {
            self.reset();
            return None;
        };

        if self.current_key.as_deref() != Some(key) {
            self.reset();
            self.current_key = Some(key.to_string());
        }

        if raw == 0 {
            self.cached_eta = Some(0);
            self.last_update = Some(now);
            return Some(0);
        }

        let Some(cached) = self.cached_eta else {
            self.cached_eta = Some(raw);
            self.last_update = Some(now);
            return Some(raw);
        };

        let last_time = self.last_update.unwrap_or(now);
        let elapsed = now.saturating_duration_since(last_time);

        // Determine calculation/polling frequency:
        // - Above 2 minutes (> 120s): slower polling (4s interval)
        // - Between 1 and 2 minutes (61s..=120s): moderate polling (2s interval)
        // - Under 1 minute (<= 60s): fast polling (1s interval)
        let interval = if cached > 120 {
            Duration::from_secs(4)
        } else if cached > 60 {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(1)
        };

        // Break out of slow polling immediately when:
        // 1) raw ETA drops to <= 60s so under-one-minute second-by-second countdown starts promptly, or
        // 2) throughput ramped up substantially (`cached > 2 * raw` and delta > 30s), preventing an
        //    initial slow-start/post-stall outlier (e.g. 149h) from sticking across 4s EMA ticks.
        let rapid_drop = cached > raw.saturating_mul(2) && cached.saturating_sub(raw) > 30;
        let force_fast_update = (raw <= 60 && cached > 60) || rapid_drop;

        if !force_fast_update && elapsed < interval {
            return Some(cached);
        }

        let smoothed = if force_fast_update {
            raw
        } else if cached > 120 {
            (cached as f64 * 0.75 + raw as f64 * 0.25).round() as u64
        } else if cached > 60 {
            (cached as f64 * 0.50 + raw as f64 * 0.50).round() as u64
        } else if raw > cached {
            // Light dampening when under 1 minute to avoid jittering upwards on momentary throughput dips
            (cached as f64 * 0.50 + raw as f64 * 0.50).round() as u64
        } else {
            raw
        };

        let next_eta = smoothed.max(1);
        self.cached_eta = Some(next_eta);
        self.last_update = Some(now);
        Some(next_eta)
    }

    pub fn current(&self) -> Option<u64> {
        self.cached_eta
    }
}

/// Computed remaining-byte and stabilized ETA values for the active download and pending queue.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct QueueEtaSummary {
    pub active_remaining: u64,
    pub queued_pending_bytes: u64,
    pub total_remaining_bytes: u64,
    pub active_speed: Option<f32>,
    pub active_eta: Option<u64>,
    pub pending_eta: Option<u64>,
    pub total_eta: Option<u64>,
}

/// Computes active and total queue ETAs consistently across GUI and TUI.
/// When no pending items with remaining bytes exist in the queue, `total_eta` matches `active_eta`
/// directly; when pending items are added/removed/resolved, `total_eta` updates immediately.
pub fn compute_queue_etas(
    download_queue: &VecDeque<QueuedDownloadItem>,
    active_queue_id: Option<u64>,
    active_progress: Option<&TransferProgress>,
    active_eta_stabilizer: &mut EtaStabilizer,
    total_eta_stabilizer: &mut EtaStabilizer,
) -> QueueEtaSummary {
    let active_item = active_queue_id
        .and_then(|aid| download_queue.iter().find(|i| i.id == aid))
        .or_else(|| {
            download_queue
                .iter()
                .find(|i| i.status == QueueItemStatus::Downloading)
        });
    let prog_is_stale_finished = match (active_progress, active_item) {
        (Some(prog), Some(item)) => {
            prog.is_finished
                && item.status == QueueItemStatus::Downloading
                && prog.selected_target != item.entry.name
                && prog.file_name != item.entry.name
        }
        _ => false,
    };
    let effective_progress = if prog_is_stale_finished {
        None
    } else {
        active_progress
    };

    let active_speed = effective_progress
        .map(|p| p.speed_mbps)
        .filter(|&s| s > 0.0)
        .or_else(|| active_progress.map(|p| p.speed_mbps).filter(|&s| s > 0.0));
    let active_remaining = if let Some(prog) = effective_progress {
        prog.bytes_total.saturating_sub(prog.bytes_done)
    } else if let Some(item) = active_item.filter(|i| i.status == QueueItemStatus::Downloading) {
        item.total_bytes.unwrap_or(item.entry.size)
    } else {
        0
    };

    let mut pending_count = 0usize;
    let mut queued_pending_bytes = 0u64;
    for item in download_queue
        .iter()
        .filter(|i| i.status == QueueItemStatus::Pending)
    {
        pending_count += 1;
        queued_pending_bytes =
            queued_pending_bytes.saturating_add(item.total_bytes.unwrap_or(item.entry.size));
    }
    let total_remaining_bytes = active_remaining.saturating_add(queued_pending_bytes);

    let active_elapsed = active_item.and_then(|i| i.started_at.map(|t| t.elapsed()));

    let active_key = active_queue_id
        .map(|id| id.to_string())
        .or_else(|| effective_progress.map(|p| p.selected_target.clone()));

    let raw_active_eta = if let Some(prog) = effective_progress {
        if prog.is_finished {
            Some(0)
        } else {
            estimate_folder_remaining_seconds_with_done(
                prog.bytes_done,
                active_remaining,
                prog.speed_mbps,
                prog.current_file,
                prog.total_files,
                active_elapsed,
            )
        }
    } else {
        active_speed.and_then(|spd| estimate_remaining_seconds(active_remaining, spd))
    };
    let active_eta = active_eta_stabilizer.update(active_key.as_deref(), raw_active_eta);

    let (pending_eta, total_eta) = if queued_pending_bytes == 0 {
        total_eta_stabilizer.reset();
        (None, active_eta)
    } else {
        // Stabilize only the pending queue component so total_eta always tracks
        // active_eta directly without double-smoothing or timer-phase drift.
        let total_key = format!("{}:{}", pending_count, queued_pending_bytes);
        let raw_pending_eta =
            active_speed.and_then(|spd| estimate_remaining_seconds(queued_pending_bytes, spd));
        let pending_eta = total_eta_stabilizer.update(Some(&total_key), raw_pending_eta);
        let total_eta = match (active_eta, pending_eta) {
            (Some(act_s), Some(pend_s)) => Some(act_s.saturating_add(pend_s)),
            (Some(act_s), None) => Some(act_s),
            (None, Some(pend_s)) => Some(pend_s),
            (None, None) => None,
        };
        (pending_eta, total_eta)
    };

    QueueEtaSummary {
        active_remaining,
        queued_pending_bytes,
        total_remaining_bytes,
        active_speed,
        active_eta,
        pending_eta,
        total_eta,
    }
}

/// Computes a pending queue item's ETA in lockstep with [`QueueEtaSummary::pending_eta`],
/// preventing row estimates from drifting independently on momentary speed noise.
pub fn estimate_queued_item_eta(item_bytes: u64, summary: &QueueEtaSummary) -> Option<u64> {
    if item_bytes == 0 {
        return None;
    }
    match (summary.pending_eta, summary.queued_pending_bytes) {
        (Some(pend_s), tot) if tot > 0 => {
            if item_bytes == tot {
                Some(pend_s)
            } else {
                Some(
                    ((pend_s as f64) * (item_bytes as f64 / tot as f64))
                        .round()
                        .max(1.0) as u64,
                )
            }
        }
        _ => summary
            .active_speed
            .and_then(|spd| estimate_remaining_seconds(item_bytes, spd)),
    }
}

/// Delay before showing the loading spinner on browse/connect so fast local responses do not flash.
pub const LOADING_SPINNER_DELAY: Duration = Duration::from_millis(250);

/// Returns true once `loading` has been active for at least [`LOADING_SPINNER_DELAY`].
pub fn should_show_loading_spinner(loading: bool, started_at: Option<Instant>) -> bool {
    loading && started_at.is_some_and(|t| t.elapsed() >= LOADING_SPINNER_DELAY)
}

/// Per-upload ETA stabilizer state so each active upload row and aggregate `Total ETA` stay in sync.
#[derive(Debug, Clone, Default)]
pub struct UploadEtaTracker {
    stabilizers: HashMap<u64, EtaStabilizer>,
}

impl UploadEtaTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.stabilizers.clear();
    }
}

/// Synchronized stabilized ETAs for active concurrent uploads and their aggregate `Total ETA`.
#[derive(Debug, Clone, Default)]
pub struct UploadEtaSummary {
    pub per_upload: HashMap<u64, Option<u64>>,
    pub total_eta: Option<u64>,
}

impl UploadEtaSummary {
    pub fn eta_for(&self, id: u64) -> Option<u64> {
        self.per_upload.get(&id).copied().flatten()
    }
}

/// Computes stabilized per-upload ETAs and aggregate `Total ETA` across active server uploads.
/// Every upload row displays the same stabilized ETA that sums into `total_eta = sum(rows)`.
pub fn compute_active_uploads_etas(
    uploads: &[crate::server::ActiveUploadInfo],
    tracker: &mut UploadEtaTracker,
) -> UploadEtaSummary {
    tracker
        .stabilizers
        .retain(|id, _| uploads.iter().any(|u| u.id == *id));

    let mut per_upload = HashMap::with_capacity(uploads.len());
    let mut total_eta: Option<u64> = None;

    for u in uploads {
        let rem = u.total_size.saturating_sub(u.bytes_sent);
        let raw_eta = if u.bytes_sent >= u.total_size && u.total_size > 0 {
            Some(0)
        } else if rem > 0 {
            estimate_remaining_seconds(rem, u.speed_mbps)
        } else {
            None
        };
        let key = u.id.to_string();
        let stabilized = tracker
            .stabilizers
            .entry(u.id)
            .or_default()
            .update(Some(&key), raw_eta);
        if rem > 0 {
            if let Some(eta_s) = stabilized {
                total_eta = Some(total_eta.unwrap_or(0).saturating_add(eta_s));
            }
        }
        per_upload.insert(u.id, stabilized);
    }

    UploadEtaSummary {
        per_upload,
        total_eta,
    }
}
