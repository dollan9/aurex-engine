#![forbid(unsafe_code)]

//! Custom tactile studio widgets, motion easing curves, vector emblems,
//! floating HUD overlays, and structured cards for Dorex Engine.

use crate::theme::AurexPalette;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui, Vec2,
};

/// Smooth ease-out cubic curve (`1 - (1 - t)^3`) matching tactile desktop studio motion.
#[must_use]
pub fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    let inv = 1.0 - clamped;
    1.0 - inv * inv * inv
}

/// Linearly interpolates two `Color32` colors in sRGB space.
#[must_use]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let u = ease_out_cubic(t);
    let blend = |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * u) as u8 };
    Color32::from_rgba_unmultiplied(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
        blend(a.a(), b.a()),
    )
}

/// Animates a smooth 140ms hover/active transition value in `[0.0, 1.0]`.
#[must_use]
pub fn animate_hover(ui: &Ui, id: egui::Id, active: bool) -> f32 {
    ui.ctx().animate_bool_with_time(id, active, 0.14)
}

/// Paints the custom geometric Dorex Engine isometric hexagon + `D` emblem cleanly via vector paths.
pub fn paint_dorex_emblem(painter: &egui::Painter, center: Pos2, radius: f32, pal: &AurexPalette) {
    let r = radius.max(8.0);
    let hex_pts: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_2;
            Pos2::new(center.x + r * angle.cos(), center.y + r * angle.sin())
        })
        .collect();

    painter.add(Shape::convex_polygon(
        hex_pts.clone(),
        pal.surface_card,
        Stroke::new((r * 0.11).max(1.5), pal.accent_primary),
    ));

    // Isometric inner depth ribs
    let cyan_rib = Color32::from_rgba_unmultiplied(
        pal.accent_selection.r(),
        pal.accent_selection.g(),
        pal.accent_selection.b(),
        130,
    );
    painter.line_segment([hex_pts[5], center], Stroke::new(1.3, cyan_rib));
    painter.line_segment([hex_pts[1], center], Stroke::new(1.3, cyan_rib));
    painter.line_segment([center, hex_pts[3]], Stroke::new(1.3, cyan_rib));

    // Bold geometric "D" glyph centered inside hexagon
    painter.text(
        Pos2::new(center.x + r * 0.03, center.y + r * 0.02),
        Align2::CENTER_CENTER,
        "D",
        FontId::proportional(r * 1.15),
        pal.accent_primary,
    );
}

/// Structured elevated studio card with crisp border and top highlight hairline.
pub fn section_card<R>(
    ui: &mut Ui,
    pal: &AurexPalette,
    title: Option<&str>,
    accent: Option<Color32>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let inner = Frame::new()
        .fill(pal.surface_card)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(heading) = title {
                ui.horizontal(|ui| {
                    if let Some(col) = accent {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(3.0, 13.0), Sense::hover());
                        ui.painter().rect_filled(dot_rect, 1.5, col);
                    }
                    ui.label(
                        RichText::new(heading.to_uppercase())
                            .size(10.5)
                            .strong()
                            .color(pal.text_secondary),
                    );
                });
                ui.add_space(6.0);
            }
            add_contents(ui)
        });

    // Subtle 1px specular hairline along the top edge for crisp tactile elevation
    let rect = inner.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 8.0, rect.top() + 0.5),
            Pos2::new(rect.right() - 8.0, rect.top() + 0.5),
        ],
        Stroke::new(1.0, pal.highlight_hairline),
    );
    inner.inner
}

/// Compact rounded pill badge for statuses, counts, and categories.
pub fn status_pill(ui: &mut Ui, text: &str, color: Color32, fill_alpha: u8) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), fill_alpha);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110);
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(99))
        .stroke(Stroke::new(1.0, stroke))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

