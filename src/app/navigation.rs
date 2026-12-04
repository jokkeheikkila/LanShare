use super::*;

impl LanShareApp {
    pub(super) fn render_initial_secret_dialog(&mut self, ui: &mut egui::Ui) {
        let p = self.palette(ui.ctx());
        let avail_size = ui.available_size();

        ui.vertical_centered(|ui| {
            let top_pad = (avail_size.y - 180.0).max(40.0) / 2.0;
            ui.add_space(top_pad);

            let card_frame = egui::Frame {
                inner_margin: egui::Margin::symmetric(28, 24),
                outer_margin: egui::Margin::same(0),
                corner_radius: CornerRadius::same(10),
                shadow: egui::epaint::Shadow::NONE,
                fill: p.card_bg,
                stroke: Stroke::new(1.0_f32, p.border),
            };

            card_frame.show(ui, |ui| {
                ui.set_width(430.0);

                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("LanShare")
                            .size(24.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(12.0)
                            .color(p.text_muted),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Enter Share-Ring Secret")
                            .size(13.5)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(
                            "Join an existing ring by entering a secret others shared with you,",
                        )
                        .size(12.5)
                        .color(p.text_muted),
                    );
                    ui.label(
                        RichText::new("or create a new ring by typing or generating one.")
                            .size(12.5)
                            .color(p.text_muted),
                    );
                });

                ui.add_space(16.0);

                let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let input_width = (ui.available_width() - 120.0).max(160.0);
                    let text_edit = egui::TextEdit::singleline(&mut self.ring_secret)
                        .desired_width(input_width)
                        .font(FontId::monospace(14.0))
                        .hint_text(format!("Secret ({}+ chars)...", MIN_SECRET_LEN));
                    let _ = ui.add(text_edit);

                    let has_secret = !self.ring_secret.is_empty();
                    ui.add_enabled_ui(has_secret, |ui| {
                        let copy_resp = Self::draw_icon_button(
                            ui,
                            "Copy secret to clipboard",
                            |ui, rect, color| {
                                Self::draw_mini_copy_icon_in_rect(ui, rect, color);
                            },
                        );
                        copy_resp.surrender_focus();
                        if copy_resp.clicked() {
                            let sec_clone = self.ring_secret.clone();
                            self.copy_to_clipboard(ui.ctx(), &sec_clone, "LAN Secret");
                        }
                    });

                    ui.add_space(6.0);
                    let random_btn = egui::Button::new(RichText::new("Random").size(13.5))
                        .min_size(Vec2::new(80.0, 28.0));
                    let random_resp = ui.add(random_btn).on_hover_text("Generate random secret");
                    random_resp.surrender_focus();
                    if random_resp.clicked() {
                        self.ring_secret = generate_random_password();
                    }
                });

                let is_valid = self.ring_secret.trim().len() >= MIN_SECRET_LEN;
                ui.add_space(14.0);

                let btn_fill = if is_valid {
                    p.btn_primary_bg
                } else {
                    p.btn_disabled_bg
                };
                let btn_text_color = if is_valid {
                    p.btn_primary_text
                } else {
                    p.btn_disabled_text
                };
                let enter_btn = egui::Button::new(
                    RichText::new("Join Ring")
                        .size(15.0)
                        .strong()
                        .color(btn_text_color),
                )
                .fill(btn_fill)
                .stroke(Stroke::NONE)
                .min_size(Vec2::new(ui.available_width(), 38.0));

                let clicked = ui.add_enabled(is_valid, enter_btn).clicked();
                if (clicked || (enter_pressed && is_valid)) && is_valid {
                    self.disconnect_client_session();
                    self.secret_confirmed = true;
                    self.show_secret_plain = false;
                    self.trigger_ring_scan();
                }
            });
        });
    }

    pub(super) fn render_main_left_rail(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let is_hosting = self.server_handle.is_some();
        let p = self.palette(&ctx);
        let border_color = p.border;
        let text_dark = p.text_primary;
        let text_muted = p.text_muted;

        let rail_frame = egui::Frame {
            inner_margin: egui::Margin {
                left: 10,
                right: 10,
                top: 14,
                bottom: 4,
            },
            outer_margin: egui::Margin::ZERO,
            corner_radius: CornerRadius::ZERO,
            shadow: egui::epaint::Shadow::NONE,
            fill: p.card_secondary_bg,
            stroke: Stroke::new(1.0_f32, border_color),
        };

        egui::Panel::left("main_navigation_rail")
            .frame(rail_frame)
            .resizable(false)
            .exact_size(236.0)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.add_space(4.0);

                // App Brand
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("LanShare")
                            .size(20.0)
                            .strong()
                            .color(text_dark),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(11.5)
                            .color(text_muted),
                    );
                });

                // Status chip
                let (status_text, status_color) = if is_hosting {
                    ("● HOSTING ACTIVE", p.accent_green)
                } else {
                    ("● RING CONNECTED", p.accent_blue)
                };
                ui.label(
                    RichText::new(status_text)
                        .size(11.0)
                        .monospace()
                        .strong()
                        .color(status_color),
                );

                if self.test_mode {
                    ui.label(
                        RichText::new("[ TEST MODE ]")
                            .size(10.5)
                            .monospace()
                            .strong()
                            .color(p.accent_amber),
                    );
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(10.0);

                // Navigation Selection 1: Browse LAN
                let is_client = self.current_tab == AppTab::Client;
                let dl_queue_count = self
                    .download_queue
                    .iter()
                    .filter(|i| {
                        matches!(
                            i.status,
                            QueueItemStatus::Downloading | QueueItemStatus::Pending
                        )
                    })
                    .count();
                let dl_count = if dl_queue_count > 0 {
                    dl_queue_count
                } else if self.has_active_client_downloads() {
                    1
                } else {
                    0
                };
                let client_badge = if dl_count > 0 {
                    Some((
                        format!("● ↓ {}", dl_count),
                        p.accent_blue,
                        format!(
                            "{} active/queued download{}",
                            dl_count,
                            if dl_count == 1 { "" } else { "s" }
                        ),
                    ))
                } else {
                    None
                };
                if Self::render_nav_tab_button(
                    ui,
                    &p,
                    "Browse LAN",
                    is_client,
                    client_badge
                        .as_ref()
                        .map(|(t, c, tip)| (t.as_str(), *c, tip.as_str())),
                ) {
                    self.switch_tab(AppTab::Client);
                }

                ui.add_space(8.0);

                // Navigation Selection 2: Share Folders
                let is_host = self.current_tab == AppTab::Host;
                let ul_count = self.active_server_downloads();
                let host_badge = if ul_count > 0 {
                    Some((
                        format!("● ↑ {}", ul_count),
                        p.accent_green,
                        format!(
                            "Sharing active • {} active upload{}",
                            ul_count,
                            if ul_count == 1 { "" } else { "s" }
                        ),
                    ))
                } else if is_hosting {
                    Some((
                        "●".to_string(),
                        p.accent_green,
                        "Sharing active on LAN".to_string(),
                    ))
                } else {
                    None
                };
                if Self::render_nav_tab_button(
                    ui,
                    &p,
                    "Share Files",
                    is_host,
                    host_badge
                        .as_ref()
                        .map(|(t, c, tip)| (t.as_str(), *c, tip.as_str())),
                ) {
                    self.switch_tab(AppTab::Host);
                }

                ui.add_space(8.0);

                // Navigation Selection 3: Activity Logs (below Share Folders)
                let total_logs = self.client_logs.len() + self.server_logs.len();
                let log_label = if total_logs > 0 {
                    format!("Logs ({})", total_logs)
                } else {
                    "Logs".to_string()
                };

                let btn_size = Vec2::new(ui.available_width(), 42.0);
                let (rect, resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());

                if resp.clicked() {
                    self.clear_errors();
                    self.show_log_window = true;
                    self.focus_log_window = true;
                    let id = egui::ViewportId::from_hash_of("activity_logs_viewport");
                    ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
                }

                let bg_color = if resp.is_pointer_button_down_on() {
                    p.card_secondary_bg
                } else if resp.hovered() {
                    p.card_bg
                } else {
                    p.btn_secondary_bg
                };
                let content_color = if resp.hovered() {
                    p.text_primary
                } else {
                    p.btn_secondary_text
                };

                ui.painter().rect(
                    rect,
                    CornerRadius::same(8),
                    bg_color,
                    Stroke::new(1.0_f32, border_color),
                    egui::StrokeKind::Inside,
                );

                // Left-aligned text matching Browse LAN and Share Folders buttons, with open-window icon next to text
                let text_galley = egui::WidgetText::from(
                    RichText::new(&log_label)
                        .size(14.5)
                        .strong()
                        .color(content_color),
                )
                .into_galley(ui, None, ui.available_width(), TextStyle::Button);

                let text_w = text_galley.size().x;
                let text_h = text_galley.size().y;
                let icon_size = 12.0;
                let gap = 8.0;
                let start_x = rect.min.x + ui.spacing().button_padding.x;

                let text_pos = egui::pos2(start_x, rect.center().y - (text_h / 2.0));
                ui.painter().galley(text_pos, text_galley, Color32::PLACEHOLDER);

                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(start_x + text_w + gap, rect.center().y - (icon_size / 2.0)),
                    egui::vec2(icon_size, icon_size),
                );
                Self::draw_mini_open_window_icon_in_rect(ui, icon_rect, content_color);

                // Bottom Telemetry & Secret Control Box
                let bottom_frame = egui::Frame {
                    inner_margin: egui::Margin::symmetric(10, 10),
                    outer_margin: egui::Margin::same(0),
                    corner_radius: CornerRadius::same(8),
                    shadow: egui::epaint::Shadow::NONE,
                    fill: p.card_bg,
                    stroke: Stroke::new(1.0_f32, border_color),
                };

                // Bottom section sized exactly to its content: Ring Secret card
                egui::Panel::bottom("left_rail_bottom_section")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::NONE.inner_margin(egui::Margin {
                            left: 2,
                            right: 2,
                            top: 6,
                            bottom: 2,
                        }),
                    )
                    .show(ui, |ui| {
                        // Ring Secret Frame
                        bottom_frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    Self::draw_mini_lock_icon(ui, text_muted);
                                    ui.label(
                                        RichText::new("RING SECRET")
                                            .size(11.0)
                                            .strong()
                                            .monospace()
                                            .color(text_muted),
                                    );
                                });

                                ui.add_space(3.0);

                                let secret_display = format_secret_display(&self.ring_secret, self.show_secret_plain, 20);
                                let secret_label = egui::Label::new(
                                    RichText::new(&secret_display)
                                        .monospace()
                                        .size(13.0)
                                        .strong()
                                        .color(text_dark),
                                )
                                .wrap();
                                let secret_resp = ui.add(secret_label);
                                if !self.show_secret_plain {
                                    secret_resp.on_hover_text(
                                        "Hidden secret (click eye icon below to reveal)",
                                    );
                                }

                                ui.add_space(4.0);

                                ui.horizontal(|ui| {
                                    let gap = 6.0;
                                    ui.spacing_mut().item_spacing.x = gap;

                                    let is_plain = self.show_secret_plain;
                                    let eye_tooltip = if is_plain { "Hide secret" } else { "Show secret" };
                                    let eye_resp = Self::draw_icon_button(ui, eye_tooltip, |ui, rect, color| {
                                        Self::draw_mini_eye_icon_in_rect(ui, rect, color, is_plain);
                                    });
                                    if eye_resp.clicked() {
                                        self.clear_errors();
                                        self.show_secret_plain = !self.show_secret_plain;
                                    }

                                    let sec_clone = self.ring_secret.clone();
                                    let copy_resp = Self::draw_icon_button(ui, "Copy secret to clipboard", |ui, rect, color| {
                                        Self::draw_mini_copy_icon_in_rect(ui, rect, color);
                                    });
                                    if copy_resp.clicked() {
                                        self.clear_errors();
                                        self.copy_to_clipboard(&ctx, &sec_clone, "LAN Secret");
                                    }

                                    let is_downloading = self.has_active_client_downloads();
                                    let can_change_secret = !is_hosting && !is_downloading;

                                    ui.add_enabled_ui(can_change_secret, |ui| {
                                        let pencil_resp = Self::draw_icon_button(ui, "Change secret", |ui, rect, color| {
                                            Self::draw_mini_pencil_icon_in_rect(ui, rect, color);
                                        });
                                        if is_hosting && is_downloading {
                                            pencil_resp.on_hover_text("Stop sharing and wait for downloads to finish before changing secret");
                                        } else if is_hosting {
                                            pencil_resp.on_hover_text("Stop sharing before changing secret");
                                        } else if is_downloading {
                                            pencil_resp.on_hover_text("Wait for downloads to finish before changing secret");
                                        } else if pencil_resp.clicked() {
                                            self.clear_errors();
                                            self.disconnect_client_session();
                                            self.secret_confirmed = false;
                                        }
                                    });
                                });
                            }
                        });
                    });
            });
    }

    pub(super) fn render_nav_tab_button(
        ui: &mut egui::Ui,
        p: &AppPalette,
        label: &str,
        is_selected: bool,
        badge: Option<(&str, Color32, &str)>,
    ) -> bool {
        let fill = if is_selected {
            p.tab_active_bg
        } else {
            p.tab_inactive_bg
        };
        let stroke = if is_selected {
            Stroke::NONE
        } else {
            Stroke::new(1.0_f32, p.border)
        };
        let text_color = if is_selected {
            p.tab_active_text
        } else {
            p.tab_inactive_text
        };

        let btn_size = Vec2::new(ui.available_width(), 42.0);
        let (rect, mut resp) = ui.allocate_exact_size(btn_size, egui::Sense::click());
        if let Some((_, _, tip)) = badge {
            resp = resp.on_hover_text(tip);
        }

        let visual_fill = if !is_selected && resp.is_pointer_button_down_on() {
            p.card_secondary_bg
        } else if !is_selected && resp.hovered() {
            p.card_bg
        } else {
            fill
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            visual_fill,
            stroke,
            egui::StrokeKind::Inside,
        );

        let pad_x = ui.spacing().button_padding.x;
        let label_galley =
            egui::WidgetText::from(RichText::new(label).size(14.5).strong().color(text_color))
                .into_galley(
                    ui,
                    None,
                    (rect.width() - pad_x * 2.0).max(40.0),
                    TextStyle::Button,
                );

        let label_pos = egui::pos2(
            rect.min.x + pad_x,
            rect.center().y - label_galley.size().y * 0.5,
        );
        ui.painter().galley(label_pos, label_galley, text_color);

        if let Some((badge_text, badge_color, _)) = badge {
            let fg = if is_selected {
                p.tab_active_text
            } else {
                badge_color
            };
            let badge_galley =
                egui::WidgetText::from(RichText::new(badge_text).size(12.5).strong().color(fg))
                    .into_galley(ui, None, (rect.width() * 0.45).max(24.0), TextStyle::Button);
            let badge_pos = egui::pos2(
                rect.max.x - pad_x - badge_galley.size().x,
                rect.center().y - badge_galley.size().y * 0.5,
            );
            ui.painter().galley(badge_pos, badge_galley, fg);
        }

        resp.clicked()
    }

    pub(super) fn render_about_link(
        ui: &mut egui::Ui,
        p: &AppPalette,
        label: &str,
        url: &str,
    ) -> egui::Response {
        let link = egui::Label::new(RichText::new(label).size(12.5).color(p.accent_blue))
            .sense(egui::Sense::click());
        let (galley_pos, galley, resp) = link.layout_in_ui(ui);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        if ui.is_rect_visible(resp.rect) {
            let underline = if resp.hovered() {
                Stroke::new(1.0_f32, p.accent_blue)
            } else {
                Stroke::NONE
            };
            ui.painter().add(
                egui::epaint::TextShape::new(galley_pos, galley, p.accent_blue)
                    .with_underline(underline),
            );
        }
        if resp.clicked() {
            let _ = open_url(url);
        }
        resp
    }

    /// Computes a centered initial outer position for secondary viewport windows so Windows
    /// does not place them at OS cascade defaults instead of the center of the screen/active monitor.
    pub(super) fn centered_viewport_position(
        ctx: &egui::Context,
        inner_size: Vec2,
    ) -> Option<egui::Pos2> {
        ctx.input(|i| {
            let mon = i.viewport().monitor_size;
            let outer = i.viewport().outer_rect;
            match (outer, mon) {
                (Some(outer_rect), Some(mon_size)) => {
                    let c = outer_rect.center();
                    if c.x >= 0.0 && c.x <= mon_size.x && c.y >= 0.0 && c.y <= mon_size.y {
                        Some(egui::pos2(
                            ((mon_size.x - inner_size.x) * 0.5).max(0.0),
                            ((mon_size.y - inner_size.y) * 0.5).max(0.0),
                        ))
                    } else {
                        Some(outer_rect.center() - inner_size * 0.5)
                    }
                }
                (None, Some(mon_size)) => Some(egui::pos2(
                    ((mon_size.x - inner_size.x) * 0.5).max(0.0),
                    ((mon_size.y - inner_size.y) * 0.5).max(0.0),
                )),
                (Some(outer_rect), None) => Some(outer_rect.center() - inner_size * 0.5),
                (None, None) => None,
            }
        })
    }
}
