#![forbid(unsafe_code)]

//! Redesigned Dorex Engine Project Manager & 4-Step New Game Creator.
//! Neutral dark studio identity (`#101114`..`#202228`), ONE primary accent (`#648BF4`),
//! Inter + JetBrains Mono typography, cohesive 1.5px vector icons, and clean workstation layouts.

use crate::icons::{Icon, paint_dorex_mark, paint_icon};
use crate::state::{
    EditorUiState, NewGameStep, ProjectManagerSection, ProjectSortMode, ViewDisplayMode,
    WorkspaceKind,
};
use crate::theme::{AurexPalette, EditorThemeMode, radius, space, type_scale};
use crate::ui_kit::{
    SemanticTone, danger_button, empty_state, ghost_button, icon_button, lerp_color,
    paint_drop_shadow, paint_frame_gradient_corners, paint_rounded_vertical_gradient,
    paint_top_bevel, paint_vertical_gradient, primary_button, property_row, search_field,
    secondary_button, semantic_badge, sidebar_nav_item, surface_panel, toggle_switch,
};
use aurex_commands::CommandRequest;
use aurex_core::RenderingProfile;
use aurex_gameplay::GameplayModuleId;
use aurex_project::{NetworkMode, ProjectTemplateKind};
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use serde_json::json;
use std::path::PathBuf;

fn icon_for_template(t: ProjectTemplateKind) -> Icon {
    match t {
        ProjectTemplateKind::EmptyProject => Icon::Cube,
        ProjectTemplateKind::FirstPerson => Icon::Camera,
        ProjectTemplateKind::ThirdPerson => Icon::User,
        ProjectTemplateKind::TopDown => Icon::Compass,
        ProjectTemplateKind::OpenWorld => Icon::Mountain,
        ProjectTemplateKind::Survival => Icon::Flame,
        ProjectTemplateKind::Rpg => Icon::Shield,
        ProjectTemplateKind::Sandbox => Icon::Layers,
        ProjectTemplateKind::Simulation => Icon::Activity,
        ProjectTemplateKind::LivingWorld => Icon::Globe,
        ProjectTemplateKind::Multiplayer => Icon::Wifi,
        ProjectTemplateKind::CustomTemplate => Icon::Sliders,
    }
}

