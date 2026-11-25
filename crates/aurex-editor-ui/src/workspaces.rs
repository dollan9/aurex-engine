#![forbid(unsafe_code)]

use crate::state::{EditorUiState, SpecializedEditorKind, WorkspaceKind};
use crate::ui_kit::{paint_bezier_wire, section_card, status_pill};
use aurex_commands::CommandRequest;
use aurex_core::FeatureStatus;
use aurex_gameplay::GameplayModuleId;
use aurex_living_world::{BrainGraph, BrainNode, BrainNodeKind};
use aurex_scripting::ScriptManager;
use aurex_session::EngineSession;
use aurex_world::{TerrainBrush, TerrainBrushKind};
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, ScrollArea, Stroke, Ui, Vec2,
};
use serde_json::json;

pub fn render_active_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    let status = state.active_workspace.backend_status();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(state.active_workspace.label())
                .size(16.0)
                .strong()
                .color(pal.text_primary),
        );
        status_pill(
            ui,
            state.active_workspace.category().label(),
            pal.accent_selection,
            24,
        );
        let badge_color = match status {
            FeatureStatus::Implemented | FeatureStatus::Tested | FeatureStatus::Verified => {
                pal.status_ok
            }
            FeatureStatus::InDevelopment => pal.status_warn,
            _ => pal.text_secondary,
        };
        status_pill(ui, status.label(), badge_color, 26);
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(6.0);

    ScrollArea::vertical().show(ui, |ui| match state.active_workspace {
        WorkspaceKind::Project => render_project_workspace(ui, session, state),
        WorkspaceKind::World => render_world_workspace(ui, session, state),
        WorkspaceKind::Terrain => render_terrain_workspace(ui, session, state),
        WorkspaceKind::Assets => render_assets_workspace(ui, session, state),
        WorkspaceKind::Materials => {
            render_materials_workspace(ui, state);
            crate::workspaces_media::render_material_graph_actions(ui, state);
        }
        WorkspaceKind::Animation => crate::workspaces_media::render_animation_workspace(ui, state),
        WorkspaceKind::Characters => {
            crate::workspaces_media::render_characters_workspace(ui, state)
        }
        WorkspaceKind::NpcEngine => render_npc_workspace(ui, session, state),
        WorkspaceKind::BrainEditor => render_brain_editor_workspace(ui, session, state),
        WorkspaceKind::Creatures => render_creatures_workspace(ui, session),
        WorkspaceKind::Factions => render_factions_workspace(ui, session, state),
        WorkspaceKind::WorldGenerator => render_worldgen_workspace(ui, session, state),
        WorkspaceKind::Simulation => render_simulation_workspace(ui, session),
        WorkspaceKind::WorldObserver => render_world_observer(ui, session, state),
        WorkspaceKind::Gameplay => render_gameplay_workspace(ui, session, state),
        WorkspaceKind::VisualScripting => render_visual_scripting_workspace(ui, session, state),
        WorkspaceKind::UiDesigner => {
            crate::workspaces_media::render_ui_designer_workspace(ui, state)
        }
        WorkspaceKind::Audio => crate::workspaces_media::render_audio_workspace(ui, state),
        WorkspaceKind::Effects => crate::workspaces_media::render_effects_workspace(ui, state),
        WorkspaceKind::AiAgents => render_ai_control_center(ui, session),
        WorkspaceKind::Profiler => render_profiler_workspace(ui, session),
        WorkspaceKind::Debugger => render_debugger_workspace(ui, session),
        WorkspaceKind::Plugins => render_plugins_workspace(ui, session),
        WorkspaceKind::Build => render_build_workspace(ui, session, state),
        WorkspaceKind::Settings => render_settings_workspace(ui, state),
        WorkspaceKind::ScriptEditor => render_script_editor_workspace(ui, session, state),
    });
}

