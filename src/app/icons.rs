use super::*;

impl LanShareApp {
    pub(super) fn draw_mini_folder_icon(ui: &mut egui::Ui, color: Color32) -> egui::Response {
        let size = egui::vec2(15.0, 12.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let stroke = Stroke::new(1.2_f32, color);
            let tab_w = 6.0;
            let tab_h = 3.0;

            // Folder back tab
            painter.rect(
                egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.min.x + tab_w, rect.min.y + tab_h + 1.0),
                ),
                CornerRadius {
                    nw: 2,
                    ne: 2,
                    sw: 0,
                    se: 0,
                },
                color.gamma_multiply(0.25),
                stroke,
                egui::StrokeKind::Inside,
            );

            // Folder front body
            painter.rect(
                egui::Rect::from_min_max(egui::pos2(rect.min.x, rect.min.y + tab_h), rect.max),
                CornerRadius {
                    nw: 0,
                    ne: 2,
                    sw: 2,
                    se: 2,
                },
                color.gamma_multiply(0.15),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        resp
    }

    pub(super) fn draw_mini_file_icon(ui: &mut egui::Ui, color: Color32) -> egui::Response {
        let size = egui::vec2(12.0, 14.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let stroke = Stroke::new(1.2_f32, color);
            let doc_rect = rect.shrink2(egui::vec2(1.0, 0.5));
            painter.rect(
                doc_rect,
                CornerRadius::same(2),
                color.gamma_multiply(0.12),
                stroke,
                egui::StrokeKind::Inside,
            );
            let y1 = doc_rect.min.y + 4.5;
            let y2 = doc_rect.min.y + 8.0;
            painter.line_segment(
                [
                    egui::pos2(doc_rect.min.x + 2.5, y1),
                    egui::pos2(doc_rect.max.x - 2.5, y1),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(doc_rect.min.x + 2.5, y2),
                    egui::pos2(doc_rect.max.x - 3.5, y2),
                ],
                stroke,
            );
        }
        resp
    }

