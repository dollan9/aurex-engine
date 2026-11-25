#![forbid(unsafe_code)]

//! Dedicated flagship workspaces for Dorex Engine's unique Living World subsystems:
//! - NPC Engine (roster, character profile + tabbed Overview/Personality/Needs/Memories/Relationships/Equipment/Intelligence)
//! - World Observer (large clean tactical map, layer toggles, LOD rings, simulation controls, entity inspector, stats, event history)

use crate::icons::{Icon, paint_icon};
use crate::state::{EditorUiState, NpcEditorTab, WorkspaceKind};
use crate::theme::{radius, space, type_scale};
use crate::ui_kit::{
    SemanticTone, empty_state, icon_button_toned, panel_section, primary_button, progress_bar,
    property_row, search_field, secondary_button, semantic_badge, surface_panel, tab_button,
    toolbar_divider,
};
use aurex_commands::CommandRequest;
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};
use serde_json::json;

/// Flagship 2-Pane NPC Engine Workspace.
#[allow(clippy::too_many_lines)]
pub fn render_npc_engine_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();

    // Top Action Bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;
        search_field(
            ui,
            &pal,
            &mut state.npc_search,
            "Search NPCs by name or occupation...",
            250.0,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, &pal, Some(Icon::Plus), "Create NPC").clicked() {
                let idx = session.simulation.living_world.npcs.len() + 1;
                let resp = session.execute(CommandRequest {
                    command_id: "npc.create".into(),
                    params: json!({
                        "name": format!("Survivor_{idx}"),
                        "randomize": true
                    }),
                    dry_run: false,
                    agent_id: None,
                    transaction_id: None,
                });
                if resp.ok {
                    state.status_banner = format!("Created Survivor_{idx}");
                }
            }
            if secondary_button(ui, &pal, Some(Icon::Brain), "Open Brain Editor").clicked() {
                state.active_workspace = WorkspaceKind::BrainEditor;
                state.active_workspace_category = WorkspaceKind::BrainEditor.category();
            }
        });
    });

    ui.add_space(space::SM);

    let npc_ids: Vec<_> = session
        .simulation
        .living_world
        .npcs
        .values()
        .filter(|n| {
            let q = state.npc_search.trim().to_ascii_lowercase();
            q.is_empty()
                || n.name.to_ascii_lowercase().contains(&q)
                || n.occupation.to_ascii_lowercase().contains(&q)
        })
        .map(|n| {
            (
                n.id,
                n.name.clone(),
                n.occupation.clone(),
                n.current_activity.clone(),
            )
        })
        .collect();

    if state.selected_npc_inspect.is_none()
        && let Some((first_id, _, _, _)) = npc_ids.first()
    {
        state.selected_npc_inspect = Some(*first_id);
    }

    let total_w = ui.available_width().max(560.0);
    let roster_w = 216.0;
    let main_w = (total_w - roster_w - space::MD).max(320.0);
    let pane_h = ui.available_height().clamp(340.0, 520.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::MD;

        // Left: NPC Roster
        Frame::new()
            .fill(pal.sidebar)
            .corner_radius(radius::MD)
            .stroke(Stroke::new(1.0, pal.border))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(roster_w - 18.0);
                ui.set_min_height(pane_h - 18.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("NPC ROSTER")
                                .font(type_scale::technical())
                                .color(pal.text_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}", npc_ids.len()))
                                    .font(type_scale::technical())
                                    .color(pal.text_muted),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ScrollArea::vertical()
                        .id_salt("npc_roster_scroll")
                        .max_height(pane_h - 52.0)
                        .show(ui, |ui| {
                            for (id, name, occupation, activity) in &npc_ids {
                                let selected = state.selected_npc_inspect == Some(*id);
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 44.0),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                let bg = if selected {
                                    pal.selected_bg
                                } else if resp.hovered() {
                                    pal.hover_bg
                                } else {
                                    Color32::TRANSPARENT
                                };
                                p.rect_filled(rect, radius::SM, bg);
                                if selected {
                                    p.rect_filled(
                                        Rect::from_min_size(
                                            Pos2::new(rect.left(), rect.top() + 5.0),
                                            Vec2::new(2.0, rect.height() - 10.0),
                                        ),
                                        egui::CornerRadius::same(1),
                                        pal.accent,
                                    );
                                }
                                paint_icon(
                                    p,
                                    Pos2::new(rect.left() + 16.0, rect.center().y),
                                    15.0,
                                    Icon::User,
                                    if selected {
                                        pal.accent
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                                p.text(
                                    Pos2::new(rect.left() + 30.0, rect.top() + 14.0),
                                    Align2::LEFT_CENTER,
                                    name,
                                    type_scale::body_medium(),
                                    pal.text_primary,
                                );
                                p.text(
                                    Pos2::new(rect.left() + 30.0, rect.top() + 31.0),
                                    Align2::LEFT_CENTER,
                                    format!("{occupation} - {activity}"),
                                    type_scale::technical(),
                                    pal.text_muted,
                                );
                                if resp.clicked() {
                                    state.selected_npc_inspect = Some(*id);
                                }
                            }
                        });
                });
            });

        // Right: Selected NPC Tabbed Inspector
        ui.vertical(|ui| {
            ui.set_width(main_w);
            let Some(sel_id) = state.selected_npc_inspect else {
                empty_state(
                    ui,
                    &pal,
                    Icon::User,
                    "No NPCs in World",
                    "Create an autonomous NPC to configure personality, needs, memories, relationships, and utility brains.",
                    None,
                );
                return;
            };

            let Some(npc) = session.simulation.living_world.npcs.get(&sel_id).cloned() else {
                state.selected_npc_inspect = None;
                return;
            };

            // Character Profile Header Card
            Frame::new()
                .fill(pal.panel)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (av_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                        ui.painter().rect_filled(av_rect, radius::MD, pal.sidebar);
                        ui.painter().rect_stroke(
                            av_rect,
                            radius::MD,
                            Stroke::new(1.0, pal.border),
                            egui::StrokeKind::Inside,
                        );
                        paint_icon(ui.painter(), av_rect.center(), 22.0, Icon::User, pal.accent);

                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&npc.name)
                                        .font(type_scale::section_title())
                                        .color(pal.text_primary),
                                );
                                semantic_badge(ui, &pal, &npc.occupation, SemanticTone::Accent);
                                semantic_badge(
                                    ui,
                                    &pal,
                                    &format!("LOD {:?}", npc.authority.lod),
                                    SemanticTone::Neutral,
                                );
                            });
                            ui.label(
                                RichText::new(format!(
                                    "ID: {}   |   Activity: {}   |   Age: {}   |   Pos: ({:.1}, {:.1}, {:.1})",
                                    &npc.id.to_string()[..13],
                                    npc.current_activity,
                                    npc.age,
                                    npc.position[0],
                                    npc.position[1],
                                    npc.position[2]
                                ))
                                .font(type_scale::technical())
                                .color(pal.text_muted),
                            );
                        });
                    });
                });

            ui.add_space(space::SM);

            // Sub-Navigation Tabs
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for tab in NpcEditorTab::all() {
                    if tab_button(ui, &pal, None, tab.label(), state.npc_tab == *tab).clicked() {
                        state.npc_tab = *tab;
                    }
                }
            });
            ui.separator();
            ui.add_space(space::SM);

            match state.npc_tab {
                NpcEditorTab::Overview => {
                    surface_panel(ui, &pal, Some("Vital Status & Current Activity"), |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        property_row(ui, &pal, "Activity", 120.0, |ui| {
                            ui.label(
                                RichText::new(&npc.current_activity)
                                    .font(type_scale::body_medium()),
                            );
                        });
                        property_row(ui, &pal, "Health", 120.0, |ui| {
                            let frac = (npc.health / npc.max_health.max(1.0)).clamp(0.0, 1.0);
                            progress_bar(ui, &pal, frac, pal.success);
                            ui.label(
                                RichText::new(format!("{:.0}/{:.0}", npc.health, npc.max_health))
                                    .font(type_scale::technical()),
                            );
                        });
                        property_row(ui, &pal, "Perception", 120.0, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Vision {:.1}m   Hearing {:.1}m",
                                    npc.perception_vision_m, npc.perception_hearing_m
                                ))
                                .font(type_scale::technical())
                                .color(pal.text_secondary),
                            );
                        });
                        property_row(ui, &pal, "Memories", 120.0, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} episodic entries   |   {} known entities",
                                    npc.memory.total_count(),
                                    npc.knowledge.known_entities.len()
                                ))
                                .font(type_scale::technical())
                                .color(pal.text_secondary),
                            );
                        });
                    });
                }
                NpcEditorTab::Personality => {
                    surface_panel(ui, &pal, Some("Personality Trait Matrix"), |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        if let Some(live_npc) =
                            session.simulation.living_world.npcs.get_mut(&sel_id)
                        {
                            property_row(ui, &pal, "Courage", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.courage,
                                    0.0..=1.0,
                                ));
                            });
                            property_row(ui, &pal, "Aggression", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.aggression,
                                    0.0..=1.0,
                                ));
                            });
                            property_row(ui, &pal, "Empathy", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.empathy,
                                    0.0..=1.0,
                                ));
                            });
                            property_row(ui, &pal, "Curiosity", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.curiosity,
                                    0.0..=1.0,
                                ));
                            });
                            property_row(ui, &pal, "Loyalty", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.loyalty,
                                    0.0..=1.0,
                                ));
                            });
                            property_row(ui, &pal, "Intelligence", 120.0, |ui| {
                                ui.add(egui::Slider::new(
                                    &mut live_npc.personality.intelligence,
                                    0.0..=1.0,
                                ));
                            });
                        }
                    });
                }
                NpcEditorTab::Needs => {
                    surface_panel(ui, &pal, Some("Biological & Survival Needs"), |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for (lbl, val, col) in [
                            ("Safety", npc.needs.safety, pal.success),
                            ("Social", npc.needs.social, pal.accent),
                            ("Hunger", npc.needs.hunger, pal.warning),
                            ("Thirst", npc.needs.thirst, pal.warning),
                            ("Fatigue", npc.needs.fatigue, pal.text_secondary),
                        ] {
                            property_row(ui, &pal, lbl, 110.0, |ui| {
                                progress_bar(ui, &pal, val.clamp(0.0, 1.0), col);
                                ui.label(
                                    RichText::new(format!("{:.0}%", val * 100.0))
                                        .font(type_scale::technical())
                                        .color(pal.text_secondary),
                                );
                            });
                        }
                    });
                }
                NpcEditorTab::Memories => {
                    surface_panel(ui, &pal, Some("Episodic Memory Summary"), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Total Recorded Memories: {}   |   Known Entities: {}",
                                npc.memory.total_count(),
                                npc.knowledge.known_entities.len()
                            ))
                            .font(type_scale::mono_body())
                            .color(pal.text_secondary),
                        );
                    });
                }
                NpcEditorTab::Relationships => {
                    surface_panel(ui, &pal, Some("Interpersonal Relationships"), |ui| {
                        if npc.relationships.records.is_empty() {
                            ui.label(
                                RichText::new("No relationships established yet.")
                                    .color(pal.text_muted),
                            );
                        } else {
                            for (other, rel) in &npc.relationships.records {
                                property_row(ui, &pal, &other.to_string()[..10], 110.0, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Trust {:.2}  |  Fear {:.2}  |  Respect {:.2}  |  Loyalty {:.2}",
                                            rel.trust, rel.fear, rel.respect, rel.loyalty
                                        ))
                                        .font(type_scale::technical())
                                        .color(pal.text_secondary),
                                    );
                                });
                            }
                        }
                    });
                }
                NpcEditorTab::Equipment => {
                    surface_panel(ui, &pal, Some("Equipment & Inventory"), |ui| {
                        for (slot, item) in &npc.equipment {
                            property_row(ui, &pal, slot, 120.0, |ui| {
                                ui.label(RichText::new(item).font(type_scale::body_medium()));
                            });
                        }
                        if npc.inventory.is_empty() && npc.equipment.is_empty() {
                            ui.label(
                                RichText::new("Inventory empty.").color(pal.text_muted),
                            );
                        } else {
                            for (item, qty) in &npc.inventory {
                                property_row(ui, &pal, item, 140.0, |ui| {
                                    ui.label(
                                        RichText::new(format!("x{qty}"))
                                            .font(type_scale::technical()),
                                    );
                                });
                            }
                        }
                    });
                }
                NpcEditorTab::Intelligence => {
                    surface_panel(ui, &pal, Some("Utility Brain & Perception Policy"), |ui| {
                        property_row(ui, &pal, "Perception", 130.0, |ui| {
                            semantic_badge(
                                ui,
                                &pal,
                                "Zero-Cheat Sensory Line-of-Sight",
                                SemanticTone::Success,
                            );
                        });
                        property_row(ui, &pal, "Brain Graph", 130.0, |ui| {
                            ui.label(
                                RichText::new(&npc.brain_graph_id).font(type_scale::technical()),
                            );
                        });
                        if let Some(dec) = &npc.last_decision {
                            property_row(ui, &pal, "Last Decision", 130.0, |ui| {
                                ui.label(
                                    RichText::new(format!("{dec:?}"))
                                        .font(type_scale::technical())
                                        .color(pal.text_secondary),
                                );
                            });
                        }
                    });
                }
            }
        });
    });
}