fn render_project_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    section_card(
        ui,
        &pal,
        Some("Active Project Manifest"),
        Some(pal.accent_primary),
        |ui| {
            if let Some(m) = &session.context.active_manifest {
                ui.label(RichText::new(format!("Project: {} ({})", m.name, m.id)).strong());
                ui.label(format!("Template: {}", m.template.display_name()));
                ui.label(format!("Default World: {}", m.default_world));
                ui.label(format!("Rendering Profile: {:?}", m.rendering_profile));
                ui.label(format!(
                "Modules: rust_scripting={}, visual_scripting={}, living_world={}, npc_engine={}, terrain={}",
                m.modules.rust_scripting,
                m.modules.visual_scripting,
                m.modules.living_world,
                m.modules.npc_engine,
                m.modules.terrain_and_worldgen
            ));
            } else {
                ui.label("No project currently open.");
                if ui.button("Open Project Manager").clicked() {
                    state.show_project_manager = true;
                }
            }
        },
    );
}

fn render_world_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.label(format!(
        "World Name: {}",
        session.context.world_doc.world_name
    ));
    ui.label(format!("World Seed: {}", session.context.world_doc.seed));
    ui.label(format!(
        "Entities: {}",
        session.context.ecs_world.entity_count()
    ));
    ui.separator();
    ui.label(RichText::new("Custom Component Registration").strong());
    ui.horizontal(|ui| {
        ui.label("Type ID:");
        ui.text_edit_singleline(&mut state.new_component_id);
        ui.label("Name:");
        ui.text_edit_singleline(&mut state.new_component_name);
        if ui.button("Register Component").clicked() {
            let _ = session.execute(CommandRequest {
                command_id: "component.register".into(),
                params: json!({
                    "type_id": state.new_component_id,
                    "display_name": state.new_component_name,
                    "fields": [{ "name": "value", "kind": "float" }]
                }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
        }
    });
}

fn render_terrain_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        ui.label("Brush:");
        for (i, label) in ["Raise", "Lower", "Smooth", "Flatten", "Paint", "Dig Voxel"]
            .iter()
            .enumerate()
        {
            ui.selectable_value(&mut state.terrain_brush_kind, i, *label);
        }
    });
    ui.add(egui::Slider::new(&mut state.terrain_brush_radius, 1.0..=32.0).text("Radius (m)"));
    ui.add(egui::Slider::new(&mut state.terrain_brush_strength, 0.05..=2.0).text("Strength"));
    if ui.button("Apply Brush at Origin (0, 0)").clicked() {
        let kind = match state.terrain_brush_kind {
            1 => TerrainBrushKind::Lower,
            2 => TerrainBrushKind::Smooth,
            3 => TerrainBrushKind::Flatten,
            4 => TerrainBrushKind::PaintMaterial,
            5 => TerrainBrushKind::DigVoxel,
            _ => TerrainBrushKind::Raise,
        };
        let brush = TerrainBrush {
            kind,
            radius: state.terrain_brush_radius,
            strength: state.terrain_brush_strength,
            target_height: 0.0,
            material_channel: 1,
            falloff: 0.5,
        };
        let _ = session
            .simulation
            .terrain
            .apply_brush([0.0, 0.0, 0.0], &brush);
    }
    ui.label(format!(
        "Loaded terrain chunks: {} | Sample height(0,0): {:.2}m",
        session.simulation.terrain.chunks.len(),
        session.simulation.terrain.sample_height(0.0, 0.0)
    ));
}

fn render_assets_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        ui.label("Import File:");
        ui.text_edit_singleline(&mut state.import_asset_path);
        if ui.button("Browse...").clicked()
            && let Some(p) = rfd::FileDialog::new().pick_file()
        {
            state.import_asset_path = p.display().to_string();
        }
        if ui.button("Import Asset").clicked() {
            let resp = session.execute(CommandRequest {
                command_id: "asset.import".into(),
                params: json!({ "source_path": state.import_asset_path }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.status_banner = if resp.ok {
                "Imported asset".into()
            } else {
                format!("Import error: {:?}", resp.error)
            };
        }
    });
    ui.separator();
    for a in session.context.asset_db.list_all() {
        ui.label(format!(
            "{} ({:?}) SHA256: {}...",
            a.name,
            a.kind,
            &a.sha256[..12.min(a.sha256.len())]
        ));
    }
}

