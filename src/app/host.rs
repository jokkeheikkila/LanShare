use super::*;

impl LanShareApp {
    pub(super) fn start_hosting_server(&mut self) {
        self.clear_errors();
        if self.server_handle.is_some()
            || self.host_folders.is_empty()
            || self.ring_secret.trim().len() < MIN_SECRET_LEN
        {
            return;
        }
        let folders_clone = self.host_folders.clone();
        let pwd = self.ring_secret.trim().to_string();
        let log_tx = self.server_log_tx.clone();

        match self
            .tokio_rt
            .block_on(server::start_server(folders_clone, pwd, None, log_tx))
        {
            Ok(handle) => {
                if self.test_mode {
                    crate::core::spawn_mock_server_downloads(&self.tokio_rt, &handle);
                }
                let my_ip = handle.local_ip.clone();
                let my_port = handle.port;
                self.server_handle = Some(handle);
                self.host_error = None;
                let my_name = crate::network::get_computer_name();
                if !self
                    .discovered_peers
                    .iter()
                    .any(|p| self.is_local_peer(p) && p.port == my_port)
                {
                    self.discovered_peers.push(DiscoveredPeer {
                        host_name: my_name,
                        ip: my_ip,
                        port: my_port,
                        last_seen: Instant::now(),
                    });
                    sort_peers_alphabetically(&mut self.discovered_peers);
                }
            }
            Err(e) => {
                self.host_error = Some(format!("Failed to start server: {}", e));
            }
        }
    }

    pub(super) fn add_host_paths(
        &mut self,
        paths: Vec<PathBuf>,
        validator: fn(&std::path::Path) -> Result<PathBuf, String>,
    ) {
        let mut added_any = false;
        for path in paths {
            match validator(&path) {
                Ok(safe) => {
                    if !self.host_folders.contains(&safe) {
                        self.host_share_sizes.invalidate(&safe);
                        self.host_folders.push(safe);
                        added_any = true;
                    }
                }
                Err(e) => self.host_error = Some(e),
            }
        }
        if added_any {
            sort_shared_paths(&mut self.host_folders);
            if let Some(ref handle) = self.server_handle {
                if let Err(e) = handle.update_shared_folders(self.host_folders.clone()) {
                    self.host_error = Some(e);
                }
            } else if self.ring_secret.trim().len() >= MIN_SECRET_LEN {
                self.start_hosting_server();
            }
        }
    }

    pub(super) fn remove_host_folder(&mut self, idx: usize) {
        self.clear_errors();
        if idx >= self.host_folders.len() {
            return;
        }
        let is_last = self.host_folders.len() <= 1;
        let is_running = self
            .server_handle
            .as_ref()
            .map(|h| h.is_running.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false);
        let active_for_folder = self
            .server_handle
            .as_ref()
            .map(|h| h.active_downloads_for_folder(&self.host_folders[idx]))
            .unwrap_or(0);

        if is_last && self.server_handle.is_some() {
            if is_running && (self.active_server_downloads() > 0 || active_for_folder > 0) {
                self.pending_remove_host_folder_idx = Some(idx);
                self.show_stop_server_confirm_dialog = true;
            } else {
                let removed = self.host_folders.remove(idx);
                self.host_share_sizes.invalidate(&removed);
                self.host_error = None;
                self.stop_hosting_server();
            }
            return;
        }

        if is_running && active_for_folder > 0 {
            self.pending_remove_host_folder_idx = Some(idx);
            self.show_stop_server_confirm_dialog = true;
            return;
        }

        let removed = self.host_folders.remove(idx);
        self.host_share_sizes.invalidate(&removed);
        self.host_error = None;
        if let Some(ref handle) = self.server_handle {
            if let Err(e) = handle.update_shared_folders(self.host_folders.clone()) {
                self.host_error = Some(e);
            }
        }
    }