fn format_unix_relative(unix_secs: u64) -> String {
    if unix_secs == 0 {
        return "Never opened".to_string();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if now <= unix_secs {
        return "Opened just now".to_string();
    }
    let delta = now - unix_secs;
    if delta < 60 {
        "Opened just now".to_string()
    } else if delta < 3_600 {
        format!("Opened {}m ago", delta / 60)
    } else if delta < 86_400 {
        format!("Opened {}h ago", delta / 3_600)
    } else {
        let days = delta / 86_400;
        if days == 1 {
            "Opened yesterday".to_string()
        } else {
            format!("Opened {days}d ago")
        }
    }
}

/// Paints a rich, dimensional UE5-style miniature 3D shaded studio stage preview tailored
/// to each template archetype (smooth dusk sky gradient, volumetric studio light, shaded 3D
/// silhouette geometry, fading perspective floor grid, and crisp elevated icon badge).
#[allow(clippy::too_many_lines)]
fn paint_template_preview(
    painter: &egui::Painter,
    rect: Rect,
    tmpl: ProjectTemplateKind,
    selected: bool,
    pal: &AurexPalette,
) {
    let icon = icon_for_template(tmpl);
    let painter = &painter.with_clip_rect(rect);
    let top_cr = CornerRadius {
        nw: 6,
        ne: 6,
        sw: 0,
        se: 0,
    };

    // Restrained studio lighting mood per template (adapts cleanly to IndustrialDark & StudioLight)
    let (dark_sky_top, dark_sky_hor, dark_floor_top, dark_floor_bot, rim_tint) = match tmpl {
        ProjectTemplateKind::OpenWorld | ProjectTemplateKind::Survival => (
            Color32::from_rgb(16, 21, 31),
            Color32::from_rgb(44, 52, 68),
            Color32::from_rgb(20, 24, 32),
            Color32::from_rgb(11, 13, 18),
            Color32::from_rgb(184, 152, 114),
        ),
        ProjectTemplateKind::LivingWorld | ProjectTemplateKind::Simulation => (
            Color32::from_rgb(14, 22, 34),
            Color32::from_rgb(34, 56, 78),
            Color32::from_rgb(16, 22, 31),
            Color32::from_rgb(10, 12, 17),
            Color32::from_rgb(112, 176, 214),
        ),
        ProjectTemplateKind::Rpg | ProjectTemplateKind::ThirdPerson => (
            Color32::from_rgb(20, 19, 32),
            Color32::from_rgb(48, 46, 72),
            Color32::from_rgb(20, 20, 30),
            Color32::from_rgb(11, 12, 17),
            Color32::from_rgb(154, 150, 226),
        ),
        ProjectTemplateKind::Multiplayer | ProjectTemplateKind::TopDown => (
            Color32::from_rgb(14, 21, 32),
            Color32::from_rgb(35, 50, 74),
            Color32::from_rgb(16, 20, 29),
            Color32::from_rgb(10, 12, 17),
            Color32::from_rgb(100, 148, 244),
        ),
        _ => (
            Color32::from_rgb(16, 20, 28),
            Color32::from_rgb(38, 46, 62),
            Color32::from_rgb(19, 22, 29),
            Color32::from_rgb(11, 13, 18),
            Color32::from_rgb(122, 156, 232),
        ),
    };
    let (sky_top, sky_hor, floor_top, floor_bot) = if pal.is_light() {
        (
            lerp_color(Color32::from_rgb(225, 231, 242), rim_tint, 0.10),
            lerp_color(Color32::from_rgb(239, 243, 249), rim_tint, 0.12),
            lerp_color(Color32::from_rgb(218, 225, 237), rim_tint, 0.08),
            lerp_color(Color32::from_rgb(201, 210, 224), rim_tint, 0.08),
        )
    } else {
        (dark_sky_top, dark_sky_hor, dark_floor_top, dark_floor_bot)
    };

    // Rounded backdrop clip base
    painter.rect_filled(rect, top_cr, floor_bot);

    let horizon_y = rect.top() + rect.height() * 0.60;
    let sky_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right(), horizon_y));
    let floor_rect = Rect::from_min_max(Pos2::new(rect.left(), horizon_y), rect.max);

    paint_rounded_vertical_gradient(painter, sky_rect, top_cr, sky_top, sky_hor);
    paint_vertical_gradient(painter, floor_rect, floor_top, floor_bot);

    // Volumetric studio rim spotlight behind focal silhouette
    let focus = Pos2::new(
        rect.center().x + rect.width() * 0.04,
        horizon_y - rect.height() * 0.06,
    );
    let glow_a = if selected { 44 } else { 26 };
    painter.circle_filled(
        focus,
        rect.height() * 0.72,
        Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), glow_a / 2),
    );
    painter.circle_filled(
        focus,
        rect.height() * 0.42,
        Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), glow_a),
    );

    // Receding 3D perspective studio floor grid fading into horizon haze
    let grid_col = Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), 28);
    let vanish = Pos2::new(rect.center().x, horizon_y - rect.height() * 0.12);
    for step_idx in -5..=5 {
        let bx = rect.center().x + (step_idx as f32) * (rect.width() * 0.13);
        let t_hor = (horizon_y - vanish.y) / (rect.bottom() - vanish.y).max(1.0);
        let hx = vanish.x + (bx - vanish.x) * t_hor;
        painter.line_segment(
            [
                Pos2::new(hx.clamp(rect.left(), rect.right()), horizon_y),
                Pos2::new(bx.clamp(rect.left(), rect.right()), rect.bottom()),
            ],
            Stroke::new(1.0, grid_col),
        );
    }
    for (idx, frac) in [0.16_f32, 0.40, 0.70].iter().enumerate() {
        let ly = horizon_y + (rect.bottom() - horizon_y) * *frac;
        let a = 18 + (idx as u8) * 8;
        painter.line_segment(
            [Pos2::new(rect.left(), ly), Pos2::new(rect.right(), ly)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(180, 196, 224, a)),
        );
    }

    // Horizon atmospheric mist band
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(
            Pos2::new(rect.left(), horizon_y - 10.0),
            Pos2::new(rect.right(), horizon_y + 8.0),
        ),
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), 24),
    );

    // Template-specific dimensional 3D shaded diorama silhouettes
    let cx = rect.center().x + rect.width() * 0.06;
    let base_y = horizon_y + rect.height() * 0.16;
    let face_top = lerp_color(pal.surface_elevated, rim_tint, 0.42);
    let face_left = lerp_color(pal.panel, rim_tint, 0.22);
    let face_right = pal.gradient_bottom(pal.sidebar, 0.28, 0.48);
    let rim_stroke = Stroke::new(
        1.0,
        Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), 125),
    );

    let paint_iso_box = |c: Pos2, w: f32, h: f32, d: f32| {
        // Soft ground contact shadow
        painter.circle_filled(
            Pos2::new(c.x, c.y + d * 0.45),
            w * 0.95,
            Color32::from_rgba_unmultiplied(0, 0, 0, 82),
        );
        let top_pts = vec![
            Pos2::new(c.x, c.y - h - d),
            Pos2::new(c.x + w, c.y - h),
            Pos2::new(c.x, c.y - h + d),
            Pos2::new(c.x - w, c.y - h),
        ];
        let left_pts = vec![
            Pos2::new(c.x - w, c.y - h),
            Pos2::new(c.x, c.y - h + d),
            Pos2::new(c.x, c.y + d),
            Pos2::new(c.x - w, c.y),
        ];
        let right_pts = vec![
            Pos2::new(c.x + w, c.y - h),
            Pos2::new(c.x, c.y - h + d),
            Pos2::new(c.x, c.y + d),
            Pos2::new(c.x + w, c.y),
        ];
        painter.add(egui::Shape::convex_polygon(
            left_pts,
            face_left,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            right_pts,
            face_right,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(top_pts, face_top, rim_stroke));
    };

    match tmpl {
        ProjectTemplateKind::OpenWorld => {
            // 3D faceted isometric terrain relief on geological plinth + warm atmospheric sun halo
            let sun_pos = Pos2::new(cx + 22.0, horizon_y - rect.height() * 0.24);
            painter.circle_filled(
                sun_pos,
                rect.height() * 0.22,
                Color32::from_rgba_unmultiplied(232, 188, 128, 34),
            );
            painter.circle_filled(
                sun_pos,
                rect.height() * 0.11,
                Color32::from_rgba_unmultiplied(245, 206, 148, 86),
            );
            // Isometric terrain slab base
            paint_iso_box(Pos2::new(cx, base_y + 7.0), 34.0, 4.0, 13.0);

            // Secondary left peak (lit left slope + shaded right slope)
            let p2_apex = Pos2::new(cx - 17.0, base_y - 19.0);
            let p2_left = Pos2::new(cx - 32.0, base_y + 1.0);
            let p2_mid = Pos2::new(cx - 14.0, base_y + 5.0);
            let p2_right = Pos2::new(cx - 1.0, base_y + 1.0);
            painter.add(egui::Shape::convex_polygon(
                vec![p2_apex, p2_mid, p2_left],
                face_left,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![p2_apex, p2_right, p2_mid],
                face_right,
                Stroke::NONE,
            ));

            // Primary hero mountain peak (sunlit crest + deep valley shadow)
            let p1_apex = Pos2::new(cx + 6.0, base_y - 29.0);
            let p1_left = Pos2::new(cx - 14.0, base_y + 3.0);
            let p1_mid = Pos2::new(cx + 5.0, base_y + 9.0);
            let p1_right = Pos2::new(cx + 28.0, base_y + 2.0);
            painter.add(egui::Shape::convex_polygon(
                vec![p1_apex, p1_mid, p1_left],
                face_top,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![p1_apex, p1_right, p1_mid],
                face_right,
                Stroke::NONE,
            ));
            painter.line_segment([p1_left, p1_apex], rim_stroke);
            painter.line_segment([p1_apex, p1_mid], rim_stroke);
        }
        ProjectTemplateKind::Survival => {
            // Fortified outpost watchtower + warm campfire light pool
            paint_iso_box(Pos2::new(cx - 22.0, base_y + 2.0), 13.0, 26.0, 6.0);
            paint_iso_box(Pos2::new(cx - 22.0, base_y - 24.0), 16.0, 5.0, 7.0);
            let fire_pos = Pos2::new(cx + 14.0, base_y + 3.0);
            painter.circle_filled(
                fire_pos,
                16.0,
                Color32::from_rgba_unmultiplied(238, 148, 72, 42),
            );
            painter.circle_filled(
                fire_pos,
                7.5,
                Color32::from_rgba_unmultiplied(246, 176, 88, 96),
            );
            painter.circle_filled(
                fire_pos - Vec2::new(0.0, 2.0),
                3.4,
                Color32::from_rgb(255, 224, 150),
            );
        }
        ProjectTemplateKind::LivingWorld | ProjectTemplateKind::Simulation => {
            // Shaded 3D orbital globe + tilted meridian ring
            let orb_c = Pos2::new(cx, horizon_y - 4.0);
            let orb_r = (rect.height() * 0.26).clamp(14.0, 24.0);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                orb_c,
                orb_r,
                [
                    f32::from(rim_tint.r()) / 255.0,
                    f32::from(rim_tint.g()) / 255.0,
                    f32::from(rim_tint.b()) / 255.0,
                    1.0,
                ],
                if tmpl == ProjectTemplateKind::Simulation {
                    0.68
                } else {
                    0.38
                },
                0.24,
                0.08,
            );
            painter.circle_stroke(
                orb_c,
                orb_r * 1.45,
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), 78),
                ),
            );
            if tmpl == ProjectTemplateKind::Simulation {
                painter.circle_stroke(
                    orb_c,
                    orb_r * 1.82,
                    Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(
                            rim_tint.r(),
                            rim_tint.g(),
                            rim_tint.b(),
                            36,
                        ),
                    ),
                );
            }
            painter.circle_filled(
                orb_c + Vec2::new(orb_r * 1.25, -orb_r * 0.72),
                3.2,
                rim_tint,
            );
        }
        ProjectTemplateKind::Sandbox => {
            paint_iso_box(Pos2::new(cx - 22.0, base_y + 2.0), 14.0, 16.0, 7.0);
            paint_iso_box(Pos2::new(cx + 16.0, base_y + 4.0), 13.0, 12.0, 6.0);
            paint_iso_box(Pos2::new(cx - 2.0, base_y - 12.0), 12.0, 14.0, 6.0);
        }
        ProjectTemplateKind::FirstPerson => {
            // Framing architectural corridor columns leading toward lit horizon portal
            paint_iso_box(Pos2::new(cx - 34.0, base_y + 4.0), 10.0, 34.0, 5.0);
            paint_iso_box(Pos2::new(cx + 30.0, base_y + 4.0), 10.0, 34.0, 5.0);
            paint_iso_box(Pos2::new(cx - 2.0, base_y - 2.0), 14.0, 14.0, 6.0);
        }
        ProjectTemplateKind::ThirdPerson => {
            // Central hero monolith + camera orbit ring + low cover block
            painter.circle_stroke(
                Pos2::new(cx - 2.0, base_y + 2.0),
                26.0,
                Stroke::new(
                    1.2,
                    Color32::from_rgba_unmultiplied(rim_tint.r(), rim_tint.g(), rim_tint.b(), 70),
                ),
            );
            paint_iso_box(Pos2::new(cx - 4.0, base_y + 2.0), 11.0, 28.0, 6.0);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                Pos2::new(cx - 4.0, base_y - 31.0),
                5.5,
                [0.65, 0.68, 0.88, 1.0],
                0.35,
                0.28,
                0.0,
            );
            paint_iso_box(Pos2::new(cx + 24.0, base_y + 5.0), 12.0, 10.0, 6.0);
        }
        ProjectTemplateKind::Rpg => {
            // Twin obelisks flanking an elevated luminous crystal orb
            paint_iso_box(Pos2::new(cx - 28.0, base_y + 2.0), 9.0, 28.0, 5.0);
            paint_iso_box(Pos2::new(cx + 24.0, base_y + 2.0), 9.0, 28.0, 5.0);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                Pos2::new(cx - 2.0, base_y - 12.0),
                10.5,
                [0.64, 0.58, 0.96, 1.0],
                0.45,
                0.18,
                0.35,
            );
        }
        ProjectTemplateKind::TopDown => {
            // Elevated tactical board plinth + glowing command beacon
            paint_iso_box(Pos2::new(cx - 2.0, base_y + 5.0), 30.0, 5.0, 13.0);
            paint_iso_box(Pos2::new(cx - 12.0, base_y - 2.0), 8.0, 14.0, 4.0);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                Pos2::new(cx + 10.0, base_y - 8.0),
                7.5,
                [0.39, 0.62, 0.98, 1.0],
                0.55,
                0.20,
                0.25,
            );
        }
        ProjectTemplateKind::Multiplayer => {
            let p1 = Pos2::new(cx - 34.0, base_y);
            let p2 = Pos2::new(cx, base_y - 8.0);
            let p3 = Pos2::new(cx + 34.0, base_y + 2.0);
            painter.line_segment(
                [p1 - Vec2::new(0.0, 10.0), p2 - Vec2::new(0.0, 12.0)],
                rim_stroke,
            );
            painter.line_segment(
                [p2 - Vec2::new(0.0, 12.0), p3 - Vec2::new(0.0, 10.0)],
                rim_stroke,
            );
            paint_iso_box(p1, 9.0, 14.0, 5.0);
            paint_iso_box(p2, 11.0, 20.0, 6.0);
            paint_iso_box(p3, 9.0, 14.0, 5.0);
        }
        ProjectTemplateKind::CustomTemplate => {
            // Precision modular assembly plinth + twin metallic nodes
            paint_iso_box(Pos2::new(cx - 16.0, base_y + 3.0), 15.0, 12.0, 7.0);
            paint_iso_box(Pos2::new(cx + 8.0, base_y - 3.0), 13.0, 22.0, 6.0);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                Pos2::new(cx - 16.0, base_y - 16.0),
                7.5,
                [0.72, 0.78, 0.90, 1.0],
                0.82,
                0.16,
                0.0,
            );
        }
        ProjectTemplateKind::EmptyProject => {
            // Hero shaded studio cube + satin PBR orb on studio plinth (iconic UE5 Blank/Studio look)
            paint_iso_box(Pos2::new(cx + 4.0, base_y + 6.0), 32.0, 4.0, 12.0);
            paint_iso_box(Pos2::new(cx - 8.0, base_y + 1.0), 15.0, 20.0, 7.5);
            crate::ui_kit::paint_pbr_sphere_preview(
                painter,
                Pos2::new(cx + 22.0, base_y - 7.0),
                9.5,
                [0.42, 0.58, 0.96, 1.0],
                0.55,
                0.22,
                0.0,
            );
        }
    }

    // Soft bottom vignette scrim into card footer
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 20.0), rect.max),
        Color32::TRANSPARENT,
        if pal.is_light() {
            Color32::from_rgba_unmultiplied(pal.panel.r(), pal.panel.g(), pal.panel.b(), 155)
        } else {
            Color32::from_rgba_unmultiplied(12, 14, 19, 175)
        },
    );

    // Crisp elevated template icon badge in top-left corner (keeps focal diorama unobstructed)
    let chip_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
        Vec2::splat(28.0),
    );
    painter.rect_filled(
        chip_rect.translate(Vec2::new(0.0, 1.5)),
        radius::SM,
        pal.shadow_color(95),
    );
    painter.rect_filled(
        chip_rect,
        radius::SM,
        if selected {
            pal.selected_bg
        } else {
            Color32::from_rgba_unmultiplied(
                pal.surface_elevated.r(),
                pal.surface_elevated.g(),
                pal.surface_elevated.b(),
                232,
            )
        },
    );
    paint_top_bevel(painter, chip_rect, 2.0, 32);
    painter.rect_stroke(
        chip_rect,
        radius::SM,
        Stroke::new(1.0, if selected { pal.accent } else { pal.border }),
        egui::StrokeKind::Inside,
    );
    paint_icon(
        painter,
        chip_rect.center(),
        14.0,
        icon,
        if selected {
            pal.accent
        } else {
            pal.text_primary
        },
    );

    // Subtle top bevel & bottom hairline separator
    paint_top_bevel(painter, rect, 5.0, 26);
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, pal.border_subtle),
    );
}