/// Flagship Tactical World Observer Workspace.
#[allow(clippy::too_many_lines)]
pub fn render_world_observer_workspace(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
) {
    let pal = state.palette();
    let paused = session.simulation.living_world.clock.paused;

    // Top Simulation Command & Layer Bar
    Frame::new()
        .fill(pal.sidebar)
        .corner_radius(radius::MD)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_button_toned(
                    ui,
                    &pal,
                    Icon::Play,
                    !paused,
                    Some(pal.success),
                    "Start Simulation",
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
                if icon_button_toned(
                    ui,
                    &pal,
                    Icon::Pause,
                    paused,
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
                if secondary_button(ui, &pal, Some(Icon::StepForward), "+1 Hour").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "simulation.advance".into(),
                        params: json!({ "seconds": 3600.0 }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }
                if secondary_button(ui, &pal, None, "+1 Day").clicked() {
                    let _ = session.execute(CommandRequest {
                        command_id: "simulation.advance".into(),
                        params: json!({ "seconds": 86400.0 }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                }

                toolbar_divider(ui, &pal);

                // Map Layer Toggles
                ui.checkbox(&mut state.observer.show_settlements, "Settlements");
                ui.checkbox(&mut state.observer.show_lod_rings, "Sim LOD");
                ui.checkbox(&mut state.observer.show_routes, "Routes");
                ui.checkbox(&mut state.observer.show_groups, "Groups");

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::Slider::new(&mut state.observer.zoom, 0.3..=3.0).show_value(false),
                    )
                    .on_hover_text("Map Zoom");
                    let clock = &session.simulation.living_world.clock;
                    ui.label(
                        RichText::new(format!(
                            "Day {}  {:02.0}:00",
                            clock.day_index(),
                            clock.hour_of_day()
                        ))
                        .font(type_scale::technical())
                        .color(pal.text_secondary),
                    );
                });
            });
        });

    ui.add_space(space::SM);

    let total_w = ui.available_width().max(560.0);
    let side_w = 248.0;
    let map_w = (total_w - side_w - space::MD).max(300.0);
    let map_h = ui.available_height().clamp(320.0, 480.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::MD;

        // Large Clean Tactical World Map
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(map_w, map_h), Sense::click_and_drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            state.observer.pan[0] += d.x;
            state.observer.pan[1] += d.y;
        }
        if resp.hovered() {
            let s = ui.ctx().input(|i| i.smooth_scroll_delta.y);
            if s.abs() > 0.5 {
                state.observer.zoom = (state.observer.zoom + s * 0.002).clamp(0.3, 3.0);
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, radius::MD, pal.bg);
        painter.rect_stroke(
            rect,
            radius::MD,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );

        let center = Pos2::new(
            rect.center().x + state.observer.pan[0],
            rect.center().y + state.observer.pan[1],
        );
        let scale = 4.0 * state.observer.zoom;

        // Crisp tactical grid
        let grid_step = (32.0 * state.observer.zoom).clamp(16.0, 64.0);
        let mut gx = rect.left() + (state.observer.pan[0].rem_euclid(grid_step));
        while gx < rect.right() {
            painter.line_segment(
                [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(160, 164, 174, 12)),
            );
            gx += grid_step;
        }
        let mut gy = rect.top() + (state.observer.pan[1].rem_euclid(grid_step));
        while gy < rect.bottom() {
            painter.line_segment(
                [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(160, 164, 174, 12)),
            );
            gy += grid_step;
        }

        // Simulation LOD Visualization Rings
        if state.observer.show_lod_rings {
            for (r_world, label) in [
                (20.0, "LOD 0 Full"),
                (45.0, "LOD 1 Tactical"),
                (75.0, "LOD 2 Abstract"),
            ] {
                let r_px = r_world * scale;
                painter.circle_stroke(
                    center,
                    r_px,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(100, 139, 244, 42)),
                );
                painter.text(
                    Pos2::new(center.x + 6.0, center.y - r_px + 10.0),
                    Align2::LEFT_CENTER,
                    label,
                    type_scale::technical(),
                    pal.text_muted,
                );
            }
        }

        // Settlements
        if state.observer.show_settlements {
            for s in session.simulation.living_world.settlements.values() {
                let pos = Pos2::new(
                    center.x + s.center[0] * scale,
                    center.y + s.center[2] * scale,
                );
                painter.circle_filled(
                    pos,
                    12.0,
                    Color32::from_rgba_unmultiplied(
                        pal.accent.r(),
                        pal.accent.g(),
                        pal.accent.b(),
                        34,
                    ),
                );
                painter.circle_stroke(pos, 12.0, Stroke::new(1.5, pal.accent));
                painter.text(
                    Pos2::new(pos.x, pos.y - 18.0),
                    Align2::CENTER_CENTER,
                    &s.name,
                    type_scale::secondary_medium(),
                    pal.text_primary,
                );
            }
        }

        // NPCs as discrete color-coded data points
        for npc in session.simulation.living_world.npcs.values() {
            let pos = Pos2::new(
                center.x + npc.position[0] * scale,
                center.y + npc.position[2] * scale,
            );
            let sel = state.observer.selected_npc == Some(npc.id);
            painter.circle_filled(pos, if sel { 5.5 } else { 3.8 }, pal.success);
            if sel {
                painter.circle_stroke(pos, 9.0, Stroke::new(1.4, pal.accent));
            }
            if resp.clicked()
                && let Some(ptr) = resp.interact_pointer_pos()
                && ptr.distance(pos) < 12.0
            {
                state.observer.selected_npc = Some(npc.id);
            }
        }

        // Discreet bottom-left legend bar (auto-sized so text never clips)
        let leg_txt = "Blue: Settlement  |  Green: NPC  |  Rings: Sim LOD";
        let leg_galley = painter.layout_no_wrap(
            leg_txt.to_owned(),
            type_scale::technical(),
            pal.text_secondary,
        );
        let leg_w = leg_galley.size().x + 18.0;
        let leg = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 30.0),
            Vec2::new(leg_w, 22.0),
        );
        painter.rect_filled(leg, radius::SM, pal.sidebar);
        painter.rect_stroke(
            leg,
            radius::SM,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            leg.center(),
            Align2::CENTER_CENTER,
            leg_txt,
            type_scale::technical(),
            pal.text_secondary,
        );

        // Right Telemetry Column: Population Stats, Selected Entity, Event Feed
        ui.vertical(|ui| {
            ui.set_width(side_w);
            ui.spacing_mut().item_spacing.y = space::SM;

            panel_section(
                ui,
                &pal,
                "obs_pop",
                Icon::Users,
                "World Statistics",
                true,
                None,
                |ui| {
                    property_row(ui, &pal, "NPC Population", 110.0, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}",
                                session.simulation.living_world.npcs.len()
                            ))
                            .font(type_scale::technical()),
                        );
                    });
                    property_row(ui, &pal, "Settlements", 110.0, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}",
                                session.simulation.living_world.settlements.len()
                            ))
                            .font(type_scale::technical()),
                        );
                    });
                    property_row(ui, &pal, "Factions", 110.0, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}",
                                session.simulation.living_world.factions.len()
                            ))
                            .font(type_scale::technical()),
                        );
                    });
                },
            );

            panel_section(
                ui,
                &pal,
                "obs_sel",
                Icon::User,
                "Entity Inspector",
                true,
                None,
                |ui| {
                    if let Some(id) = state.observer.selected_npc
                        && let Some(npc) = session.simulation.living_world.npcs.get(&id)
                    {
                        ui.label(RichText::new(&npc.name).font(type_scale::body_medium()));
                        ui.label(
                            RichText::new(format!(
                                "{}  |  {}",
                                npc.occupation, npc.current_activity
                            ))
                            .font(type_scale::secondary())
                            .color(pal.text_secondary),
                        );
                        ui.label(
                            RichText::new(format!(
                                "HP {:.0}/{:.0}  |  LOD {:?}",
                                npc.health, npc.max_health, npc.authority.lod
                            ))
                            .font(type_scale::technical())
                            .color(pal.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new("Click any NPC dot on the map to inspect live state.")
                                .font(type_scale::secondary())
                                .color(pal.text_muted),
                        );
                    }
                },
            );

            panel_section(
                ui,
                &pal,
                "obs_events",
                Icon::Clock,
                "Event History",
                true,
                None,
                |ui| {
                    let events = &session.simulation.living_world.event_history;
                    if events.is_empty() {
                        ui.label(
                            RichText::new("Advance clock to observe emergent world events.")
                                .font(type_scale::secondary())
                                .color(pal.text_muted),
                        );
                    } else {
                        ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for ev in events.iter().rev().take(12) {
                                ui.label(
                                    RichText::new(format!("{ev:?}"))
                                        .font(type_scale::technical())
                                        .color(pal.text_secondary),
                                );
                            }
                        });
                    }
                },
            );
        });
    });
}
