#![forbid(unsafe_code)]

//! Centralized Dorex Engine design system: neutral studio color tokens,
//! bundled Inter + JetBrains Mono typography, spacing/radius scales, DPI/UI scaling,
//! and custom `egui` / `egui_dock` theme configuration.

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    TextStyle, Visuals,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Static-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Static-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Static-SemiBold.ttf");
const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/JetBrainsMono-Static-Regular.ttf");

/// Strict 4px-grid spacing tokens (4, 8, 12, 16, 24, 32 px).
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

/// Crisp workstation corner radii (no oversized bubbly rounding).
pub mod radius {
    use egui::CornerRadius;
    pub const SM: CornerRadius = CornerRadius::same(4);
    pub const MD: CornerRadius = CornerRadius::same(6);
    pub const LG: CornerRadius = CornerRadius::same(8);
}

/// Consistent typographic scale (11.5 px - 26 px).
pub mod type_scale {
    use egui::{FontFamily, FontId};

    pub const PAGE_TITLE: f32 = 25.0;
    pub const SECTION_TITLE: f32 = 17.0;
    pub const PANEL_TITLE: f32 = 13.5;
    pub const BODY: f32 = 13.0;
    pub const SECONDARY: f32 = 12.0;
    pub const TECHNICAL: f32 = 11.5;

    #[must_use]
    pub fn semibold_family() -> FontFamily {
        FontFamily::Name("semibold".into())
    }

    #[must_use]
    pub fn medium_family() -> FontFamily {
        FontFamily::Name("medium".into())
    }

    #[must_use]
    pub fn page_title() -> FontId {
        FontId::new(PAGE_TITLE, semibold_family())
    }

    #[must_use]
    pub fn section_title() -> FontId {
        FontId::new(SECTION_TITLE, semibold_family())
    }

    #[must_use]
    pub fn panel_title() -> FontId {
        FontId::new(PANEL_TITLE, semibold_family())
    }

    #[must_use]
    pub fn body() -> FontId {
        FontId::new(BODY, FontFamily::Proportional)
    }

    #[must_use]
    pub fn body_medium() -> FontId {
        FontId::new(BODY, medium_family())
    }

    #[must_use]
    pub fn secondary() -> FontId {
        FontId::new(SECONDARY, FontFamily::Proportional)
    }

    #[must_use]
    pub fn secondary_medium() -> FontId {
        FontId::new(SECONDARY, medium_family())
    }

    #[must_use]
    pub fn technical() -> FontId {
        FontId::new(TECHNICAL, FontFamily::Monospace)
    }

