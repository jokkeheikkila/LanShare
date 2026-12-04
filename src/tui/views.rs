use super::*;

pub(super) const TUI_SPINNER_FRAMES: [&str; 10] =
    ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn current_tui_spinner_frame() -> &'static str {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let idx = ((millis / 90) % TUI_SPINNER_FRAMES.len() as u128) as usize;
    TUI_SPINNER_FRAMES[idx]
}

impl LanShareTui {
    pub fn render(&mut self, buf: &mut ScreenBuffer) {
        if !self.secret_confirmed {
            self.render_secret_setup_screen(buf);
            return;
        }

        let w = buf.width;
        let h = buf.height;

        // 1. Top Header & Navigation Bar (Rows 0..2)
        buf.fill_rect(0, 0, w, 1, Color::White, Color::DarkBlue);
        let brand = if self.test_mode {
            " LanShare TUI [TEST MODE] "
        } else {
            " LanShare TUI "
        };
        let b_len = buf.draw_text(0, 0, w, brand, Color::LightCyan, Color::DarkBlue, true);

        let active_dl_count = self
            .download_queue
            .iter()
            .filter(|i| {
                matches!(
                    i.status,
                    QueueItemStatus::Downloading | QueueItemStatus::Pending
                )
            })
            .count();
        let dl_count = if active_dl_count > 0 {
            active_dl_count
        } else if self.has_active_client_downloads() {
            1
        } else {
            0
        };
        let hosting_active = self.is_hosting_active();
        let upload_count = self.active_server_downloads();
        let tab1 = if dl_count > 0 {
            format!(" [1] Browse LAN ● ↓{} ", dl_count)
        } else {
            " [1] Browse LAN ".to_string()
        };
        let tab2 = if upload_count > 0 {
            format!(" [2] Share Files ● ↑{} ", upload_count)
        } else if hosting_active {
            " [2] Share Files ● ".to_string()
        } else {
            " [2] Share Files ".to_string()
        };
        let tab1_w = UnicodeWidthStr::width(tab1.as_str());
        let tab2_w = UnicodeWidthStr::width(tab2.as_str());
        let t1_x = b_len + 1;
        let t2_x = t1_x + tab1_w + 1;
        if self.current_tab == TuiTab::Client {
            buf.draw_text(t1_x, 0, tab1_w, &tab1, Color::White, Color::Cyan, true);
            buf.draw_text(t2_x, 0, tab2_w, &tab2, Color::Gray, Color::DarkBlue, false);
        } else {
            buf.draw_text(t1_x, 0, tab1_w, &tab1, Color::Gray, Color::DarkBlue, false);
            buf.draw_text(t2_x, 0, tab2_w, &tab2, Color::White, Color::Cyan, true);
        }

        let right_help = if w >= 124 {
            "[?] About  [Tab] Switch  [q] Quit "
        } else {
            "[?] About  [q] Quit "
        };
        let right_help_w = UnicodeWidthStr::width(right_help);
        if w > t2_x + tab2_w + right_help_w {
            buf.draw_text(
                w - right_help_w,
                0,
                right_help_w,
                right_help,
                Color::Yellow,
                Color::DarkBlue,
                false,
            );
        }

        // 2. Unified LAN Secret Box (Rows 1..4)
        buf.draw_box(0, 1, w, 3, "LAN Secret", Color::Cyan, Color::Reset);
        let displayed_secret = if self.show_secret_plain {
            self.ring_secret.clone()
        } else {
            "•".repeat(self.ring_secret.chars().count().max(6))
        };
        let secret_line = format!(
            "Secret: [ {} ]   [e] Edit  [v] {}  [r] New  [y] Copy",
            displayed_secret,
            if self.show_secret_plain {
                "Hide"
            } else {
                "Show"
            }
        );
        buf.draw_text(
            2,
            2,
            w.saturating_sub(4),
            &secret_line,
            Color::Green,
            Color::Reset,
            true,
        );

        if let Some((ref flash, _)) = self.status_flash {
            let fw = flash.chars().count() + 2;
            if w > fw + 4 {
                buf.draw_text(w - fw - 2, 2, fw, flash, Color::Yellow, Color::Reset, true);
            }
        }

        // 3. Main Tab Area (Rows 4 .. h-1)
        let content_y = 4;
        let content_h = h.saturating_sub(5);
        match self.current_tab {
            TuiTab::Client => self.render_client_tab(buf, 0, content_y, w, content_h),
            TuiTab::Host => self.render_host_tab(buf, 0, content_y, w, content_h),
        }

        // 4. Bottom Keybinding Status Bar (Row h-1)
        let footer_y = h - 1;
        buf.fill_rect(0, footer_y, w, 1, Color::White, Color::DarkBlue);
        let footer_text = match self.current_tab {
            TuiTab::Client => match self.client_section {
                ClientSection::Browse => {
                    " ↑/↓/Wheel:Scroll  Space:Queue  Enter:Open  b:Browse  d:Downloads  l:Logs  p:Next PC  s:Scan  c:Cancel  ?:About"
                }
                ClientSection::Downloads => {
                    " ↑/↓/Wheel:Scroll  d/b/Esc:Browse  l:Logs  Del:Remove  c:Cancel  x:Clear Done  ?:About"
                }
                ClientSection::Logs => {
                    " ↑/↓/PgUp/PgDn/Wheel:Scroll  End:Live  l/b/Esc:Browse  d:Downloads  c:Clear  ?:About"
                }
            },
            TuiTab::Host => match self.effective_host_section() {
                HostSection::Folders => {
                    " S:Start/Stop Sharing  a:Add Folder  F:Add File  Del:Remove  u:Uploads  l:Logs  Y:Copy IP  ?:About"
                }
                HostSection::Uploads => {
                    " ↑/↓/Wheel:Scroll  u/f/Esc:Folders  l:Logs  S:Start/Stop  Y:Copy IP  ?:About"
                }
                HostSection::Logs => {
                    " ↑/↓/PgUp/PgDn/Wheel:Scroll  End:Live  l/f/Esc:Folders  u:Uploads  c:Clear  S:Start/Stop  ?:About"
                }
            },
        };
        buf.draw_text(
            0,
            footer_y,
            w,
            footer_text,
            Color::White,
            Color::DarkBlue,
            false,
        );

        // 5. Overlays / Modals
        if self.show_how_it_works {
            self.render_how_it_works_modal(buf);
        }
        if let Some(ref prompt) = self.active_prompt {
            self.render_input_prompt_modal(buf, prompt);
        }
    }