    pub(super) fn stop_hosting_server(&mut self) {
        self.clear_errors();
        let local_ips = self.local_ips.clone();
        let s_ip = self.server_handle.as_ref().map(|h| h.local_ip.clone());
        let s_port = self.server_handle.as_ref().map(|h| h.port);
        if let Some(handle) = self.server_handle.take() {
            let _ = handle.stop_sender.send(());
        }
        self.discovered_peers.retain(|p| {
            !((local_ips.contains(&p.ip) || s_ip.as_deref() == Some(&p.ip) || p.ip == "127.0.0.1")
                && s_port == Some(p.port))
        });
    }

    pub(super) fn render_host_central_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.palette(&ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.global_style()).fill(p.panel_bg))
            .show(ui, |ui| {
                self.render_host_tab(ui);
            });
    }

    pub(super) fn render_host_tab(&mut self, ui: &mut egui::Ui) {
        let is_running = self.server_handle.is_some();
        let p = self.palette(ui.ctx());

        ui.add_space(8.0);

        // 1. Host Status & Controls (Top Card - fixed height across stopped/active states)
        let host_ip = self
            .server_handle
            .as_ref()
            .map(|h| h.local_ip.clone())
            .unwrap_or_else(|| {
                self.local_ips
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "127.0.0.1".to_string())
            });

        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                if is_running {
                    ui.label(
                        RichText::new("● SHARING ACTIVE ON LAN")
                            .size(15.0)
                            .monospace()
                            .strong()
                            .color(p.accent_green),
                    );
                } else {
                    ui.label(
                        RichText::new("○ SERVER STOPPED")
                            .size(15.0)
                            .monospace()
                            .strong()
                            .color(p.text_muted),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_running {
                        let stop_btn = egui::Button::new(
                            RichText::new("Stop Sharing")
                                .size(15.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .min_size(Vec2::new(170.0, 36.0))
                        .fill(p.accent_red);

                        if ui.add(stop_btn).clicked() {
                            if self.active_server_downloads() > 0 {
                                self.pending_remove_host_folder_idx = None;
                                self.show_stop_server_confirm_dialog = true;
                            } else {
                                self.stop_hosting_server();
                            }
                        }
                    } else if !self.host_folders.is_empty() {
                        let has_valid_pwd = self.ring_secret.trim().len() >= MIN_SECRET_LEN;

                        ui.add_enabled_ui(has_valid_pwd, |ui| {
                            let start_btn = egui::Button::new(
                                RichText::new("Start Sharing")
                                    .size(15.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .min_size(Vec2::new(170.0, 36.0))
                            .fill(p.accent_green);

                            if ui.add(start_btn).clicked() {
                                self.start_hosting_server();
                            }
                        });
                    }
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            {
                let spacing_x = 6.0_f32;
                let btn_size = egui::vec2(28.0, 26.0);
                let prompt_galley = egui::WidgetText::from(
                    RichText::new("Host IP:").size(13.5).color(p.text_muted),
                )
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Body,
                );
                let ip_galley = egui::WidgetText::from(
                    RichText::new(&host_ip)
                        .monospace()
                        .size(13.5)
                        .strong()
                        .color(p.text_primary),
                )
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Monospace,
                );

                let row_height = btn_size
                    .y
                    .max(prompt_galley.size().y)
                    .max(ip_galley.size().y);
                let total_w = prompt_galley.size().x
                    + spacing_x
                    + ip_galley.size().x
                    + spacing_x
                    + btn_size.x;
                let (_row_id, row_rect) = ui.allocate_space(egui::vec2(total_w, row_height));

                let (prompt_pos, ip_pos, copy_rect) = Self::compute_download_header_layout(
                    row_rect,
                    &prompt_galley,
                    &ip_galley,
                    spacing_x,
                    btn_size,
                );

                if ui.is_rect_visible(row_rect) {
                    ui.painter().galley(prompt_pos, prompt_galley, p.text_muted);
                    ui.painter().galley(ip_pos, ip_galley, p.text_primary);
                }

                let copy_interact = ui.interact(
                    copy_rect,
                    ui.make_persistent_id("host_ip_copy_btn"),
                    egui::Sense::click(),
                );
                let copy_ip_resp = Self::paint_icon_button(
                    ui,
                    copy_rect,
                    copy_interact,
                    "Copy Host IP to clipboard",
                    |ui, rect, color| {
                        Self::draw_mini_copy_icon_in_rect(ui, rect, color);
                    },
                );
                if copy_ip_resp.clicked() {
                    self.clear_errors();
                    self.copy_to_clipboard(ui.ctx(), &host_ip, "Host IP");
                }
            }
        });

        ui.add_space(10.0);

        let active_uploads = self
            .server_handle
            .as_ref()
            .map(|h| h.active_uploads_snapshot())
            .unwrap_or_default();
        let min_uploads_h = 76.0_f32;
        let host_avail_h = ui.available_height();
        let max_uploads_h = (host_avail_h - 140.0).max(min_uploads_h);
        let upload_h = self
            .upload_section_height
            .clamp(min_uploads_h, max_uploads_h);
        let folders_area_h = (host_avail_h - upload_h - 22.0).max(110.0);

        // 2. Shared Folders & Files (Middle Card)
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), folders_area_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.group(|ui| {
                    ui.set_min_height((folders_area_h - 4.0).max(80.0));
                    ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Shared Folders & Files")
                        .size(16.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                if ui
                    .button("Add Folder(s)...")
                    .on_hover_text("Select one or multiple folders to share (Ctrl/Shift+Click)")
                    .clicked()
                {
                    self.clear_errors();
                    if let Some(folders) = rfd::FileDialog::new().pick_folders() {
                        self.add_host_paths(folders, validate_shared_folder);
                    }
                }
                if ui
                    .button("Add File(s)...")
                    .on_hover_text("Select one or multiple individual files to share")
                    .clicked()
                {
                    self.clear_errors();
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        self.add_host_paths(files, validate_shared_file);
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !is_running && !self.host_folders.is_empty() && ui.button("Clear All").clicked() {
                        self.clear_errors();
                        self.host_folders.clear();
                        self.host_share_sizes.clear();
                    }
                });
            });

            ui.add_space(6.0);

            if self.host_folders.is_empty() {
                ui.label(
                    RichText::new(
                        "No folders or files added yet. Click 'Add Folder(s)...', 'Add File(s)...', or drag & drop items below.",
                    )
                    .color(p.text_muted),
                );
            } else {
                let mut remove_idx = None;
                let mut open_folder_target = None;
                let mut next_hovered_host_remove = None;
                let err_reserve = if self.host_error.is_some() { 24.0 } else { 0.0 };
                let scroll_max_h = (ui.available_height() - 62.0 - err_reserve).max(48.0);
                let ctx_for_sizes = ui.ctx().clone();
                let repaint_cb: Arc<dyn Fn() + Send + Sync> =
                    Arc::new(move || ctx_for_sizes.request_repaint());
                ui.spacing_mut().scroll = Self::visible_scroll_style();
                ScrollArea::vertical()
                    .id_salt("host_folders_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .max_height(scroll_max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (idx, folder) in self.host_folders.iter().enumerate() {
                            let is_remove_hovered = self.hovered_host_remove_idx == Some(idx);
                            let is_dir_share = folder.is_dir();

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                let remove_tip = if is_dir_share {
                                    "Remove folder"
                                } else {
                                    "Remove file"
                                };
                                let btn = ui.button("✖").on_hover_text(remove_tip);
                                if btn.hovered() {
                                    next_hovered_host_remove = Some(idx);
                                }
                                if btn.clicked() {
                                    remove_idx = Some(idx);
                                }

                                let link_color = if is_remove_hovered {
                                    p.accent_red
                                } else {
                                    p.accent_blue
                                };
                                let icon_resp = if is_dir_share {
                                    Self::draw_mini_folder_icon(ui, link_color)
                                } else {
                                    Self::draw_mini_file_icon(ui, link_color)
                                };
                                if icon_resp.clicked() {
                                    open_folder_target = Some(folder.clone());
                                }

                                let folder_str = clean_display_path(folder);
                                let link_label = egui::Label::new(
                                    RichText::new(&folder_str)
                                        .size(14.0)
                                        .strong()
                                        .color(link_color),
                                )
                                .sense(egui::Sense::click());
                                let (galley_pos, galley, resp) = link_label.layout_in_ui(ui);
                                let is_link_hovered = resp.hovered() || icon_resp.hovered();
                                if is_link_hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                                }

                                // Highlight only the selected path not the whole line
                                if is_remove_hovered {
                                    let red_alpha = if p.is_dark { 28 } else { 44 };
                                    ui.painter().rect_filled(
                                        resp.rect.expand2(egui::vec2(4.0, 2.0)),
                                        CornerRadius::same(4),
                                        Color32::from_rgba_unmultiplied(239, 68, 68, red_alpha),
                                    );
                                } else if is_link_hovered {
                                    let blue_alpha = if p.is_dark { 20 } else { 44 };
                                    ui.painter().rect_filled(
                                        resp.rect.expand2(egui::vec2(4.0, 2.0)),
                                        CornerRadius::same(4),
                                        Color32::from_rgba_unmultiplied(37, 99, 235, blue_alpha),
                                    );
                                }

                                if ui.is_rect_visible(resp.rect) {
                                    let underline = if is_link_hovered {
                                        Stroke::new(1.0_f32, link_color)
                                    } else {
                                        Stroke::NONE
                                    };
                                    ui.painter().add(
                                        egui::epaint::TextShape::new(galley_pos, galley, link_color)
                                            .with_underline(underline),
                                    );
                                }
                                if resp.clicked() {
                                    open_folder_target = Some(folder.clone());
                                }

                                match self
                                    .host_share_sizes
                                    .get_or_request(folder, Some(repaint_cb.clone()))
                                {
                                    SharedPathSizeStatus::Ready(bytes) => {
                                        ui.label(
                                            RichText::new(format!("({})", format_file_size(bytes)))
                                                .size(12.5)
                                                .monospace()
                                                .color(p.text_muted),
                                        );
                                    }
                                    SharedPathSizeStatus::Calculating => {
                                        ui.label(
                                            RichText::new("(...)")
                                                .size(12.5)
                                                .monospace()
                                                .color(p.text_muted),
                                        );
                                    }
                                    SharedPathSizeStatus::Unavailable => {}
                                }

                                let canonical_folder = folder
                                    .canonicalize()
                                    .ok()
                                    .map(|p| clean_path(&p));
                                let folder_ul_count = active_uploads
                                    .iter()
                                    .filter(|u| {
                                        u.folder_root == *folder
                                            || clean_path(&u.folder_root) == clean_path(folder)
                                            || canonical_folder
                                                .as_ref()
                                                .is_some_and(|c| c == &u.folder_root)
                                    })
                                    .count();
                                if folder_ul_count > 0 {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!("↑ {} uploading", folder_ul_count))
                                            .size(12.5)
                                            .strong()
                                            .color(p.accent_green),
                                    );
                                }
                            });
                        }
                    });

                if self.hovered_host_remove_idx != next_hovered_host_remove {
                    self.hovered_host_remove_idx = next_hovered_host_remove;
                    ui.ctx().request_repaint();
                }

                if let Some(target) = open_folder_target {
                    self.clear_errors();
                    let open_res = if target.is_dir() {
                        open_folder_in_explorer(&target)
                    } else {
                        reveal_file_in_explorer(&target)
                    };
                    if let Err(e) = open_res {
                        self.host_error = Some(e);
                    }
                }

                if let Some(idx) = remove_idx {
                    self.remove_host_folder(idx);
                }
            }

            ui.add_space(8.0);

            // Drag & Drop Box
            let drop_frame = egui::Frame {
                inner_margin: egui::Margin::same(14),
                outer_margin: egui::Margin::same(2),
                corner_radius: CornerRadius::same(8),
                shadow: egui::epaint::Shadow::NONE,
                fill: p.card_bg,
                stroke: Stroke::new(1.0_f32, p.border),
            };
            drop_frame.show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Drag & Drop Folders or Files Here")
                            .strong()
                            .size(13.5)
                            .color(p.accent_blue),
                    );
                });
            });

            if let Some(ref err) = self.host_error {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Error: {}", err)).color(p.accent_red));
            }
                });
            },
        );

        // 3. Uploads Section (Always-Visible Resizable Splitter & Progress Panel)
        ui.add_space(2.0);
        Self::draw_vertical_splitter(
            ui,
            &p,
            &mut self.upload_section_height,
            min_uploads_h,
            max_uploads_h,
        );
        ui.add_space(2.0);
        let upload_etas =
            compute_active_uploads_etas(&active_uploads, &mut self.upload_total_eta_stabilizer);
        let target_h = (ui.available_height() - 4.0).min(upload_h).max(70.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), target_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.group(|ui| {
                    ui.set_min_height((target_h - 8.0).max(60.0));
                    ui.horizontal(|ui| {
                        let mut header_text = format!("Uploads — Active: {}", active_uploads.len());
                        if let Some(tot_s) = upload_etas.total_eta {
                            header_text.push_str(&format!(
                                " | Total ETA: {}",
                                format_remaining_time(tot_s)
                            ));
                        }
                        ui.label(RichText::new(header_text).strong());
                    });
                    ui.separator();
                    if active_uploads.is_empty() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("No active uploads.")
                                .small()
                                .color(p.text_muted),
                        );
                    } else {
                        ui.spacing_mut().scroll = Self::visible_scroll_style();
                        let scroll_h = (ui.available_height() - 8.0).max(35.0);
                        ScrollArea::vertical()
                            .id_salt("host_uploads_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .show(ui, |ui| {
                                for (u_idx, upload) in active_uploads.iter().enumerate() {
                                    if u_idx > 0 {
                                        ui.add_space(4.0);
                                    }
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{} ({})",
                                                    upload.file_name, upload.peer
                                                ))
                                                .strong()
                                                .color(p.accent_green),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let pct = if upload.total_size > 0 {
                                            (upload.bytes_sent as f32 / upload.total_size as f32)
                                                .clamp(0.0, 1.0)
                                        } else {
                                            0.0
                                        };
                                        let avail_w = ui.available_width();
                                        let right_pad = 8.0_f32;
                                        let speed_col_w = 94.0_f32;
                                        let eta_col_w = 78.0_f32;
                                        let size_col_w = 148.0_f32;
                                        let metrics_total_w = right_pad
                                            + speed_col_w
                                            + eta_col_w
                                            + size_col_w
                                            + 6.0 * 3.0;
                                        let bar_w = (avail_w - metrics_total_w).max(90.0);

                                        ui.add(
                                            egui::ProgressBar::new(pct)
                                                .show_percentage()
                                                .desired_width(bar_w),
                                        );

                                        Self::render_right_aligned_metric_col(
                                            ui,
                                            speed_col_w,
                                            |ui| {
                                                if upload.speed_mbps > 0.0 {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:>6.1} MB/s",
                                                            upload.speed_mbps
                                                        ))
                                                        .monospace(),
                                                    );
                                                }
                                            },
                                        );

                                        Self::render_right_aligned_metric_col(
                                            ui,
                                            eta_col_w,
                                            |ui| {
                                                let remaining = upload
                                                    .total_size
                                                    .saturating_sub(upload.bytes_sent);
                                                if remaining > 0 {
                                                    if let Some(eta_s) =
                                                        upload_etas.eta_for(upload.id)
                                                    {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "ETA: {:<4}",
                                                                format_remaining_time(eta_s)
                                                            ))
                                                            .monospace()
                                                            .strong()
                                                            .color(p.accent_blue),
                                                        );
                                                    }
                                                }
                                            },
                                        );

                                        Self::render_right_aligned_metric_col(
                                            ui,
                                            size_col_w,
                                            |ui| {
                                                if upload.total_size > 0 {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} / {}",
                                                            format_file_size(upload.bytes_sent),
                                                            format_file_size(upload.total_size)
                                                        ))
                                                        .monospace()
                                                        .color(p.text_muted),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    }
                });
            },
        );
    }
}
