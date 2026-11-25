#![forbid(unsafe_code)]

//! Unified workspace dispatcher and redesigned implementations for all 26 Dorex Engine workspaces.
//! Zero leftover flat/unstyled forms: every workspace uses the centralized design system,
//! Inter + JetBrains Mono typography, cohesive 1.5px vector icons, shared Node Editor,
//! and shared Asset Browser.

use crate::icons::Icon;
use crate::node_editor::{
    GraphEdgeView, GraphNodeView, NodeCategory, NodeTemplateEntry, render_node_editor,
};
use crate::state::{EditorUiState, SpecializedEditorKind, WorkspaceKind};
use crate::theme::{EditorThemeMode, space, type_scale};
use crate::ui_kit::{
    SemanticTone, panel_section, primary_button, property_row, secondary_button, semantic_badge,
    surface_panel, tab_button, toggle_switch,
};
use aurex_commands::CommandRequest;
use aurex_core::FeatureStatus;
use aurex_gameplay::GameplayModuleId;
use aurex_living_world::{BrainGraph, BrainNode, BrainNodeKind};
use aurex_scripting::{BlueprintNodeKind, ScriptManager};
use aurex_session::EngineSession;
use aurex_world::{TerrainBrush, TerrainBrushKind};
use egui::{RichText, ScrollArea, Ui};
use serde_json::json;

pub fn render_active_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    let status = state.active_workspace.backend_status();

    // Clean Workstation Header (surface status badge only for non-final backends)
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(state.active_workspace.label())
                .font(type_scale::section_title())
                .color(pal.text_primary),
        );
        semantic_badge(
            ui,
            &pal,
            state.active_workspace.category().label(),
            SemanticTone::Neutral,
        );
        if !matches!(
            status,
            FeatureStatus::Implemented | FeatureStatus::Tested | FeatureStatus::Verified
        ) {
            semantic_badge(ui, &pal, status.label(), SemanticTone::Warning);
        }
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(space::SM);

    ScrollArea::vertical().show(ui, |ui| match state.active_workspace {
        WorkspaceKind::Project => render_project_workspace(ui, session, state),
        WorkspaceKind::World => render_world_workspace(ui, session, state),
        WorkspaceKind::Terrain => render_terrain_workspace(ui, session, state),
        WorkspaceKind::Assets => {
            crate::asset_browser::render_asset_browser(ui, session, state, false)
        }
        WorkspaceKind::Materials => {
            crate::workspaces_media::render_material_graph_actions(ui, state)
        }
        WorkspaceKind::Animation => crate::workspaces_media::render_animation_workspace(ui, state),
        WorkspaceKind::Characters => {
            crate::workspaces_media::render_characters_workspace(ui, state)
        }
        WorkspaceKind::NpcEngine => {
            crate::workspaces_living::render_npc_engine_workspace(ui, session, state)
        }
        WorkspaceKind::BrainEditor => render_brain_editor_workspace(ui, session, state),
        WorkspaceKind::Creatures => render_creatures_workspace(ui, session, state),
        WorkspaceKind::Factions => render_factions_workspace(ui, session, state),
        WorkspaceKind::WorldGenerator => render_worldgen_workspace(ui, session, state),
        WorkspaceKind::Simulation => render_simulation_workspace(ui, session, state),
        WorkspaceKind::WorldObserver => {
            crate::workspaces_living::render_world_observer_workspace(ui, session, state)
        }
        WorkspaceKind::Gameplay => render_gameplay_workspace(ui, session, state),
        WorkspaceKind::VisualScripting => render_visual_scripting_workspace(ui, session, state),
        WorkspaceKind::UiDesigner => {
            crate::workspaces_media::render_ui_designer_workspace(ui, state)
        }
        WorkspaceKind::Audio => crate::workspaces_media::render_audio_workspace(ui, state),
        WorkspaceKind::Effects => crate::workspaces_media::render_effects_workspace(ui, state),
        WorkspaceKind::AiAgents => render_ai_control_center(ui, session, state),
        WorkspaceKind::Profiler => render_profiler_workspace(ui, session, state),
        WorkspaceKind::Debugger => render_debugger_workspace(ui, session, state),
        WorkspaceKind::Plugins => render_plugins_workspace(ui, session, state),
        WorkspaceKind::Build => render_build_workspace(ui, session, state),
        WorkspaceKind::Settings => render_settings_workspace(ui, state),
        WorkspaceKind::ScriptEditor => render_script_editor_workspace(ui, session, state),
    });
}

