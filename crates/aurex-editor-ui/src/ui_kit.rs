#![forbid(unsafe_code)]

//! Reusable Dorex Engine professional UI component library.
//! Built strictly on the neutral studio palette (`#101114`..`#202228`),
//! ONE primary accent (`#648BF4`), Inter + JetBrains Mono typography,
//! and cohesive 1.5px vector icons.

use crate::icons::{Icon, paint_icon};
use crate::theme::{AurexPalette, radius, space, type_scale};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, Ui, Vec2,
};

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
            Self::Accent => pal.accent,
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

/// Primary action button (`#648BF4` accent fill, crisp white text). Use sparingly for the single primary CTA.
pub fn primary_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Primary)
}

/// Secondary neutral button (`#202228` elevated fill, `#2B2E35` border).
pub fn secondary_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Secondary)
}

/// Low-emphasis ghost button (transparent idle, `#292C33` hover).
pub fn ghost_button(ui: &mut Ui, pal: &AurexPalette, icon: Option<Icon>, label: &str) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Ghost)
}

/// Destructive semantic button (only for Delete / Reset confirmation actions).
pub fn danger_button(ui: &mut Ui, pal: &AurexPalette, icon: Option<Icon>, label: &str) -> Response {
    styled_action_button(ui, pal, icon, label, ButtonVariant::Danger)
}

#[derive(Clone, Copy)]
enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

fn styled_action_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Option<Icon>,
    label: &str,
    variant: ButtonVariant,
) -> Response {
    let font = type_scale::body_medium();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let pad_x = if label.len() <= 2 && icon.is_none() {
        8.0
    } else {
        12.0
    };
    let min_w = if label.len() <= 2 && icon.is_none() {
        28.0
    } else {
        56.0
    };
    let w = (galley.size().x + icon_w + pad_x * 2.0).max(min_w);
    let h = 28.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let (fill, border, fg) = match variant {
        ButtonVariant::Primary => {
            let bg = if resp.is_pointer_button_down_on() {
                pal.accent_pressed
            } else if resp.hovered() {
                pal.accent_hover
            } else {
                pal.accent
            };
            (bg, bg, pal.on_accent)
        }
        ButtonVariant::Secondary => {
            let bg = if resp.is_pointer_button_down_on() {
                pal.selected_bg
            } else if resp.hovered() {
                pal.hover_bg
            } else {
                pal.surface_elevated
            };
            (bg, pal.border, pal.text_primary)
        }
        ButtonVariant::Ghost => {
            let bg = if resp.is_pointer_button_down_on() {
                pal.selected_bg
            } else if resp.hovered() {
                pal.hover_bg
            } else {
                Color32::TRANSPARENT
            };
            let fg = if resp.hovered() {
                pal.text_primary
            } else {
                pal.text_secondary
            };
            (bg, Color32::TRANSPARENT, fg)
        }
        ButtonVariant::Danger => {
            let bg = if resp.hovered() {
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 44)
            } else {
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 24)
            };
            let stroke =
                Color32::from_rgba_unmultiplied(pal.error.r(), pal.error.g(), pal.error.b(), 100);
            (bg, stroke, pal.error)
        }
    };

    let p = ui.painter();
    p.rect_filled(rect, radius::MD, fill);
    if matches!(variant, ButtonVariant::Primary) {
        // Subtle 1px top specular lip (UE5 / studio tactile depth, zero loud gradients).
        p.line_segment(
            [
                Pos2::new(rect.left() + 4.0, rect.top() + 1.0),
                Pos2::new(rect.right() - 4.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
        );
    }
    if border != Color32::TRANSPARENT {
        p.rect_stroke(
            rect,
            radius::MD,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }

    let content_w = galley.size().x + icon_w;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        paint_icon(p, Pos2::new(start_x + 7.0, rect.center().y), 14.0, ic, fg);
    }
    p.text(
        Pos2::new(start_x + icon_w, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    resp
}

/// Compact 28x28 icon-only toolbar/panel button with clear active/hover states and tooltip.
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
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let tint = active_tint.unwrap_or(pal.accent);
    let bg = if active {
        if active_tint.is_some() {
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 30)
        } else {
            pal.selected_bg
        }
    } else if resp.hovered() {
        pal.hover_bg
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if active {
        Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 110)
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        tint
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };

    let p = ui.painter();
    p.rect_filled(rect, radius::SM, bg);
    if stroke != Color32::TRANSPARENT {
        p.rect_stroke(
            rect,
            radius::SM,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
    }
    paint_icon(p, rect.center(), 15.0, icon, fg);
    resp.on_hover_text(tooltip)
}

/// Mini 20x20 inline icon button (used inside Outliner rows for Eye/Lock toggles and Inspector resets).
pub fn mini_icon_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, radius::SM, pal.hover_bg);
    }
    let col = if active {
        pal.accent
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_muted
    };
    paint_icon(ui.painter(), rect.center(), 13.0, icon, col);
    resp.on_hover_text(tooltip)
}

