#![forbid(unsafe_code)]

//! Reusable Dorex Engine professional UI component library.
//! Built strictly on the neutral studio palette (`#101114`..`#202228`),
//! ONE primary accent (`#648BF4`), Inter + JetBrains Mono typography,
//! and cohesive 1.5px vector icons.

use crate::icons::{Icon, paint_icon};
use crate::theme::{AurexPalette, alpha_over, radius, space, type_scale};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect,
    Response, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};

/// The 6 canonical interactive states enforced across all `ui_kit` controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlState {
    Default,
    Hover,
    FocusVisible,
    Active,
    Disabled,
    Loading,
}

/// Optional state overrides for interactive `ui_kit` controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ControlOptions {
    pub disabled: bool,
    pub loading: bool,
    /// Forces the keyboard `focus-visible` ring styling alongside `Response::has_focus()`.
    pub force_focus_visible: bool,
}

impl ControlOptions {
    /// Interactive default state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            disabled: false,
            loading: false,
            force_focus_visible: false,
        }
    }

    /// Non-interactive disabled state.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            disabled: true,
            loading: false,
            force_focus_visible: false,
        }
    }

    /// Non-interactive loading state with studio spinner indicator.
    #[must_use]
    pub const fn loading() -> Self {
        Self {
            disabled: false,
            loading: true,
            force_focus_visible: false,
        }
    }

    /// Interactive state with explicit enabled flag.
    #[must_use]
    pub const fn enabled(enabled: bool) -> Self {
        Self {
            disabled: !enabled,
            loading: false,
            force_focus_visible: false,
        }
    }

    /// Sets the `loading` flag.
    #[must_use]
    pub const fn with_loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Sets the `force_focus_visible` flag.
    #[must_use]
    pub const fn with_focus_visible(mut self, focus_visible: bool) -> Self {
        self.force_focus_visible = focus_visible;
        self
    }

    /// Returns `true` when the control can accept pointer/keyboard interaction.
    #[must_use]
    pub fn is_interactive(self, ui: &Ui) -> bool {
        ui.is_enabled() && !self.disabled && !self.loading
    }
}

fn is_control_active(ui: &Ui, resp: &Response, allow_keyboard_press: bool) -> bool {
    if !resp.enabled() {
        return false;
    }
    resp.is_pointer_button_down_on()
        || resp.dragged()
        || (allow_keyboard_press
            && resp.has_focus()
            && ui.input(|i| i.key_down(egui::Key::Space) || i.key_down(egui::Key::Enter)))
}

/// Resolves the canonical 6-state status for clickable/drag controls.
#[must_use]
pub fn resolve_control_state(ui: &Ui, resp: &Response, opts: ControlOptions) -> ControlState {
    resolve_control_state_inner(ui, resp, opts, true)
}

fn resolve_control_state_inner(
    ui: &Ui,
    resp: &Response,
    opts: ControlOptions,
    allow_keyboard_press: bool,
) -> ControlState {
    if opts.loading {
        ControlState::Loading
    } else if opts.disabled || !ui.is_enabled() || !resp.enabled() {
        ControlState::Disabled
    } else if is_control_active(ui, resp, allow_keyboard_press) {
        ControlState::Active
    } else if resp.has_focus() || opts.force_focus_visible {
        ControlState::FocusVisible
    } else if resp.hovered() {
        ControlState::Hover
    } else {
        ControlState::Default
    }
}

fn should_paint_focus_ring(
    ui: &Ui,
    resp: &Response,
    opts: ControlOptions,
    state: ControlState,
) -> bool {
    !matches!(state, ControlState::Disabled | ControlState::Loading)
        && ui.is_enabled()
        && (resp.has_focus() || opts.force_focus_visible)
}

fn apply_control_cursor(
    ui: &Ui,
    resp: &Response,
    state: ControlState,
    interactive_cursor: CursorIcon,
) {
    if resp.contains_pointer() {
        match state {
            ControlState::Disabled | ControlState::Loading => {
                ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
            }
            _ => {
                ui.ctx().set_cursor_icon(interactive_cursor);
            }
        }
    }
}

/// Draws an accessible WCAG 2.2 keyboard focus-visible ring (`2px` `focus_ring` + `1px` halo offset).
pub fn paint_focus_ring(
    painter: &egui::Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    pal: &AurexPalette,
) {
    let halo_cr = CornerRadius {
        nw: corner_radius.nw.saturating_add(1),
        ne: corner_radius.ne.saturating_add(1),
        se: corner_radius.se.saturating_add(1),
        sw: corner_radius.sw.saturating_add(1),
    };
    let ring_cr = CornerRadius {
        nw: corner_radius.nw.saturating_add(2),
        ne: corner_radius.ne.saturating_add(2),
        se: corner_radius.se.saturating_add(2),
        sw: corner_radius.sw.saturating_add(2),
    };
    painter.rect_stroke(
        rect,
        halo_cr,
        Stroke::new(1.0, pal.bg),
        egui::StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect.expand(1.0),
        ring_cr,
        Stroke::new(2.0, pal.focus_ring),
        egui::StrokeKind::Outside,
    );
}

/// Draws a crisp 1.5px vector arc spinner centered at `center`.
/// Schedules periodic repaints only while rendered so idle frames stay at 0% CPU.
pub fn paint_loading_spinner(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.5).max(3.0);
    let track = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 64);
    painter.circle_stroke(center, r, Stroke::new(1.5, track));

    let time = painter.ctx().input(|i| i.time);
    let base_angle = (time * 5.2) as f32;
    let sweep = 1.65 * std::f32::consts::PI * 0.65;
    let segments = 12;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = base_angle + sweep * t;
        pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(1.5, color)));
    painter
        .ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

/// Semantic tone for status indicators and subtle badges (never decorative).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Error,
}

impl SemanticTone {
    #[must_use]
    pub fn fg(self, pal: &AurexPalette) -> Color32 {
        match self {
            Self::Neutral => pal.text_secondary,
            Self::Accent => {
                if pal.is_light() {
                    pal.primary_fill
                } else {
                    pal.accent
                }
            }
            Self::Success => pal.success,
            Self::Warning => pal.warning,
            Self::Error => pal.error,
        }
    }

    #[must_use]
    pub fn bg(self, pal: &AurexPalette) -> Color32 {
        let c = self.fg(pal);
        match self {
            Self::Neutral => pal.surface_elevated,
            _ => Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 26),
        }
    }

    #[must_use]
    pub fn border(self, pal: &AurexPalette) -> Color32 {
        let c = self.fg(pal);
        match self {
            Self::Neutral => pal.border,
            _ => Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 72),
        }
    }
}

/// Linear RGB interpolation between two colors.
#[must_use]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| ((f32::from(x) + (f32::from(y) - f32::from(x)) * t).round()) as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Hardware-interpolated smooth vertical gradient clipped cleanly to `rect`.
pub fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    for v in &mut mesh.vertices {
        v.uv = uv;
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.with_clip_rect(rect).add(egui::Shape::mesh(mesh));
}

/// Builds a per-corner rounded-rectangle vertical gradient mesh bounded strictly to `rect`
/// (`radii` order: `[nw, ne, se, sw]`). Never overflows rounded corners or `max_rect`.
fn rounded_gradient_shape_radii(
    rect: Rect,
    radii: [f32; 4],
    top: Color32,
    bottom: Color32,
) -> egui::Shape {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return egui::Shape::Noop;
    }
    let max_r = (rect.width() * 0.5).min(rect.height() * 0.5).max(0.0);
    let r_nw = radii[0].clamp(0.0, max_r);
    let r_ne = radii[1].clamp(0.0, max_r);
    let r_se = radii[2].clamp(0.0, max_r);
    let r_sw = radii[3].clamp(0.0, max_r);
    let h = rect.height().max(1.0);
    let color_at_y = |y: f32| -> Color32 {
        let t = ((y - rect.top()) / h).clamp(0.0, 1.0);
        lerp_color(top, bottom, t)
    };

    let mut mesh = egui::Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv,
        color: color_at_y(center.y),
    });

    let corners = [
        (
            Pos2::new(rect.left() + r_nw, rect.top() + r_nw),
            r_nw,
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r_ne, rect.top() + r_ne),
            r_ne,
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r_se, rect.bottom() - r_se),
            r_se,
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.left() + r_sw, rect.bottom() - r_sw),
            r_sw,
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];

    for (c, r, a0, a1) in corners {
        if r <= 0.05 {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: c,
                uv,
                color: color_at_y(c.y),
            });
        } else {
            for step in 0..=5 {
                let frac = step as f32 / 5.0;
                let ang = a0 + (a1 - a0) * frac;
                let p = Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: p,
                    uv,
                    color: color_at_y(p.y),
                });
            }
        }
    }

    let perim_count = (mesh.vertices.len() - 1) as u32;
    for i in 0..perim_count {
        let v1 = 1 + i;
        let v2 = 1 + ((i + 1) % perim_count);
        mesh.add_triangle(0, v1, v2);
    }
    egui::Shape::mesh(mesh)
}