pub fn render_project_manager(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();
    let recent_count = state
        .cached_project_entries(&session.context.project_manager)
        .len();

    // Left Navigation Rail (`#141519`, 236px)
    egui::Panel::left("pm_sidebar")
        .exact_size(236.0)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.sidebar)
                .inner_margin(Margin::symmetric(12, 16))
                .stroke(Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            let sb_bg = ui.max_rect().expand2(Vec2::new(12.0, 16.0));
            paint_vertical_gradient(
                ui.painter(),
                sb_bg,
                lerp_color(pal.surface_elevated, pal.sidebar, 0.58),
                pal.gradient_bottom(pal.sidebar, 0.24, 0.24),
            );
            // Studio Brand Lockup
            ui.horizontal(|ui| {
                let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                paint_dorex_mark(ui.painter(), mark_rect.center(), 30.0, &pal);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new("Dorex Engine")
                            .font(type_scale::panel_title())
                            .color(pal.text_primary),
                    );
                    ui.label(
                        RichText::new(format!("v{}  Studio", env!("CARGO_PKG_VERSION")))
                            .font(type_scale::technical())
                            .color(pal.text_muted),
                    );
                });
            });

            ui.add_space(space::LG);

            // Primary Navigation
            let recent_badge = recent_count.to_string();
            for (sec, ic, badge) in [
                (ProjectManagerSection::Home, Icon::Home, None),
                (
                    ProjectManagerSection::RecentProjects,
                    Icon::Clock,
                    Some(recent_badge.as_str()),
                ),
                (ProjectManagerSection::AllProjects, Icon::FolderKanban, None),
                (
                    ProjectManagerSection::ProjectTemplates,
                    Icon::LayoutTemplate,
                    None,
                ),
                (ProjectManagerSection::AssetLibrary, Icon::Package, None),
                (ProjectManagerSection::PluginManager, Icon::Puzzle, None),
                (ProjectManagerSection::Documentation, Icon::BookOpen, None),
                (ProjectManagerSection::EngineSettings, Icon::Settings, None),
            ] {
                let active = state.pm_section == sec;
                if sidebar_nav_item(ui, &pal, ic, sec.label(), badge, active).clicked() {
                    state.pm_section = sec;
                }
            }

            ui.add_space(space::MD);
            ui.label(
                RichText::new("PROJECT TOOLS")
                    .font(type_scale::technical())
                    .color(pal.text_muted),
            );
            ui.add_space(4.0);
            for (sec, ic) in [
                (ProjectManagerSection::OpenGame, Icon::FolderOpen),
                (ProjectManagerSection::ImportProject, Icon::Upload),
                (ProjectManagerSection::DuplicateProject, Icon::Copy),
                (ProjectManagerSection::RenameProject, Icon::Edit),
                (ProjectManagerSection::AiConnections, Icon::Sparkles),
            ] {
                let active = state.pm_section == sec;
                if sidebar_nav_item(ui, &pal, ic, sec.label(), None, active).clicked() {
                    state.pm_section = sec;
                }
            }

            // Bottom Utility Footer
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if ghost_button(ui, &pal, Some(Icon::X), "Exit Engine").clicked() {
                    *exit_requested = true;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let theme_lbl = match state.theme_mode {
                        EditorThemeMode::IndustrialDark => "Dark",
                        EditorThemeMode::StudioLight => "Light",
                    };
                    if secondary_button(ui, &pal, Some(Icon::Palette), theme_lbl).clicked() {
                        state.theme_mode = match state.theme_mode {
                            EditorThemeMode::IndustrialDark => EditorThemeMode::StudioLight,
                            EditorThemeMode::StudioLight => EditorThemeMode::IndustrialDark,
                        };
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if secondary_button(ui, &pal, None, "+").clicked() {
                            state.ui_scale = (state.ui_scale + 0.1).clamp(0.85, 1.40);
                        }
                        ui.label(
                            RichText::new(format!("{:.0}%", state.ui_scale * 100.0))
                                .font(type_scale::technical())
                                .color(pal.text_muted),
                        );
                        if secondary_button(ui, &pal, None, "-").clicked() {
                            state.ui_scale = (state.ui_scale - 0.1).clamp(0.85, 1.40);
                        }
                    });
                });
            });
        });

    // Main Content Canvas with subtle overhead studio depth vignette
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(pal.bg)
                .inner_margin(Margin::symmetric(28, 24)),
        )
        .show(ui, |ui| {
            let full_r = ui.max_rect().expand2(Vec2::new(28.0, 24.0));
            paint_vertical_gradient(
                ui.painter(),
                Rect::from_min_size(full_r.min, Vec2::new(full_r.width(), 220.0)),
                if pal.is_light() {
                    Color32::from_rgba_unmultiplied(
                        pal.accent.r(),
                        pal.accent.g(),
                        pal.accent.b(),
                        18,
                    )
                } else {
                    Color32::from_rgba_unmultiplied(36, 48, 76, 38)
                },
                Color32::TRANSPARENT,
            );
            // Soft drop shadow cast along the left sidebar edge for physical layering
            let mut sb_mesh = egui::Mesh::default();
            let uv = egui::epaint::WHITE_UV;
            let sh_r = Rect::from_min_size(full_r.min, Vec2::new(14.0, full_r.height()));
            let dark = pal.shadow_color(88);
            sb_mesh.colored_vertex(sh_r.left_top(), dark);
            sb_mesh.colored_vertex(sh_r.right_top(), Color32::TRANSPARENT);
            sb_mesh.colored_vertex(sh_r.right_bottom(), Color32::TRANSPARENT);
            sb_mesh.colored_vertex(sh_r.left_bottom(), dark);
            for v in &mut sb_mesh.vertices {
                v.uv = uv;
            }
            sb_mesh.add_triangle(0, 1, 2);
            sb_mesh.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(sb_mesh));
            // Top Page Header (except inside New Game wizard which renders its own stepper header)
            if state.pm_section != ProjectManagerSection::NewGame {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(state.pm_section.label())
                                .font(type_scale::page_title())
                                .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new(section_subtitle(state.pm_section))
                                .font(type_scale::body())
                                .color(pal.text_secondary),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = space::SM;
                        if primary_button(ui, &pal, Some(Icon::Plus), "New Game").clicked() {
                            state.pm_section = ProjectManagerSection::NewGame;
                            state.wizard_step = NewGameStep::Template;
                        }
                        if secondary_button(ui, &pal, Some(Icon::FolderOpen), "Open Game").clicked()
                        {
                            state.pm_section = ProjectManagerSection::OpenGame;
                        }
                    });
                });

                ui.add_space(space::MD);
                ui.separator();
                ui.add_space(space::LG);
            }

            ScrollArea::vertical().show(ui, |ui| match state.pm_section {
                ProjectManagerSection::NewGame => render_new_game_wizard(ui, session, state),
                ProjectManagerSection::OpenGame | ProjectManagerSection::ImportProject => {
                    render_open_import(ui, session, state)
                }
                ProjectManagerSection::Home
                | ProjectManagerSection::RecentProjects
                | ProjectManagerSection::AllProjects => render_projects_view(ui, session, state),
                ProjectManagerSection::DuplicateProject => {
                    render_duplicate_project(ui, session, state)
                }
                ProjectManagerSection::RenameProject => render_rename_project(ui, session, state),
                ProjectManagerSection::ProjectTemplates => render_templates_gallery(ui, state),
                ProjectManagerSection::AssetLibrary => {
                    render_asset_library_section(ui, session, state)
                }
                ProjectManagerSection::PluginManager => render_plugin_manager(ui, session, state),
                ProjectManagerSection::EngineSettings => render_engine_settings(ui, state),
                ProjectManagerSection::AiConnections => render_ai_connections(ui, session, state),
                ProjectManagerSection::Documentation => render_documentation(ui, state),
            });
        });
}

