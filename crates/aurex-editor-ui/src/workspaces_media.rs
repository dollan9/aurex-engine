#![forbid(unsafe_code)]

//! Redesigned Media, Character, Animation, UI Designer, Audio, Effects, and Material Graph workspaces.
//! Built exclusively with the unified Dorex Engine design system and component library.

use crate::icons::Icon;
use crate::node_editor::{
    GraphEdgeView, GraphNodeView, NodeCategory, NodeTemplateEntry, render_node_editor,
};
use crate::state::EditorUiState;
use crate::theme::{space, type_scale};
use crate::ui_kit::{
    SemanticTone, meter_bar, panel_section, primary_button, property_row, secondary_button,
    semantic_badge, surface_panel, toggle_switch,
};
use aurex_audio::AudioBus;
use aurex_gameplay::{RuntimeUiWidget, RuntimeUiWidgetKind};
use aurex_rendering::{MaterialNode, MaterialNodeKind};
use egui::{DragValue, RichText, Ui};
use glam::Vec3;

pub fn render_animation_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();

    panel_section(
        ui,
        &pal,
        "ws_anim_blend",
        Icon::Film,
        "1D Locomotion Blend Tree",
        true,
        None,
        |ui| {
            property_row(ui, &pal, "Blend Speed (m/s)", 130.0, |ui| {
                ui.add(egui::Slider::new(&mut state.anim_blend_speed, 0.0..=8.0));
            });
            let weights = state.anim_blend_tree.weights_for(state.anim_blend_speed);
            ui.add_space(6.0);
            for (clip, w) in weights {
                property_row(ui, &pal, clip, 130.0, |ui| {
                    meter_bar(ui, &pal, &format!("{:.0}%", w * 100.0), w, pal.accent);
                });
            }
        },
    );

    ui.add_space(space::SM);

    panel_section(
        ui,
        &pal,
        "ws_anim_ik",
        Icon::Sliders,
        "2-Bone Inverse Kinematics Solver",
        true,
        None,
        |ui| {
            property_row(ui, &pal, "Target XYZ", 130.0, |ui| {
                ui.add(DragValue::new(&mut state.anim_ik_target[0]).speed(0.05));
                ui.add(DragValue::new(&mut state.anim_ik_target[1]).speed(0.05));
                ui.add(DragValue::new(&mut state.anim_ik_target[2]).speed(0.05));
            });
            let (mid, end) = aurex_animation::solve_two_bone_ik(
                Vec3::ZERO,
                Vec3::from_array(state.anim_ik_target),
                0.45,
                0.45,
                Vec3::Z,
            );
            property_row(ui, &pal, "Solved Joints", 130.0, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Mid ({:.2}, {:.2}, {:.2})   End ({:.2}, {:.2}, {:.2})",
                        mid.x, mid.y, mid.z, end.x, end.y, end.z
                    ))
                    .font(type_scale::technical())
                    .color(pal.text_secondary),
                );
            });
        },
    );
}

pub fn render_characters_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();

    panel_section(
        ui,
        &pal,
        "ws_char_tpl",
        Icon::User,
        "Modular Character Rig & Locomotion",
        true,
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            property_row(ui, &pal, "Template Name", 130.0, |ui| {
                ui.text_edit_singleline(&mut state.char_template.name);
            });
            property_row(ui, &pal, "Height (m)", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.char_template.height_m,
                    1.2..=2.3,
                ));
            });
            property_row(ui, &pal, "Walk / Run (m/s)", 130.0, |ui| {
                ui.add(DragValue::new(&mut state.char_template.movement_speed_walk).speed(0.1));
                ui.add(DragValue::new(&mut state.char_template.movement_speed_run).speed(0.1));
            });
            ui.horizontal(|ui| {
                if primary_button(ui, &pal, Some(Icon::Check), "Validate Against Skeleton")
                    .clicked()
                {
                    match state
                        .char_template
                        .validate_against_skeleton(&state.anim_skeleton)
                    {
                        Ok(()) => state.char_validation_msg = "Rig valid".to_string(),
                        Err(e) => state.char_validation_msg = format!("Invalid: {e}"),
                    }
                }
                semantic_badge(ui, &pal, &state.char_validation_msg, SemanticTone::Success);
            });
        },
    );

    ui.add_space(space::SM);
    surface_panel(ui, &pal, Some("Equipment Sockets"), |ui| {
        for sock in &state.char_template.sockets {
            property_row(ui, &pal, &sock.name, 120.0, |ui| {
                semantic_badge(ui, &pal, &sock.bone_name, SemanticTone::Neutral);
                ui.label(
                    RichText::new(format!("offset={:?}", sock.offset))
                        .font(type_scale::technical())
                        .color(pal.text_muted),
                );
            });
        }
    });
}