/// Builds a uniform rounded-rectangle vertical gradient mesh bounded strictly to `rect` (never overflows corners or `max_rect`).
pub fn rounded_gradient_shape(
    rect: Rect,
    corner_radius: f32,
    top: Color32,
    bottom: Color32,
) -> egui::Shape {
    rounded_gradient_shape_radii(rect, [corner_radius; 4], top, bottom)
}

/// Builds a per-corner rounded-rectangle vertical gradient mesh bounded strictly to `rect`.
pub fn rounded_gradient_shape_corners(
    rect: Rect,
    corner_radius: CornerRadius,
    top: Color32,
    bottom: Color32,
) -> egui::Shape {
    rounded_gradient_shape_radii(
        rect,
        [
            f32::from(corner_radius.nw),
            f32::from(corner_radius.ne),
            f32::from(corner_radius.se),
            f32::from(corner_radius.sw),
        ],
        top,
        bottom,
    )
}

/// Paints a vertical gradient clipped strictly to per-corner `corner_radius` inside `rect`.
pub fn paint_rounded_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    corner_radius: CornerRadius,
    top: Color32,
    bottom: Color32,
) {
    let shape = rounded_gradient_shape_corners(rect, corner_radius, top, bottom);
    if !matches!(shape, egui::Shape::Noop) {
        painter.add(shape);
    }
}

/// Fills a reserved background `ShapeIdx` with a rounded vertical gradient sized to the final `Frame` rect.
pub fn paint_frame_gradient(
    painter: &egui::Painter,
    slot: egui::layers::ShapeIdx,
    rect: Rect,
    corner_radius: f32,
    top: Color32,
    bottom: Color32,
) {
    painter.set(
        slot,
        rounded_gradient_shape(rect, corner_radius, top, bottom),
    );
}

/// Fills a reserved background `ShapeIdx` with a per-corner rounded vertical gradient sized to `rect`.
pub fn paint_frame_gradient_corners(
    painter: &egui::Painter,
    slot: egui::layers::ShapeIdx,
    rect: Rect,
    corner_radius: CornerRadius,
    top: Color32,
    bottom: Color32,
) {
    painter.set(
        slot,
        rounded_gradient_shape_corners(rect, corner_radius, top, bottom),
    );
}

/// Soft 2-layer elevation drop shadow under cards, buttons, and floating panels.
pub fn paint_drop_shadow(painter: &egui::Painter, rect: Rect, cr: CornerRadius, lift: f32) {
    let is_light = matches!(painter.ctx().theme(), egui::Theme::Light);
    let (outer_col, inner_col) = if is_light {
        (
            Color32::from_rgba_unmultiplied(15, 23, 42, 14),
            Color32::from_rgba_unmultiplied(15, 23, 42, 24),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(0, 0, 0, 42),
            Color32::from_rgba_unmultiplied(0, 0, 0, 74),
        )
    };
    painter.rect_filled(
        rect.expand2(Vec2::new(1.0, 0.5))
            .translate(Vec2::new(0.0, lift * 1.4)),
        cr,
        outer_col,
    );
    painter.rect_filled(rect.translate(Vec2::new(0.0, lift * 0.7)), cr, inner_col);
}

/// Crisp 1px top specular catch-light simulating machined studio hardware depth.
pub fn paint_top_bevel(painter: &egui::Painter, rect: Rect, inset: f32, alpha: u8) {
    if rect.width() <= inset * 2.0 + 2.0 {
        return;
    }
    painter.line_segment(
        [
            Pos2::new(rect.left() + inset, rect.top() + 1.0),
            Pos2::new(rect.right() - inset, rect.top() + 1.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, alpha)),
    );
}

/// Recessed inset well shading (inner top cast shadow + faint bottom rim highlight).
pub fn paint_recessed_well_overlay(painter: &egui::Painter, rect: Rect) {
    if rect.width() <= 6.0 || rect.height() <= 6.0 {
        return;
    }
    let is_light = matches!(painter.ctx().theme(), egui::Theme::Light);
    let (top_shadow, bottom_rim) = if is_light {
        (
            Color32::from_rgba_unmultiplied(15, 23, 42, 22),
            Color32::from_rgba_unmultiplied(255, 255, 255, 160),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(0, 0, 0, 96),
            Color32::from_rgba_unmultiplied(255, 255, 255, 14),
        )
    };
    let shadow_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
        Vec2::new((rect.width() - 2.0).max(1.0), 3.0),
    );
    paint_rounded_vertical_gradient(
        painter,
        shadow_rect,
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        top_shadow,
        Color32::TRANSPARENT,
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + 3.0, rect.bottom() - 1.0),
            Pos2::new(rect.right() - 3.0, rect.bottom() - 1.0),
        ],
        Stroke::new(1.0, bottom_rim),
    );
}

/// Live procedural 3D-shaded PBR studio sphere preview driven by albedo, metallic, roughness, emissive.
pub fn paint_pbr_sphere_preview(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    albedo: [f32; 4],
    metallic: f32,
    roughness: f32,
    emissive: f32,
) {
    let base_r = (albedo[0].clamp(0.0, 1.0) * 255.0) as u8;
    let base_g = (albedo[1].clamp(0.0, 1.0) * 255.0) as u8;
    let base_b = (albedo[2].clamp(0.0, 1.0) * 255.0) as u8;
    let base = Color32::from_rgb(base_r, base_g, base_b);
    let m = metallic.clamp(0.0, 1.0);
    let r = roughness.clamp(0.05, 1.0);

    // Soft cast floor contact shadow (wide penumbra + tight umbra)
    painter.circle_filled(
        center + Vec2::new(radius * 0.08, radius * 0.68),
        radius * 0.90,
        Color32::from_rgba_unmultiplied(0, 0, 0, 58),
    );
    painter.circle_filled(
        center + Vec2::new(radius * 0.04, radius * 0.62),
        radius * 0.68,
        Color32::from_rgba_unmultiplied(0, 0, 0, 110),
    );

    // Smooth 24-step directional shading rings from dark ambient terminator to lit studio hemisphere
    let dark_side = lerp_color(Color32::from_rgb(9, 12, 18), base, 0.18 + (1.0 - m) * 0.14);
    let mid_tone = lerp_color(base, Color32::from_rgb(206, 218, 240), m * 0.18);
    let lit_side = lerp_color(mid_tone, Color32::WHITE, 0.28 + (1.0 - r) * 0.22);

    let steps = 24;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let ring_r = radius * (1.0 - t * 0.68);
        let offset = Vec2::new(-radius * 0.28 * t, -radius * 0.32 * t);
        let col = if t < 0.55 {
            lerp_color(dark_side, mid_tone, t / 0.55)
        } else {
            lerp_color(mid_tone, lit_side, (t - 0.55) / 0.45)
        };
        painter.circle_filled(center + offset, ring_r, col);
    }

    // Specular GGX-style key light highlight tightens as roughness decreases
    let spec_pos = center + Vec2::new(-radius * 0.33, -radius * 0.35);
    let spec_rad = radius * (0.10 + r * 0.28);
    let spec_tint = lerp_color(Color32::WHITE, base, m * 0.52);
    let spec_alpha = ((1.0 - r * 0.70) * 215.0).clamp(36.0, 225.0) as u8;
    painter.circle_filled(
        spec_pos,
        spec_rad,
        Color32::from_rgba_unmultiplied(
            spec_tint.r(),
            spec_tint.g(),
            spec_tint.b(),
            spec_alpha / 3,
        ),
    );
    painter.circle_filled(
        spec_pos,
        spec_rad * 0.46,
        Color32::from_rgba_unmultiplied(spec_tint.r(), spec_tint.g(), spec_tint.b(), spec_alpha),
    );

    // Subtle cool sky Fresnel rim light
    painter.circle_stroke(
        center,
        radius - 0.6,
        Stroke::new(
            1.3,
            Color32::from_rgba_unmultiplied(154, 184, 244, 56 + (m * 48.0) as u8),
        ),
    );

    // Optional emissive halo
    if emissive > 0.02 {
        let glow_a = (emissive.clamp(0.0, 1.0) * 85.0) as u8;
        painter.circle_stroke(
            center,
            radius + 2.0,
            Stroke::new(
                2.5,
                Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), glow_a),
            ),
        );
    }
}

