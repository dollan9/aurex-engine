#![forbid(unsafe_code)]

use crate::state::{BottomTabKind, EditorUiState, WorkspaceKind};
use aurex_commands::CommandRequest;
use aurex_core::{AssetId, EntityUuid};
use aurex_ecs::{DynamicComponents, EntityMeta, PropertyValue, Transform3D};
use aurex_rendering::{CameraMode, GizmoMode, RenderMode};
use aurex_session::EngineSession;
use egui::{Align, Color32, Layout, RichText, ScrollArea, Ui};
use serde_json::json;

pub fn render_menu_bar(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();
    egui::Panel::top("main_menu_bar")
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .stroke(egui::Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Project Manager").clicked() {
                        state.show_project_manager = true;
                        ui.close();
                    }
                    if ui.button("Save World (Ctrl+S)").clicked() {
                        let resp = session.execute(CommandRequest {
                            command_id: "world.save".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        state.dirty = !resp.ok;
                        state.status_banner = if resp.ok { "World saved".into() } else { format!("Save error: {:?}", resp.error) };
                        ui.close();
                    }
                    if ui.button("Exit Engine").clicked() {
                        *exit_requested = true;
                        ui.close();
                    }
                });

                ui.menu_button("Edit", |ui| {
                    if ui.button("Undo").clicked() {
                        let _ = session.execute(CommandRequest {
                            command_id: "editor.undo".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        ui.close();
                    }
                    if ui.button("Redo").clicked() {
                        let _ = session.execute(CommandRequest {
                            command_id: "editor.redo".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        ui.close();
                    }
                    if ui.button("Command Palette (Ctrl+P)").clicked() {
                        state.command_palette_open = true;
                        ui.close();
                    }
                });

                ui.menu_button("View", |ui| {
                    if ui.button("Toggle Theme (Dark / Light)").clicked() {
                        state.theme_mode = match state.theme_mode {
                            crate::theme::EditorThemeMode::IndustrialDark => crate::theme::EditorThemeMode::StudioLight,
                            crate::theme::EditorThemeMode::StudioLight => crate::theme::EditorThemeMode::IndustrialDark,
                        };
                        ui.close();
                    }
                    if ui.button("Toggle Maximize Viewport").clicked() {
                        state.viewport_maximized = !state.viewport_maximized;
                        ui.close();
                    }
                });

                ui.menu_button("Project", |ui| {
                    if ui.button("Project Settings").clicked() {
                        state.active_workspace = WorkspaceKind::Project;
                        ui.close();
                    }
                    if ui.button("Plugins").clicked() {
                        state.active_workspace = WorkspaceKind::Plugins;
                        ui.close();
                    }
                });

                ui.menu_button("World", |ui| {
                    if ui.button("World Workspace").clicked() {
                        state.active_workspace = WorkspaceKind::World;
                        ui.close();
                    }
                    if ui.button("World Generator").clicked() {
                        state.active_workspace = WorkspaceKind::WorldGenerator;
                        ui.close();
                    }
                    if ui.button("Terrain Editor").clicked() {
                        state.active_workspace = WorkspaceKind::Terrain;
                        ui.close();
                    }
                });

                ui.menu_button("Entity", |ui| {
                    for prim in ["cube", "sphere", "capsule", "cylinder", "plane", "cone"] {
                        if ui.button(format!("Spawn {prim}")).clicked() {
                            let resp = session.execute(CommandRequest {
                                command_id: "entity.create".into(),
                                params: json!({ "name": format!("Entity_{prim}"), "position": [0.0, 1.0, 0.0], "primitive": prim }),
                                dry_run: false,
                                agent_id: None,
                                transaction_id: None,
                            });
                            if resp.ok
                                && let Some(s) = resp.data.get("entity_uuid").and_then(|v| v.as_str())
                                && let Ok(id) = EntityUuid::parse(s)
                            {
                                state.outliner_selected = Some(id);
                                state.dirty = true;
                            }
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Component", |ui| {
                    let list: Vec<(String, String)> = session
                        .context
                        .ecs_world
                        .registry
                        .list()
                        .into_iter()
                        .map(|d| (d.type_id.0.clone(), d.display_name.clone()))
                        .collect();
                    for (tid, dname) in list {
                        if ui.button(dname).clicked()
                            && let Some(sel) = state.outliner_selected
                        {
                            let _ = session.execute(CommandRequest {
                                command_id: "entity.add_component".into(),
                                params: json!({ "entity_uuid": sel.to_string(), "type_id": tid }),
                                dry_run: false,
                                agent_id: None,
                                transaction_id: None,
                            });
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Assets", |ui| {
                    if ui.button("Open Asset Browser Workspace").clicked() {
                        state.active_workspace = WorkspaceKind::Assets;
                        ui.close();
                    }
                });

                ui.menu_button("Tools", |ui| {
                    if ui.button("Script Editor").clicked() {
                        state.active_workspace = WorkspaceKind::ScriptEditor;
                        ui.close();
                    }
                    if ui.button("Visual Scripting").clicked() {
                        state.active_workspace = WorkspaceKind::VisualScripting;
                        ui.close();
                    }
                });

                ui.menu_button("Simulation", |ui| {
                    if ui.button("World Observer").clicked() {
                        state.active_workspace = WorkspaceKind::WorldObserver;
                        ui.close();
                    }
                    if ui.button("NPC Engine").clicked() {
                        state.active_workspace = WorkspaceKind::NpcEngine;
                        ui.close();
                    }
                    if ui.button("Brain Editor").clicked() {
                        state.active_workspace = WorkspaceKind::BrainEditor;
                        ui.close();
                    }
                });

                ui.menu_button("AI", |ui| {
                    if ui.button("AI Control Center").clicked() {
                        state.active_workspace = WorkspaceKind::AiAgents;
                        ui.close();
                    }
                });

                ui.menu_button("Build", |ui| {
                    if ui.button("Build & Export Center").clicked() {
                        state.active_workspace = WorkspaceKind::Build;
                        ui.close();
                    }
                });

                ui.menu_button("Window", |ui| {
                    for ws in WorkspaceKind::all() {
                        if ui.button(ws.label()).clicked() {
                            state.active_workspace = *ws;
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Help", |ui| {
                    ui.label(format!("Dorex Engine v{}", env!("CARGO_PKG_VERSION")));
                    ui.label("Press Ctrl+P for Command Palette");
                });
            });
        });
}

pub fn render_toolbar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    egui::Panel::top("main_toolbar")
        .frame(
            egui::Frame::new()
                .fill(pal.surface_elevated)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .stroke(egui::Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Save").clicked() {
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
                if ui.button("Save All").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "world.save".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                    let _ = session.context.asset_db.save();
                    state.dirty = false;
                    state.status_banner = "Saved world and assets".into();
                }
                if ui.button("Undo").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "editor.undo".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                if ui.button("Redo").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "editor.redo".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                ui.separator();

                for (label, mode) in [
                    ("Select", None),
                    ("Move", Some(GizmoMode::Move)),
                    ("Rotate", Some(GizmoMode::Rotate)),
                    ("Scale", Some(GizmoMode::Scale)),
                ] {
                    let active = mode == Some(state.gizmo_mode);
                    if ui.selectable_label(active, label).clicked()
                        && let Some(m) = mode
                    {
                        state.gizmo_mode = m;
                    }
                }
                if ui
                    .button(if state.local_space { "Local" } else { "Global" })
                    .clicked()
                {
                    state.local_space = !state.local_space;
                }
                if ui
                    .button(if state.pivot_center {
                        "Pivot"
                    } else {
                        "Center"
                    })
                    .clicked()
                {
                    state.pivot_center = !state.pivot_center;
                }
                ui.checkbox(&mut state.grid_snap, "Grid Snap");
                ui.checkbox(&mut state.rotation_snap, "Rot Snap");
                ui.separator();

                let playing = session.context.pie_session.is_some();
                if ui
                    .add(
                        egui::Button::new(RichText::new("Play").color(if playing {
                            pal.status_ok
                        } else {
                            pal.text_primary
                        }))
                        .selected(playing),
                    )
                    .clicked()
                {
                    let _ = session.execute(CommandRequest {
                        command_id: "game.play".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                    state.status_banner = "Play-In-Editor active (isolated snapshot)".into();
                }
                if ui.button("Pause").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "simulation.pause".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                if ui.button("Stop").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "game.stop".into(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                    state.status_banner = "Stopped PIE and restored editor world".into();
                }
                if ui.button("Simulate").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "simulation.start".into(),
                        params: json!({ "headless": false }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                if ui.button("Step Frame").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "simulation.advance".into(),
                        params: json!({ "seconds": 0.05 }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                ui.separator();
                if ui.button("Build").clicked() {
                    state.active_workspace = WorkspaceKind::Build;
                }
                if ui.button("Search (Ctrl+P)").clicked() {
                    state.command_palette_open = true;
                }
            });

            // Workspace switcher ribbon
            ui.add_space(2.0);
            ScrollArea::horizontal()
                .id_salt("workspace_bar")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for ws in WorkspaceKind::all() {
                            let active = state.active_workspace == *ws;
                            let btn = egui::Button::new(
                                RichText::new(ws.label()).size(11.5).color(if active {
                                    pal.accent_primary
                                } else {
                                    pal.text_secondary
                                }),
                            )
                            .selected(active);
                            if ui.add(btn).clicked() {
                                state.active_workspace = *ws;
                            }
                        }
                    });
                });
        });
}

pub fn render_status_bar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    session.context.profiler.refresh_system_telemetry();
    let frame_sum = session.context.profiler.summarize();
    let sys = session.context.profiler.latest_system_telemetry();

    egui::Panel::bottom("main_status_bar")
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .inner_margin(egui::Margin::symmetric(10, 4))
                .stroke(egui::Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let proj_name = session
                    .context
                    .active_manifest
                    .as_ref()
                    .map(|m| m.name.as_str())
                    .unwrap_or("No Project");
                ui.label(RichText::new(format!("Project: {proj_name}")).strong());
                ui.separator();
                ui.label(if state.dirty {
                    "Unsaved changes"
                } else {
                    "Saved"
                });
                ui.separator();
                ui.label(format!(
                    "Entities: {}",
                    session.context.ecs_world.entity_count()
                ));
                ui.separator();
                ui.label(format!(
                    "NPCs: {}",
                    session.simulation.living_world.npcs.len()
                ));
                ui.separator();
                if frame_sum.sample_count > 0 {
                    ui.label(format!(
                        "FPS: {:.1} ({:.2} ms)",
                        frame_sum.fps_avg, frame_sum.frame_ms_avg
                    ));
                } else {
                    ui.label("FPS: measuring");
                }
                ui.separator();
                ui.label(format!(
                    "CPU: {:.1}% | RSS: {} MB",
                    sys.cpu_usage_percent, sys.process_rss_mb
                ));
                if let (Some(used), Some(total)) = (sys.vram_used_mb, sys.vram_total_mb) {
                    ui.separator();
                    ui.label(format!("VRAM: {used}/{total} MB"));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Sim: {} | {}",
                            if session.simulation.living_world.clock.paused {
                                "Paused"
                            } else {
                                "Running"
                            },
                            state.status_banner
                        ))
                        .size(11.5)
                        .color(pal.text_secondary),
                    );
                });
            });
        });
}

