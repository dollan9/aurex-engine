#![forbid(unsafe_code)]

//! Native Dorex Engine Editor UI built on `egui` + `egui_dock` + real `wgpu` 3D viewport rendering.

pub mod asset_browser;
pub mod icons;
pub mod node_editor;
pub mod panels;
pub mod project_manager;
pub mod state;
pub mod theme;
pub mod ui_kit;
pub mod workspaces;
pub mod workspaces_living;
pub mod workspaces_media;

pub use panels::{format_fps_readout, mcp_status_display};
pub use state::{
    BottomTabKind, DockTab, EditorUiState, NewGameStep, ProjectManagerSection,
    SpecializedEditorKind, WorkspaceKind, default_dock_state,
};
pub use theme::{
    AurexPalette, EditorThemeMode, alpha_over, wcag_contrast_ratio, wcag_relative_luminance,
};

use aurex_commands::IpcServer;
use aurex_core::{EntityUuid, FactionId, SpeciesId};
use aurex_ecs::{PropertyValue, Transform3D};
use aurex_living_world::{FactionRecord, NpcTemplate, SettlementRecord, make_npc_from_entity};
use aurex_project::ProjectManager;
use aurex_scripting::{
    BlueprintGraph, BlueprintNode, BlueprintNodeKind, BlueprintPin, PinDirection, PinType,
};
use aurex_session::EngineSession;
use egui::{Align2, Color32, Frame, Margin, Pos2, Rect, Sense, Stroke, TextureId, Ui, Vec2};
use egui_dock::{DockArea, DockState, TabViewer};
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

use crate::theme::{radius, type_scale};
use crate::ui_kit::paint_orientation_gizmo;

/// Top-level native Editor Application state binding EngineSession, docking layout,
/// IPC server (for live AI/MCP control), syntax highlighting, and the 3D viewport texture.
pub struct AurexEditorApp {
    pub session: EngineSession,
    pub state: EditorUiState,
    pub dock_state: DockState<DockTab>,
    pub exit_requested: bool,
    pub viewport_size_px: [u32; 2],
    pub viewport_texture: Option<TextureId>,
    pub ipc_server: Option<IpcServer>,
    last_workspace: WorkspaceKind,
    last_synced_selection: Vec<EntityUuid>,
    cached_dock_style: Option<(EditorThemeMode, u32, egui_dock::Style)>,
    syntax_set: SyntaxSet,
    theme_set: ThemeSet,
}

/// Mirrors UI Outliner/Viewport selection into `session.context.selected_entities`
/// so the 3D renderer selection highlight and gizmo follow user selection.
pub fn sync_selection_to_session(state: &EditorUiState, session: &mut EngineSession) {
    let desired = state.selected_entity_list();
    if session.context.selected_entities != desired {
        session.context.selected_entities = desired;
    }
}

/// Pulls external changes to `session.context.selected_entities` (such as IPC commands)
/// into the Outliner selection state.
pub fn sync_selection_from_session(session: &EngineSession, state: &mut EditorUiState) {
    state.outliner_selected = session.context.selected_entities.first().copied();
    state.outliner_multi_selected = session.context.selected_entities.iter().copied().collect();
}

impl AurexEditorApp {
    #[must_use]
    pub fn new(project_manager: ProjectManager, bind_ipc: bool) -> Self {
        let ipc_server = if bind_ipc {
            IpcServer::bind_loopback(IpcServer::default_endpoint_path()).ok()
        } else {
            None
        };
        let state = EditorUiState {
            mcp_ipc_active: ipc_server.is_some(),
            ..EditorUiState::default()
        };
        let mut session = EngineSession::new(project_manager);
        // Boot idle/paused so startup, Project Manager, and idle Edit mode do not spin at 60 FPS.
        session.simulation.living_world.clock.paused = true;
        Self {
            session,
            state,
            dock_state: default_dock_state(),
            exit_requested: false,
            viewport_size_px: [960, 540],
            viewport_texture: None,
            ipc_server,
            last_workspace: WorkspaceKind::World,
            last_synced_selection: Vec::new(),
            cached_dock_style: None,
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme_set: ThemeSet::load_defaults(),
        }
    }