fn render_materials_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let params = state.material_graph.evaluate_pbr_params();
    ui.label(format!(
        "Material Graph ({} nodes, {} connections) - Live PBR Graph Evaluator",
        state.material_graph.nodes.len(),
        state.material_graph.connections.len()
    ));
    ui.label(format!(
        "Evaluated PBR Output: albedo={:?}, metallic={:.2}, roughness={:.2}, emissive={:.2}",
        params.albedo, params.metallic, params.roughness, params.emissive
    ));
}

fn render_npc_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        if ui.button("Generate Random NPC").clicked() {
            let _ = session.execute(CommandRequest {
                command_id: "npc.create".into(),
                params: json!({ "name": format!("Citizen_{}", session.simulation.living_world.npcs.len() + 1), "randomize": true }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
        }
        ui.label(format!("Total NPCs: {}", session.simulation.living_world.npcs.len()));
    });
    ui.separator();

    let ids: Vec<(aurex_core::EntityUuid, String)> = session
        .simulation
        .living_world
        .npcs
        .values()
        .map(|n| (n.id, n.name.clone()))
        .collect();
    for (id, name) in ids {
        if ui
            .selectable_label(
                state.selected_npc_inspect == Some(id),
                format!("{name} ({id})"),
            )
            .clicked()
        {
            state.selected_npc_inspect = Some(id);
        }
    }

    if let Some(id) = state.selected_npc_inspect
        && let Some(npc) = session.simulation.living_world.npcs.get(&id)
    {
        ui.separator();
        ui.label(RichText::new("NPC Inspector (34 Attributes)").strong());
        ui.label(format!(
            "Identity: {} | Age: {} | Species: {} | Occupation: {} | Alive: {}",
            npc.name, npc.age, npc.species, npc.occupation, npc.alive
        ));
        ui.label(format!(
            "Personality: aggr={:.2}, empathy={:.2}, courage={:.2}, fear={:.2}, trust={:.2}, loyalty={:.2}, greed={:.2}, curiosity={:.2}, int={:.2}, indep={:.2}, risk={:.2}",
            npc.personality.aggression,
            npc.personality.empathy,
            npc.personality.courage,
            npc.personality.fear,
            npc.personality.trust,
            npc.personality.loyalty,
            npc.personality.greed,
            npc.personality.curiosity,
            npc.personality.intelligence,
            npc.personality.independence,
            npc.personality.risk_tolerance,
        ));
        ui.label(format!(
            "Needs: hunger={:.2}, thirst={:.2}, fatigue={:.2}, safety={:.2}, social={:.2} | HP={:.1}/{:.1}",
            npc.needs.hunger, npc.needs.thirst, npc.needs.fatigue, npc.needs.safety, npc.needs.social, npc.health, npc.max_health
        ));
        ui.label(format!(
            "Perception: vision={:.1}m, hearing={:.1}m | Brain: {} | Activity: {} | LOD={:?}",
            npc.perception_vision_m,
            npc.perception_hearing_m,
            npc.brain_graph_id,
            npc.current_activity,
            npc.authority.lod
        ));
        ui.label(format!(
            "Memories: {} | Known Entities: {} | Relationships: {} | Inventory items: {}",
            npc.memory.total_count(),
            npc.knowledge.known_entities.len(),
            npc.relationships.records.len(),
            npc.inventory.len()
        ));
    }
}

