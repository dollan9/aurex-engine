#![forbid(unsafe_code)]

//! Unified Professional Node Editor shared across Visual Scripting (Blueprints),
//! NPC Brain Editor, Material Graph, and World Generation Graph.
//! Features: neutral `#101114` canvas, scalable dot grid, pan/zoom, restrained category
//! top-stripes, input/output ports, cubic Bezier wires, minimap, searchable library,
//! comment groups, and node inspector.

use crate::icons::Icon;
use crate::state::NodeCanvasState;
use crate::theme::{AurexPalette, radius, space, type_scale};
use crate::ui_kit::{
    SemanticTone, icon_button, lerp_color, paint_bezier_wire, paint_drop_shadow,
    paint_frame_gradient, paint_recessed_well_overlay, paint_rounded_vertical_gradient,
    paint_top_bevel, search_field, secondary_button, semantic_badge, toolbar_divider,
};
use egui::{
    Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeCategory {
    Event,
    Flow,
    Action,
    Data,
    Perception,
}

impl NodeCategory {
    #[must_use]
    pub fn strip_color(self, pal: &AurexPalette) -> Color32 {
        match self {
            Self::Event => pal.error,
            Self::Flow => pal.accent,
            Self::Action => pal.success,
            Self::Data => pal.text_secondary,
            Self::Perception => pal.warning,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Event => "Event",
            Self::Flow => "Flow",
            Self::Action => "Action",
            Self::Data => "Data",
            Self::Perception => "Perception",
        }
    }
}

#[derive(Debug, Clone)]
pub struct GraphNodeView {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub category: NodeCategory,
    pub position: [f32; 2],
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub active_debug: bool,
}

#[derive(Debug, Clone)]
pub struct GraphEdgeView {
    pub from_id: String,
    pub to_id: String,
    pub from_pin: usize,
    pub to_pin: usize,
}

#[derive(Debug, Clone)]
pub struct NodeTemplateEntry {
    pub kind_id: String,
    pub title: String,
    pub category: NodeCategory,
    pub description: String,
}

#[derive(Debug, Default)]
pub struct NodeEditorAction {
    pub spawn_template: Option<String>,
    pub delete_selected: Option<String>,
    pub moved_node: Option<(String, [f32; 2])>,
}

/// Renders the full 3-pane professional Node Editor (Library | Interactive Canvas + Minimap | Inspector).
#[allow(clippy::too_many_lines)]
pub fn render_node_editor(
    ui: &mut Ui,
    pal: &AurexPalette,
    id_salt: &str,
    canvas_state: &mut NodeCanvasState,
    nodes: &[GraphNodeView],
    edges: &[GraphEdgeView],
    library: &[NodeTemplateEntry],
) -> NodeEditorAction {
    let mut action = NodeEditorAction::default();

    // Compact Graph Toolbar
    let mut gbar_grad = None;
    let gbar = Frame::new()
        .fill(pal.surface_elevated)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            gbar_grad = Some(ui.painter().add(egui::Shape::Noop));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_button(
                    ui,
                    pal,
                    Icon::Layers,
                    canvas_state.show_library,
                    "Toggle Node Library",
                )
                .clicked()
                {
                    canvas_state.show_library = !canvas_state.show_library;
                }
                if icon_button(
                    ui,
                    pal,
                    Icon::Sliders,
                    canvas_state.show_inspector,
                    "Toggle Node Inspector",
                )
                .clicked()
                {
                    canvas_state.show_inspector = !canvas_state.show_inspector;
                }
                if icon_button(
                    ui,
                    pal,
                    Icon::Map,
                    canvas_state.show_minimap,
                    "Toggle Minimap",
                )
                .clicked()
                {
                    canvas_state.show_minimap = !canvas_state.show_minimap;
                }
                toolbar_divider(ui, pal);
                if secondary_button(ui, pal, None, "-").clicked() {
                    canvas_state.zoom = (canvas_state.zoom - 0.1).clamp(0.5, 2.0);
                }
                ui.label(
                    RichText::new(format!("{:.0}%", canvas_state.zoom * 100.0))
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                );
                if secondary_button(ui, pal, None, "+").clicked() {
                    canvas_state.zoom = (canvas_state.zoom + 0.1).clamp(0.5, 2.0);
                }
                if secondary_button(ui, pal, Some(Icon::Maximize), "Fit").clicked() {
                    canvas_state.pan = [0.0, 0.0];
                    canvas_state.zoom = 1.0;
                }
                toolbar_divider(ui, pal);
                if secondary_button(ui, pal, Some(Icon::Plus), "Comment Group").clicked() {
                    let idx = canvas_state.comment_groups.len() + 1;
                    canvas_state.comment_groups.push((
                        format!("Group {idx}"),
                        [40.0 + (idx as f32) * 24.0, 40.0 + (idx as f32) * 18.0],
                        [280.0, 140.0],
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} nodes | {} wires", nodes.len(), edges.len()))
                            .font(type_scale::technical())
                            .color(pal.text_muted),
                    );
                });
            });
        });
    if let Some(slot) = gbar_grad {
        paint_frame_gradient(
            ui.painter(),
            slot,
            gbar.response.rect.shrink(1.0),
            5.0,
            pal.gradient_top(pal.surface_elevated, 0.05),
            pal.gradient_bottom(pal.sidebar, 0.12, 0.18),
        );
    }
    paint_top_bevel(ui.painter(), gbar.response.rect, 4.0, 24);

    ui.add_space(space::SM);

    let total_w = ui.available_width().max(520.0);
    let lib_w = if canvas_state.show_library && total_w > 640.0 {
        172.0
    } else {
        0.0
    };
    let insp_w = if canvas_state.show_inspector && total_w > 780.0 {
        186.0
    } else {
        0.0
    };
    let canvas_w = (total_w - lib_w - insp_w - 16.0).max(280.0);
    let canvas_h = ui.available_height().clamp(300.0, 440.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;

        // 1. Searchable Node Library Sidebar
        if lib_w > 0.0 {
            let mut lib_grad = None;
            let lib_frame = Frame::new()
                .fill(pal.panel)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    lib_grad = Some(ui.painter().add(egui::Shape::Noop));
                    ui.set_width(lib_w - 18.0);
                    ui.set_min_height(canvas_h - 18.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Node Library")
                                .font(type_scale::panel_title())
                                .color(pal.text_primary),
                        );
                        ui.add_space(6.0);
                        search_field(
                            ui,
                            pal,
                            &mut canvas_state.search_query,
                            "Search nodes...",
                            lib_w - 18.0,
                        );
                        ui.add_space(6.0);
                        let q = canvas_state.search_query.trim().to_ascii_lowercase();
                        ScrollArea::vertical()
                            .id_salt(format!("{id_salt}_lib"))
                            .max_height(canvas_h - 86.0)
                            .show(ui, |ui| {
                                for entry in library {
                                    if !q.is_empty()
                                        && !entry.title.to_ascii_lowercase().contains(&q)
                                        && !entry.category.label().to_ascii_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    let (row_r, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 28.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    if resp.hovered() {
                                        p.rect_filled(row_r, radius::SM, pal.hover_bg);
                                    }
                                    // Subtle 3px category bar
                                    p.rect_filled(
                                        Rect::from_min_size(
                                            Pos2::new(row_r.left() + 3.0, row_r.top() + 5.0),
                                            Vec2::new(2.5, row_r.height() - 10.0),
                                        ),
                                        CornerRadius::same(1),
                                        entry.category.strip_color(pal),
                                    );
                                    p.text(
                                        Pos2::new(row_r.left() + 12.0, row_r.center().y),
                                        Align2::LEFT_CENTER,
                                        &entry.title,
                                        type_scale::secondary(),
                                        pal.text_primary,
                                    );
                                    if resp.on_hover_text(&entry.description).clicked() {
                                        action.spawn_template = Some(entry.kind_id.clone());
                                    }
                                }
                            });
                    });
                });
            if let Some(slot) = lib_grad {
                paint_frame_gradient(
                    ui.painter(),
                    slot,
                    lib_frame.response.rect.shrink(1.0),
                    5.0,
                    lerp_color(pal.surface_elevated, pal.panel, 0.55),
                    pal.gradient_bottom(pal.sidebar, 0.14, 0.20),
                );
            }
            paint_top_bevel(ui.painter(), lib_frame.response.rect, 4.0, 22);
        }

        // 2. Main Interactive Node Graph Canvas
        let (canvas_rect, canvas_resp) =
            ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), Sense::click_and_drag());
        if canvas_resp.dragged_by(egui::PointerButton::Middle)
            || (canvas_resp.dragged_by(egui::PointerButton::Primary)
                && ui.ctx().input(|i| i.modifiers.alt))
        {
            let delta = canvas_resp.drag_delta();
            canvas_state.pan[0] += delta.x;
            canvas_state.pan[1] += delta.y;
        }
        if canvas_resp.hovered() {
            let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                canvas_state.zoom = (canvas_state.zoom + scroll * 0.0015).clamp(0.5, 2.0);
            }
        }

        let painter = ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, radius::MD, pal.bg);
        paint_rounded_vertical_gradient(
            &painter,
            Rect::from_min_size(canvas_rect.min, Vec2::new(canvas_rect.width(), 44.0)),
            CornerRadius {
                nw: 6,
                ne: 6,
                sw: 0,
                se: 0,
            },
            pal.shadow_color(110),
            Color32::TRANSPARENT,
        );
        paint_recessed_well_overlay(&painter, canvas_rect);
        painter.rect_stroke(
            canvas_rect,
            radius::MD,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );

        let zoom = canvas_state.zoom;
        let pan = Vec2::new(canvas_state.pan[0], canvas_state.pan[1]);
        let to_screen = |wx: f32, wy: f32| -> Pos2 {
            Pos2::new(
                canvas_rect.left() + pan.x + wx * zoom,
                canvas_rect.top() + pan.y + wy * zoom,
            )
        };

        // Unreal Engine 5-style dual-scale Blueprint graph grid (minor + major lines)
        let step = (20.0 * zoom).clamp(12.0, 40.0);
        let major_step = step * 4.0;
        let minor_col = pal.grid_line_color(false);
        let major_col = pal.grid_line_color(true);

        let ox = canvas_rect.left() + pan.x.rem_euclid(step);
        let oy = canvas_rect.top() + pan.y.rem_euclid(step);
        let mut gx = ox;
        while gx < canvas_rect.right() {
            painter.line_segment(
                [
                    Pos2::new(gx, canvas_rect.top()),
                    Pos2::new(gx, canvas_rect.bottom()),
                ],
                Stroke::new(1.0, minor_col),
            );
            gx += step;
        }
        let mut gy = oy;
        while gy < canvas_rect.bottom() {
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), gy),
                    Pos2::new(canvas_rect.right(), gy),
                ],
                Stroke::new(1.0, minor_col),
            );
            gy += step;
        }

        let mox = canvas_rect.left() + pan.x.rem_euclid(major_step);
        let moy = canvas_rect.top() + pan.y.rem_euclid(major_step);
        let mut mgx = mox;
        while mgx < canvas_rect.right() {
            painter.line_segment(
                [
                    Pos2::new(mgx, canvas_rect.top()),
                    Pos2::new(mgx, canvas_rect.bottom()),
                ],
                Stroke::new(1.0, major_col),
            );
            mgx += major_step;
        }
        let mut mgy = moy;
        while mgy < canvas_rect.bottom() {
            painter.line_segment(
                [
                    Pos2::new(canvas_rect.left(), mgy),
                    Pos2::new(canvas_rect.right(), mgy),
                ],
                Stroke::new(1.0, major_col),
            );
            mgy += major_step;
        }

        // Comment Groups (subtle backdrop frames)
        for (title, pos, sz) in &canvas_state.comment_groups {
            if title == "Main Execution Flow" && id_salt != "bp_graph_canvas" {
                continue;
            }
            let g_rect = Rect::from_min_size(
                to_screen(pos[0], pos[1]),
                Vec2::new(sz[0] * zoom, sz[1] * zoom),
            );
            painter.rect_filled(
                g_rect,
                radius::MD,
                Color32::from_rgba_unmultiplied(
                    pal.surface_elevated.r(),
                    pal.surface_elevated.g(),
                    pal.surface_elevated.b(),
                    65,
                ),
            );
            painter.rect_stroke(
                g_rect,
                radius::MD,
                Stroke::new(1.0, pal.border_subtle),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(g_rect.left() + 8.0, g_rect.top() + 10.0),
                Align2::LEFT_CENTER,
                title,
                type_scale::technical(),
                pal.text_muted,
            );
        }

        let node_w = 136.0 * zoom;
        let header_h = 26.0 * zoom;

        // Precompute node rects for wire routing
        let mut node_rects: Vec<(&GraphNodeView, Rect)> = Vec::with_capacity(nodes.len());
        for node in nodes {
            let pin_rows = node.inputs.len().max(node.outputs.len()).max(1) as f32;
            let has_inline_preview = node.inputs.is_empty()
                && (node.subtitle.starts_with("RGB (") || node.subtitle.starts_with("Scalar = "));
            let extra_h = if has_inline_preview { 18.0 } else { 0.0 };
            let node_h = header_h + (pin_rows * 20.0 + 12.0 + extra_h) * zoom;
            let rect = Rect::from_min_size(
                to_screen(node.position[0], node.position[1]),
                Vec2::new(node_w, node_h),
            );
            node_rects.push((node, rect));
        }

        // Paint cubic Bezier wires
        for edge in edges {
            if let (Some((n_from, r_from)), Some((n_to, r_to))) = (
                node_rects.iter().find(|(n, _)| n.id == edge.from_id),
                node_rects.iter().find(|(n, _)| n.id == edge.to_id),
            ) {
                let from_idx = edge.from_pin.min(n_from.outputs.len().saturating_sub(1));
                let to_idx = edge.to_pin.min(n_to.inputs.len().saturating_sub(1));
                let p_from = Pos2::new(
                    r_from.right() - 4.0 * zoom,
                    r_from.top() + header_h + (14.0 + from_idx as f32 * 20.0) * zoom,
                );
                let p_to = Pos2::new(
                    r_to.left() + 4.0 * zoom,
                    r_to.top() + header_h + (14.0 + to_idx as f32 * 20.0) * zoom,
                );
                let sel = canvas_state.selected_node_id.as_deref() == Some(&edge.from_id)
                    || canvas_state.selected_node_id.as_deref() == Some(&edge.to_id);
                paint_bezier_wire(
                    &painter,
                    p_from,
                    p_to,
                    if sel { pal.accent } else { pal.text_secondary },
                    sel,
                );
            }
        }

        // Paint restrained dark workstation nodes
        for (node, rect) in &node_rects {
            let selected = canvas_state.selected_node_id.as_deref() == Some(node.id.as_str());
            let node_resp = ui.interact(
                *rect,
                ui.make_persistent_id(format!("{id_salt}_node_{}", node.id)),
                Sense::click_and_drag(),
            );
            if node_resp.clicked() {
                canvas_state.selected_node_id = Some(node.id.clone());
            }
            if node_resp.dragged_by(egui::PointerButton::Primary) {
                let d = node_resp.drag_delta();
                action.moved_node = Some((
                    node.id.clone(),
                    [node.position[0] + d.x / zoom, node.position[1] + d.y / zoom],
                ));
            }

            // Layered 2-stage drop shadow
            paint_drop_shadow(&painter, *rect, radius::MD, 3.2);

            // Body with subtle machined vertical shading
            painter.rect_filled(*rect, radius::MD, pal.panel);
            paint_rounded_vertical_gradient(
                &painter,
                rect.shrink(1.0),
                CornerRadius::same(5),
                pal.gradient_top(pal.panel, 0.04),
                pal.gradient_bottom(pal.panel, 0.16, 0.20),
            );

            // UE5-style glossy-matte tinted node header with specular top edge
            let strip_col = node.category.strip_color(pal);
            let hdr_fill = lerp_color(pal.surface_elevated, strip_col, 0.22);
            let hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
            painter.rect_filled(
                hdr_rect,
                CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                },
                hdr_fill,
            );
            paint_rounded_vertical_gradient(
                &painter,
                hdr_rect.shrink(1.0),
                CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 0,
                    se: 0,
                },
                pal.gradient_top(hdr_fill, 0.10),
                pal.gradient_bottom(hdr_fill, 0.16, 0.18),
            );

            // Crisp 2.5px category indicator strip + specular catch-light at top of node
            let strip = Rect::from_min_size(
                Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
                Vec2::new(rect.width() - 2.0, 2.5),
            );
            painter.rect_filled(strip, CornerRadius::same(1), strip_col);
            paint_top_bevel(&painter, hdr_rect, 4.0, 44);

            // Header divider
            painter.line_segment(
                [
                    Pos2::new(rect.left(), hdr_rect.bottom()),
                    Pos2::new(rect.right(), hdr_rect.bottom()),
                ],
                Stroke::new(1.0, pal.border_subtle),
            );

            // Outer selection or idle outline
            let border_col = if selected {
                pal.accent
            } else if node.active_debug {
                pal.success
            } else {
                pal.border
            };
            painter.rect_stroke(
                *rect,
                radius::MD,
                Stroke::new(if selected { 1.6 } else { 1.0 }, border_col),
                egui::StrokeKind::Inside,
            );

            // Node title
            painter.text(
                Pos2::new(rect.left() + 10.0 * zoom, hdr_rect.center().y + 1.0),
                Align2::LEFT_CENTER,
                &node.title,
                egui::FontId::new(
                    (12.5 * zoom).clamp(9.0, 16.0),
                    type_scale::semibold_family(),
                ),
                pal.text_primary,
            );

            // Input sockets (UE5 directional Exec arrow for execution pins)
            for (idx, pin) in node.inputs.iter().enumerate() {
                let py = hdr_rect.bottom() + (14.0 + idx as f32 * 20.0) * zoom;
                let socket = Pos2::new(rect.left() + 9.0 * zoom, py);
                if pin.eq_ignore_ascii_case("exec") {
                    let s = 4.5 * zoom;
                    let tri = vec![
                        Pos2::new(socket.x - s * 0.7, socket.y - s),
                        Pos2::new(socket.x + s * 0.2, socket.y - s),
                        Pos2::new(socket.x + s, socket.y),
                        Pos2::new(socket.x + s * 0.2, socket.y + s),
                        Pos2::new(socket.x - s * 0.7, socket.y + s),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri,
                        pal.text_primary,
                        Stroke::new(1.0, pal.text_primary),
                    ));
                } else {
                    painter.circle_filled(socket, 4.0 * zoom, pal.panel);
                    painter.circle_stroke(socket, 4.0 * zoom, Stroke::new(1.4, pal.accent));
                }
                painter.text(
                    Pos2::new(rect.left() + 19.0 * zoom, py),
                    Align2::LEFT_CENTER,
                    pin,
                    egui::FontId::new(
                        (11.0 * zoom).clamp(8.5, 14.0),
                        egui::FontFamily::Proportional,
                    ),
                    pal.text_secondary,
                );
            }

            // Output sockets (UE5 directional Exec arrow for execution pins)
            for (idx, pin) in node.outputs.iter().enumerate() {
                let py = hdr_rect.bottom() + (14.0 + idx as f32 * 20.0) * zoom;
                let socket = Pos2::new(rect.right() - 9.0 * zoom, py);
                if pin.eq_ignore_ascii_case("then") || pin.eq_ignore_ascii_case("exec") {
                    let s = 4.5 * zoom;
                    let tri = vec![
                        Pos2::new(socket.x - s * 0.7, socket.y - s),
                        Pos2::new(socket.x + s * 0.2, socket.y - s),
                        Pos2::new(socket.x + s, socket.y),
                        Pos2::new(socket.x + s * 0.2, socket.y + s),
                        Pos2::new(socket.x - s * 0.7, socket.y + s),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri,
                        pal.text_primary,
                        Stroke::new(1.0, pal.text_primary),
                    ));
                } else {
                    painter.circle_filled(socket, 4.0 * zoom, pal.panel);
                    painter.circle_stroke(socket, 4.0 * zoom, Stroke::new(1.4, strip_col));
                }
                painter.text(
                    Pos2::new(rect.right() - 19.0 * zoom, py),
                    Align2::RIGHT_CENTER,
                    pin,
                    egui::FontId::new(
                        (11.0 * zoom).clamp(8.5, 14.0),
                        egui::FontFamily::Proportional,
                    ),
                    pal.text_secondary,
                );
            }

            // Inline material swatch / scalar meter inside data parameter nodes
            if node.inputs.is_empty() {
                if let Some(rgb_str) = node
                    .subtitle
                    .strip_prefix("RGB (")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    let mut comps = rgb_str.split(',').filter_map(|p| p.trim().parse::<f32>().ok());
                    if let (Some(r), Some(g), Some(b)) = (comps.next(), comps.next(), comps.next())
                    {
                        let sw_col = Color32::from_rgb(
                            (r.clamp(0.0, 1.0) * 255.0) as u8,
                            (g.clamp(0.0, 1.0) * 255.0) as u8,
                            (b.clamp(0.0, 1.0) * 255.0) as u8,
                        );
                        let sw_rect = Rect::from_min_max(
                            Pos2::new(rect.left() + 8.0 * zoom, rect.bottom() - 20.0 * zoom),
                            Pos2::new(rect.right() - 8.0 * zoom, rect.bottom() - 6.0 * zoom),
                        );
                        painter.rect_filled(sw_rect, radius::SM, sw_col);
                        paint_top_bevel(&painter, sw_rect, 2.0, 48);
                        painter.rect_stroke(
                            sw_rect,
                            radius::SM,
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
                            egui::StrokeKind::Inside,
                        );
                    }
                } else if let Some(val_str) = node.subtitle.strip_prefix("Scalar = ")
                    && let Ok(val) = val_str.trim().parse::<f32>()
                {
                    let bar_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 8.0 * zoom, rect.bottom() - 18.0 * zoom),
                        Pos2::new(rect.right() - 8.0 * zoom, rect.bottom() - 6.0 * zoom),
                    );
                    painter.rect_filled(bar_rect, radius::SM, pal.input_bg);
                    let fill_w = (bar_rect.width() - 2.0) * val.clamp(0.0, 1.0);
                    if fill_w > 1.0 {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(bar_rect.left() + 1.0, bar_rect.top() + 1.0),
                                Vec2::new(fill_w, (bar_rect.height() - 2.0).max(2.0)),
                            ),
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(
                                pal.accent.r(),
                                pal.accent.g(),
                                pal.accent.b(),
                                120,
                            ),
                        );
                    }
                    painter.rect_stroke(
                        bar_rect,
                        radius::SM,
                        Stroke::new(1.0, pal.border_subtle),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        bar_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{val:.2}"),
                        egui::FontId::new(
                            (9.5 * zoom).clamp(8.0, 12.0),
                            egui::FontFamily::Monospace,
                        ),
                        pal.text_primary,
                    );
                }
            }
        }

        // Bottom-right Minimap overlay
        if canvas_state.show_minimap && canvas_rect.width() > 260.0 {
            let mm_size = Vec2::new(112.0, 68.0);
            let mm_rect = Rect::from_min_size(
                Pos2::new(
                    canvas_rect.right() - mm_size.x - 10.0,
                    canvas_rect.bottom() - mm_size.y - 10.0,
                ),
                mm_size,
            );
            paint_drop_shadow(&painter, mm_rect, radius::SM, 2.4);
            painter.rect_filled(mm_rect, radius::SM, pal.overlay_fill(236));
            paint_top_bevel(&painter, mm_rect, 3.0, 26);
            painter.rect_stroke(
                mm_rect,
                radius::SM,
                Stroke::new(1.0, pal.border),
                egui::StrokeKind::Inside,
            );
            for (node, _) in &node_rects {
                let mx = mm_rect.left()
                    + 8.0
                    + (node.position[0] / 800.0).clamp(0.0, 0.85) * (mm_size.x - 16.0);
                let my = mm_rect.top()
                    + 8.0
                    + (node.position[1] / 500.0).clamp(0.0, 0.8) * (mm_size.y - 16.0);
                let col = if canvas_state.selected_node_id.as_deref() == Some(node.id.as_str()) {
                    pal.accent
                } else {
                    pal.text_muted
                };
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(mx, my), Vec2::new(14.0, 8.0)),
                    CornerRadius::same(1),
                    col,
                );
            }
        }

        // 3. Node Inspector Sidebar
        if insp_w > 0.0 {
            let mut insp_grad = None;
            let insp_frame = Frame::new()
                .fill(pal.panel)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    insp_grad = Some(ui.painter().add(egui::Shape::Noop));
                    ui.set_width(insp_w - 22.0);
                    ui.set_min_height(canvas_h - 22.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Node Inspector")
                                .font(type_scale::panel_title())
                                .color(pal.text_primary),
                        );
                        ui.add_space(space::SM);
                        if let Some(sel_id) = &canvas_state.selected_node_id
                            && let Some(node) = nodes.iter().find(|n| &n.id == sel_id)
                        {
                            ui.label(
                                RichText::new(&node.title)
                                    .font(type_scale::body_medium())
                                    .color(pal.text_primary),
                            );
                            ui.add_space(4.0);
                            semantic_badge(ui, pal, node.category.label(), SemanticTone::Neutral);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("ID: {}", node.id))
                                    .font(type_scale::technical())
                                    .color(pal.text_muted),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Pos: ({:.0}, {:.0})",
                                    node.position[0], node.position[1]
                                ))
                                .font(type_scale::technical())
                                .color(pal.text_muted),
                            );
                            if !node.subtitle.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(&node.subtitle)
                                        .font(type_scale::secondary())
                                        .color(pal.text_secondary),
                                );
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "Inputs: {}  |  Outputs: {}",
                                    node.inputs.len(),
                                    node.outputs.len()
                                ))
                                .font(type_scale::secondary())
                                .color(pal.text_secondary),
                            );
                            ui.add_space(12.0);
                            if secondary_button(ui, pal, Some(Icon::Trash), "Delete Node").clicked()
                            {
                                action.delete_selected = Some(node.id.clone());
                            }
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Select any node on the canvas to inspect its ID, coordinates, and sockets.")
                                        .font(type_scale::secondary())
                                        .color(pal.text_muted),
                                )
                                .wrap(),
                            );
                        }
                    });
                });
            if let Some(slot) = insp_grad {
                paint_frame_gradient(
                    ui.painter(),
                    slot,
                    insp_frame.response.rect.shrink(1.0),
                    5.0,
                    lerp_color(pal.surface_elevated, pal.panel, 0.55),
                    pal.gradient_bottom(pal.sidebar, 0.14, 0.20),
                );
            }
            paint_top_bevel(ui.painter(), insp_frame.response.rect, 4.0, 22);
        }
    });

    action
}