    #[must_use]
    pub fn mono_body() -> FontId {
        FontId::new(12.5, FontFamily::Monospace)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EditorThemeMode {
    #[default]
    IndustrialDark,
    StudioLight,
}

/// Neutral studio color tokens with ONE primary accent (`#648BF4`).
/// Green, amber, and red are strictly reserved for semantic states.
#[derive(Debug, Clone, Copy)]
pub struct AurexPalette {
    /// Main window & canvas background (`#101114`).
    pub bg: Color32,
    /// Left navigation rail & chrome bars (`#141519`).
    pub sidebar: Color32,
    /// Dock panel & card body background (`#191B20`).
    pub panel: Color32,
    /// Elevated interactive surface / popover / secondary button (`#202228`).
    pub surface_elevated: Color32,
    /// Recessed text/number input wells (`#111216`).
    pub input_bg: Color32,
    /// Interactive hover surface (`#292C33`).
    pub hover_bg: Color32,
    /// Selected row / active tab / active control surface (`#293748`).
    pub selected_bg: Color32,
    /// Primary 1px hairline border (`#2B2E35`).
    pub border: Color32,
    /// Subtle internal divider (`#212329`).
    pub border_subtle: Color32,

    /// Primary high-contrast foreground text (`#E8EAED`).
    pub text_primary: Color32,
    /// Secondary UI labels (`#A0A4AE`).
    pub text_secondary: Color32,
    /// Muted technical hints & disabled text (`#717680`).
    pub text_muted: Color32,

    /// Single primary brand & interaction accent (`#648BF4`).
    pub accent: Color32,
    /// Contrast-safe studio blue fill for primary CTA buttons (WCAG AA >= 4.5:1 with `on_accent`).
    pub primary_fill: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_muted: Color32,
    pub on_accent: Color32,
    /// High-contrast keyboard focus-visible ring color (WCAG 2.2 SC 2.4.11 >= 3.0:1).
    pub focus_ring: Color32,

    /// Disabled control tokens (flat, non-elevated, clearly dimmed).
    pub disabled_bg: Color32,
    pub disabled_border: Color32,
    pub disabled_fg: Color32,

    /// Semantic status colors (never used decoratively).
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,

    /// Subtle 3px axis stripe indicators for X/Y/Z numeric fields only.
    pub axis_x: Color32,
    pub axis_y: Color32,
    pub axis_z: Color32,
}

impl AurexPalette {
    #[must_use]
    pub const fn industrial_dark() -> Self {
        Self {
            bg: Color32::from_rgb(0x0B, 0x0D, 0x12),
            sidebar: Color32::from_rgb(0x13, 0x16, 0x1D),
            panel: Color32::from_rgb(0x19, 0x1C, 0x24),
            surface_elevated: Color32::from_rgb(0x23, 0x28, 0x34),
            input_bg: Color32::from_rgb(0x0F, 0x11, 0x17),
            hover_bg: Color32::from_rgb(0x2C, 0x32, 0x41),
            selected_bg: Color32::from_rgb(0x22, 0x35, 0x54),
            border: Color32::from_rgb(0x31, 0x38, 0x47),
            border_subtle: Color32::from_rgb(0x22, 0x27, 0x33),

            text_primary: Color32::from_rgb(0xEE, 0xF0, 0xF5),
            text_secondary: Color32::from_rgb(0xA2, 0xA8, 0xB6),
            text_muted: Color32::from_rgb(0x96, 0x9E, 0xAE),

            accent: Color32::from_rgb(0x64, 0x8B, 0xF4),
            primary_fill: Color32::from_rgb(0x33, 0x5C, 0xD0),
            accent_hover: Color32::from_rgb(0x3A, 0x64, 0xD8),
            accent_pressed: Color32::from_rgb(0x29, 0x4E, 0xB8),
            accent_muted: Color32::from_rgba_premultiplied(0x19, 0x24, 0x3C, 0xFF),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            focus_ring: Color32::from_rgb(0x82, 0xA6, 0xFF),

            disabled_bg: Color32::from_rgb(0x16, 0x19, 0x20),
            disabled_border: Color32::from_rgb(0x25, 0x2A, 0x36),
            disabled_fg: Color32::from_rgb(0x63, 0x6B, 0x7A),

            success: Color32::from_rgb(0x57, 0xB8, 0x94),
            warning: Color32::from_rgb(0xD3, 0xA6, 0x5A),
            error: Color32::from_rgb(0xE6, 0x7E, 0x86),

            axis_x: Color32::from_rgb(0xD4, 0x53, 0x5C),
            axis_y: Color32::from_rgb(0x4F, 0xB2, 0x76),
            axis_z: Color32::from_rgb(0x53, 0x88, 0xEC),
        }
    }

    #[must_use]
    pub const fn studio_light() -> Self {
        Self {
            bg: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            sidebar: Color32::from_rgb(0xEA, 0xEC, 0xF0),
            panel: Color32::from_rgb(0xFA, 0xFB, 0xFC),
            surface_elevated: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            input_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            hover_bg: Color32::from_rgb(0xE4, 0xE7, 0xEC),
            selected_bg: Color32::from_rgb(0xDB, 0xE6, 0xFA),
            border: Color32::from_rgb(0xD0, 0xD5, 0xDD),
            border_subtle: Color32::from_rgb(0xE4, 0xE7, 0xEC),

            text_primary: Color32::from_rgb(0x14, 0x17, 0x1F),
            text_secondary: Color32::from_rgb(0x47, 0x54, 0x67),
            text_muted: Color32::from_rgb(0x5B, 0x66, 0x78),

            accent: Color32::from_rgb(0x3B, 0x6A, 0xE4),
            primary_fill: Color32::from_rgb(0x34, 0x60, 0xD4),
            accent_hover: Color32::from_rgb(0x2D, 0x56, 0xC4),
            accent_pressed: Color32::from_rgb(0x24, 0x47, 0xA8),
            accent_muted: Color32::from_rgb(0xE6, 0xEE, 0xFC),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            focus_ring: Color32::from_rgb(0x1E, 0x4E, 0xD8),

            disabled_bg: Color32::from_rgb(0xEB, 0xEE, 0xF3),
            disabled_border: Color32::from_rgb(0xD8, 0xDD, 0xE6),
            disabled_fg: Color32::from_rgb(0x85, 0x8E, 0x9E),

            success: Color32::from_rgb(0x1F, 0x75, 0x56),
            warning: Color32::from_rgb(0x8A, 0x5C, 0x10),
            error: Color32::from_rgb(0xB0, 0x32, 0x3C),

            axis_x: Color32::from_rgb(0xC9, 0x4A, 0x53),
            axis_y: Color32::from_rgb(0x3E, 0x94, 0x60),
            axis_z: Color32::from_rgb(0x3E, 0x73, 0xD6),
        }
    }

    #[must_use]
    pub const fn for_mode(mode: EditorThemeMode) -> Self {
        match mode {
            EditorThemeMode::IndustrialDark => Self::industrial_dark(),
            EditorThemeMode::StudioLight => Self::studio_light(),
        }
    }

    /// Returns `true` when this palette represents `StudioLight`.
    #[must_use]
    pub const fn is_light(&self) -> bool {
        self.bg.r() > 128
    }

    /// Top highlight stop for brushed studio vertical gradients (theme-aware).
    #[must_use]
    pub fn gradient_top(&self, base: Color32, dark_lift: f32) -> Color32 {
        let lift = if self.is_light() {
            (dark_lift * 1.6).clamp(0.0, 0.45)
        } else {
            dark_lift.clamp(0.0, 1.0)
        };
        crate::ui_kit::lerp_color(base, Color32::WHITE, lift)
    }

    /// Bottom shaded stop for brushed studio surfaces, avoiding muddy black lerps in `StudioLight`.
    #[must_use]
    pub fn gradient_bottom(&self, base: Color32, dark_depth: f32, light_depth: f32) -> Color32 {
        if self.is_light() {
            crate::ui_kit::lerp_color(base, self.border, light_depth)
        } else {
            crate::ui_kit::lerp_color(base, Color32::BLACK, dark_depth)
        }
    }

    /// Theme-aware soft drop shadow color (crisp slate tint in `StudioLight`, deep umbra in `IndustrialDark`).
    #[must_use]
    pub fn shadow_color(&self, dark_alpha: u8) -> Color32 {
        if self.is_light() {
            let light_alpha = (f32::from(dark_alpha) * 0.28).round().clamp(10.0, 42.0) as u8;
            Color32::from_rgba_unmultiplied(15, 23, 42, light_alpha)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, dark_alpha)
        }
    }

    /// Translucent floating overlay fill derived from the active theme surface.
    #[must_use]
    pub fn overlay_fill(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.panel.r(), self.panel.g(), self.panel.b(), alpha)
    }