fn render_brain_editor_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.new_brain_name);
        if ui.button("Create Brain Graph").clicked() {
            let mut g = BrainGraph::default_autonomous(&state.new_brain_name);
            g.nodes.push(BrainNode {
                id: "n_custom_goal".into(),
                label: "CustomGoal".into(),
                kind: BrainNodeKind::Goals,
                weight: 1.0,
                params: std::collections::BTreeMap::new(),
            });
            session
                .simulation
                .living_world
                .brain_graphs
                .insert(state.new_brain_name.clone(), g.clone());
            session
                .simulation
                .brains
                .insert(state.new_brain_name.clone(), g);
            state.node_canvas.active_brain = state.new_brain_name.clone();
        }
    });
    ui.separator();

    let (rect, _resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 320.0), egui::Sense::drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_rgb(14, 17, 23));

    if let Some(graph) = session
        .simulation
        .brains
        .get(&state.node_canvas.active_brain)
    {
        for (idx, n) in graph.nodes.iter().enumerate() {
            let x = (idx % 4) as f32 * 165.0 + 24.0;
            let y = (idx / 4) as f32 * 64.0 + 24.0;
            let pos = Pos2::new(rect.left() + x, rect.top() + y);
            let box_rect = Rect::from_min_size(pos, Vec2::new(150.0, 48.0));
            painter.rect_filled(box_rect, 4.0, Color32::from_rgb(28, 34, 46));
            painter.rect_stroke(
                box_rect,
                4.0,
                Stroke::new(1.0, Color32::from_rgb(229, 153, 52)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                pos + Vec2::new(8.0, 10.0),
                egui::Align2::LEFT_TOP,
                &n.label,
                egui::FontId::proportional(12.5),
                Color32::WHITE,
            );
        }
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Create or select an NPC Brain Graph to author Utility/GOAP/Behavior nodes.",
            egui::FontId::proportional(13.0),
            Color32::GRAY,
        );
    }
}

fn render_creatures_workspace(ui: &mut Ui, session: &mut EngineSession) {
    ui.label(format!(
        "Defined Species: {}",
        session.simulation.living_world.species_defs.len()
    ));
    for (id, sp) in &session.simulation.living_world.species_defs {
        ui.label(format!(
            "{} ({}) | speed={:.1}m/s | sleeper={} | poolable={}",
            sp.display_name, id, sp.base_speed_mps, sp.sleeper_capable, sp.group_poolable
        ));
    }
}

