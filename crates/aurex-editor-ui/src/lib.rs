#![forbid(unsafe_code)]

//! Native Desktop UI for Aurex Engine: Project Manager, Dockable Main Editor,
//! 3D PBR Viewport host, 26 Workspaces, Node Graphs, Script Editor, and World Observer.

pub mod panels;
pub mod project_manager;
pub mod state;
pub mod theme;
pub mod ui_kit;
pub mod workspaces;
pub mod workspaces_media;

use aurex_commands::IpcServer;
use aurex_core::{EntityUuid, FactionId, SpeciesId};
use aurex_ecs::{PropertyValue, Transform3D};
use aurex_living_world::{FactionRecord, NpcTemplate, SettlementRecord, make_npc_from_entity};
use aurex_project::ProjectManager;
use aurex_scripting::{
    BlueprintGraph, BlueprintNode, BlueprintNodeKind, BlueprintPin, PinDirection, PinType,
};
use aurex_session::EngineSession;
use egui::{TextureId, Ui};
use egui_dock::{DockArea, DockState, TabViewer};
use state::{DockTab, EditorUiState, default_dock_state};
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

pub use state::{BottomTabKind, ProjectManagerSection, SpecializedEditorKind, WorkspaceKind};
pub use theme::{AurexPalette, EditorThemeMode};

/// Top-level native Editor Application state shared between live windowed execution and offscreen headless verification.
pub struct AurexEditorApp {
    pub session: EngineSession,
    pub state: EditorUiState,
    pub dock_state: DockState<DockTab>,
    pub exit_requested: bool,
    pub viewport_size_px: [u32; 2],
    pub viewport_texture: Option<TextureId>,
    pub ipc_server: Option<IpcServer>,
    last_workspace: WorkspaceKind,
    syntax_set: SyntaxSet,
    theme_set: ThemeSet,
}

impl AurexEditorApp {
    #[must_use]
    pub fn new(project_manager: ProjectManager, bind_ipc: bool) -> Self {
        let ipc_server = if bind_ipc {
            IpcServer::bind_loopback(IpcServer::default_endpoint_path()).ok()
        } else {
            None
        };
        Self {
            session: EngineSession::new(project_manager),
            state: EditorUiState::default(),
            dock_state: default_dock_state(),
            exit_requested: false,
            viewport_size_px: [960, 540],
            viewport_texture: None,
            ipc_server,
            last_workspace: WorkspaceKind::World,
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
            tr.scale = [20.0, 1.0, 20.0];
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

        let hero_id = self
            .session
            .context
            .ecs_world
            .spawn_named("HeroCube", Transform3D::from_translation(0.0, 1.0, 0.0));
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

        let orb_id = self
            .session
            .context
            .ecs_world
            .spawn_named("OrbSphere", Transform3D::from_translation(2.2, 1.2, -1.0));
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

        self.state.outliner_selected = Some(hero_id);
        self.session.context.selected_entities = vec![hero_id];
        self.session.context.sync_world_doc_from_ecs();

        let mut bp = BlueprintGraph::new("DemoFlow");
        bp.add_node(BlueprintNode {
            id: "begin_play".into(),
            title: "Event BeginPlay".into(),
            kind: BlueprintNodeKind::EventBeginPlay,
            position: [80.0, 120.0],
            pins: vec![BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            }],
            config: std::collections::BTreeMap::new(),
        });
        bp.add_node(BlueprintNode {
            id: "set_tf".into(),
            title: "Set Transform".into(),
            kind: BlueprintNodeKind::SetTransform,
            position: [340.0, 120.0],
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
        let _ = bp.connect("begin_play", "exec_out", "set_tf", "exec_in");
        let bp_key = "blueprints/demo_flow.aurex_bp.json".to_string();
        self.session
            .simulation
            .blueprints
            .insert(bp_key.clone(), bp);
        self.state.node_canvas.active_blueprint = bp_key;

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
                [24.0, 0.0, -18.0],
            ));
        for i in 0..3u64 {
            let mut npc = make_npc_from_entity(
                EntityUuid::from_seed_and_index(42, 10 + i),
                format!("Ranger_{i}"),
                SpeciesId::new("human"),
                [(i as f32) * 18.0 - 15.0, 0.0, (i as f32) * 12.0],
                &NpcTemplate::default(),
            );
            npc.faction = Some(f1);
            self.session.simulation.living_world.add_npc(npc);
        }
        self.session.simulation.living_world.step(0.1);
    }

    pub fn poll_ipc(&mut self) {
        if let Some(server) = &self.ipc_server {
            while let Some(call) = server.try_recv() {
                let resp = self.session.execute(call.request);
                let _ = call.reply_tx.send(resp);
            }
        }
    }

    #[must_use]
    pub fn syntax_highlighter_ready(&self) -> bool {
        self.syntax_set.find_syntax_by_extension("rs").is_some()
            && self.theme_set.themes.contains_key("base16-ocean.dark")
    }

    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        self.poll_ipc();
        let pal = self.state.palette();
        pal.apply_to_ctx(ui.ctx(), self.state.theme_mode);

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

