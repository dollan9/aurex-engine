#![forbid(unsafe_code)]

use crate::state::EditorUiState;
use aurex_animation::solve_two_bone_ik;
use aurex_audio::AudioBus;
use aurex_gameplay::{RuntimeUiWidget, RuntimeUiWidgetKind};
use aurex_rendering::{MaterialNode, MaterialNodeKind};
use egui::{Color32, DragValue, RichText, Ui};
use glam::Vec3;

pub fn render_animation_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.heading("Animation Studio (Skeleton, Blend Trees & Two-Bone IK)");
    ui.label(format!(
        "Skeleton: {} ({} bones)",
        state.anim_skeleton.name,
        state.anim_skeleton.bones.len()
    ));
    ui.separator();

    ui.horizontal(|ui| {
        ui.label("Locomotion Speed (m/s):");
        ui.add(egui::Slider::new(&mut state.anim_blend_speed, 0.0..=8.0));
    });
    let weights = state.anim_blend_tree.weights_for(state.anim_blend_speed);
    for (clip, w) in weights {
        ui.label(format!("Blend Clip '{clip}': {:.2}", w));
    }

    ui.separator();
    ui.label(RichText::new("Two-Bone IK Solver Preview").strong());
    ui.horizontal(|ui| {
        ui.label("Target:");
        ui.add(DragValue::new(&mut state.anim_ik_target[0]).speed(0.05));
        ui.add(DragValue::new(&mut state.anim_ik_target[1]).speed(0.05));
        ui.add(DragValue::new(&mut state.anim_ik_target[2]).speed(0.05));
    });
    let (mid, end) = solve_two_bone_ik(
        Vec3::ZERO,
        Vec3::from_array(state.anim_ik_target),
        0.45,
        0.45,
        Vec3::Z,
    );
    ui.label(format!(
        "Solved Joint -> Mid [{:.2}, {:.2}, {:.2}]  End [{:.2}, {:.2}, {:.2}]",
        mid.x, mid.y, mid.z, end.x, end.y, end.z
    ));

    ui.collapsing("Bone Hierarchy", |ui| {
        for (i, bone) in state.anim_skeleton.bones.iter().enumerate() {
            ui.label(format!("[{i}] {} (parent: {:?})", bone.name, bone.parent));
        }
    });
}

pub fn render_characters_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.heading("Character Creator (Rig Validation, Body Variation & Sockets)");
    ui.horizontal(|ui| {
        ui.label("Archetype Name:");
        ui.text_edit_singleline(&mut state.char_template.name);
    });
    ui.horizontal(|ui| {
        ui.label("Height (m):");
        ui.add(egui::Slider::new(
            &mut state.char_template.height_m,
            1.2..=2.4,
        ));
        ui.label("Body Variation:");
        ui.add(egui::Slider::new(
            &mut state.char_template.body_variation,
            0.0..=1.0,
        ));
    });
    ui.horizontal(|ui| {
        ui.label("Walk (m/s):");
        ui.add(DragValue::new(&mut state.char_template.movement_speed_walk).speed(0.1));
        ui.label("Run (m/s):");
        ui.add(DragValue::new(&mut state.char_template.movement_speed_run).speed(0.1));
    });

    if ui.button("Validate Rig & Sockets").clicked() {
        match state
            .char_template
            .validate_against_skeleton(&state.anim_skeleton)
        {
            Ok(()) => {
                state.char_validation_msg =
                    "Rig validation passed (all sockets bound cleanly).".into();
                state.status_banner = state.char_validation_msg.clone();
            }
            Err(err) => {
                state.char_validation_msg = format!("Validation error: {err}");
                state.status_banner = state.char_validation_msg.clone();
            }
        }
    }
    ui.label(format!("Status: {}", state.char_validation_msg));

    ui.separator();
    ui.label(RichText::new("Equipment Sockets").strong());
    for sock in &state.char_template.sockets {
        ui.label(format!(
            "Socket '{}' -> bone '{}'",
            sock.name, sock.bone_name
        ));
    }
}

pub fn render_ui_designer_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.heading("Runtime UI Designer (Anchors, Widgets & Localization)");
    ui.horizontal_wrapped(|ui| {
        ui.label("Canvas:");
        ui.text_edit_singleline(&mut state.ui_canvas.id);
        ui.label("Locale:");
        ui.text_edit_singleline(&mut state.ui_canvas.active_locale);
        if ui.button("Recompute Layout (1280x720)").clicked() {
            state.ui_canvas.compute_layout(1280.0, 720.0);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("New Widget ID:");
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
        if ui.button("Add Widget").clicked() {
            let kind = kinds[state.ui_new_widget_kind % kinds.len()].1;
            match state.ui_canvas.add_widget(
                None,
                RuntimeUiWidget::new(state.ui_new_widget_id.clone(), kind),
            ) {
                Ok(()) => {
                    state.ui_canvas.compute_layout(1280.0, 720.0);
                    state.status_banner = format!("Added widget '{}'", state.ui_new_widget_id);
                }
                Err(err) => {
                    state.status_banner = format!("Widget error: {err}");
                }
            }
        }
    });
    ui.separator();
    for (id, w) in &state.ui_canvas.widgets {
        ui.label(format!(
            "Widget '{}' ({:?}) rect=[{:.0}, {:.0}, {:.0}x{:.0}]",
            id,
            w.kind,
            w.computed_rect.x,
            w.computed_rect.y,
            w.computed_rect.width,
            w.computed_rect.height
        ));
    }
}

