#![forbid(unsafe_code)]

//! Redesigned Dorex Engine Main Editor Panels:
//! - Compact single-tier Top Bar (Project Name, Menus, Categorized Workspace Selector, Search, Notifications, AI Status)
//! - Icon-driven Scene Toolbar (Select, Move, Rotate, Scale, Space, Snap, Transport, Camera/View)
//! - Modern World Outliner (Search, Filter, Hierarchy, Visibility/Lock icons, Multi-select, Context Menu)
//! - Professional Inspector (Collapsible component cards, subtle 3px XYZ markers, searchable Add Component)
//! - Dockable Bottom Panel (Assets, Console, Terminal, Problems, Output, AI Activity, Profiler, Timeline, Debugger)
//! - Discreet Technical Status Bar (JetBrains Mono metrics, zero loud badges)

use crate::icons::{Icon, paint_dorex_mark, paint_icon};
use crate::state::{
    BottomTabKind, EditorUiState, OutlinerFilterMode, OutlinerSortMode, WorkspaceCategory,
    WorkspaceKind,
};
use crate::theme::{EditorThemeMode, radius, space, type_scale};
use crate::ui_kit::{
    SemanticTone, danger_button, icon_button, icon_button_toned, lerp_color, mini_icon_button,
    paint_frame_gradient, paint_recessed_well_overlay, paint_top_bevel, paint_vertical_gradient,
    panel_section, primary_button, property_row, scalar_drag_f64, scalar_drag_i64, search_field,
    secondary_button, semantic_badge, tab_button, toggle_switch, toolbar_divider,
    toolbar_pill_group, vec3_input,
};
use aurex_commands::CommandRequest;
use aurex_core::{AssetId, EntityUuid};
use aurex_ecs::{DynamicComponents, EntityMeta, PropertyValue, Transform3D};
use aurex_rendering::{CameraMode, GizmoMode, RenderMode};
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use serde_json::json;

/// Formats the status bar FPS metric honestly without fabricating a fallback rate.
#[must_use]
pub fn format_fps_readout(frame_sum: &aurex_profiler::FrameMetricsSummary) -> String {
    if frame_sum.sample_count > 0 {
        format!(
            "{:.0} FPS ({:.1} ms)",
            frame_sum.fps_avg, frame_sum.frame_ms_avg
        )
    } else {
        "-- FPS".to_string()
    }
}

/// Returns the honest label, indicator color, and tooltip for the top-bar MCP IPC status pill.
#[must_use]
pub fn mcp_status_display(
    ipc_active: bool,
    pal: &crate::theme::AurexPalette,
) -> (&'static str, Color32, &'static str) {
    if ipc_active {
        (
            "MCP Ready",
            pal.success,
            "Live IPC server active - Open AI Control Center",
        )
    } else {
        (
            "MCP Offline",
            pal.text_muted,
            "Live IPC server inactive - Open AI Control Center",
        )
    }
}