/// Primary action button (`#648BF4` accent fill, crisp white text). Use sparingly for the single primary CTA.
pub fn primary_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    primary_button_with_state(ui, pal, icon, label, ControlOptions::default())
}

/// Primary action button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn primary_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    opts: ControlOptions,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Primary, opts)
}

/// Secondary neutral button (`#202228` elevated fill, `#2B2E35` border).
pub fn secondary_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    secondary_button_with_state(ui, pal, icon, label, ControlOptions::default())
}

/// Secondary button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn secondary_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    opts: ControlOptions,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Secondary, opts)
}

/// Low-emphasis ghost button (transparent idle, `#292C33` hover).
pub fn ghost_button(ui: &mut Ui, pal: &AurexPalette, icon: Option<Icon>, label: &str) -> Response {
    ghost_button_with_state(ui, pal, icon, label, ControlOptions::default())
}

/// Ghost button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn ghost_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    opts: ControlOptions,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Ghost, opts)
}

/// Destructive semantic button (only for Delete / Reset confirmation actions).
pub fn danger_button(ui: &mut Ui, pal: &AurexPalette, icon: Option<Icon>, label: &str) -> Response {
    danger_button_with_state(ui, pal, icon, label, ControlOptions::default())
}

/// Destructive button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn danger_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    opts: ControlOptions,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Danger, opts)
}

#[derive(Clone, Copy)]
enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

fn button_colors(
    pal: &AurexPalette,
    variant: ButtonVariant,
    state: ControlState,
) -> (Color32, Color32, Color32) {
    match variant {
        ButtonVariant::Primary => match state {
            ControlState::Disabled => (pal.disabled_bg, pal.disabled_border, pal.disabled_fg),
            ControlState::Loading => {
                let bg = if pal.is_light() {
                    lerp_color(pal.primary_fill, pal.text_secondary, 0.32)
                } else {
                    lerp_color(pal.primary_fill, pal.panel, 0.24)
                };
                (bg, pal.border, pal.on_accent)
            }
            ControlState::Active => (pal.accent_pressed, pal.accent, pal.on_accent),
            ControlState::Hover => (pal.accent_hover, pal.focus_ring, pal.on_accent),
            ControlState::FocusVisible => (pal.primary_fill, pal.focus_ring, pal.on_accent),
            ControlState::Default => (pal.primary_fill, pal.accent, pal.on_accent),
        },
        ButtonVariant::Secondary => match state {
            ControlState::Disabled => (pal.disabled_bg, pal.disabled_border, pal.disabled_fg),
            ControlState::Loading => (pal.surface_elevated, pal.border, pal.text_secondary),
            ControlState::Active => (pal.selected_bg, pal.accent, pal.text_primary),
            ControlState::Hover => (
                pal.hover_bg,
                lerp_color(pal.border, pal.accent, 0.35),
                pal.text_primary,
            ),
            ControlState::FocusVisible => (pal.surface_elevated, pal.accent, pal.text_primary),
            ControlState::Default => (pal.surface_elevated, pal.border, pal.text_primary),
        },
        ButtonVariant::Ghost => match state {
            ControlState::Disabled => (Color32::TRANSPARENT, Color32::TRANSPARENT, pal.disabled_fg),
            ControlState::Loading => (pal.hover_bg, pal.border_subtle, pal.text_secondary),
            ControlState::Active => (pal.selected_bg, pal.accent, pal.text_primary),
            ControlState::Hover => (pal.hover_bg, pal.border_subtle, pal.text_primary),
            ControlState::FocusVisible => (Color32::TRANSPARENT, pal.accent, pal.text_primary),
            ControlState::Default => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                pal.text_secondary,
            ),
        },
        ButtonVariant::Danger => match state {
            ControlState::Disabled => (pal.disabled_bg, pal.disabled_border, pal.disabled_fg),
            ControlState::Loading => (
                alpha_over(
                    Color32::from_rgba_unmultiplied(
                        pal.error.r(),
                        pal.error.g(),
                        pal.error.b(),
                        20,
                    ),
                    pal.panel,
                ),
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 80),
                pal.error,
            ),
            ControlState::Active => {
                let solid = if pal.is_light() {
                    pal.error
                } else {
                    lerp_color(pal.error, Color32::from_rgb(24, 8, 12), 0.32)
                };
                (solid, pal.error, pal.on_accent)
            }
            ControlState::Hover => (
                alpha_over(
                    Color32::from_rgba_unmultiplied(
                        pal.error.r(),
                        pal.error.g(),
                        pal.error.b(),
                        34,
                    ),
                    pal.panel,
                ),
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 150),
                pal.error,
            ),
            ControlState::FocusVisible => (
                alpha_over(
                    Color32::from_rgba_unmultiplied(
                        pal.error.r(),
                        pal.error.g(),
                        pal.error.b(),
                        24,
                    ),
                    pal.panel,
                ),
                pal.error,
                pal.error,
            ),
            ControlState::Default => (
                alpha_over(
                    Color32::from_rgba_unmultiplied(
                        pal.error.r(),
                        pal.error.g(),
                        pal.error.b(),
                        24,
                    ),
                    pal.panel,
                ),
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 100),
                pal.error,
            ),
        },
    }
}

fn styled_action_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    variant: ButtonVariant,
    opts: ControlOptions,
) -> Response {
    let font = type_scale::body_medium();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
    let has_leading = icon.is_some() || opts.loading;
    let icon_w = if has_leading { 18.0 } else { 0.0 };
    let pad_x = if label.len() <= 2 && !has_leading {
        8.0
    } else {
        12.0
    };
    let min_w = if label.len() <= 2 && !has_leading {
        28.0
    } else {
        56.0
    };
    let w = (galley.size().x + icon_w + pad_x * 2.0).max(min_w);
    let h = 28.0;
    let interactive = opts.is_interactive(ui);
    let (rect, resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::new(w, h), Sense::click())
        })
        .inner;

    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);
    let (fill, border, fg) = button_colors(pal, variant, state);
    let draw_rect = if state == ControlState::Active {
        rect.shrink(0.5)
    } else {
        rect
    };

    let p = ui.painter();
    match (variant, state) {
        (ButtonVariant::Primary, ControlState::Disabled) => {
            p.rect_filled(draw_rect, radius::MD, fill);
        }
        (ButtonVariant::Primary, _) => {
            let lift = if state == ControlState::Active {
                0.5
            } else {
                1.6
            };
            paint_drop_shadow(p, draw_rect, radius::MD, lift);
            p.rect_filled(draw_rect, radius::MD, fill);
            let top_col = lerp_color(fill, Color32::WHITE, 0.05);
            let bot_col = lerp_color(fill, Color32::from_rgb(12, 24, 62), 0.18);
            p.add(rounded_gradient_shape(
                draw_rect.shrink(1.0),
                5.0,
                top_col,
                bot_col,
            ));
            if state != ControlState::Active {
                paint_top_bevel(p, draw_rect, 4.0, 56);
            }
        }
        (ButtonVariant::Secondary, ControlState::Disabled) => {
            p.rect_filled(draw_rect, radius::MD, fill);
        }
        (ButtonVariant::Secondary, _) => {
            let lift = if state == ControlState::Active {
                0.4
            } else {
                1.2
            };
            paint_drop_shadow(p, draw_rect, radius::MD, lift);
            p.rect_filled(draw_rect, radius::MD, fill);
            let top_col = pal.gradient_top(fill, 0.06);
            let bot_col = pal.gradient_bottom(fill, 0.16, 0.22);
            p.add(rounded_gradient_shape(
                draw_rect.shrink(1.0),
                5.0,
                top_col,
                bot_col,
            ));
            if state != ControlState::Active {
                paint_top_bevel(p, draw_rect, 4.0, if pal.is_light() { 140 } else { 26 });
            }
        }
        (ButtonVariant::Ghost | ButtonVariant::Danger, _) => {
            if fill != Color32::TRANSPARENT {
                p.rect_filled(draw_rect, radius::MD, fill);
            }
            if matches!(variant, ButtonVariant::Danger)
                && !matches!(state, ControlState::Disabled | ControlState::Active)
            {
                paint_top_bevel(p, draw_rect, 4.0, 22);
            }
        }
    }
    if border != Color32::TRANSPARENT {
        p.rect_stroke(
            draw_rect,
            radius::MD,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, radius::MD, pal);
    }

    let content_w = galley.size().x + icon_w;
    let start_x = draw_rect.center().x - content_w * 0.5;
    if state == ControlState::Loading {
        paint_loading_spinner(p, Pos2::new(start_x + 7.0, draw_rect.center().y), 12.0, fg);
    } else if let Some(ic) = icon {
        paint_icon(
            p,
            Pos2::new(start_x + 7.0, draw_rect.center().y),
            14.0,
            ic,
            fg,
        );
    }
    p.text(
        Pos2::new(start_x + icon_w, draw_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, interactive, label));
    resp
}

