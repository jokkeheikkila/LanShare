use super::*;

impl LanShareApp {
    pub(super) fn render_client_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.palette(&ctx);
        let border_color = p.border;
        let text_dark = p.text_primary;
        let text_muted = p.text_muted;

        // Left Panel: Vertical List of Computers on LAN + Direct IP Connect
        let client_panel_frame = egui::Frame {
            inner_margin: egui::Margin::symmetric(10, 12),
            outer_margin: egui::Margin::ZERO,
            corner_radius: CornerRadius::ZERO,
            shadow: egui::epaint::Shadow::NONE,
            fill: p.panel_bg,
            stroke: Stroke::new(1.0_f32, border_color),
        };

        egui::Panel::left("computers_on_lan_panel")
            .frame(client_panel_frame)
            .resizable(true)
            .default_size(290.0)
            .size_range(250.0..=380.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Computers on LAN")
                            .size(14.0)
                            .strong()
                            .color(text_dark),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_scan =
                            !self.is_scanning && self.ring_secret.trim().len() >= MIN_SECRET_LEN;
                        ui.add_enabled_ui(can_scan, |ui| {
                            if ui.button("Scan").clicked() {
                                self.trigger_ring_scan();
                            }
                        });
                    });
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Direct IP Connect: bottom section sized exactly to its content
                egui::Panel::bottom("direct_ip_bottom_section")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(2, 0)))
                    .show(ui, |ui| {
                        ui.add_space(2.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Direct IP Connect")
                                    .size(13.0)
                                    .strong()
                                    .color(text_dark),
                            );

                            let tip_btn = egui::Button::new(
                                RichText::new("?")
                                    .size(11.0)
                                    .strong()
                                    .color(text_muted),
                            )
                            .min_size(Vec2::new(16.0, 16.0))
                            .corner_radius(CornerRadius::same(8))
                            .fill(p.card_bg)
                            .stroke(Stroke::new(1.0_f32, border_color));

                            let tip_resp = ui.add(tip_btn);
                            if tip_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                            }
                            egui::Popup::from_toggle_button_response(&tip_resp)
                                .align(egui::RectAlign::TOP_START)
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                .width(440.0)
                                .show(|ui| {
                                    ui.label(
                                        RichText::new("When to use Direct IP Connect:")
                                            .strong()
                                            .color(text_dark),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "• UDP Broadcast Blocked: On some Wi-Fi routers, guest networks, or firewalls, UDP broadcast (port 22223) is blocked, preventing computers from appearing automatically in the scan list.\n\
                                             • Tailscale / VPN: Connecting computers over Tailscale, WireGuard, ZeroTier, or other mesh VPNs where broadcast packets are not bridged.\n\
                                             • Different Subnets: When computers are on separate subnets or VLANs.",
                                        )
                                        .size(12.0)
                                        .color(text_dark),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Which IP address to enter:")
                                            .strong()
                                            .color(text_dark),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "• Local LAN: Enter the host's private IP (e.g. 192.168.1.50 or 10.0.0.5).\n\
                                             • Tailscale / VPN: Enter the host's Tailscale IP (e.g. 100.x.y.z).\n\
                                             • Note: Both computers must use the same Share-Ring secret.",
                                        )
                                        .size(12.0)
                                        .color(text_muted),
                                    );
                                });
                        });
                        ui.horizontal(|ui| {
                            let field_height = 28.0;
                            let input_w = (ui.available_width() - 84.0).clamp(142.0, 260.0);
                            let resp = ui.add_sized(
                                [input_w, field_height],
                                egui::TextEdit::singleline(&mut self.direct_ip_input)
                                    .font(FontId::monospace(13.0))
                                    .margin(egui::Margin::symmetric(6, 5)),
                            );
                            if resp.changed() {
                                self.clear_errors();
                            }
                            let enter_pressed =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                            let connect_btn = egui::Button::new(RichText::new("Connect").size(13.0))
                                .min_size(Vec2::new(0.0, field_height));

                            if (ui.add(connect_btn).clicked() || enter_pressed)
                                && !self.direct_ip_input.trim().is_empty()
                            {
                                let (host, port) =
                                    parse_host_and_port(&self.direct_ip_input, DEFAULT_TCP_PORT);
                                self.client_ip = host;
                                self.client_port = port;
                                self.connected_via_direct_ip = true;
                                self.trigger_connect();
                            }
                        });
                        ui.add_space(10.0);
                    });

                // Vertical list of discovered computers fills remaining space above
                        ScrollArea::vertical()
                            .id_salt("lan_computers_vertical_list")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if self.discovered_peers.is_empty() {
                                    ui.add_space(24.0);
                                    ui.vertical_centered(|ui| {
                                        if self.is_scanning {
                                            ui.spinner();
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new("Scanning LAN for peers...")
                                                    .size(12.5)
                                                    .color(text_muted),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("No computers detected.\nClick 'Scan LAN' to discover.")
                                                    .size(12.5)
                                                    .color(text_muted),
                                            );
                                        }
                                    });
                                } else {
                                    let mut peers = self.discovered_peers.clone();
                                    sort_peers_alphabetically(&mut peers);
                                    for idx in 0..peers.len() {
                                        let peer = peers[idx].clone();
                                        let is_selected = self.client_connected
                                            && !self.client_connection_lost
                                            && self.client_ip == peer.ip
                                            && self.client_port == peer.port;
                                        let is_local = self.is_local_peer(&peer);
                                        let has_duplicate_ip = peers
                                            .iter()
                                            .filter(|other| other.ip == peer.ip)
                                            .count()
                                            > 1;

                                        let title = if is_local {
                                            format!("{} (This PC)", peer.host_name)
                                        } else {
                                            peer.host_name.clone()
                                        };
                                        let subtitle = if peer.ip.starts_with("mock://") {
                                            "Simulated Host".to_string()
                                        } else if has_duplicate_ip || peer.port != DEFAULT_TCP_PORT {
                                            format!("{}:{}", peer.ip, peer.port)
                                        } else {
                                            peer.ip.clone()
                                        };

                                        let mut clicked_peer = false;
                                        ui.push_id((&peer.ip, peer.port), |ui| {
                                            let row_w = ui.available_width().max(120.0);
                                            let (card_rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(row_w, 48.0),
                                                egui::Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                                            }

                                            let (fill, stroke) = if is_selected {
                                                (p.tab_active_bg, Stroke::NONE)
                                            } else if resp.hovered() || resp.is_pointer_button_down_on()
                                            {
                                                let visuals = ui.style().interact(&resp);
                                                (visuals.bg_fill, visuals.bg_stroke)
                                            } else {
                                                (p.card_bg, Stroke::new(1.0_f32, border_color))
                                            };

                                            let title_color = if is_selected {
                                                p.tab_active_text
                                            } else {
                                                text_dark
                                            };
                                            let subtitle_color = if is_selected {
                                                p.tab_active_text.gamma_multiply(0.85)
                                            } else {
                                                text_muted
                                            };
                                            let icon_color = if is_selected {
                                                p.tab_active_text
                                            } else {
                                                text_dark
                                            };

                                            if ui.is_rect_visible(card_rect) {
                                                ui.painter().rect(
                                                    card_rect,
                                                    CornerRadius::same(8),
                                                    fill,
                                                    stroke,
                                                    egui::StrokeKind::Inside,
                                                );

                                                let icon_rect = egui::Rect::from_center_size(
                                                    egui::pos2(
                                                        card_rect.left() + 20.0,
                                                        card_rect.center().y,
                                                    ),
                                                    egui::vec2(20.0, 18.0),
                                                );
                                                Self::draw_mini_computer_icon_in_rect(
                                                    ui, icon_rect, icon_color,
                                                );

                                                let text_left = icon_rect.right() + 10.0;
                                                let max_text_w =
                                                    (card_rect.right() - 10.0 - text_left).max(40.0);
                                                let title_galley = egui::WidgetText::from(
                                                    RichText::new(&title)
                                                        .size(13.5)
                                                        .strong()
                                                        .color(title_color),
                                                )
                                                .into_galley(
                                                    ui,
                                                    Some(egui::TextWrapMode::Truncate),
                                                    max_text_w,
                                                    egui::TextStyle::Body,
                                                );
                                                let subtitle_galley = egui::WidgetText::from(
                                                    RichText::new(&subtitle)
                                                        .size(12.0)
                                                        .color(subtitle_color),
                                                )
                                                .into_galley(
                                                    ui,
                                                    Some(egui::TextWrapMode::Truncate),
                                                    max_text_w,
                                                    egui::TextStyle::Body,
                                                );

                                                let title_h = title_galley.size().y;
                                                let total_h =
                                                    title_h + 2.0 + subtitle_galley.size().y;
                                                let top_y = card_rect.center().y - total_h * 0.5;
                                                ui.painter().galley(
                                                    egui::pos2(text_left, top_y),
                                                    title_galley,
                                                    title_color,
                                                );
                                                ui.painter().galley(
                                                    egui::pos2(text_left, top_y + title_h + 2.0),
                                                    subtitle_galley,
                                                    subtitle_color,
                                                );
                                            }

                                            if resp.clicked() {
                                                clicked_peer = true;
                                            }
                                        });
                                        if clicked_peer {
                                            self.select_and_connect_peer(&peer);
                                        }
                                        ui.add_space(4.0);
                                    }
                                }
                            });
            });

        // Main Area: File Browser, Queue, and Activity Log
        let central_frame = egui::Frame {
            inner_margin: egui::Margin::same(12),
            outer_margin: egui::Margin::ZERO,
            corner_radius: CornerRadius::ZERO,
            shadow: egui::epaint::Shadow::NONE,
            fill: p.panel_bg,
            stroke: Stroke::NONE,
        };
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                self.render_client_browser_panel(ui);
            });
    }

    pub(super) fn render_client_browser_panel(&mut self, ui: &mut egui::Ui) {
        let p = self.palette(ui.ctx());
        // Line 1: Download destination path as clickable link + Change button (at the top)
        {
            let spacing_x = 8.0_f32;
            let btn_size = egui::vec2(28.0, 26.0);
            let prompt_galley = egui::WidgetText::from(
                RichText::new("Save downloads to:")
                    .size(13.5)
                    .color(p.text_muted),
            )
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );

            let dest_str = clean_display_path(&self.client_dest_folder);
            let max_path_w =
                (ui.available_width() - prompt_galley.size().x - btn_size.x - spacing_x * 2.0)
                    .max(40.0);
            let path_galley = egui::WidgetText::from(
                RichText::new(&dest_str)
                    .size(13.5)
                    .strong()
                    .color(p.accent_blue),
            )
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                max_path_w,
                egui::TextStyle::Body,
            );

            let row_height = btn_size
                .y
                .max(prompt_galley.size().y)
                .max(path_galley.size().y);
            let total_w =
                prompt_galley.size().x + spacing_x + path_galley.size().x + spacing_x + btn_size.x;
            let (_row_id, row_rect) = ui.allocate_space(egui::vec2(total_w, row_height));

            let (prompt_pos, path_pos, pencil_rect) = Self::compute_download_header_layout(
                row_rect,
                &prompt_galley,
                &path_galley,
                spacing_x,
                btn_size,
            );

            let path_rect = egui::Rect::from_min_size(path_pos, path_galley.size());
            let path_resp = ui.interact(
                path_rect,
                ui.make_persistent_id("dest_folder_link"),
                egui::Sense::click(),
            );
            let path_hovered = path_resp.hovered();
            let path_clicked = path_resp.clicked();
            if path_hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
            }
            if path_galley.elided {
                path_resp.on_hover_text(&dest_str);
            }

            if ui.is_rect_visible(row_rect) {
                ui.painter().galley(prompt_pos, prompt_galley, p.text_muted);
                let underline = if path_hovered {
                    Stroke::new(1.0_f32, p.accent_blue)
                } else {
                    Stroke::NONE
                };
                ui.painter().add(
                    egui::epaint::TextShape::new(path_pos, path_galley, p.accent_blue)
                        .with_underline(underline),
                );
            }
            if path_clicked {
                self.clear_errors();
                if let Err(e) = open_folder_in_explorer(&self.client_dest_folder) {
                    self.client_error = Some(e);
                }
            }

            let pencil_interact = ui.interact(
                pencil_rect,
                ui.make_persistent_id("dest_folder_edit_btn"),
                egui::Sense::click(),
            );
            let pencil_resp = Self::paint_icon_button(
                ui,
                pencil_rect,
                pencil_interact,
                "Select a different destination folder for downloads",
                |ui, rect, color| {
                    Self::draw_mini_pencil_icon_in_rect(ui, rect, color);
                },
            );
            if pencil_resp.clicked() {
                self.clear_errors();
                if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                    self.client_dest_folder = picked;
                }
            }
        }

        ui.add_space(4.0);

        // Line 2: Directory Navigation & Remote Path (underneath)
        let has_browser_view = self.client_connected || !self.client_file_list.is_empty();
        ui.horizontal(|ui| {
            if has_browser_view {
                if Self::draw_enabled_icon_button(
                    ui,
                    !self.client_connection_lost
                        && !self.client_loading
                        && !self.client_current_path.is_empty(),
                    "Parent folder (Up)",
                    Self::draw_mini_up_arrow_icon_in_rect,
                )
                .clicked()
                {
                    self.navigate_up();
                }
                if Self::draw_enabled_icon_button(
                    ui,
                    !self.client_connection_lost && !self.client_loading,
                    "Refresh folder listing",
                    Self::draw_mini_refresh_icon_in_rect,
                )
                .clicked()
                {
                    self.refresh_client_listing();
                }
                let current_display = if self.client_current_path.is_empty() {
                    "/".to_string()
                } else {
                    format!("/{}", self.client_current_path)
                };
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let path_color = if self.client_connection_lost {
                            p.text_muted
                        } else {
                            p.text_primary
                        };
                        ui.label(
                            RichText::new(current_display)
                                .monospace()
                                .strong()
                                .color(path_color),
                        );
                        if self.client_connection_lost {
                            ui.label(
                                RichText::new("⚠ Host unavailable (connection lost)")
                                    .color(p.accent_red)
                                    .strong(),
                            );
                        }
                    });
                });
            } else if crate::core::should_show_loading_spinner(
                self.client_loading,
                self.client_loading_started_at,
            ) {
                ui.spinner();
                ui.label("Connecting to host...");
            }
        });

        // Dynamic Directory Browser Area & Always-Visible Adjustable Downloads Panel
        let total_avail = ui.available_height();
        let min_queue_h = 76.0_f32;
        let max_queue = (total_avail - 180.0).max(min_queue_h);
        let queue_h = self.download_section_height.clamp(min_queue_h, max_queue);
        let browser_height = (total_avail - queue_h - 48.0).max(80.0);

        ui.add_space(4.0);
        let browse_outer_w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(browse_outer_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_max_width(browse_outer_w);
                ui.group(|ui| {
                    ui.spacing_mut().scroll = Self::visible_scroll_style();
                    let scroll_max_w = ui.available_width();
                    let is_loading_empty = self.client_loading && self.client_file_list.is_empty();
                    let show_spinner = crate::core::should_show_loading_spinner(
                        self.client_loading,
                        self.client_loading_started_at,
                    ) && self.client_file_list.is_empty();
                    let browse_scroll_visibility = if has_browser_view && !is_loading_empty {
                        egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                    } else {
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                    };
                    ScrollArea::vertical()
                        .id_salt("client_file_list_scroll")
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(browse_scroll_visibility)
                        .max_width(scroll_max_w)
                        .min_scrolled_height(browser_height)
                        .max_height(browser_height)
                        .show(ui, |ui| {
                            if is_loading_empty {
                                if show_spinner {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space((browser_height * 0.35).max(32.0));
                                        ui.add(egui::Spinner::new().size(28.0));
                                    });
                                }
                                return;
                            }
                            if !has_browser_view {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    ui.label(
                                RichText::new(
                                    "Select a computer from the list on the left to browse shares",
                                )
                                .size(13.5)
                                .color(p.text_muted),
                            );
                                });
                                return;
                            }

                            let max_name_w = (scroll_max_w
                                - BROWSE_COL_SIZE_W
                                - BROWSE_COL_DATE_W
                                - BROWSE_COL_ACTION_W
                                - 48.0
                                - 22.0)
                                .max(80.0);
                            let name_col_w = self.browse_col_name_w.clamp(80.0, max_name_w);
                            let min_table_w = name_col_w
                                + BROWSE_COL_SIZE_W
                                + BROWSE_COL_DATE_W
                                + BROWSE_COL_ACTION_W
                                + (3.0 * 16.0);
                            let row_w = (min_table_w - 6.0).max(name_col_w);
                            let mut next_hovered_browse_idx = None;

                            ui.scope(|ui| {
                                ui.style_mut().interaction.selectable_labels = false;
                                egui::Grid::new("file_grid")
                                    .striped(false)
                                    .min_col_width(50.0)
                                    .spacing([16.0, 8.0])
                                    .show(ui, |ui| {
                                        // Column 0: Name with drag resize handle (clamped to current panel width; never auto-stretches with window)
                                        ui.horizontal(|ui| {
                                            ui.set_width(name_col_w);
                                            ui.set_max_width(name_col_w);
                                            ui.add_space(8.0);
                                            ui.label(RichText::new("Name").strong());
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let (res_id, res_rect) =
                                                        ui.allocate_space(egui::vec2(10.0, 18.0));
                                                    let res_resp = ui.interact(
                                                        res_rect,
                                                        res_id,
                                                        egui::Sense::drag(),
                                                    );
                                                    if res_resp.hovered() || res_resp.dragged() {
                                                        ui.ctx().set_cursor_icon(
                                                            egui::CursorIcon::ResizeColumn,
                                                        );
                                                        ui.painter().vline(
                                                            res_rect.center().x,
                                                            res_rect.y_range(),
                                                            Stroke::new(2.0_f32, p.accent_blue),
                                                        );
                                                    } else {
                                                        ui.painter().vline(
                                                            res_rect.center().x,
                                                            res_rect.y_range(),
                                                            Stroke::new(1.0_f32, p.border),
                                                        );
                                                    }
                                                    if res_resp.dragged() {
                                                        let base_w = self
                                                            .browse_col_name_w
                                                            .clamp(80.0, max_name_w);
                                                        self.browse_col_name_w = (base_w
                                                            + res_resp.drag_delta().x)
                                                            .clamp(80.0, max_name_w);
                                                    }
                                                },
                                            );
                                        });

                                        // Column 1: Size (fixed width, centered)
                                        ui.horizontal(|ui| {
                                            ui.set_width(BROWSE_COL_SIZE_W);
                                            ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new("Size").strong());
                                            });
                                        });

                                        // Column 2: Modified (fixed width, centered)
                                        ui.horizontal(|ui| {
                                            ui.set_width(BROWSE_COL_DATE_W);
                                            ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new("Modified").strong());
                                            });
                                        });

                                        // Column 3: Action (fixed width, centered)
                                        ui.horizontal(|ui| {
                                            ui.set_width(BROWSE_COL_ACTION_W);
                                            ui.centered_and_justified(|ui| {
                                                ui.label(RichText::new("Action").strong());
                                            });
                                        });
                                        ui.end_row();

                                        let files = self.client_file_list.clone();
                                        if files.is_empty() {
                                            ui.horizontal(|ui| {
                                                ui.add_space(8.0);
                                                if let Some(ref err) = self.client_error {
                                                    ui.label(
                                                        RichText::new(err)
                                                            .italics()
                                                            .color(p.accent_amber),
                                                    );
                                                } else {
                                                    ui.label(
                                                        RichText::new("(Folder is empty)")
                                                            .italics()
                                                            .color(p.text_muted),
                                                    );
                                                }
                                            });
                                            ui.label("");
                                            ui.label("");
                                            ui.label("");
                                            ui.end_row();
                                        } else {
                                            for (idx, entry) in files.into_iter().enumerate() {
                                                let is_highlighted =
                                                    self.hovered_browse_download_idx == Some(idx);
                                                let row_start = ui.cursor().min;
                                                let row_h_est = (ui
                                                    .text_style_height(&egui::TextStyle::Button)
                                                    + ui.spacing().button_padding.y * 2.0)
                                                    .max(22.0);
                                                let row_rect = egui::Rect::from_min_size(
                                                    row_start,
                                                    egui::vec2(row_w, row_h_est),
                                                );

                                                // Viewport virtualization for massive folders (tens of thousands of files)
                                                if !ui.is_rect_visible(row_rect) && !is_highlighted
                                                {
                                                    ui.allocate_space(egui::vec2(
                                                        name_col_w, row_h_est,
                                                    ));
                                                    ui.allocate_space(egui::vec2(
                                                        BROWSE_COL_SIZE_W,
                                                        row_h_est,
                                                    ));
                                                    ui.allocate_space(egui::vec2(
                                                        BROWSE_COL_DATE_W,
                                                        row_h_est,
                                                    ));
                                                    ui.allocate_space(egui::vec2(
                                                        BROWSE_COL_ACTION_W,
                                                        row_h_est,
                                                    ));
                                                    ui.end_row();
                                                    continue;
                                                }

                                                let highlight_shape_idx = is_highlighted
                                                    .then(|| ui.painter().add(egui::Shape::Noop));

                                                if entry.is_dir {
                                                    let mut clicked = false;
                                                    let dir_color = if self.client_connection_lost {
                                                        p.text_muted
                                                    } else {
                                                        p.accent_blue
                                                    };
                                                    ui.horizontal(|ui| {
                                                        ui.set_min_height(row_h_est);
                                                        ui.set_width(name_col_w);
                                                        ui.set_max_width(name_col_w);
                                                        ui.add_space(8.0);
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        let icon_resp = Self::draw_mini_folder_icon(
                                                            ui, dir_color,
                                                        );
                                                        let label = egui::Label::new(
                                                            RichText::new(&entry.name)
                                                                .strong()
                                                                .color(dir_color),
                                                        )
                                                        .sense(egui::Sense::click())
                                                        .truncate();
                                                        let (galley_pos, galley, text_resp) =
                                                            label.layout_in_ui(ui);

                                                        let is_hovered = icon_resp.hovered()
                                                            || text_resp.hovered()
                                                            || is_highlighted;
                                                        if is_hovered {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::Default,
                                                            );
                                                        }

                                                        if ui.is_rect_visible(text_resp.rect) {
                                                            let underline = if is_hovered
                                                                && !self.client_connection_lost
                                                            {
                                                                Stroke::new(1.0_f32, dir_color)
                                                            } else {
                                                                Stroke::NONE
                                                            };
                                                            ui.painter().add(
                                                                egui::epaint::TextShape::new(
                                                                    galley_pos, galley, dir_color,
                                                                )
                                                                .with_underline(underline),
                                                            );
                                                        }

                                                        if icon_resp.clicked()
                                                            || text_resp.clicked()
                                                        {
                                                            clicked = true;
                                                        }
                                                        text_resp.on_hover_text(&entry.name);
                                                    });
                                                    if clicked {
                                                        self.navigate_into(&entry.name);
                                                    }
                                                } else {
                                                    ui.horizontal(|ui| {
                                                        ui.set_min_height(row_h_est);
                                                        ui.set_width(name_col_w);
                                                        ui.set_max_width(name_col_w);
                                                        ui.add_space(8.0);
                                                        let label_text = RichText::new(&entry.name)
                                                            .strong()
                                                            .color(if is_highlighted {
                                                                p.accent_blue
                                                            } else {
                                                                p.text_primary
                                                            });
                                                        let file_resp = ui.add(
                                                            egui::Label::new(label_text)
                                                                .selectable(false)
                                                                .truncate(),
                                                        );
                                                        if file_resp.hovered() {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::Default,
                                                            );
                                                        }
                                                        file_resp.on_hover_text(&entry.name);
                                                    });
                                                }

                                                let size_str = if entry.is_dir {
                                                    "-".to_string()
                                                } else {
                                                    format_file_size(entry.size)
                                                };
                                                ui.horizontal(|ui| {
                                                    ui.set_min_height(row_h_est);
                                                    ui.set_width(BROWSE_COL_SIZE_W);
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.add_space(6.0);
                                                            let size_resp = ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(size_str)
                                                                        .monospace(),
                                                                )
                                                                .selectable(false),
                                                            );
                                                            if size_resp.hovered() {
                                                                ui.ctx().set_cursor_icon(
                                                                    egui::CursorIcon::Default,
                                                                );
                                                            }
                                                        },
                                                    );
                                                });

                                                let date_str = if entry.modified_timestamp > 0 {
                                                    if let Some(dt) = Local
                                                        .timestamp_opt(
                                                            entry.modified_timestamp as i64,
                                                            0,
                                                        )
                                                        .single()
                                                    {
                                                        dt.format("%Y-%m-%d %H:%M").to_string()
                                                    } else {
                                                        "-".to_string()
                                                    }
                                                } else {
                                                    "-".to_string()
                                                };
                                                ui.horizontal(|ui| {
                                                    ui.set_min_height(row_h_est);
                                                    ui.set_width(BROWSE_COL_DATE_W);
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.add_space(6.0);
                                                            let date_resp = ui.add(
                                                                egui::Label::new(date_str)
                                                                    .selectable(false),
                                                            );
                                                            if date_resp.hovered() {
                                                                ui.ctx().set_cursor_icon(
                                                                    egui::CursorIcon::Default,
                                                                );
                                                            }
                                                        },
                                                    );
                                                });

                                                let row_subpath =
                                                    if self.client_current_path.is_empty() {
                                                        entry.name.clone()
                                                    } else {
                                                        format!(
                                                            "{}/{}",
                                                            self.client_current_path, entry.name
                                                        )
                                                    };
                                                let existing_status = self
                                                    .download_queue
                                                    .iter()
                                                    .find(|i| {
                                                        i.conn_ctx.ip == self.client_ip
                                                            && i.remote_subpath == row_subpath
                                                            && matches!(
                                                                i.status,
                                                                QueueItemStatus::Pending
                                                                    | QueueItemStatus::Downloading
                                                            )
                                                    })
                                                    .map(|i| i.status.clone());

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.set_min_width(BROWSE_COL_ACTION_W);
                                                        ui.add_space(6.0);
                                                        let (
                                                            btn_label,
                                                            btn_enabled,
                                                            is_download_action,
                                                        ) = match existing_status {
                                                            Some(QueueItemStatus::Downloading) => {
                                                                ("Active", false, false)
                                                            }
                                                            Some(QueueItemStatus::Pending) => {
                                                                ("Queued", false, false)
                                                            }
                                                            _ => {
                                                                let label = if self
                                                                    .active_queue_id
                                                                    .is_some()
                                                                {
                                                                    "Queue"
                                                                } else {
                                                                    "Download"
                                                                };
                                                                (
                                                                    label,
                                                                    !self.client_connection_lost,
                                                                    true,
                                                                )
                                                            }
                                                        };
                                                        let btn_resp = ui
                                                            .add_enabled_ui(btn_enabled, |ui| {
                                                                let mut btn = if btn_enabled {
                                                                    egui::Button::new(
                                                                        RichText::new(btn_label)
                                                                            .color(p.text_primary),
                                                                    )
                                                                } else {
                                                                    egui::Button::new(
                                                                        RichText::new(btn_label)
                                                                            .color(if p.is_dark {
                                                                                p.btn_disabled_text
                                                                            } else {
                                                                                Color32::from_rgb(
                                                                                    71, 85, 105,
                                                                                )
                                                                            }),
                                                                    )
                                                                };
                                                                if !p.is_dark {
                                                                    if btn_enabled {
                                                                        btn = btn
                                                                            .fill(
                                                                                Color32::from_rgb(
                                                                                    224, 234, 248,
                                                                                ),
                                                                            )
                                                                            .stroke(Stroke::new(
                                                                                1.0_f32,
                                                                                Color32::from_rgb(
                                                                                    120, 148, 190,
                                                                                ),
                                                                            ));
                                                                    } else {
                                                                        btn = btn
                                                                            .fill(
                                                                                Color32::from_rgb(
                                                                                    236, 239, 244,
                                                                                ),
                                                                            )
                                                                            .stroke(Stroke::new(
                                                                                1.0_f32,
                                                                                Color32::from_rgb(
                                                                                    186, 196, 210,
                                                                                ),
                                                                            ));
                                                                    }
                                                                }
                                                                ui.add_sized(
                                                                    egui::vec2(78.0, 22.0),
                                                                    btn,
                                                                )
                                                            })
                                                            .inner;
                                                        if let Some(shape_idx) = highlight_shape_idx
                                                        {
                                                            let highlight_rect =
                                                                egui::Rect::from_x_y_ranges(
                                                                    row_start.x
                                                                        ..=(row_start.x + row_w),
                                                                    btn_resp.rect.min.y
                                                                        ..=btn_resp.rect.max.y,
                                                                );
                                                            ui.painter().set(
                                                                shape_idx,
                                                                egui::Shape::rect_filled(
                                                                    highlight_rect,
                                                                    CornerRadius::same(4),
                                                                    p.browse_row_hover_bg,
                                                                ),
                                                            );
                                                        }
                                                        if btn_resp.hovered()
                                                            && (!is_download_action || btn_enabled)
                                                        {
                                                            next_hovered_browse_idx = Some(idx);
                                                        }
                                                        if is_download_action
                                                            && btn_resp.clicked()
                                                            && btn_enabled
                                                        {
                                                            self.enqueue_download(entry);
                                                        }
                                                    },
                                                );
                                                ui.end_row();
                                            }
                                            if let Some(ref err) = self.client_error {
                                                if err.starts_with("Too many ") {
                                                    ui.horizontal(|ui| {
                                                        ui.add_space(8.0);
                                                        ui.label(
                                                            RichText::new(err)
                                                                .italics()
                                                                .color(p.accent_amber),
                                                        );
                                                    });
                                                    ui.label("");
                                                    ui.label("");
                                                    ui.label("");
                                                    ui.end_row();
                                                }
                                            }
                                        }
                                    });
                            });

                            if self.hovered_browse_download_idx != next_hovered_browse_idx {
                                self.hovered_browse_download_idx = next_hovered_browse_idx;
                                ui.ctx().request_repaint();
                            }
                        });
                });
            },
        );

        // Multi-Item Download Queue & Live Progress Panel (Always-Visible Resizable Splitter)
        ui.add_space(2.0);
        let max_queue_drag = (total_avail - 140.0).max(min_queue_h);
        Self::draw_vertical_splitter(
            ui,
            &p,
            &mut self.download_section_height,
            min_queue_h,
            max_queue_drag,
        );
        ui.add_space(2.0);
        self.render_download_queue_panel(ui, queue_h);
    }

    /// Renders a horizontal drag-splitter that adjusts `height_state` vertically within bounds.
    pub(super) fn draw_vertical_splitter(
        ui: &mut egui::Ui,
        p: &AppPalette,
        height_state: &mut f32,
        min_height: f32,
        max_height: f32,
    ) {
        let (splitter_rect, splitter_resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 10.0),
            egui::Sense::click_and_drag(),
        );

        if splitter_resp.hovered() || splitter_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }

        if splitter_resp.dragged() {
            let delta_y = splitter_resp.drag_delta().y;
            *height_state = (*height_state - delta_y).clamp(min_height, max_height);
        }

        let line_color = if splitter_resp.dragged() || splitter_resp.hovered() {
            p.accent_blue
        } else {
            p.border
        };
        ui.painter().hline(
            splitter_rect.x_range(),
            splitter_rect.center().y,
            Stroke::new(1.0_f32, line_color),
        );

        let grip_rect = egui::Rect::from_center_size(splitter_rect.center(), egui::vec2(40.0, 4.0));
        ui.painter().rect_filled(
            grip_rect,
            2.0,
            if splitter_resp.hovered() || splitter_resp.dragged() {
                p.accent_blue
            } else {
                p.text_subtle
            },
        );
    }

    /// Allocates a fixed-width single-line slot so changing monospace metrics never shift neighbors.
    pub(super) fn render_fixed_metric_col_with_layout(
        ui: &mut egui::Ui,
        width: f32,
        layout: egui::Layout,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        let (_id, rect) = ui.allocate_space(egui::vec2(width, 18.0));
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect).layout(layout),
            add_contents,
        );
    }

    pub(super) fn render_fixed_metric_col(
        ui: &mut egui::Ui,
        width: f32,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::render_fixed_metric_col_with_layout(
            ui,
            width,
            egui::Layout::left_to_right(egui::Align::Center),
            add_contents,
        );
    }

    pub(super) fn render_right_aligned_metric_col(
        ui: &mut egui::Ui,
        width: f32,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::render_fixed_metric_col_with_layout(
            ui,
            width,
            egui::Layout::right_to_left(egui::Align::Center),
            add_contents,
        );
    }

    pub(super) fn render_download_queue_panel(&mut self, ui: &mut egui::Ui, panel_height: f32) {
        let p = self.palette(ui.ctx());
        let pending_count = self
            .download_queue
            .iter()
            .filter(|i| i.status == QueueItemStatus::Pending)
            .count();
        let active_count = self
            .download_queue
            .iter()
            .filter(|i| i.status == QueueItemStatus::Downloading)
            .count();
        let done_count = self
            .download_queue
            .iter()
            .filter(|i| matches!(i.status, QueueItemStatus::Completed))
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

        let mut cancel_current = false;
        let mut cancel_all = false;
        let mut clear_finished = false;
        let mut remove_id: Option<u64> = None;

        let target_h = (ui.available_height() - 4.0).min(panel_height).max(70.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), target_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.group(|ui| {
                    ui.set_min_height(target_h - 8.0);
                    ui.horizontal(|ui| {
                        let mut header_text = format!(
                            "Downloads — Active: {} | Queued: {} | Done: {}",
                            active_count, pending_count, done_count
                        );
                        if let Some(tot_s) = total_eta {
                            let is_active_in_progress = self
                                .active_progress
                                .as_ref()
                                .map(|p| !p.is_finished)
                                .unwrap_or(false);
                            if total_remaining_bytes > 0 || is_active_in_progress {
                                header_text.push_str(&format!(
                                    " | Total ETA: {}",
                                    format_remaining_time(tot_s)
                                ));
                            }
                        }
                        ui.label(RichText::new(header_text).strong());

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !self.download_queue.is_empty() && ui.button("Clear Done").clicked()
                            {
                                clear_finished = true;
                            }
                            if (active_count > 0 || pending_count > 0)
                                && ui.button("Cancel All").clicked()
                            {
                                cancel_all = true;
                            }
                        });
                    });

                    if let Some(ref prog) = self.active_progress {
                        let pct = if prog.bytes_total > 0 {
                            (prog.bytes_done as f32 / prog.bytes_total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };

                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.active_queue_id.is_some() {
                                        let cancel_btn = egui::Button::new(
                                            RichText::new("Cancel").strong().color(Color32::WHITE),
                                        )
                                        .fill(p.accent_red);
                                        if ui.add(cancel_btn).clicked() {
                                            cancel_current = true;
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let active_item_ref =
                                                self.active_queue_id.and_then(|aid| {
                                                    self.download_queue.iter().find(|i| i.id == aid)
                                                });
                                            let active_is_dir = active_item_ref
                                                .map(|i| i.entry.is_dir)
                                                .unwrap_or(false);
                                            let active_target_label = match active_item_ref {
                                                Some(item) => format!(
                                                    "{} ({})",
                                                    prog.selected_target, item.peer_name
                                                ),
                                                None => prog.selected_target.clone(),
                                            };
                                            if active_is_dir {
                                                Self::draw_mini_folder_icon(ui, p.accent_green);
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(active_target_label)
                                                        .strong()
                                                        .color(p.accent_green),
                                                )
                                                .truncate(),
                                            );
                                            let is_waiting =
                                                crate::core::is_transfer_waiting_status(
                                                    &prog.file_name,
                                                );
                                            let is_verifying =
                                                crate::core::is_transfer_verifying_status(
                                                    &prog.file_name,
                                                );
                                            if is_verifying {
                                                ui.separator();
                                                ui.spinner();
                                                let verify_text = if prog.total_files > 1 {
                                                    format!(
                                                        "[{}/{}] {}",
                                                        prog.current_file,
                                                        prog.total_files,
                                                        prog.file_name
                                                    )
                                                } else {
                                                    prog.file_name.clone()
                                                };
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(verify_text)
                                                            .strong()
                                                            .color(p.accent_amber),
                                                    )
                                                    .truncate(),
                                                );
                                            } else if prog.total_files > 1 && !is_waiting {
                                                ui.separator();
                                                let status_text = format!(
                                                    "[{}/{}] {}",
                                                    prog.current_file,
                                                    prog.total_files,
                                                    prog.file_name
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(status_text).strong(),
                                                    )
                                                    .truncate(),
                                                );
                                            }
                                        },
                                    );
                                },
                            );
                        });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let avail_w = ui.available_width();
                            let right_pad = 8.0_f32;
                            let speed_col_w = 94.0_f32;
                            let eta_col_w = 78.0_f32;
                            let size_col_w = 148.0_f32;
                            let metrics_total_w =
                                right_pad + speed_col_w + eta_col_w + size_col_w + 6.0 * 3.0;
                            let bar_w = (avail_w - metrics_total_w).max(90.0);

                            ui.add(
                                egui::ProgressBar::new(pct)
                                    .show_percentage()
                                    .desired_width(bar_w),
                            );

                            Self::render_right_aligned_metric_col(ui, speed_col_w, |ui| {
                                if prog.speed_mbps > 0.0 {
                                    ui.label(
                                        RichText::new(format!("{:>6.1} MB/s", prog.speed_mbps))
                                            .monospace(),
                                    );
                                }
                            });

                            Self::render_right_aligned_metric_col(ui, eta_col_w, |ui| {
                                let is_active_in_progress = !prog.is_finished;
                                if let Some(act_s) = active_eta {
                                    if active_remaining > 0 || is_active_in_progress {
                                        ui.label(
                                            RichText::new(format!(
                                                "ETA: {:<4}",
                                                format_remaining_time(act_s)
                                            ))
                                            .monospace()
                                            .strong()
                                            .color(p.accent_blue),
                                        );
                                    }
                                }
                            });

                            Self::render_right_aligned_metric_col(ui, size_col_w, |ui| {
                                if prog.bytes_total > 0 {
                                    let done_str = format_file_size(prog.bytes_done);
                                    let total_str = format_file_size(prog.bytes_total);
                                    ui.label(
                                        RichText::new(format!("{} / {}", done_str, total_str))
                                            .monospace()
                                            .color(p.text_muted),
                                    );
                                }
                            });
                        });
                    }

                    let hide_active_row = self.active_progress.is_some();
                    let include_queue_item = |status: &QueueItemStatus| {
                        !matches!(status, QueueItemStatus::Cancelled)
                            && !(hide_active_row && matches!(status, QueueItemStatus::Downloading))
                    };
                    if self
                        .download_queue
                        .iter()
                        .any(|i| include_queue_item(&i.status))
                    {
                        ui.separator();
                        ui.spacing_mut().scroll = Self::visible_scroll_style();
                        let queue_scroll_h = (ui.available_height() - 8.0).max(35.0);
                        ScrollArea::vertical()
                            .id_salt("download_queue_scroll")
                            .max_height(queue_scroll_h)
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .show(ui, |ui| {
                                let mut display_items: Vec<_> = self
                                    .download_queue
                                    .iter()
                                    .filter(|i| include_queue_item(&i.status))
                                    .collect();
                                display_items
                                    .sort_by_key(|item| queue_status_sort_rank(&item.status));

                                for item in display_items {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let row_avail_w = ui.available_width();
                                        let right_pad = 8.0_f32;
                                        let eta_col_w = 76.0_f32;
                                        let size_col_w = 80.0_f32;
                                        let right_cols_w =
                                            right_pad + eta_col_w + size_col_w + 6.0 * 2.0;
                                        let left_w = (row_avail_w - right_cols_w).max(80.0);

                                        let (badge, color) = match &item.status {
                                            QueueItemStatus::Downloading => {
                                                ("Active", p.accent_blue)
                                            }
                                            QueueItemStatus::Pending => ("Queued", p.accent_amber),
                                            QueueItemStatus::Completed => ("Done", p.accent_green),
                                            QueueItemStatus::Cancelled => {
                                                ("Cancelled", p.text_muted)
                                            }
                                            QueueItemStatus::Failed(_) => ("Failed", p.accent_red),
                                        };

                                        let mut size_text = String::new();
                                        let mut detail_text = String::new();
                                        let mut detail_color = p.text_muted;
                                        let mut detail_tooltip: Option<String> = None;

                                        match &item.status {
                                            QueueItemStatus::Downloading => {}
                                            QueueItemStatus::Pending => {
                                                let item_bytes =
                                                    item.total_bytes.unwrap_or(item.entry.size);
                                                if item_bytes > 0 {
                                                    size_text = format!(
                                                        "{:>9}",
                                                        format_file_size(item_bytes)
                                                    );
                                                    if let Some(item_s) = estimate_queued_item_eta(
                                                        item_bytes,
                                                        &eta_summary,
                                                    ) {
                                                        detail_text = format!(
                                                            "ETA: {:<4}",
                                                            format_remaining_time(item_s)
                                                        );
                                                        detail_color = p.accent_blue;
                                                    }
                                                }
                                            }
                                            QueueItemStatus::Completed => {
                                                let final_bytes =
                                                    item.total_bytes.unwrap_or(item.entry.size);
                                                size_text =
                                                    format!("{:>9}", format_file_size(final_bytes));
                                                detail_text = item
                                                    .completed_at
                                                    .map(format_completed_timestamp)
                                                    .unwrap_or_default();
                                            }
                                            QueueItemStatus::Failed(ref err) => {
                                                detail_text = format!("Error: {}", err);
                                                detail_color = p.accent_red;
                                                detail_tooltip = Some(err.clone());
                                            }
                                            QueueItemStatus::Cancelled => {}
                                        }

                                        let cross_col_w = 26.0_f32;
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(left_w, 20.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_min_size(egui::vec2(left_w, 20.0));
                                                ui.set_max_size(egui::vec2(left_w, 20.0));
                                                ui.spacing_mut().item_spacing.x = 6.0;

                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(cross_col_w, 18.0),
                                                    egui::Layout::left_to_right(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.set_min_size(egui::vec2(
                                                            cross_col_w,
                                                            18.0,
                                                        ));
                                                        ui.set_max_size(egui::vec2(
                                                            cross_col_w,
                                                            18.0,
                                                        ));
                                                        if matches!(
                                                            item.status,
                                                            QueueItemStatus::Pending
                                                                | QueueItemStatus::Failed(_)
                                                        ) {
                                                            let tip = if item.status
                                                                == QueueItemStatus::Pending
                                                            {
                                                                "Remove from queue"
                                                            } else {
                                                                "Remove from list"
                                                            };
                                                            ui.spacing_mut().button_padding =
                                                                egui::vec2(4.0, 1.0);
                                                            if ui
                                                                .add_sized(
                                                                    [cross_col_w, 18.0],
                                                                    egui::Button::new("✖"),
                                                                )
                                                                .on_hover_text(tip)
                                                                .clicked()
                                                            {
                                                                remove_id = Some(item.id);
                                                            }
                                                        }
                                                    },
                                                );

                                                Self::render_fixed_metric_col(ui, 52.0, |ui| {
                                                    ui.label(
                                                        RichText::new(badge).strong().color(color),
                                                    );
                                                });

                                                ui.add(
                                                    egui::Label::new(format!(
                                                        "{} ({})",
                                                        item.entry.name, item.peer_name
                                                    ))
                                                    .truncate(),
                                                );
                                            },
                                        );

                                        Self::render_right_aligned_metric_col(
                                            ui,
                                            eta_col_w,
                                            |ui| {
                                                if !detail_text.is_empty() {
                                                    let resp = ui.add(
                                                        egui::Label::new(
                                                            RichText::new(detail_text)
                                                                .monospace()
                                                                .color(detail_color),
                                                        )
                                                        .truncate(),
                                                    );
                                                    if let Some(ref tip) = detail_tooltip {
                                                        resp.on_hover_text(tip);
                                                    }
                                                }
                                            },
                                        );

                                        Self::render_right_aligned_metric_col(
                                            ui,
                                            size_col_w,
                                            |ui| {
                                                if !size_text.is_empty() {
                                                    ui.label(
                                                        RichText::new(size_text)
                                                            .monospace()
                                                            .color(p.text_muted),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    } else if self.active_progress.is_none() {
                        ui.separator();
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("No active or queued downloads.")
                                .small()
                                .color(p.text_muted),
                        );
                    }
                });
            },
        );

        if let Some(id) = remove_id {
            self.download_queue.retain(|i| i.id != id);
            self.total_eta_stabilizer.reset();
        }
        if cancel_all {
            self.cancel_all_downloads();
        }
        if clear_finished {
            self.download_queue.retain(|i| {
                matches!(
                    i.status,
                    QueueItemStatus::Pending | QueueItemStatus::Downloading
                )
            });
        }
        if cancel_current {
            self.cancel_active_transfer();
        }
    }
}