    /// Theme-aware node/canvas grid line color.
    #[must_use]
    pub fn grid_line_color(&self, major: bool) -> Color32 {
        if self.is_light() {
            Color32::from_rgba_unmultiplied(100, 116, 139, if major { 38 } else { 18 })
        } else {
            Color32::from_rgba_unmultiplied(160, 168, 186, if major { 26 } else { 12 })
        }
    }

    /// Installs bundled SIL OFL Inter (Regular/Medium/SemiBold) and JetBrains Mono once per context.
    pub fn ensure_fonts_installed(ctx: &egui::Context) {
        let marker = egui::Id::unique("dorex_fonts_installed_v2");
        let installed = ctx.memory(|m| m.data.get_temp::<bool>(marker).unwrap_or(false));
        if installed {
            return;
        }

        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "inter_regular".to_owned(),
            Arc::new(FontData::from_static(INTER_REGULAR)),
        );
        fonts.font_data.insert(
            "inter_medium".to_owned(),
            Arc::new(FontData::from_static(INTER_MEDIUM)),
        );
        fonts.font_data.insert(
            "inter_semibold".to_owned(),
            Arc::new(FontData::from_static(INTER_SEMIBOLD)),
        );
        fonts.font_data.insert(
            "jetbrains_mono".to_owned(),
            Arc::new(FontData::from_static(JETBRAINS_MONO_REGULAR)),
        );

        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.insert(0, "inter_regular".to_owned());
        }
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.insert(0, "jetbrains_mono".to_owned());
        }

        let mut medium_stack = vec!["inter_medium".to_owned(), "inter_regular".to_owned()];
        if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
            medium_stack.extend(prop.iter().skip(1).cloned());
        }
        fonts
            .families
            .insert(type_scale::medium_family(), medium_stack);

        let mut semibold_stack = vec!["inter_semibold".to_owned(), "inter_medium".to_owned()];
        if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
            semibold_stack.extend(prop.iter().skip(1).cloned());
        }
        fonts
            .families
            .insert(type_scale::semibold_family(), semibold_stack);

        ctx.set_fonts(fonts);
        ctx.memory_mut(|m| m.data.insert_temp(marker, true));
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context, mode: EditorThemeMode, ui_scale: f32) {
        let _ = self.apply_to_ctx_if_needed(ctx, mode, ui_scale);
    }

    /// Applies fonts, zoom factor, and `egui::Style` only when `(mode, quantized ui_scale)` changes.
    /// Returns `true` if style was rebuilt and written to `ctx`, or `false` if the cached style was reused.
    pub fn apply_to_ctx_if_needed(
        &self,
        ctx: &egui::Context,
        mode: EditorThemeMode,
        ui_scale: f32,
    ) -> bool {
        Self::ensure_fonts_installed(ctx);

        let clamped_scale = ui_scale.clamp(0.85, 1.50);
        let scale_key = (clamped_scale * 100.0).round() as u32;
        let style_key = (mode, scale_key);
        let marker = egui::Id::unique("dorex_applied_theme_key_v1");

        if (ctx.zoom_factor() - clamped_scale).abs() > 0.005 {
            ctx.set_zoom_factor(clamped_scale);
        }

        let already_applied = ctx.memory(|m| {
            m.data
                .get_temp::<(EditorThemeMode, u32)>(marker)
                .is_some_and(|prev| prev == style_key)
        });
        if already_applied {
            return false;
        }

        let mut style = (*ctx.global_style()).clone();

        // Consistent typographic scale across every default egui widget.
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(type_scale::SECTION_TITLE, type_scale::semibold_family()),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(type_scale::BODY, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(type_scale::BODY, type_scale::medium_family()),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(type_scale::SECONDARY, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(type_scale::TECHNICAL, FontFamily::Monospace),
        );

        let mut visuals = match mode {
            EditorThemeMode::IndustrialDark => Visuals::dark(),
            EditorThemeMode::StudioLight => Visuals::light(),
        };

        visuals.override_text_color = Some(self.text_primary);
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.surface_elevated;
        visuals.extreme_bg_color = self.input_bg;
        visuals.text_edit_bg_color = Some(self.input_bg);
        visuals.faint_bg_color = self.sidebar;
        visuals.code_bg_color = self.input_bg;

        visuals.selection.bg_fill = self.selected_bg;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.hyperlink_color = self.accent;
        visuals.warn_fg_color = self.warning;
        visuals.error_fg_color = self.error;

        // Crisp 4px UE5 Slate radii (never overly rounded SaaS bubbles).
        let cr = CornerRadius::same(4);

        visuals.widgets.noninteractive.bg_fill = self.panel;
        visuals.widgets.noninteractive.weak_bg_fill = self.sidebar;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border_subtle);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = cr;

        visuals.widgets.inactive.bg_fill = self.surface_elevated;
        visuals.widgets.inactive.weak_bg_fill = self.surface_elevated;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = cr;

        visuals.widgets.hovered.bg_fill = self.hover_bg;
        visuals.widgets.hovered.weak_bg_fill = self.hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.hovered.corner_radius = cr;
        visuals.widgets.hovered.expansion = 0.0;

        visuals.widgets.active.bg_fill = self.selected_bg;
        visuals.widgets.active.weak_bg_fill = self.selected_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.active.corner_radius = cr;
        visuals.widgets.active.expansion = 0.0;

        visuals.widgets.open.bg_fill = self.hover_bg;
        visuals.widgets.open.weak_bg_fill = self.hover_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.open.corner_radius = cr;

        visuals.window_corner_radius = radius::LG;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: self.shadow_color(128),
        };
        visuals.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: self.shadow_color(110),
        };
        visuals.menu_corner_radius = radius::MD;

        style.visuals = visuals;
        style.animation_time = 0.12;
        style.spacing.item_spacing = egui::vec2(space::SM, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size = egui::vec2(32.0, 26.0);
        style.spacing.window_margin = Margin::same(12);
        style.spacing.slider_width = 136.0;
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;

        let egui_theme = match mode {
            EditorThemeMode::IndustrialDark => egui::Theme::Dark,
            EditorThemeMode::StudioLight => egui::Theme::Light,
        };
        ctx.set_theme(egui_theme);
        ctx.set_style_of(egui_theme, style);
        ctx.memory_mut(|m| m.data.insert_temp(marker, style_key));
        true
    }

    #[must_use]
    pub fn dock_style(&self, base: &egui::Style) -> egui_dock::Style {
        let mut dock = egui_dock::Style::from_egui(base);
        dock.dock_area_padding = Some(Margin::same(5));
        dock.main_surface_border_stroke = Stroke::NONE;
        dock.main_surface_border_rounding = radius::MD;

        // Deep obsidian recessed gutters between docked panels (UE5 Slate feel).
        dock.separator.width = 6.0;
        dock.separator.color_idle = self.bg;
        dock.separator.color_hovered = self.accent;
        dock.separator.color_dragged = self.accent;

        // Sleek dark tab well with flush top-rounded active tabs.
        let tab_cr = CornerRadius {
            nw: 5,
            ne: 5,
            sw: 0,
            se: 0,
        };
        dock.tab_bar.bg_fill = self.bg;
        dock.tab_bar.height = 30.0;
        dock.tab_bar.inner_margin = Margin {
            left: 4,
            right: 4,
            top: 3,
            bottom: 0,
        };
        dock.tab_bar.hline_color = self.border;
        dock.tab_bar.corner_radius = CornerRadius::ZERO;

        dock.tab.tab_body.bg_fill = self.panel;
        dock.tab.tab_body.stroke = Stroke::new(1.0, self.border);
        dock.tab.tab_body.inner_margin = Margin::same(8);
        dock.tab.tab_body.corner_radius = CornerRadius {
            nw: 0,
            ne: 5,
            sw: 5,
            se: 5,
        };

        dock.tab.active.bg_fill = self.panel;
        dock.tab.active.text_color = self.text_primary;
        dock.tab.active.outline_color = self.border;
        dock.tab.active.corner_radius = tab_cr;

        dock.tab.focused.bg_fill = self.surface_elevated;
        dock.tab.focused.text_color = self.text_primary;
        dock.tab.focused.outline_color = self.accent;
        dock.tab.focused.corner_radius = tab_cr;

        dock.tab.inactive.bg_fill = self.sidebar;
        dock.tab.inactive.text_color = self.text_muted;
        dock.tab.inactive.outline_color = self.border_subtle;
        dock.tab.inactive.corner_radius = tab_cr;

        dock.tab.hovered.bg_fill = self.sidebar;
        dock.tab.hovered.text_color = self.text_primary;
        dock.tab.hovered.outline_color = Color32::TRANSPARENT;
        dock.tab.hovered.corner_radius = tab_cr;

        dock.tab.active_with_kb_focus = dock.tab.focused.clone();
        dock.tab.hline_below_active_tab_name = false;
        dock.tab.spacing = 3.0;
        dock
    }
}

