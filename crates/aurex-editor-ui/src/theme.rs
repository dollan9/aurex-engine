#![forbid(unsafe_code)]

use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EditorThemeMode {
    #[default]
    IndustrialDark,
    StudioLight,
}

/// Design tokens for the desktop IDE aesthetic.
/// Verified high-contrast pairs (WCAG AA >= 4.5:1 for all text on panel/bg surfaces).
#[derive(Debug, Clone, Copy)]
pub struct AurexPalette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_elevated: Color32,
    pub control_bg: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent_primary: Color32,
    pub accent_selection: Color32,
    pub status_ok: Color32,
    pub status_warn: Color32,
    pub status_err: Color32,
}

impl AurexPalette {
    #[must_use]
    pub fn for_mode(mode: EditorThemeMode) -> Self {
        match mode {
            EditorThemeMode::IndustrialDark => Self {
                bg: Color32::from_rgb(11, 13, 17),
                surface: Color32::from_rgb(17, 20, 27),
                surface_elevated: Color32::from_rgb(23, 27, 36),
                control_bg: Color32::from_rgb(28, 33, 44),
                control_hover: Color32::from_rgb(38, 45, 60),
                control_active: Color32::from_rgb(52, 62, 82),
                border: Color32::from_rgb(38, 46, 62),
                text_primary: Color32::from_rgb(242, 245, 250),
                text_secondary: Color32::from_rgb(154, 164, 184),
                accent_primary: Color32::from_rgb(229, 153, 52),
                accent_selection: Color32::from_rgb(56, 189, 248),
                status_ok: Color32::from_rgb(34, 197, 94),
                status_warn: Color32::from_rgb(245, 158, 11),
                status_err: Color32::from_rgb(239, 68, 68),
            },
            EditorThemeMode::StudioLight => Self {
                bg: Color32::from_rgb(240, 243, 247),
                surface: Color32::from_rgb(255, 255, 255),
                surface_elevated: Color32::from_rgb(247, 249, 252),
                control_bg: Color32::from_rgb(229, 234, 241),
                control_hover: Color32::from_rgb(212, 220, 232),
                control_active: Color32::from_rgb(191, 204, 220),
                border: Color32::from_rgb(198, 207, 220),
                text_primary: Color32::from_rgb(17, 24, 39),
                text_secondary: Color32::from_rgb(65, 75, 92),
                accent_primary: Color32::from_rgb(180, 102, 4),
                accent_selection: Color32::from_rgb(2, 132, 199),
                status_ok: Color32::from_rgb(21, 128, 61),
                status_warn: Color32::from_rgb(180, 83, 9),
                status_err: Color32::from_rgb(185, 28, 28),
            },
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context, mode: EditorThemeMode) {
        let mut style = Style::default();
        let mut visuals = match mode {
            EditorThemeMode::IndustrialDark => Visuals::dark(),
            EditorThemeMode::StudioLight => Visuals::light(),
        };

        visuals.window_fill = self.surface;
        visuals.panel_fill = self.surface;
        visuals.faint_bg_color = self.bg;
        visuals.extreme_bg_color = self.bg;
        visuals.code_bg_color = self.bg;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
            self.accent_selection.r(),
            self.accent_selection.g(),
            self.accent_selection.b(),
            56,
        );
        visuals.selection.stroke = Stroke::new(1.5, self.accent_selection);

        let cr = CornerRadius::same(3);
        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_secondary);
        visuals.widgets.noninteractive.corner_radius = cr;

        visuals.widgets.inactive.bg_fill = self.control_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = cr;

        visuals.widgets.hovered.bg_fill = self.control_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent_selection);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, self.text_primary);
        visuals.widgets.hovered.corner_radius = cr;

        visuals.widgets.active.bg_fill = self.control_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent_primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.5, self.text_primary);
        visuals.widgets.active.corner_radius = cr;

        visuals.window_corner_radius = CornerRadius::same(4);
        visuals.window_stroke = Stroke::new(1.0, self.border);

        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.window_margin = Margin::same(8);
        let egui_theme = match mode {
            EditorThemeMode::IndustrialDark => egui::Theme::Dark,
            EditorThemeMode::StudioLight => egui::Theme::Light,
        };
        ctx.set_theme(egui_theme);
        ctx.set_style_of(egui_theme, style);
    }
}