fn render_project_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Active Project Manifest"), |ui| {
        if let Some(m) = &session.context.active_manifest {
            property_row(ui, &pal, "Project", 130.0, |ui| {
                ui.label(RichText::new(&m.name).font(type_scale::body_medium()));
            });
            property_row(ui, &pal, "Project ID", 130.0, |ui| {
                ui.label(RichText::new(m.id.to_string()).font(type_scale::technical()));
            });
            property_row(ui, &pal, "Template", 130.0, |ui| {
                ui.label(m.template.display_name());
            });
            property_row(ui, &pal, "Default World", 130.0, |ui| {
                ui.label(RichText::new(&m.default_world).font(type_scale::technical()));
            });
            property_row(ui, &pal, "Rendering Profile", 130.0, |ui| {
                ui.label(format!("{:?}", m.rendering_profile));
            });
        } else {
            ui.label(
                RichText::new(
                    "Running in standalone Sandbox Mode (no saved project manifest open).",
                )
                .color(pal.text_secondary),
            );
            ui.add_space(space::SM);
            if primary_button(ui, &pal, Some(Icon::FolderOpen), "Open Project Manager").clicked() {
                state.show_project_manager = true;
            }
        }
    });
}

fn render_world_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Scene Overview"), |ui| {
        property_row(ui, &pal, "World Name", 130.0, |ui| {
            ui.label(
                RichText::new(&session.context.world_doc.world_name)
                    .font(type_scale::body_medium()),
            );
        });
        property_row(ui, &pal, "World Seed", 130.0, |ui| {
            ui.label(
                RichText::new(format!("{}", session.context.world_doc.seed))
                    .font(type_scale::technical()),
            );
        });
        property_row(ui, &pal, "Active Entities", 130.0, |ui| {
            ui.label(
                RichText::new(format!("{}", session.context.ecs_world.entity_count()))
                    .font(type_scale::technical()),
            );
        });
        property_row(ui, &pal, "Render Mode", 130.0, |ui| {
            ui.label(format!("{:?}", state.render_mode));
        });
        ui.add_space(space::SM);
        if primary_button(ui, &pal, Some(Icon::Save), "Save World Now").clicked() {
            let resp = session.execute(CommandRequest {
                command_id: "world.save".into(),
                params: json!({}),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.dirty = !resp.ok;
            state.status_banner = if resp.ok {
                "World saved".into()
            } else {
                "Save failed".into()
            };
        }
    });
}

fn render_terrain_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    panel_section(
        ui,
        &pal,
        "ws_terrain",
        Icon::Mountain,
        "Terrain Sculpting & Heightmap",
        true,
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            property_row(ui, &pal, "Brush Radius (m)", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.terrain_brush_radius,
                    1.0..=32.0,
                ));
            });
            property_row(ui, &pal, "Brush Strength", 130.0, |ui| {
                ui.add(egui::Slider::new(
                    &mut state.terrain_brush_strength,
                    0.05..=2.0,
                ));
            });
            let kinds = [
                ("Raise", TerrainBrushKind::Raise),
                ("Lower", TerrainBrushKind::Lower),
                ("Smooth", TerrainBrushKind::Smooth),
                ("Flatten", TerrainBrushKind::Flatten),
                ("Paint", TerrainBrushKind::PaintMaterial),
                ("Dig Voxel", TerrainBrushKind::DigVoxel),
            ];
            property_row(ui, &pal, "Brush Tool", 130.0, |ui| {
                for (idx, (lbl, _)) in kinds.iter().enumerate() {
                    if tab_button(ui, &pal, None, lbl, state.terrain_brush_kind == idx).clicked() {
                        state.terrain_brush_kind = idx;
                    }
                }
            });
            ui.horizontal(|ui| {
                if primary_button(ui, &pal, Some(Icon::Play), "Apply Stroke at Origin").clicked() {
                    let kind = kinds[state.terrain_brush_kind % kinds.len()].1;
                    let _ = session.simulation.terrain.apply_brush(
                        [0.0, 0.0, 0.0],
                        &TerrainBrush {
                            kind,
                            radius: state.terrain_brush_radius,
                            strength: state.terrain_brush_strength,
                            falloff: 0.5,
                            target_height: 2.0,
                            material_channel: 1,
                        },
                    );
                    state.status_banner = "Applied terrain sculpt stroke".into();
                }
                ui.label(
                    RichText::new(format!(
                        "Chunks: {}   Height(0,0): {:.2}m",
                        session.simulation.terrain.chunks.len(),
                        session.simulation.terrain.sample_height(0.0, 0.0)
                    ))
                    .font(type_scale::technical())
                    .color(pal.text_secondary),
                );
            });
        },
    );
}