/// Animated navigation item with sliding left accent bar and smooth hover fill transition.
pub fn nav_pill_button(
    ui: &mut Ui,
    pal: &AurexPalette,
    id_salt: &str,
    label: &str,
    badge: Option<&str>,
    selected: bool,
) -> Response {
    let desired = Vec2::new(ui.available_width().max(140.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hover_t = animate_hover(
        ui,
        ui.make_persistent_id(id_salt).with("hover"),
        resp.hovered() || selected,
    );
    let sel_t = animate_hover(ui, ui.make_persistent_id(id_salt).with("sel"), selected);

    let bg = if selected {
        lerp_color(pal.control_bg, pal.accent_primary_soft, 0.75)
    } else {
        lerp_color(Color32::TRANSPARENT, pal.surface_elevated, hover_t)
    };
    let border = if selected {
        Color32::from_rgba_unmultiplied(
            pal.accent_primary.r(),
            pal.accent_primary.g(),
            pal.accent_primary.b(),
            135,
        )
    } else if resp.hovered() {
        pal.border_subtle
    } else {
        Color32::TRANSPARENT
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    if border != Color32::TRANSPARENT {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }

    // Animated vertical accent pill on the left edge
    if sel_t > 0.02 {
        let bar_h = 16.0 * ease_out_cubic(sel_t);
        let bar_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 4.0, rect.center().y),
            Vec2::new(3.0, bar_h),
        );
        painter.rect_filled(bar_rect, 1.5, pal.accent_primary);
    }

    let text_col = if selected {
        pal.text_primary
    } else {
        lerp_color(pal.text_secondary, pal.text_primary, hover_t)
    };
    let x_offset = 14.0 + 2.0 * ease_out_cubic(hover_t);
    painter.text(
        Pos2::new(rect.left() + x_offset, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        text_col,
    );

    if let Some(b) = badge {
        painter.text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            b,
            FontId::monospace(10.0),
            pal.text_muted,
        );
    }

    resp
}

/// Tactile segmented pill toggle button with animated fill and active underline.
pub fn segmented_pill(
    ui: &mut Ui,
    pal: &AurexPalette,
    id_salt: &str,
    label: &str,
    active: bool,
    accent: Color32,
) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.text_primary);
    let size = Vec2::new((galley.size().x + 18.0).max(46.0), 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let hover_t = animate_hover(
        ui,
        ui.make_persistent_id(id_salt).with("seg_h"),
        resp.hovered(),
    );
    let act_t = animate_hover(ui, ui.make_persistent_id(id_salt).with("seg_a"), active);

    let bg = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36)
    } else {
        lerp_color(pal.surface_card, pal.control_hover, hover_t)
    };
    let stroke_col = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
    } else {
        lerp_color(pal.border_subtle, pal.border, hover_t)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );

    if act_t > 0.02 {
        let uw = (rect.width() - 12.0) * ease_out_cubic(act_t);
        let underline = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.bottom() - 1.5),
            Vec2::new(uw.max(4.0), 2.0),
        );
        painter.rect_filled(underline, 1.0, accent);
    }

    let text_col = if active {
        accent
    } else {
        lerp_color(pal.text_secondary, pal.text_primary, hover_t)
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    resp
}

/// Compact segmented pill for dense horizontal ribbons (workspace switcher, bottom tabs, outliner filters).
pub fn segmented_pill_compact(
    ui: &mut Ui,
    pal: &AurexPalette,
    id_salt: &str,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let font = FontId::proportional(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.text_primary);
    let size = Vec2::new((galley.size().x + 12.0).max(32.0), 21.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let hover_t = animate_hover(
        ui,
        ui.make_persistent_id(id_salt).with("segc_h"),
        resp.hovered(),
    );
    let act_t = animate_hover(ui, ui.make_persistent_id(id_salt).with("segc_a"), active);

    let bg = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36)
    } else {
        lerp_color(pal.surface_card, pal.control_hover, hover_t)
    };
    let stroke_col = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
    } else {
        lerp_color(pal.border_subtle, pal.border, hover_t)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );

    if act_t > 0.02 {
        let uw = (rect.width() - 8.0) * ease_out_cubic(act_t);
        let underline = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.bottom() - 1.5),
            Vec2::new(uw.max(4.0), 2.0),
        );
        painter.rect_filled(underline, 1.0, accent);
    }

    let text_col = if active {
        accent
    } else {
        lerp_color(pal.text_secondary, pal.text_primary, hover_t)
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    resp
}