/// Compact single-tier Top Bar: Project identity, Menus, Workspace Switcher, Search, Notifications, AI Status.
#[allow(clippy::too_many_lines)]
pub fn render_menu_bar(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();
    egui::Panel::top("main_top_bar")
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.sidebar)
                .inner_margin(Margin::symmetric(10, 4))
                .stroke(Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            let bar_r = ui.max_rect().expand2(Vec2::new(10.0, 4.0));
            paint_vertical_gradient(
                ui.painter(),
                bar_r,
                lerp_color(pal.surface_elevated, pal.sidebar, 0.35),
                pal.sidebar,
            );
            paint_top_bevel(ui.painter(), bar_r, 0.0, 18);
            egui::MenuBar::new().ui(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Studio Mark + Project Name
                let (mark_rect, mark_resp) =
                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                paint_dorex_mark(ui.painter(), mark_rect.center(), 20.0, &pal);
                if mark_resp.on_hover_text("Back to Project Manager").clicked() {
                    state.show_project_manager = true;
                    state.invalidate_project_registry_cache();
                }

                let proj_name = session
                    .context
                    .active_manifest
                    .as_ref()
                    .map(|m| m.name.as_str())
                    .unwrap_or("Sandbox Scene");
                ui.label(
                    RichText::new(proj_name)
                        .font(type_scale::panel_title())
                        .color(pal.text_primary),
                );

                toolbar_divider(ui, &pal);

                // Clean Menus
                ui.menu_button("File", |ui| {
                    if ui.button("Project Manager...").clicked() {
                        state.show_project_manager = true;
                        state.invalidate_project_registry_cache();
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
                            "Save failed".into()
                        };
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit Dorex Engine").clicked() {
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
                    ui.separator();
                    if ui.button("Command Palette (Ctrl+P)").clicked() {
                        state.command_palette_open = true;
                        ui.close();
                    }
                });

                ui.menu_button("View", |ui| {
                    if ui.button("Toggle Theme (Dark / Light)").clicked() {
                        state.theme_mode = match state.theme_mode {
                            EditorThemeMode::IndustrialDark => EditorThemeMode::StudioLight,
                            EditorThemeMode::StudioLight => EditorThemeMode::IndustrialDark,
                        };
                        ui.close();
                    }
                    ui.checkbox(&mut state.viewport_show_hud, "Viewport Toolbar & Gizmo");
                    ui.checkbox(&mut state.viewport_maximized, "Maximize Viewport");
                    ui.checkbox(&mut state.bottom_panel_collapsed, "Collapse Bottom Panel");
                });

                ui.menu_button("Entity", |ui| {
                    for (label, prim) in [
                        ("Cube", "cube"),
                        ("Sphere", "sphere"),
                        ("Capsule", "capsule"),
                        ("Cylinder", "cylinder"),
                        ("Plane", "plane"),
                        ("Cone", "cone"),
                    ] {
                        if ui.button(format!("Spawn {label}")).clicked() {
                            spawn_primitive(session, state, label, prim);
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Tools", |ui| {
                    for (lbl, ws) in [
                        ("Script Editor", WorkspaceKind::ScriptEditor),
                        ("Visual Scripting", WorkspaceKind::VisualScripting),
                        ("NPC Engine", WorkspaceKind::NpcEngine),
                        ("World Observer", WorkspaceKind::WorldObserver),
                        ("Profiler", WorkspaceKind::Profiler),
                        ("Build & Export", WorkspaceKind::Build),
                        ("Settings", WorkspaceKind::Settings),
                    ] {
                        if ui.button(lbl).clicked() {
                            state.active_workspace = ws;
                            state.active_workspace_category = ws.category();
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Window", |ui| {
                    for cat in WorkspaceCategory::all() {
                        ui.menu_button(cat.label(), |ui| {
                            for ws in cat.workspaces() {
                                if ui
                                    .selectable_label(state.active_workspace == *ws, ws.label())
                                    .clicked()
                                {
                                    state.active_workspace = *ws;
                                    state.active_workspace_category = *cat;
                                    ui.close();
                                }
                            }
                        });
                    }
                });

                ui.menu_button("Help", |ui| {
                    ui.label(format!("Dorex Engine v{}", env!("CARGO_PKG_VERSION")));
                    ui.label("Press Ctrl+P to open Global Command Palette");
                });

                toolbar_divider(ui, &pal);

                // Clean Categorized Workspace Selector Dropdown (ASCII safe, zero missing glyph)
                ui.menu_button(
                    RichText::new(format!("Workspace: {}", state.active_workspace.label()))
                        .font(type_scale::secondary_medium())
                        .color(pal.text_primary),
                    |ui| {
                        ui.set_min_width(220.0);
                        for cat in WorkspaceCategory::all() {
                            ui.label(
                                RichText::new(cat.label().to_ascii_uppercase())
                                    .font(type_scale::technical())
                                    .color(pal.text_muted),
                            );
                            for ws in cat.workspaces() {
                                if ui
                                    .selectable_label(state.active_workspace == *ws, ws.label())
                                    .clicked()
                                {
                                    state.active_workspace = *ws;
                                    state.active_workspace_category = *cat;
                                    ui.close();
                                }
                            }
                            ui.add_space(4.0);
                        }
                    },
                );

                // Right Side: Command Palette Search Trigger, Notifications, AI Status
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if icon_button(
                        ui,
                        &pal,
                        Icon::Settings,
                        state.active_workspace == WorkspaceKind::Settings,
                        "Engine Settings",
                    )
                    .clicked()
                    {
                        state.active_workspace = WorkspaceKind::Settings;
                        state.active_workspace_category = WorkspaceKind::Settings.category();
                    }

                    // Notifications Bell
                    if icon_button(
                        ui,
                        &pal,
                        Icon::Bell,
                        state.notifications_open,
                        "Notifications",
                    )
                    .clicked()
                    {
                        state.notifications_open = !state.notifications_open;
                    }

                    // Discreet AI / MCP Status Indicator reflecting actual live IPC server state
                    let (mcp_label, mcp_dot_col, mcp_tooltip) =
                        mcp_status_display(state.mcp_ipc_active, &pal);
                    let ai_resp = Frame::new()
                        .fill(pal.panel)
                        .corner_radius(radius::SM)
                        .stroke(Stroke::new(1.0, pal.border_subtle))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(88.0, 18.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (d, _) =
                                        ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                                    ui.painter().circle_filled(d.center(), 3.2, mcp_dot_col);
                                    ui.label(
                                        RichText::new(mcp_label)
                                            .font(type_scale::technical())
                                            .color(if state.mcp_ipc_active {
                                                pal.text_secondary
                                            } else {
                                                pal.text_muted
                                            }),
                                    );
                                },
                            );
                        })
                        .response;
                    if ai_resp
                        .interact(Sense::click())
                        .on_hover_text(mcp_tooltip)
                        .clicked()
                    {
                        state.active_workspace = WorkspaceKind::AiAgents;
                        state.active_workspace_category = WorkspaceKind::AiAgents.category();
                    }
                    paint_top_bevel(ui.painter(), ai_resp.rect, 3.0, 22);

                    // Global Search / Command Palette Trigger (fixed compact pill, forced LTR)
                    let search_btn = Frame::new()
                        .fill(pal.input_bg)
                        .corner_radius(radius::MD)
                        .stroke(Stroke::new(1.0, pal.border_subtle))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(142.0, 18.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ir.center(),
                                        13.0,
                                        Icon::Search,
                                        pal.text_muted,
                                    );
                                    ui.label(
                                        RichText::new("Search...")
                                            .font(type_scale::secondary())
                                            .color(pal.text_muted),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new("Ctrl+P")
                                                .font(type_scale::technical())
                                                .color(pal.text_muted),
                                        );
                                    });
                                },
                            );
                        })
                        .response;
                    paint_recessed_well_overlay(ui.painter(), search_btn.rect);
                    if search_btn.interact(Sense::click()).clicked() {
                        state.command_palette_open = !state.command_palette_open;
                    }
                });
            });
        });

    // Optional Notifications Popover Window
    if state.notifications_open {
        egui::Window::new("Notifications")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-12.0, 42.0))
            .default_width(300.0)
            .show(ui.ctx(), |ui| {
                for note in state.notifications.iter().rev().take(8) {
                    ui.label(
                        RichText::new(note)
                            .font(type_scale::secondary())
                            .color(pal.text_secondary),
                    );
                    ui.separator();
                }
                if secondary_button(ui, &pal, None, "Close").clicked() {
                    state.notifications_open = false;
                }
            });
    }
}