fn render_factions_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.new_faction_name);
        if ui.button("Create Faction").clicked() {
            let _ = session.execute(CommandRequest {
                command_id: "faction.create".into(),
                params: json!({ "name": state.new_faction_name, "ideology": "Cooperative" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
        }
    });
    for f in session.simulation.living_world.factions.values() {
        ui.label(format!(
            "Faction: {} ({}) | Members: {} | Ideology: {}",
            f.name,
            f.id,
            f.members.len(),
            f.ideology
        ));
    }
}

fn render_worldgen_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    if ui.button("Generate 4x4 Procedural World").clicked() {
        let resp = session.execute(CommandRequest {
            command_id: "world.generate".into(),
            params: json!({ "seed": session.context.world_doc.seed, "size_chunks": 4 }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
        state.status_banner = format!("WorldGen result: {}", resp.data);
    }
    ui.label(format!(
        "Generator Graph Nodes: {}",
        session.simulation.worldgen.nodes.len()
    ));
}

fn render_simulation_workspace(ui: &mut Ui, session: &mut EngineSession) {
    ui.horizontal(|ui| {
        if ui.button("Advance +1 Hour").clicked() {
            session.simulation.living_world.advance_seconds(3600.0);
        }
        if ui.button("Advance +1 Day").clicked() {
            session.simulation.living_world.advance_seconds(86_400.0);
        }
        if ui.button("Advance +1 Week").clicked() {
            session
                .simulation
                .living_world
                .advance_seconds(7.0 * 86_400.0);
        }
    });
    ui.label(format!(
        "Tick: {} | Elapsed: {:.1}s | Day: {} | Active Raids: {} | Events: {}",
        session.simulation.living_world.clock.tick,
        session.simulation.living_world.clock.elapsed_sim_seconds,
        session.simulation.living_world.clock.day_index(),
        session.simulation.living_world.active_raids.len(),
        session.simulation.living_world.event_history.len(),
    ));
}

fn render_world_observer(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal_wrapped(|ui| {
        if ui.button("Start").clicked() {
            session.simulation.living_world.clock.paused = false;
        }
        if ui.button("Pause").clicked() {
            session.simulation.living_world.clock.paused = true;
        }
        if ui.button("Step").clicked() {
            session.simulation.living_world.step(0.05);
        }
        if ui.button("+1 Hour").clicked() {
            session.simulation.living_world.advance_seconds(3600.0);
        }
        if ui.button("+1 Day").clicked() {
            session.simulation.living_world.advance_seconds(86_400.0);
        }
        ui.checkbox(&mut session.simulation.headless_mode, "Headless");
        ui.label("Zoom:");
        ui.add(egui::Slider::new(&mut state.observer.zoom, 0.2..=4.0));
    });

    let pal = state.palette();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 360.0),
        egui::Sense::click_and_drag(),
    );
    if resp.dragged() {
        let d = resp.drag_delta();
        state.observer.pan[0] += d.x;
        state.observer.pan[1] += d.y;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(9, 13, 20));
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );

    let origin = rect.center() + Vec2::new(state.observer.pan[0], state.observer.pan[1]);
    let scale = state.observer.zoom * 0.4;

    // Tactical radar range rings & crosshairs
    let ring_col = Color32::from_rgba_unmultiplied(56, 189, 248, 28);
    for r in [60.0_f32, 120.0, 180.0, 240.0] {
        painter.circle_stroke(origin, r * state.observer.zoom, Stroke::new(1.0, ring_col));
    }
    painter.line_segment(
        [
            Pos2::new(rect.left(), origin.y),
            Pos2::new(rect.right(), origin.y),
        ],
        Stroke::new(1.0, ring_col),
    );
    painter.line_segment(
        [
            Pos2::new(origin.x, rect.top()),
            Pos2::new(origin.x, rect.bottom()),
        ],
        Stroke::new(1.0, ring_col),
    );

    for s in session.simulation.living_world.settlements.values() {
        let p = origin + Vec2::new(s.center[0] * scale, s.center[2] * scale);
        painter.circle_filled(p, 24.0, Color32::from_rgba_unmultiplied(56, 189, 248, 24));
        painter.circle_stroke(p, 15.0, Stroke::new(1.8, pal.accent_selection));
        painter.text(
            p + Vec2::new(0.0, -20.0),
            Align2::CENTER_BOTTOM,
            &s.name,
            FontId::proportional(11.5),
            pal.text_primary,
        );
    }

    for npc in session.simulation.living_world.npcs.values() {
        let p = origin + Vec2::new(npc.position[0] * scale, npc.position[2] * scale);
        let col = if npc.alive {
            pal.status_ok
        } else {
            pal.status_err
        };
        painter.circle_filled(
            p,
            7.5,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 44),
        );
        painter.circle_filled(p, 4.0, col);
        if resp.clicked()
            && let Some(click_pos) = resp.interact_pointer_pos()
            && click_pos.distance(p) < 12.0
        {
            state.observer.selected_npc = Some(npc.id);
        }
    }

    for grp in session.simulation.living_world.population_groups.values() {
        let p = origin + Vec2::new(grp.position[0] * scale, grp.position[2] * scale);
        painter.circle_filled(p, 6.5, pal.accent_primary);
    }

    for caravan in session.simulation.living_world.caravans.values() {
        let p = origin + Vec2::new(caravan.position[0] * scale, caravan.position[2] * scale);
        let col = if caravan.alive {
            Color32::from_rgb(168, 85, 247)
        } else {
            pal.text_muted
        };
        painter.circle_filled(p, 5.5, col);
    }

    // Floating legend pill inside radar corner
    let legend_rect = Rect::from_min_size(
        rect.left_top() + Vec2::new(10.0, 10.0),
        Vec2::new(260.0, 24.0),
    );
    painter.rect_filled(legend_rect, CornerRadius::same(6), pal.hud_glass);
    painter.rect_stroke(
        legend_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, pal.border_subtle),
        egui::StrokeKind::Inside,
    );
    painter.text(
        legend_rect.center(),
        Align2::CENTER_CENTER,
        "Cyan: Settlement  |  Green: NPC  |  Amber: Group",
        FontId::proportional(10.0),
        pal.text_secondary,
    );

    if let Some(sel) = state.observer.selected_npc
        && let Some(npc) = session.simulation.living_world.npcs.get(&sel)
    {
        ui.separator();
        ui.label(format!(
            "Observed NPC: {} | Pos: {:?} | Activity: {} | HP: {:.1}",
            npc.name, npc.position, npc.current_activity, npc.health
        ));
    }

    let events = &session.simulation.living_world.event_history;
    if !events.is_empty() {
        ui.separator();
        ui.label(RichText::new("Recent World Events").strong());
        for ev in events.iter().rev().take(6) {
            ui.label(format!("{ev:?}"));
        }
    }
}

