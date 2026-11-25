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
    let nodes: Vec<GraphNodeView> = state
        .material_graph
        .nodes
        .iter()
        .enumerate()
        .map(|(idx, n)| GraphNodeView {
            id: n.id.to_string(),
            title: n.label.clone(),
            subtitle: format!("{:?}", n.kind),
            category: match n.kind {
                MaterialNodeKind::PbrOutput => NodeCategory::Action,
                MaterialNodeKind::ColorConstant => NodeCategory::Data,
                _ => NodeCategory::Flow,
            },
            position: [40.0 + (idx as f32) * 210.0, 80.0],
            inputs: vec!["In".to_string()],
            outputs: vec!["Out".to_string()],
            active_debug: false,
        })
        .collect();
    let edges: Vec<GraphEdgeView> = state
        .material_graph
        .connections
        .iter()
        .map(|c| GraphEdgeView {
            from_id: c.from_node.to_string(),
            to_id: c.to_node.to_string(),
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
            description: "Metallic or roughness scalar parameter.".into(),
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
        let id = (state.material_graph.nodes.len() as u32) + 1;
        let node = match kind_id.as_str() {
            "scalar" => MaterialNode::scalar(id, 0.35),
            "pbr_output" => MaterialNode::pbr_output(id),
            _ => MaterialNode::color_constant(id, [0.39, 0.55, 0.96, 1.0]),
        };
        state.material_graph.nodes.push(node);
    }
}