fn section_subtitle(sec: ProjectManagerSection) -> &'static str {
    match sec {
        ProjectManagerSection::Home => {
            "Launch recent worlds, browse starter templates, or start a new standalone game project."
        }
        ProjectManagerSection::RecentProjects => {
            "Recently opened standalone game projects on this workstation."
        }
        ProjectManagerSection::AllProjects => {
            "All registered Dorex Engine projects with validation and management tools."
        }
        ProjectManagerSection::ProjectTemplates => {
            "Twelve modular starter templates with zero hardcoded genre rules in the engine core."
        }
        ProjectManagerSection::AssetLibrary => {
            "Shared meshes, textures, audio assets, and prefabs across your projects."
        }
        ProjectManagerSection::PluginManager => {
            "Registered native Rust engine plugins, modules, and load order."
        }
        ProjectManagerSection::EngineSettings => {
            "Appearance, DPI UI scale, rendering backend, and workstation defaults."
        }
        ProjectManagerSection::AiConnections => {
            "Local MCP server, CLI automation, IPC socket, and Drack knowledge integration."
        }
        ProjectManagerSection::Documentation => {
            "Keyboard shortcuts, architecture guide, and offline engine documentation."
        }
        _ => "Manage and configure your standalone Dorex Engine game projects.",
    }
}

/// 4-Step Modern Project Creator (Template -> Configure -> Engine Modules -> Review & Create).
#[allow(clippy::too_many_lines)]
fn render_new_game_wizard(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    // Header + Stepper
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("New Game Project")
                    .font(type_scale::page_title())
                    .color(pal.text_primary),
            );
            ui.label(
                RichText::new(format!(
                    "Step {} of 4  -  {}",
                    state.wizard_step.index() + 1,
                    state.wizard_step.label()
                ))
                .font(type_scale::body())
                .color(pal.text_secondary),
            );
        });
    });

    ui.add_space(space::MD);

    // Clean Horizontal 4-Step Progress Bar
    Frame::new()
        .fill(pal.panel)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let steps = NewGameStep::all();
                let step_w = (ui.available_width() / steps.len() as f32)
                    .floor()
                    .max(140.0);
                for step in steps {
                    let idx = step.index();
                    let cur = state.wizard_step.index();
                    let is_active = *step == state.wizard_step;
                    let is_done = idx < cur;

                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(step_w - 6.0, 28.0), Sense::click());
                    let p = ui.painter();
                    if is_active {
                        p.rect_filled(rect, radius::SM, pal.selected_bg);
                    } else if resp.hovered() {
                        p.rect_filled(rect, radius::SM, pal.hover_bg);
                    }

                    let badge_center = Pos2::new(rect.left() + 16.0, rect.center().y);
                    let badge_bg = if is_active {
                        pal.accent
                    } else if is_done {
                        pal.success
                    } else {
                        pal.surface_elevated
                    };
                    p.circle_filled(badge_center, 9.0, badge_bg);
                    if is_done {
                        paint_icon(p, badge_center, 11.0, Icon::Check, Color32::WHITE);
                    } else {
                        p.text(
                            badge_center,
                            Align2::CENTER_CENTER,
                            format!("{}", idx + 1),
                            type_scale::technical(),
                            if is_active {
                                Color32::WHITE
                            } else {
                                pal.text_secondary
                            },
                        );
                    }
                    p.text(
                        Pos2::new(rect.left() + 32.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        step.label(),
                        if is_active {
                            type_scale::body_medium()
                        } else {
                            type_scale::body()
                        },
                        if is_active || is_done {
                            pal.text_primary
                        } else {
                            pal.text_muted
                        },
                    );
                    if resp.clicked() {
                        state.wizard_step = *step;
                    }
                }
            });
        });

    ui.add_space(space::LG);

    // Step Body
    match state.wizard_step {
        NewGameStep::Template => render_wizard_step_template(ui, state, &pal),
        NewGameStep::Configure => render_wizard_step_configure(ui, state, &pal),
        NewGameStep::Modules => render_wizard_step_modules(ui, state, &pal),
        NewGameStep::Review => render_wizard_step_review(ui, state, &pal),
    }

    ui.add_space(space::XL);
    ui.separator();
    ui.add_space(space::MD);

    // Consistent Docked Footer: Cancel (left), Back + Next / Create Game (right)
    ui.horizontal(|ui| {
        if ghost_button(ui, &pal, None, "Cancel").clicked() {
            state.pm_section = ProjectManagerSection::RecentProjects;
            state.wizard_step = NewGameStep::Template;
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::SM;
            match state.wizard_step {
                NewGameStep::Review => {
                    if primary_button(ui, &pal, Some(Icon::Check), "Create Game").clicked() {
                        create_and_open_project(session, state);
                    }
                }
                NewGameStep::Template => {
                    if primary_button(ui, &pal, Some(Icon::ArrowRight), "Continue").clicked() {
                        state.wizard_step = NewGameStep::Configure;
                    }
                }
                NewGameStep::Configure => {
                    if primary_button(ui, &pal, Some(Icon::ArrowRight), "Continue").clicked() {
                        state.wizard_step = NewGameStep::Modules;
                    }
                }
                NewGameStep::Modules => {
                    if primary_button(ui, &pal, Some(Icon::ArrowRight), "Review").clicked() {
                        state.wizard_step = NewGameStep::Review;
                    }
                }
            }

            if state.wizard_step != NewGameStep::Template
                && secondary_button(ui, &pal, Some(Icon::ArrowLeft), "Back").clicked()
            {
                state.wizard_step = match state.wizard_step {
                    NewGameStep::Template => NewGameStep::Template,
                    NewGameStep::Configure => NewGameStep::Template,
                    NewGameStep::Modules => NewGameStep::Configure,
                    NewGameStep::Review => NewGameStep::Modules,
                };
            }
        });
    });
}