/// Clean smooth toggle switch (32x18) replacing cramped checkboxes in settings & module lists.
pub fn toggle_switch(ui: &mut Ui, pal: &AurexPalette, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(32.0, 18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let track_col = lerp_color(pal.hover_bg, pal.accent, t);
    let border_col = lerp_color(pal.border, pal.accent, t);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), track_col);
    p.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );
    let thumb_x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
    p.circle_filled(Pos2::new(thumb_x, rect.center().y), 6.0, Color32::WHITE);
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
    let inner_w = (width - 18.0).max(80.0);
    let mut changed_resp = None;
    Frame::new()
        .fill(pal.input_bg)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (ic_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    paint_icon(
                        ui.painter(),
                        ic_rect.center(),
                        13.5,
                        Icon::Search,
                        pal.text_muted,
                    );

                    let text_w =
                        (inner_w - 20.0 - if query.is_empty() { 4.0 } else { 22.0 }).max(48.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(query)
                            .frame(Frame::NONE)
                            .hint_text(
                                RichText::new(placeholder)
                                    .font(type_scale::secondary())
                                    .color(pal.text_muted),
                            )
                            .desired_width(text_w),
                    );
                    if !query.is_empty()
                        && mini_icon_button(ui, pal, Icon::X, false, "Clear search").clicked()
                    {
                        query.clear();
                    }
                    changed_resp = Some(resp);
                },
            );
        });
    changed_resp.unwrap_or_else(|| ui.allocate_response(Vec2::ZERO, Sense::hover()))
}

/// Recessed UE5-style segmented toolbar pill container for grouping related tool buttons.
pub fn toolbar_pill_group<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(pal.bg)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(3, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                body(ui)
            })
            .inner
        })
        .inner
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
    let w = ui.available_width().max(140.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    let bg = if active {
        pal.selected_bg
    } else if resp.hovered() {
        pal.hover_bg
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter();
    p.rect_filled(rect, radius::MD, bg);

    if active {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 6.0),
            Vec2::new(2.5, rect.height() - 12.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), pal.accent);
    }

    let ic_col = if active {
        pal.accent
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    let txt_col = if active || resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };

    paint_icon(
        p,
        Pos2::new(rect.left() + 18.0, rect.center().y),
        15.0,
        icon,
        ic_col,
    );
    p.text(
        Pos2::new(rect.left() + 34.0, rect.center().y),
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
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            b,
            type_scale::technical(),
            pal.text_muted,
        );
    }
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
    let font = if active {
        type_scale::secondary_medium()
    } else {
        type_scale::secondary()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.text_primary);
    let ic_w = if icon.is_some() { 15.0 } else { 0.0 };
    let w = galley.size().x + ic_w + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());

    let p = ui.painter();
    if resp.hovered() && !active {
        p.rect_filled(rect, radius::SM, pal.hover_bg);
    }
    if active {
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + 4.0, rect.bottom() - 2.0),
                Vec2::new(rect.width() - 8.0, 2.0),
            ),
            CornerRadius::same(1),
            pal.accent,
        );
    }

    let fg = if active || resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    let start_x = rect.left() + 6.0;
    if let Some(ic) = icon {
        paint_icon(
            p,
            Pos2::new(start_x + 6.0, rect.center().y),
            13.0,
            ic,
            if active { pal.accent } else { fg },
        );
    }
    p.text(
        Pos2::new(start_x + ic_w, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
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

/// Subtle neutral surface container (`#191B20` / `#202228`, 1px `#2B2E35` hairline).
pub fn surface_panel<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    title: Option<&str>,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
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
        })
        .inner
}