/// Color-coded X / Y / Z axis drag vector row (Unreal/Blender Inspector standard).
pub fn axis_vec3_row(
    ui: &mut Ui,
    pal: &AurexPalette,
    label: &str,
    values: &mut [f32; 3],
    speed: f32,
    reset_val: [f32; 3],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.allocate_ui_with_layout(
            Vec2::new(34.0, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(34.0);
                ui.label(RichText::new(label).size(11.0).color(pal.text_secondary));
            },
        );
        for (idx, (axis_lbl, axis_col)) in [("X", pal.axis_x), ("Y", pal.axis_y), ("Z", pal.axis_z)]
            .iter()
            .enumerate()
        {
            let (badge_rect, _) = ui.allocate_exact_size(Vec2::new(13.0, 20.0), Sense::hover());
            ui.painter()
                .rect_filled(badge_rect, CornerRadius::same(3), *axis_col);
            ui.painter().text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                *axis_lbl,
                FontId::proportional(9.5),
                Color32::WHITE,
            );
            if ui
                .add_sized(
                    [42.0, 20.0],
                    egui::DragValue::new(&mut values[idx]).speed(speed),
                )
                .changed()
            {
                changed = true;
            }
        }
        if ui
            .small_button(RichText::new("R").size(9.5).color(pal.text_muted))
            .on_hover_text("Reset to default")
            .clicked()
        {
            *values = reset_val;
            changed = true;
        }
    });
    changed
}

/// Mini horizontal utilization gauge bar used in the bottom telemetry HUD.
pub fn mini_gauge_bar(ui: &mut Ui, pal: &AurexPalette, label: &str, fraction: f32, col: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(label).size(11.0).color(pal.text_secondary));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(42.0, 7.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 3.0, pal.bg);
        p.rect_stroke(
            rect,
            3.0,
            Stroke::new(1.0, pal.border_subtle),
            egui::StrokeKind::Inside,
        );
        let frac = fraction.clamp(0.0, 1.0);
        if frac > 0.01 {
            let fill_rect =
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
            p.rect_filled(fill_rect, 3.0, col);
        }
    });
}

/// Paints a translucent floating HUD pill container inside a 3D viewport overlay.
pub fn viewport_hud_frame(pal: &AurexPalette) -> Frame {
    Frame::new()
        .fill(pal.hud_glass)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(8, 5))
}

/// Paints a live 3D orientation axis compass in the bottom-right corner of the viewport.
pub fn paint_viewport_compass(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    yaw_deg: f32,
    pitch_deg: f32,
    pal: &AurexPalette,
) {
    painter.circle_filled(center, radius, pal.hud_glass);
    painter.circle_stroke(center, radius, Stroke::new(1.0, pal.border));

    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let project = |v: glam::Vec3| -> (Pos2, f32) {
        // Rotate world axis into camera view orientation
        let cx = v.x * yaw.cos() + v.z * yaw.sin();
        let cz0 = -v.x * yaw.sin() + v.z * yaw.cos();
        let cy = v.y * pitch.cos() - cz0 * pitch.sin();
        let cz = v.y * pitch.sin() + cz0 * pitch.cos();
        let scale = radius * 0.68;
        (Pos2::new(center.x + cx * scale, center.y - cy * scale), cz)
    };

    let mut axes = [
        ("X", pal.axis_x, project(glam::Vec3::X)),
        ("Y", pal.axis_y, project(glam::Vec3::Y)),
        ("Z", pal.axis_z, project(glam::Vec3::Z)),
    ];
    axes.sort_by(|a, b| a.2.1.total_cmp(&b.2.1));

    for (lbl, col, (tip, _depth)) in axes {
        painter.line_segment([center, tip], Stroke::new(2.0, col));
        painter.circle_filled(tip, 6.5, col);
        painter.text(
            tip,
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(9.0),
            Color32::WHITE,
        );
    }
}

/// Smooth cubic Bezier curve between two node pins (for Visual Scripting & Brain Editor).
pub fn paint_bezier_wire(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    color: Color32,
    thickness: f32,
) {
    let dx = ((to.x - from.x).abs() * 0.5).clamp(36.0, 140.0);
    let c1 = Pos2::new(from.x + dx, from.y);
    let c2 = Pos2::new(to.x - dx, to.y);
    let segments = 20usize;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let inv = 1.0 - t;
        let x = inv * inv * inv * from.x
            + 3.0 * inv * inv * t * c1.x
            + 3.0 * inv * t * t * c2.x
            + t * t * t * to.x;
        let y = inv * inv * inv * from.y
            + 3.0 * inv * inv * t * c1.y
            + 3.0 * inv * t * t * c2.y
            + t * t * t * to.y;
        pts.push(Pos2::new(x, y));
    }
    let glow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 42);
    painter.add(Shape::line(pts.clone(), Stroke::new(thickness + 3.0, glow)));
    painter.add(Shape::line(pts, Stroke::new(thickness, color)));
}
