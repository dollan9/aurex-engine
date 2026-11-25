#![forbid(unsafe_code)]

use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Style, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EditorThemeMode {
    #[default]
    IndustrialDark,
    StudioLight,
}

/// Design tokens for Dorex Engine's modern industrial desktop studio aesthetic.
/// Layered tonal depth (bg -> panel -> card -> elevated -> control) with WCAG AA+ contrast.
#[derive(Debug, Clone, Copy)]
pub struct AurexPalette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_card: Color32,
    pub surface_elevated: Color32,
    pub control_bg: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub highlight_hairline: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent_primary: Color32,
    pub accent_primary_soft: Color32,
    pub accent_selection: Color32,
    pub accent_selection_soft: Color32,
    pub status_ok: Color32,
    pub status_warn: Color32,
    pub status_err: Color32,
    pub axis_x: Color32,
    pub axis_y: Color32,
    pub axis_z: Color32,
    pub hud_glass: Color32,
}

impl AurexPalette {
    #[must_use]
    pub fn for_mode(mode: EditorThemeMode) -> Self {
        match mode {
            EditorThemeMode::IndustrialDark => Self {
                bg: Color32::from_rgb(9, 11, 16),
                surface: Color32::from_rgb(14, 17, 24),
                surface_card: Color32::from_rgb(20, 24, 34),
                surface_elevated: Color32::from_rgb(25, 30, 42),
                control_bg: Color32::from_rgb(29, 35, 49),
                control_hover: Color32::from_rgb(40, 48, 67),
                control_active: Color32::from_rgb(52, 63, 88),
                border: Color32::from_rgb(44, 53, 73),
                border_subtle: Color32::from_rgb(31, 37, 52),
                highlight_hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                text_primary: Color32::from_rgb(241, 245, 252),
                text_secondary: Color32::from_rgb(159, 171, 194),
                text_muted: Color32::from_rgb(108, 120, 144),
                accent_primary: Color32::from_rgb(245, 158, 11),
                accent_primary_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 36),
                accent_selection: Color32::from_rgb(56, 189, 248),
                accent_selection_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 38),
                status_ok: Color32::from_rgb(34, 197, 94),
                status_warn: Color32::from_rgb(245, 158, 11),
                status_err: Color32::from_rgb(239, 68, 68),
                axis_x: Color32::from_rgb(239, 68, 68),
                axis_y: Color32::from_rgb(34, 197, 94),
                axis_z: Color32::from_rgb(59, 130, 246),
                hud_glass: Color32::from_rgba_unmultiplied(12, 16, 24, 214),
            },
            EditorThemeMode::StudioLight => Self {
                bg: Color32::from_rgb(236, 240, 246),
                surface: Color32::from_rgb(248, 250, 253),
                surface_card: Color32::from_rgb(255, 255, 255),
                surface_elevated: Color32::from_rgb(242, 245, 250),
                control_bg: Color32::from_rgb(229, 235, 244),
                control_hover: Color32::from_rgb(214, 223, 236),
                control_active: Color32::from_rgb(196, 209, 228),
                border: Color32::from_rgb(194, 204, 220),
                border_subtle: Color32::from_rgb(217, 224, 235),
                highlight_hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 160),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(71, 85, 105),
                text_muted: Color32::from_rgb(112, 126, 148),
                accent_primary: Color32::from_rgb(217, 119, 6),
                accent_primary_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 30),
                accent_selection: Color32::from_rgb(2, 132, 199),
                accent_selection_soft: Color32::from_rgba_unmultiplied(2, 132, 199, 32),
                status_ok: Color32::from_rgb(21, 128, 61),
                status_warn: Color32::from_rgb(180, 83, 9),
                status_err: Color32::from_rgb(185, 28, 28),
                axis_x: Color32::from_rgb(220, 38, 38),
                axis_y: Color32::from_rgb(22, 163, 74),
                axis_z: Color32::from_rgb(37, 99, 235),
                hud_glass: Color32::from_rgba_unmultiplied(250, 252, 255, 228),
            },
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context, mode: EditorThemeMode) {
        let mut style = Style::default();
        let mut visuals = match mode {
            EditorThemeMode::IndustrialDark => Visuals::dark(),
            EditorThemeMode::StudioLight => Visuals::light(),
        };

        visuals.window_fill = self.surface_card;
        visuals.panel_fill = self.surface;
        visuals.faint_bg_color = self.bg;
        visuals.extreme_bg_color = self.bg;
        visuals.code_bg_color = self.bg;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = self.accent_selection_soft;
        visuals.selection.stroke = Stroke::new(1.2, self.accent_selection);

        let cr = CornerRadius::same(6);
        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border_subtle);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_secondary);
        visuals.widgets.noninteractive.corner_radius = cr;

        visuals.widgets.inactive.bg_fill = self.control_bg;
        visuals.widgets.inactive.weak_bg_fill = self.surface_card;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border_subtle);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = cr;

        visuals.widgets.hovered.bg_fill = self.control_hover;
        visuals.widgets.hovered.weak_bg_fill = self.control_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent_selection);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, self.text_primary);
        visuals.widgets.hovered.corner_radius = cr;
        visuals.widgets.hovered.expansion = 0.5;

        visuals.widgets.active.bg_fill = self.control_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.4, self.accent_primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.4, self.text_primary);
        visuals.widgets.active.corner_radius = cr;

        visuals.widgets.open.bg_fill = self.surface_elevated;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, self.accent_primary);
        visuals.widgets.open.corner_radius = cr;

        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        };
        visuals.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 95),
        };
        visuals.menu_corner_radius = CornerRadius::same(8);

        style.visuals = visuals;
        style.animation_time = 0.14;
        style.spacing.item_spacing = egui::vec2(7.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.window_margin = Margin::same(12);
        style.spacing.slider_width = 128.0;
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;

        let egui_theme = match mode {
            EditorThemeMode::IndustrialDark => egui::Theme::Dark,
            EditorThemeMode::StudioLight => egui::Theme::Light,
        };
        ctx.set_theme(egui_theme);
        ctx.set_style_of(egui_theme, style);
    }

    #[must_use]
    pub fn dock_style(&self, base: &egui::Style) -> egui_dock::Style {
        let mut dock = egui_dock::Style::from_egui(base);
        dock.dock_area_padding = Some(Margin::same(4));
        dock.main_surface_border_stroke = Stroke::new(1.0, self.border_subtle);
        dock.main_surface_border_rounding = CornerRadius::same(8);

        dock.separator.width = 4.0;
        dock.separator.color_idle = self.bg;
        dock.separator.color_hovered = self.accent_selection;
        dock.separator.color_dragged = self.accent_primary;

        dock.tab_bar.bg_fill = self.surface;
        dock.tab_bar.height = 30.0;
        dock.tab_bar.hline_color = self.border_subtle;
        dock.tab_bar.corner_radius = CornerRadius::ZERO;

        dock.tab.tab_body.bg_fill = self.surface;
        dock.tab.tab_body.stroke = Stroke::new(1.0, self.border_subtle);
        dock.tab.tab_body.inner_margin = Margin::same(8);
        dock.tab.tab_body.corner_radius = CornerRadius::same(6);

        dock.tab.active.bg_fill = self.surface_card;
        dock.tab.active.text_color = self.text_primary;
        dock.tab.active.outline_color = self.border;

        dock.tab.focused.bg_fill = self.surface_elevated;
        dock.tab.focused.text_color = self.accent_primary;
        dock.tab.focused.outline_color = self.accent_primary;

        dock.tab.inactive.bg_fill = self.surface;
        dock.tab.inactive.text_color = self.text_muted;
        dock.tab.inactive.outline_color = Color32::TRANSPARENT;

        dock.tab.hovered.bg_fill = self.surface_card;
        dock.tab.hovered.text_color = self.text_primary;
        dock.tab.hovered.outline_color = self.border_subtle;

        dock.tab.active_with_kb_focus = dock.tab.focused.clone();
        dock.tab.hline_below_active_tab_name = true;
        dock.tab.spacing = 4.0;
        dock
    }
}