pub fn render_ui_designer_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();

    panel_section(
        ui,
        &pal,
        "ws_ui_canvas",
        Icon::Layout,
        "Runtime UI Canvas & Widget Palette",
        true,
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            property_row(ui, &pal, "Canvas ID", 110.0, |ui| {
                ui.text_edit_singleline(&mut state.ui_canvas.id);
                if secondary_button(ui, &pal, Some(Icon::RefreshCw), "Recompute 1280x720").clicked()
                {
                    state.ui_canvas.compute_layout(1280.0, 720.0);
                }
            });
            property_row(ui, &pal, "Add Widget", 110.0, |ui| {
                ui.text_edit_singleline(&mut state.ui_new_widget_id);
                let kinds = [
                    ("Panel", RuntimeUiWidgetKind::Panel),
                    ("Text", RuntimeUiWidgetKind::Text),
                    ("Button", RuntimeUiWidgetKind::Button),
                    ("ProgressBar", RuntimeUiWidgetKind::ProgressBar),
                ];
                egui::ComboBox::from_id_salt("ui_designer_widget_kind")
                    .selected_text(kinds[state.ui_new_widget_kind % kinds.len()].0)
                    .show_ui(ui, |ui| {
                        for (idx, (label, _)) in kinds.iter().enumerate() {
                            ui.selectable_value(&mut state.ui_new_widget_kind, idx, *label);
                        }
                    });
                if primary_button(ui, &pal, Some(Icon::Plus), "Add").clicked() {
                    let kind = kinds[state.ui_new_widget_kind % kinds.len()].1;
                    if state
                        .ui_canvas
                        .add_widget(
                            None,
                            RuntimeUiWidget::new(state.ui_new_widget_id.clone(), kind),
                        )
                        .is_ok()
                    {
                        state.ui_canvas.compute_layout(1280.0, 720.0);
                    }
                }
            });
        },
    );

    ui.add_space(space::SM);
    surface_panel(ui, &pal, Some("Active Layout Hierarchy"), |ui| {
        for (id, w) in &state.ui_canvas.widgets {
            property_row(ui, &pal, id, 140.0, |ui| {
                semantic_badge(ui, &pal, &format!("{:?}", w.kind), SemanticTone::Neutral);
                ui.label(
                    RichText::new(format!(
                        "[{:.0}, {:.0}, {:.0}x{:.0}]",
                        w.computed_rect.x,
                        w.computed_rect.y,
                        w.computed_rect.width,
                        w.computed_rect.height
                    ))
                    .font(type_scale::technical())
                    .color(pal.text_muted),
                );
            });
        }
    });
}