fn render_wizard_step_template(ui: &mut Ui, state: &mut EditorUiState, pal: &AurexPalette) {
    let all = ProjectTemplateKind::all();
    let avail_w = ui.available_width().max(520.0);
    let cols: usize = if avail_w >= 900.0 {
        4
    } else if avail_w >= 640.0 {
        3
    } else {
        2
    };
    let gap = space::MD;
    let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32)
        .floor()
        .max(180.0);

    for row in all.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for tmpl in row {
                let selected = state.wizard.template == *tmpl;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 136.0), Sense::click());
                let p = ui.painter();

                let fill = if selected {
                    pal.surface_elevated
                } else if resp.hovered() {
                    pal.hover_bg
                } else {
                    pal.panel
                };
                paint_drop_shadow(p, rect, radius::MD, if selected { 3.0 } else { 2.0 });
                p.rect_filled(rect, radius::MD, fill);
                let prev_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 74.0));
                let body_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 1.0, prev_rect.bottom()),
                    Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
                );
                paint_rounded_vertical_gradient(
                    p,
                    body_rect,
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 5,
                        se: 5,
                    },
                    pal.gradient_top(fill, 0.03),
                    pal.gradient_bottom(fill, 0.14, 0.18),
                );
                paint_template_preview(p, prev_rect, *tmpl, selected, pal);

                p.rect_stroke(
                    rect,
                    radius::MD,
                    Stroke::new(
                        if selected { 1.5 } else { 1.0 },
                        if selected { pal.accent } else { pal.border },
                    ),
                    egui::StrokeKind::Inside,
                );

                // Selected checkmark in top-right corner
                if selected {
                    let chk = Pos2::new(rect.right() - 14.0, rect.top() + 14.0);
                    p.circle_filled(chk, 8.0, pal.accent);
                    paint_icon(p, chk, 10.0, Icon::Check, Color32::WHITE);
                }

                p.text(
                    Pos2::new(rect.left() + 12.0, prev_rect.bottom() + 16.0),
                    Align2::LEFT_CENTER,
                    tmpl.display_name(),
                    type_scale::panel_title(),
                    pal.text_primary,
                );

                let text_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 12.0, prev_rect.bottom() + 28.0),
                    Pos2::new(rect.right() - 10.0, rect.bottom() - 6.0),
                );
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
                child.add(
                    egui::Label::new(
                        RichText::new(tmpl.summary())
                            .font(type_scale::secondary())
                            .color(pal.text_secondary),
                    )
                    .wrap(),
                );

                if resp.clicked() {
                    state.wizard.template = *tmpl;
                    apply_template_defaults(state, *tmpl);
                }
            }
        });
        ui.add_space(space::MD);
    }
}

fn apply_template_defaults(state: &mut EditorUiState, tmpl: ProjectTemplateKind) {
    match tmpl {
        ProjectTemplateKind::EmptyProject => {
            state.wizard.living_world = false;
            state.wizard.npc_engine = false;
            state.wizard.terrain_worldgen = false;
            state.wizard.starter_content = false;
            state.wizard.enabled_gameplay.clear();
        }
        ProjectTemplateKind::LivingWorld => {
            state.wizard.living_world = true;
            state.wizard.npc_engine = true;
            state.wizard.terrain_worldgen = true;
        }
        ProjectTemplateKind::OpenWorld => {
            state.wizard.terrain_worldgen = true;
        }
        ProjectTemplateKind::Multiplayer => {
            state.wizard.network_mode = NetworkMode::Multiplayer;
        }
        ProjectTemplateKind::Survival => {
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Inventory);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Crafting);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Survival);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Building);
        }
        ProjectTemplateKind::Rpg => {
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Progression);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Quests);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Dialogue);
            state
                .wizard
                .enabled_gameplay
                .insert(GameplayModuleId::Combat);
        }
        _ => {}
    }
}

fn render_wizard_step_configure(ui: &mut Ui, state: &mut EditorUiState, pal: &AurexPalette) {
    let avail_w = ui.available_width().max(560.0);
    let col_w = ((avail_w - space::LG) * 0.5).floor().max(260.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::LG;

        // Left Column: Project Identity & Storage
        ui.vertical(|ui| {
            ui.set_width(col_w);
            surface_panel(ui, pal, Some("Project Details"), |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                property_row(ui, pal, "Project Name", 116.0, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.wizard.game_name)
                            .desired_width(ui.available_width()),
                    );
                });
                property_row(ui, pal, "Location", 116.0, |ui| {
                    let w = (ui.available_width() - 92.0).max(120.0);
                    ui.add(egui::TextEdit::singleline(&mut state.wizard.location).desired_width(w));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, pal, Some(Icon::FolderOpen), "Browse").clicked()
                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        {
                            state.wizard.location = dir.display().to_string();
                        }
                    });
                });
                property_row(ui, pal, "Description", 116.0, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut state.wizard.description)
                            .desired_rows(3)
                            .desired_width(ui.available_width())
                            .hint_text("Short summary of your game project..."),
                    );
                });
                property_row(ui, pal, "Project Icon", 116.0, |ui| {
                    let w = (ui.available_width() - 92.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut state.wizard.icon_path)
                            .hint_text("Optional PNG/SVG path")
                            .desired_width(w),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, pal, Some(Icon::Image), "Browse").clicked()
                            && let Some(file) = rfd::FileDialog::new().pick_file()
                        {
                            state.wizard.icon_path = file.display().to_string();
                        }
                    });
                });
                let slug: String = state
                    .wizard
                    .game_name
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                let folder_preview = if slug.is_empty() {
                    state.wizard.location.clone()
                } else {
                    format!("{}/{slug}", state.wizard.location.trim_end_matches('/'))
                };
                property_row(ui, pal, "Output Folder", 116.0, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(folder_preview)
                                .font(type_scale::technical())
                                .color(pal.text_muted),
                        )
                        .truncate(),
                    );
                });
            });
        });

        // Right Column: Platforms, Rendering, Programming & VCS
        ui.vertical(|ui| {
            ui.set_width(col_w);
            surface_panel(ui, pal, Some("Platform & Pipeline"), |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                property_row(ui, pal, "Target Platforms", 128.0, |ui| {
                    ui.checkbox(&mut state.wizard.target_linux, "Linux x64");
                    ui.checkbox(&mut state.wizard.target_windows, "Windows x64");
                });
                property_row(ui, pal, "Rendering Profile", 128.0, |ui| {
                    egui::ComboBox::from_id_salt("wiz_render_prof")
                        .selected_text(format!("{:?}", state.wizard.rendering_profile))
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for p in [
                                RenderingProfile::LowSpec,
                                RenderingProfile::Balanced,
                                RenderingProfile::High,
                                RenderingProfile::Ultra,
                            ] {
                                ui.selectable_value(
                                    &mut state.wizard.rendering_profile,
                                    p,
                                    format!("{p:?}"),
                                );
                            }
                        });
                });
                property_row(ui, pal, "Network Mode", 128.0, |ui| {
                    egui::ComboBox::from_id_salt("wiz_net_mode")
                        .selected_text(format!("{:?}", state.wizard.network_mode))
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut state.wizard.network_mode,
                                NetworkMode::Singleplayer,
                                "Singleplayer",
                            );
                            ui.selectable_value(
                                &mut state.wizard.network_mode,
                                NetworkMode::Multiplayer,
                                "Multiplayer",
                            );
                        });
                });
                property_row(ui, pal, "Rust Scripting", 128.0, |ui| {
                    toggle_switch(ui, pal, &mut state.wizard.rust_scripting);
                });
                property_row(ui, pal, "Visual Blueprints", 128.0, |ui| {
                    toggle_switch(ui, pal, &mut state.wizard.visual_scripting);
                });
                property_row(ui, pal, "Starter Content", 128.0, |ui| {
                    toggle_switch(ui, pal, &mut state.wizard.starter_content);
                });
                property_row(ui, pal, "Git Repository", 128.0, |ui| {
                    toggle_switch(ui, pal, &mut state.wizard.git_integration);
                });
                property_row(ui, pal, "AI / MCP Bridge", 128.0, |ui| {
                    toggle_switch(ui, pal, &mut state.wizard.ai_integration);
                });
            });
        });
    });
}