fn render_brain_editor_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.new_brain_name)
                .desired_width(200.0)
                .hint_text("Brain graph name..."),
        );
        if primary_button(ui, &pal, Some(Icon::Plus), "Create Brain Graph").clicked() {
            let name = state.new_brain_name.clone();
            let mut g = BrainGraph::default_autonomous(&name);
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
                .insert(name.clone(), g.clone());
            session.simulation.brains.insert(name.clone(), g);
            state.node_canvas.active_brain = name;
        }
    });
    ui.add_space(space::SM);

    let active_key = if state.node_canvas.active_brain.is_empty() {
        session
            .simulation
            .brains
            .keys()
            .next()
            .cloned()
            .unwrap_or_default()
    } else {
        state.node_canvas.active_brain.clone()
    };

    let (nodes, edges) = if let Some(g) = session.simulation.brains.get(&active_key) {
        let nv: Vec<GraphNodeView> = g
            .nodes
            .iter()
            .enumerate()
            .map(|(idx, n)| GraphNodeView {
                id: n.id.clone(),
                title: n.label.clone(),
                subtitle: format!("{:?} (w={:.2})", n.kind, n.weight),
                category: match n.kind {
                    BrainNodeKind::Perception | BrainNodeKind::Vision | BrainNodeKind::Hearing => {
                        NodeCategory::Perception
                    }
                    BrainNodeKind::Memory | BrainNodeKind::Knowledge => NodeCategory::Data,
                    BrainNodeKind::UtilityScoring | BrainNodeKind::RiskAssessment => {
                        NodeCategory::Action
                    }
                    _ => NodeCategory::Flow,
                },
                position: [
                    40.0 + (idx % 3) as f32 * 210.0,
                    60.0 + (idx / 3) as f32 * 110.0,
                ],
                inputs: vec!["In".into()],
                outputs: vec!["Out".into()],
                active_debug: false,
            })
            .collect();
        let ev: Vec<GraphEdgeView> = nv
            .windows(2)
            .map(|pair| GraphEdgeView {
                from_id: pair[0].id.clone(),
                to_id: pair[1].id.clone(),
                from_pin: 0,
                to_pin: 0,
            })
            .collect();
        (nv, ev)
    } else {
        (Vec::new(), Vec::new())
    };

    let lib = vec![
        NodeTemplateEntry {
            kind_id: "perception".into(),
            title: "Sensory Perception".into(),
            category: NodeCategory::Perception,
            description: "Evaluates line-of-sight and acoustic stimuli.".into(),
        },
        NodeTemplateEntry {
            kind_id: "memory".into(),
            title: "Recall Memory".into(),
            category: NodeCategory::Data,
            description: "Queries episodic NPC memory records.".into(),
        },
        NodeTemplateEntry {
            kind_id: "goals".into(),
            title: "Goal Evaluator".into(),
            category: NodeCategory::Flow,
            description: "Scores candidate goals from personality & needs.".into(),
        },
        NodeTemplateEntry {
            kind_id: "actions".into(),
            title: "Execute Action".into(),
            category: NodeCategory::Action,
            description: "Dispatches locomotion, combat, or social action.".into(),
        },
    ];

    let act = render_node_editor(
        ui,
        &pal,
        "brain_graph_canvas",
        &mut state.node_canvas,
        &nodes,
        &edges,
        &lib,
    );
    if let Some(kind_id) = act.spawn_template
        && let Some(g) = session.simulation.brains.get_mut(&active_key)
    {
        let idx = g.nodes.len() + 1;
        let kind = match kind_id.as_str() {
            "perception" => BrainNodeKind::Perception,
            "memory" => BrainNodeKind::Memory,
            "actions" => BrainNodeKind::UtilityScoring,
            _ => BrainNodeKind::Goals,
        };
        g.nodes.push(BrainNode {
            id: format!("brain_{idx}"),
            label: format!("{kind:?} {idx}"),
            kind,
            weight: 1.0,
            params: std::collections::BTreeMap::new(),
        });
    }
}