    pub fn focus_workspace(&mut self, ws: WorkspaceKind) {
        self.state.show_project_manager = false;
        self.state.active_workspace = ws;
        self.state.active_workspace_category = ws.category();
        self.last_workspace = ws;
        let target = if ws == WorkspaceKind::World {
            DockTab::Viewport3D
        } else {
            DockTab::WorkspaceCanvas
        };
        if let Some(tab_path) = self.dock_state.find_tab(&target) {
            let _ = self.dock_state.set_active_tab(tab_path);
        }
    }

    pub fn load_demo_showcase(&mut self) {
        self.state.show_project_manager = false;
        let prim_variants = vec![
            "none".into(),
            "cube".into(),
            "sphere".into(),
            "capsule".into(),
            "cylinder".into(),
            "plane".into(),
            "cone".into(),
        ];

        let ground_id = self
            .session
            .context
            .ecs_world
            .spawn_named("GroundPlane", Transform3D::from_translation(0.0, 0.0, 0.0));
        if let Some(ent) = self
            .session
            .context
            .ecs_world
            .identities
            .get_entity(ground_id)
            && let Some(mut tr) = self
                .session
                .context
                .ecs_world
                .world
                .get_mut::<Transform3D>(ent)
        {
            tr.scale = [24.0, 1.0, 24.0];
        }
        let _ = self
            .session
            .context
            .ecs_world
            .add_component(ground_id, "aurex.mesh_renderer");
        let _ = self.session.context.ecs_world.set_property(
            ground_id,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "plane".into(),
                variants: prim_variants.clone(),
            },
        );
        let _ = self.session.context.ecs_world.set_property(
            ground_id,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.024, 0.028, 0.038, 1.0]),
        );
        let _ = self.session.context.ecs_world.set_property(
            ground_id,
            "aurex.mesh_renderer",
            "roughness",
            PropertyValue::Float(0.52),
        );
        let _ = self.session.context.ecs_world.set_property(
            ground_id,
            "aurex.mesh_renderer",
            "metallic",
            PropertyValue::Float(0.16),
        );

        // Studio showcase plinth for grounded 3D contact depth
        let plinth_id = self.session.context.ecs_world.spawn_named(
            "StudioPlinth",
            Transform3D::from_translation(0.55, 0.07, -0.25),
        );
        if let Some(ent) = self
            .session
            .context
            .ecs_world
            .identities
            .get_entity(plinth_id)
            && let Some(mut tr) = self
                .session
                .context
                .ecs_world
                .world
                .get_mut::<Transform3D>(ent)
        {
            tr.scale = [4.4, 0.14, 3.6];
        }
        let _ = self
            .session
            .context
            .ecs_world
            .add_component(plinth_id, "aurex.mesh_renderer");
        let _ = self.session.context.ecs_world.set_property(
            plinth_id,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "cube".into(),
                variants: prim_variants.clone(),
            },
        );
        let _ = self.session.context.ecs_world.set_property(
            plinth_id,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.055, 0.064, 0.084, 1.0]),
        );
        let _ = self.session.context.ecs_world.set_property(
            plinth_id,
            "aurex.mesh_renderer",
            "roughness",
            PropertyValue::Float(0.36),
        );
        let _ = self.session.context.ecs_world.set_property(
            plinth_id,
            "aurex.mesh_renderer",
            "metallic",
            PropertyValue::Float(0.28),
        );

        let hero_id = self
            .session
            .context
            .ecs_world
            .spawn_named("HeroCube", Transform3D::from_translation(-0.25, 0.64, 0.0));
        if let Some(ent) = self
            .session
            .context
            .ecs_world
            .identities
            .get_entity(hero_id)
            && let Some(mut tr) = self
                .session
                .context
                .ecs_world
                .world
                .get_mut::<Transform3D>(ent)
        {
            tr.rotation_deg = [0.0, 32.0, 0.0];
        }
        let _ = self
            .session
            .context
            .ecs_world
            .add_component(hero_id, "aurex.mesh_renderer");
        let _ = self.session.context.ecs_world.set_property(
            hero_id,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "cube".into(),
                variants: prim_variants.clone(),
            },
        );
        let _ = self.session.context.ecs_world.set_property(
            hero_id,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.44, 0.50, 0.62, 1.0]),
        );
        let _ = self.session.context.ecs_world.set_property(
            hero_id,
            "aurex.mesh_renderer",
            "roughness",
            PropertyValue::Float(0.28),
        );
        let _ = self.session.context.ecs_world.set_property(
            hero_id,
            "aurex.mesh_renderer",
            "metallic",
            PropertyValue::Float(0.38),
        );

        let orb_id = self.session.context.ecs_world.spawn_named(
            "OrbSphere",
            Transform3D::from_translation(1.55, 0.64, -0.45),
        );
        let _ = self
            .session
            .context
            .ecs_world
            .add_component(orb_id, "aurex.mesh_renderer");
        let _ = self.session.context.ecs_world.set_property(
            orb_id,
            "aurex.mesh_renderer",
            "primitive",
            PropertyValue::Enum {
                selected: "sphere".into(),
                variants: prim_variants,
            },
        );
        let _ = self.session.context.ecs_world.set_property(
            orb_id,
            "aurex.mesh_renderer",
            "albedo",
            PropertyValue::ColorRgba([0.28, 0.48, 0.94, 1.0]),
        );
        let _ = self.session.context.ecs_world.set_property(
            orb_id,
            "aurex.mesh_renderer",
            "roughness",
            PropertyValue::Float(0.16),
        );
        let _ = self.session.context.ecs_world.set_property(
            orb_id,
            "aurex.mesh_renderer",
            "metallic",
            PropertyValue::Float(0.72),
        );

        self.state.viewport_camera.position = [2.6, 2.55, 6.4];
        self.state.viewport_camera.look_at([0.45, 0.55, -0.20]);
        self.state.set_single_selection(Some(hero_id));
        sync_selection_to_session(&self.state, &mut self.session);
        self.last_synced_selection = self.session.context.selected_entities.clone();
        self.session.context.sync_world_doc_from_ecs();

        // Seed showcase Blueprint 2.0 graph
        let mut bp = BlueprintGraph::new("DemoFlow");
        bp.add_node(BlueprintNode {
            id: "begin_play".into(),
            title: "Event BeginPlay".into(),
            kind: BlueprintNodeKind::EventBeginPlay,
            position: [12.0, 78.0],
            pins: vec![BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            }],
            config: std::collections::BTreeMap::new(),
        });
        bp.add_node(BlueprintNode {
            id: "branch_check".into(),
            title: "Branch (Is Active)".into(),
            kind: BlueprintNodeKind::Branch,
            position: [162.0, 78.0],
            pins: vec![
                BlueprintPin {
                    name: "exec_in".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
                BlueprintPin {
                    name: "exec_out".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
            ],
            config: std::collections::BTreeMap::new(),
        });
        bp.add_node(BlueprintNode {
            id: "set_tf".into(),
            title: "Set Transform".into(),
            kind: BlueprintNodeKind::SetTransform,
            position: [312.0, 78.0],
            pins: vec![
                BlueprintPin {
                    name: "exec_in".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
                BlueprintPin {
                    name: "exec_out".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
            ],
            config: std::collections::BTreeMap::new(),
        });
        let _ = bp.connect("begin_play", "exec_out", "branch_check", "exec_in");
        let _ = bp.connect("branch_check", "exec_out", "set_tf", "exec_in");
        let bp_key = "blueprints/demo_flow.aurex_bp.json".to_string();
        self.session
            .simulation
            .blueprints
            .insert(bp_key.clone(), bp);
        self.state.node_canvas.active_blueprint = bp_key;
        self.state.node_canvas.selected_node_id = Some("branch_check".into());

        // Seed showcase Living World Factions, Settlements & Autonomous NPCs
        let f1 = FactionId(EntityUuid::from_seed_and_index(42, 1).0);
        let mut faction = FactionRecord::new(f1, "Survey Guild", "Pragmatic");
        faction.territories.push(aurex_core::ChunkCoord::new(0, 0));
        self.session.simulation.living_world.add_faction(faction);
        self.session
            .simulation
            .living_world
            .add_settlement(SettlementRecord::new(
                EntityUuid::from_seed_and_index(42, 2),
                "Outpost Alpha",
                Some(f1),
                [18.0, 0.0, -14.0],
            ));
        self.session
            .simulation
            .living_world
            .add_settlement(SettlementRecord::new(
                EntityUuid::from_seed_and_index(42, 3),
                "Harbor Watch",
                Some(f1),
                [-26.0, 0.0, 16.0],
            ));
        for (i, (name, occ, pos)) in [
            ("Elena Vance", "Scout", [14.0, 0.0, -10.0]),
            ("Marcus Cole", "Guard", [22.0, 0.0, -18.0]),
            ("Soren Lind", "Trader", [-20.0, 0.0, 12.0]),
            ("Kira Novak", "Engineer", [-4.0, 0.0, 4.0]),
        ]
        .into_iter()
        .enumerate()
        {
            let id = EntityUuid::from_seed_and_index(42, 10 + i as u64);
            let mut npc = make_npc_from_entity(
                id,
                name,
                SpeciesId::new("human"),
                pos,
                &NpcTemplate::default(),
            );
            npc.occupation = occ.to_string();
            npc.faction = Some(f1);
            self.session.simulation.living_world.add_npc(npc);
            if i == 0 {
                self.state.selected_npc_inspect = Some(id);
                self.state.observer.selected_npc = Some(id);
            }
        }
        self.session.simulation.living_world.step(0.1);
    }

    pub fn poll_ipc(&mut self) {
        let _ = self.poll_ipc_counted();
    }

    /// Drains all pending IPC commands non-blockingly and returns the number executed.
    pub fn poll_ipc_counted(&mut self) -> usize {
        let mut handled = 0usize;
        if let Some(server) = &self.ipc_server {
            while let Some(call) = server.try_recv() {
                let is_project_cmd = call.request.command_id.starts_with("project.");
                let resp = self.session.execute(call.request);
                let _ = call.reply_tx.send(resp);
                if is_project_cmd {
                    self.state.invalidate_project_registry_cache();
                }
                handled = handled.saturating_add(1);
            }
        }
        handled
    }

    /// Returns `true` when outside the Project Manager and either Play-In-Editor or an
    /// unpaused Living World simulation requires continuous frame scheduling.
    #[must_use]
    pub fn needs_continuous_redraw(&self) -> bool {
        !self.state.show_project_manager
            && (self.session.context.pie_session.is_some()
                || !self.session.simulation.living_world.clock.paused)
    }

    /// Records real measured frame timing and 3D `RenderStats` into the session profiler.
    pub fn record_frame_timing(
        &mut self,
        frame_ms: f32,
        render_ms: f32,
        render_stats: Option<&aurex_rendering::RenderStats>,
    ) {
        let sample = aurex_profiler::FrameSample {
            frame_ms: if frame_ms.is_finite() && frame_ms >= 0.0 {
                frame_ms
            } else {
                0.0
            },
            render_ms: if render_ms.is_finite() && render_ms >= 0.0 {
                render_ms
            } else {
                0.0
            },
            draw_calls: render_stats.map_or(0, |s| s.draw_calls),
            triangles: render_stats.map_or(0, |s| u64::from(s.triangles)),
            active_entities: self.session.context.ecs_world.entity_count(),
            background_entities: self.session.simulation.living_world.npcs.len(),
            loaded_chunks: self.session.simulation.terrain.chunks.len(),
            event_queue_len: self.session.context.ecs_world.events.pending_count(),
            ..Default::default()
        };
        self.session.context.profiler.record_frame(sample);
    }

    #[must_use]
    pub fn syntax_highlighter_ready(&self) -> bool {
        self.syntax_set.find_syntax_by_extension("rs").is_some()
            && self.theme_set.themes.contains_key("base16-ocean.dark")
    }

    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        self.poll_ipc();
        self.state.mcp_ipc_active = self.ipc_server.is_some();
        if self.session.context.selected_entities != self.last_synced_selection {
            sync_selection_from_session(&self.session, &mut self.state);
        }

        let pal = self.state.palette();
        pal.apply_to_ctx(ui.ctx(), self.state.theme_mode, self.state.ui_scale);

        if ui
            .ctx()
            .input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::P))
        {
            self.state.command_palette_open = !self.state.command_palette_open;
        }

        if self.state.show_project_manager {
            project_manager::render_project_manager(
                ui,
                &mut self.session,
                &mut self.state,
                &mut self.exit_requested,
            );
            sync_selection_to_session(&self.state, &mut self.session);
            self.last_synced_selection = self.session.context.selected_entities.clone();
            return;
        }

        if self.state.active_workspace != self.last_workspace {
            self.focus_workspace(self.state.active_workspace);
        }

        panels::render_menu_bar(
            ui,
            &mut self.session,
            &mut self.state,
            &mut self.exit_requested,
        );
        panels::render_toolbar(ui, &mut self.session, &mut self.state);
        panels::render_status_bar(ui, &mut self.session, &mut self.state);
        panels::render_command_palette(ui.ctx(), &mut self.session, &mut self.state);

        let scale_key = (self.state.ui_scale.clamp(0.85, 1.50) * 100.0).round() as u32;
        let dock_key = (self.state.theme_mode, scale_key);
        let dock_style = match &self.cached_dock_style {
            Some((mode, sk, style)) if (*mode, *sk) == dock_key => style.clone(),
            _ => {
                let egui_theme = match self.state.theme_mode {
                    EditorThemeMode::IndustrialDark => egui::Theme::Dark,
                    EditorThemeMode::StudioLight => egui::Theme::Light,
                };
                let style_arc = ui.ctx().style_of(egui_theme);
                let built = pal.dock_style(style_arc.as_ref());
                self.cached_dock_style = Some((self.state.theme_mode, scale_key, built.clone()));
                built
            }
        };

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin::same(2)))
            .show(ui, |ui| {
                if self.state.viewport_maximized {
                    render_viewport_panel(
                        ui,
                        &mut self.session,
                        &mut self.state,
                        self.viewport_texture,
                        &mut self.viewport_size_px,
                    );
                } else {
                    let mut viewer = AurexDockViewer {
                        session: &mut self.session,
                        state: &mut self.state,
                        viewport_texture: self.viewport_texture,
                        viewport_size_px: &mut self.viewport_size_px,
                    };
                    DockArea::new(&mut self.dock_state)
                        .style(dock_style)
                        .show_leaf_collapse_buttons(false)
                        .show_leaf_close_all_buttons(false)
                        .show_close_buttons(false)
                        .show_inside(ui, &mut viewer);
                }
            });

        sync_selection_to_session(&self.state, &mut self.session);
        self.last_synced_selection = self.session.context.selected_entities.clone();
    }
}

