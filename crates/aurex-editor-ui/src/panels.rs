#![forbid(unsafe_code)]

use crate::state::{
    BottomTabKind, EditorUiState, OutlinerFilterMode, OutlinerSortMode, WorkspaceCategory,
    WorkspaceKind,
};
use crate::theme::AurexPalette;
use crate::ui_kit::{
    animate_hover, axis_vec3_row, ease_out_cubic, lerp_color, mini_gauge_bar, paint_dorex_emblem,
    section_card, segmented_pill, segmented_pill_compact, status_pill,
};
use aurex_commands::CommandRequest;
use aurex_core::{AssetId, EntityUuid};
use aurex_ecs::{DynamicComponents, EntityMeta, PropertyValue, Transform3D};
use aurex_rendering::{CameraMode, GizmoMode, RenderMode};
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use serde_json::json;

fn toolbar_group<R>(ui: &mut Ui, pal: &AurexPalette, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(pal.surface_card)
        .corner_radius(CornerRadius::same(7))
        .stroke(Stroke::new(1.0, pal.border_subtle))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| ui.horizontal(add_contents).inner)
        .inner
}

pub fn render_menu_bar(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();
    egui::Panel::top("main_menu_bar")
        .frame(
            Frame::new()
                .fill(pal.bg)
                .inner_margin(Margin::symmetric(10, 4))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                // Brand badge inside top menu bar
                let (emblem_rect, emblem_resp) =
                    ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                paint_dorex_emblem(ui.painter(), emblem_rect.center(), 9.0, &pal);
                if emblem_resp
                    .on_hover_text("Return to Dorex Project Manager")
                    .clicked()
                {
                    state.show_project_manager = true;
                }
                ui.label(
                    RichText::new("DOREX")
                        .strong()
                        .size(12.0)
                        .color(pal.accent_primary),
                );
                ui.add_space(6.0);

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
                        state.status_banner = if resp.ok {
                            "World saved".into()
                        } else {
                            format!("Save error: {:?}", resp.error)
                        };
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
                            crate::theme::EditorThemeMode::IndustrialDark => {
                                crate::theme::EditorThemeMode::StudioLight
                            }
                            crate::theme::EditorThemeMode::StudioLight => {
                                crate::theme::EditorThemeMode::IndustrialDark
                            }
                        };
                        ui.close();
                    }
                    if ui.button("Toggle Viewport HUD").clicked() {
                        state.viewport_show_hud = !state.viewport_show_hud;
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
                                params: json!({
                                    "name": format!("Entity_{prim}"),
                                    "position": [0.0, 1.0, 0.0],
                                    "primitive": prim
                                }),
                                dry_run: false,
                                agent_id: None,
                                transaction_id: None,
                            });
                            if resp.ok
                                && let Some(s) =
                                    resp.data.get("entity_uuid").and_then(|v| v.as_str())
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
                                params: json!({
                                    "entity_uuid": sel.to_string(),
                                    "type_id": tid
                                }),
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
                            state.active_workspace_category = ws.category();
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Help", |ui| {
                    ui.label(format!("Dorex Engine v{}", env!("CARGO_PKG_VERSION")));
                    ui.label("Press Ctrl+P for Command Palette");
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if segmented_pill(
                        ui,
                        &pal,
                        "menu_cmd_palette",
                        "Ctrl+P Search",
                        state.command_palette_open,
                        pal.accent_selection,
                    )
                    .clicked()
                    {
                        state.command_palette_open = !state.command_palette_open;
                    }
                    if segmented_pill(
                        ui,
                        &pal,
                        "menu_hud_toggle",
                        "HUD",
                        state.viewport_show_hud,
                        pal.accent_primary,
                    )
                    .clicked()
                    {
                        state.viewport_show_hud = !state.viewport_show_hud;
                    }
                });
            });
        });
}