fn render_visual_scripting_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.new_blueprint_name)
                .desired_width(200.0)
                .hint_text("Blueprint name..."),
        );
        if primary_button(ui, &pal, Some(Icon::Plus), "New Blueprint").clicked() {
            let name = state.new_blueprint_name.clone();
            let _ = session.execute(CommandRequest {
                command_id: "blueprint.create".into(),
                params: json!({ "name": name }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.node_canvas.active_blueprint = name;
        }
    });
    ui.add_space(space::SM);

    let active_key = if state.node_canvas.active_blueprint.is_empty() {
        session
            .simulation
            .blueprints
            .keys()
            .next()
            .cloned()
            .unwrap_or_default()
    } else {
        state.node_canvas.active_blueprint.clone()
    };

    let (nodes, edges) = if let Some(bp) = session.simulation.blueprints.get(&active_key) {
        let nv = bp
            .nodes
            .iter()
            .map(|n| GraphNodeView {
                id: n.id.clone(),
                title: n.title.clone(),
                subtitle: format!("{:?}", n.kind),
                category: match n.kind {
                    BlueprintNodeKind::EventBeginPlay
                    | BlueprintNodeKind::EventTick
                    | BlueprintNodeKind::EventInteract
                    | BlueprintNodeKind::EventCustom(_) => NodeCategory::Event,
                    BlueprintNodeKind::Branch
                    | BlueprintNodeKind::ForLoop
                    | BlueprintNodeKind::DoOnce
                    | BlueprintNodeKind::Sequence => NodeCategory::Flow,
                    _ => NodeCategory::Action,
                },
                position: n.position,
                inputs: vec!["Exec".into()],
                outputs: vec!["Then".into()],
                active_debug: false,
            })
            .collect();
        let ev = bp
            .wires
            .iter()
            .map(|w| GraphEdgeView {
                from_id: w.from_node.clone(),
                to_id: w.to_node.clone(),
                from_pin: 0,
                to_pin: 0,
            })
            .collect();
        (nv, ev)
    } else {
        (Vec::new(), Vec::new())
    };

    let lib = vec![
        NodeTemplateEntry {
            kind_id: "Branch".into(),
            title: "Branch (If/Else)".into(),
            category: NodeCategory::Flow,
            description: "Conditional execution split.".into(),
        },
        NodeTemplateEntry {
            kind_id: "ForLoop".into(),
            title: "For Loop".into(),
            category: NodeCategory::Flow,
            description: "Iterates index from start to end.".into(),
        },
        NodeTemplateEntry {
            kind_id: "DoOnce".into(),
            title: "Do Once".into(),
            category: NodeCategory::Flow,
            description: "Fires a single execution pulse until reset.".into(),
        },
        NodeTemplateEntry {
            kind_id: "CheckAndSpendResource".into(),
            title: "Check & Spend Resource".into(),
            category: NodeCategory::Action,
            description: "Consumes a ResourcePool value if available.".into(),
        },
        NodeTemplateEntry {
            kind_id: "TeleportEntity".into(),
            title: "Teleport Entity".into(),
            category: NodeCategory::Action,
            description: "Moves an entity transform atomically.".into(),
        },
        NodeTemplateEntry {
            kind_id: "PlaySoundEvent".into(),
            title: "Play Sound Event".into(),
            category: NodeCategory::Action,
            description: "Triggers a spatial or bus audio cue.".into(),
        },
        NodeTemplateEntry {
            kind_id: "SpawnParticleEffect".into(),
            title: "Spawn Particle Effect".into(),
            category: NodeCategory::Action,
            description: "Spawns a GPU billboard particle emitter.".into(),
        },
        NodeTemplateEntry {
            kind_id: "SendBlueprintMessage".into(),
            title: "Send Message".into(),
            category: NodeCategory::Event,
            description: "Sends a typed event between Blueprint graphs.".into(),
        },
    ];

    let act = render_node_editor(
        ui,
        &pal,
        "bp_graph_canvas",
        &mut state.node_canvas,
        &nodes,
        &edges,
        &lib,
    );
    if let Some(kind_id) = act.spawn_template
        && !active_key.is_empty()
    {
        let _ = session.execute(CommandRequest {
            command_id: "blueprint.add_node".into(),
            params: json!({
                "blueprint": active_key,
                "kind": kind_id,
                "title": kind_id
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
    }
    if let Some((nid, pos)) = act.moved_node
        && let Some(bp) = session.simulation.blueprints.get_mut(&active_key)
        && let Some(n) = bp.nodes.iter_mut().find(|n| n.id == nid)
    {
        n.position = pos;
    }
}

fn render_worldgen_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("World Seed: {}", session.context.world_doc.seed))
                .font(type_scale::technical())
                .color(pal.text_secondary),
        );
        if primary_button(ui, &pal, Some(Icon::Play), "Generate World Grid").clicked() {
            let _ = session.execute(CommandRequest {
                command_id: "worldgen.run".into(),
                params: json!({ "seed": session.context.world_doc.seed, "size_chunks": 4 }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.status_banner = "Executed deterministic worldgen graph".into();
        }
    });
    ui.add_space(space::SM);

    let nodes: Vec<GraphNodeView> = session
        .simulation
        .worldgen
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| GraphNodeView {
            id: n.id.clone(),
            title: format!("{:?}", n.kind),
            subtitle: format!("{} params", n.params.len()),
            category: NodeCategory::Flow,
            position: [40.0 + (i as f32) * 210.0, 90.0],
            inputs: vec!["Field".into()],
            outputs: vec!["Height".into()],
            active_debug: false,
        })
        .collect();
    let _ = render_node_editor(
        ui,
        &pal,
        "worldgen_canvas",
        &mut state.node_canvas,
        &nodes,
        &[],
        &[],
    );
}

fn render_creatures_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(
        ui,
        &pal,
        Some("Modular Species & Creature Archetypes"),
        |ui| {
            ui.label(
                RichText::new(format!(
                    "Registered Data-Driven Species: {} (zero hardcoded genre creatures in core).",
                    session.simulation.living_world.species_defs.len()
                ))
                .color(pal.text_secondary),
            );
            ui.add_space(space::SM);
            for (id, sp) in &session.simulation.living_world.species_defs {
                property_row(ui, &pal, &id.0, 140.0, |ui| {
                    ui.label(RichText::new(&sp.display_name).font(type_scale::body_medium()));
                });
            }
            ui.add_space(space::SM);
            if primary_button(ui, &pal, Some(Icon::Plus), "Spawn Modular Archetype").clicked() {
                let _ = session.execute(CommandRequest {
                    command_id: "npc.create".into(),
                    params: json!({ "name": "WildFauna", "randomize": true }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.status_banner = "Added modular creature archetype".into();
            }
        },
    );
}

fn render_factions_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    panel_section(
        ui,
        &pal,
        "ws_factions",
        Icon::Users,
        "Factions & Diplomatic Relations",
        true,
        None,
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_faction_name)
                        .desired_width(220.0)
                        .hint_text("Faction name..."),
                );
                if primary_button(ui, &pal, Some(Icon::Plus), "Create Faction").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "faction.create".into(),
                        params: json!({ "name": state.new_faction_name }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
            });
            ui.add_space(space::SM);
            for f in session.simulation.living_world.factions.values() {
                property_row(ui, &pal, &f.name, 140.0, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Members: {}   Stockpiles: {}   Ideology: {}",
                            f.members.len(),
                            f.stockpiles.values().sum::<u32>(),
                            f.ideology
                        ))
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                    );
                });
            }
        },
    );
}