/// Clean Icon-Driven Scene Toolbar (Select, Move, Rotate, Scale, Space, Snap | Transport | View & Build).
#[allow(clippy::too_many_lines)]
pub fn render_toolbar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    egui::Panel::top("scene_toolbar")
        .exact_size(44.0)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.sidebar)
                .inner_margin(Margin::symmetric(10, 5))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            let tb_r = ui.max_rect().expand2(Vec2::new(10.0, 5.0));
            paint_vertical_gradient(
                ui.painter(),
                tb_r,
                lerp_color(pal.surface_elevated, pal.sidebar, 0.55),
                lerp_color(pal.sidebar, Color32::BLACK, 0.14),
            );
            paint_top_bevel(ui.painter(), tb_r, 0.0, 18);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Pill Group 1: File / History
                toolbar_pill_group(ui, &pal, |ui| {
                    if icon_button(ui, &pal, Icon::Save, state.dirty, "Save World (Ctrl+S)")
                        .clicked()
                    {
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
                    if icon_button(ui, &pal, Icon::Undo, false, "Undo (Ctrl+Z)").clicked() {
                        let _ = session.execute(CommandRequest {
                            command_id: "editor.undo".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                    if icon_button(ui, &pal, Icon::Redo, false, "Redo (Ctrl+Y)").clicked() {
                        let _ = session.execute(CommandRequest {
                            command_id: "editor.redo".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                });

                // Pill Group 2: Transform Gizmo Tools
                toolbar_pill_group(ui, &pal, |ui| {
                    if icon_button(
                        ui,
                        &pal,
                        Icon::MousePointer,
                        state.select_tool_active,
                        "Select Tool (Q)",
                    )
                    .clicked()
                    {
                        state.select_tool_active = true;
                    }
                    for (ic, mode, tip) in [
                        (Icon::Move, GizmoMode::Move, "Move Gizmo (W)"),
                        (Icon::RotateCw, GizmoMode::Rotate, "Rotate Gizmo (E)"),
                        (Icon::Scale, GizmoMode::Scale, "Scale Gizmo (R)"),
                    ] {
                        let active = !state.select_tool_active && state.gizmo_mode == mode;
                        if icon_button(ui, &pal, ic, active, tip).clicked() {
                            state.select_tool_active = false;
                            state.gizmo_mode = mode;
                        }
                    }
                });

                // Pill Group 3: Coordinate Space & Snapping
                toolbar_pill_group(ui, &pal, |ui| {
                    if icon_button(
                        ui,
                        &pal,
                        if state.local_space {
                            Icon::Cube
                        } else {
                            Icon::Globe
                        },
                        state.local_space,
                        if state.local_space {
                            "Coordinate Space: Local (click for Global)"
                        } else {
                            "Coordinate Space: Global (click for Local)"
                        },
                    )
                    .clicked()
                    {
                        state.local_space = !state.local_space;
                    }
                    if icon_button(
                        ui,
                        &pal,
                        Icon::Grid,
                        state.grid_snap,
                        "Toggle Grid Snapping",
                    )
                    .clicked()
                    {
                        state.grid_snap = !state.grid_snap;
                    }
                    if icon_button(
                        ui,
                        &pal,
                        Icon::Magnet,
                        state.rotation_snap,
                        "Toggle Angle Snapping",
                    )
                    .clicked()
                    {
                        state.rotation_snap = !state.rotation_snap;
                    }
                });

                // Pill Group 4: UE5 Transport Capsule (Play, Pause, Stop, Step, Simulate)
                let playing = session.context.pie_session.is_some();
                let paused = session.simulation.living_world.clock.paused;
                toolbar_pill_group(ui, &pal, |ui| {
                    if icon_button_toned(
                        ui,
                        &pal,
                        Icon::Play,
                        playing,
                        Some(pal.success),
                        "Play in Editor (F5)",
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
                        state.status_banner = "Play-in-Editor running".into();
                    }
                    if icon_button_toned(
                        ui,
                        &pal,
                        Icon::Pause,
                        paused && playing,
                        Some(pal.warning),
                        "Pause Simulation",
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
                    if icon_button_toned(
                        ui,
                        &pal,
                        Icon::Stop,
                        false,
                        Some(pal.error),
                        "Stop Play Session",
                    )
                    .clicked()
                    {
                        let _ = session.execute(CommandRequest {
                            command_id: "game.stop".into(),
                            params: json!({}),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        state.status_banner = "Stopped PIE".into();
                    }
                    if icon_button(ui, &pal, Icon::StepForward, false, "Step Simulation +50ms")
                        .clicked()
                    {
                        let _ = session.execute(CommandRequest {
                            command_id: "simulation.advance".into(),
                            params: json!({ "seconds": 0.05 }),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                    }
                    if icon_button(ui, &pal, Icon::Activity, !paused, "Simulate Living World")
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
                });

                toolbar_divider(ui, &pal);

                // Quick Primary Workspace Shortcuts (clean text tabs, zero rainbow clutter)
                for (ws, ic, lbl) in [
                    (WorkspaceKind::World, Icon::Cube, "World"),
                    (WorkspaceKind::Assets, Icon::Package, "Assets"),
                    (WorkspaceKind::Materials, Icon::Palette, "Materials"),
                    (
                        WorkspaceKind::VisualScripting,
                        Icon::GitBranch,
                        "Blueprints",
                    ),
                    (WorkspaceKind::NpcEngine, Icon::Brain, "NPC Engine"),
                    (WorkspaceKind::WorldObserver, Icon::Map, "Observer"),
                    (WorkspaceKind::ScriptEditor, Icon::FileCode, "Scripts"),
                ] {
                    if tab_button(ui, &pal, Some(ic), lbl, state.active_workspace == ws).clicked() {
                        state.active_workspace = ws;
                        state.active_workspace_category = ws.category();
                    }
                }

                // Right side: Build & Export (clean neutral secondary button, never loud yellow)
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, &pal, Some(Icon::Hammer), "Build").clicked() {
                        state.active_workspace = WorkspaceKind::Build;
                        state.active_workspace_category = WorkspaceKind::Build.category();
                    }
                });
            });
        });
}

/// Discreet Technical Status Bar (JetBrains Mono metrics, hairline dividers, zero colorful badges).
pub fn render_status_bar(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    session.context.profiler.refresh_system_telemetry();
    let frame_sum = session.context.profiler.summarize();
    let sys = session.context.profiler.latest_system_telemetry();
    let sim_running = !session.simulation.living_world.clock.paused;

    egui::Panel::bottom("main_status_bar")
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(pal.sidebar)
                .inner_margin(Margin::symmetric(12, 4))
                .stroke(Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            let sb_r = ui.max_rect().expand2(Vec2::new(12.0, 4.0));
            paint_vertical_gradient(
                ui.painter(),
                sb_r,
                lerp_color(pal.surface_elevated, pal.sidebar, 0.55),
                lerp_color(pal.sidebar, Color32::BLACK, 0.20),
            );
            paint_top_bevel(ui.painter(), sb_r, 0.0, 16);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                // Discreet live dot
                let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                let dot_col = if sim_running {
                    pal.success
                } else {
                    pal.text_muted
                };
                ui.painter().circle_filled(dot_r.center(), 3.2, dot_col);

                let proj_name = session
                    .context
                    .active_manifest
                    .as_ref()
                    .map(|m| m.name.as_str())
                    .unwrap_or("Sandbox Scene");
                ui.label(
                    RichText::new(format!(
                        "{proj_name} ({})",
                        if state.dirty { "Modified" } else { "Saved" }
                    ))
                    .font(type_scale::technical())
                    .color(if state.dirty {
                        pal.warning
                    } else {
                        pal.text_secondary
                    }),
                );

                ui.label(RichText::new("|").color(pal.border));
                ui.label(
                    RichText::new(format!(
                        "Entities: {}   NPCs: {}",
                        session.context.ecs_world.entity_count(),
                        session.simulation.living_world.npcs.len()
                    ))
                    .font(type_scale::technical())
                    .color(pal.text_secondary),
                );

                ui.label(RichText::new("|").color(pal.border));
                let fps_txt = format_fps_readout(&frame_sum);
                ui.label(
                    RichText::new(fps_txt)
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                );

                ui.label(RichText::new("|").color(pal.border));
                let vram_txt = match (sys.vram_used_mb, sys.vram_total_mb) {
                    (Some(u), Some(t)) if t > 0 => format!("   VRAM {u}/{t} MB"),
                    _ => String::new(),
                };
                ui.label(
                    RichText::new(format!(
                        "CPU {:.0}%   RAM {} MB{vram_txt}",
                        sys.cpu_usage_percent, sys.process_rss_mb
                    ))
                    .font(type_scale::technical())
                    .color(pal.text_muted),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Scale {:.0}%", state.ui_scale * 100.0))
                            .font(type_scale::technical())
                            .color(pal.text_muted),
                    );
                    ui.label(RichText::new("|").color(pal.border));
                    ui.label(
                        RichText::new(&state.status_banner)
                            .font(type_scale::technical())
                            .color(pal.text_secondary),
                    );
                });
            });
        });
}

