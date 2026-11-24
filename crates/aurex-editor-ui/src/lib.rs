#![forbid(unsafe_code)]

//! Native Desktop UI for Aurex Engine: Project Manager, Dockable Main Editor,
//! 3D PBR Viewport host, 26 Workspaces, Node Graphs, Script Editor, and World Observer.

pub mod panels;
pub mod project_manager;
pub mod state;
pub mod theme;
pub mod workspaces;

use aurex_commands::IpcServer;
use aurex_project::ProjectManager;
use aurex_session::EngineSession;
use egui::{TextureId, Ui};
use egui_dock::{DockArea, DockState, Style as DockStyle, TabViewer};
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
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme_set: ThemeSet::load_defaults(),
        }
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
                        .style(DockStyle::from_egui(style_arc.as_ref()))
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
            DockTab::Viewport3D => {
                render_viewport_panel(ui, self.state, self.viewport_texture, self.viewport_size_px)
            }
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
    state: &mut EditorUiState,
    viewport_texture: Option<TextureId>,
    viewport_size_px: &mut [u32; 2],
) {
    panels::render_viewport_header(ui, state);
    ui.separator();
    let avail = ui.available_size();
    let w = (avail.x.max(128.0) as u32).clamp(128, 2560);
    let h = (avail.y.max(96.0) as u32).clamp(96, 1440);
    *viewport_size_px = [w, h];

    if let Some(tex_id) = viewport_texture {
        let img = egui::Image::new(egui::load::SizedTexture::new(
            tex_id,
            egui::vec2(avail.x.max(64.0), avail.y.max(64.0)),
        ));
        let resp = ui.add(img.sense(egui::Sense::drag()));
        if resp.dragged() {
            let d = resp.drag_delta();
            state.viewport_camera.yaw_deg += d.x * 0.25;
            state.viewport_camera.pitch_deg =
                (state.viewport_camera.pitch_deg - d.y * 0.25).clamp(-89.0, 89.0);
        }
    } else {
        ui.centered_and_justified(|ui| {
            ui.label(format!(
                "3D Viewport ({w}x{h}) | {:?} | {:?} | Camera {:?}",
                state.render_mode, state.gizmo_mode, state.camera_mode
            ));
        });
    }
}