/// Compact 28x28 icon-only toolbar/panel button with clear 6-state styling and tooltip.
pub fn icon_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> Response {
    icon_button_toned(ui, pal, icon, active, None, tooltip)
}

/// Icon button with optional semantic active tint (e.g., green ONLY for active Play state).
pub fn icon_button_toned(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    active_tint: Option<Color32>,
    tooltip: &str,
) -> Response {
    icon_button_with_state(
        ui,
        pal,
        icon,
        active,
        active_tint,
        tooltip,
        ControlOptions::default(),
    )
}

/// Icon button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn icon_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    active_tint: Option<Color32>,
    tooltip: &str,
    opts: ControlOptions,
) -> Response {
    let interactive = opts.is_interactive(ui);
    let (rect, resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::splat(28.0), Sense::click())
        })
        .inner;
    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);

    let tint = active_tint.unwrap_or(pal.accent);
    let active_bg = if active_tint.is_some() {
        alpha_over(
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 30),
            pal.panel,
        )
    } else {
        pal.selected_bg
    };
    let (bg, stroke, fg) = match state {
        ControlState::Disabled => (
            if active {
                pal.disabled_bg
            } else {
                Color32::TRANSPARENT
            },
            if active {
                pal.disabled_border
            } else {
                Color32::TRANSPARENT
            },
            pal.disabled_fg,
        ),
        ControlState::Loading => (pal.surface_elevated, pal.border, pal.accent),
        ControlState::Active => (pal.selected_bg, pal.accent, pal.text_primary),
        ControlState::Hover => (
            if active {
                lerp_color(active_bg, pal.hover_bg, 0.35)
            } else {
                pal.hover_bg
            },
            if active { tint } else { pal.border_subtle },
            if active { tint } else { pal.text_primary },
        ),
        ControlState::FocusVisible => (
            if active {
                active_bg
            } else {
                Color32::TRANSPARENT
            },
            if active { tint } else { pal.accent },
            if active { tint } else { pal.text_primary },
        ),
        ControlState::Default => (
            if active {
                active_bg
            } else {
                Color32::TRANSPARENT
            },
            if active {
                Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 110)
            } else {
                Color32::TRANSPARENT
            },
            if active { tint } else { pal.text_secondary },
        ),
    };

    let draw_rect = if state == ControlState::Active {
        rect.shrink(0.5)
    } else {
        rect
    };
    let p = ui.painter();
    if bg != Color32::TRANSPARENT {
        p.rect_filled(draw_rect, radius::SM, bg);
    }
    if active && !matches!(state, ControlState::Disabled | ControlState::Loading) {
        paint_rounded_vertical_gradient(
            p,
            draw_rect.shrink(1.0),
            CornerRadius::same(3),
            pal.gradient_top(bg, 0.08),
            pal.gradient_bottom(bg, 0.12, 0.14),
        );
        if state != ControlState::Active {
            paint_top_bevel(p, draw_rect, 3.0, 32);
        }
    }
    if stroke != Color32::TRANSPARENT {
        p.rect_stroke(
            draw_rect,
            radius::SM,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
    }
    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, radius::SM, pal);
    }
    if state == ControlState::Loading {
        paint_loading_spinner(p, draw_rect.center(), 13.0, fg);
    } else {
        paint_icon(p, draw_rect.center(), 15.0, icon, fg);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Button, interactive, active, tooltip));
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// Mini 20x20 inline icon button (used inside Outliner rows for Eye/Lock toggles and Inspector resets).
pub fn mini_icon_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> Response {
    mini_icon_button_with_state(ui, pal, icon, active, tooltip, ControlOptions::default())
}

/// Mini 20x20 inline icon button with explicit 6-state control options.
pub fn mini_icon_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    tooltip: &str,
    opts: ControlOptions,
) -> Response {
    let interactive = opts.is_interactive(ui);
    let (rect, resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::splat(20.0), Sense::click())
        })
        .inner;
    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);

    let (bg, col) = match state {
        ControlState::Disabled => (Color32::TRANSPARENT, pal.disabled_fg),
        ControlState::Loading => (pal.surface_elevated, pal.accent),
        ControlState::Active => (pal.selected_bg, pal.accent),
        ControlState::Hover => (
            pal.hover_bg,
            if active { pal.accent } else { pal.text_primary },
        ),
        ControlState::FocusVisible => (
            Color32::TRANSPARENT,
            if active { pal.accent } else { pal.text_primary },
        ),
        ControlState::Default => (
            Color32::TRANSPARENT,
            if active { pal.accent } else { pal.text_muted },
        ),
    };
    let draw_rect = if state == ControlState::Active {
        rect.shrink(0.5)
    } else {
        rect
    };
    let p = ui.painter();
    if bg != Color32::TRANSPARENT {
        p.rect_filled(draw_rect, radius::SM, bg);
    }
    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, radius::SM, pal);
    }
    if state == ControlState::Loading {
        paint_loading_spinner(p, draw_rect.center(), 11.0, col);
    } else {
        paint_icon(p, draw_rect.center(), 13.0, icon, col);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Button, interactive, active, tooltip));
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// Clean smooth toggle switch (32x18) replacing cramped checkboxes in settings & module lists.
pub fn toggle_switch(ui: &mut Ui, pal: &AurexPalette, on: &mut bool) -> Response {
    toggle_switch_with_state(ui, pal, on, ControlOptions::default())
}

/// Toggle switch with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn toggle_switch_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    on: &mut bool,
    opts: ControlOptions,
) -> Response {
    let interactive = opts.is_interactive(ui);
    let (rect, mut resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::new(32.0, 18.0), Sense::click())
        })
        .inner;
    if interactive && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);

    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let base_track = lerp_color(pal.hover_bg, pal.primary_fill, t);
    let base_border = lerp_color(pal.border, pal.accent, t);
    let (track_col, border_col, thumb_col) = match state {
        ControlState::Disabled => (pal.disabled_bg, pal.disabled_border, pal.disabled_fg),
        ControlState::Loading => (
            lerp_color(base_track, pal.panel, 0.35),
            pal.border,
            pal.text_secondary,
        ),
        ControlState::Active => (
            lerp_color(pal.selected_bg, pal.accent_pressed, t),
            pal.accent,
            Color32::WHITE,
        ),
        ControlState::Hover => (
            lerp_color(base_track, pal.accent_hover, if *on { 0.45 } else { 0.16 }),
            lerp_color(base_border, pal.accent, 0.55),
            if pal.is_light() {
                Color32::WHITE
            } else {
                Color32::from_rgb(244, 247, 255)
            },
        ),
        ControlState::FocusVisible => (base_track, pal.accent, Color32::WHITE),
        ControlState::Default => (
            base_track,
            base_border,
            if pal.is_light() {
                Color32::WHITE
            } else {
                Color32::from_rgb(236, 240, 248)
            },
        ),
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), track_col);
    p.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );
    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, CornerRadius::same(9), pal);
    }

    if state == ControlState::Loading {
        paint_loading_spinner(p, rect.center(), 11.0, pal.accent);
    } else {
        let thumb_x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
        let thumb_c = Pos2::new(thumb_x, rect.center().y);
        if state != ControlState::Disabled {
            p.circle_filled(thumb_c + Vec2::new(0.0, 1.2), 6.2, pal.shadow_color(90));
        }
        let thumb_r = if state == ControlState::Active {
            5.6
        } else {
            6.0
        };
        p.circle_filled(thumb_c, thumb_r, thumb_col);
        if pal.is_light() || state == ControlState::Disabled {
            p.circle_stroke(thumb_c, thumb_r, Stroke::new(1.0, border_col));
        }
        if state != ControlState::Disabled {
            p.circle_filled(
                thumb_c + Vec2::new(-1.0, -1.5),
                2.5,
                Color32::from_rgba_unmultiplied(255, 255, 255, 175),
            );
        }
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, interactive, *on, ""));
    resp
}

/// Recessed search field (`#0C0D10`) with inline vector magnifying glass and clear button.
/// Always lays out left-to-right even when hosted inside a right-to-left toolbar row.
pub fn search_field(
    ui: &mut Ui,
    pal: &AurexPalette,
    query: &mut String,
    placeholder: &str,
    width: f32,
) -> Response {
    search_field_with_state(
        ui,
        pal,
        query,
        placeholder,
        width,
        ControlOptions::default(),
    )
}