        let egui_theme = match self.state.theme_mode {
            EditorThemeMode::IndustrialDark => egui::Theme::Dark,
            EditorThemeMode::StudioLight => egui::Theme::Light,
        };
        let style_arc = ui.ctx().style_of(egui_theme);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::same(2)),
            )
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
                        .style(pal.dock_style(style_arc.as_ref()))
                        .show_inside(ui, &mut viewer);
                }
            });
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
                workspaces::render_active_workspace(ui, self.session, self.state);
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
    let w = (avail.x.max(128.0) as u32).clamp(128, 2560);
    let h = (avail.y.max(96.0) as u32).clamp(96, 1440);
    *viewport_size_px = [w, h];

    let resp = if let Some(tex_id) = viewport_texture {
        let img = egui::Image::new(egui::load::SizedTexture::new(
            tex_id,
            egui::vec2(avail.x.max(64.0), avail.y.max(64.0)),
        ));
        ui.add(img.sense(egui::Sense::click_and_drag()))
    } else {
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(avail.x.max(120.0), avail.y.max(120.0)),
            egui::Sense::click_and_drag(),
        );
        ui.painter()
            .rect_filled(rect, 6.0, egui::Color32::from_rgb(13, 17, 24));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Dorex 3D PBR Viewport (Headless Preview)",
            egui::FontId::proportional(14.0),
            pal.text_secondary,
        );
        resp
    };

    let vp_rect = resp.rect;

    // Floating translucent HUD overlays inside the 3D viewport (top-left controls, top-right telemetry, bottom hints + 3D compass)
    if state.viewport_show_hud && vp_rect.width() > 260.0 && vp_rect.height() > 150.0 {
        let top_left_rect = egui::Rect::from_min_size(
            vp_rect.left_top() + egui::vec2(10.0, 10.0),
            egui::vec2((vp_rect.width() - 220.0).max(200.0), 34.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(top_left_rect), |ui| {
            ui_kit::viewport_hud_frame(&pal).show(ui, |ui| {
                panels::render_viewport_header(ui, state);
            });
        });

        let top_right_w = 198.0_f32.min((vp_rect.width() * 0.4).max(120.0));
        let top_right_rect = egui::Rect::from_min_size(
            egui::pos2(vp_rect.right() - top_right_w - 10.0, vp_rect.top() + 10.0),
            egui::vec2(top_right_w, 34.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(top_right_rect), |ui| {
            ui_kit::viewport_hud_frame(&pal).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let cam = state.viewport_camera.position;
                    ui.label(
                        egui::RichText::new(format!(
                            "XYZ {:.1}, {:.1}, {:.1}",
                            cam[0], cam[1], cam[2]
                        ))
                        .size(10.5)
                        .monospace()
                        .color(pal.text_secondary),
                    );
                });
            });
        });

        // Bottom-left camera navigation hints pill
        let hint_rect = egui::Rect::from_min_size(
            egui::pos2(vp_rect.left() + 10.0, vp_rect.bottom() - 32.0),
            egui::vec2((vp_rect.width() - 96.0).max(120.0), 24.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(hint_rect), |ui| {
            ui_kit::viewport_hud_frame(&pal).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "RMB Look  |  WASD Fly  |  MMB Pan  |  Scroll Zoom  |  LMB Pick",
                    )
                    .size(10.5)
                    .color(pal.text_secondary),
                );
            });
        });

        // Bottom-right live 3D orientation compass
        let compass_center = egui::pos2(vp_rect.right() - 36.0, vp_rect.bottom() - 36.0);
        ui_kit::paint_viewport_compass(
            ui.painter(),
            compass_center,
            26.0,
            state.viewport_camera.yaw_deg,
            state.viewport_camera.pitch_deg,
            &pal,
        );
    }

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
                let speed = 0.35;
                let step = move_dir.normalize() * speed;
                state.viewport_camera.position[0] += step.x;
                state.viewport_camera.position[1] += step.y;
                state.viewport_camera.position[2] += step.z;
            }
        });
    }

    if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(pointer) = resp.interact_pointer_pos()
    {
        let rect = resp.rect;
        if rect.width() > 1.0 && rect.height() > 1.0 {
            let nx = ((pointer.x - rect.left()) / rect.width()) * 2.0 - 1.0;
            let ny = 1.0 - ((pointer.y - rect.top()) / rect.height()) * 2.0;
            let aspect = rect.width() / rect.height();
            let (ray_o, ray_d) = state.viewport_camera.screen_ray(nx, ny, aspect);
            let entities: Vec<(EntityUuid, String, Transform3D)> = session
                .context
                .ecs_world
                .world
                .iter_entities()
                .filter_map(|e| {
                    let meta = e.get::<aurex_ecs::EntityMeta>()?;
                    let tr = e.get::<Transform3D>()?;
                    Some((meta.uuid, meta.name.clone(), *tr))
                })
                .collect();
            let mut best: Option<(f32, EntityUuid)> = None;
            for (uuid, _name, tr) in entities {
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
                state.outliner_selected = Some(picked);
                state.status_banner = format!("Picked entity {picked}");
            }
        }
    }
}