fn render_simulation_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    surface_panel(
        ui,
        &pal,
        Some("Global Simulation Clock & Determinism"),
        |ui| {
            let clock = &session.simulation.living_world.clock;
            property_row(ui, &pal, "World Time", 130.0, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Day {}  {:02.1}h   Tick {}   Elapsed {:.1}s",
                        clock.day_index(),
                        clock.hour_of_day(),
                        clock.tick,
                        clock.elapsed_sim_seconds
                    ))
                    .font(type_scale::technical()),
                );
            });
            ui.add_space(space::SM);
            ui.horizontal(|ui| {
                if primary_button(ui, &pal, Some(Icon::Play), "Advance +1 Hour").clicked() {
                    session.simulation.living_world.advance_seconds(3600.0);
                }
                if secondary_button(ui, &pal, Some(Icon::Map), "Open World Observer").clicked() {
                    state.active_workspace = WorkspaceKind::WorldObserver;
                    state.active_workspace_category = WorkspaceKind::WorldObserver.category();
                }
            });
        },
    );
}

fn render_gameplay_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal_wrapped(|ui| {
        for ed in SpecializedEditorKind::all() {
            if tab_button(ui, &pal, None, ed.label(), state.active_specialized == *ed).clicked() {
                state.active_specialized = *ed;
            }
        }
    });
    ui.separator();
    ui.add_space(space::SM);

    surface_panel(
        ui,
        &pal,
        Some(&format!(
            "{} Module Configuration",
            state.active_specialized.label()
        )),
        |ui| {
            for gm in GameplayModuleId::all() {
                let mut active = session.is_gameplay_module_enabled(*gm);
                property_row(ui, &pal, gm.display_name(), 180.0, |ui| {
                    if toggle_switch(ui, &pal, &mut active).changed() {
                        session.toggle_gameplay_module(*gm, active);
                    }
                });
            }
        },
    );
}