/// Recessed search field with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn search_field_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    query: &mut String,
    placeholder: &str,
    width: f32,
    opts: ControlOptions,
) -> Response {
    let interactive = opts.is_interactive(ui);
    let inner_w = (width - 18.0).max(80.0);
    let mut changed_resp = None;
    let mut bg_slot = None;
    let mut icon_slot = None;

    let frame_resp = Frame::new()
        .fill(Color32::TRANSPARENT)
        .corner_radius(radius::MD)
        .stroke(Stroke::NONE)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            bg_slot = Some(ui.painter().add(egui::Shape::Noop));
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (ic_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    icon_slot = Some((ic_rect, ui.painter().add(egui::Shape::Noop)));

                    let text_w =
                        (inner_w - 20.0 - if query.is_empty() { 4.0 } else { 22.0 }).max(48.0);
                    let mut resp = ui
                        .add_enabled_ui(interactive, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(query)
                                    .frame(Frame::NONE)
                                    .text_color(if interactive {
                                        pal.text_primary
                                    } else {
                                        pal.disabled_fg
                                    })
                                    .hint_text(
                                        RichText::new(placeholder)
                                            .font(type_scale::secondary())
                                            .color(if interactive {
                                                pal.text_muted
                                            } else {
                                                pal.disabled_fg
                                            }),
                                    )
                                    .desired_width(text_w),
                            )
                        })
                        .inner;
                    if !query.is_empty()
                        && mini_icon_button_with_state(
                            ui,
                            pal,
                            Icon::X,
                            false,
                            "Clear search",
                            ControlOptions::enabled(interactive),
                        )
                        .clicked()
                    {
                        query.clear();
                        resp.mark_changed();
                    }
                    changed_resp = Some(resp);
                },
            );
        });

    let rect = frame_resp.response.rect;
    let resp = changed_resp.unwrap_or_else(|| ui.allocate_response(Vec2::ZERO, Sense::hover()));
    let state = resolve_control_state_inner(ui, &resp, opts, false);
    let any_hover = interactive && (resp.hovered() || frame_resp.response.hovered());
    let effective_state = if state == ControlState::Default && any_hover {
        ControlState::Hover
    } else {
        state
    };

    let (fill, border_col, icon_col) = match effective_state {
        ControlState::Disabled => (pal.disabled_bg, pal.disabled_border, pal.disabled_fg),
        ControlState::Loading => (
            lerp_color(pal.input_bg, pal.panel, 0.35),
            pal.border_subtle,
            pal.accent,
        ),
        ControlState::Active => (
            lerp_color(pal.input_bg, pal.selected_bg, 0.25),
            pal.accent,
            pal.accent,
        ),
        ControlState::FocusVisible => (pal.input_bg, pal.accent, pal.accent),
        ControlState::Hover => (
            pal.input_bg,
            lerp_color(pal.border, pal.accent, 0.45),
            pal.text_secondary,
        ),
        ControlState::Default => (pal.input_bg, pal.border, pal.text_muted),
    };

    let p = ui.painter();
    if let Some(slot) = bg_slot {
        p.set(slot, egui::Shape::rect_filled(rect, radius::MD, fill));
    }
    if effective_state == ControlState::Loading {
        if let Some((ic_rect, _)) = icon_slot {
            paint_loading_spinner(p, ic_rect.center(), 12.0, icon_col);
        }
    } else if let Some((ic_rect, slot)) = icon_slot {
        // Draw search vector icon cleanly in the reserved left icon slot.
        let r_circle = 4.2;
        let c = ic_rect.center() + Vec2::new(-1.2, -1.2);
        let stroke = Stroke::new(1.5, icon_col);
        p.set(slot, egui::Shape::circle_stroke(c, r_circle, stroke));
        p.line_segment(
            [
                c + Vec2::splat(r_circle * 0.72),
                ic_rect.center() + Vec2::new(5.2, 5.2),
            ],
            stroke,
        );
    }
    if effective_state != ControlState::Disabled {
        paint_recessed_well_overlay(p, rect);
    }
    p.rect_stroke(
        rect,
        radius::MD,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );
    if should_paint_focus_ring(ui, &resp, opts, effective_state) {
        paint_focus_ring(p, rect, radius::MD, pal);
    }
    resp
}

/// Recessed UE5-style segmented toolbar pill container for grouping related tool buttons.
pub fn toolbar_pill_group<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let resp = Frame::new()
        .fill(pal.input_bg)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(3, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                body(ui)
            })
            .inner
        });
    paint_recessed_well_overlay(ui.painter(), resp.response.rect);
    resp.inner
}

/// Left sidebar navigation row (Linear / JetBrains style: subtle `#293748` active fill + 2px `#648BF4` rail).
pub fn sidebar_nav_item(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    label: &str,
    badge: Option<&str>,
    active: bool,
) -> Response {
    sidebar_nav_item_with_state(
        ui,
        pal,
        icon,
        label,
        badge,
        active,
        ControlOptions::default(),
    )
}

/// Sidebar navigation row with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn sidebar_nav_item_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    label: &str,
    badge: Option<&str>,
    active: bool,
    opts: ControlOptions,
) -> Response {
    let w = ui.available_width().max(140.0);
    let interactive = opts.is_interactive(ui);
    let (rect, resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click())
        })
        .inner;

    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);

    let bg = match state {
        ControlState::Disabled => {
            if active {
                pal.disabled_bg
            } else {
                Color32::TRANSPARENT
            }
        }
        ControlState::Loading => pal.surface_elevated,
        ControlState::Active => pal.selected_bg,
        ControlState::Hover => {
            if active {
                lerp_color(pal.selected_bg, pal.hover_bg, 0.35)
            } else {
                pal.hover_bg
            }
        }
        ControlState::FocusVisible | ControlState::Default => {
            if active {
                pal.selected_bg
            } else {
                Color32::TRANSPARENT
            }
        }
    };

    let draw_rect = if state == ControlState::Active {
        rect.shrink(0.5)
    } else {
        rect
    };
    let p = ui.painter();
    if bg != Color32::TRANSPARENT {
        p.rect_filled(draw_rect, radius::MD, bg);
    }

    if active && !matches!(state, ControlState::Disabled | ControlState::Loading) {
        paint_rounded_vertical_gradient(
            p,
            draw_rect.shrink(1.0),
            CornerRadius::same(5),
            pal.gradient_top(bg, 0.08),
            pal.gradient_bottom(bg, 0.14, 0.16),
        );
        if state != ControlState::Active {
            paint_top_bevel(p, draw_rect, 4.0, 30);
        }
        p.rect_stroke(
            draw_rect,
            radius::MD,
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 88),
            ),
            egui::StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(
            Pos2::new(draw_rect.left() + 1.5, draw_rect.top() + 5.0),
            Vec2::new(3.0, draw_rect.height() - 10.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), pal.accent);
    } else if state == ControlState::Hover {
        paint_top_bevel(p, draw_rect, 4.0, 18);
    } else if state == ControlState::Active {
        p.rect_stroke(
            draw_rect,
            radius::MD,
            Stroke::new(1.0, pal.accent),
            egui::StrokeKind::Inside,
        );
    }

    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, radius::MD, pal);
    }

    let (ic_col, txt_col, badge_col) = match state {
        ControlState::Disabled => (pal.disabled_fg, pal.disabled_fg, pal.disabled_fg),
        ControlState::Loading => (pal.accent, pal.text_secondary, pal.text_muted),
        ControlState::Active | ControlState::Hover | ControlState::FocusVisible => (
            if active { pal.accent } else { pal.text_primary },
            pal.text_primary,
            pal.text_muted,
        ),
        ControlState::Default => (
            if active {
                pal.accent
            } else {
                pal.text_secondary
            },
            if active {
                pal.text_primary
            } else {
                pal.text_secondary
            },
            pal.text_muted,
        ),
    };

    let ic_pos = Pos2::new(draw_rect.left() + 18.0, draw_rect.center().y);
    if state == ControlState::Loading {
        paint_loading_spinner(p, ic_pos, 13.0, ic_col);
    } else {
        paint_icon(p, ic_pos, 15.0, icon, ic_col);
    }
    p.text(
        Pos2::new(draw_rect.left() + 34.0, draw_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if active {
            type_scale::body_medium()
        } else {
            type_scale::body()
        },
        txt_col,
    );

    if let Some(b) = badge {
        p.text(
            Pos2::new(draw_rect.right() - 10.0, draw_rect.center().y),
            Align2::RIGHT_CENTER,
            b,
            type_scale::technical(),
            badge_col,
        );
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Button, interactive, active, label));
    resp
}

/// Clean bottom-underlined tab button (JetBrains / Unreal / Figma tab standard).
pub fn tab_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    active: bool,
) -> Response {
    tab_button_with_state(ui, pal, icon, label, active, ControlOptions::default())
}

