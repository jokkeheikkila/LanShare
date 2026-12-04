use super::*;

impl LanShareApp {
    pub(super) fn render_about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }

        let should_focus = self.focus_about_window;
        self.focus_about_window = false;

        let inner_size = Vec2::new(540.0, 535.0);
        if self.about_window_pos.is_none() {
            self.about_window_pos = Self::centered_viewport_position(ctx, inner_size);
        }

        let mut close_requested = false;
        let mut builder = egui::ViewportBuilder::default()
            .with_title("About LanShare")
            .with_inner_size(inner_size)
            .with_min_inner_size([460.0, 360.0])
            .with_active(true)
            .with_resizable(true);

        if let Some(pos) = self.about_window_pos {
            builder = builder.with_position(pos);
        }

        if let Some(icon) = app_icon() {
            builder = builder.with_icon(icon);
        }

        let is_dark = self.effective_dark_mode(ctx);
        let p = self.palette(ctx);

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("about_viewport"),
            builder,
            |ui, _class| {
                let ctx = ui.ctx().clone();
                if should_focus {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if ctx.global_style().visuals.dark_mode != is_dark {
                    configure_readable_style(&ctx, is_dark);
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    close_requested = true;
                }

                let panel_bg = p.panel_bg;
                egui::CentralPanel::default()
                    .frame(egui::Frame::central_panel(&ctx.global_style()).fill(panel_bg))
                    .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("about_scroll_area")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(8.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(format!("LanShare v{}", env!("CARGO_PKG_VERSION")))
                                        .strong()
                                        .size(20.0)
                                        .color(p.text_primary),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Author: Jokke Heikkilä")
                                        .size(13.0)
                                        .color(p.text_muted),
                                );
                                ui.add_space(4.0);
                                Self::render_about_link(
                                    ui,
                                    &p,
                                    GITHUB_REPO_URL,
                                    GITHUB_REPO_URL,
                                );
                                ui.add_space(2.0);
                                Self::render_about_link(
                                    ui,
                                    &p,
                                    "Check for updates (GitHub Releases)",
                                    GITHUB_RELEASES_URL,
                                );
                            });

                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(10.0);

                            ui.label("Encrypted peer-to-peer LAN folder sharing powered by Share-Ring.");
                            ui.add_space(6.0);
                            ui.label("1. Enter your Share-Ring Secret to discover computers or share folders.");
                            ui.add_space(3.0);
                            ui.label("2. In 'Browse LAN', click 'Scan' to list peers, or connect directly by IP.");
                            ui.add_space(3.0);
                            ui.label("3. In 'Share Files', add folders or files and click 'Start Sharing' to share them read-only.");

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Security Guarantees:")
                                    .strong()
                                    .color(p.accent_green),
                            );
                            ui.label("• Zero-Trust mutual TLS authentication (mTLS) with ephemeral in-memory certificates.");
                            ui.label("• 100% Read-Only: Guests cannot write, upload, modify, or delete any files.");
                            ui.label("• Zero Cloud: Direct peer-to-peer transfers over local Wi-Fi / Ethernet at max NIC speed.");

                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| {
                                let close_btn = egui::Button::new(
                                    RichText::new("Close")
                                        .color(p.btn_primary_text)
                                        .strong(),
                                )
                                .fill(p.btn_primary_bg)
                                .min_size(Vec2::new(120.0, 34.0));
                                if ui.add(close_btn).clicked() {
                                    close_requested = true;
                                }
                            });
                            ui.add_space(8.0);
                        });
                });
            },
        );

        if close_requested {
            self.show_about = false;
            self.about_window_pos = None;
        }
    }

    pub(super) fn render_log_window(&mut self, ctx: &egui::Context) {
        if !self.show_log_window {
            return;
        }

        let should_focus = self.focus_log_window;
        self.focus_log_window = false;

        let mut close_requested = false;
        let mut clear_logs = false;

        let client_count = self.client_logs.len();
        let server_count = self.server_logs.len();
        let mut log_auto_scroll = self.log_auto_scroll;
        let mut log_source_filter = self.log_source_filter;
        let client_logs_clone = self.client_logs.clone();
        let server_logs_clone = self.server_logs.clone();

        let inner_size = Vec2::new(960.0, 520.0);
        if self.log_window_pos.is_none() {
            self.log_window_pos = Self::centered_viewport_position(ctx, inner_size);
        }

        let mut builder = egui::ViewportBuilder::default()
            .with_title("Activity & Transfer Logs")
            .with_inner_size(inner_size)
            .with_min_inner_size([900.0, 340.0])
            .with_active(true)
            .with_resizable(true);

        if let Some(pos) = self.log_window_pos {
            builder = builder.with_position(pos);
        }

        if let Some(icon) = app_icon() {
            builder = builder.with_icon(icon);
        }

        let is_dark = self.effective_dark_mode(ctx);
        let p = self.palette(ctx);

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("activity_logs_viewport"),
            builder,
            |ui, _class| {
                let ctx = ui.ctx().clone();
                if should_focus {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if ctx.global_style().visuals.dark_mode != is_dark {
                    configure_readable_style(&ctx, is_dark);
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    close_requested = true;
                }

                let panel_bg = p.panel_bg;
                egui::CentralPanel::default()
                    .frame(egui::Frame::central_panel(&ctx.global_style()).fill(panel_bg))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Right side controls rendered right-to-left first so they occupy their needed space on the right
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button("Clear")
                                        .on_hover_text(
                                            "Clear window display (log file on disk is preserved)",
                                        )
                                        .clicked()
                                    {
                                        clear_logs = true;
                                    }

                                    ui.checkbox(&mut log_auto_scroll, "Auto-scroll");

                                    // Left side controls in remaining horizontal space (will never overlap right side)
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new("Filter:")
                                                    .size(13.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.selectable_value(
                                                &mut log_source_filter,
                                                LogSourceFilter::All,
                                                format!("All ({})", client_count + server_count),
                                            );
                                            ui.selectable_value(
                                                &mut log_source_filter,
                                                LogSourceFilter::Client,
                                                format!("Client ({})", client_count),
                                            );
                                            ui.selectable_value(
                                                &mut log_source_filter,
                                                LogSourceFilter::Server,
                                                format!("Server ({})", server_count),
                                            );

                                            ui.add_space(8.0);

                                            let log_path = crate::core::get_log_file_path();
                                            let log_file_name = log_path
                                                .file_name()
                                                .map(|s| s.to_string_lossy().to_string())
                                                .unwrap_or_else(|| "lanshare.log".to_string());

                                            let spool_spacing_x = 6.0_f32;
                                            let prompt_galley = egui::WidgetText::from(
                                                RichText::new("Spooling to:")
                                                    .size(13.5)
                                                    .color(p.text_muted),
                                            )
                                            .into_galley(
                                                ui,
                                                Some(egui::TextWrapMode::Extend),
                                                f32::INFINITY,
                                                egui::TextStyle::Body,
                                            );
                                            let max_link_w = (ui.available_width()
                                                - prompt_galley.size().x
                                                - spool_spacing_x)
                                                .max(40.0);
                                            let link_galley = egui::WidgetText::from(
                                                RichText::new(&log_file_name)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(p.accent_blue),
                                            )
                                            .into_galley(
                                                ui,
                                                Some(egui::TextWrapMode::Truncate),
                                                max_link_w,
                                                egui::TextStyle::Body,
                                            );

                                            let row_height =
                                                prompt_galley.size().y.max(link_galley.size().y);
                                            let link_size = link_galley.size();
                                            let total_w = prompt_galley.size().x
                                                + spool_spacing_x
                                                + link_size.x;
                                            let (_row_id, row_rect) =
                                                ui.allocate_space(egui::vec2(total_w, row_height));

                                            let (prompt_pos, link_pos, _) =
                                                Self::compute_download_header_layout(
                                                    row_rect,
                                                    &prompt_galley,
                                                    &link_galley,
                                                    spool_spacing_x,
                                                    Vec2::ZERO,
                                                );
                                            let link_rect =
                                                egui::Rect::from_min_size(link_pos, link_size);
                                            let resp = ui.interact(
                                                link_rect,
                                                ui.make_persistent_id("activity_log_spool_link"),
                                                egui::Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                                            }
                                            if ui.is_rect_visible(row_rect) {
                                                ui.painter().galley(
                                                    prompt_pos,
                                                    prompt_galley,
                                                    p.text_muted,
                                                );
                                                let underline = if resp.hovered() {
                                                    Stroke::new(1.0_f32, p.accent_blue)
                                                } else {
                                                    Stroke::NONE
                                                };
                                                ui.painter().add(
                                                    egui::epaint::TextShape::new(
                                                        link_pos,
                                                        link_galley,
                                                        p.accent_blue,
                                                    )
                                                    .with_underline(underline),
                                                );
                                            }
                                            // Open log file directly on click (no hover tooltip)
                                            if resp.clicked() {
                                                let _ = open_file_in_default_app(&log_path);
                                            }
                                        },
                                    );
                                },
                            );
                        });

                        let show_client = matches!(
                            log_source_filter,
                            LogSourceFilter::All | LogSourceFilter::Client
                        );
                        let show_server = matches!(
                            log_source_filter,
                            LogSourceFilter::All | LogSourceFilter::Server
                        );
                        let has_entries = (show_client && !client_logs_clone.is_empty())
                            || (show_server && !server_logs_clone.is_empty());
                        let log_scroll_visibility = if has_entries {
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                        } else {
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                        };

                        ui.separator();
                        ui.spacing_mut().scroll = Self::visible_scroll_style();

                        ScrollArea::vertical()
                            .id_salt("dedicated_activity_log_scroll")
                            .stick_to_bottom(log_auto_scroll)
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(log_scroll_visibility)
                            .show(ui, |ui| {
                                if !has_entries {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(40.0);
                                        let msg = match log_source_filter {
                                            LogSourceFilter::All => "No activity logged yet.",
                                            LogSourceFilter::Client => {
                                                "No client activity logged yet."
                                            }
                                            LogSourceFilter::Server => {
                                                "No server activity logged yet."
                                            }
                                        };
                                        ui.label(RichText::new(msg).color(p.text_muted));
                                    });
                                } else {
                                    if show_client {
                                        for log in &client_logs_clone {
                                            let color = if log.contains("Skipped") {
                                                p.accent_amber
                                            } else if log.contains("Downloaded")
                                                || log.contains("Finished")
                                            {
                                                p.accent_green
                                            } else if log.contains("interrupted")
                                                || log.contains("dropped")
                                                || log.contains("lost")
                                                || log.contains("failed")
                                            {
                                                p.accent_red
                                            } else if p.is_dark {
                                                p.text_primary
                                            } else {
                                                Color32::from_rgb(51, 65, 85)
                                            };
                                            ui.label(
                                                RichText::new(format!("[Client] {}", log))
                                                    .font(FontId::monospace(12.5))
                                                    .color(color),
                                            );
                                        }
                                    }

                                    if show_server {
                                        for log in &server_logs_clone {
                                            let color = if log.is_error {
                                                p.accent_red
                                            } else {
                                                p.accent_blue
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "[Server] [{}] {}",
                                                    log.timestamp, log.message
                                                ))
                                                .font(FontId::monospace(12.5))
                                                .color(color),
                                            );
                                        }
                                    }
                                }
                            });
                    });
            },
        );

        self.log_auto_scroll = log_auto_scroll;
        self.log_source_filter = log_source_filter;

        if clear_logs {
            self.client_logs.clear();
            self.server_logs.clear();
        }

        if close_requested {
            self.show_log_window = false;
            self.log_window_pos = None;
        }
    }

    pub(super) fn render_close_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.show_close_confirm_dialog {
            return;
        }

        let p = self.palette(ctx);
        let screen_rect = ctx.content_rect();
        let active_server_dl = self.active_server_downloads();
        let is_hosting = self.is_hosting_active();
        let active_client_dl = self.has_active_client_downloads();

        // 1. Semi-transparent backdrop overlay to dim background and capture outside clicks
        let backdrop_area = egui::Area::new(egui::Id::unique("close_confirm_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(160));
                resp
            });

        let mut stay_open = true;
        let mut confirmed_exit = false;

        if backdrop_area.inner.clicked() {
            stay_open = false;
        }

        // 2. Centered modal dialog window
        let border_stroke = if active_server_dl > 0 {
            Stroke::new(2.0_f32, p.accent_red)
        } else {
            Stroke::new(1.0_f32, p.border)
        };

        let card_frame = egui::Frame {
            inner_margin: egui::Margin::symmetric(24, 20),
            outer_margin: egui::Margin::ZERO,
            corner_radius: CornerRadius::same(12),
            shadow: egui::epaint::Shadow::NONE,
            fill: p.card_bg,
            stroke: border_stroke,
        };

        egui::Window::new("close_confirm_modal")
            .id(egui::Id::unique("close_confirm_modal_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(440.0, 0.0))
            .frame(card_frame)
            .show(ctx, |ui| {
                ui.set_width(440.0);

                // Title row
                ui.horizontal(|ui| {
                    if active_server_dl > 0 {
                        ui.label(
                            RichText::new("Active Peer Download")
                                .size(17.0)
                                .strong()
                                .color(p.accent_red),
                        );
                    } else if active_client_dl && !is_hosting {
                        ui.label(
                            RichText::new("Active Downloads in Progress")
                                .size(17.0)
                                .strong()
                                .color(p.accent_amber),
                        );
                    } else if active_client_dl && is_hosting {
                        ui.label(
                            RichText::new("Stop Sharing & Downloads?")
                                .size(17.0)
                                .strong()
                                .color(p.accent_amber),
                        );
                    } else {
                        ui.label(
                            RichText::new("Stop Sharing & Exit?")
                                .size(17.0)
                                .strong()
                                .color(p.accent_amber),
                        );
                    }
                });

                ui.add_space(10.0);

                if active_server_dl > 0 {
                    // High-visibility RED warning banner
                    let alert_bg = if p.is_dark {
                        Color32::from_rgba_premultiplied(90, 15, 15, 200)
                    } else {
                        Color32::from_rgb(254, 242, 242)
                    };
                    let alert_frame = egui::Frame {
                        inner_margin: egui::Margin::symmetric(14, 12),
                        outer_margin: egui::Margin::ZERO,
                        corner_radius: CornerRadius::same(8),
                        shadow: egui::epaint::Shadow::NONE,
                        fill: alert_bg,
                        stroke: Stroke::new(1.5_f32, p.accent_red),
                    };

                    alert_frame.show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "ALERT: Someone is currently downloading from you!\n({} active transfer{} in progress)",
                                active_server_dl,
                                if active_server_dl == 1 { "" } else { "s" }
                            ))
                            .size(13.5)
                            .strong()
                            .color(p.accent_red),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("If you close LanShare now, their file download will be immediately aborted and left incomplete on their device.")
                                .size(12.5)
                                .color(p.text_primary),
                        );
                    });

                    if active_client_dl {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("• You also have downloads in progress from peers that will be stopped.")
                                .size(12.0)
                                .color(p.accent_amber),
                        );
                    }
                } else {
                    // Standard AMBER warning banner
                    let alert_bg = if p.is_dark {
                        Color32::from_rgba_premultiplied(75, 45, 10, 180)
                    } else {
                        Color32::from_rgb(254, 252, 232)
                    };
                    let alert_frame = egui::Frame {
                        inner_margin: egui::Margin::symmetric(14, 12),
                        outer_margin: egui::Margin::ZERO,
                        corner_radius: CornerRadius::same(8),
                        shadow: egui::epaint::Shadow::NONE,
                        fill: alert_bg,
                        stroke: Stroke::new(1.0_f32, p.accent_amber),
                    };

                    if active_client_dl && !is_hosting {
                        alert_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new("File downloads are currently in progress from peers.")
                                    .size(13.0)
                                    .strong()
                                    .color(p.accent_amber),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("If you close LanShare now, your active file transfers will be cancelled and incomplete.")
                                    .size(12.0)
                                    .color(p.text_primary),
                            );
                        });
                    } else if active_client_dl && is_hosting {
                        alert_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new("Folder sharing and downloads are currently active.")
                                    .size(13.0)
                                    .strong()
                                    .color(p.accent_amber),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Closing LanShare will shut down your shared folders (remote peers can no longer access them) and abort all in-progress downloads.")
                                    .size(12.0)
                                    .color(p.text_primary),
                            );
                        });
                    } else if is_hosting {
                        alert_frame.show(ui, |ui| {
                            ui.label(
                                RichText::new("Folder sharing is currently active on your local network.")
                                    .size(13.0)
                                    .strong()
                                    .color(p.accent_amber),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Closing LanShare will shut down the server and other computers on your LAN will no longer be able to browse or download your shared folders.")
                                    .size(12.0)
                                    .color(p.text_primary),
                            );
                        });
                    }
                }

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(12.0);

                // Action buttons
                ui.horizontal(|ui| {
                    let cancel_btn = egui::Button::new(
                        RichText::new("Cancel (Keep Running)")
                            .size(13.5)
                            .color(p.btn_secondary_text),
                    )
                    .fill(p.btn_secondary_bg)
                    .min_size(Vec2::new(175.0, 34.0));

                    if ui.add(cancel_btn).clicked() {
                        stay_open = false;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_text = if active_server_dl > 0 {
                            "Abort Transfer & Exit"
                        } else if active_client_dl && !is_hosting {
                            "Abort Downloads & Exit"
                        } else if active_client_dl && is_hosting {
                            "Stop All & Exit"
                        } else {
                            "Stop Sharing & Exit"
                        };
                        let exit_btn = egui::Button::new(
                            RichText::new(btn_text)
                                .size(13.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(p.accent_red)
                        .min_size(Vec2::new(185.0, 34.0));

                        if ui.add(exit_btn).clicked() {
                            confirmed_exit = true;
                        }
                    });
                });

                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    stay_open = false;
                }
            });

        if !stay_open {
            self.show_close_confirm_dialog = false;
        }

        if confirmed_exit {
            self.close_confirmed = true;
            self.show_close_confirm_dialog = false;
            if let Some(handle) = self.server_handle.take() {
                let _ = handle.stop_sender.send(());
            }
            if let Some(cancel_tx) = self.transfer_cancel_tx.take() {
                let _ = cancel_tx.send(true);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn render_stop_server_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.show_stop_server_confirm_dialog {
            return;
        }

        let p = self.palette(ctx);
        let screen_rect = ctx.content_rect();
        let active_server_dl = self.active_server_downloads();

        // 1. Semi-transparent backdrop overlay to dim background and capture outside clicks
        let backdrop_area = egui::Area::new(egui::Id::unique("stop_server_confirm_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(160));
                resp
            });

        let mut stay_open = true;
        let mut confirmed_stop = false;

        if backdrop_area.inner.clicked() {
            stay_open = false;
        }

        // 2. Centered modal dialog window
        let card_frame = egui::Frame {
            inner_margin: egui::Margin::symmetric(24, 20),
            outer_margin: egui::Margin::ZERO,
            corner_radius: CornerRadius::same(12),
            shadow: egui::epaint::Shadow::NONE,
            fill: p.card_bg,
            stroke: Stroke::new(2.0_f32, p.accent_red),
        };

        egui::Window::new("stop_server_confirm_modal")
            .id(egui::Id::unique("stop_server_confirm_modal_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(440.0, 0.0))
            .frame(card_frame)
            .show(ctx, |ui| {
                ui.set_width(440.0);

                // Title row
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Active Peer Download")
                            .size(17.0)
                            .strong()
                            .color(p.accent_red),
                    );
                });

                ui.add_space(10.0);

                // High-visibility RED warning banner
                let alert_bg = if p.is_dark {
                    Color32::from_rgba_premultiplied(90, 15, 15, 200)
                } else {
                    Color32::from_rgb(254, 242, 242)
                };
                let alert_frame = egui::Frame {
                    inner_margin: egui::Margin::symmetric(14, 12),
                    outer_margin: egui::Margin::ZERO,
                    corner_radius: CornerRadius::same(8),
                    shadow: egui::epaint::Shadow::NONE,
                    fill: alert_bg,
                    stroke: Stroke::new(1.5_f32, p.accent_red),
                };

                let pending_remove_path = self
                    .pending_remove_host_folder_idx
                    .and_then(|idx| self.host_folders.get(idx))
                    .cloned();
                let pending_remove_folder = pending_remove_path
                    .as_ref()
                    .map(|p| clean_display_path(p));
                let pending_is_file = pending_remove_path
                    .as_ref()
                    .is_some_and(|p| p.is_file());
                let (kind_lower, kind_title) = if pending_is_file {
                    ("file", "File")
                } else {
                    ("folder", "Folder")
                };
                let removes_non_last_folder =
                    pending_remove_folder.is_some() && self.host_folders.len() > 1;
                let folder_active_dl = self
                    .pending_remove_host_folder_idx
                    .and_then(|idx| {
                        let folder = self.host_folders.get(idx)?;
                        self.server_handle
                            .as_ref()
                            .map(|h| h.active_downloads_for_folder(folder))
                    })
                    .unwrap_or(active_server_dl);

                alert_frame.show(ui, |ui| {
                    let (alert_title, alert_detail) = if let Some(ref folder_name) = pending_remove_folder {
                        if removes_non_last_folder {
                            (
                                format!(
                                    "ALERT: Someone is currently downloading from:\n{}\n({} active transfer{} in progress from this {})",
                                    folder_name,
                                    folder_active_dl,
                                    if folder_active_dl == 1 { "" } else { "s" },
                                    kind_lower
                                ),
                                format!(
                                    "If you remove this {} from shares now, their file download will be immediately aborted and left incomplete on their device.",
                                    kind_lower
                                ),
                            )
                        } else {
                            (
                                format!(
                                    "ALERT: Someone is currently downloading from you!\n({} active transfer{} in progress)",
                                    active_server_dl,
                                    if active_server_dl == 1 { "" } else { "s" }
                                ),
                                format!(
                                    "Removing the last shared {} will stop sharing and immediately abort their file download.",
                                    kind_lower
                                ),
                            )
                        }
                    } else {
                        (
                            format!(
                                "ALERT: Someone is currently downloading from you!\n({} active transfer{} in progress)",
                                active_server_dl,
                                if active_server_dl == 1 { "" } else { "s" }
                            ),
                            "If you stop sharing now, their file download will be immediately aborted and left incomplete on their device.".to_string(),
                        )
                    };
                    ui.label(
                        RichText::new(alert_title)
                            .size(13.5)
                            .strong()
                            .color(p.accent_red),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(alert_detail)
                            .size(12.5)
                            .color(p.text_primary),
                    );
                });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(12.0);

                // Action buttons
                ui.horizontal(|ui| {
                    let cancel_label = if removes_non_last_folder {
                        format!("Cancel (Keep {})", kind_title)
                    } else {
                        "Cancel (Keep Sharing)".to_string()
                    };
                    let cancel_btn = egui::Button::new(
                        RichText::new(cancel_label)
                            .size(13.5)
                            .color(p.btn_secondary_text),
                    )
                    .fill(p.btn_secondary_bg)
                    .min_size(Vec2::new(175.0, 34.0));

                    if ui.add(cancel_btn).clicked() {
                        stay_open = false;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let confirm_label = if removes_non_last_folder {
                            "Abort Transfer & Remove"
                        } else {
                            "Abort Transfer & Stop"
                        };
                        let abort_btn = egui::Button::new(
                            RichText::new(confirm_label)
                                .size(13.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(p.accent_red)
                        .min_size(Vec2::new(185.0, 34.0));

                        if ui.add(abort_btn).clicked() {
                            confirmed_stop = true;
                        }
                    });
                });

                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    stay_open = false;
                }
            });

        if !stay_open {
            self.show_stop_server_confirm_dialog = false;
            self.pending_remove_host_folder_idx = None;
        }

        if confirmed_stop {
            self.show_stop_server_confirm_dialog = false;
            if let Some(idx) = self.pending_remove_host_folder_idx.take() {
                if idx < self.host_folders.len() {
                    let removed = self.host_folders.remove(idx);
                    self.host_share_sizes.invalidate(&removed);
                }
                self.host_error = None;
                if self.host_folders.is_empty() {
                    self.stop_hosting_server();
                } else if let Some(ref handle) = self.server_handle {
                    if let Err(e) = handle.update_shared_folders(self.host_folders.clone()) {
                        self.host_error = Some(e);
                    }
                }
            } else {
                self.stop_hosting_server();
            }
        }
    }
}