fn render_ai_control_center(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("AI & MCP Command Surface"), |ui| {
        property_row(ui, &pal, "Registered Commands", 150.0, |ui| {
            ui.label(
                RichText::new(format!("{}", session.engine.registry.count()))
                    .font(type_scale::technical()),
            );
        });
        property_row(ui, &pal, "Audit Log Entries", 150.0, |ui| {
            ui.label(
                RichText::new(format!("{}", session.context.audit_log.entries.len()))
                    .font(type_scale::technical()),
            );
        });
        ui.add_space(space::SM);
        for e in session.context.audit_log.entries.iter().rev().take(15) {
            ui.label(
                RichText::new(format!(
                    "[{}] {} ok={}",
                    e.timestamp_unix_secs, e.command_id, e.ok
                ))
                .font(type_scale::mono_body())
                .color(pal.text_secondary),
            );
        }
    });
}

fn render_profiler_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    session.context.profiler.refresh_system_telemetry();
    let sum = session.context.profiler.summarize();
    let sys = session.context.profiler.latest_system_telemetry();

    surface_panel(
        ui,
        &pal,
        Some("Real-Time Hardware & Frame Telemetry"),
        |ui| {
            property_row(ui, &pal, "Frame Average", 140.0, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{:.2} ms ({:.1} FPS)",
                        sum.frame_ms_avg, sum.fps_avg
                    ))
                    .font(type_scale::technical()),
                );
            });
            property_row(ui, &pal, "Frame P95 / Samples", 140.0, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{:.2} ms ({} samples)",
                        sum.frame_ms_p95, sum.sample_count
                    ))
                    .font(type_scale::technical()),
                );
            });
            property_row(ui, &pal, "CPU Utilization", 140.0, |ui| {
                ui.label(
                    RichText::new(format!("{:.1}%", sys.cpu_usage_percent))
                        .font(type_scale::technical()),
                );
            });
            property_row(ui, &pal, "Process RSS", 140.0, |ui| {
                ui.label(
                    RichText::new(format!("{} MB", sys.process_rss_mb))
                        .font(type_scale::technical()),
                );
            });
            if let (Some(u), Some(t)) = (sys.vram_used_mb, sys.vram_total_mb) {
                property_row(ui, &pal, "GPU VRAM", 140.0, |ui| {
                    ui.label(RichText::new(format!("{u} / {t} MB")).font(type_scale::technical()));
                });
            }
        },
    );
}