/// Tab button with explicit 6-state control options (`disabled`, `loading`, `focus-visible`).
pub fn tab_button_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    opts: ControlOptions,
) -> Response {
    let font = if active {
        type_scale::secondary_medium()
    } else {
        type_scale::secondary()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
    let has_leading = icon.is_some() || opts.loading;
    let ic_w = if has_leading { 15.0 } else { 0.0 };
    let w = galley.size().x + ic_w + 12.0;
    let interactive = opts.is_interactive(ui);
    let (rect, resp) = ui
        .add_enabled_ui(interactive, |ui| {
            ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click())
        })
        .inner;

    let state = resolve_control_state(ui, &resp, opts);
    apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);
    let draw_rect = if state == ControlState::Active {
        rect.shrink(0.5)
    } else {
        rect
    };

    let p = ui.painter();
    match state {
        ControlState::Active => {
            p.rect_filled(draw_rect, radius::SM, pal.selected_bg);
        }
        ControlState::Hover if !active => {
            p.rect_filled(draw_rect, radius::SM, pal.hover_bg);
        }
        ControlState::Loading => {
            p.rect_filled(draw_rect, radius::SM, pal.surface_elevated);
        }
        _ => {}
    }

    if active {
        let underline_col = if state == ControlState::Disabled {
            pal.disabled_border
        } else {
            pal.accent
        };
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(draw_rect.left() + 4.0, draw_rect.bottom() - 2.0),
                Vec2::new((draw_rect.width() - 8.0).max(2.0), 2.0),
            ),
            CornerRadius::same(1),
            underline_col,
        );
    }
    if should_paint_focus_ring(ui, &resp, opts, state) {
        paint_focus_ring(p, rect, radius::SM, pal);
    }

    let fg = match state {
        ControlState::Disabled => pal.disabled_fg,
        ControlState::Loading => pal.text_secondary,
        ControlState::Active | ControlState::Hover | ControlState::FocusVisible => pal.text_primary,
        ControlState::Default => {
            if active {
                pal.text_primary
            } else {
                pal.text_secondary
            }
        }
    };
    let start_x = draw_rect.left() + 6.0;
    if state == ControlState::Loading {
        paint_loading_spinner(
            p,
            Pos2::new(start_x + 6.0, draw_rect.center().y),
            11.0,
            pal.accent,
        );
    } else if let Some(ic) = icon {
        paint_icon(
            p,
            Pos2::new(start_x + 6.0, draw_rect.center().y),
            13.0,
            ic,
            if active && state != ControlState::Disabled {
                pal.accent
            } else {
                fg
            },
        );
    }
    p.text(
        Pos2::new(start_x + ic_w, draw_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    resp.widget_info(|| WidgetInfo::selected(Role::Tab, interactive, active, label));
    resp
}

/// Restraint-first semantic badge (low-saturation tint, crisp 11.5px label).
pub fn semantic_badge(ui: &mut Ui, pal: &AurexPalette, label: &str, tone: SemanticTone) {
    let font = type_scale::secondary_medium();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), tone.fg(pal));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 12.0, 20.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, radius::SM, tone.bg(pal));
    p.rect_stroke(
        rect,
        radius::SM,
        Stroke::new(1.0, tone.border(pal)),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        tone.fg(pal),
    );
}

/// Subtle neutral surface container with tactile elevation shadow and machined top bevel.
pub fn surface_panel<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    title: Option<&str>,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut grad_slot = None;
    let resp = Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: pal.shadow_color(88),
        })
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            grad_slot = Some(ui.painter().add(egui::Shape::Noop));
            ui.set_min_width(ui.available_width());
            if let Some(t) = title {
                ui.label(
                    RichText::new(t)
                        .font(type_scale::panel_title())
                        .color(pal.text_primary),
                );
                ui.add_space(space::SM);
            }
            body(ui)
        });
    if let Some(slot) = grad_slot {
        paint_frame_gradient(
            ui.painter(),
            slot,
            resp.response.rect.shrink(1.0),
            5.0,
            lerp_color(pal.surface_elevated, pal.panel, 0.45),
            pal.gradient_bottom(pal.panel, 0.15, 0.20),
        );
    }
    paint_top_bevel(ui.painter(), resp.response.rect, 5.0, 26);
    resp.inner
}

/// Clean collapsible Inspector / Workspace section with vector icon, chevron, optional enable toggle,
/// tactile brushed header bar, and soft elevation shadow.
#[allow(clippy::too_many_arguments)]
pub fn panel_section(
    ui: &mut Ui,
    pal: &AurexPalette,
    id_salt: &str,
    icon: Icon,
    title: &str,
    default_open: bool,
    enabled: Option<&mut bool>,
    body: impl FnOnce(&mut Ui),
) {
    let state_id = ui.make_persistent_id(id_salt).with("sec_open");
    let mut is_open = ui
        .ctx()
        .memory(|m| m.data.get_temp::<bool>(state_id).unwrap_or(default_open));

    let outer_w = ui.available_width().min(ui.max_rect().width()).max(160.0);
    Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 9,
            spread: 0,
            color: pal.shadow_color(72),
        })
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(outer_w);
            ui.set_max_width(outer_w);
            // Header strip with smooth vertical studio bevel and full interactive state feedback
            let (h_rect, h_resp) = ui.allocate_exact_size(Vec2::new(outer_w, 30.0), Sense::click());
            let h_state = resolve_control_state(ui, &h_resp, ControlOptions::default());
            apply_control_cursor(ui, &h_resp, h_state, CursorIcon::PointingHand);
            let p = ui.painter();
            let h_bg = match h_state {
                ControlState::Disabled => pal.disabled_bg,
                ControlState::Active => pal.selected_bg,
                ControlState::Hover => pal.hover_bg,
                ControlState::FocusVisible | ControlState::Default | ControlState::Loading => {
                    pal.surface_elevated
                }
            };
            let hdr_cr = if is_open {
                CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                }
            } else {
                radius::MD
            };
            let hdr_inner_cr = if is_open {
                CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 0,
                    se: 0,
                }
            } else {
                CornerRadius::same(5)
            };
            p.rect_filled(h_rect, hdr_cr, h_bg);
            paint_rounded_vertical_gradient(
                p,
                h_rect.shrink(1.0),
                hdr_inner_cr,
                pal.gradient_top(h_bg, 0.05),
                pal.gradient_bottom(h_bg, 0.14, 0.20),
            );
            if h_state != ControlState::Active {
                paint_top_bevel(p, h_rect, 4.0, 24);
            }
            if should_paint_focus_ring(ui, &h_resp, ControlOptions::default(), h_state) {
                paint_focus_ring(p, h_rect, hdr_cr, pal);
            }
            let hdr_fg = if h_state == ControlState::Disabled {
                pal.disabled_fg
            } else {
                pal.text_primary
            };
            paint_icon(
                p,
                Pos2::new(h_rect.left() + 14.0, h_rect.center().y),
                12.0,
                if is_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                if h_state == ControlState::Disabled {
                    pal.disabled_fg
                } else {
                    pal.text_muted
                },
            );
            paint_icon(
                p,
                Pos2::new(h_rect.left() + 30.0, h_rect.center().y),
                14.0,
                icon,
                if h_state == ControlState::Disabled {
                    pal.disabled_fg
                } else {
                    pal.text_secondary
                },
            );
            p.text(
                Pos2::new(h_rect.left() + 44.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                title,
                type_scale::panel_title(),
                hdr_fg,
            );
            if h_resp.clicked() {
                is_open = !is_open;
                ui.ctx()
                    .memory_mut(|m| m.data.insert_temp(state_id, is_open));
            }

            if let Some(en) = enabled {
                let sw_rect = Rect::from_min_size(
                    Pos2::new(h_rect.right() - 42.0, h_rect.center().y - 9.0),
                    Vec2::new(32.0, 18.0),
                );
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sw_rect));
                toggle_switch(&mut child, pal, en);
            }

            if is_open {
                let sep_y = h_rect.bottom();
                ui.painter().line_segment(
                    [
                        Pos2::new(h_rect.left(), sep_y),
                        Pos2::new(h_rect.right(), sep_y),
                    ],
                    Stroke::new(1.0, pal.border_subtle),
                );
                // Soft cast shadow from header strip onto card body
                paint_vertical_gradient(
                    ui.painter(),
                    Rect::from_min_size(
                        Pos2::new(h_rect.left() + 1.0, sep_y + 1.0),
                        Vec2::new((h_rect.width() - 2.0).max(1.0), 4.0),
                    ),
                    pal.shadow_color(56),
                    Color32::TRANSPARENT,
                );
                Frame::new()
                    .inner_margin(Margin::symmetric(10, 10))
                    .show(ui, |ui| {
                        body(ui);
                    });
            }
        });
}