pub fn render_toolbar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    egui::Panel::top("main_toolbar")
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.surface)
                .inner_margin(Margin::symmetric(10, 5))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            // Row 1: Tactile grouped studio controls
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                // File & History Group
                toolbar_group(ui, &pal, |ui| {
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
                });

                // Transform & Snapping Group
                toolbar_group(ui, &pal, |ui| {
                    for (label, mode) in [
                        ("Move", GizmoMode::Move),
                        ("Rotate", GizmoMode::Rotate),
                        ("Scale", GizmoMode::Scale),
                    ] {
                        let active = state.gizmo_mode == mode;
                        if segmented_pill(ui, &pal, label, label, active, pal.accent_selection)
                            .clicked()
                        {
                            state.gizmo_mode = mode;
                        }
                    }
                    ui.separator();
                    if segmented_pill(
                        ui,
                        &pal,
                        "space_toggle",
                        if state.local_space { "Local" } else { "Global" },
                        state.local_space,
                        pal.accent_primary,
                    )
                    .clicked()
                    {
                        state.local_space = !state.local_space;
                    }
                    if segmented_pill(
                        ui,
                        &pal,
                        "pivot_toggle",
                        if state.pivot_center {
                            "Pivot"
                        } else {
                            "Center"
                        },
                        state.pivot_center,
                        pal.accent_primary,
                    )
                    .clicked()
                    {
                        state.pivot_center = !state.pivot_center;
                    }
                    if segmented_pill(
                        ui,
                        &pal,
                        "grid_snap_pill",
                        "Grid",
                        state.grid_snap,
                        pal.status_ok,
                    )
                    .clicked()
                    {
                        state.grid_snap = !state.grid_snap;
                    }
                    if segmented_pill(
                        ui,
                        &pal,
                        "rot_snap_pill",
                        "Angle",
                        state.rotation_snap,
                        pal.status_ok,
                    )
                    .clicked()
                    {
                        state.rotation_snap = !state.rotation_snap;
                    }
                });

                // Transport / Play-In-Editor Group
                toolbar_group(ui, &pal, |ui| {
                    let playing = session.context.pie_session.is_some();
                    if segmented_pill(ui, &pal, "tb_play", "Play", playing, pal.status_ok).clicked()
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
                    if segmented_pill(
                        ui,
                        &pal,
                        "tb_pause",
                        "Pause",
                        session.simulation.living_world.clock.paused,
                        pal.status_warn,
                    )
                    .clicked()
                    {
                        let _ = session.execute(CommandRequest {
                            command_id: "simulation.pause".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                    if segmented_pill(ui, &pal, "tb_stop", "Stop", false, pal.status_err).clicked()
                    {
                        let _ = session.execute(CommandRequest {
                            command_id: "game.stop".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        state.status_banner = "Stopped PIE and restored editor world".into();
                    }
                    if segmented_pill(
                        ui,
                        &pal,
                        "tb_sim",
                        "Simulate",
                        !session.simulation.living_world.clock.paused,
                        pal.accent_selection,
                    )
                    .clicked()
                    {
                        let _ = session.execute(CommandRequest {
                            command_id: "simulation.start".into(),
                            params: json!({ "headless": false }),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                    if ui.button("Step").clicked() {
                        let _ = session.execute(CommandRequest {
                            command_id: "simulation.advance".into(),
                            params: json!({ "seconds": 0.05 }),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                });

                // Build CTA
                let build_btn = egui::Button::new(
                    RichText::new("Build & Export")
                        .strong()
                        .size(11.5)
                        .color(Color32::from_rgb(10, 12, 16)),
                )
                .fill(pal.accent_primary)
                .corner_radius(CornerRadius::same(6));
                if ui.add(build_btn).clicked() {
                    state.active_workspace = WorkspaceKind::Build;
                    state.active_workspace_category = WorkspaceKind::Build.category();
                }
            });
        });

    // Dedicated Row 2 Panel: Structured 2-level Categorized Workspace Switcher
    egui::Panel::top("workspace_ribbon")
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.bg)
                .inner_margin(Margin::symmetric(10, 4))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new("WORKSPACES")
                        .size(9.5)
                        .strong()
                        .color(pal.text_muted),
                );
                ui.add_space(2.0);
                for cat in WorkspaceCategory::all() {
                    let active = state.active_workspace_category == *cat;
                    if segmented_pill_compact(
                        ui,
                        &pal,
                        cat.label(),
                        cat.label(),
                        active,
                        pal.accent_selection,
                    )
                    .clicked()
                    {
                        state.active_workspace_category = *cat;
                        if state.active_workspace.category() != *cat
                            && let Some(first) = cat.workspaces().first()
                        {
                            state.active_workspace = *first;
                        }
                    }
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                for ws in state.active_workspace_category.workspaces() {
                    let active = state.active_workspace == *ws;
                    if segmented_pill_compact(
                        ui,
                        &pal,
                        ws.label(),
                        ws.label(),
                        active,
                        pal.accent_primary,
                    )
                    .clicked()
                    {
                        state.active_workspace = *ws;
                    }
                }
            });
        });
}

pub fn render_status_bar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    session.context.profiler.refresh_system_telemetry();
    let frame_sum = session.context.profiler.summarize();
    let sys = session.context.profiler.latest_system_telemetry();
    let sim_running = !session.simulation.living_world.clock.paused;

    egui::Panel::bottom("main_status_bar")
        .frame(
            Frame::new()
                .fill(pal.bg)
                .inner_margin(Margin::symmetric(12, 5))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                // Subtle animated live pulse dot when simulation runs
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                let t = ui.ctx().input(|i| i.time) as f32;
                let pulse = if sim_running {
                    0.65 + 0.35 * (t * 3.0).sin()
                } else {
                    0.4
                };
                let dot_col = if sim_running {
                    pal.status_ok
                } else {
                    pal.status_warn
                };
                let halo = Color32::from_rgba_unmultiplied(
                    dot_col.r(),
                    dot_col.g(),
                    dot_col.b(),
                    (pulse * 80.0) as u8,
                );
                ui.painter().circle_filled(dot_rect.center(), 5.0, halo);
                ui.painter().circle_filled(dot_rect.center(), 3.0, dot_col);

                let proj_name = session
                    .context
                    .active_manifest
                    .as_ref()
                    .map(|m| m.name.as_str())
                    .unwrap_or("Sandbox Scene");
                ui.label(
                    RichText::new(proj_name)
                        .strong()
                        .size(11.5)
                        .color(pal.text_primary),
                );
                status_pill(
                    ui,
                    if state.dirty { "Modified" } else { "Saved" },
                    if state.dirty {
                        pal.status_warn
                    } else {
                        pal.status_ok
                    },
                    24,
                );

                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "Entities: {}  |  NPCs: {}",
                        session.context.ecs_world.entity_count(),
                        session.simulation.living_world.npcs.len()
                    ))
                    .size(11.0)
                    .color(pal.text_secondary),
                );

                ui.separator();
                if frame_sum.sample_count > 0 {
                    status_pill(
                        ui,
                        &format!(
                            "{:.0} FPS ({:.1} ms)",
                            frame_sum.fps_avg, frame_sum.frame_ms_avg
                        ),
                        pal.accent_selection,
                        24,
                    );
                } else {
                    status_pill(ui, "60Hz Ready", pal.accent_selection, 22);
                }

                ui.separator();
                mini_gauge_bar(
                    ui,
                    &pal,
                    &format!("CPU {:.0}%", sys.cpu_usage_percent),
                    sys.cpu_usage_percent / 100.0,
                    pal.accent_selection,
                );
                ui.label(
                    RichText::new(format!("RSS {} MB", sys.process_rss_mb))
                        .size(11.0)
                        .color(pal.text_secondary),
                );
                if let (Some(used), Some(total)) = (sys.vram_used_mb, sys.vram_total_mb)
                    && total > 0
                {
                    mini_gauge_bar(
                        ui,
                        &pal,
                        &format!("VRAM {used}/{total} MB"),
                        used as f32 / total as f32,
                        pal.accent_primary,
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(&state.status_banner)
                            .size(11.0)
                            .color(pal.text_secondary),
                    );
                });
            });
        });
}