fn render_gameplay_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.label(RichText::new("Toggleable Gameplay Modules (19 Independent Systems)").strong());
    ui.horizontal_wrapped(|ui| {
        for gm in GameplayModuleId::all() {
            let mut active = session.is_gameplay_module_enabled(*gm);
            if ui.checkbox(&mut active, gm.display_name()).changed() {
                session.toggle_gameplay_module(*gm, active);
            }
        }
    });
    ui.separator();
    ui.label(RichText::new("Specialized Domain Sub-Editors").strong());
    ui.horizontal_wrapped(|ui| {
        for sub in SpecializedEditorKind::all() {
            ui.selectable_value(&mut state.active_specialized, *sub, sub.label());
        }
    });
    ui.label(format!(
        "Active Specialized Editor: {}",
        state.active_specialized.label()
    ));
}

fn render_visual_scripting_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    ui.horizontal_wrapped(|ui| {
        ui.text_edit_singleline(&mut state.new_blueprint_name);
        if ui.button("New Blueprint").clicked() {
            let resp = session.execute(CommandRequest {
                command_id: "blueprint.create".into(),
                params: json!({ "name": state.new_blueprint_name }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            if resp.ok
                && let Some(p) = resp.data.get("graph_path").and_then(|v| v.as_str())
            {
                state.node_canvas.active_blueprint = p.to_string();
            }
        }
        if !state.node_canvas.active_blueprint.is_empty() {
            for kind in [
                "Branch",
                "ForLoop",
                "DoOnce",
                "CheckAndSpendResource",
                "TeleportEntity",
                "PlaySoundEvent",
                "SpawnParticleEffect",
                "SendBlueprintMessage",
            ] {
                if ui.button(format!("+ {kind}")).clicked() {
                    let count = session
                        .simulation
                        .blueprints
                        .get(&state.node_canvas.active_blueprint)
                        .map_or(0, |g| g.nodes.len());
                    let _ = session.execute(CommandRequest {
                        command_id: "blueprint.add_node".into(),
                        params: json!({
                            "graph_path": state.node_canvas.active_blueprint,
                            "node_kind": kind,
                            "position": [180.0 + (count as f32) * 35.0, 90.0 + ((count % 3) as f32) * 60.0]
                        }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
            }
        }
    });

    let pal = state.palette();
    let (rect, _resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 350.0), egui::Sense::drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(10, 13, 19));
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );

    // Subtle dot-grid canvas
    let step = 24.0;
    let dot_col = Color32::from_rgba_unmultiplied(148, 163, 184, 28);
    let mut y = rect.top() + step;
    while y < rect.bottom() {
        let mut x = rect.left() + step;
        while x < rect.right() {
            painter.circle_filled(Pos2::new(x, y), 1.0, dot_col);
            x += step;
        }
        y += step;
    }

    if let Some(graph) = session
        .simulation
        .blueprints
        .get(&state.node_canvas.active_blueprint)
    {
        for wire in &graph.wires {
            if let (Some(a), Some(b)) = (
                graph.find_node(&wire.from_node),
                graph.find_node(&wire.to_node),
            ) {
                let pa = Pos2::new(
                    rect.left() + a.position[0] + 172.0,
                    rect.top() + a.position[1] + 40.0,
                );
                let pb = Pos2::new(
                    rect.left() + b.position[0],
                    rect.top() + b.position[1] + 40.0,
                );
                paint_bezier_wire(&painter, pa, pb, pal.accent_selection, 2.2);
            }
        }
        for node in &graph.nodes {
            let pos = Pos2::new(
                rect.left() + node.position[0],
                rect.top() + node.position[1],
            );
            let box_rect = Rect::from_min_size(pos, Vec2::new(172.0, 66.0));
            let header_col = match node.kind {
                aurex_scripting::BlueprintNodeKind::EventBeginPlay
                | aurex_scripting::BlueprintNodeKind::EventTick
                | aurex_scripting::BlueprintNodeKind::EventInteract
                | aurex_scripting::BlueprintNodeKind::EventCustom(_) => pal.accent_primary,
                aurex_scripting::BlueprintNodeKind::Branch
                | aurex_scripting::BlueprintNodeKind::ForLoop
                | aurex_scripting::BlueprintNodeKind::DoOnce
                | aurex_scripting::BlueprintNodeKind::Sequence => pal.accent_selection,
                _ => pal.status_ok,
            };

            // Subtle drop shadow
            painter.rect_filled(
                box_rect.translate(Vec2::new(0.0, 4.0)),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(0, 0, 0, 95),
            );
            // Node card body
            painter.rect_filled(box_rect, CornerRadius::same(8), pal.surface_card);
            // Colored header bar
            let header_rect = Rect::from_min_size(pos, Vec2::new(172.0, 23.0));
            painter.rect_filled(
                header_rect,
                CornerRadius {
                    nw: 8,
                    ne: 8,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgba_unmultiplied(header_col.r(), header_col.g(), header_col.b(), 54),
            );
            painter.line_segment(
                [header_rect.left_bottom(), header_rect.right_bottom()],
                Stroke::new(1.0, header_col),
            );
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.border),
                egui::StrokeKind::Inside,
            );
            // Input & Output pin sockets
            painter.circle_filled(
                Pos2::new(box_rect.left(), pos.y + 42.0),
                4.2,
                pal.accent_selection,
            );
            painter.circle_filled(Pos2::new(box_rect.right(), pos.y + 42.0), 4.2, header_col);

            painter.text(
                pos + Vec2::new(10.0, 11.5),
                Align2::LEFT_CENTER,
                &node.title,
                FontId::proportional(11.5),
                pal.text_primary,
            );
            painter.text(
                pos + Vec2::new(10.0, 42.0),
                Align2::LEFT_CENTER,
                format!("{} pins", node.pins.len()),
                FontId::monospace(10.0),
                pal.text_muted,
            );
        }
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Click 'New Blueprint' above to open the Universal Blueprints 2.0 node graph",
            FontId::proportional(12.5),
            pal.text_secondary,
        );
    }
}

fn render_ai_control_center(ui: &mut Ui, session: &mut EngineSession) {
    ui.label(RichText::new("AI Agent Control Center (Local-Only Transport)").strong());
    ui.label(format!(
        "Registered Unified Commands: {}",
        session.engine.registry.count()
    ));
    ui.label(format!(
        "Audit Log Entries: {}",
        session.context.audit_log.entries.len()
    ));
    for entry in session.context.audit_log.entries.iter().rev().take(20) {
        ui.monospace(format!(
            "#{} [{}] {} ok={} {}",
            entry.seq, entry.agent_id, entry.command_id, entry.ok, entry.summary
        ));
    }
}

fn render_profiler_workspace(ui: &mut Ui, session: &mut EngineSession) {
    let sum = session.context.profiler.summarize();
    let sys = session.context.profiler.latest_system_telemetry();
    ui.label(format!(
        "Frame Metrics: samples={}, avg_fps={:.1}, 1%_low={:.1}, p95={:.2}ms, p99={:.2}ms",
        sum.sample_count, sum.fps_avg, sum.fps_one_percent_low, sum.frame_ms_p95, sum.frame_ms_p99
    ));
    ui.label(format!(
        "Host System: CPU={:.1}%, RAM={}/{} MB, RSS={} MB, Threads={}",
        sys.cpu_usage_percent,
        sys.ram_used_mb,
        sys.ram_total_mb,
        sys.process_rss_mb,
        sys.thread_count
    ));
    if let Some(gpu) = &sys.gpu_name {
        ui.label(format!(
            "GPU: {} | Util={:?}% | VRAM={:?}/{:?} MB",
            gpu, sys.gpu_util_percent, sys.vram_used_mb, sys.vram_total_mb
        ));
    }
}

fn render_debugger_workspace(ui: &mut Ui, session: &mut EngineSession) {
    ui.label(format!(
        "Blueprint Debugger Trace ({} steps):",
        session.simulation.blueprint_vm.debugger.trace.len()
    ));
    for t in session
        .simulation
        .blueprint_vm
        .debugger
        .trace
        .iter()
        .rev()
        .take(20)
    {
        ui.monospace(format!(
            "#{} {} ({})",
            t.step_index, t.node_title, t.node_id
        ));
    }
}

fn render_plugins_workspace(ui: &mut Ui, session: &mut EngineSession) {
    ui.label(format!(
        "Plugins loaded: {}",
        session.simulation.plugins.list_plugins().len()
    ));
    for p in session.simulation.plugins.list_plugins() {
        ui.label(format!("{} v{} by {}", p.name, p.version, p.author));
    }
}

fn render_build_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    if ui.button("Export Linux Standalone Game").clicked() {
        let resp = session.execute(CommandRequest {
            command_id: "game.build".into(),
            params: json!({ "platform": "linux_x64", "profile": "release" }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
        state.build_output_logs.push(resp.data.to_string());
        state.status_banner = if resp.ok {
            "Exported Linux bundle".into()
        } else {
            "Export failed".into()
        };
    }
    if ui.button("Prepare Windows Bundle").clicked() {
        let resp = session.execute(CommandRequest {
            command_id: "game.build".into(),
            params: json!({ "platform": "windows_x64", "profile": "release" }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
        state.build_output_logs.push(resp.data.to_string());
    }
}

fn render_settings_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    ui.checkbox(&mut state.settings.vsync, "VSync");
    ui.checkbox(&mut state.settings.enable_local_ipc, "Enable Loopback IPC");
    if ui.button("Toggle Industrial Dark / Studio Light").clicked() {
        state.theme_mode = match state.theme_mode {
            crate::theme::EditorThemeMode::IndustrialDark => {
                crate::theme::EditorThemeMode::StudioLight
            }
            crate::theme::EditorThemeMode::StudioLight => {
                crate::theme::EditorThemeMode::IndustrialDark
            }
        };
    }
}

fn render_script_editor_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut state.new_script_name);
        if ui.button("New Script").clicked()
            && let Some(root) = &session.context.active_project_root
        {
            let content = "#![forbid(unsafe_code)]\n\npub fn custom_tick(dt: f64) -> f64 {\n    dt * 2.0\n}\n";
            if let Ok(path) = ScriptManager::create_script_file(root, &state.new_script_name, content) {
                state.script_editor.active_file = Some(path);
                state.script_editor.buffer = content.to_string();
            }
        }
        if ui.button("Save & Compile Scripts").clicked() {
            if let Some(p) = &state.script_editor.active_file {
                let _ = std::fs::write(p, &state.script_editor.buffer);
            }
            let resp = session.execute(CommandRequest {
                command_id: "script.compile".into(),
                params: json!({}),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.script_editor.last_compile_output = resp.data.to_string();
        }
    });
    ui.add(
        egui::TextEdit::multiline(&mut state.script_editor.buffer)
            .code_editor()
            .desired_rows(14)
            .desired_width(f32::INFINITY),
    );
    if !state.script_editor.last_compile_output.is_empty() {
        ui.monospace(&state.script_editor.last_compile_output);
    }
}