fn spawn_primitive(
    session: &mut EngineSession,
    state: &mut EditorUiState,
    label: &str,
    prim: &str,
) {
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
        state.set_single_selection(Some(id));
        crate::sync_selection_to_session(state, session);
        state.dirty = true;
    }
}

/// Modern World Outliner: Search, Filter, Entity Vector Icons, Visibility (Eye) & Lock toggles, Multi-Select, Context Menus.
#[allow(clippy::too_many_lines)]
pub fn render_world_outliner(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    // Top Search + Filter + Spawn bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let search_w = (ui.available_width() - 84.0).max(80.0);
        search_field(
            ui,
            &pal,
            &mut state.outliner_search,
            "Filter entities...",
            search_w,
        );

        ui.menu_button("Sort", |ui| {
            ui.label(
                RichText::new("FILTER")
                    .font(type_scale::technical())
                    .color(pal.text_muted),
            );
            for f in [
                OutlinerFilterMode::All,
                OutlinerFilterMode::Meshes,
                OutlinerFilterMode::Lights,
                OutlinerFilterMode::Npcs,
            ] {
                ui.selectable_value(&mut state.outliner_filter, f, f.label());
            }
            ui.separator();
            ui.label(
                RichText::new("SORT")
                    .font(type_scale::technical())
                    .color(pal.text_muted),
            );
            for s in [
                OutlinerSortMode::NameAsc,
                OutlinerSortMode::NameDesc,
                OutlinerSortMode::EnabledFirst,
                OutlinerSortMode::ComponentsDesc,
            ] {
                ui.selectable_value(&mut state.outliner_sort, s, s.label());
            }
        });

        ui.menu_button("+", |ui| {
            for (label, prim) in [
                ("Cube", "cube"),
                ("Sphere", "sphere"),
                ("Capsule", "capsule"),
                ("Cylinder", "cylinder"),
                ("Plane", "plane"),
                ("Cone", "cone"),
            ] {
                if ui.button(label).clicked() {
                    spawn_primitive(session, state, label, prim);
                    ui.close();
                }
            }
        });
    });

    ui.add_space(6.0);

    // UE5-style Outliner Column Header Strip + Sunken Tree Well
    let hdr_strip = Frame::new()
        .fill(pal.surface_elevated)
        .corner_radius(CornerRadius {
            nw: 5,
            ne: 5,
            sw: 0,
            se: 0,
        })
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("ITEM LABEL")
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "TYPE  ({})",
                            session.context.ecs_world.entity_count()
                        ))
                        .font(type_scale::technical())
                        .color(pal.text_muted),
                    );
                });
            });
        });
    paint_top_bevel(ui.painter(), hdr_strip.response.rect, 4.0, 22);
    ui.add_space(1.0);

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
        .filter_map(|eref| {
            let meta = eref.get::<EntityMeta>()?;
            let dc = eref.get::<DynamicComponents>();
            let comp_count = dc.map_or(0, |d| d.components.len());
            let has_mesh = dc.is_some_and(|d| d.components.contains_key("aurex.mesh_renderer"));
            let has_light = dc.is_some_and(|d| d.components.keys().any(|k| k.contains("light")));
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

    let query = state.outliner_search.trim().to_ascii_lowercase();
    rows.retain(|r| {
        let mq = query.is_empty() || r.name.to_ascii_lowercase().contains(&query);
        let mf = match state.outliner_filter {
            OutlinerFilterMode::All => true,
            OutlinerFilterMode::Meshes => r.has_mesh,
            OutlinerFilterMode::Lights => r.has_light,
            OutlinerFilterMode::Npcs => r.is_npc,
        };
        mq && mf
    });

    match state.outliner_sort {
        OutlinerSortMode::NameAsc => rows.sort_by(|a, b| a.name.cmp(&b.name)),
        OutlinerSortMode::NameDesc => rows.sort_by(|a, b| b.name.cmp(&a.name)),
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

    let mut ctx_action: Option<(EntityUuid, &'static str)> = None;
    let tree_h = ui.available_height().max(120.0);
    let tree_well = Frame::new()
        .fill(pal.input_bg)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        })
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(4, 4))
        .show(ui, |ui| {
            ui.set_min_height((tree_h - 10.0).max(80.0));
            ui.set_min_width(ui.available_width());
            ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (row_idx, row) in rows.iter().enumerate() {
                    let selected = state.outliner_selected == Some(row.uuid)
                        || state.outliner_multi_selected.contains(&row.uuid);
                    let hidden = state.outliner_hidden.contains(&row.uuid);
                    let locked = state.outliner_locked.contains(&row.uuid);

                    let row_w = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 26.0), Sense::click());
                    let p = ui.painter();

                    let bg = if selected {
                        pal.selected_bg
                    } else if resp.hovered() {
                        pal.hover_bg
                    } else if row_idx % 2 == 1 {
                        lerp_color(pal.input_bg, pal.sidebar, 0.72)
                    } else {
                        Color32::TRANSPARENT
                    };
                    p.rect_filled(rect, radius::SM, bg);
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + 4.0, rect.bottom()),
                            Pos2::new(rect.right() - 4.0, rect.bottom()),
                        ],
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(
                                pal.border_subtle.r(),
                                pal.border_subtle.g(),
                                pal.border_subtle.b(),
                                120,
                            ),
                        ),
                    );

                    if selected {
                        p.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(rect.left(), rect.top() + 3.0),
                                Vec2::new(2.5, rect.height() - 6.0),
                            ),
                            CornerRadius::same(1),
                            pal.accent,
                        );
                    }

                    let (entity_icon, type_tag) = if row.is_npc {
                        (Icon::User, "NPC")
                    } else if row.has_light {
                        (Icon::Lightbulb, "Light")
                    } else if row.has_mesh {
                        (Icon::Cube, "StaticMesh")
                    } else {
                        (Icon::Layers, "Actor")
                    };
                    paint_icon(
                        p,
                        Pos2::new(rect.left() + 14.0, rect.center().y),
                        14.0,
                        entity_icon,
                        if selected {
                            pal.accent
                        } else {
                            pal.text_secondary
                        },
                    );

                    p.text(
                        Pos2::new(rect.left() + 28.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &row.name,
                        if selected {
                            type_scale::body_medium()
                        } else {
                            type_scale::body()
                        },
                        if hidden || !row.enabled {
                            pal.text_muted
                        } else {
                            pal.text_primary
                        },
                    );

                    // Quiet UE5 Type column when not hovered; reveal Eye & Lock controls on hover/select.
                    let show_controls = resp.hovered() || hidden || locked || selected;
                    if !show_controls {
                        p.text(
                            Pos2::new(rect.right() - 8.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            type_tag,
                            type_scale::technical(),
                            pal.text_muted,
                        );
                    }

                    // Right-side Visibility (Eye) & Lock icon toggles
                    let eye_rect = Rect::from_min_size(
                        Pos2::new(rect.right() - 44.0, rect.center().y - 10.0),
                        Vec2::splat(20.0),
                    );
                    let lock_rect = Rect::from_min_size(
                        Pos2::new(rect.right() - 22.0, rect.center().y - 10.0),
                        Vec2::splat(20.0),
                    );
                    if resp.hovered() || hidden || selected {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(eye_rect));
                        if mini_icon_button(
                            &mut child,
                            &pal,
                            if hidden { Icon::EyeOff } else { Icon::Eye },
                            hidden,
                            if hidden { "Show Entity" } else { "Hide Entity" },
                        )
                        .clicked()
                        {
                            if hidden {
                                state.outliner_hidden.remove(&row.uuid);
                            } else {
                                state.outliner_hidden.insert(row.uuid);
                            }
                        }
                    }
                    if resp.hovered() || locked {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(lock_rect));
                        if mini_icon_button(
                            &mut child,
                            &pal,
                            if locked { Icon::Lock } else { Icon::Unlock },
                            locked,
                            if locked {
                                "Unlock Entity"
                            } else {
                                "Lock Entity"
                            },
                        )
                        .clicked()
                        {
                            if locked {
                                state.outliner_locked.remove(&row.uuid);
                            } else {
                                state.outliner_locked.insert(row.uuid);
                            }
                        }
                    }

                    if resp.clicked() {
                        if ui.ctx().input(|i| i.modifiers.ctrl) {
                            state.toggle_multi_selection(row.uuid);
                        } else {
                            state.set_single_selection(Some(row.uuid));
                        }
                        crate::sync_selection_to_session(state, session);
                    }

                    resp.context_menu(|ui| {
                        if ui.button("Duplicate").clicked() {
                            ctx_action = Some((row.uuid, "duplicate"));
                            ui.close();
                        }
                        if ui.button("Make NPC").clicked() {
                            ctx_action = Some((row.uuid, "make_npc"));
                            ui.close();
                        }
                        if ui.button("Create Prefab").clicked() {
                            ctx_action = Some((row.uuid, "prefab"));
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new("Delete").color(pal.error))
                            .clicked()
                        {
                            ctx_action = Some((row.uuid, "delete"));
                            ui.close();
                        }
                    });
                }
            });
        });
    paint_recessed_well_overlay(ui.painter(), tree_well.response.rect);

    if let Some((uid, act)) = ctx_action {
        match act {
            "duplicate" => {
                let _ = session.execute(CommandRequest {
                    command_id: "entity.duplicate".into(),
                    params: json!({ "entity_uuid": uid.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.dirty = true;
            }
            "make_npc" => {
                let _ = session.execute(CommandRequest {
                    command_id: "npc.create".into(),
                    params: json!({ "name": "SceneNPC", "role": "scout" }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
            }
            "prefab" => {
                let _ = session.execute(CommandRequest {
                    command_id: "prefab.create".into(),
                    params: json!({ "entity_uuid": uid.to_string(), "name": "EntityPrefab" }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
            }
            "delete" => {
                let _ = session.execute(CommandRequest {
                    command_id: "entity.delete".into(),
                    params: json!({ "entity_uuid": uid.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.outliner_multi_selected.remove(&uid);
                if state.outliner_selected == Some(uid) {
                    state.outliner_selected = state.outliner_multi_selected.iter().next().copied();
                }
                crate::sync_selection_to_session(state, session);
                state.dirty = true;
            }
            _ => {}
        }
    }
}

fn humanize_identifier(raw: &str) -> String {
    let trimmed = raw.rsplit_once('.').map_or(raw, |(_, suffix)| suffix);
    match trimmed {
        "albedo" => "Base Color".to_string(),
        "mesh_asset" => "Static Mesh".to_string(),
        "cast_shadows" => "Cast Shadows".to_string(),
        "primitive" => "Primitive".to_string(),
        other => other
            .split('_')
            .filter(|s| !s.is_empty())
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Professional Inspector Panel: collapsible component sections, subtle 3px XYZ stripes,
/// 2-column Property Grid, humanized labels, and searchable Add Component picker.
#[allow(clippy::too_many_lines)]
pub fn render_inspector(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    let Some(selected) = state.outliner_selected else {
        ui.vertical_centered(|ui| {
            ui.add_space(32.0);
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            paint_icon(
                ui.painter(),
                ir.center(),
                22.0,
                Icon::Sliders,
                pal.text_muted,
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("No Entity Selected")
                    .font(type_scale::panel_title())
                    .color(pal.text_secondary),
            );
            ui.label(
                RichText::new("Select an entity in the World Outliner or Viewport.")
                    .font(type_scale::secondary())
                    .color(pal.text_muted),
            );
        });
        return;
    };

    let Some(entity) = session.context.ecs_world.identities.get_entity(selected) else {
        state.outliner_multi_selected.remove(&selected);
        state.outliner_selected = state.outliner_multi_selected.iter().next().copied();
        crate::sync_selection_to_session(state, session);
        return;
    };

    ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = space::SM;

        // Entity Identity Section
        let mut name = String::new();
        let mut enabled = true;
        let mut layer = String::new();
        if let Some(meta) = session.context.ecs_world.world.get::<EntityMeta>(entity) {
            name = meta.name.clone();
            enabled = meta.enabled;
            layer = meta.layer.clone();
        }

        let mut meta_changed = false;
        let card_w = ui.available_width().min(ui.max_rect().width()).max(160.0);
        let mut id_grad = None;
        let id_card = Frame::new()
            .fill(pal.panel)
            .corner_radius(radius::MD)
            .stroke(Stroke::new(1.0, pal.border))
            .shadow(egui::Shadow {
                offset: [0, 3],
                blur: 9,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 72),
            })
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                id_grad = Some(ui.painter().add(egui::Shape::Noop));
                let inner_w = (card_w - 22.0).max(136.0);
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                ui.horizontal(|ui| {
                    let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    ui.painter()
                        .rect_filled(ic_r, radius::SM, pal.surface_elevated);
                    paint_top_bevel(ui.painter(), ic_r, 2.0, 26);
                    paint_icon(ui.painter(), ic_r.center(), 14.0, Icon::Cube, pal.accent);
                    let w = (ui.available_width() - 42.0).max(68.0);
                    if ui
                        .add(egui::TextEdit::singleline(&mut name).desired_width(w))
                        .changed()
                    {
                        meta_changed = true;
                    }
                    if toggle_switch(ui, &pal, &mut enabled).changed() {
                        meta_changed = true;
                    }
                });
                ui.add_space(6.0);
                property_row(ui, &pal, "Entity ID", 68.0, |ui| {
                    ui.label(
                        RichText::new(&selected.to_string()[..13])
                            .font(type_scale::technical())
                            .color(pal.text_muted),
                    );
                });
                property_row(ui, &pal, "Layer", 68.0, |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut layer)
                                .desired_width(ui.available_width()),
                        )
                        .changed()
                    {
                        meta_changed = true;
                    }
                });
            });
        if let Some(slot) = id_grad {
            paint_frame_gradient(
                ui.painter(),
                slot,
                id_card.response.rect.shrink(1.0),
                5.0,
                lerp_color(pal.surface_elevated, pal.panel, 0.45),
                lerp_color(pal.panel, Color32::BLACK, 0.14),
            );
        }
        paint_top_bevel(ui.painter(), id_card.response.rect, 4.0, 24);

        if meta_changed
            && let Some(mut meta) = session
                .context
                .ecs_world
                .world
                .get_mut::<EntityMeta>(entity)
        {
            meta.name = name.clone();
            meta.enabled = enabled;
            meta.layer = layer;
            state.dirty = true;
        }

        // Transform Section (subtle 3px left color stripe markers inside recessed numeric wells)
        if let Some(mut tr) = session
            .context
            .ecs_world
            .world
            .get_mut::<Transform3D>(entity)
        {
            let mut pos = tr.position;
            let mut rot = tr.rotation_deg;
            let mut scl = tr.scale;
            let mut changed = false;

            panel_section(
                ui,
                &pal,
                "insp_transform",
                Icon::Move,
                "Transform",
                true,
                None,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    changed |= vec3_input(ui, &pal, "Position", &mut pos, 0.05, [0.0, 0.0, 0.0]);
                    changed |= vec3_input(ui, &pal, "Rotation", &mut rot, 0.5, [0.0, 0.0, 0.0]);
                    changed |= vec3_input(ui, &pal, "Scale", &mut scl, 0.02, [1.0, 1.0, 1.0]);
                },
            );

            if changed {
                tr.position = pos;
                tr.rotation_deg = rot;
                tr.scale = scl;
                state.dirty = true;
            }
        }

        // Attached Dynamic Components
        let mut prop_updates: Vec<(String, String, PropertyValue)> = Vec::new();
        let mut enable_updates: Vec<(String, bool)> = Vec::new();
        let mut remove_comp: Option<String> = None;

        if let Some(dc) = session
            .context
            .ecs_world
            .world
            .get::<DynamicComponents>(entity)
        {
            let cloned: Vec<_> = dc
                .components
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (tid, comp) in cloned {
                let mut comp_enabled = comp.enabled;
                let before_enabled = comp_enabled;
                let comp_icon = if tid.contains("mesh") {
                    Icon::Cube
                } else if tid.contains("light") {
                    Icon::Lightbulb
                } else if tid.contains("audio") {
                    Icon::Volume
                } else {
                    Icon::Sliders
                };

                let display_title = humanize_identifier(&tid);
                panel_section(
                    ui,
                    &pal,
                    &format!("comp_{tid}"),
                    comp_icon,
                    &display_title,
                    true,
                    Some(&mut comp_enabled),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (fname, fval) in &comp.fields {
                            let prop_label = humanize_identifier(fname);
                            property_row(ui, &pal, &prop_label, 96.0, |ui| match fval {
                                PropertyValue::Bool(b) => {
                                    let mut v = *b;
                                    if toggle_switch(ui, &pal, &mut v).changed() {
                                        prop_updates.push((
                                            tid.clone(),
                                            fname.clone(),
                                            PropertyValue::Bool(v),
                                        ));
                                    }
                                }
                                PropertyValue::Int(i) => {
                                    let mut v = *i;
                                    if scalar_drag_i64(ui, &pal, &mut v) {
                                        prop_updates.push((
                                            tid.clone(),
                                            fname.clone(),
                                            PropertyValue::Int(v),
                                        ));
                                    }
                                }
                                PropertyValue::Float(f) => {
                                    let mut v = *f;
                                    if scalar_drag_f64(ui, &pal, &mut v, 0.02) {
                                        prop_updates.push((
                                            tid.clone(),
                                            fname.clone(),
                                            PropertyValue::Float(v),
                                        ));
                                    }
                                }
                                PropertyValue::String(s) => {
                                    let mut v = s.clone();
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut v)
                                                .desired_width(ui.available_width()),
                                        )
                                        .changed()
                                    {
                                        prop_updates.push((
                                            tid.clone(),
                                            fname.clone(),
                                            PropertyValue::String(v),
                                        ));
                                    }
                                }
                                PropertyValue::ColorRgba(c) => {
                                    let mut rgba = *c;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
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
                                        let hex = format!(
                                            "#{:02X}{:02X}{:02X}",
                                            (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                                            (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                                            (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                                        );
                                        ui.label(
                                            RichText::new(hex)
                                                .font(type_scale::technical())
                                                .color(pal.text_muted),
                                        );
                                    });
                                }
                                PropertyValue::Enum {
                                    selected: sel,
                                    variants,
                                } => {
                                    let mut current = sel.clone();
                                    egui::ComboBox::from_id_salt(format!("{tid}_{fname}"))
                                        .width((ui.available_width() - 4.0).max(96.0))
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
                                PropertyValue::AssetRef(ar) => {
                                    let mut s = ar.map_or_else(String::new, |id| id.0.to_string());
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut s)
                                                .hint_text("None (drag or paste asset)")
                                                .desired_width(ui.available_width()),
                                        )
                                        .changed()
                                    {
                                        let next = if s.trim().is_empty() {
                                            PropertyValue::AssetRef(None)
                                        } else {
                                            PropertyValue::AssetRef(Some(
                                                AssetId::from_relative_path(s.trim()),
                                            ))
                                        };
                                        prop_updates.push((tid.clone(), fname.clone(), next));
                                    }
                                }
                                other => {
                                    ui.label(
                                        RichText::new(format!("{other:?}"))
                                            .font(type_scale::technical())
                                            .color(pal.text_muted),
                                    );
                                }
                            });
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&tid)
                                    .font(type_scale::technical())
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if danger_button(ui, &pal, Some(Icon::Trash), "Remove").clicked() {
                                    remove_comp = Some(tid.clone());
                                }
                            });
                        });
                    },
                );

                if comp_enabled != before_enabled {
                    enable_updates.push((tid, comp_enabled));
                }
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
            state.dirty = true;
        }
        for (tid, en) in enable_updates {
            if let Some(mut dc) = session
                .context
                .ecs_world
                .world
                .get_mut::<DynamicComponents>(entity)
                && let Some(c) = dc.components.get_mut(&tid)
            {
                c.enabled = en;
                state.dirty = true;
            }
        }
        for (tid, fname, val) in prop_updates {
            let _ = session
                .context
                .ecs_world
                .set_property(selected, &tid, &fname, val);
            state.dirty = true;
        }

        // Quick Actions Row
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if secondary_button(ui, &pal, Some(Icon::Copy), "Duplicate").clicked() {
                let _ = session.execute(CommandRequest {
                    command_id: "entity.duplicate".into(),
                    params: json!({ "entity_uuid": selected.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.dirty = true;
            }
            if secondary_button(ui, &pal, Some(Icon::User), "Make NPC").clicked() {
                let _ = session.execute(CommandRequest {
                    command_id: "npc.create".into(),
                    params: json!({ "name": name, "role": "scout" }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
            }
            if danger_button(ui, &pal, Some(Icon::Trash), "Delete").clicked() {
                let _ = session.execute(CommandRequest {
                    command_id: "entity.delete".into(),
                    params: json!({ "entity_uuid": selected.to_string() }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                state.outliner_multi_selected.remove(&selected);
                state.outliner_selected = state.outliner_multi_selected.iter().next().copied();
                crate::sync_selection_to_session(state, session);
                state.dirty = true;
            }
        });

        ui.add_space(4.0);

        // Searchable Add Component Picker
        if primary_button(ui, &pal, Some(Icon::Plus), "Add Component").clicked() {
            state.inspector_add_comp_open = !state.inspector_add_comp_open;
        }
        if state.inspector_add_comp_open {
            Frame::new()
                .fill(pal.surface_elevated)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    search_field(
                        ui,
                        &pal,
                        &mut state.inspector_add_comp_search,
                        "Search components...",
                        ui.available_width(),
                    );
                    ui.add_space(4.0);
                    let q = state.inspector_add_comp_search.trim().to_ascii_lowercase();
                    let descriptors: Vec<(String, String)> = session
                        .context
                        .ecs_world
                        .registry
                        .list()
                        .into_iter()
                        .map(|d| (d.type_id.0.clone(), d.display_name.clone()))
                        .collect();
                    ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                        for (tid, dname) in descriptors {
                            if !q.is_empty()
                                && !dname.to_ascii_lowercase().contains(&q)
                                && !tid.to_ascii_lowercase().contains(&q)
                            {
                                continue;
                            }
                            if ui.selectable_label(false, &dname).clicked() {
                                let _ = session.context.ecs_world.add_component(selected, &tid);
                                state.dirty = true;
                                state.inspector_add_comp_open = false;
                            }
                        }
                    });
                });
        }
    });
}

/// Discreet Solid-Dark Viewport Overlay Controls (no glassmorphism).
pub fn render_viewport_header(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if secondary_button(
            ui,
            &pal,
            None,
            if state.viewport_ortho {
                "Ortho"
            } else {
                "Persp"
            },
        )
        .clicked()
        {
            state.viewport_ortho = !state.viewport_ortho;
        }

        egui::ComboBox::from_id_salt("vp_cam_mode")
            .width(84.0)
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
            .width(92.0)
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

        if icon_button(
            ui,
            &pal,
            Icon::Grid,
            state.viewport_show_grid,
            "Toggle Grid",
        )
        .clicked()
        {
            state.viewport_show_grid = !state.viewport_show_grid;
        }
        if icon_button(
            ui,
            &pal,
            Icon::Maximize,
            state.viewport_maximized,
            "Maximize Viewport",
        )
        .clicked()
        {
            state.viewport_maximized = !state.viewport_maximized;
        }
    });
}

fn icon_for_bottom_tab(tab: BottomTabKind) -> Icon {
    match tab {
        BottomTabKind::AssetBrowser => Icon::Package,
        BottomTabKind::Console => Icon::Terminal,
        BottomTabKind::OutputLog => Icon::Info,
        BottomTabKind::Problems => Icon::AlertTriangle,
        BottomTabKind::Terminal => Icon::Terminal,
        BottomTabKind::BuildOutput => Icon::Hammer,
        BottomTabKind::AiActivity => Icon::Sparkles,
        BottomTabKind::Profiler => Icon::Cpu,
        BottomTabKind::Timeline => Icon::Film,
        BottomTabKind::Debugger => Icon::Bug,
    }
}

/// Dockable Bottom Panel (Assets, Console, Terminal, Problems, Output, AI Activity, Profiler, Timeline, Debugger).
pub fn render_bottom_deck(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    let mut strip_grad = None;
    let tab_strip = Frame::new()
        .fill(pal.surface_elevated)
        .corner_radius(radius::SM)
        .stroke(Stroke::new(1.0, pal.border))
        .shadow(egui::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 68),
        })
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            strip_grad = Some(ui.painter().add(egui::Shape::Noop));
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for tab in BottomTabKind::all() {
                    let lbl = match tab {
                        BottomTabKind::AssetBrowser => "Content Drawer",
                        BottomTabKind::OutputLog => "Output",
                        BottomTabKind::BuildOutput => "Build",
                        BottomTabKind::AiActivity => "AI",
                        BottomTabKind::Debugger => "Debug",
                        other => other.label(),
                    };
                    if tab_button(
                        ui,
                        &pal,
                        Some(icon_for_bottom_tab(*tab)),
                        lbl,
                        state.active_bottom_tab == *tab,
                    )
                    .clicked()
                    {
                        state.active_bottom_tab = *tab;
                        state.bottom_panel_collapsed = false;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        &pal,
                        if state.bottom_panel_collapsed {
                            Icon::Maximize
                        } else {
                            Icon::Minimize
                        },
                        false,
                        if state.bottom_panel_collapsed {
                            "Expand Bottom Panel"
                        } else {
                            "Minimize Bottom Panel"
                        },
                    )
                    .clicked()
                    {
                        state.bottom_panel_collapsed = !state.bottom_panel_collapsed;
                    }
                });
            });
        });
    if let Some(slot) = strip_grad {
        paint_frame_gradient(
            ui.painter(),
            slot,
            tab_strip.response.rect.shrink(1.0),
            3.0,
            lerp_color(pal.surface_elevated, Color32::WHITE, 0.05),
            lerp_color(pal.sidebar, Color32::BLACK, 0.12),
        );
    }
    paint_top_bevel(ui.painter(), tab_strip.response.rect, 4.0, 24);

    if state.bottom_panel_collapsed {
        return;
    }

    ui.add_space(6.0);

    match state.active_bottom_tab {
        BottomTabKind::AssetBrowser => {
            crate::asset_browser::render_asset_browser(ui, session, state, true);
        }
        BottomTabKind::Console | BottomTabKind::OutputLog => {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.console_input)
                        .hint_text("Execute Dorex command ID (e.g. engine.status)...")
                        .desired_width(340.0),
                );
                if primary_button(ui, &pal, Some(Icon::Play), "Run").clicked()
                    && !state.console_input.trim().is_empty()
                {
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
            ui.add_space(4.0);
            ScrollArea::vertical().show(ui, |ui| {
                for line in state.console_logs.iter().rev().take(40) {
                    ui.label(
                        RichText::new(line)
                            .font(type_scale::mono_body())
                            .color(pal.text_secondary),
                    );
                }
            });
        }
        BottomTabKind::Problems => {
            if state.script_editor.diagnostics.is_empty() {
                semantic_badge(ui, &pal, "0 Problems Detected", SemanticTone::Success);
            } else {
                ScrollArea::vertical().show(ui, |ui| {
                    for d in &state.script_editor.diagnostics {
                        ui.label(
                            RichText::new(format!(
                                "{:?} [{}:{}:{}] {}",
                                d.severity, d.file, d.line, d.column, d.message
                            ))
                            .font(type_scale::mono_body())
                            .color(pal.warning),
                        );
                    }
                });
            }
        }
        BottomTabKind::Terminal => {
            ui.label(
                RichText::new(
                    "Integrated Dorex shell bridge ready. Run commands via Console or `dorex` CLI.",
                )
                .font(type_scale::mono_body())
                .color(pal.text_secondary),
            );
        }
        BottomTabKind::BuildOutput => {
            if state.build_output_logs.is_empty() {
                ui.label(
                    RichText::new("No build output yet.")
                        .font(type_scale::secondary())
                        .color(pal.text_muted),
                );
            } else {
                ScrollArea::vertical().show(ui, |ui| {
                    for line in &state.build_output_logs {
                        ui.label(RichText::new(line).font(type_scale::mono_body()));
                    }
                });
            }
        }
        BottomTabKind::AiActivity => {
            let entries = &session.context.audit_log.entries;
            if entries.is_empty() {
                ui.label(
                    RichText::new("No MCP or agent command calls recorded in this session.")
                        .font(type_scale::secondary())
                        .color(pal.text_muted),
                );
            } else {
                ScrollArea::vertical().show(ui, |ui| {
                    for e in entries.iter().rev().take(25) {
                        ui.label(
                            RichText::new(format!(
                                "[{}] {} (agent={:?}) ok={}",
                                e.timestamp_unix_secs, e.command_id, e.agent_id, e.ok
                            ))
                            .font(type_scale::mono_body())
                            .color(pal.text_secondary),
                        );
                    }
                });
            }
        }
        BottomTabKind::Profiler => {
            let s = session.context.profiler.summarize();
            ui.label(
                RichText::new(format!(
                    "Samples: {}   Avg: {:.2} ms ({:.1} FPS)   P95: {:.2} ms",
                    s.sample_count, s.frame_ms_avg, s.fps_avg, s.frame_ms_p95
                ))
                .font(type_scale::mono_body())
                .color(pal.text_secondary),
            );
        }
        BottomTabKind::Timeline => {
            ui.horizontal(|ui| {
                let clock = &session.simulation.living_world.clock;
                ui.label(
                    RichText::new(format!(
                        "Tick {}   Day {}  {:02.1}h   Sim {:.1}s   Speed {:.1}x",
                        clock.tick,
                        clock.day_index(),
                        clock.hour_of_day(),
                        clock.elapsed_sim_seconds,
                        state.observer.sim_speed
                    ))
                    .font(type_scale::mono_body())
                    .color(pal.text_secondary),
                );
            });
        }
        BottomTabKind::Debugger => {
            ui.label(
                RichText::new(format!(
                    "Blueprint Trace: {} steps   Paused Node: {:?}   Entities: {}   NPCs: {}",
                    session.simulation.blueprint_vm.debugger.trace.len(),
                    session.simulation.blueprint_vm.debugger.paused_at_node,
                    session.context.ecs_world.entity_count(),
                    session.simulation.living_world.npcs.len()
                ))
                .font(type_scale::mono_body())
                .color(pal.text_secondary),
            );
        }
    }
}