fn render_wizard_step_modules(ui: &mut Ui, state: &mut EditorUiState, pal: &AurexPalette) {
    let enabled_total = usize::from(state.wizard.rust_scripting)
        + usize::from(state.wizard.visual_scripting)
        + usize::from(state.wizard.living_world)
        + usize::from(state.wizard.npc_engine)
        + usize::from(state.wizard.terrain_worldgen)
        + state.wizard.enabled_gameplay.len();

    // Search & Category Filter Row
    ui.horizontal(|ui| {
        search_field(
            ui,
            pal,
            &mut state.wizard_module_search,
            "Search engine & gameplay modules...",
            280.0,
        );
        ui.add_space(space::SM);
        for cat in ["All", "Core Engine", "World & AI", "Gameplay"] {
            let active = state.wizard_module_category == cat;
            if active {
                let _ = primary_button(ui, pal, None, cat);
            } else if secondary_button(ui, pal, None, cat).clicked() {
                state.wizard_module_category = cat.to_string();
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            semantic_badge(
                ui,
                pal,
                &format!("{enabled_total} enabled"),
                if enabled_total > 0 {
                    SemanticTone::Accent
                } else {
                    SemanticTone::Neutral
                },
            );
        });
    });

    ui.add_space(space::MD);
    let q = state.wizard_module_search.trim().to_ascii_lowercase();
    let cat_filter = state.wizard_module_category.as_str();

    // Bounded recessed scroll region so the Cancel / Back / Review footer stays pinned cleanly
    Frame::new()
        .fill(pal.sidebar)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("wizard_modules_scroll")
                .max_height(440.0)
                .show(ui, |ui| {
                    // Helper closure for clean module rows
                    let render_module_row = |ui: &mut Ui,
                                             icon: Icon,
                                             name: &str,
                                             category: &str,
                                             desc: &str,
                                             deps: &str,
                                             enabled: &mut bool| {
                        if cat_filter != "All" && cat_filter != category {
                            return;
                        }
                        if !q.is_empty()
                            && !name.to_ascii_lowercase().contains(&q)
                            && !desc.to_ascii_lowercase().contains(&q)
                        {
                            return;
                        }
                        let resp = Frame::new()
                            .fill(if *enabled {
                                pal.surface_elevated
                            } else {
                                pal.panel
                            })
                            .corner_radius(radius::MD)
                            .stroke(Stroke::new(
                                1.0,
                                if *enabled {
                                    pal.border
                                } else {
                                    pal.border_subtle
                                },
                            ))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (ic_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        ic_r,
                                        radius::SM,
                                        if *enabled {
                                            pal.selected_bg
                                        } else {
                                            pal.sidebar
                                        },
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        ic_r.center(),
                                        16.0,
                                        icon,
                                        if *enabled {
                                            pal.accent
                                        } else {
                                            pal.text_secondary
                                        },
                                    );
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(name)
                                                    .font(type_scale::panel_title())
                                                    .color(pal.text_primary),
                                            );
                                            semantic_badge(
                                                ui,
                                                pal,
                                                category,
                                                SemanticTone::Neutral,
                                            );
                                        });
                                        ui.label(
                                            RichText::new(desc)
                                                .font(type_scale::secondary())
                                                .color(pal.text_secondary),
                                        );
                                        ui.label(
                                            RichText::new(format!("Dependencies: {deps}"))
                                                .font(type_scale::technical())
                                                .color(pal.text_muted),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        toggle_switch(ui, pal, enabled);
                                    });
                                });
                            });
                        if *enabled {
                            let r = resp.response.rect;
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(r.left() + 1.0, r.top() + 8.0),
                                    Vec2::new(3.0, (r.height() - 16.0).max(8.0)),
                                ),
                                CornerRadius::same(1),
                                pal.accent,
                            );
                        }
                        ui.add_space(6.0);
                    };

                    render_module_row(
                        ui,
                        Icon::FileCode,
                        "Rust Scripting SDK",
                        "Core Engine",
                        "Native safe Rust custom components, lifecycle hooks, and zero-overhead scripting.",
                        "aurex-core, aurex-ecs",
                        &mut state.wizard.rust_scripting,
                    );
                    render_module_row(
                        ui,
                        Icon::GitBranch,
                        "Universal Visual Blueprints 2.0",
                        "Core Engine",
                        "Node-based flow control, math, collections, events, and entity messaging.",
                        "aurex-scripting",
                        &mut state.wizard.visual_scripting,
                    );
                    render_module_row(
                        ui,
                        Icon::Globe,
                        "Living World Global Simulation",
                        "World & AI",
                        "LOD-staggered background world clock, factions, caravans, offscreen raids, and persistence.",
                        "aurex-persistence",
                        &mut state.wizard.living_world,
                    );
                    render_module_row(
                        ui,
                        Icon::Brain,
                        "Autonomous NPC Engine & Brain",
                        "World & AI",
                        "Sensory perception without cheating, episodic memories, relationships, and utility AI.",
                        "Living World",
                        &mut state.wizard.npc_engine,
                    );
                    render_module_row(
                        ui,
                        Icon::Mountain,
                        "Terrain, Voxel Digging & World Generation",
                        "World & AI",
                        "Heightmap sculpting, procedural biome graphs, Spline3D roads, and hierarchical A* nav.",
                        "aurex-world",
                        &mut state.wizard.terrain_worldgen,
                    );

                    for gm in GameplayModuleId::all() {
                        let mut enabled = state.wizard.enabled_gameplay.contains(gm);
                        render_module_row(
                            ui,
                            Icon::Gamepad,
                            gm.display_name(),
                            "Gameplay",
                            "Optional data-driven gameplay subsystem cleanly isolated from engine core.",
                            "aurex-gameplay",
                            &mut enabled,
                        );
                        if enabled {
                            state.wizard.enabled_gameplay.insert(*gm);
                        } else {
                            state.wizard.enabled_gameplay.remove(gm);
                        }
                    }
                });
        });
}

fn render_wizard_step_review(ui: &mut Ui, state: &EditorUiState, pal: &AurexPalette) {
    surface_panel(ui, pal, Some("Project Configuration Summary"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        property_row(ui, pal, "Template", 150.0, |ui| {
            ui.label(
                RichText::new(state.wizard.template.display_name())
                    .font(type_scale::body_medium())
                    .color(pal.text_primary),
            );
        });
        property_row(ui, pal, "Project Name", 150.0, |ui| {
            ui.label(
                RichText::new(&state.wizard.game_name)
                    .font(type_scale::body_medium())
                    .color(pal.text_primary),
            );
        });
        property_row(ui, pal, "Directory", 150.0, |ui| {
            ui.label(
                RichText::new(&state.wizard.location)
                    .font(type_scale::technical())
                    .color(pal.text_secondary),
            );
        });
        property_row(ui, pal, "Rendering Profile", 150.0, |ui| {
            ui.label(format!("{:?}", state.wizard.rendering_profile));
        });
        property_row(ui, pal, "Network Mode", 150.0, |ui| {
            ui.label(format!("{:?}", state.wizard.network_mode));
        });
        property_row(ui, pal, "Target Platforms", 150.0, |ui| {
            let mut p = Vec::new();
            if state.wizard.target_linux {
                p.push("Linux x64");
            }
            if state.wizard.target_windows {
                p.push("Windows x64");
            }
            ui.label(p.join(", "));
        });
        property_row(ui, pal, "Optional Modules", 150.0, |ui| {
            let mut mods = Vec::new();
            if state.wizard.rust_scripting {
                mods.push("Rust SDK");
            }
            if state.wizard.visual_scripting {
                mods.push("Blueprints 2.0");
            }
            if state.wizard.living_world {
                mods.push("Living World");
            }
            if state.wizard.npc_engine {
                mods.push("NPC Engine");
            }
            if state.wizard.terrain_worldgen {
                mods.push("Terrain & WorldGen");
            }
            for gm in &state.wizard.enabled_gameplay {
                mods.push(gm.display_name());
            }
            if mods.is_empty() {
                ui.label(
                    RichText::new("Minimal Empty Core (Zero optional modules)")
                        .color(pal.text_muted),
                );
            } else {
                ui.label(mods.join("  |  "));
            }
        });
    });
}

fn create_and_open_project(session: &mut EngineSession, state: &mut EditorUiState) {
    let req = aurex_project::CreateProjectRequest {
        name: state.wizard.game_name.clone(),
        location: PathBuf::from(&state.wizard.location),
        description: state.wizard.description.clone(),
        template: state.wizard.template,
        icon_path: if state.wizard.icon_path.trim().is_empty() {
            None
        } else {
            Some(state.wizard.icon_path.clone())
        },
        target_platforms: state.wizard.to_platforms(),
        rendering_profile: state.wizard.rendering_profile,
        network_mode: state.wizard.network_mode,
        modules: state.wizard.to_modules(),
        starter_content: state.wizard.starter_content,
        git_integration: state.wizard.git_integration,
        ai_integration: state.wizard.ai_integration,
    };
    match session.context.project_manager.create_project(req) {
        Ok((root, manifest)) => {
            state.invalidate_project_registry_cache();
            if let Err(err) = session.context.open_project_at(&root) {
                state.status_banner = format!("Created but open failed: {err}");
            } else {
                state.show_project_manager = false;
                state.wizard_step = NewGameStep::Template;
                state.active_workspace = WorkspaceKind::World;
                state.active_workspace_category = WorkspaceKind::World.category();
                state.status_banner = format!("Opened {}", manifest.name);
                state.console_logs.push(format!(
                    "Created project '{}' at {}",
                    manifest.name,
                    root.display()
                ));
            }
        }
        Err(err) => {
            state.status_banner = format!("Create failed: {err}");
        }
    }
}