/// Clean collapsible Inspector / Workspace section with vector icon, chevron, optional enable toggle,
/// and subtle hairline bottom border (Unreal / Unity / Blender standard).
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

    Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Header strip
            let header_w = ui.available_width();
            let (h_rect, h_resp) =
                ui.allocate_exact_size(Vec2::new(header_w, 30.0), Sense::click());
            let p = ui.painter();
            let h_bg = if h_resp.hovered() {
                pal.hover_bg
            } else {
                pal.surface_elevated
            };
            p.rect_filled(
                h_rect,
                if is_open {
                    CornerRadius {
                        nw: 6,
                        ne: 6,
                        sw: 0,
                        se: 0,
                    }
                } else {
                    radius::MD
                },
                h_bg,
            );
            paint_icon(
                p,
                Pos2::new(h_rect.left() + 14.0, h_rect.center().y),
                12.0,
                if is_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                pal.text_muted,
            );
            paint_icon(
                p,
                Pos2::new(h_rect.left() + 30.0, h_rect.center().y),
                14.0,
                icon,
                pal.text_secondary,
            );
            p.text(
                Pos2::new(h_rect.left() + 44.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                title,
                type_scale::panel_title(),
                pal.text_primary,
            );
            if h_resp.clicked() {
                is_open = !is_open;
                ui.ctx()
                    .memory_mut(|m| m.data.insert_temp(state_id, is_open));
            }

            if let Some(en) = enabled {
                let sw_rect = Rect::from_min_size(
                    Pos2::new(h_rect.right() - 40.0, h_rect.center().y - 9.0),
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
                        .color(pal.text_secondary),
                );
            },
        );
        control(ui)
    })
    .inner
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
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(56.0, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(56.0);
                ui.label(
                    RichText::new(label)
                        .font(type_scale::secondary())
                        .color(pal.text_secondary),
                );
            },
        );

        let avail = (ui.available_width() - 24.0).max(126.0);
        let field_w = ((avail - 8.0) / 3.0).floor().max(44.0);

        for (idx, axis_col) in [pal.axis_x, pal.axis_y, pal.axis_z].iter().enumerate() {
            let resp = Frame::new()
                .fill(pal.input_bg)
                .corner_radius(radius::SM)
                .stroke(Stroke::new(1.0, pal.border_subtle))
                .inner_margin(Margin {
                    left: 7,
                    right: 4,
                    top: 2,
                    bottom: 2,
                })
                .show(ui, |ui| {
                    ui.set_width((field_w - 13.0).max(30.0));
                    // Suppress inner egui DragValue box so there is only ONE clean UE5 numeric well.
                    let w_vis = &mut ui.visuals_mut().widgets;
                    w_vis.inactive.bg_fill = Color32::TRANSPARENT;
                    w_vis.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    w_vis.inactive.bg_stroke = Stroke::NONE;
                    w_vis.hovered.bg_fill = Color32::TRANSPARENT;
                    w_vis.hovered.weak_bg_fill = Color32::TRANSPARENT;
                    w_vis.hovered.bg_stroke = Stroke::NONE;
                    w_vis.active.bg_fill = Color32::TRANSPARENT;
                    w_vis.active.weak_bg_fill = Color32::TRANSPARENT;
                    w_vis.active.bg_stroke = Stroke::NONE;
                    ui.add(
                        egui::DragValue::new(&mut values[idx])
                            .speed(speed)
                            .fixed_decimals(2),
                    )
                    .changed()
                });
            if resp.inner {
                changed = true;
            }
            // Crisp flush 3px left axis indicator bar inside the input well (UE5 signature).
            let r = resp.response.rect;
            let stripe = Rect::from_min_size(
                Pos2::new(r.left() + 1.0, r.top() + 2.0),
                Vec2::new(3.0, (r.height() - 4.0).max(4.0)),
            );
            ui.painter().rect_filled(
                stripe,
                CornerRadius {
                    nw: 3,
                    sw: 3,
                    ne: 0,
                    se: 0,
                },
                *axis_col,
            );
        }

        if mini_icon_button(ui, pal, Icon::RefreshCw, false, "Reset to default").clicked() {
            *values = reset_val;
            changed = true;
        }
    });
    changed
}

/// Clean single-border recessed numeric input pill for Inspector scalar properties.
pub fn scalar_drag_f64(ui: &mut Ui, pal: &AurexPalette, val: &mut f64, speed: f64) -> bool {
    Frame::new()
        .fill(pal.input_bg)
        .corner_radius(radius::SM)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_min_width(72.0);
            let w_vis = &mut ui.visuals_mut().widgets;
            w_vis.inactive.bg_fill = Color32::TRANSPARENT;
            w_vis.inactive.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.inactive.bg_stroke = Stroke::NONE;
            w_vis.hovered.bg_fill = Color32::TRANSPARENT;
            w_vis.hovered.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.hovered.bg_stroke = Stroke::NONE;
            w_vis.active.bg_fill = Color32::TRANSPARENT;
            w_vis.active.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.active.bg_stroke = Stroke::NONE;
            ui.add(egui::DragValue::new(val).speed(speed).fixed_decimals(2))
                .changed()
        })
        .inner
}

/// Clean single-border recessed integer input pill for Inspector properties.
pub fn scalar_drag_i64(ui: &mut Ui, pal: &AurexPalette, val: &mut i64) -> bool {
    Frame::new()
        .fill(pal.input_bg)
        .corner_radius(radius::SM)
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_min_width(72.0);
            let w_vis = &mut ui.visuals_mut().widgets;
            w_vis.inactive.bg_fill = Color32::TRANSPARENT;
            w_vis.inactive.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.inactive.bg_stroke = Stroke::NONE;
            w_vis.hovered.bg_fill = Color32::TRANSPARENT;
            w_vis.hovered.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.hovered.bg_stroke = Stroke::NONE;
            w_vis.active.bg_fill = Color32::TRANSPARENT;
            w_vis.active.weak_bg_fill = Color32::TRANSPARENT;
            w_vis.active.bg_stroke = Stroke::NONE;
            ui.add(egui::DragValue::new(val)).changed()
        })
        .inner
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
            let text = RichText::new(*seg)
                .font(if is_last {
                    type_scale::secondary_medium()
                } else {
                    type_scale::secondary()
                })
                .color(if is_last {
                    pal.text_primary
                } else {
                    pal.text_secondary
                });
            if ui.add(egui::Button::new(text).frame(false)).clicked() {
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
    let width = if selected { 2.4 } else { 1.8 };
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
        center,
        radius_px + 3.0,
        Color32::from_rgba_unmultiplied(pal.sidebar.r(), pal.sidebar.g(), pal.sidebar.b(), 215),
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