fn srgb_channel_to_linear(channel: u8) -> f64 {
    let s = f64::from(channel) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes WCAG 2.2 relative luminance for an opaque sRGB `Color32`.
#[must_use]
pub fn wcag_relative_luminance(color: Color32) -> f64 {
    0.2126 * srgb_channel_to_linear(color.r())
        + 0.7152 * srgb_channel_to_linear(color.g())
        + 0.0722 * srgb_channel_to_linear(color.b())
}

/// Computes the WCAG 2.2 contrast ratio (`1.0..=21.0`) between two opaque sRGB colors.
#[must_use]
pub fn wcag_contrast_ratio(fg: Color32, bg: Color32) -> f64 {
    let l1 = wcag_relative_luminance(fg);
    let l2 = wcag_relative_luminance(bg);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Composites a foreground color with unmultiplied alpha over an opaque background color.
#[must_use]
pub fn alpha_over(fg: Color32, bg: Color32) -> Color32 {
    let [fr, fg_c, fb, fa] = fg.to_srgba_unmultiplied();
    let [br, bg_c, bb, _] = bg.to_srgba_unmultiplied();
    let a = f32::from(fa) / 255.0;
    let inv = 1.0 - a;
    let blend = |f: u8, b: u8| {
        (f32::from(f) * a + f32::from(b) * inv)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(blend(fr, br), blend(fg_c, bg_c), blend(fb, bb))
}