/// Modern neutral Project Grid / List view (`Home`, `Recent Projects`, `All Projects`).
#[allow(clippy::too_many_lines)]
fn render_projects_view(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    let mut entries = state
        .cached_project_entries(&session.context.project_manager)
        .to_vec();

    // Clean Filter & Sort Control Bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;
        search_field(
            ui,
            &pal,
            &mut state.pm_search,
            "Search projects by name or path...",
            280.0,
        );

        egui::ComboBox::from_id_salt("pm_sort_combo")
            .selected_text(format!("Sort: {}", state.pm_sort.label()))
            .width(148.0)
            .show_ui(ui, |ui| {
                for mode in [
                    ProjectSortMode::LastOpened,
                    ProjectSortMode::NameAsc,
                    ProjectSortMode::NameDesc,
                    ProjectSortMode::Template,
                ] {
                    ui.selectable_value(&mut state.pm_sort, mode, mode.label());
                }
            });

        egui::ComboBox::from_id_salt("pm_template_filter")
            .selected_text(
                state
                    .pm_filter_template
                    .map_or("All Templates", |t| t.display_name()),
            )
            .width(136.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.pm_filter_template, None, "All Templates");
                for t in ProjectTemplateKind::all() {
                    ui.selectable_value(&mut state.pm_filter_template, Some(*t), t.display_name());
                }
            });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, &pal, Icon::RefreshCw, false, "Refresh Project Registry").clicked() {
                state.invalidate_project_registry_cache();
            }
            if icon_button(
                ui,
                &pal,
                Icon::List,
                state.pm_view_mode == ViewDisplayMode::List,
                "Compact List View",
            )
            .clicked()
            {
                state.pm_view_mode = ViewDisplayMode::List;
            }
            if icon_button(
                ui,
                &pal,
                Icon::Grid,
                state.pm_view_mode == ViewDisplayMode::Grid,
                "Card Grid View",
            )
            .clicked()
            {
                state.pm_view_mode = ViewDisplayMode::Grid;
            }
        });
    });

    ui.add_space(space::LG);

    let q = state.pm_search.trim().to_ascii_lowercase();
    entries.retain(|e| {
        let m_q = q.is_empty()
            || e.name.to_ascii_lowercase().contains(&q)
            || e.path
                .display()
                .to_string()
                .to_ascii_lowercase()
                .contains(&q);
        let m_t = state.pm_filter_template.is_none_or(|t| e.template == t);
        m_q && m_t
    });

    match state.pm_sort {
        ProjectSortMode::LastOpened => {
            entries.sort_by_key(|a| std::cmp::Reverse(a.last_opened_unix_secs));
        }
        ProjectSortMode::NameAsc => {
            entries.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            });
        }
        ProjectSortMode::NameDesc => {
            entries.sort_by(|a, b| {
                b.name
                    .to_ascii_lowercase()
                    .cmp(&a.name.to_ascii_lowercase())
            });
        }
        ProjectSortMode::Template => {
            entries.sort_by(|a, b| {
                a.template
                    .display_name()
                    .cmp(b.template.display_name())
                    .then_with(|| a.name.cmp(&b.name))
            });
        }
    }

    if entries.is_empty() {
        if empty_state(
            ui,
            &pal,
            Icon::FolderKanban,
            "No game projects found",
            "Create a standalone game project using any of the 12 modular templates, or clear active search filters.",
            Some("Create New Game"),
        ) {
            state.pm_section = ProjectManagerSection::NewGame;
            state.wizard_step = NewGameStep::Template;
        }
        return;
    }

    match state.pm_view_mode {
        ViewDisplayMode::Grid => {
            let avail_w = ui.available_width().max(480.0);
            let cols: usize = if avail_w >= 880.0 {
                3
            } else if avail_w >= 580.0 {
                2
            } else {
                1
            };
            let gap = space::LG;
            let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32)
                .floor()
                .max(260.0);
            let inner_w = (card_w - 2.0).max(240.0);

            for row in entries.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for entry in row {
                        let resp = Frame::new()
                            .fill(pal.panel)
                            .corner_radius(radius::MD)
                            .stroke(Stroke::new(1.0, pal.border))
                            .shadow(egui::Shadow {
                                offset: [0, 5],
                                blur: 14,
                                spread: 0,
                                color: pal.shadow_color(96),
                            })
                            .inner_margin(Margin::same(0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(inner_w);
                                    ui.set_max_width(inner_w);

                                    // Rich dimensional 3D studio diorama preview banner
                                    let (prev_rect, prev_resp) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 108.0),
                                        Sense::click(),
                                    );
                                    paint_template_preview(
                                        ui.painter(),
                                        prev_rect,
                                        entry.template,
                                        prev_resp.hovered(),
                                        &pal,
                                    );
                                    // Engine version mono badge in bottom-right of preview
                                    ui.painter().text(
                                        Pos2::new(prev_rect.right() - 10.0, prev_rect.bottom() - 10.0),
                                        Align2::RIGHT_BOTTOM,
                                        format!("v{}", env!("CARGO_PKG_VERSION")),
                                        type_scale::technical(),
                                        pal.text_muted,
                                    );
                                    if prev_resp.clicked() {
                                        open_project_entry(session, state, &entry.path, &entry.name);
                                    }

                                    // Metadata & Action Footer with brushed vertical shading
                                    let mut footer_grad = None;
                                    let footer_resp = Frame::new()
                                        .inner_margin(Margin::symmetric(14, 12))
                                        .show(ui, |ui| {
                                            footer_grad =
                                                Some(ui.painter().add(egui::Shape::Noop));
                                            ui.set_width((inner_w - 28.0).max(180.0));
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&entry.name)
                                                        .font(type_scale::panel_title())
                                                        .color(pal.text_primary),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        semantic_badge(
                                                            ui,
                                                            &pal,
                                                            entry.template.display_name(),
                                                            SemanticTone::Neutral,
                                                        );
                                                    },
                                                );
                                            });
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(entry.path.display().to_string())
                                                        .font(type_scale::technical())
                                                        .color(pal.text_muted),
                                                )
                                                .truncate(),
                                            );
                                            ui.add_space(10.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format_unix_relative(
                                                        entry.last_opened_unix_secs,
                                                    ))
                                                    .font(type_scale::secondary())
                                                    .color(pal.text_muted),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.spacing_mut().button_padding =
                                                            Vec2::new(8.0, 5.0);
                                                        ui.menu_button("...", |ui| {
                                                            if ui.button("Open in Editor").clicked()
                                                            {
                                                                open_project_entry(
                                                                    session,
                                                                    state,
                                                                    &entry.path,
                                                                    &entry.name,
                                                                );
                                                                ui.close();
                                                            }
                                                            if ui.button("Validate Manifest").clicked()
                                                            {
                                                                validate_project_entry(
                                                                    session,
                                                                    state,
                                                                    &entry.path,
                                                                    &entry.name,
                                                                );
                                                                ui.close();
                                                            }
                                                            if ui.button("Duplicate...").clicked() {
                                                                state.duplicate_source_input =
                                                                    entry.path.display().to_string();
                                                                state.duplicate_name_input =
                                                                    format!("{} Copy", entry.name);
                                                                state.pm_section =
                                                                    ProjectManagerSection::DuplicateProject;
                                                                ui.close();
                                                            }
                                                            if ui.button("Rename...").clicked() {
                                                                state.rename_path_input =
                                                                    entry.path.display().to_string();
                                                                state.rename_name_input =
                                                                    entry.name.clone();
                                                                state.pm_section =
                                                                    ProjectManagerSection::RenameProject;
                                                                ui.close();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(
                                                                    RichText::new("Delete Project")
                                                                        .color(pal.error),
                                                                )
                                                                .clicked()
                                                            {
                                                                state.delete_confirm_path =
                                                                    Some(entry.path.clone());
                                                                ui.close();
                                                            }
                                                        });
                                                        if secondary_button(ui, &pal, None, "Open")
                                                            .clicked()
                                                        {
                                                            open_project_entry(
                                                                session,
                                                                state,
                                                                &entry.path,
                                                                &entry.name,
                                                            );
                                                        }
                                                    },
                                                );
                                            });

                                            // Inline safe delete confirmation bar
                                            if state.delete_confirm_path.as_ref() == Some(&entry.path)
                                            {
                                                ui.add_space(8.0);
                                                ui.horizontal(|ui| {
                                                    if danger_button(
                                                        ui,
                                                        &pal,
                                                        Some(Icon::Trash),
                                                        "Confirm Delete",
                                                    )
                                                    .clicked()
                                                    {
                                                        let resp =
                                                            session.execute(CommandRequest {
                                                                command_id: "project.delete".into(),
                                                                params: json!({
                                                                    "path": entry.path.display().to_string(),
                                                                    "confirm": true,
                                                                }),
                                                                dry_run: false,
                                                                agent_id: None,
                                                                transaction_id: None,
                                                            });
                                                        state.delete_confirm_path = None;
                                                        if resp.ok {
                                                            state.invalidate_project_registry_cache();
                                                        }
                                                        state.status_banner = if resp.ok {
                                                            format!("Deleted '{}'", entry.name)
                                                        } else {
                                                            "Delete failed".to_string()
                                                        };
                                                    }
                                                    if ghost_button(ui, &pal, None, "Cancel")
                                                        .clicked()
                                                    {
                                                        state.delete_confirm_path = None;
                                                    }
                                                });
                                            }
                                        });
                                    if let Some(slot) = footer_grad {
                                        paint_frame_gradient_corners(
                                            ui.painter(),
                                            slot,
                                            footer_resp.response.rect.shrink(1.0),
                                            CornerRadius {
                                                nw: 0,
                                                ne: 0,
                                                sw: 5,
                                                se: 5,
                                            },
                                            lerp_color(pal.surface_elevated, pal.panel, 0.42),
                                            pal.gradient_bottom(pal.panel, 0.16, 0.20),
                                        );
                                    }
                                });
                            });
                        if resp.response.hovered() {
                            ui.painter().rect_stroke(
                                resp.response.rect,
                                radius::MD,
                                Stroke::new(1.0, pal.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                });
                ui.add_space(space::LG);
            }
        }
        ViewDisplayMode::List => {
            Frame::new()
                .fill(pal.panel)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for entry in &entries {
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                            ui.painter()
                                .rect_filled(ic_r, radius::SM, pal.surface_elevated);
                            paint_icon(
                                ui.painter(),
                                ic_r.center(),
                                15.0,
                                icon_for_template(entry.template),
                                pal.text_secondary,
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&entry.name)
                                        .font(type_scale::body_medium())
                                        .color(pal.text_primary),
                                );
                                ui.label(
                                    RichText::new(entry.path.display().to_string())
                                        .font(type_scale::technical())
                                        .color(pal.text_muted),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, &pal, None, "Open").clicked() {
                                    open_project_entry(session, state, &entry.path, &entry.name);
                                }
                                semantic_badge(
                                    ui,
                                    &pal,
                                    entry.template.display_name(),
                                    SemanticTone::Neutral,
                                );
                            });
                        });
                        ui.separator();
                    }
                });
        }
    }
}