pub fn render_world_outliner(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    // Top Search + Quick Spawn menu
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.outliner_search)
                .hint_text("Filter scene entities...")
                .desired_width((ui.available_width() - 78.0).max(80.0)),
        );
        ui.menu_button(
            RichText::new("+ Spawn").strong().color(pal.accent_primary),
            |ui| {
                for (label, prim) in [
                    ("Cube", "cube"),
                    ("Sphere", "sphere"),
                    ("Capsule", "capsule"),
                    ("Cylinder", "cylinder"),
                    ("Plane", "plane"),
                    ("Cone", "cone"),
                ] {
                    if ui.button(label).clicked() {
                        let resp = session.execute(CommandRequest {
                            command_id: "entity.create".into(),
                            params: json!({
                                "name": label,
                                "position": [0.0, 0.75, 0.0],
                                "primitive": prim
                            }),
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
            },
        );
    });

    ui.add_space(4.0);

    // Category Filter Strip (single crisp row)
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for filter in [
            OutlinerFilterMode::All,
            OutlinerFilterMode::Meshes,
            OutlinerFilterMode::Lights,
            OutlinerFilterMode::Npcs,
        ] {
            let active = state.outliner_filter == filter;
            if segmented_pill_compact(
                ui,
                &pal,
                filter.label(),
                filter.label(),
                active,
                pal.accent_selection,
            )
            .clicked()
            {
                state.outliner_filter = filter;
            }
        }
    });

    ui.add_space(4.0);
    // Sort & Entity Count Row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("Sort:").size(11.0).color(pal.text_muted));
        egui::ComboBox::from_id_salt("outliner_sort_combo")
            .width(86.0)
            .selected_text(state.outliner_sort.label())
            .show_ui(ui, |ui| {
                for mode in [
                    OutlinerSortMode::NameAsc,
                    OutlinerSortMode::NameDesc,
                    OutlinerSortMode::EnabledFirst,
                    OutlinerSortMode::ComponentsDesc,
                ] {
                    ui.selectable_value(&mut state.outliner_sort, mode, mode.label());
                }
            });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            status_pill(
                ui,
                &format!("{} total", session.context.ecs_world.entity_count()),
                pal.text_secondary,
                22,
            );
        });
    });

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    struct OutlinerRow {
        uuid: EntityUuid,
        name: String,
        enabled: bool,
        comp_count: usize,
        has_mesh: bool,
        has_light: bool,
        is_npc: bool,
    }

    let mut rows: Vec<OutlinerRow> = session
        .context
        .ecs_world
        .world
        .iter_entities()
        .filter_map(|e| {
            let meta = e.get::<EntityMeta>()?;
            let dc = e.get::<DynamicComponents>();
            let comp_count = dc.map_or(0, |d| d.components.len());
            let has_mesh = dc.is_some_and(|d| d.components.contains_key("aurex.mesh_renderer"));
            let has_light = dc.is_some_and(|d| d.components.contains_key("aurex.light"));
            let is_npc = session
                .simulation
                .living_world
                .npcs
                .contains_key(&meta.uuid);
            Some(OutlinerRow {
                uuid: meta.uuid,
                name: meta.name.clone(),
                enabled: meta.enabled,
                comp_count,
                has_mesh,
                has_light,
                is_npc,
            })
        })
        .collect();

    let q = state.outliner_search.trim().to_ascii_lowercase();
    rows.retain(|r| {
        let q_ok = q.is_empty() || r.name.to_ascii_lowercase().contains(&q);
        let f_ok = match state.outliner_filter {
            OutlinerFilterMode::All => true,
            OutlinerFilterMode::Meshes => r.has_mesh,
            OutlinerFilterMode::Lights => r.has_light,
            OutlinerFilterMode::Npcs => r.is_npc,
        };
        q_ok && f_ok
    });

    match state.outliner_sort {
        OutlinerSortMode::NameAsc => {
            rows.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            });
        }
        OutlinerSortMode::NameDesc => {
            rows.sort_by(|a, b| {
                b.name
                    .to_ascii_lowercase()
                    .cmp(&a.name.to_ascii_lowercase())
            });
        }
        OutlinerSortMode::EnabledFirst => {
            rows.sort_by(|a, b| b.enabled.cmp(&a.enabled).then_with(|| a.name.cmp(&b.name)));
        }
        OutlinerSortMode::ComponentsDesc => {
            rows.sort_by(|a, b| {
                b.comp_count
                    .cmp(&a.comp_count)
                    .then_with(|| a.name.cmp(&b.name))
            });
        }
    }

    let mut deferred_action: Option<(EntityUuid, &str)> = None;

    ScrollArea::vertical().show(ui, |ui| {
        if rows.is_empty() {
            section_card(ui, &pal, None, None, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new("No matching entities. Use '+ Spawn' above to add geometry.")
                            .size(11.5)
                            .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            });
            return;
        }

        for (idx, row) in rows.iter().enumerate() {
            let selected = state.outliner_selected == Some(row.uuid);
            let desired = Vec2::new(ui.available_width().max(120.0), 28.0);
            let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

            let row_id = ui.make_persistent_id(row.uuid.to_string());
            let hover_t = animate_hover(ui, row_id.with("oh"), resp.hovered());
            let sel_t = animate_hover(ui, row_id.with("os"), selected);

            let base_bg = if idx % 2 == 0 {
                pal.surface
            } else {
                Color32::from_rgba_unmultiplied(
                    pal.surface_card.r(),
                    pal.surface_card.g(),
                    pal.surface_card.b(),
                    160,
                )
            };
            let bg = if selected {
                pal.accent_selection_soft
            } else {
                lerp_color(base_bg, pal.surface_elevated, hover_t)
            };

            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(5), bg);
            if selected {
                p.rect_stroke(
                    rect,
                    CornerRadius::same(5),
                    Stroke::new(1.0, pal.accent_selection),
                    egui::StrokeKind::Inside,
                );
            }

            if sel_t > 0.02 {
                let bar = Rect::from_center_size(
                    Pos2::new(rect.left() + 3.0, rect.center().y),
                    Vec2::new(3.0, 16.0 * ease_out_cubic(sel_t)),
                );
                p.rect_filled(bar, 1.5, pal.accent_primary);
            }

            // Color-coded type badge dot/glyph
            let (glyph, badge_col) = if row.is_npc {
                ("N", pal.status_ok)
            } else if row.has_light {
                ("L", pal.accent_primary)
            } else if row.has_mesh {
                ("M", pal.accent_selection)
            } else {
                ("E", pal.text_muted)
            };
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 18.0, rect.center().y),
                Vec2::new(16.0, 16.0),
            );
            p.rect_filled(
                icon_rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(badge_col.r(), badge_col.g(), badge_col.b(), 36),
            );
            p.text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                FontId::monospace(9.5),
                badge_col,
            );

            let name_col = if !row.enabled {
                pal.text_muted
            } else if selected {
                pal.text_primary
            } else {
                lerp_color(pal.text_secondary, pal.text_primary, 0.6 + 0.4 * hover_t)
            };
            p.text(
                Pos2::new(rect.left() + 32.0, rect.center().y),
                Align2::LEFT_CENTER,
                &row.name,
                FontId::proportional(12.0),
                name_col,
            );

            // Right component count pill
            if row.comp_count > 0 {
                let pill_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 16.0, rect.center().y),
                    Vec2::new(20.0, 15.0),
                );
                p.rect_filled(pill_rect, CornerRadius::same(99), pal.control_bg);
                p.text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    row.comp_count.to_string(),
                    FontId::monospace(9.5),
                    pal.text_secondary,
                );
            }

            if resp.clicked() {
                state.outliner_selected = Some(row.uuid);
                session.context.selected_entities = vec![row.uuid];
            }

            let uuid = row.uuid;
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
            state.active_workspace_category = WorkspaceKind::ScriptEditor.category();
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
            state.active_workspace_category = WorkspaceKind::VisualScripting.category();
        }
        "create_component" | "add_component" => {
            state.outliner_selected = Some(uuid);
            state.status_banner =
                "Use Inspector -> Add Component or Register Custom Component".into();
        }
        "create_shader" => {
            state.active_workspace = WorkspaceKind::Materials;
            state.active_workspace_category = WorkspaceKind::Materials.category();
        }
        "create_prefab" => {
            session.context.sync_world_doc_from_ecs();
            state.status_banner = format!("Snapshot prepared for prefab from {uuid}");
        }
        "create_plugin" => {
            state.active_workspace = WorkspaceKind::Plugins;
            state.active_workspace_category = WorkspaceKind::Plugins.category();
        }
        "make_npc" => {
            let resp = session.execute(CommandRequest {
                command_id: "npc.create".into(),
                params: json!({
                    "name": "NPC_Character",
                    "entity_uuid": uuid.to_string(),
                    "species": "human"
                }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            if resp.ok {
                state.selected_npc_inspect = Some(uuid);
                state.active_workspace = WorkspaceKind::NpcEngine;
                state.active_workspace_category = WorkspaceKind::NpcEngine.category();
                state.status_banner = format!("Converted {uuid} into autonomous NPC");
            }
        }
        "make_creature" => {
            let _ = session.execute(CommandRequest {
                command_id: "npc.create".into(),
                params: json!({
                    "name": "Creature_Unit",
                    "entity_uuid": uuid.to_string(),
                    "species": "custom_creature"
                }),
                dry_run: false,
                agent_id: None,
                transaction_id: None,
            });
            state.active_workspace = WorkspaceKind::Creatures;
            state.active_workspace_category = WorkspaceKind::Creatures.category();
        }
        _ => {}
    }
}

pub fn render_inspector(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    let Some(selected) = state.outliner_selected else {
        section_card(ui, &pal, Some("Inspector"), Some(pal.text_muted), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new("Select an entity in the World Outliner or click an object in the 3D Viewport.")
                        .size(12.0)
                        .color(pal.text_secondary),
                )
                .wrap(),
            );
        });
        return;
    };
    let Some(entity) = session.context.ecs_world.identities.get_entity(selected) else {
        ui.label("Selected entity no longer exists.");
        return;
    };

    ScrollArea::vertical().show(ui, |ui| {
        // 1. Entity Identity Header Card
        section_card(ui, &pal, Some("Entity"), Some(pal.accent_selection), |ui| {
            if let Some(mut meta) = session.context.ecs_world.world.get_mut::<EntityMeta>(entity) {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut meta.enabled, "");
                    ui.add(
                        egui::TextEdit::singleline(&mut meta.name)
                            .desired_width((ui.available_width() - 8.0).max(100.0)),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let short_id: String = meta.uuid.to_string().chars().take(13).collect();
                    status_pill(ui, &format!("ID {short_id}"), pal.text_muted, 24);
                    status_pill(
                        ui,
                        if meta.enabled { "Active" } else { "Disabled" },
                        if meta.enabled {
                            pal.status_ok
                        } else {
                            pal.status_warn
                        },
                        26,
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Layer").size(11.5).color(pal.text_secondary));
                    ui.text_edit_singleline(&mut meta.layer);
                });
            }
        });

        ui.add_space(8.0);

        // 2. Transform Card with Unreal/Blender color-coded XYZ pills
        let pos_speed = if state.grid_snap { 0.5 } else { 0.1 };
        let rot_speed = if state.rotation_snap { 15.0 } else { 0.5 };
        section_card(ui, &pal, Some("Transform"), Some(pal.accent_primary), |ui| {
            if let Some(mut tr) = session.context.ecs_world.world.get_mut::<Transform3D>(entity) {
                if axis_vec3_row(ui, &pal, "Pos", &mut tr.position, pos_speed, [0.0, 0.0, 0.0]) {
                    state.dirty = true;
                }
                if axis_vec3_row(
                    ui,
                    &pal,
                    "Rot",
                    &mut tr.rotation_deg,
                    rot_speed,
                    [0.0, 0.0, 0.0],
                ) {
                    state.dirty = true;
                }
                if axis_vec3_row(ui, &pal, "Scale", &mut tr.scale, 0.05, [1.0, 1.0, 1.0]) {
                    state.dirty = true;
                }
            }
        });

        ui.add_space(8.0);

        // 3. Entity Actions Bar
        section_card(ui, &pal, Some("Quick Actions"), None, |ui| {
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
                        && let Some(new_id_str) =
                            resp.data.get("entity_uuid").and_then(|v| v.as_str())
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
                let del_btn = egui::Button::new(RichText::new("Delete").color(pal.status_err))
                    .fill(Color32::from_rgba_unmultiplied(
                        pal.status_err.r(),
                        pal.status_err.g(),
                        pal.status_err.b(),
                        24,
                    ));
                if ui.add(del_btn).clicked() {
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
        });

        ui.add_space(8.0);

        // 4. Attached Component Cards
        let mut prop_updates: Vec<(String, String, PropertyValue)> = Vec::new();
        let mut remove_comp: Option<String> = None;

        if let Some(dc) = session.context.ecs_world.world.get::<DynamicComponents>(entity) {
            for (tid, comp) in &dc.components {
                section_card(
                    ui,
                    &pal,
                    None,
                    None,
                    |ui| {
                        ui.collapsing(
                            RichText::new(tid).strong().color(pal.text_primary),
                            |ui| {
                                ui.horizontal(|ui| {
                                    status_pill(
                                        ui,
                                        if comp.enabled { "ENABLED" } else { "OFF" },
                                        if comp.enabled {
                                            pal.status_ok
                                        } else {
                                            pal.text_muted
                                        },
                                        26,
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button(
                                                RichText::new("Remove").color(pal.status_err),
                                            )
                                            .clicked()
                                        {
                                            remove_comp = Some(tid.clone());
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                                for (fname, fval) in &comp.fields {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(fname)
                                                .size(11.5)
                                                .color(pal.text_secondary),
                                        );
                                        match fval {
                                            PropertyValue::Bool(b) => {
                                                let mut v = *b;
                                                if ui.checkbox(&mut v, "").changed() {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Bool(v),
                                                    ));
                                                }
                                            }
                                            PropertyValue::Int(i) => {
                                                let mut v = *i;
                                                if ui.add(egui::DragValue::new(&mut v)).changed() {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Int(v),
                                                    ));
                                                }
                                            }
                                            PropertyValue::Float(f) => {
                                                let mut v = *f;
                                                if ui
                                                    .add(egui::DragValue::new(&mut v).speed(0.05))
                                                    .changed()
                                                {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Float(v),
                                                    ));
                                                }
                                            }
                                            PropertyValue::String(s) => {
                                                let mut v = s.clone();
                                                if ui.text_edit_singleline(&mut v).changed() {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::String(v),
                                                    ));
                                                }
                                            }
                                            PropertyValue::ColorRgba(c) => {
                                                let mut rgba = *c;
                                                if ui
                                                    .color_edit_button_rgba_unmultiplied(&mut rgba)
                                                    .changed()
                                                {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::ColorRgba(rgba),
                                                    ));
                                                }
                                            }
                                            PropertyValue::Enum {
                                                selected: sel,
                                                variants,
                                            } => {
                                                let mut current = sel.clone();
                                                egui::ComboBox::from_id_salt(format!(
                                                    "{tid}_{fname}"
                                                ))
                                                .selected_text(&current)
                                                .show_ui(ui, |ui| {
                                                    for var in variants {
                                                        if ui
                                                            .selectable_value(
                                                                &mut current,
                                                                var.clone(),
                                                                var,
                                                            )
                                                            .changed()
                                                        {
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
                                                let c0 = ui
                                                    .add(egui::DragValue::new(&mut arr[0]).speed(0.05))
                                                    .changed();
                                                let c1 = ui
                                                    .add(egui::DragValue::new(&mut arr[1]).speed(0.05))
                                                    .changed();
                                                if c0 || c1 {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Vec2(arr),
                                                    ));
                                                }
                                            }
                                            PropertyValue::Vec3(v) => {
                                                let mut arr = *v;
                                                let c0 = ui
                                                    .add(egui::DragValue::new(&mut arr[0]).speed(0.05))
                                                    .changed();
                                                let c1 = ui
                                                    .add(egui::DragValue::new(&mut arr[1]).speed(0.05))
                                                    .changed();
                                                let c2 = ui
                                                    .add(egui::DragValue::new(&mut arr[2]).speed(0.05))
                                                    .changed();
                                                if c0 || c1 || c2 {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Vec3(arr),
                                                    ));
                                                }
                                            }
                                            PropertyValue::Vec4(v) => {
                                                let mut arr = *v;
                                                let c0 = ui
                                                    .add(egui::DragValue::new(&mut arr[0]).speed(0.05))
                                                    .changed();
                                                let c1 = ui
                                                    .add(egui::DragValue::new(&mut arr[1]).speed(0.05))
                                                    .changed();
                                                let c2 = ui
                                                    .add(egui::DragValue::new(&mut arr[2]).speed(0.05))
                                                    .changed();
                                                let c3 = ui
                                                    .add(egui::DragValue::new(&mut arr[3]).speed(0.05))
                                                    .changed();
                                                if c0 || c1 || c2 || c3 {
                                                    prop_updates.push((
                                                        tid.clone(),
                                                        fname.clone(),
                                                        PropertyValue::Vec4(arr),
                                                    ));
                                                }
                                            }
                                            PropertyValue::EntityRef(er) => {
                                                let mut s = er
                                                    .map_or_else(String::new, |id| id.to_string());
                                                if ui.text_edit_singleline(&mut s).changed() {
                                                    if s.trim().is_empty() {
                                                        prop_updates.push((
                                                            tid.clone(),
                                                            fname.clone(),
                                                            PropertyValue::EntityRef(None),
                                                        ));
                                                    } else if let Ok(parsed) =
                                                        EntityUuid::parse(s.trim())
                                                    {
                                                        prop_updates.push((
                                                            tid.clone(),
                                                            fname.clone(),
                                                            PropertyValue::EntityRef(Some(parsed)),
                                                        ));
                                                    }
                                                }
                                            }
                                            PropertyValue::AssetRef(ar) => {
                                                let mut s = ar
                                                    .map_or_else(String::new, |id| id.0.to_string());
                                                if ui.text_edit_singleline(&mut s).changed() {
                                                    if s.trim().is_empty() {
                                                        prop_updates.push((
                                                            tid.clone(),
                                                            fname.clone(),
                                                            PropertyValue::AssetRef(None),
                                                        ));
                                                    } else {
                                                        prop_updates.push((
                                                            tid.clone(),
                                                            fname.clone(),
                                                            PropertyValue::AssetRef(Some(
                                                                AssetId::from_relative_path(
                                                                    s.trim(),
                                                                ),
                                                            )),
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
                            },
                        );
                    },
                );
                ui.add_space(6.0);
            }
        }

        if let Some(tid) = remove_comp
            && let Some(mut dc) = session
                .context
                .ecs_world
                .world
                .get_mut::<DynamicComponents>(entity)
        {
            dc.remove(&tid);
        }
        for (tid, fname, val) in prop_updates {
            let _ = session
                .context
                .ecs_world
                .set_property(selected, &tid, &fname, val);
            state.dirty = true;
        }

        ui.add_space(4.0);
        ui.menu_button(
            RichText::new("+ Add Component")
                .strong()
                .color(pal.accent_primary),
            |ui| {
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
            },
        );
    });
}