pub fn render_world_outliner(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        ui.label("Search:");
        ui.text_edit_singleline(&mut state.outliner_search);
        if ui.button("+ Cube").clicked() {
            let _ = session.execute(CommandRequest {
                command_id: "entity.create".into(),
                params: json!({ "name": "Cube", "position": [0.0, 0.5, 0.0], "primitive": "cube" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.dirty = true;
        }
    });
    ui.separator();

    let mut rows: Vec<(EntityUuid, String, bool)> = session
        .context
        .ecs_world
        .world
        .iter_entities()
        .filter_map(|e| {
            e.get::<EntityMeta>()
                .map(|m| (m.uuid, m.name.clone(), m.enabled))
        })
        .collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1));

    let q = state.outliner_search.to_ascii_lowercase();
    let mut deferred_action: Option<(EntityUuid, &str)> = None;

    ScrollArea::vertical().show(ui, |ui| {
        if rows.is_empty() {
            ui.add(
                egui::Label::new("Scene is empty. Spawn an entity or import a 3D model.").wrap(),
            );
            return;
        }
        for (uuid, name, enabled) in rows {
            if !q.is_empty() && !name.to_ascii_lowercase().contains(&q) {
                continue;
            }
            let selected = state.outliner_selected == Some(uuid);
            let label = if enabled {
                name.clone()
            } else {
                format!("{name} (disabled)")
            };
            let resp = ui.selectable_label(selected, label);
            if resp.clicked() {
                state.outliner_selected = Some(uuid);
                session.context.selected_entities = vec![uuid];
            }
            resp.context_menu(|ui| {
                for (action_key, title) in [
                    ("create_script", "Create Script"),
                    ("attach_script", "Attach Script"),
                    ("create_blueprint", "Create Blueprint"),
                    ("attach_blueprint", "Attach Blueprint"),
                    ("add_component", "Add Component"),
                    ("create_component", "Create Component"),
                    ("create_system", "Create System"),
                    ("create_event", "Create Event"),
                    ("create_variable", "Create Variable"),
                    ("create_function", "Create Function"),
                    ("create_interface", "Create Interface"),
                    ("create_shader", "Create Shader"),
                    ("create_prefab", "Create Prefab"),
                    ("create_plugin", "Create Plugin"),
                    ("make_npc", "Make NPC"),
                    ("make_creature", "Make Creature"),
                ] {
                    if ui.button(title).clicked() {
                        deferred_action = Some((uuid, action_key));
                        ui.close();
                    }
                }
            });
        }
    });

    if let Some((uuid, action)) = deferred_action {
        handle_outliner_context_action(session, state, uuid, action);
    }
}