fn open_project_entry(
    session: &mut EngineSession,
    state: &mut EditorUiState,
    path: &std::path::Path,
    name: &str,
) {
    match session.context.open_project_at(path) {
        Ok(()) => {
            state.invalidate_project_registry_cache();
            state.show_project_manager = false;
            state.status_banner = format!("Opened {name}");
        }
        Err(err) => {
            state.status_banner = format!("Open error: {err}");
        }
    }
}

fn validate_project_entry(
    session: &mut EngineSession,
    state: &mut EditorUiState,
    path: &std::path::Path,
    name: &str,
) {
    match session.context.project_manager.validate_project(path) {
        Ok(issues) if issues.is_empty() => {
            state.status_banner = format!("Project '{name}' validated cleanly.");
        }
        Ok(issues) => {
            state.status_banner = format!("Validation notes: {}", issues.join("; "));
        }
        Err(err) => {
            state.status_banner = format!("Validation error: {err}");
        }
    }
}

fn render_open_import(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Open Existing Project Folder"), |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Project Directory")
                    .font(type_scale::secondary())
                    .color(pal.text_secondary),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.open_path_input)
                    .desired_width(380.0)
                    .hint_text("/path/to/project"),
            );
            if secondary_button(ui, &pal, Some(Icon::FolderOpen), "Browse").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                state.open_path_input = dir.display().to_string();
            }
            if primary_button(ui, &pal, Some(Icon::ArrowRight), "Open Project").clicked() {
                let path = PathBuf::from(&state.open_path_input);
                open_project_entry(session, state, &path, &state.open_path_input.clone());
            }
        });
    });
}

fn render_duplicate_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Duplicate Project"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        property_row(ui, &pal, "Source Path", 130.0, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.duplicate_source_input).desired_width(360.0),
            );
        });
        property_row(ui, &pal, "Destination Folder", 130.0, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.duplicate_dest_input).desired_width(360.0),
            );
        });
        property_row(ui, &pal, "New Name", 130.0, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.duplicate_name_input).desired_width(240.0),
            );
        });
        ui.add_space(6.0);
        if primary_button(ui, &pal, Some(Icon::Copy), "Duplicate Project").clicked() {
            let resp = session.execute(CommandRequest {
                command_id: "project.duplicate".into(),
                params: json!({
                    "source": state.duplicate_source_input,
                    "destination_parent": state.duplicate_dest_input,
                    "new_name": state.duplicate_name_input,
                }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            if resp.ok {
                state.invalidate_project_registry_cache();
            }
            state.status_banner = if resp.ok {
                "Project duplicated cleanly.".to_string()
            } else {
                "Duplicate failed.".to_string()
            };
        }
    });
}

fn render_rename_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Rename Project"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        property_row(ui, &pal, "Project Path", 120.0, |ui| {
            ui.add(egui::TextEdit::singleline(&mut state.rename_path_input).desired_width(360.0));
        });
        property_row(ui, &pal, "New Name", 120.0, |ui| {
            ui.add(egui::TextEdit::singleline(&mut state.rename_name_input).desired_width(240.0));
        });
        ui.add_space(6.0);
        if primary_button(ui, &pal, Some(Icon::Check), "Rename Project").clicked() {
            let resp = session.execute(CommandRequest {
                command_id: "project.rename".into(),
                params: json!({
                    "path": state.rename_path_input,
                    "new_name": state.rename_name_input,
                }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            if resp.ok {
                state.invalidate_project_registry_cache();
            }
            state.status_banner = if resp.ok {
                "Project renamed.".to_string()
            } else {
                "Rename failed.".to_string()
            };
        }
    });
}

fn render_templates_gallery(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    render_wizard_step_template(ui, state, &pal);
    ui.add_space(space::MD);
    ui.separator();
    ui.add_space(space::MD);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Selected template:")
                .font(type_scale::secondary())
                .color(pal.text_muted),
        );
        ui.label(
            RichText::new(state.wizard.template.display_name())
                .font(type_scale::body_medium())
                .color(pal.text_primary),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, &pal, Some(Icon::ArrowRight), "Use Selected Template").clicked() {
                state.pm_section = ProjectManagerSection::NewGame;
                state.wizard_step = NewGameStep::Configure;
            }
        });
    });
}

fn render_asset_library_section(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    crate::asset_browser::render_asset_browser(ui, session, state, false);
}

fn render_plugin_manager(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Installed Engine Plugins"), |ui| {
        let plugins = session.simulation.plugins.list_plugins();
        if plugins.is_empty() {
            ui.label(
                RichText::new(
                    "No external plugins registered yet. Native core modules are active.",
                )
                .color(pal.text_secondary),
            );
        } else {
            for p in plugins {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&p.name).font(type_scale::body_medium()));
                    semantic_badge(ui, &pal, &p.version, SemanticTone::Neutral);
                });
            }
        }
    });
}

fn render_engine_settings(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Interface & Workstation Settings"), |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        property_row(ui, &pal, "Color Theme", 140.0, |ui| {
            ui.selectable_value(
                &mut state.theme_mode,
                EditorThemeMode::IndustrialDark,
                "Studio Dark",
            );
            ui.selectable_value(
                &mut state.theme_mode,
                EditorThemeMode::StudioLight,
                "Studio Light",
            );
        });
        property_row(ui, &pal, "UI Scale (DPI)", 140.0, |ui| {
            ui.add(egui::Slider::new(&mut state.ui_scale, 0.85..=1.40).step_by(0.05));
            ui.label(
                RichText::new(format!("{:.0}%", state.ui_scale * 100.0))
                    .font(type_scale::technical())
                    .color(pal.text_secondary),
            );
        });
        property_row(ui, &pal, "Target FPS", 140.0, |ui| {
            ui.add(egui::DragValue::new(&mut state.settings.budgets.target_fps).range(30..=360));
        });
        property_row(ui, &pal, "Auto-Save (sec)", 140.0, |ui| {
            ui.add(
                egui::DragValue::new(&mut state.settings.auto_save_interval_secs).range(10..=3600),
            );
        });
    });
}

fn render_ai_connections(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("AI & Automation Interfaces"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        property_row(ui, &pal, "Command Engine", 150.0, |ui| {
            semantic_badge(
                ui,
                &pal,
                &format!("{} Commands Online", session.engine.registry.count()),
                SemanticTone::Success,
            );
        });
        property_row(ui, &pal, "Native MCP Server", 150.0, |ui| {
            ui.label(RichText::new("dorex-mcp (JSON-RPC 2.0 stdio)").font(type_scale::technical()));
        });
        property_row(ui, &pal, "Local IPC Socket", 150.0, |ui| {
            ui.label(RichText::new("Loopback Unix Domain Socket").font(type_scale::technical()));
        });
    });
}

fn render_documentation(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(
        ui,
        &pal,
        Some("Quick Reference & Keyboard Shortcuts"),
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (keys, desc) in [
                ("Ctrl + P", "Open Global Command Palette"),
                ("RMB + WASD", "Free-fly 3D Viewport Navigation"),
                ("MMB Drag", "Pan 3D Viewport / Node Canvas"),
                ("Scroll Wheel", "Zoom Viewport / Node Canvas"),
                ("W / E / R", "Move / Rotate / Scale Transform Gizmos"),
                ("Ctrl + Z / Y", "Undo / Redo Transaction"),
            ] {
                property_row(ui, &pal, keys, 130.0, |ui| {
                    ui.label(RichText::new(desc).color(pal.text_secondary));
                });
            }
        },
    );
}