struct AurexDockViewer<'a> {
    session: &'a mut EngineSession,
    state: &'a mut EditorUiState,
    viewport_texture: Option<TextureId>,
    viewport_size_px: &'a mut [u32; 2],
}

impl TabViewer for AurexDockViewer<'_> {
    type Tab = DockTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            DockTab::WorkspaceCanvas => self.state.active_workspace.label().into(),
            other => other.title().into(),
        }
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            DockTab::WorldOutliner => panels::render_world_outliner(ui, self.session, self.state),
            DockTab::Viewport3D => render_viewport_panel(
                ui,
                self.session,
                self.state,
                self.viewport_texture,
                self.viewport_size_px,
            ),
            DockTab::WorkspaceCanvas => {
                workspaces::render_active_workspace(ui, self.session, self.state)
            }
            DockTab::Inspector => panels::render_inspector(ui, self.session, self.state),
            DockTab::BottomDeck => panels::render_bottom_deck(ui, self.session, self.state),
        }
    }
}

fn render_viewport_panel(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    viewport_texture: Option<TextureId>,
    viewport_size_px: &mut [u32; 2],
) {
    let pal = state.palette();
    let avail = ui.available_size();
    let w = avail.x.max(200.0);
    let h = avail.y.max(160.0);
    *viewport_size_px = [w as u32, h as u32];

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());

    // Draw GPU-rendered 3D scene edge-to-edge
    if let Some(tex_id) = viewport_texture {
        ui.painter().image(
            tex_id,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().rect_filled(rect, radius::SM, pal.bg);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "3D Viewport Ready",
            type_scale::panel_title(),
            pal.text_muted,
        );
    }

    // Subtle cinema monitor inner frame & top shadow bezel around 3D Viewport
    ui.painter().rect_stroke(
        rect,
        radius::SM,
        Stroke::new(
            1.0,
            if pal.is_light() {
                pal.border
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 140)
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Sleek UE5 Viewport Toolbar + Camera Telemetry + Orientation Gizmo
    if state.viewport_show_hud && rect.width() > 240.0 && rect.height() > 140.0 {
        let hud_bg = pal.overlay_fill(236);
        let hud_stroke = Stroke::new(1.0, pal.border);
        let top_left = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
            Vec2::new((rect.width() - 180.0).max(200.0), 34.0),
        );
        let mut child_tl = ui.new_child(egui::UiBuilder::new().max_rect(top_left));
        let hud_resp = Frame::new()
            .fill(hud_bg)
            .corner_radius(radius::MD)
            .stroke(hud_stroke)
            .shadow(egui::Shadow {
                offset: [0, 4],
                blur: 12,
                spread: 0,
                color: pal.shadow_color(115),
            })
            .inner_margin(Margin::symmetric(6, 3))
            .show(&mut child_tl, |ui| {
                panels::render_viewport_header(ui, state);
            });
        crate::ui_kit::paint_top_bevel(ui.painter(), hud_resp.response.rect, 4.0, 28);

        let cam = state.viewport_camera.position;
        let cam_txt = format!("XYZ  {:.1}, {:.1}, {:.1}", cam[0], cam[1], cam[2]);
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 156.0, rect.top() + 12.0),
            Vec2::new(146.0, 26.0),
        );
        crate::ui_kit::paint_drop_shadow(ui.painter(), badge_rect, radius::MD, 2.0);
        ui.painter().rect_filled(badge_rect, radius::MD, hud_bg);
        crate::ui_kit::paint_top_bevel(ui.painter(), badge_rect, 4.0, 28);
        ui.painter()
            .rect_stroke(badge_rect, radius::MD, hud_stroke, egui::StrokeKind::Inside);
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            cam_txt,
            type_scale::technical(),
            pal.text_secondary,
        );

        let compass_center = Pos2::new(rect.right() - 36.0, rect.bottom() - 36.0);
        paint_orientation_gizmo(
            ui.painter(),
            compass_center,
            23.0,
            state.viewport_camera.yaw_deg.to_radians(),
            state.viewport_camera.pitch_deg.to_radians(),
            &pal,
        );
    }

    // Real 3D camera navigation (scroll zoom, RMB look + WASD fly, MMB pan)
    if resp.hovered() {
        let scroll_y = ui.ctx().input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.01 {
            let fwd = state.viewport_camera.forward();
            let step = scroll_y * 0.05;
            state.viewport_camera.position[0] += fwd.x * step;
            state.viewport_camera.position[1] += fwd.y * step;
            state.viewport_camera.position[2] += fwd.z * step;
            state.viewport_camera.orbit_distance =
                (state.viewport_camera.orbit_distance - step).clamp(1.0, 400.0);
        }
    }

    if resp.dragged_by(egui::PointerButton::Secondary) {
        let delta = resp.drag_delta();
        state.viewport_camera.yaw_deg += delta.x * 0.25;
        state.viewport_camera.pitch_deg =
            (state.viewport_camera.pitch_deg - delta.y * 0.25).clamp(-89.0, 89.0);
    } else if resp.dragged_by(egui::PointerButton::Middle) {
        let delta = resp.drag_delta();
        let right = state.viewport_camera.right();
        let up = state.viewport_camera.up();
        let scale = 0.02;
        state.viewport_camera.position[0] -= right.x * delta.x * scale - up.x * delta.y * scale;
        state.viewport_camera.position[1] -= right.y * delta.x * scale - up.y * delta.y * scale;
        state.viewport_camera.position[2] -= right.z * delta.x * scale - up.z * delta.y * scale;
    }

    if resp.hovered() {
        ui.ctx().input(|i| {
            let mut move_dir = glam::Vec3::ZERO;
            let fwd = state.viewport_camera.forward();
            let right = state.viewport_camera.right();
            if i.key_down(egui::Key::W) {
                move_dir += fwd;
            }
            if i.key_down(egui::Key::S) {
                move_dir -= fwd;
            }
            if i.key_down(egui::Key::D) {
                move_dir += right;
            }
            if i.key_down(egui::Key::A) {
                move_dir -= right;
            }
            if move_dir.length_squared() > 1e-5 {
                let step = move_dir.normalize() * 0.35;
                state.viewport_camera.position[0] += step.x;
                state.viewport_camera.position[1] += step.y;
                state.viewport_camera.position[2] += step.z;
            }
        });
    }

    // LMB raycast entity picking
    if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(pointer) = resp.interact_pointer_pos()
        && rect.width() > 1.0
        && rect.height() > 1.0
    {
        let nx = ((pointer.x - rect.left()) / rect.width()) * 2.0 - 1.0;
        let ny = 1.0 - ((pointer.y - rect.top()) / rect.height()) * 2.0;
        let aspect = rect.width() / rect.height();
        let (ray_o, ray_d) = state.viewport_camera.screen_ray(nx, ny, aspect);
        let entities: Vec<(EntityUuid, Transform3D)> = session
            .context
            .ecs_world
            .world
            .iter_entities()
            .filter_map(|e| {
                let meta = e.get::<aurex_ecs::EntityMeta>()?;
                let tr = e.get::<Transform3D>()?;
                Some((meta.uuid, *tr))
            })
            .collect();
        let mut best: Option<(f32, EntityUuid)> = None;
        for (uuid, tr) in entities {
            let half = [
                (tr.scale[0].abs() * 0.5).max(0.4),
                (tr.scale[1].abs() * 0.5).max(0.4),
                (tr.scale[2].abs() * 0.5).max(0.4),
            ];
            let min = [
                tr.position[0] - half[0],
                tr.position[1] - half[1],
                tr.position[2] - half[2],
            ];
            let max = [
                tr.position[0] + half[0],
                tr.position[1] + half[1],
                tr.position[2] + half[2],
            ];
            if let Some(t) = aurex_rendering::ray_aabb_intersect(ray_o, ray_d, min, max)
                && best.is_none_or(|(best_t, _)| t < best_t)
            {
                best = Some((t, uuid));
            }
        }
        if let Some((_, picked)) = best {
            state.set_single_selection(Some(picked));
            sync_selection_to_session(state, session);
            state.status_banner = format!("Selected {picked}");
        }
    }
}