/// Aligned 2-column Property Grid row (`label` on left, control on right).
pub fn property_row<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    label: &str,
    label_width: f32,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let label_col = if ui.is_enabled() {
        pal.text_secondary
    } else {
        pal.disabled_fg
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(
            Vec2::new(label_width, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(label_width);
                ui.label(
                    RichText::new(label)
                        .font(type_scale::secondary())
                        .color(label_col),
                );
            },
        );
        control(ui)
    })
    .inner
}

fn suppress_inner_drag_chrome(ui: &mut Ui, pal: &AurexPalette, interactive: bool) {
    let fg = if interactive {
        pal.text_primary
    } else {
        pal.disabled_fg
    };
    let w_vis = &mut ui.visuals_mut().widgets;
    w_vis.noninteractive.fg_stroke = Stroke::new(1.0, fg);
    w_vis.inactive.bg_fill = Color32::TRANSPARENT;
    w_vis.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w_vis.inactive.bg_stroke = Stroke::NONE;
    w_vis.inactive.fg_stroke = Stroke::new(1.0, fg);
    w_vis.hovered.bg_fill = Color32::TRANSPARENT;
    w_vis.hovered.weak_bg_fill = Color32::TRANSPARENT;
    w_vis.hovered.bg_stroke = Stroke::NONE;
    w_vis.hovered.fg_stroke = Stroke::new(1.0, fg);
    w_vis.active.bg_fill = Color32::TRANSPARENT;
    w_vis.active.weak_bg_fill = Color32::TRANSPARENT;
    w_vis.active.bg_stroke = Stroke::NONE;
    w_vis.active.fg_stroke = Stroke::new(1.0, fg);
}

fn paint_drag_well(
    ui: &mut Ui,
    pal: &AurexPalette,
    margin: Margin,
    opts: ControlOptions,
    body: impl FnOnce(&mut Ui) -> Response,
) -> (Rect, Response, ControlState) {
    let interactive = opts.is_interactive(ui);
    let mut bg_slot = None;
    let frame_resp = Frame::new()
        .fill(Color32::TRANSPARENT)
        .corner_radius(radius::SM)
        .stroke(Stroke::NONE)
        .inner_margin(margin)
        .show(ui, |ui| {
            bg_slot = Some(ui.painter().add(egui::Shape::Noop));
            suppress_inner_drag_chrome(ui, pal, interactive);
            ui.add_enabled_ui(interactive, body).inner
        });

    let rect = frame_resp.response.rect;
    let inner_resp = frame_resp.inner;
    let mut state = resolve_control_state_inner(ui, &inner_resp, opts, false);
    if state == ControlState::Default && interactive && frame_resp.response.hovered() {
        state = ControlState::Hover;
    }

    let (fill, border_col) = match state {
        ControlState::Disabled => (pal.disabled_bg, pal.disabled_border),
        ControlState::Loading => (lerp_color(pal.input_bg, pal.panel, 0.35), pal.border_subtle),
        ControlState::Active => (lerp_color(pal.input_bg, pal.selected_bg, 0.30), pal.accent),
        ControlState::FocusVisible => (pal.input_bg, pal.accent),
        ControlState::Hover => (pal.input_bg, lerp_color(pal.border, pal.accent, 0.45)),
        ControlState::Default => (pal.input_bg, pal.border_subtle),
    };

    let p = ui.painter();
    if let Some(slot) = bg_slot {
        p.set(slot, egui::Shape::rect_filled(rect, radius::SM, fill));
    }
    if state != ControlState::Disabled {
        paint_recessed_well_overlay(p, rect);
    }
    p.rect_stroke(
        rect,
        radius::SM,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );
    if should_paint_focus_ring(ui, &inner_resp, opts, state) {
        paint_focus_ring(p, rect, radius::SM, pal);
    }
    if state == ControlState::Loading {
        paint_loading_spinner(
            p,
            Pos2::new(rect.right() - 9.0, rect.center().y),
            10.0,
            pal.accent,
        );
    }
    (rect, inner_resp, state)
}

/// Unreal Engine 5-style XYZ vector row: single recessed `#0C0D10` numeric pills with
/// flush 3px left color stripes and zero double-bordered DragValue chrome.
pub fn vec3_input(
    ui: &mut Ui,
    pal: &AurexPalette,
    label: &str,
    values: &mut [f32; 3],
    speed: f32,
    reset_val: [f32; 3],
) -> bool {
    vec3_input_with_state(
        ui,
        pal,
        label,
        values,
        speed,
        reset_val,
        ControlOptions::default(),
    )
}

/// Unreal Engine 5-style XYZ vector row with explicit 6-state control options.
pub fn vec3_input_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    label: &str,
    values: &mut [f32; 3],
    speed: f32,
    reset_val: [f32; 3],
    opts: ControlOptions,
) -> bool {
    let interactive = opts.is_interactive(ui);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(48.0, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(48.0);
                ui.label(RichText::new(label).font(type_scale::secondary()).color(
                    if interactive {
                        pal.text_secondary
                    } else {
                        pal.disabled_fg
                    },
                ));
            },
        );

        let avail = (ui.available_width() - 24.0).max(96.0);
        let field_w = ((avail - 8.0) / 3.0).floor().max(34.0);

        for (idx, (axis_lbl, axis_col)) in [("X", pal.axis_x), ("Y", pal.axis_y), ("Z", pal.axis_z)]
            .iter()
            .enumerate()
        {
            let (r, inner_resp, state) = paint_drag_well(
                ui,
                pal,
                Margin {
                    left: 17,
                    right: if opts.loading { 16 } else { 3 },
                    top: 2,
                    bottom: 2,
                },
                opts,
                |ui| {
                    let inner_dw = (field_w - if opts.loading { 35.0 } else { 22.0 }).max(18.0);
                    ui.set_width(inner_dw);
                    ui.set_max_width(inner_dw);
                    ui.spacing_mut().interact_size.x = 16.0;
                    ui.add(
                        egui::DragValue::new(&mut values[idx])
                            .speed(speed)
                            .fixed_decimals(2),
                    )
                },
            );
            if inner_resp.changed() {
                changed = true;
            }
            // UE5 colored X/Y/Z axis cap badge (dimmed when disabled).
            let cap = Rect::from_min_size(
                Pos2::new(r.left() + 1.0, r.top() + 1.0),
                Vec2::new(14.0, (r.height() - 2.0).max(12.0)),
            );
            let cap_cr = CornerRadius {
                nw: 3,
                sw: 3,
                ne: 0,
                se: 0,
            };
            let cap_col = if state == ControlState::Disabled {
                lerp_color(*axis_col, pal.disabled_bg, 0.55)
            } else {
                *axis_col
            };
            ui.painter().rect_filled(cap, cap_cr, cap_col);
            if state != ControlState::Disabled {
                paint_rounded_vertical_gradient(
                    ui.painter(),
                    cap,
                    cap_cr,
                    lerp_color(cap_col, Color32::WHITE, 0.14),
                    lerp_color(cap_col, Color32::BLACK, 0.18),
                );
            }
            ui.painter().text(
                cap.center(),
                Align2::CENTER_CENTER,
                *axis_lbl,
                egui::FontId::new(10.0, type_scale::semibold_family()),
                if state == ControlState::Disabled {
                    pal.disabled_fg
                } else {
                    Color32::WHITE
                },
            );
        }

        if mini_icon_button_with_state(
            ui,
            pal,
            Icon::RefreshCw,
            false,
            "Reset to default",
            ControlOptions::enabled(interactive),
        )
        .clicked()
        {
            *values = reset_val;
            changed = true;
        }
    });
    changed
}

/// Clean single-border recessed numeric input pill for Inspector scalar properties.
pub fn scalar_drag_f64(ui: &mut Ui, pal: &AurexPalette, val: &mut f64, speed: f64) -> bool {
    scalar_drag_f64_with_state(ui, pal, val, speed, ControlOptions::default())
}

/// Scalar `f64` drag input with explicit 6-state control options.
pub fn scalar_drag_f64_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    val: &mut f64,
    speed: f64,
    opts: ControlOptions,
) -> bool {
    let right_pad = if opts.loading { 18 } else { 6 };
    let (_, resp, _) = paint_drag_well(
        ui,
        pal,
        Margin {
            left: 6,
            right: right_pad,
            top: 2,
            bottom: 2,
        },
        opts,
        |ui| {
            ui.set_min_width(72.0);
            ui.add(egui::DragValue::new(val).speed(speed).fixed_decimals(2))
        },
    );
    resp.changed()
}