pub fn render_viewport_header(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        egui::ComboBox::from_id_salt("vp_cam_mode")
            .width(86.0)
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
            .width(96.0)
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

        if segmented_pill(
            ui,
            &pal,
            "vp_max_btn",
            if state.viewport_maximized {
                "Restore"
            } else {
                "Maximize"
            },
            state.viewport_maximized,
            pal.accent_primary,
        )
        .clicked()
        {
            state.viewport_maximized = !state.viewport_maximized;
        }
    });
}

pub fn render_bottom_deck(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for tab in BottomTabKind::all() {
            let active = state.active_bottom_tab == *tab;
            if segmented_pill_compact(
                ui,
                &pal,
                tab.label(),
                tab.label(),
                active,
                pal.accent_primary,
            )
            .clicked()
            {
                state.active_bottom_tab = *tab;
            }
        }
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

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
                ui.label(
                    RichText::new("No assets imported yet. Open Assets workspace to import GLTF/GLB/OBJ/PNG/WAV.")
                        .color(pal.text_secondary),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    for a in assets {
                        Frame::new()
                            .fill(pal.surface_card)
                            .corner_radius(CornerRadius::same(7))
                            .stroke(Stroke::new(1.0, pal.border_subtle))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&a.name).strong().size(12.0));
                                    ui.label(
                                        RichText::new(format!("{:?} | {} B", a.kind, a.byte_size))
                                            .size(10.5)
                                            .color(pal.text_muted),
                                    );
                                    if ui.small_button("Spawn").clicked() {
                                        let _ = session.execute(CommandRequest {
                                            command_id: "entity.create".into(),
                                            params: json!({
                                                "name": a.name,
                                                "asset_id": a.id.to_string(),
                                                "position": [0.0, 0.5, 0.0]
                                            }),
                                            dry_run: false,
                                            agent_id: None,
                                            transaction_id: None,
                                        });
                                    }
                                });
                            });
                    }
                });
            }
        }
        BottomTabKind::Console | BottomTabKind::OutputLog => {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.console_input)
                        .hint_text("Enter Dorex command ID (e.g. engine.status)..."),
                );
                if ui.button("Run Command").clicked() && !state.console_input.trim().is_empty() {
                    let cmd = state.console_input.trim().to_string();
                    let resp = session.execute(CommandRequest {
                        command_id: cmd.clone(),
                        params: json!({}),
                        dry_run: false,
                        agent_id: Some("editor-console".into()),
                        transaction_id: None,
                    });
                    state.console_logs.push(format!(
                        "> {cmd} -> ok={} ({} us)",
                        resp.ok, resp.duration_us
                    ));
                    state.console_input.clear();
                }
            });
            for line in state.console_logs.iter().rev().take(40) {
                ui.monospace(line);
            }
        }
        BottomTabKind::Problems => {
            if state.script_editor.diagnostics.is_empty() {
                status_pill(ui, "Zero compiler diagnostics", pal.status_ok, 26);
            } else {
                for d in &state.script_editor.diagnostics {
                    ui.colored_label(
                        pal.status_warn,
                        format!(
                            "{:?} [{}:{}:{}] {}",
                            d.severity, d.file, d.line, d.column, d.message
                        ),
                    );
                }
            }
        }
        BottomTabKind::Terminal => {
            ui.monospace("Integrated command runner active. Use Console tab or `dorex` CLI.");
        }
        BottomTabKind::BuildOutput => {
            if state.build_output_logs.is_empty() {
                ui.label(RichText::new("No builds executed yet.").color(pal.text_secondary));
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
            ui.horizontal_wrapped(|ui| {
                status_pill(ui, &format!("Samples {}", sum.sample_count), pal.accent_selection, 24);
                status_pill(ui, &format!("Avg {:.1} FPS", sum.fps_avg), pal.status_ok, 24);
                status_pill(
                    ui,
                    &format!("1% Low {:.1} FPS", sum.fps_one_percent_low),
                    pal.accent_primary,
                    24,
                );
                status_pill(
                    ui,
                    &format!("P95 {:.2} ms | P99 {:.2} ms", sum.frame_ms_p95, sum.frame_ms_p99),
                    pal.text_secondary,
                    24,
                );
            });
        }
        BottomTabKind::Timeline => {
            ui.horizontal_wrapped(|ui| {
                status_pill(
                    ui,
                    &format!("Tick {}", session.simulation.living_world.clock.tick),
                    pal.accent_primary,
                    24,
                );
                status_pill(
                    ui,
                    &format!(
                        "Day {} | {:.2}h",
                        session.simulation.living_world.clock.day_index(),
                        session.simulation.living_world.clock.hour_of_day()
                    ),
                    pal.accent_selection,
                    24,
                );
                ui.label(
                    RichText::new(format!(
                        "Elapsed: {:.1}s",
                        session.simulation.living_world.clock.elapsed_sim_seconds
                    ))
                    .color(pal.text_secondary),
                );
            });
        }
        BottomTabKind::Debugger => {
            ui.horizontal_wrapped(|ui| {
                status_pill(
                    ui,
                    &format!(
                        "Trace Entries: {}",
                        session.simulation.blueprint_vm.debugger.trace.len()
                    ),
                    pal.accent_selection,
                    24,
                );
                status_pill(
                    ui,
                    &format!(
                        "Paused: {:?}",
                        session.simulation.blueprint_vm.debugger.paused_at_node
                    ),
                    pal.accent_primary,
                    24,
                );
            });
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
    let pal = state.palette();
    let mut open = state.command_palette_open;
    egui::Window::new("Dorex Command Palette")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(540.0)
        .show(ctx, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.command_palette_query)
                    .hint_text("Type a command ID or action (60 engine commands)...")
                    .desired_width(ui.available_width()),
            );
            let q = state.command_palette_query.to_ascii_lowercase();
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                let cmds: Vec<(String, String, String)> = session
                    .engine
                    .registry
                    .list()
                    .into_iter()
                    .map(|c| (c.id.0.clone(), c.category.clone(), c.description.clone()))
                    .collect();
                for (cid, cat, desc) in cmds {
                    if !q.is_empty()
                        && !cid.to_ascii_lowercase().contains(&q)
                        && !desc.to_ascii_lowercase().contains(&q)
                        && !cat.to_ascii_lowercase().contains(&q)
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        status_pill(ui, &cat, pal.accent_selection, 22);
                        if ui
                            .button(RichText::new(&cid).monospace().color(pal.accent_primary))
                            .clicked()
                        {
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
                        ui.label(RichText::new(desc).size(11.5).color(pal.text_secondary));
                    });
                }
            });
        });
    state.command_palette_open = open;
}