fn handle_outliner_context_action(
    session: &mut EngineSession,
    state: &mut EditorUiState,
    uuid: EntityUuid,
    action: &str,
) {
    match action {
        "create_script" | "attach_script" | "create_system" => {
            let _ = session.execute(CommandRequest {
                command_id: "entity.add_component".into(),
                params: json!({ "entity_uuid": uuid.to_string(), "type_id": "aurex.rust_script" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.active_workspace = WorkspaceKind::ScriptEditor;
        }
        "create_blueprint" | "attach_blueprint" | "create_event" | "create_variable"
        | "create_function" | "create_interface" => {
            let _ = session.execute(CommandRequest {
                command_id: "entity.add_component".into(),
                params: json!({ "entity_uuid": uuid.to_string(), "type_id": "aurex.blueprint" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.active_workspace = WorkspaceKind::VisualScripting;
        }
        "create_component" | "add_component" => {
            state.outliner_selected = Some(uuid);
            state.status_banner =
                "Use Inspector -> Add Component or Register Custom Component".into();
        }
        "create_shader" => {
            state.active_workspace = WorkspaceKind::Materials;
        }
        "create_prefab" => {
            session.context.sync_world_doc_from_ecs();
            state.status_banner = format!("Snapshot prepared for prefab from {uuid}");
        }
        "create_plugin" => {
            state.active_workspace = WorkspaceKind::Plugins;
        }
        "make_npc" => {
            let resp = session.execute(CommandRequest {
                command_id: "npc.create".into(),
                params: json!({ "name": "NPC_Character", "entity_uuid": uuid.to_string(), "species": "human" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            if resp.ok {
                state.selected_npc_inspect = Some(uuid);
                state.active_workspace = WorkspaceKind::NpcEngine;
                state.status_banner = format!("Converted {uuid} into autonomous NPC");
            }
        }
        "make_creature" => {
            let _ = session.execute(CommandRequest {
                command_id: "npc.create".into(),
                params: json!({ "name": "Creature_Unit", "entity_uuid": uuid.to_string(), "species": "custom_creature" }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.active_workspace = WorkspaceKind::Creatures;
        }
        _ => {}
    }
}

pub fn render_inspector(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let Some(selected) = state.outliner_selected else {
        ui.label("Select an entity in the World Outliner to inspect its transform, components, scripts, and Blueprints.");
        return;
    };
    let Some(entity) = session.context.ecs_world.identities.get_entity(selected) else {
        ui.label("Selected entity no longer exists.");
        return;
    };

    ScrollArea::vertical().show(ui, |ui| {
        if let Some(mut meta) = session.context.ecs_world.world.get_mut::<EntityMeta>(entity) {
            ui.horizontal(|ui| {
                ui.checkbox(&mut meta.enabled, "");
                ui.text_edit_singleline(&mut meta.name);
            });
            ui.label(format!("Entity UUID: {}", meta.uuid));
            ui.horizontal(|ui| {
                ui.label("Layer:");
                ui.text_edit_singleline(&mut meta.layer);
            });
            ui.label(format!("Tags: {:?}", meta.tags));
        }

        ui.separator();
        ui.label(RichText::new("Transform").strong());
        let pos_speed = if state.grid_snap { 0.5 } else { 0.1 };
        let rot_speed = if state.rotation_snap { 15.0 } else { 0.5 };
        if let Some(mut tr) = session.context.ecs_world.world.get_mut::<Transform3D>(entity) {
            egui::Grid::new("tr_grid").num_columns(4).show(ui, |ui| {
                ui.label("Pos");
                ui.add(egui::DragValue::new(&mut tr.position[0]).speed(pos_speed));
                ui.add(egui::DragValue::new(&mut tr.position[1]).speed(pos_speed));
                ui.add(egui::DragValue::new(&mut tr.position[2]).speed(pos_speed));
                ui.end_row();
                ui.label("Rot");
                ui.add(egui::DragValue::new(&mut tr.rotation_deg[0]).speed(rot_speed));
                ui.add(egui::DragValue::new(&mut tr.rotation_deg[1]).speed(rot_speed));
                ui.add(egui::DragValue::new(&mut tr.rotation_deg[2]).speed(rot_speed));
                ui.end_row();
                ui.label("Scale");
                ui.add(egui::DragValue::new(&mut tr.scale[0]).speed(0.05));
                ui.add(egui::DragValue::new(&mut tr.scale[1]).speed(0.05));
                ui.add(egui::DragValue::new(&mut tr.scale[2]).speed(0.05));
                ui.end_row();
            });
        }

        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Make NPC").clicked() {
                handle_outliner_context_action(session, state, selected, "make_npc");
            }
            if ui.button("Duplicate").clicked() {
                let resp = session.execute(CommandRequest {
                    command_id: "entity.duplicate".into(),
                    params: json!({ "entity_uuid": selected.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                if resp.ok
                    && let Some(new_id_str) = resp.data.get("entity_uuid").and_then(|v| v.as_str())
                    && let Ok(new_id) = EntityUuid::parse(new_id_str)
                {
                    state.outliner_selected = Some(new_id);
                    state.status_banner = format!("Duplicated entity -> {new_id}");
                }
            }
            if ui.button("Create Prefab").clicked() {
                let resp = session.execute(CommandRequest {
                    command_id: "prefab.create".into(),
                    params: json!({
                        "name": format!("Prefab_{}", selected.to_string().chars().take(6).collect::<String>()),
                        "entity_uuid": selected.to_string(),
                    }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                if resp.ok {
                    state.status_banner = "Saved prefab from selected entity.".into();
                } else {
                    state.status_banner = resp
                        .error
                        .map_or_else(|| "Prefab save failed".to_string(), |e| e.message);
                }
            }
            if ui.button("Delete").clicked() {
                let _ = session.execute(CommandRequest {
                    command_id: "entity.delete".into(),
                    params: json!({ "entity_uuid": selected.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.outliner_selected = None;
            }
        });

        ui.separator();
        ui.label(RichText::new("Attached Components").strong());
        let mut prop_updates: Vec<(String, String, PropertyValue)> = Vec::new();
        let mut remove_comp: Option<String> = None;

        if let Some(dc) = session.context.ecs_world.world.get::<DynamicComponents>(entity) {
            for (tid, comp) in &dc.components {
                ui.collapsing(format!("{} ({})", tid, if comp.enabled { "on" } else { "off" }), |ui| {
                    if ui.small_button("Remove Component").clicked() {
                        remove_comp = Some(tid.clone());
                    }
                    for (fname, fval) in &comp.fields {
                        ui.horizontal(|ui| {
                            ui.label(fname);
                            match fval {
                                PropertyValue::Bool(b) => {
                                    let mut v = *b;
                                    if ui.checkbox(&mut v, "").changed() {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Bool(v)));
                                    }
                                }
                                PropertyValue::Int(i) => {
                                    let mut v = *i;
                                    if ui.add(egui::DragValue::new(&mut v)).changed() {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Int(v)));
                                    }
                                }
                                PropertyValue::Float(f) => {
                                    let mut v = *f;
                                    if ui.add(egui::DragValue::new(&mut v).speed(0.05)).changed() {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Float(v)));
                                    }
                                }
                                PropertyValue::String(s) => {
                                    let mut v = s.clone();
                                    if ui.text_edit_singleline(&mut v).changed() {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::String(v)));
                                    }
                                }
                                PropertyValue::ColorRgba(c) => {
                                    let mut rgba = *c;
                                    if ui.color_edit_button_rgba_unmultiplied(&mut rgba).changed() {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::ColorRgba(rgba)));
                                    }
                                }
                                PropertyValue::Enum { selected: sel, variants } => {
                                    let mut current = sel.clone();
                                    egui::ComboBox::from_id_salt(format!("{tid}_{fname}"))
                                        .selected_text(&current)
                                        .show_ui(ui, |ui| {
                                            for var in variants {
                                                if ui.selectable_value(&mut current, var.clone(), var).changed() {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Enum {
                                                            selected: current.clone(),
                                                            variants: variants.clone(),
                                                        },
                                                    ));
                                                }
                                            }
                                        });
                                }
                                PropertyValue::Vec2(v) => {
                                    let mut arr = *v;
                                    let c0 = ui.add(egui::DragValue::new(&mut arr[0]).speed(0.05)).changed();
                                    let c1 = ui.add(egui::DragValue::new(&mut arr[1]).speed(0.05)).changed();
                                    if c0 || c1 {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Vec2(arr)));
                                    }
                                }
                                PropertyValue::Vec3(v) => {
                                    let mut arr = *v;
                                    let c0 = ui.add(egui::DragValue::new(&mut arr[0]).speed(0.05)).changed();
                                    let c1 = ui.add(egui::DragValue::new(&mut arr[1]).speed(0.05)).changed();
                                    let c2 = ui.add(egui::DragValue::new(&mut arr[2]).speed(0.05)).changed();
                                    if c0 || c1 || c2 {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Vec3(arr)));
                                    }
                                }
                                PropertyValue::Vec4(v) => {
                                    let mut arr = *v;
                                    let c0 = ui.add(egui::DragValue::new(&mut arr[0]).speed(0.05)).changed();
                                    let c1 = ui.add(egui::DragValue::new(&mut arr[1]).speed(0.05)).changed();
                                    let c2 = ui.add(egui::DragValue::new(&mut arr[2]).speed(0.05)).changed();
                                    let c3 = ui.add(egui::DragValue::new(&mut arr[3]).speed(0.05)).changed();
                                    if c0 || c1 || c2 || c3 {
                                        prop_updates.push((tid.clone(), fname.clone(), PropertyValue::Vec4(arr)));
                                    }
                                }
                                PropertyValue::EntityRef(er) => {
                                    let mut s = er.map_or_else(String::new, |id| id.to_string());
                                    if ui.text_edit_singleline(&mut s).changed() {
                                        if s.trim().is_empty() {
                                            prop_updates.push((tid.clone(), fname.clone(), PropertyValue::EntityRef(None)));
                                        } else if let Ok(parsed) = EntityUuid::parse(s.trim()) {
                                            prop_updates.push((tid.clone(), fname.clone(), PropertyValue::EntityRef(Some(parsed))));
                                        }
                                    }
                                }
                                PropertyValue::AssetRef(ar) => {
                                    let mut s = ar.map_or_else(String::new, |id| id.0.to_string());
                                    if ui.text_edit_singleline(&mut s).changed() {
                                        if s.trim().is_empty() {
                                            prop_updates.push((tid.clone(), fname.clone(), PropertyValue::AssetRef(None)));
                                        } else {
                                            prop_updates.push((
                                                tid.clone(),
                                                fname.clone(),
                                                PropertyValue::AssetRef(Some(AssetId::from_relative_path(s.trim()))),
                                            ));
                                        }
                                    }
                                }
                                other => {
                                    ui.label(format!("{other:?}"));
                                }
                            }
                        });
                    }
                });
            }
        }

        if let Some(tid) = remove_comp
            && let Some(mut dc) = session.context.ecs_world.world.get_mut::<DynamicComponents>(entity)
        {
            dc.remove(&tid);
        }
        for (tid, fname, val) in prop_updates {
            let _ = session.context.ecs_world.set_property(selected, &tid, &fname, val);
            state.dirty = true;
        }

        ui.add_space(6.0);
        ui.menu_button("+ Add Component", |ui| {
            let descriptors: Vec<(String, String)> = session
                .context
                .ecs_world
                .registry
                .list()
                .into_iter()
                .map(|d| (d.type_id.0.clone(), d.display_name.clone()))
                .collect();
            for (tid, dname) in descriptors {
                if ui.button(dname).clicked() {
                    let _ = session.context.ecs_world.add_component(selected, &tid);
                    state.dirty = true;
                    ui.close();
                }
            }
        });
    });
}

pub fn render_viewport_header(ui: &mut Ui, state: &mut EditorUiState) {
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("vp_cam_mode")
            .selected_text(format!("{:?}", state.camera_mode))
            .show_ui(ui, |ui| {
                for m in [
                    CameraMode::FreeFly,
                    CameraMode::Orbit,
                    CameraMode::Top,
                    CameraMode::Bottom,
                    CameraMode::Front,
                    CameraMode::Back,
                    CameraMode::Left,
                    CameraMode::Right,
                ] {
                    if ui
                        .selectable_value(&mut state.camera_mode, m, format!("{m:?}"))
                        .changed()
                    {
                        state.viewport_camera.mode = m;
                    }
                }
            });

        egui::ComboBox::from_id_salt("vp_render_mode")
            .selected_text(format!("{:?}", state.render_mode))
            .show_ui(ui, |ui| {
                for r in [
                    RenderMode::Lit,
                    RenderMode::Unlit,
                    RenderMode::Wireframe,
                    RenderMode::CollisionView,
                    RenderMode::NavigationView,
                ] {
                    ui.selectable_value(&mut state.render_mode, r, format!("{r:?}"));
                }
            });

        if ui
            .button(if state.viewport_maximized {
                "Restore"
            } else {
                "Maximize"
            })
            .clicked()
        {
            state.viewport_maximized = !state.viewport_maximized;
        }
    });
}

pub fn render_bottom_deck(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal_wrapped(|ui| {
        for tab in BottomTabKind::all() {
            let active = state.active_bottom_tab == *tab;
            let btn = egui::Button::new(RichText::new(tab.label()).size(11.5).color(if active {
                pal.accent_primary
            } else {
                pal.text_secondary
            }))
            .selected(active);
            if ui.add(btn).clicked() {
                state.active_bottom_tab = *tab;
            }
        }
    });
    ui.separator();

    ScrollArea::vertical().show(ui, |ui| match state.active_bottom_tab {
        BottomTabKind::AssetBrowser => {
            let assets: Vec<_> = session
                .context
                .asset_db
                .list_all()
                .into_iter()
                .cloned()
                .collect();
            if assets.is_empty() {
                ui.label("No assets imported yet. Use Assets workspace to import GLTF/GLB/OBJ/PNG/WAV.");
            } else {
                for a in assets {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&a.name).strong());
                        ui.label(format!("{:?} | {} bytes", a.kind, a.byte_size));
                        if ui.small_button("Spawn").clicked() {
                            let _ = session.execute(CommandRequest {
                                command_id: "entity.create".into(),
                                params: json!({ "name": a.name, "asset_id": a.id.to_string(), "position": [0.0, 0.5, 0.0] }),
                                dry_run: false,
                                agent_id: None,
                                transaction_id: None,
                            });
                        }
                    });
                }
            }
        }
        BottomTabKind::Console | BottomTabKind::OutputLog => {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut state.console_input);
                if ui.button("Run Command").clicked() && !state.console_input.trim().is_empty() {
                    let cmd = state.console_input.trim().to_string();
                    let resp = session.execute(CommandRequest {
                        command_id: cmd.clone(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: Some("editor-console".into()),
                        transaction_id: None,
                    });
                    state.console_logs.push(format!("> {cmd} -> ok={} ({} us)", resp.ok, resp.duration_us));
                    state.console_input.clear();
                }
            });
            for line in state.console_logs.iter().rev().take(40) {
                ui.monospace(line);
            }
        }
        BottomTabKind::Problems => {
            if state.script_editor.diagnostics.is_empty() {
                ui.label("Zero compiler diagnostics.");
            } else {
                for d in &state.script_editor.diagnostics {
                    ui.colored_label(
                        pal.status_warn,
                        format!("{:?} [{}:{}:{}] {}", d.severity, d.file, d.line, d.column, d.message),
                    );
                }
            }
        }
        BottomTabKind::Terminal => {
            ui.monospace("Integrated command runner active. Use Console tab or `dorex` CLI.");
        }
        BottomTabKind::BuildOutput => {
            if state.build_output_logs.is_empty() {
                ui.label("No builds executed yet.");
            } else {
                for line in &state.build_output_logs {
                    ui.monospace(line);
                }
            }
        }
        BottomTabKind::AiActivity => {
            for entry in session.context.audit_log.entries.iter().rev().take(30) {
                ui.monospace(format!(
                    "#{} [{}] {} ok={} {}",
                    entry.seq, entry.agent_id, entry.command_id, entry.ok, entry.summary
                ));
            }
        }
        BottomTabKind::Profiler => {
            let sum = session.context.profiler.summarize();
            ui.label(format!(
                "Samples: {} | Avg FPS: {:.1} | 1% Low: {:.1} | P95: {:.2} ms | P99: {:.2} ms",
                sum.sample_count, sum.fps_avg, sum.fps_one_percent_low, sum.frame_ms_p95, sum.frame_ms_p99
            ));
        }
        BottomTabKind::Timeline => {
            ui.label(format!(
                "Simulation Clock: tick={}, elapsed={:.1}s, day={}, hour={:.2}",
                session.simulation.living_world.clock.tick,
                session.simulation.living_world.clock.elapsed_sim_seconds,
                session.simulation.living_world.clock.day_index(),
                session.simulation.living_world.clock.hour_of_day()
            ));
        }
        BottomTabKind::Debugger => {
            ui.label(format!(
                "Blueprint trace entries: {} | Paused node: {:?}",
                session.simulation.blueprint_vm.debugger.trace.len(),
                session.simulation.blueprint_vm.debugger.paused_at_node
            ));
        }
    });
}