    pub(super) fn draw_mini_lock_icon(ui: &mut egui::Ui, color: Color32) {
        let size = egui::vec2(12.0, 13.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let stroke = Stroke::new(1.2_f32, color);
            let cx = rect.center().x;
            // Lock body (bottom)
            let body_rect = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 1.0, rect.min.y + 5.0),
                egui::pos2(rect.max.x - 1.0, rect.max.y),
            );
            painter.rect(
                body_rect,
                CornerRadius::same(2),
                Color32::TRANSPARENT,
                stroke,
                egui::StrokeKind::Inside,
            );
            // Shackle (arch on top)
            let shackle_pts = vec![
                egui::pos2(cx - 3.0, rect.min.y + 5.0),
                egui::pos2(cx - 3.0, rect.min.y + 2.0),
                egui::pos2(cx - 1.5, rect.min.y + 0.8),
                egui::pos2(cx + 1.5, rect.min.y + 0.8),
                egui::pos2(cx + 3.0, rect.min.y + 2.0),
                egui::pos2(cx + 3.0, rect.min.y + 5.0),
            ];
            painter.add(egui::epaint::PathShape::line(shackle_pts, stroke));
            // Small keyhole dot
            painter.circle_filled(egui::pos2(cx, rect.min.y + 8.5), 1.0, color);
        }
    }

    pub(super) fn draw_mini_eye_icon_in_rect(
        ui: &egui::Ui,
        rect: egui::Rect,
        color: Color32,
        is_plain: bool,
    ) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.45_f32, color);
        let c = rect.center();
        // Upper eyelid arc
        let upper = vec![
            egui::pos2(c.x - 8.5, c.y),
            egui::pos2(c.x - 4.0, c.y - 4.5),
            egui::pos2(c.x, c.y - 5.2),
            egui::pos2(c.x + 4.0, c.y - 4.5),
            egui::pos2(c.x + 8.5, c.y),
        ];
        painter.add(egui::epaint::PathShape::line(upper, stroke));
        // Lower eyelid arc
        let lower = vec![
            egui::pos2(c.x - 8.5, c.y),
            egui::pos2(c.x - 4.0, c.y + 4.5),
            egui::pos2(c.x, c.y + 5.2),
            egui::pos2(c.x + 4.0, c.y + 4.5),
            egui::pos2(c.x + 8.5, c.y),
        ];
        painter.add(egui::epaint::PathShape::line(lower, stroke));
        // Center pupil
        painter.circle_filled(c, 2.3, color);

        // If password is hidden, draw a slash across the eye
        if !is_plain {
            let slash_stroke = Stroke::new(1.5_f32, color);
            painter.line_segment(
                [
                    egui::pos2(c.x - 7.5, c.y + 6.2),
                    egui::pos2(c.x + 7.5, c.y - 6.2),
                ],
                slash_stroke,
            );
        }
    }

    pub(super) fn draw_mini_copy_icon_in_rect(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.4_f32, color);
        let c = rect.center();
        // Back document
        let back_rect = egui::Rect::from_min_max(
            egui::pos2(c.x - 2.5, c.y - 7.0),
            egui::pos2(c.x + 7.0, c.y + 3.0),
        );
        painter.rect(
            back_rect,
            CornerRadius::same(2),
            Color32::TRANSPARENT,
            stroke,
            egui::StrokeKind::Inside,
        );
        // Front document
        let front_rect = egui::Rect::from_min_max(
            egui::pos2(c.x - 7.0, c.y - 3.0),
            egui::pos2(c.x + 2.5, c.y + 7.0),
        );
        let bg = ui.visuals().window_fill;
        painter.rect(
            front_rect,
            CornerRadius::same(2),
            bg,
            stroke,
            egui::StrokeKind::Inside,
        );
    }

    pub(super) fn draw_mini_pencil_icon_in_rect(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.4_f32, color);
        let c = rect.center();
        // Pencil shaft
        let tip = egui::pos2(c.x - 6.5, c.y + 6.5);
        let body1 = egui::pos2(c.x - 4.5, c.y + 2.5);
        let body2 = egui::pos2(c.x - 2.5, c.y + 4.5);
        let top1 = egui::pos2(c.x + 4.0, c.y - 6.0);
        let top2 = egui::pos2(c.x + 6.0, c.y - 4.0);

        let outline = vec![tip, body1, top1, top2, body2, tip];
        painter.add(egui::epaint::PathShape::line(outline, stroke));
        // Eraser band line
        painter.line_segment(
            [
                egui::pos2(c.x + 2.0, c.y - 3.5),
                egui::pos2(c.x + 3.5, c.y - 2.0),
            ],
            stroke,
        );
    }

    pub(super) fn draw_mini_open_window_icon_in_rect(
        ui: &egui::Ui,
        rect: egui::Rect,
        color: Color32,
    ) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.3_f32, color);
        let c = rect.center();

        // Window box with open top-right corner
        let box_pts = vec![
            egui::pos2(c.x - 1.0, c.y - 5.0),
            egui::pos2(c.x - 5.0, c.y - 5.0),
            egui::pos2(c.x - 5.0, c.y + 5.0),
            egui::pos2(c.x + 5.0, c.y + 5.0),
            egui::pos2(c.x + 5.0, c.y + 1.0),
        ];
        painter.add(egui::epaint::PathShape::line(box_pts, stroke));

        // Arrow diagonal stem
        painter.line_segment(
            [
                egui::pos2(c.x - 1.0, c.y + 1.0),
                egui::pos2(c.x + 5.0, c.y - 5.0),
            ],
            stroke,
        );

        // Arrowhead
        let arrow_head = vec![
            egui::pos2(c.x + 1.5, c.y - 5.0),
            egui::pos2(c.x + 5.0, c.y - 5.0),
            egui::pos2(c.x + 5.0, c.y - 1.5),
        ];
        painter.add(egui::epaint::PathShape::line(arrow_head, stroke));
    }

    pub(super) fn draw_mini_computer_icon_in_rect(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.4_f32, color);
        let c = rect.center();

        // Monitor screen
        let screen_rect = egui::Rect::from_min_max(
            egui::pos2(c.x - 8.5, c.y - 7.0),
            egui::pos2(c.x + 8.5, c.y + 3.5),
        );
        painter.rect(
            screen_rect,
            CornerRadius::same(2),
            color.gamma_multiply(0.15),
            stroke,
            egui::StrokeKind::Inside,
        );

        // Stand neck
        painter.line_segment(
            [egui::pos2(c.x, c.y + 3.5), egui::pos2(c.x, c.y + 6.5)],
            stroke,
        );

        // Stand foot
        painter.line_segment(
            [
                egui::pos2(c.x - 4.5, c.y + 6.5),
                egui::pos2(c.x + 4.5, c.y + 6.5),
            ],
            stroke,
        );
    }

    pub(super) fn draw_mini_up_arrow_icon_in_rect(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.6_f32, color);
        let c = rect.center();

        // Vertical arrow shaft
        painter.line_segment(
            [egui::pos2(c.x, c.y + 5.5), egui::pos2(c.x, c.y - 5.5)],
            stroke,
        );
        // Upward chevron head
        painter.add(egui::epaint::PathShape::line(
            vec![
                egui::pos2(c.x - 4.5, c.y - 1.0),
                egui::pos2(c.x, c.y - 5.5),
                egui::pos2(c.x + 4.5, c.y - 1.0),
            ],
            stroke,
        ));
    }

    pub(super) fn draw_mini_refresh_icon_in_rect(ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.5_f32, color);
        let c = rect.center();
        let r = 5.5_f32;
        let start = 0.25_f32;
        let end = 5.45_f32;
        let steps = 18usize;
        let arc_pts: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let t = start + (end - start) * (i as f32 / steps as f32);
                egui::pos2(c.x + r * t.cos(), c.y + r * t.sin())
            })
            .collect();
        painter.add(egui::epaint::PathShape::line(arc_pts, stroke));

        let tip = egui::pos2(c.x + r * end.cos(), c.y + r * end.sin());
        let tangent = egui::vec2(-end.sin(), end.cos());
        let radial = egui::vec2(end.cos(), end.sin());
        painter.add(egui::epaint::PathShape::line(
            vec![
                tip - tangent * 3.6 + radial * 2.2,
                tip,
                tip - tangent * 3.6 - radial * 2.2,
            ],
            stroke,
        ));
    }

    pub(super) fn draw_enabled_icon_button(
        ui: &mut egui::Ui,
        enabled: bool,
        tooltip: &str,
        draw_fn: impl FnOnce(&egui::Ui, egui::Rect, Color32),
    ) -> egui::Response {
        ui.add_enabled_ui(enabled, |ui| Self::draw_icon_button(ui, tooltip, draw_fn))
            .inner
    }

    pub(super) fn draw_icon_button(
        ui: &mut egui::Ui,
        tooltip: &str,
        draw_fn: impl FnOnce(&egui::Ui, egui::Rect, Color32),
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 26.0), egui::Sense::click());
        Self::paint_icon_button(ui, rect, resp, tooltip, draw_fn)
    }

    pub(super) fn paint_icon_button(
        ui: &mut egui::Ui,
        rect: egui::Rect,
        resp: egui::Response,
        tooltip: &str,
        draw_fn: impl FnOnce(&egui::Ui, egui::Rect, Color32),
    ) -> egui::Response {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&resp);
            if resp.hovered() || resp.is_pointer_button_down_on() {
                ui.painter().rect(
                    rect,
                    CornerRadius::same(4),
                    visuals.bg_fill,
                    visuals.bg_stroke,
                    egui::StrokeKind::Inside,
                );
            }
            let icon_color = if !ui.is_enabled() {
                ui.visuals().widgets.noninteractive.fg_stroke.color
            } else if resp.hovered() {
                ui.visuals().widgets.hovered.fg_stroke.color
            } else {
                ui.visuals().widgets.inactive.fg_stroke.color
            };
            draw_fn(ui, rect, icon_color);
        }
        resp.on_hover_text(tooltip)
    }

    pub(super) fn galley_baseline_y(galley: &egui::Galley) -> f32 {
        galley
            .rows
            .first()
            .and_then(|row| row.glyphs.first().map(|g| g.pos.y))
            .unwrap_or_else(|| galley.rect.center().y)
    }

    pub(super) fn galley_ink_center_y(galley: &egui::Galley) -> f32 {
        if galley.mesh_bounds.is_positive() && galley.mesh_bounds.height() > 0.0 {
            galley.mesh_bounds.center().y
        } else {
            galley.rect.center().y
        }
    }

    /// Computes positions for Line 1 of the client browser header so that the proportional
    /// prompt, the monospace destination path, and the trailing edit button share a visual
    /// center and matching text baseline regardless of font ascent/leading differences.
    pub(super) fn compute_download_header_layout(
        row_rect: egui::Rect,
        prompt_galley: &egui::Galley,
        path_galley: &egui::Galley,
        spacing_x: f32,
        btn_size: egui::Vec2,
    ) -> (egui::Pos2, egui::Pos2, egui::Rect) {
        let row_center_y = row_rect.center().y;
        let prompt_y = row_center_y - Self::galley_ink_center_y(prompt_galley);
        let shared_baseline_y = prompt_y + Self::galley_baseline_y(prompt_galley);
        let path_x = row_rect.left() + prompt_galley.size().x + spacing_x;
        let path_y = shared_baseline_y - Self::galley_baseline_y(path_galley);
        let pencil_x = path_x + path_galley.size().x + spacing_x;
        let pencil_rect = egui::Rect::from_center_size(
            egui::pos2(pencil_x + btn_size.x * 0.5, row_center_y),
            btn_size,
        );
        (
            egui::pos2(row_rect.left(), prompt_y),
            egui::pos2(path_x, path_y),
            pencil_rect,
        )
    }

    pub fn visible_scroll_style() -> egui::style::ScrollStyle {
        egui::style::ScrollStyle {
            floating: false,
            bar_width: 10.0,
            handle_min_length: 24.0,
            bar_inner_margin: 4.0,
            bar_outer_margin: 2.0,
            floating_width: 10.0,
            floating_allocated_width: 10.0,
            foreground_color: true,
            dormant_background_opacity: 1.0,
            active_background_opacity: 1.0,
            interact_background_opacity: 1.0,
            dormant_handle_opacity: 1.0,
            active_handle_opacity: 1.0,
            interact_handle_opacity: 1.0,
            ..Default::default()
        }
    }
}