pub fn render_audio_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();

    panel_section(
        ui,
        &pal,
        "ws_audio_mixer",
        Icon::Volume,
        "Bus Mixer & Dialogue Ducking",
        true,
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            property_row(ui, &pal, "Dialogue Ducking", 130.0, |ui| {
                toggle_switch(ui, &pal, &mut state.audio_mixer.dialogue_active);
                ui.add(egui::Slider::new(
                    &mut state.audio_mixer.ducking_db,
                    -36.0..=0.0,
                ));
                ui.label(
                    RichText::new("dB")
                        .font(type_scale::technical())
                        .color(pal.text_muted),
                );
            });
            ui.separator();
            for bus in AudioBus::all() {
                property_row(ui, &pal, &format!("{bus:?}"), 90.0, |ui| {
                    let mut vol = state.audio_mixer.bus_volume(bus);
                    if ui.add(egui::Slider::new(&mut vol, 0.0..=2.0)).changed() {
                        state.audio_mixer.set_bus_volume(bus, vol);
                    }
                    let mut muted = state.audio_mixer.is_bus_muted(bus);
                    if ui.checkbox(&mut muted, "Mute").changed() {
                        state.audio_mixer.set_bus_muted(bus, muted);
                    }
                    let eff = state.audio_mixer.effective_bus_gain(bus);
                    meter_bar(
                        ui,
                        &pal,
                        &format!("{eff:.2}"),
                        (eff * 0.5).clamp(0.0, 1.0),
                        if muted { pal.text_muted } else { pal.success },
                    );
                });
            }
        },
    );

    ui.add_space(space::SM);
    panel_section(
        ui,
        &pal,
        "ws_audio_spatial",
        Icon::Compass,
        "3D Spatial Emitter Attenuation",
        true,
        None,
        |ui| {
            property_row(ui, &pal, "Emitter XYZ", 110.0, |ui| {
                ui.add(DragValue::new(&mut state.audio_emitter_pos[0]).speed(0.2));
                ui.add(DragValue::new(&mut state.audio_emitter_pos[1]).speed(0.2));
                ui.add(DragValue::new(&mut state.audio_emitter_pos[2]).speed(0.2));
                ui.checkbox(&mut state.audio_emitter_occluded, "Occluded");
            });
            let dist = Vec3::from_array(state.audio_emitter_pos).length();
            let atten = (1.0 - (dist / state.audio_emitter_max_dist.max(1.0))).clamp(0.0, 1.0)
                * if state.audio_emitter_occluded {
                    0.35
                } else {
                    1.0
                };
            property_row(ui, &pal, "Attenuation", 110.0, |ui| {
                meter_bar(
                    ui,
                    &pal,
                    &format!("{dist:.1}m | {atten:.2}"),
                    atten,
                    pal.accent,
                );
            });
        },
    );
}

pub fn render_effects_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    panel_section(
        ui,
        &pal,
        "ws_vfx",
        Icon::Flame,
        "GPU Particle Emitter",
        true,
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            property_row(ui, &pal, "Emit Rate (p/s)", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.vfx_runtime.config.emit_rate,
                    0.0..=120.0,
                ));
            });
            property_row(ui, &pal, "Lifetime (s)", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.vfx_runtime.config.lifetime_secs,
                    0.2..=6.0,
                ));
            });
            property_row(ui, &pal, "Initial Speed", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.vfx_runtime.config.initial_speed,
                    0.1..=15.0,
                ));
            });
            ui.horizontal(|ui| {
                if primary_button(ui, &pal, Some(Icon::StepForward), "Step +0.1s").clicked() {
                    state.vfx_runtime.step(0.1);
                }
                if secondary_button(ui, &pal, Some(Icon::RefreshCw), "Clear").clicked() {
                    state.vfx_runtime.particles.clear();
                }
                ui.label(
                    RichText::new(format!("Active: {}", state.vfx_runtime.particles.len()))
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                );
            });
        },
    );
}