pub fn render_command_palette(
    ctx: &egui::Context,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    if !state.command_palette_open {
        return;
    }
    let mut open = state.command_palette_open;
    egui::Window::new("Command Palette")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(480.0)
        .show(ctx, |ui| {
            ui.text_edit_singleline(&mut state.command_palette_query);
            let q = state.command_palette_query.to_ascii_lowercase();
            ui.separator();
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                let cmds: Vec<(String, String)> = session
                    .engine
                    .registry
                    .list()
                    .into_iter()
                    .map(|c| (c.id.0.clone(), c.description.clone()))
                    .collect();
                for (cid, desc) in cmds {
                    if !q.is_empty()
                        && !cid.to_ascii_lowercase().contains(&q)
                        && !desc.to_ascii_lowercase().contains(&q)
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(&cid).clicked() {
                            let resp = session.execute(CommandRequest {
                                command_id: cid.clone(),
                                params: json!({}),
                                dry_run: false,
                                agent_id: Some("command-palette".into()),
                                transaction_id: None,
                            });
                            state
                                .console_logs
                                .push(format!("Palette: {cid} -> ok={}", resp.ok));
                        }
                        ui.label(RichText::new(desc).size(11.5).color(Color32::GRAY));
                    });
                }
            });
        });
    state.command_palette_open = open;
}