pub fn render_audio_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.heading("Audio Mixer (Buses, Dialogue Ducking & Spatial Attenuation)");
    ui.checkbox(
        &mut state.audio_mixer.dialogue_active,
        "Dialogue Active (Auto-Duck Music)",
    );
    ui.horizontal(|ui| {
        ui.label("Ducking (dB):");
        ui.add(egui::Slider::new(
            &mut state.audio_mixer.ducking_db,
            -36.0..=0.0,
        ));
    });
    ui.separator();
    for bus in AudioBus::all() {
        ui.horizontal(|ui| {
            ui.label(format!("{bus:?}:"));
            let mut vol = state.audio_mixer.bus_volume(bus);
            if ui.add(egui::Slider::new(&mut vol, 0.0..=2.0)).changed() {
                state.audio_mixer.set_bus_volume(bus, vol);
            }
            let mut muted = state.audio_mixer.is_bus_muted(bus);
            if ui.checkbox(&mut muted, "Mute").changed() {
                state.audio_mixer.set_bus_muted(bus, muted);
            }
            ui.label(format!(
                "Effective: {:.2}",
                state.audio_mixer.effective_bus_gain(bus)
            ));
        });
    }
    ui.separator();
    ui.label(RichText::new("3D Spatial Emitter Test").strong());
    ui.horizontal(|ui| {
        ui.label("Emitter Pos:");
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
    ui.label(format!(
        "Distance from listener: {dist:.1}m | Spatial Gain: {atten:.2}"
    ));
}

pub fn render_effects_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.heading("Particle & Effects Graph (CPU Emitters & GPU Billboards)");
    ui.horizontal(|ui| {
        ui.label("Emit Rate (p/s):");
        ui.add(egui::Slider::new(
            &mut state.vfx_runtime.config.emit_rate,
            0.0..=120.0,
        ));
        ui.label("Lifetime (s):");
        ui.add(egui::Slider::new(
            &mut state.vfx_runtime.config.lifetime_secs,
            0.2..=6.0,
        ));
    });
    ui.horizontal(|ui| {
        ui.label("Speed:");
        ui.add(egui::Slider::new(
            &mut state.vfx_runtime.config.initial_speed,
            0.1..=15.0,
        ));
        ui.label("Gravity Y:");
        ui.add(DragValue::new(&mut state.vfx_runtime.config.gravity[1]).speed(0.2));
    });
    ui.horizontal(|ui| {
        if ui.button("Step +0.1s").clicked() {
            state.vfx_runtime.step(0.1);
        }
        if ui.button("Burst +1.0s").clicked() {
            for _ in 0..10 {
                state.vfx_runtime.step(0.1);
            }
        }
        if ui.button("Reset Particles").clicked() {
            state.vfx_runtime.particles.clear();
        }
    });
    let (verts, indices) = state
        .vfx_runtime
        .build_billboard_vertices([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    ui.label(format!(
        "Active Particles: {} / {} | Billboard Vertices: {} | Indices: {}",
        state.vfx_runtime.active_count(),
        state.vfx_runtime.config.max_particles,
        verts.len(),
        indices.len()
    ));
}

pub fn render_material_graph_actions(ui: &mut Ui, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        if ui.button("+ Color Node").clicked() {
            let id = (state.material_graph.nodes.len() as u32) + 1;
            state
                .material_graph
                .nodes
                .push(MaterialNode::color_constant(id, [0.35, 0.65, 0.90, 1.0]));
            state.status_banner = format!("Added Color node #{id}");
        }
        if ui.button("+ Scalar Node").clicked() {
            let id = (state.material_graph.nodes.len() as u32) + 1;
            state
                .material_graph
                .nodes
                .push(MaterialNode::scalar(id, 0.25));
            state.status_banner = format!("Added Scalar node #{id}");
        }
        if ui.button("+ PBR Output").clicked() {
            let id = (state.material_graph.nodes.len() as u32) + 1;
            state
                .material_graph
                .nodes
                .push(MaterialNode::pbr_output(id));
        }
    });
    for node in &mut state.material_graph.nodes {
        if matches!(
            node.kind,
            MaterialNodeKind::ColorConstant | MaterialNodeKind::PbrOutput
        ) {
            ui.horizontal(|ui| {
                ui.label(format!("#{} {}:", node.id, node.label));
                let mut c = Color32::from_rgba_unmultiplied(
                    (node.color[0] * 255.0) as u8,
                    (node.color[1] * 255.0) as u8,
                    (node.color[2] * 255.0) as u8,
                    255,
                );
                if ui.color_edit_button_srgba(&mut c).changed() {
                    node.color = [
                        f32::from(c.r()) / 255.0,
                        f32::from(c.g()) / 255.0,
                        f32::from(c.b()) / 255.0,
                        1.0,
                    ];
                }
            });
        }
    }
}