/// Shared Node Editor view for PBR Material Graph.
pub fn render_material_graph_actions(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    let eval = state.material_graph.evaluate_pbr_params();

    // Dimensional live 3D-shaded PBR material preview studio strip
    let mut strip_grad = None;
    let strip_resp = egui::Frame::new()
        .fill(pal.panel)
        .corner_radius(crate::theme::radius::MD)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: pal.shadow_color(86),
        })
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            strip_grad = Some(ui.painter().add(egui::Shape::Noop));
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (stage_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(86.0, 68.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(stage_rect, crate::theme::radius::SM, pal.input_bg);
                let floor_y = stage_rect.top() + stage_rect.height() * 0.66;
                let (sky_top, sky_bot, floor_top, floor_bot, grid_col, hor_col) =
                    if pal.is_light() {
                        (
                            egui::Color32::from_rgb(228, 234, 244),
                            egui::Color32::from_rgb(240, 244, 250),
                            egui::Color32::from_rgb(218, 226, 238),
                            egui::Color32::from_rgb(200, 210, 226),
                            egui::Color32::from_rgba_unmultiplied(72, 92, 132, 34),
                            egui::Color32::from_rgba_unmultiplied(72, 92, 132, 64),
                        )
                    } else {
                        (
                            egui::Color32::from_rgb(20, 26, 40),
                            egui::Color32::from_rgb(44, 56, 82),
                            egui::Color32::from_rgb(22, 27, 38),
                            egui::Color32::from_rgb(10, 12, 18),
                            egui::Color32::from_rgba_unmultiplied(128, 156, 224, 30),
                            egui::Color32::from_rgba_unmultiplied(140, 168, 232, 52),
                        )
                    };
                crate::ui_kit::paint_rounded_vertical_gradient(
                    ui.painter(),
                    egui::Rect::from_min_max(
                        stage_rect.min + egui::Vec2::splat(1.0),
                        egui::Pos2::new(stage_rect.right() - 1.0, floor_y),
                    ),
                    egui::CornerRadius {
                        nw: 3,
                        ne: 3,
                        sw: 0,
                        se: 0,
                    },
                    sky_top,
                    sky_bot,
                );
                crate::ui_kit::paint_rounded_vertical_gradient(
                    ui.painter(),
                    egui::Rect::from_min_max(
                        egui::Pos2::new(stage_rect.left() + 1.0, floor_y),
                        stage_rect.max - egui::Vec2::splat(1.0),
                    ),
                    egui::CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 3,
                        se: 3,
                    },
                    floor_top,
                    floor_bot,
                );
                for gx in [-2_i32, -1, 0, 1, 2] {
                    let top_x = stage_rect.center().x + (gx as f32) * 8.0;
                    let bot_x = stage_rect.center().x + (gx as f32) * 18.0;
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(top_x, floor_y),
                            egui::Pos2::new(
                                bot_x.clamp(stage_rect.left() + 2.0, stage_rect.right() - 2.0),
                                stage_rect.bottom() - 1.0,
                            ),
                        ],
                        egui::Stroke::new(1.0, grid_col),
                    );
                }
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(stage_rect.left() + 2.0, floor_y),
                        egui::Pos2::new(stage_rect.right() - 2.0, floor_y),
                    ],
                    egui::Stroke::new(1.0, hor_col),
                );
                crate::ui_kit::paint_recessed_well_overlay(ui.painter(), stage_rect);
                ui.painter().rect_stroke(
                    stage_rect,
                    crate::theme::radius::SM,
                    egui::Stroke::new(1.0, pal.border),
                    egui::StrokeKind::Inside,
                );
                crate::ui_kit::paint_pbr_sphere_preview(
                    ui.painter(),
                    stage_rect.center() - egui::Vec2::new(0.0, 3.0),
                    23.5,
                    eval.albedo,
                    eval.metallic,
                    eval.roughness,
                    eval.emissive,
                );
                let r8 = (eval.albedo[0].clamp(0.0, 1.0) * 255.0) as u8;
                let g8 = (eval.albedo[1].clamp(0.0, 1.0) * 255.0) as u8;
                let b8 = (eval.albedo[2].clamp(0.0, 1.0) * 255.0) as u8;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Evaluated PBR Surface")
                                .font(type_scale::panel_title())
                                .color(pal.text_primary),
                        );
                        semantic_badge(ui, &pal, "Live Shader Preview", SemanticTone::Accent);
                    });
                    ui.label(
                        RichText::new("GGX studio material preview driven directly by the active node graph below.")
                            .font(type_scale::secondary())
                            .color(pal.text_muted),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        semantic_badge(
                            ui,
                            &pal,
                            &format!("Base #{r8:02X}{g8:02X}{b8:02X}"),
                            SemanticTone::Neutral,
                        );
                        semantic_badge(
                            ui,
                            &pal,
                            &format!("Metallic {:.2}", eval.metallic),
                            SemanticTone::Neutral,
                        );
                        semantic_badge(
                            ui,
                            &pal,
                            &format!("Roughness {:.2}", eval.roughness),
                            SemanticTone::Neutral,
                        );
                        semantic_badge(
                            ui,
                            &pal,
                            &format!("Emissive {:.2}", eval.emissive),
                            SemanticTone::Neutral,
                        );
                    });
                });
            });
        });
    if let Some(slot) = strip_grad {
        crate::ui_kit::paint_frame_gradient(
            ui.painter(),
            slot,
            strip_resp.response.rect.shrink(1.0),
            5.0,
            crate::ui_kit::lerp_color(pal.surface_elevated, pal.panel, 0.48),
            pal.gradient_bottom(pal.panel, 0.16, 0.20),
        );
    }
    crate::ui_kit::paint_top_bevel(ui.painter(), strip_resp.response.rect, 5.0, 26);
    ui.add_space(space::SM);

    let mut input_row = 0usize;
    let mut math_row = 0usize;
    let nodes: Vec<GraphNodeView> = state
        .material_graph
        .nodes
        .iter()
        .map(|n| {
            let (category, pos, inputs, outputs, subtitle) = match n.kind {
                MaterialNodeKind::PbrOutput => (
                    NodeCategory::Action,
                    [268.0, 68.0],
                    vec![
                        "Base Color".to_string(),
                        "Metallic".to_string(),
                        "Roughness".to_string(),
                        "Emissive".to_string(),
                    ],
                    vec![],
                    "Final PBR shader output".to_string(),
                ),
                MaterialNodeKind::ColorConstant => {
                    let y = 32.0 + (input_row as f32) * 86.0;
                    input_row += 1;
                    (
                        NodeCategory::Data,
                        [28.0, y],
                        vec![],
                        vec!["RGBA".to_string()],
                        format!(
                            "RGB ({:.2}, {:.2}, {:.2})",
                            n.color[0], n.color[1], n.color[2]
                        ),
                    )
                }
                MaterialNodeKind::Scalar => {
                    let y = 32.0 + (input_row as f32) * 86.0;
                    input_row += 1;
                    (
                        NodeCategory::Data,
                        [28.0, y],
                        vec![],
                        vec!["Value".to_string()],
                        format!("Scalar = {:.2}", n.scalar),
                    )
                }
                MaterialNodeKind::TextureSample => {
                    let y = 32.0 + (input_row as f32) * 86.0;
                    input_row += 1;
                    (
                        NodeCategory::Perception,
                        [28.0, y],
                        vec!["UV".to_string()],
                        vec!["RGBA".to_string()],
                        "2D Texture Sample".to_string(),
                    )
                }
                MaterialNodeKind::Multiply | MaterialNodeKind::Lerp => {
                    let y = 52.0 + (math_row as f32) * 102.0;
                    math_row += 1;
                    let ins = if n.kind == MaterialNodeKind::Lerp {
                        vec!["A".to_string(), "B".to_string(), "Alpha".to_string()]
                    } else {
                        vec!["A".to_string(), "B".to_string()]
                    };
                    (
                        NodeCategory::Flow,
                        [148.0, y],
                        ins,
                        vec!["Out".to_string()],
                        format!("{:?} Operator", n.kind),
                    )
                }
                MaterialNodeKind::Fresnel => {
                    let y = 52.0 + (math_row as f32) * 102.0;
                    math_row += 1;
                    (
                        NodeCategory::Flow,
                        [148.0, y],
                        vec!["Power".to_string()],
                        vec!["Mask".to_string()],
                        format!("Fresnel ({:.2})", n.scalar),
                    )
                }
            };
            GraphNodeView {
                id: n.id.to_string(),
                title: n.label.clone(),
                subtitle,
                category,
                position: pos,
                inputs,
                outputs,
                active_debug: false,
            }
        })
        .collect();

    let edges: Vec<GraphEdgeView> = state
        .material_graph
        .connections
        .iter()
        .map(|c| {
            let to_pin = match c.to_slot.to_ascii_lowercase().as_str() {
                "albedo" | "base_color" | "a" | "lhs" | "uv" | "power" => 0,
                "metallic" | "b" | "rhs" => 1,
                "roughness" | "t" | "alpha" | "factor" => 2,
                "emissive" => 3,
                _ => 0,
            };
            GraphEdgeView {
                from_id: c.from_node.to_string(),
                to_id: c.to_node.to_string(),
                from_pin: 0,
                to_pin,
            }
        })
        .collect();

    let lib = vec![
        NodeTemplateEntry {
            kind_id: "color".into(),
            title: "Color Constant".into(),
            category: NodeCategory::Data,
            description: "Outputs a constant RGBA surface albedo.".into(),
        },
        NodeTemplateEntry {
            kind_id: "scalar".into(),
            title: "Scalar Parameter".into(),
            category: NodeCategory::Data,
            description: "Metallic, roughness, or emissive scalar parameter.".into(),
        },
        NodeTemplateEntry {
            kind_id: "texture".into(),
            title: "Texture Sample".into(),
            category: NodeCategory::Perception,
            description: "Samples an imported 2D PBR texture map.".into(),
        },
        NodeTemplateEntry {
            kind_id: "multiply".into(),
            title: "Multiply".into(),
            category: NodeCategory::Flow,
            description: "Multiplies two color or scalar channels.".into(),
        },
        NodeTemplateEntry {
            kind_id: "lerp".into(),
            title: "Linear Interpolate".into(),
            category: NodeCategory::Flow,
            description: "Blends inputs A and B using an Alpha mask.".into(),
        },
        NodeTemplateEntry {
            kind_id: "fresnel".into(),
            title: "Fresnel Rim".into(),
            category: NodeCategory::Flow,
            description: "View-angle rim falloff mask for dielectric and studio sheen.".into(),
        },
        NodeTemplateEntry {
            kind_id: "pbr_output".into(),
            title: "PBR Surface Output".into(),
            category: NodeCategory::Action,
            description: "Final PBR material output node.".into(),
        },
    ];

    let act = render_node_editor(
        ui,
        &pal,
        "mat_graph_canvas",
        &mut state.node_canvas,
        &nodes,
        &edges,
        &lib,
    );
    if let Some(kind_id) = act.spawn_template {
        let id = state
            .material_graph
            .nodes
            .iter()
            .map(|n| n.id)
            .max()
            .unwrap_or(0)
            + 1;
        let node = match kind_id.as_str() {
            "scalar" => MaterialNode::scalar(id, 0.35),
            "pbr_output" => MaterialNode::pbr_output(id),
            "texture" => MaterialNode {
                id,
                kind: MaterialNodeKind::TextureSample,
                label: "Texture Sample".to_string(),
                color: [0.75, 0.78, 0.82, 1.0],
                scalar: 1.0,
                texture_asset: None,
            },
            "multiply" => MaterialNode {
                id,
                kind: MaterialNodeKind::Multiply,
                label: "Multiply".to_string(),
                color: [1.0, 1.0, 1.0, 1.0],
                scalar: 1.0,
                texture_asset: None,
            },
            "lerp" => MaterialNode {
                id,
                kind: MaterialNodeKind::Lerp,
                label: "Lerp".to_string(),
                color: [0.5, 0.5, 0.5, 1.0],
                scalar: 0.5,
                texture_asset: None,
            },
            "fresnel" => MaterialNode {
                id,
                kind: MaterialNodeKind::Fresnel,
                label: "Fresnel".to_string(),
                color: [1.0, 1.0, 1.0, 1.0],
                scalar: 3.0,
                texture_asset: None,
            },
            _ => MaterialNode::color_constant(id, [0.39, 0.55, 0.96, 1.0]),
        };
        state.material_graph.nodes.push(node);
    }
    if let Some(del_id) = act.delete_selected
        && let Ok(num_id) = del_id.parse::<u32>()
    {
        state.material_graph.nodes.retain(|n| n.id != num_id);
        state
            .material_graph
            .connections
            .retain(|c| c.from_node != num_id && c.to_node != num_id);
        state.node_canvas.selected_node_id = None;
    }
}