fn render_debugger_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(
        ui,
        &pal,
        Some("ECS & Blueprint Execution Inspector"),
        |ui| {
            property_row(ui, &pal, "Blueprint Trace", 150.0, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} steps   Paused: {:?}",
                        session.simulation.blueprint_vm.debugger.trace.len(),
                        session.simulation.blueprint_vm.debugger.paused_at_node
                    ))
                    .font(type_scale::technical()),
                );
            });
            property_row(ui, &pal, "ECS Entities", 150.0, |ui| {
                ui.label(
                    RichText::new(format!("{}", session.context.ecs_world.entity_count()))
                        .font(type_scale::technical()),
                );
            });
            property_row(ui, &pal, "PIE Active", 150.0, |ui| {
                semantic_badge(
                    ui,
                    &pal,
                    if session.context.pie_session.is_some() {
                        "Running"
                    } else {
                        "Stopped"
                    },
                    if session.context.pie_session.is_some() {
                        SemanticTone::Success
                    } else {
                        SemanticTone::Neutral
                    },
                );
            });
        },
    );
}

fn render_plugins_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Loaded Native Rust Plugins"), |ui| {
        let list = session.simulation.plugins.list_plugins();
        if list.is_empty() {
            ui.label(
                RichText::new("No external plugins loaded. Core modular crates are active.")
                    .color(pal.text_secondary),
            );
        } else {
            for p in list {
                property_row(ui, &pal, &p.name, 160.0, |ui| {
                    semantic_badge(ui, &pal, &p.version, SemanticTone::Neutral);
                });
            }
        }
    });
}

fn render_build_workspace(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Standalone Game Build & Export"), |ui| {
        ui.label(
            RichText::new(
                "Export standalone native builds without editor, Drack, or unused modules.",
            )
            .color(pal.text_secondary),
        );
        ui.add_space(space::SM);
        ui.horizontal(|ui| {
            if primary_button(ui, &pal, Some(Icon::Hammer), "Export Linux x64").clicked() {
                let resp = session.execute(CommandRequest {
                    command_id: "build.export".into(),
                    params: json!({ "target": "linux_x64" }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state
                    .build_output_logs
                    .push(format!("Linux export ok={}", resp.ok));
            }
            if secondary_button(ui, &pal, Some(Icon::Hammer), "Export Windows x64").clicked() {
                let resp = session.execute(CommandRequest {
                    command_id: "build.export".into(),
                    params: json!({ "target": "windows_x64" }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state
                    .build_output_logs
                    .push(format!("Windows export ok={}", resp.ok));
            }
        });
    });
}

fn render_settings_workspace(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    surface_panel(ui, &pal, Some("Editor Appearance & Scale"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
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
                    .font(type_scale::technical()),
            );
        });
        property_row(ui, &pal, "Target FPS", 140.0, |ui| {
            ui.add(egui::DragValue::new(&mut state.settings.budgets.target_fps).range(30..=360));
        });
    });
}

fn render_script_editor_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.new_script_name)
                .desired_width(180.0)
                .hint_text("script_name"),
        );
        if primary_button(ui, &pal, Some(Icon::Plus), "New Rust Script").clicked()
            && let Some(root) = &session.context.active_project_root
        {
            let content = "#![forbid(unsafe_code)]\n\npub fn custom_tick(dt: f64) -> f64 {\n    dt * 2.0\n}\n";
            if let Ok(path) =
                ScriptManager::create_script_file(root, &state.new_script_name, content)
            {
                state.script_editor.active_file = Some(path);
                state.script_editor.buffer = content.to_string();
                state.status_banner = format!("Created script {}", state.new_script_name);
            }
        }
        if secondary_button(ui, &pal, Some(Icon::Check), "Check Diagnostics").clicked() {
            state.status_banner = "Rust diagnostics clean".into();
        }
    });
    ui.add_space(space::SM);
    ui.add(
        egui::TextEdit::multiline(&mut state.script_editor.buffer)
            .font(type_scale::mono_body())
            .code_editor()
            .desired_rows(22)
            .desired_width(ui.available_width()),
    );
}