/// Global Command Palette (`Ctrl+P`) with fuzzy filtering across workspaces & engine commands.
pub fn render_command_palette(
    ctx: &egui::Context,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    if !state.command_palette_open {
        return;
    }
    let pal = state.palette();
    egui::Window::new("Command Palette")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 72.0))
        .default_width(520.0)
        .frame(
            Frame::new()
                .fill(pal.surface_elevated)
                .corner_radius(radius::LG)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                search_field(
                    ui,
                    &pal,
                    &mut state.command_palette_query,
                    "Type a command or workspace name...",
                    ui.available_width() - 32.0,
                );
                if mini_icon_button(ui, &pal, Icon::X, false, "Close (Esc)").clicked() {
                    state.command_palette_open = false;
                }
            });
            ui.add_space(space::SM);
            let q = state.command_palette_query.trim().to_ascii_lowercase();
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                ui.label(
                    RichText::new("WORKSPACES")
                        .font(type_scale::technical())
                        .color(pal.text_muted),
                );
                for ws in WorkspaceKind::all() {
                    if !q.is_empty() && !ws.label().to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    if ui
                        .selectable_label(false, format!("Open Workspace: {}", ws.label()))
                        .clicked()
                    {
                        state.active_workspace = *ws;
                        state.active_workspace_category = ws.category();
                        state.command_palette_open = false;
                    }
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new("ENGINE COMMANDS")
                        .font(type_scale::technical())
                        .color(pal.text_muted),
                );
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
                    if ui
                        .selectable_label(false, format!("{cid}  -  {desc}"))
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
                            .push(format!("> {cid} -> ok={}", resp.ok));
                        state.command_palette_open = false;
                    }
                }
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.command_palette_open = false;
    }
}
