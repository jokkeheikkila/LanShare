use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Vec2};
use std::sync::Arc;

#[derive(PartialEq, Eq, Clone, Copy, Debug, Default)]
pub enum ThemePreference {
    #[default]
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppPalette {
    pub is_dark: bool,
    pub panel_bg: Color32,
    pub card_bg: Color32,
    pub card_secondary_bg: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_subtle: Color32,
    pub tab_active_bg: Color32,
    pub tab_active_text: Color32,
    pub tab_inactive_bg: Color32,
    pub tab_inactive_text: Color32,
    pub btn_primary_bg: Color32,
    pub btn_primary_text: Color32,
    pub btn_disabled_bg: Color32,
    pub btn_disabled_text: Color32,
    pub btn_secondary_bg: Color32,
    pub btn_secondary_text: Color32,
    pub accent_green: Color32,
    pub accent_blue: Color32,
    pub accent_amber: Color32,
    pub accent_red: Color32,
    pub browse_row_hover_bg: Color32,
}

impl AppPalette {
    pub fn new(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                panel_bg: Color32::from_rgb(15, 20, 28),
                card_bg: Color32::from_rgb(26, 34, 48),
                card_secondary_bg: Color32::from_rgb(21, 28, 40),
                border: Color32::from_rgb(51, 65, 85),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_muted: Color32::from_rgb(148, 163, 184),
                text_subtle: Color32::from_rgb(100, 116, 139),
                tab_active_bg: Color32::from_rgb(37, 99, 235),
                tab_active_text: Color32::WHITE,
                tab_inactive_bg: Color32::from_rgb(26, 34, 48),
                tab_inactive_text: Color32::from_rgb(203, 213, 225),
                btn_primary_bg: Color32::from_rgb(37, 99, 235),
                btn_primary_text: Color32::WHITE,
                btn_disabled_bg: Color32::from_rgb(38, 48, 64),
                btn_disabled_text: Color32::from_rgb(100, 116, 139),
                btn_secondary_bg: Color32::from_rgb(30, 41, 59),
                btn_secondary_text: Color32::from_rgb(226, 232, 240),
                accent_green: Color32::from_rgb(52, 211, 153),
                accent_blue: Color32::from_rgb(96, 165, 250),
                accent_amber: Color32::from_rgb(251, 191, 36),
                accent_red: Color32::from_rgb(248, 113, 113),
                browse_row_hover_bg: Color32::from_rgba_unmultiplied(37, 99, 235, 28),
            }
        } else {
            Self {
                is_dark: false,
                panel_bg: Color32::from_rgb(243, 244, 246),
                card_bg: Color32::WHITE,
                card_secondary_bg: Color32::from_rgb(247, 248, 250),
                border: Color32::from_rgb(226, 230, 235),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_muted: Color32::from_rgb(100, 116, 139),
                text_subtle: Color32::from_rgb(148, 163, 184),
                tab_active_bg: Color32::from_rgb(15, 23, 42),
                tab_active_text: Color32::WHITE,
                tab_inactive_bg: Color32::WHITE,
                tab_inactive_text: Color32::from_rgb(15, 23, 42),
                btn_primary_bg: Color32::from_rgb(15, 23, 42),
                btn_primary_text: Color32::WHITE,
                btn_disabled_bg: Color32::from_rgb(226, 230, 235),
                btn_disabled_text: Color32::from_rgb(148, 163, 184),
                btn_secondary_bg: Color32::from_rgb(243, 244, 246),
                btn_secondary_text: Color32::from_rgb(51, 65, 85),
                accent_green: Color32::from_rgb(16, 185, 129),
                accent_blue: Color32::from_rgb(37, 99, 235),
                accent_amber: Color32::from_rgb(217, 119, 6),
                accent_red: Color32::from_rgb(220, 38, 38),
                browse_row_hover_bg: Color32::from_rgb(203, 224, 253),
            }
        }
    }
}

pub(super) fn load_clean_system_font(ctx: &egui::Context) {
    let sans_candidates = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "/System/Library/Fonts/SFPro.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
    ];

    let mono_candidates = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
        "C:\\Windows\\Fonts\\cour.ttf",
        "/System/Library/Fonts/Monaco.ttf",
    ];

    let mut fonts = egui::FontDefinitions::default();
    let mut updated = false;

    for path in sans_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "system_sans".to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "system_sans".to_string());
            }
            updated = true;
            break;
        }
    }

    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "system_mono".to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.insert(0, "system_mono".to_string());
            }
            updated = true;
            break;
        }
    }

    let symbol_candidates = [
        "C:\\Windows\\Fonts\\seguisym.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
    ];

    for path in symbol_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "system_symbols".to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push("system_symbols".to_string());
            }
            updated = true;
            break;
        }
    }

    if updated {
        ctx.set_fonts(fonts);
    }
}

/// Returns the embedded application icon (256x256 RGBA) wrapped in an Arc for zero-copy reuse.
pub fn app_icon() -> Option<std::sync::Arc<egui::IconData>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<egui::IconData>>> =
        std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png"))
            .ok()
            .map(std::sync::Arc::new)
    })
    .clone()
}

pub(super) fn configure_readable_style(ctx: &egui::Context, is_dark: bool) {
    load_clean_system_font(ctx);

    let mut style = (*ctx.global_style()).clone();
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(18.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(10);

    let p = AppPalette::new(is_dark);

    let mut visuals = if is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = is_dark;
    visuals.override_text_color = Some(p.text_primary);

    // Background fills
    visuals.panel_fill = p.panel_bg;
    visuals.window_fill = p.card_bg;
    visuals.extreme_bg_color = if is_dark {
        Color32::from_rgb(18, 24, 34)
    } else {
        Color32::from_rgb(228, 232, 238)
    };
    visuals.faint_bg_color = p.card_secondary_bg;

    // Widget CornerRadius & Borders
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.bg_fill = p.card_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    let inactive_bg = if is_dark {
        p.card_bg
    } else {
        Color32::from_rgb(233, 238, 245)
    };
    visuals.widgets.inactive.bg_fill = inactive_bg;
    visuals.widgets.inactive.weak_bg_fill = inactive_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(
        1.0_f32,
        if is_dark {
            p.border
        } else {
            Color32::from_rgb(168, 180, 198)
        },
    );
    visuals.widgets.inactive.fg_stroke = Stroke::new(
        1.0_f32,
        if is_dark {
            p.text_muted
        } else {
            p.text_primary
        },
    );

    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    let hovered_bg = if is_dark {
        Color32::from_rgb(45, 55, 72)
    } else {
        Color32::from_rgb(220, 229, 242)
    };
    visuals.widgets.hovered.bg_fill = hovered_bg;
    visuals.widgets.hovered.weak_bg_fill = hovered_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(
        1.0_f32,
        if is_dark {
            p.accent_blue
        } else {
            Color32::from_rgb(96, 134, 196)
        },
    );
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    let active_bg = if is_dark {
        Color32::from_rgb(55, 65, 81)
    } else {
        Color32::from_rgb(206, 218, 236)
    };
    visuals.widgets.active.bg_fill = active_bg;
    visuals.widgets.active.weak_bg_fill = active_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.accent_blue);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.selection.bg_fill = if is_dark {
        Color32::from_rgb(30, 58, 138)
    } else {
        Color32::from_rgb(191, 219, 254)
    };
    visuals.selection.stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);

    style.visuals = visuals;
    ctx.set_global_style(style);
}