/// Clean single-border recessed integer input pill for Inspector properties.
pub fn scalar_drag_i64(ui: &mut Ui, pal: &AurexPalette, val: &mut i64) -> bool {
    scalar_drag_i64_with_state(ui, pal, val, ControlOptions::default())
}

/// Scalar `i64` drag input with explicit 6-state control options.
pub fn scalar_drag_i64_with_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    val: &mut i64,
    opts: ControlOptions,
) -> bool {
    let right_pad = if opts.loading { 18 } else { 6 };
    let (_, resp, _) = paint_drag_well(
        ui,
        pal,
        Margin {
            left: 6,
            right: right_pad,
            top: 2,
            bottom: 2,
        },
        opts,
        |ui| {
            ui.set_min_width(72.0);
            ui.add(egui::DragValue::new(val))
        },
    );
    resp.changed()
}

/// Slim 4px progress / utilization bar.
pub fn progress_bar(ui: &mut Ui, pal: &AurexPalette, fraction: f32, fill_color: Color32) {
    let w = ui.available_width().clamp(48.0, 240.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 5.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), pal.input_bg);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.005 {
        p.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, rect.height())),
            CornerRadius::same(2),
            fill_color,
        );
    }
}

/// Clickable path breadcrumb bar with `Icon::ChevronRight` separators.
pub fn breadcrumb_bar(ui: &mut Ui, pal: &AurexPalette, segments: &[&str]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (idx, seg) in segments.iter().enumerate() {
            if idx > 0 {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                paint_icon(
                    ui.painter(),
                    r.center(),
                    11.0,
                    Icon::ChevronRight,
                    pal.text_muted,
                );
            }
            let is_last = idx + 1 == segments.len();
            let interactive = ui.is_enabled();
            let text = RichText::new(*seg)
                .font(if is_last {
                    type_scale::secondary_medium()
                } else {
                    type_scale::secondary()
                })
                .color(if !interactive {
                    pal.disabled_fg
                } else if is_last {
                    pal.text_primary
                } else {
                    pal.text_secondary
                });
            let resp = ui.add(egui::Button::new(text).frame(false));
            let state = resolve_control_state(ui, &resp, ControlOptions::default());
            apply_control_cursor(ui, &resp, state, CursorIcon::PointingHand);
            if state == ControlState::Active {
                ui.painter().rect_filled(
                    resp.rect.expand2(Vec2::new(3.0, 1.0)),
                    radius::SM,
                    pal.selected_bg,
                );
            } else if state == ControlState::Hover {
                ui.painter().rect_filled(
                    resp.rect.expand2(Vec2::new(3.0, 1.0)),
                    radius::SM,
                    pal.hover_bg,
                );
            }
            if should_paint_focus_ring(ui, &resp, ControlOptions::default(), state) {
                paint_focus_ring(
                    ui.painter(),
                    resp.rect.expand2(Vec2::new(3.0, 1.0)),
                    radius::SM,
                    pal,
                );
            }
            if resp.clicked() {
                clicked = Some(idx);
            }
        }
    });
    clicked
}

/// Centered professional Empty State component.
pub fn empty_state(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    cta_label: Option<&str>,
) -> bool {
    let mut cta_clicked = false;
    Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::LG)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(28, 32))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                let (c_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter()
                    .circle_filled(c_rect.center(), 22.0, pal.surface_elevated);
                ui.painter()
                    .circle_stroke(c_rect.center(), 22.0, Stroke::new(1.0, pal.border));
                paint_icon(
                    ui.painter(),
                    c_rect.center(),
                    20.0,
                    icon,
                    pal.text_secondary,
                );

                ui.add_space(space::MD);
                ui.label(
                    RichText::new(title)
                        .font(type_scale::section_title())
                        .color(pal.text_primary),
                );
                ui.add_space(space::XS);
                ui.label(
                    RichText::new(subtitle)
                        .font(type_scale::body())
                        .color(pal.text_secondary),
                );
                if let Some(lbl) = cta_label {
                    ui.add_space(space::LG);
                    if primary_button(ui, pal, Some(Icon::Plus), lbl).clicked() {
                        cta_clicked = true;
                    }
                }
            });
        });
    cta_clicked
}

/// Smooth cubic Bezier node wire with subtle directional shading.
pub fn paint_bezier_wire(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    color: Color32,
    selected: bool,
) {
    let dx = ((to.x - from.x).abs() * 0.48).max(40.0);
    let c1 = Pos2::new(from.x + dx, from.y);
    let c2 = Pos2::new(to.x - dx, to.y);
    let mut pts = Vec::with_capacity(25);
    for i in 0..=24 {
        let t = i as f32 / 24.0;
        let u = 1.0 - t;
        let p = from.to_vec2() * (u * u * u)
            + c1.to_vec2() * (3.0 * u * u * t)
            + c2.to_vec2() * (3.0 * u * t * t)
            + to.to_vec2() * (t * t * t);
        pts.push(p.to_pos2());
    }
    let shadow_pts: Vec<Pos2> = pts.iter().map(|p| *p + Vec2::new(0.0, 2.2)).collect();
    let wire_shadow_col = if matches!(painter.ctx().theme(), egui::Theme::Light) {
        Color32::from_rgba_unmultiplied(15, 23, 42, 34)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    };
    painter.add(egui::Shape::line(
        shadow_pts,
        Stroke::new(if selected { 4.2 } else { 3.2 }, wire_shadow_col),
    ));
    let width = if selected { 2.5 } else { 1.9 };
    painter.add(egui::Shape::line(pts, Stroke::new(width, color)));
}

/// Clean Blender/Unreal-style 3D viewport orientation gizmo (replaces glossy orbs).
pub fn paint_orientation_gizmo(
    painter: &egui::Painter,
    center: Pos2,
    radius_px: f32,
    yaw: f32,
    pitch: f32,
    pal: &AurexPalette,
) {
    painter.circle_filled(
        center + Vec2::new(0.0, 2.5),
        radius_px + 4.0,
        pal.shadow_color(96),
    );
    painter.circle_filled(
        center,
        radius_px + 3.0,
        Color32::from_rgba_unmultiplied(pal.sidebar.r(), pal.sidebar.g(), pal.sidebar.b(), 230),
    );
    painter.circle_filled(
        center - Vec2::new(radius_px * 0.18, radius_px * 0.22),
        radius_px * 0.78,
        Color32::from_rgba_unmultiplied(255, 255, 255, 10),
    );
    painter.circle_stroke(center, radius_px + 3.0, Stroke::new(1.0, pal.border));

    let cy = yaw.cos();
    let sy = yaw.sin();
    let cp = pitch.cos();
    let sp = pitch.sin();

    let project = |vx: f32, vy: f32, vz: f32| -> (Pos2, f32) {
        let rx = vx * cy - vz * sy;
        let rz = vx * sy + vz * cy;
        let ry = vy * cp - rz * sp;
        let depth = vy * sp + rz * cp;
        let r = radius_px * 0.72;
        (Pos2::new(center.x + rx * r, center.y - ry * r), depth)
    };

    let mut axes = [
        ("X", pal.axis_x, project(1.0, 0.0, 0.0)),
        ("Y", pal.axis_y, project(0.0, 1.0, 0.0)),
        ("Z", pal.axis_z, project(0.0, 0.0, 1.0)),
    ];
    axes.sort_by(|a, b| a.2.1.total_cmp(&b.2.1));

    for (label, col, (tip, _)) in axes {
        painter.line_segment([center, tip], Stroke::new(1.6, col));
        painter.circle_filled(tip, 6.5, col);
        painter.text(
            tip,
            Align2::CENTER_CENTER,
            label,
            type_scale::technical(),
            Color32::WHITE,
        );
    }
}

/// Subtle vertical toolbar divider line.
pub fn toolbar_divider(ui: &mut Ui, pal: &AurexPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 20.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.center().x, rect.top() + 2.0),
            Pos2::new(rect.center().x, rect.bottom() - 2.0),
        ],
        Stroke::new(1.0, pal.border),
    );
}

/// Draws a restrained vertical progress/meter column (used in Audio / Profiler).
pub fn meter_bar(ui: &mut Ui, pal: &AurexPalette, label: &str, fraction: f32, col: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 5.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(2), pal.input_bg);
        let f = fraction.clamp(0.0, 1.0);
        if f > 0.01 {
            p.rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, rect.height())),
                CornerRadius::same(2),
                col,
            );
        }
        ui.label(
            RichText::new(label)
                .font(type_scale::technical())
                .color(pal.text_secondary),
        );
    });
}

/// Returns a deterministic short hex ID for technical display.
#[must_use]
pub fn id_short(id: Id) -> String {
    format!("{:08x}", id.value() as u32)
}