    pub(super) fn render_client_tab(
        &mut self,
        buf: &mut ScreenBuffer,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) {
        // Reset header positions and ranges for mouse click detection
        self.last_browse_header_y = None;
        self.last_downloads_header_y = None;
        self.last_logs_header_y = None;
        self.last_browse_header_range = None;
        self.last_downloads_header_range = None;
        self.last_logs_header_range = None;

        // Row A: Vertical list of Computers on LAN & Destination Bar
        sort_peers_alphabetically(&mut self.discovered_peers);
        let peer_rows = self.discovered_peers.len().clamp(1, 3);
        let err_rows = if self.client_error.is_some() { 1 } else { 0 };
        let top_box_h = peer_rows + 3 + err_rows;
        buf.draw_box(
            x,
            y,
            w,
            top_box_h,
            "Computers on LAN ([s] Scan LAN  [p/←/→] Switch  [i] Direct IP  [o] Save Folder)",
            Color::Blue,
            Color::Reset,
        );

        if self.is_scanning {
            buf.draw_text(
                x + 2,
                y + 1,
                w.saturating_sub(4),
                "Scanning LAN for peers...",
                Color::LightCyan,
                Color::Reset,
                false,
            );
        } else if self.discovered_peers.is_empty() {
            buf.draw_text(
                x + 2,
                y + 1,
                w.saturating_sub(4),
                "(No computers listed yet — press [s] to Scan LAN or [i] for Direct IP)",
                Color::Gray,
                Color::Reset,
                false,
            );
        } else {
            for (idx, p) in self.discovered_peers.iter().take(peer_rows).enumerate() {
                let is_sel = self.client_connected
                    && !self.client_connection_lost
                    && self.client_ip == p.ip
                    && self.client_port == p.port;
                let own_tag = if self.is_own_peer(p) {
                    " (This PC)"
                } else {
                    ""
                };
                let has_duplicate_ip = self
                    .discovered_peers
                    .iter()
                    .filter(|o| o.ip == p.ip)
                    .count()
                    > 1;
                let addr_label = if has_duplicate_ip || p.port != DEFAULT_TCP_PORT {
                    format!("{}:{}", p.ip, p.port)
                } else {
                    p.ip.clone()
                };
                let marker = if is_sel { "[*]" } else { "[ ]" };
                let row_str = format!(
                    " {} {}. {}{} ({})",
                    marker,
                    idx + 1,
                    p.host_name,
                    own_tag,
                    addr_label
                );
                let fg = if is_sel {
                    Color::Green
                } else {
                    Color::LightCyan
                };
                buf.draw_text(
                    x + 2,
                    y + 1 + idx,
                    w.saturating_sub(4),
                    &row_str,
                    fg,
                    Color::Reset,
                    is_sel,
                );
            }
        }

        let dest_line = format!("Save To: {}", clean_display_path(&self.client_dest_folder));
        buf.draw_text(
            x + 2,
            y + 1 + peer_rows,
            w.saturating_sub(4),
            &dest_line,
            Color::Gray,
            Color::Reset,
            false,
        );

        if let Some(ref err) = self.client_error {
            buf.draw_text(
                x + 2,
                y + 2 + peer_rows,
                w.saturating_sub(4),
                &format!("[!] {}", err),
                Color::Red,
                Color::Reset,
                true,
            );
        }

        // Accordion Dimensions:
        // Top section takes top_box_h.
        // There are 3 sections: Browse, Downloads, Logs.
        // Exactly ONE section is expanded; the other TWO are collapsed into 2-line framed header boxes.
        let content_y = y + top_box_h;
        let content_h = h.saturating_sub(top_box_h);
        let expanded_h = content_h.saturating_sub(4).max(4);

        let mut cur_y = content_y;

        // --------------------------------------------------------------------
        // 1. Browse Section (Remote Files)
        // --------------------------------------------------------------------
        if self.client_section == ClientSection::Browse {
            let has_browser_view = self.client_connected || !self.client_file_list.is_empty();
            self.last_browse_header_y = Some(cur_y);
            self.last_browse_header_range = Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            let browser_title = if has_browser_view {
                let status_tag = if self.client_connection_lost {
                    " [HOST UNAVAILABLE]"
                } else {
                    ""
                };
                format!(
                    "▼ Remote Files — {} — /{}{}",
                    self.selected_peer_name, self.client_current_path, status_tag
                )
            } else {
                "▼ Remote Files (Not Connected)".to_string()
            };
            buf.draw_box(
                x,
                cur_y,
                w,
                expanded_h,
                &browser_title,
                Color::Cyan,
                Color::Reset,
            );

            let show_spinner = crate::core::should_show_loading_spinner(
                self.client_loading,
                self.client_loading_started_at,
            );
            if !has_browser_view {
                if show_spinner {
                    let spin_y = cur_y + (expanded_h / 2).max(1);
                    let spin_x = x + (w / 2).saturating_sub(1);
                    buf.draw_text(
                        spin_x,
                        spin_y,
                        w.saturating_sub(4),
                        current_tui_spinner_frame(),
                        Color::Cyan,
                        Color::Reset,
                        true,
                    );
                } else if !self.client_loading {
                    let msg = if !self.discovered_peers.is_empty() {
                        "Press [p] (or ←/→) to select a computer above, [s] to Scan LAN, or [i] for Direct IP."
                    } else {
                        "Press [s] to Scan LAN or [i] to connect via Direct IP."
                    };
                    buf.draw_text(
                        x + 2,
                        cur_y + 1,
                        w.saturating_sub(4),
                        msg,
                        Color::Yellow,
                        Color::Reset,
                        false,
                    );
                }
            } else {
                let hdr_y = cur_y + 1;
                let nav_info = if self.client_connection_lost {
                    format!(
                        "Path: /{}   ({} items)   [Host unavailable — actions disabled]",
                        self.client_current_path,
                        self.client_file_list.len()
                    )
                } else {
                    format!(
                        "Path: /{}   ({} items)   [Bksp/u] Up   [F5] Refresh   [Space] Queue Selected",
                        self.client_current_path,
                        self.client_file_list.len()
                    )
                };
                buf.draw_text(
                    x + 2,
                    hdr_y,
                    w.saturating_sub(4),
                    &nav_info,
                    if self.client_connection_lost {
                        Color::Red
                    } else {
                        Color::Yellow
                    },
                    Color::Reset,
                    false,
                );

                let col_hdr_y = cur_y + 2;
                let col_hdr = format!(
                    " {:<36} {:>10}  {:<16}  {:<8}",
                    "NAME", "SIZE", "MODIFIED", "STATUS"
                );
                buf.draw_text(
                    x + 2,
                    col_hdr_y,
                    w.saturating_sub(4),
                    &col_hdr,
                    Color::White,
                    Color::DarkGray,
                    true,
                );

                let list_start_y = cur_y + 3;
                let visible_rows = expanded_h.saturating_sub(4).max(1);

                if self.selected_file_idx < self.file_scroll_offset {
                    self.file_scroll_offset = self.selected_file_idx;
                } else if self.selected_file_idx >= self.file_scroll_offset + visible_rows {
                    self.file_scroll_offset = self.selected_file_idx + 1 - visible_rows;
                }

                if self.client_loading && self.client_file_list.is_empty() {
                    if crate::core::should_show_loading_spinner(
                        self.client_loading,
                        self.client_loading_started_at,
                    ) {
                        let spin_y = list_start_y + visible_rows.saturating_sub(1) / 3;
                        let spin_x = x + (w / 2).saturating_sub(1);
                        buf.draw_text(
                            spin_x,
                            spin_y,
                            w.saturating_sub(4),
                            current_tui_spinner_frame(),
                            Color::Cyan,
                            Color::Reset,
                            true,
                        );
                    }
                } else if self.client_file_list.is_empty() {
                    let (empty_msg, empty_fg) = if let Some(ref err) = self.client_error {
                        (err.as_str(), Color::Yellow)
                    } else {
                        ("(This folder is empty)", Color::DarkGray)
                    };
                    buf.draw_text(
                        x + 2,
                        list_start_y,
                        w.saturating_sub(4),
                        empty_msg,
                        empty_fg,
                        Color::Reset,
                        false,
                    );
                } else {
                    for row_idx in 0..visible_rows {
                        let item_idx = self.file_scroll_offset + row_idx;
                        let Some(entry) = self.client_file_list.get(item_idx) else {
                            break;
                        };
                        let row_y = list_start_y + row_idx;
                        let is_selected = item_idx == self.selected_file_idx;

                        let row_subpath = if self.client_current_path.is_empty() {
                            entry.name.clone()
                        } else {
                            format!("{}/{}", self.client_current_path, entry.name)
                        };

                        let queue_state = self
                            .download_queue
                            .iter()
                            .find(|i| {
                                i.conn_ctx.ip == self.client_ip
                                    && i.remote_subpath == row_subpath
                                    && matches!(
                                        i.status,
                                        QueueItemStatus::Pending | QueueItemStatus::Downloading
                                    )
                            })
                            .map(|i| &i.status);

                        let status_str = match queue_state {
                            Some(QueueItemStatus::Downloading) => "[ACTIVE]",
                            Some(QueueItemStatus::Pending) => "[QUEUED]",
                            _ => "",
                        };

                        let icon_name = if entry.is_dir {
                            format!("{}/", entry.name)
                        } else {
                            entry.name.clone()
                        };

                        let size_str = if entry.is_dir {
                            "<DIR>".to_string()
                        } else {
                            format_file_size(entry.size)
                        };

                        let date_str = if entry.modified_timestamp > 0 {
                            Local
                                .timestamp_opt(entry.modified_timestamp as i64, 0)
                                .single()
                                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                                .unwrap_or_else(|| "-".to_string())
                        } else {
                            "-".to_string()
                        };

                        let truncated_name: String = icon_name.chars().take(35).collect();
                        let line = format!(
                            " {:<36} {:>10}  {:<16}  {:<8}",
                            truncated_name, size_str, date_str, status_str
                        );

                        let (fg, bg, bold) = if is_selected {
                            (Color::White, Color::Cyan, true)
                        } else if matches!(queue_state, Some(QueueItemStatus::Downloading)) {
                            (Color::Green, Color::Reset, true)
                        } else if matches!(queue_state, Some(QueueItemStatus::Pending)) {
                            (Color::Yellow, Color::Reset, false)
                        } else if entry.is_dir {
                            (Color::LightCyan, Color::Reset, true)
                        } else {
                            (Color::Gray, Color::Reset, false)
                        };

                        buf.fill_rect(x + 1, row_y, w.saturating_sub(2), 1, fg, bg);
                        buf.draw_text(x + 2, row_y, w.saturating_sub(4), &line, fg, bg, bold);
                    }
                    if let Some(ref err) = self.client_error {
                        if err.starts_with("Too many ") {
                            let notice_row = self
                                .client_file_list
                                .len()
                                .saturating_sub(self.file_scroll_offset);
                            if notice_row < visible_rows {
                                buf.draw_text(
                                    x + 2,
                                    list_start_y + notice_row,
                                    w.saturating_sub(4),
                                    err,
                                    Color::Yellow,
                                    Color::Reset,
                                    false,
                                );
                            }
                        }
                    }
                }
            }
            cur_y += expanded_h;
        } else {
            self.last_browse_header_y = Some(cur_y);
            self.last_browse_header_range = Some((cur_y, cur_y + 1));
            let has_browser_view = self.client_connected || !self.client_file_list.is_empty();
            let browse_summary = if has_browser_view {
                let status_tag = if self.client_connection_lost {
                    " [HOST UNAVAILABLE]"
                } else {
                    ""
                };
                format!(
                    "▶ [b] Remote Files: {} (/{}) — {} item(s){}  [Press 'b' to expand]",
                    self.selected_peer_name,
                    self.client_current_path,
                    self.client_file_list.len(),
                    status_tag
                )
            } else {
                "▶ [b] Remote Files (Not Connected)  [Press 'b' to expand]".to_string()
            };
            buf.draw_box(x, cur_y, w, 2, &browse_summary, Color::Cyan, Color::Reset);
            cur_y += 2;
        }

        // --------------------------------------------------------------------
        // 2. Downloads Section (Queue & Live Progress)
        // --------------------------------------------------------------------
        let pending_count = self
            .download_queue
            .iter()
            .filter(|i| i.status == QueueItemStatus::Pending)
            .count();
        let done_count = self
            .download_queue
            .iter()
            .filter(|i| i.status == QueueItemStatus::Completed)
            .count();

        let eta_summary = compute_queue_etas(
            &self.download_queue,
            self.active_queue_id,
            self.active_progress.as_ref(),
            &mut self.active_eta_stabilizer,
            &mut self.total_eta_stabilizer,
        );
        let QueueEtaSummary {
            active_remaining,
            total_remaining_bytes,
            active_eta,
            total_eta,
            ..
        } = eta_summary;

        if self.client_section == ClientSection::Downloads {
            self.last_downloads_header_y = Some(cur_y);
            self.last_downloads_header_range = Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            let total_eta_str =
                if total_remaining_bytes > 0 || self.active_progress.is_some() || pending_count > 0
                {
                    let tot_val = total_eta
                        .filter(|_| total_remaining_bytes > 0)
                        .map(format_remaining_time)
                        .unwrap_or_else(|| "--".to_string());
                    format!(" | Total ETA: {:<5}", tot_val)
                } else {
                    String::new()
                };
            let q_title = format!(
                "▼ Download Queue — {} pending, {} completed{} | [d] Collapse  [c] Cancel  [Del] Remove  [x] Clear Done",
                pending_count, done_count, total_eta_str
            );
            buf.draw_box(
                x,
                cur_y,
                w,
                expanded_h,
                &q_title,
                Color::Green,
                Color::Reset,
            );

            if let Some(ref prog) = self.active_progress {
                let ratio = if prog.bytes_total > 0 {
                    (prog.bytes_done as f32 / prog.bytes_total as f32).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let eta_val = active_eta
                    .filter(|_| active_remaining > 0)
                    .map(format_remaining_time)
                    .unwrap_or_else(|| "--".to_string());
                let eta_info = format!(" | ETA: {:<5}", eta_val);
                let total_info = if pending_count > 0 && total_remaining_bytes > 0 {
                    let tot_val = total_eta
                        .map(format_remaining_time)
                        .unwrap_or_else(|| "--".to_string());
                    format!(" | Total: {:<5}", tot_val)
                } else {
                    String::new()
                };
                let target_label =
                    if prog.file_name == prog.selected_target || prog.selected_target.is_empty() {
                        prog.file_name.clone()
                    } else {
                        format!("{} ({})", prog.file_name, prog.selected_target)
                    };
                let file_num_w = prog.total_files.max(1).to_string().len();
                let target_info = format!(
                    "{:>6.1} MB/s{}{} | {:>10} / {:<10} | File ({:>file_num_w$}/{}) — {}",
                    prog.speed_mbps,
                    eta_info,
                    total_info,
                    format_file_size(prog.bytes_done),
                    format_file_size(prog.bytes_total),
                    prog.current_file,
                    prog.total_files,
                    target_label,
                );
                let is_waiting = crate::core::is_transfer_waiting_status(&prog.file_name)
                    || crate::core::is_transfer_verifying_status(&prog.file_name);
                let text_color = if is_waiting {
                    Color::Yellow
                } else {
                    Color::White
                };
                let gauge_color = if is_waiting {
                    Color::Yellow
                } else {
                    Color::Green
                };
                buf.draw_text(
                    x + 2,
                    cur_y + 1,
                    w.saturating_sub(4),
                    &target_info,
                    text_color,
                    Color::Reset,
                    true,
                );
                let pct_label = format!("{:>3.0}%  (ETA: {:<5})", ratio * 100.0, eta_val);
                buf.draw_gauge(
                    x + 2,
                    cur_y + 2,
                    w.saturating_sub(4),
                    ratio,
                    &pct_label,
                    gauge_color,
                    Color::Reset,
                );
            } else if self.download_queue.is_empty() {
                buf.draw_text(
                    x + 2,
                    cur_y + 1,
                    w.saturating_sub(4),
                    "Queue is empty. Select files in Browse and press [Space] to queue downloads.",
                    Color::DarkGray,
                    Color::Reset,
                    false,
                );
            }

            let q_list_start = if self.active_progress.is_some() {
                cur_y + 3
            } else {
                cur_y + 1
            };
            let max_q_rows = (cur_y + expanded_h)
                .saturating_sub(1)
                .saturating_sub(q_list_start);

            if !self.download_queue.is_empty() {
                if self.selected_queue_idx >= self.download_queue.len() {
                    self.selected_queue_idx = self.download_queue.len() - 1;
                }
                let mut visible_items: Vec<_> = self
                    .download_queue
                    .iter()
                    .filter(|i| !matches!(i.status, QueueItemStatus::Cancelled))
                    .collect();
                visible_items.sort_by_key(|item| queue_status_sort_rank(&item.status));
                if self.selected_queue_idx >= visible_items.len() && !visible_items.is_empty() {
                    self.selected_queue_idx = visible_items.len() - 1;
                }
                if self.selected_queue_idx < self.queue_scroll_offset {
                    self.queue_scroll_offset = self.selected_queue_idx;
                } else if max_q_rows > 0
                    && self.selected_queue_idx >= self.queue_scroll_offset + max_q_rows
                {
                    self.queue_scroll_offset = self.selected_queue_idx + 1 - max_q_rows;
                }

                for row_idx in 0..max_q_rows {
                    let item_idx = self.queue_scroll_offset + row_idx;
                    let Some(item) = visible_items.get(item_idx) else {
                        break;
                    };
                    let row_y = q_list_start + row_idx;
                    let is_sel = item_idx == self.selected_queue_idx;
                    let badge = match &item.status {
                        QueueItemStatus::Downloading => ("[ACTIVE] ", Color::Green),
                        QueueItemStatus::Pending => ("[PENDING]", Color::Yellow),
                        QueueItemStatus::Completed => ("[DONE]   ", Color::Cyan),
                        QueueItemStatus::Cancelled => ("[CANCEL] ", Color::DarkGray),
                        QueueItemStatus::Failed(_) => ("[FAILED] ", Color::Red),
                    };
                    let kind_icon = if item.entry.is_dir { "[DIR]" } else { "[FILE]" };
                    let est_col = match &item.status {
                        QueueItemStatus::Downloading => {
                            // Active ETA is shown in active download header, not needed in list
                            String::new()
                        }
                        QueueItemStatus::Pending => {
                            let item_bytes = item.total_bytes.unwrap_or(item.entry.size);
                            if item_bytes > 0 {
                                let sz_str = format_file_size(item_bytes);
                                let prefix = if item.entry.is_dir {
                                    format!("Folder ({})", sz_str)
                                } else {
                                    sz_str
                                };
                                if let Some(item_s) =
                                    estimate_queued_item_eta(item_bytes, &eta_summary)
                                {
                                    format!(
                                        "{} (ETA: {:<4})",
                                        prefix,
                                        format_remaining_time(item_s)
                                    )
                                } else {
                                    prefix
                                }
                            } else if item.entry.is_dir {
                                "Folder (sizing...)".to_string()
                            } else {
                                String::new()
                            }
                        }
                        QueueItemStatus::Completed => {
                            let final_bytes = item.total_bytes.unwrap_or(item.entry.size);
                            let sz_str = format_file_size(final_bytes);
                            let took_str = item.elapsed_duration.map(|dur| {
                                if dur.as_secs() == 0 {
                                    "< 1s".to_string()
                                } else {
                                    format_remaining_time(dur.as_secs())
                                }
                            });
                            let time_str = item.completed_at.map(format_completed_timestamp);

                            match (took_str, time_str) {
                                (Some(took), Some(ts)) => {
                                    format!("{} (took {} • {})", sz_str, took, ts)
                                }
                                (Some(took), None) => format!("{} (took {})", sz_str, took),
                                (None, Some(ts)) => format!("{} ({})", sz_str, ts),
                                (None, None) => sz_str,
                            }
                        }
                        _ => String::new(),
                    };
                    let q_line = format!(
                        "{}  {:<6} {:<34} | {}  (from {})",
                        badge.0, kind_icon, est_col, item.entry.name, item.peer_name
                    );
                    let (fg, bg) = if is_sel {
                        (Color::White, Color::Cyan)
                    } else {
                        (badge.1, Color::Reset)
                    };
                    buf.fill_rect(x + 1, row_y, w.saturating_sub(2), 1, fg, bg);
                    buf.draw_text(x + 2, row_y, w.saturating_sub(4), &q_line, fg, bg, is_sel);
                }
            }

            cur_y += expanded_h;
        } else {
            self.last_downloads_header_y = Some(cur_y);
            self.last_downloads_header_range = Some((cur_y, cur_y + 1));
            let dl_summary = if let Some(ref prog) = self.active_progress {
                let ratio = if prog.bytes_total > 0 {
                    (prog.bytes_done as f32 / prog.bytes_total as f32).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let act_eta_val = active_eta
                    .filter(|_| active_remaining > 0)
                    .map(format_remaining_time)
                    .unwrap_or_else(|| "--".to_string());
                let act_eta_str = format!(" | ETA: {:<5}", act_eta_val);
                let tot_eta_str = if pending_count > 0 && total_remaining_bytes > active_remaining {
                    let tot_val = total_eta
                        .map(format_remaining_time)
                        .unwrap_or_else(|| "--".to_string());
                    format!(" | Total: {:<5}", tot_val)
                } else {
                    String::new()
                };
                format!(
                    "▶ [d] Downloads: {:>3.0}% | {:>6.1} MB/s{}{} | {:>2} pending, {:>2} done [Press 'd' to expand] — '{}'",
                    ratio * 100.0,
                    prog.speed_mbps,
                    act_eta_str,
                    tot_eta_str,
                    pending_count,
                    done_count,
                    prog.file_name,
                )
            } else if pending_count > 0 || done_count > 0 {
                format!(
                    "▶ [d] Downloads: {} pending, {} completed  [Press 'd' to expand]",
                    pending_count, done_count
                )
            } else {
                "▶ [d] Downloads: (Queue empty)  [Press 'd' to expand]".to_string()
            };
            buf.draw_box(x, cur_y, w, 2, &dl_summary, Color::Green, Color::Reset);
            cur_y += 2;
        }

        // --------------------------------------------------------------------
        // 3. Activity Log Section
        // --------------------------------------------------------------------
        if self.client_section == ClientSection::Logs {
            self.last_logs_header_y = Some(cur_y);
            self.last_logs_header_range = Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            let log_full_path = clean_display_path(&crate::core::get_log_file_path());
            let scroll_tag = if self.log_scroll_offset > 0 {
                format!(" [Scrolled +{} - 'End' for live]", self.log_scroll_offset)
            } else {
                String::new()
            };
            let title = format!(
                "▼ Client Activity Log{} — [l] Collapse  [c] Clear  [↑/↓/PgUp/PgDn] Scroll",
                scroll_tag
            );
            buf.draw_box(
                x,
                cur_y,
                w,
                expanded_h,
                &title,
                Color::DarkGray,
                Color::Reset,
            );

            buf.draw_text(
                x + 2,
                cur_y + 1,
                w.saturating_sub(4),
                &format!("Log file: {}", log_full_path),
                Color::LightCyan,
                Color::Reset,
                false,
            );

            let rows = expanded_h.saturating_sub(3);
            let total_logs = self.client_logs.len();
            let max_offset = total_logs.saturating_sub(rows);
            if self.log_scroll_offset > max_offset {
                self.log_scroll_offset = max_offset;
            }
            let end_idx = total_logs.saturating_sub(self.log_scroll_offset);
            let start_idx = end_idx.saturating_sub(rows);

            for (i, idx) in (start_idx..end_idx).enumerate() {
                if let Some(line) = self.client_logs.get(idx) {
                    buf.draw_text(
                        x + 2,
                        cur_y + 2 + i,
                        w.saturating_sub(4),
                        line,
                        Color::Gray,
                        Color::Reset,
                        false,
                    );
                }
            }
        } else {
            self.last_logs_header_y = Some(cur_y);
            self.last_logs_header_range = Some((cur_y, cur_y + 1));
            let last_log = self
                .client_logs
                .back()
                .map(|s| s.as_str())
                .unwrap_or("(No activity yet)");
            let log_summary = format!("▶ [l] Activity Log: {}  [Press 'l' to expand]", last_log);
            buf.draw_box(x, cur_y, w, 2, &log_summary, Color::DarkGray, Color::Reset);
        }
    }

    pub(super) fn render_host_tab(
        &mut self,
        buf: &mut ScreenBuffer,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) {
        let server_active = self
            .server_handle
            .as_ref()
            .map(|sh| sh.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false);

        // Top section: Server Status & Controls (height 6)
        let status_title = if server_active {
            "Sharing Status: ACTIVE ON LAN"
        } else {
            "Sharing Status: STOPPED"
        };
        let status_color = if server_active {
            Color::Green
        } else {
            Color::Yellow
        };
        buf.draw_box(x, y, w, 6, status_title, status_color, Color::Reset);

        if server_active {
            if let Some(ref handle) = self.server_handle {
                let line1 = format!(
                    "Sharing {} folder(s) on LAN   |   Host IP: {}   [Y] Copy IP",
                    handle.current_shared_folders().len(),
                    handle.local_ip
                );
                buf.draw_text(
                    x + 2,
                    y + 1,
                    w.saturating_sub(4),
                    &line1,
                    Color::Green,
                    Color::Reset,
                    true,
                );
                buf.draw_text(
                    x + 2,
                    y + 2,
                    w.saturating_sub(4),
                    "Read-Only access on LAN",
                    Color::LightCyan,
                    Color::Reset,
                    false,
                );

                if self.stop_server_confirmed {
                    let active_dl = self.active_server_downloads();
                    buf.draw_text(
                        x + 2,
                        y + 3,
                        w.saturating_sub(4),
                        &format!(
                            "ALERT: Someone is downloading ({} active transfer{})!",
                            active_dl,
                            if active_dl == 1 { "" } else { "s" }
                        ),
                        Color::Red,
                        Color::Reset,
                        true,
                    );
                    buf.draw_text(
                        x + 2,
                        y + 4,
                        w.saturating_sub(4),
                        "Press [S] again to ABORT transfer & STOP sharing",
                        Color::Red,
                        Color::Reset,
                        true,
                    );
                } else {
                    buf.draw_text(
                        x + 2,
                        y + 4,
                        w.saturating_sub(4),
                        "Press [S] to STOP Sharing",
                        Color::Red,
                        Color::Reset,
                        true,
                    );
                }
            }
        } else {
            buf.draw_text(
                x + 2,
                y + 1,
                w.saturating_sub(4),
                "Hosted folders are shared read-only on your LAN.",
                Color::Gray,
                Color::Reset,
                false,
            );
            if let Some(ref err) = self.host_error {
                buf.draw_text(
                    x + 2,
                    y + 2,
                    w.saturating_sub(4),
                    &format!("[!] {}", err),
                    Color::Red,
                    Color::Reset,
                    true,
                );
            }
            let local_ip = self
                .local_ips
                .first()
                .cloned()
                .unwrap_or_else(|| "127.0.0.1".to_string());
            buf.draw_text(
                x + 2,
                y + 3,
                w.saturating_sub(4),
                &format!("Host IP: {}   [Y] Copy IP", local_ip),
                Color::LightCyan,
                Color::Reset,
                false,
            );
            if !self.host_folders.is_empty() {
                buf.draw_text(
                    x + 2,
                    y + 4,
                    w.saturating_sub(4),
                    "Press [S] to START Sharing",
                    Color::Green,
                    Color::Reset,
                    true,
                );
            } else {
                buf.draw_text(
                    x + 2,
                    y + 4,
                    w.saturating_sub(4),
                    "Add folders [a] or files [F] below to start sharing",
                    Color::DarkGray,
                    Color::Reset,
                    false,
                );
            }
        }

        // Bottom accordion sections: Shared Folders, Uploads (collapsed by default), & Server Activity Log
        self.last_host_folders_header_range = None;
        self.last_host_uploads_header_range = None;
        self.last_host_logs_header_range = None;

        let folders_y = y + 6;
        let body_h = h.saturating_sub(6);
        let collapsed_h = 2usize;
        let expanded_h = body_h.saturating_sub(collapsed_h * 2).max(4);
        let log_full_path = clean_display_path(&crate::core::get_log_file_path());
        let active_sec = self.effective_host_section();

        let active_uploads = self
            .server_handle
            .as_ref()
            .map(|h| h.active_uploads_snapshot())
            .unwrap_or_default();
        let upload_etas =
            compute_active_uploads_etas(&active_uploads, &mut self.upload_total_eta_stabilizer);
        let upload_total_eta = upload_etas.total_eta;
        if self.upload_scroll_offset >= active_uploads.len() {
            self.upload_scroll_offset = active_uploads.len().saturating_sub(1);
        }

        let mut cur_y = folders_y;

        // 1. Folders & Files to Share Section
        if active_sec == HostSection::Folders {
            self.last_host_folders_header_range =
                Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            buf.draw_box(
                x,
                cur_y,
                w,
                expanded_h,
                "▼ Folders to Share on LAN ([a] Add Folder  [F] Add File  [Del/d] Remove  [C] Clear)",
                Color::Cyan,
                Color::Reset,
            );

            if self.host_folders.is_empty() {
                buf.draw_text(
                    x + 2,
                    cur_y + 2,
                    w.saturating_sub(4),
                    "No items added yet. Press [a] to add a folder or [F] to add a file.",
                    Color::Yellow,
                    Color::Reset,
                    false,
                );
            } else {
                let max_rows = expanded_h.saturating_sub(2);
                for (idx, folder) in self.host_folders.iter().take(max_rows).enumerate() {
                    let is_sel = idx == self.selected_host_folder_idx;
                    let (fg, bg) = if is_sel {
                        (Color::White, Color::Cyan)
                    } else {
                        (Color::White, Color::Reset)
                    };
                    let row_y = cur_y + 1 + idx;
                    buf.fill_rect(x + 1, row_y, w.saturating_sub(2), 1, fg, bg);
                    let clean_folder = clean_path(
                        &std::fs::canonicalize(folder).unwrap_or_else(|_| folder.clone()),
                    );
                    let up_cnt = active_uploads
                        .iter()
                        .filter(|u| {
                            clean_path(
                                &std::fs::canonicalize(&u.folder_root)
                                    .unwrap_or_else(|_| u.folder_root.clone()),
                            ) == clean_folder
                        })
                        .count();
                    let kind_tag = if folder.is_dir() { "[DIR]" } else { "[FILE]" };
                    let size_part = match self.host_share_sizes.get_or_request(folder, None) {
                        SharedPathSizeStatus::Ready(bytes) => {
                            format!(" ({})", format_file_size(bytes))
                        }
                        SharedPathSizeStatus::Calculating => " (...)".to_string(),
                        SharedPathSizeStatus::Unavailable => String::new(),
                    };
                    let suffix = if up_cnt > 0 {
                        format!("  [↑ {} uploading]", up_cnt)
                    } else {
                        String::new()
                    };
                    let label = format!(
                        "  {}. {} {}{}{}",
                        idx + 1,
                        kind_tag,
                        clean_display_path(folder),
                        size_part,
                        suffix
                    );
                    buf.draw_text(x + 2, row_y, w.saturating_sub(4), &label, fg, bg, is_sel);
                }
            }
            cur_y += expanded_h;
        } else {
            self.last_host_folders_header_range = Some((cur_y, cur_y + 1));
            let folders_summary = if active_sec == HostSection::Logs {
                format!(
                    "▶ [l/f] Folders to Share: {} folder(s)  [Press 'l' to collapse logs]",
                    self.host_folders.len()
                )
            } else {
                format!(
                    "▶ [f] Folders to Share: {} folder(s)  [Press 'f' to expand]",
                    self.host_folders.len()
                )
            };
            buf.draw_box(
                x,
                cur_y,
                w,
                collapsed_h,
                &folders_summary,
                Color::Cyan,
                Color::Reset,
            );
            cur_y += collapsed_h;
        }

        // 2. Active Uploads Section (collapsed by default like Client Downloads)
        let tot_eta_part = if !active_uploads.is_empty() {
            let val = upload_total_eta
                .map(format_remaining_time)
                .unwrap_or_else(|| "--".to_string());
            format!(" | Total ETA: {:<5}", val)
        } else {
            String::new()
        };
        if active_sec == HostSection::Uploads {
            self.last_host_uploads_header_range =
                Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            let utitle = format!(
                "▼ Uploads — Active: {}{} — [u] Collapse  [f] Folders  [↑/↓] Scroll",
                active_uploads.len(),
                tot_eta_part
            );
            buf.draw_box(x, cur_y, w, expanded_h, &utitle, Color::Green, Color::Reset);
            let inner_h = expanded_h.saturating_sub(2);
            if active_uploads.is_empty() && inner_h > 0 {
                buf.draw_text(
                    x + 2,
                    cur_y + 1,
                    w.saturating_sub(4),
                    "No active uploads.",
                    Color::DarkGray,
                    Color::Reset,
                    false,
                );
            } else {
                let mut row_off = 0usize;
                for upload in active_uploads.iter().skip(self.upload_scroll_offset) {
                    if row_off >= inner_h {
                        break;
                    }
                    let pct = if upload.total_size > 0 {
                        (upload.bytes_sent as f64 / upload.total_size as f64).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let eta_str = if upload.bytes_sent >= upload.total_size && upload.total_size > 0
                    {
                        "0s".to_string()
                    } else if let Some(s) = upload_etas.eta_for(upload.id) {
                        format_remaining_time(s)
                    } else {
                        "--".to_string()
                    };
                    let speed_col = format!("{:>6.1} MB/s", upload.speed_mbps);
                    let eta_col = format!("ETA: {:<5}", eta_str);
                    let size_col = format!(
                        "{:>10} / {:<10}",
                        format_file_size(upload.bytes_sent),
                        format_file_size(upload.total_size),
                    );
                    let line = format!(
                        "↑ {} | {} | {} | {} ({})",
                        speed_col, eta_col, size_col, upload.file_name, upload.peer,
                    );
                    buf.draw_text(
                        x + 2,
                        cur_y + 1 + row_off,
                        w.saturating_sub(4),
                        &line,
                        Color::White,
                        Color::Reset,
                        false,
                    );
                    row_off += 1;
                    if row_off < inner_h {
                        let gauge_label = format!("{:.0}%", pct * 100.0);
                        buf.draw_gauge(
                            x + 2,
                            cur_y + 1 + row_off,
                            w.saturating_sub(4),
                            pct as f32,
                            &gauge_label,
                            Color::Green,
                            Color::Reset,
                        );
                        row_off += 1;
                    }
                }
            }
            cur_y += expanded_h;
        } else if cur_y + 1 < y + h {
            self.last_host_uploads_header_range = Some((cur_y, cur_y + 1));
            let uploads_summary = match active_uploads.as_slice() {
                [] => "▶ [u] Uploads: (No active uploads)  [Press 'u' to expand]".to_string(),
                [single] => {
                    let pct = if single.total_size > 0 {
                        (single.bytes_sent as f64 / single.total_size as f64).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let eta_str = if single.bytes_sent >= single.total_size && single.total_size > 0
                    {
                        " | ETA: 0s   ".to_string()
                    } else if let Some(s) = upload_etas.eta_for(single.id) {
                        format!(" | ETA: {:<5}", format_remaining_time(s))
                    } else {
                        " | ETA: --   ".to_string()
                    };
                    format!(
                        "▶ [u] Uploads: 1 active{} | {:>3.0}% | {:>6.1} MB/s{}  [Press 'u' to expand] — '{}'",
                        tot_eta_part,
                        pct * 100.0,
                        single.speed_mbps,
                        eta_str,
                        single.file_name,
                    )
                }
                _ => {
                    let total_speed_mbps: f32 = active_uploads.iter().map(|u| u.speed_mbps).sum();
                    format!(
                        "▶ [u] Uploads: {} active (multiple){} | {:>6.1} MB/s total  [Press 'u' to expand]",
                        active_uploads.len(),
                        tot_eta_part,
                        total_speed_mbps,
                    )
                }
            };
            buf.draw_box(
                x,
                cur_y,
                w,
                collapsed_h,
                &uploads_summary,
                Color::Green,
                Color::Reset,
            );
            cur_y += collapsed_h;
        }

        // 3. Server Activity Log Section
        if active_sec == HostSection::Logs {
            self.last_host_logs_header_range = Some((cur_y, cur_y + expanded_h.saturating_sub(1)));
            let scroll_tag = if self.server_log_scroll_offset > 0 {
                format!(
                    " [Scrolled +{} - 'End' for live]",
                    self.server_log_scroll_offset
                )
            } else {
                String::new()
            };
            let title = format!(
                "▼ Server Activity Log{} — [l] Collapse  [c] Clear  [↑/↓/PgUp/PgDn] Scroll",
                scroll_tag
            );
            buf.draw_box(
                x,
                cur_y,
                w,
                expanded_h,
                &title,
                Color::DarkGray,
                Color::Reset,
            );

            buf.draw_text(
                x + 2,
                cur_y + 1,
                w.saturating_sub(4),
                &format!("Log file: {}", log_full_path),
                Color::LightCyan,
                Color::Reset,
                false,
            );

            let rows = expanded_h.saturating_sub(3);
            let total_logs = self.server_logs.len();
            let max_offset = total_logs.saturating_sub(rows);
            if self.server_log_scroll_offset > max_offset {
                self.server_log_scroll_offset = max_offset;
            }
            let end_idx = total_logs.saturating_sub(self.server_log_scroll_offset);
            let start_idx = end_idx.saturating_sub(rows);

            for (i, idx) in (start_idx..end_idx).enumerate() {
                if let Some(evt) = self.server_logs.get(idx) {
                    let fg = if evt.is_error {
                        Color::Red
                    } else {
                        Color::Gray
                    };
                    let line = format!("[{}] {}", evt.timestamp, evt.message);
                    buf.draw_text(
                        x + 2,
                        cur_y + 2 + i,
                        w.saturating_sub(4),
                        &line,
                        fg,
                        Color::Reset,
                        false,
                    );
                }
            }
        } else if cur_y + 1 < y + h {
            self.last_host_logs_header_range = Some((cur_y, cur_y + 1));
            let last_log = self
                .server_logs
                .back()
                .map(|evt| format!("[{}] {}", evt.timestamp, evt.message))
                .unwrap_or_else(|| "(No activity yet)".to_string());
            let log_summary = format!("▶ [l] Activity Log: {}  [Press 'l' to expand]", last_log);
            buf.draw_box(
                x,
                cur_y,
                w,
                collapsed_h,
                &log_summary,
                Color::DarkGray,
                Color::Reset,
            );
        }
    }

    pub(super) fn render_secret_setup_screen(&mut self, buf: &mut ScreenBuffer) {
        let w = buf.width;
        let h = buf.height;

        buf.fill_rect(0, 0, w, 1, Color::White, Color::DarkBlue);
        buf.draw_text(
            0,
            0,
            w,
            " LanShare TUI — Share-Ring Setup ",
            Color::LightCyan,
            Color::DarkBlue,
            true,
        );

        let mw = w.saturating_sub(6).min(88);
        let mh = 13;
        let mx = (w.saturating_sub(mw)) / 2;
        let my = (h.saturating_sub(mh)) / 2;

        buf.draw_box(
            mx,
            my,
            mw,
            mh,
            "Enter Share-Ring Secret",
            Color::Cyan,
            Color::Reset,
        );

        buf.draw_text(
            mx + 2,
            my + 1,
            mw.saturating_sub(4),
            "Join an existing ring by entering a secret others shared with you,",
            Color::White,
            Color::Reset,
            false,
        );
        buf.draw_text(
            mx + 2,
            my + 2,
            mw.saturating_sub(4),
            "or create a new ring by typing a secret or pressing [Tab] for random.",
            Color::Gray,
            Color::Reset,
            false,
        );

        let secret_label = format!("Secret (min {} characters):", MIN_SECRET_LEN);
        buf.draw_text(
            mx + 2,
            my + 4,
            mw.saturating_sub(4),
            &secret_label,
            Color::LightCyan,
            Color::Reset,
            true,
        );

        buf.draw_cursor_input(
            mx + 2,
            my + 5,
            mw.saturating_sub(4),
            "> ",
            &self.ring_secret,
            self.secret_cursor_idx,
            Color::Green,
            Color::Reset,
        );

        let secret_len = self.ring_secret.trim().len();
        let is_valid = secret_len >= MIN_SECRET_LEN;
        let status_msg = if is_valid {
            format!("Status: Ready to connect ({} chars)", secret_len)
        } else if secret_len == 0 {
            "Status: Enter Share-Ring secret to begin".to_string()
        } else {
            format!(
                "Status: Too short ({} / {} chars required)",
                secret_len, MIN_SECRET_LEN
            )
        };
        let status_color = if is_valid {
            Color::Green
        } else if secret_len == 0 {
            Color::Gray
        } else {
            Color::Yellow
        };
        buf.draw_text(
            mx + 2,
            my + 7,
            mw.saturating_sub(4),
            &status_msg,
            status_color,
            Color::Reset,
            false,
        );

        let copy_hint = "[Enter] Confirm  [Tab] Random Secret  [F2] Copy (or Click)";
        let copy_row = my + 9;
        if let Some(rel_idx) = copy_hint.find("[F2] Copy") {
            let start = mx + 2 + rel_idx;
            let end = start + "[F2] Copy (or Click)".len().saturating_sub(1);
            self.last_login_copy_bounds = Some((copy_row, start, end));
        }
        buf.draw_text(
            mx + 2,
            copy_row,
            mw.saturating_sub(4),
            copy_hint,
            Color::Gray,
            Color::Reset,
            false,
        );
        buf.draw_text(
            mx + 2,
            my + 10,
            mw.saturating_sub(4),
            "[Ctrl+V / Shift+Ins] Paste (Replace)   [Ctrl+U] Clear   [Esc] Quit",
            Color::Gray,
            Color::Reset,
            false,
        );

        if let Some((ref flash, _)) = self.status_flash {
            buf.draw_text(
                mx + 2,
                my + 11,
                mw.saturating_sub(4),
                flash,
                Color::Magenta,
                Color::Reset,
                true,
            );
        }

        // Bottom footer
        let footer_y = h.saturating_sub(1);
        buf.fill_rect(0, footer_y, w, 1, Color::White, Color::DarkBlue);
        buf.draw_text(
            0,
            footer_y,
            w,
            " Type secret, [Tab] Random, [F2] Copy, [Ctrl+V/Shift+Ins] Replace, [Enter] Start.",
            Color::White,
            Color::DarkBlue,
            false,
        );
    }

    pub(super) fn open_about_url(&mut self, url: &str, label: &str) {
        match open_url(url) {
            Ok(()) => self.set_flash(format!("Opened {} in browser.", label)),
            Err(e) => self.set_flash(format!("Could not open {} ({}): {}", label, e, url)),
        }
    }

    pub(super) fn render_how_it_works_modal(&mut self, buf: &mut ScreenBuffer) {
        self.last_about_github_bounds = None;
        self.last_about_updates_bounds = None;

        let mw = buf.width.saturating_sub(6).min(84);
        let mh = 18.min(buf.height.saturating_sub(2));
        let mx = (buf.width.saturating_sub(mw)) / 2;
        let my = (buf.height.saturating_sub(mh)) / 2;

        buf.draw_box(
            mx,
            my,
            mw,
            mh,
            "About LanShare — How LanShare Works",
            Color::Cyan,
            Color::Black,
        );

        let github_line = format!("[g] GitHub: {}", GITHUB_REPO_URL);
        let updates_line = format!("[u] Updates: {}", GITHUB_RELEASES_URL);
        let lines = [
            (
                format!(
                    "LanShare v{} — Peer-to-Peer LAN Folder Sharing",
                    env!("CARGO_PKG_VERSION")
                ),
                Color::LightCyan,
                true,
            ),
            ("Author: Jokke Heikkilä".to_string(), Color::White, false),
            (github_line, Color::Cyan, false),
            (updates_line, Color::Cyan, false),
            ("".to_string(), Color::Gray, false),
            (
                "Encrypted peer-to-peer LAN folder sharing powered by Share-Ring.".to_string(),
                Color::Gray,
                false,
            ),
            (
                "1. Enter your Share-Ring Secret to discover computers or share folders."
                    .to_string(),
                Color::White,
                false,
            ),
            (
                "2. In 'Browse LAN', press [s] to scan peers, or [i] to connect directly by IP."
                    .to_string(),
                Color::White,
                false,
            ),
            (
                "3. In 'Share Files', add folders/files and press [S] to start sharing read-only."
                    .to_string(),
                Color::White,
                false,
            ),
            ("".to_string(), Color::Gray, false),
            ("Security Guarantees:".to_string(), Color::Green, true),
            (
                "• Zero-Trust mutual TLS authentication (mTLS) with ephemeral in-memory certs."
                    .to_string(),
                Color::Gray,
                false,
            ),
            (
                "• 100% Read-Only: Guests cannot write, upload, modify, or delete any files."
                    .to_string(),
                Color::Gray,
                false,
            ),
            (
                "• Zero Cloud: Direct peer-to-peer transfers over local Wi-Fi / Ethernet."
                    .to_string(),
                Color::Gray,
                false,
            ),
            ("".to_string(), Color::Gray, false),
            (
                "Click links or press [g] GitHub / [u] Updates. [Enter]/[Esc]/[?] to close."
                    .to_string(),
                Color::Yellow,
                true,
            ),
        ];

        let max_w = mw.saturating_sub(4);
        for (i, (text, color, bold)) in lines.iter().enumerate() {
            if i + 2 >= mh {
                break;
            }
            let row = my + 1 + i;
            let start = mx + 2;
            let visible_chars = text.chars().count().min(max_w);
            if visible_chars > 0 {
                let end = start + visible_chars - 1;
                if i == 2 {
                    self.last_about_github_bounds = Some((row, start, end));
                } else if i == 3 {
                    self.last_about_updates_bounds = Some((row, start, end));
                }
            }
            buf.draw_text(start, row, max_w, text, *color, Color::Black, *bold);
        }
    }

    pub(super) fn render_input_prompt_modal(&self, buf: &mut ScreenBuffer, prompt: &InputPrompt) {
        let mw = buf.width.saturating_sub(8).min(76);
        let mh = 9;
        let mx = (buf.width.saturating_sub(mw)) / 2;
        let my = (buf.height.saturating_sub(mh)) / 2;

        buf.draw_box(mx, my, mw, mh, &prompt.title, Color::Yellow, Color::Black);
        buf.draw_text(
            mx + 2,
            my + 1,
            mw.saturating_sub(4),
            &prompt.hint,
            Color::LightCyan,
            Color::Black,
            false,
        );

        buf.draw_cursor_input(
            mx + 2,
            my + 3,
            mw.saturating_sub(4),
            "> ",
            &prompt.value,
            prompt.cursor_idx,
            Color::Green,
            Color::Black,
        );

        if let Some(ref err) = prompt.error {
            buf.draw_text(
                mx + 2,
                my + 5,
                mw.saturating_sub(4),
                &format!("[!] {}", err),
                Color::Red,
                Color::Black,
                true,
            );
        } else if prompt.kind == InputPromptKind::AddHostFolder
            || prompt.kind == InputPromptKind::AddHostFile
        {
            let val = prompt.value.trim();
            if !val.is_empty() {
                let path = Self::expand_tilde(val);
                let res = if prompt.kind == InputPromptKind::AddHostFile {
                    validate_shared_file(&path)
                } else {
                    validate_shared_folder(&path)
                };
                match res {
                    Ok(safe) => {
                        let size_suffix = if safe.is_file() {
                            std::fs::metadata(&safe)
                                .map(|m| format!(" ({})", format_file_size(m.len())))
                                .unwrap_or_default()
                        } else {
                            String::new()
                        };
                        buf.draw_text(
                            mx + 2,
                            my + 5,
                            mw.saturating_sub(4),
                            &format!("Resolves to: {}{}", safe.display(), size_suffix),
                            Color::Green,
                            Color::Black,
                            false,
                        );
                    }
                    Err(e) => {
                        buf.draw_text(
                            mx + 2,
                            my + 5,
                            mw.saturating_sub(4),
                            &format!("[!] {}", e),
                            Color::Yellow,
                            Color::Black,
                            false,
                        );
                    }
                }
            }
        } else if prompt.kind == InputPromptKind::DestFolder {
            let val = prompt.value.trim();
            if !val.is_empty() {
                let path = Self::expand_tilde(val);
                match crate::security::ensure_safe_client_dir(&path) {
                    Ok(()) => {
                        buf.draw_text(
                            mx + 2,
                            my + 5,
                            mw.saturating_sub(4),
                            &format!("Resolves to: {}", path.display()),
                            Color::Green,
                            Color::Black,
                            false,
                        );
                    }
                    Err(e) => {
                        buf.draw_text(
                            mx + 2,
                            my + 5,
                            mw.saturating_sub(4),
                            &format!("[!] {}", e),
                            Color::Yellow,
                            Color::Black,
                            false,
                        );
                    }
                }
            }
        }

        buf.draw_text(
            mx + 2,
            my + 7,
            mw.saturating_sub(4),
            "[Enter] Confirm  [Esc] Cancel  [F2] Copy  [Ctrl+V/Shift+Ins] Paste",
            Color::Gray,
            Color::Black,
            false,
        );
    }
}
