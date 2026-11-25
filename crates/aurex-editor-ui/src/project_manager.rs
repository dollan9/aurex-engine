#![forbid(unsafe_code)]

use crate::state::{EditorUiState, ProjectManagerSection};
use aurex_commands::CommandRequest;
use aurex_core::RenderingProfile;
use aurex_gameplay::GameplayModuleId;
use aurex_project::{NetworkMode, ProjectTemplateKind};
use aurex_session::EngineSession;
use egui::{Align, Layout, RichText, ScrollArea, Ui};
use serde_json::json;
use std::path::PathBuf;

pub fn render_project_manager(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();

    egui::Panel::left("pm_sidebar")
        .exact_size(220.0)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .inner_margin(egui::Margin::same(12))
                .stroke(egui::Stroke::new(1.0, pal.border)),
        )
        .show(ui, |ui| {
            ui.label(
                RichText::new("DOREX ENGINE")
                    .strong()
                    .size(16.0)
                    .color(pal.accent_primary),
            );
            ui.label(
                RichText::new("Native 3D Desktop Studio")
                    .size(11.5)
                    .color(pal.text_secondary),
            );
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);

            for section in [
                ProjectManagerSection::NewGame,
                ProjectManagerSection::OpenGame,
                ProjectManagerSection::RecentProjects,
                ProjectManagerSection::AllProjects,
                ProjectManagerSection::ImportProject,
                ProjectManagerSection::DuplicateProject,
                ProjectManagerSection::RenameProject,
                ProjectManagerSection::ProjectTemplates,
                ProjectManagerSection::AssetLibrary,
                ProjectManagerSection::PluginManager,
                ProjectManagerSection::EngineSettings,
                ProjectManagerSection::AiConnections,
                ProjectManagerSection::Documentation,
            ] {
                let selected = state.pm_section == section;
                let btn = egui::Button::new(RichText::new(section.label()).color(if selected {
                    pal.accent_primary
                } else {
                    pal.text_primary
                }))
                .selected(selected)
                .min_size(egui::vec2(192.0, 28.0));
                if ui.add(btn).clicked() {
                    state.pm_section = section;
                }
            }

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Exit Engine").color(pal.status_err))
                            .min_size(egui::vec2(192.0, 28.0)),
                    )
                    .clicked()
                {
                    *exit_requested = true;
                }
                ui.add_space(6.0);
                let theme_label = match state.theme_mode {
                    crate::theme::EditorThemeMode::IndustrialDark => "Switch to Studio Light",
                    crate::theme::EditorThemeMode::StudioLight => "Switch to Industrial Dark",
                };
                if ui
                    .add(egui::Button::new(theme_label).min_size(egui::vec2(192.0, 26.0)))
                    .clicked()
                {
                    state.theme_mode = match state.theme_mode {
                        crate::theme::EditorThemeMode::IndustrialDark => {
                            crate::theme::EditorThemeMode::StudioLight
                        }
                        crate::theme::EditorThemeMode::StudioLight => {
                            crate::theme::EditorThemeMode::IndustrialDark
                        }
                    };
                }
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(pal.bg)
                .inner_margin(egui::Margin::same(20)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(
                    RichText::new(state.pm_section.label())
                        .size(20.0)
                        .color(pal.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(&state.status_banner)
                            .size(12.0)
                            .color(pal.text_secondary),
                    );
                });
            });
            ui.separator();
            ui.add_space(8.0);

            ScrollArea::vertical().show(ui, |ui| match state.pm_section {
                ProjectManagerSection::NewGame => render_new_game_wizard(ui, session, state),
                ProjectManagerSection::OpenGame | ProjectManagerSection::ImportProject => {
                    render_open_import(ui, session, state)
                }
                ProjectManagerSection::RecentProjects | ProjectManagerSection::AllProjects => {
                    render_recent_projects(ui, session, state)
                }
                ProjectManagerSection::DuplicateProject => render_duplicate_project(ui, session, state),
                ProjectManagerSection::RenameProject => render_rename_project(ui, session, state),
                ProjectManagerSection::ProjectTemplates => render_templates_overview(ui, state),
                ProjectManagerSection::AssetLibrary => {
                    ui.label("Global asset library indexes meshes, textures, audio, and Blender conversions across projects.");
                    ui.label("Open or create a project to import `.gltf`, `.glb`, `.obj`, `.png`, `.wav`, or `.blend` files.");
                }
                ProjectManagerSection::PluginManager => {
                    ui.label("Native Rust plugins and sandboxed mods are loaded per project.");
                    ui.label(format!("Loaded plugins in active session: {}", session.simulation.plugins.list_plugins().len()));
                }
                ProjectManagerSection::EngineSettings => {
                    ui.label(format!("Default Projects Dir: {}", state.settings.default_projects_dir));
                    ui.checkbox(&mut state.settings.vsync, "Enable VSync");
                    ui.checkbox(&mut state.settings.enable_local_ipc, "Enable Local Loopback IPC (127.0.0.1)");
                    ui.checkbox(&mut state.settings.enable_drack_dev_bridge, "Enable Dev-Time Drack Knowledge Bridge");
                }
                ProjectManagerSection::AiConnections => {
                    ui.label("Local AI & Tooling Endpoints (Local-Only by Default):");
                    ui.monospace("CLI Binary: dorex");
                    ui.monospace("MCP Server: dorex-mcp (JSON-RPC 2.0 over stdio)");
                    ui.monospace(format!("IPC Endpoint: ~/.local/state/aurex-engine/ipc.json (port {})", state.settings.ipc_port));
                }
                ProjectManagerSection::Documentation => {
                    ui.label("Engine Specifications & Guides in repository `docs/`:");
                    for doc in [
                        "MASTER_SPEC.md",
                        "ARCHITECTURE.md",
                        "ENGINE_FEATURE_MATRIX.md",
                        "API_REFERENCE.md",
                        "MCP_TOOLS.md",
                        "CLI_REFERENCE.md",
                        "SCRIPTING_GUIDE.md",
                        "BLUEPRINT_GUIDE.md",
                        "NPC_ENGINE_GUIDE.md",
                        "SIMULATION_ARCHITECTURE.md",
                    ] {
                        ui.monospace(format!("docs/{doc}"));
                    }
                }
            });
        });
}

fn render_new_game_wizard(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    ui.label(RichText::new("1. Select Project Template").strong());
    ui.add_space(4.0);
    egui::Grid::new("template_grid")
        .num_columns(4)
        .spacing([8.0, 8.0])
        .show(ui, |ui| {
            for (idx, tmpl) in ProjectTemplateKind::all().iter().enumerate() {
                let selected = state.wizard.template == *tmpl;
                let btn = egui::Button::new(tmpl.display_name())
                    .selected(selected)
                    .min_size(egui::vec2(150.0, 32.0));
                if ui.add(btn).clicked() {
                    state.wizard.template = *tmpl;
                    match tmpl {
                        ProjectTemplateKind::EmptyProject => {
                            state.wizard.starter_content = false;
                            state.wizard.living_world = false;
                            state.wizard.npc_engine = false;
                        }
                        ProjectTemplateKind::LivingWorld => {
                            state.wizard.living_world = true;
                            state.wizard.npc_engine = true;
                            state.wizard.terrain_worldgen = true;
                        }
                        ProjectTemplateKind::Multiplayer => {
                            state.wizard.network_mode = NetworkMode::Multiplayer;
                        }
                        _ => {}
                    }
                }
                if (idx + 1) % 4 == 0 {
                    ui.end_row();
                }
            }
        });
    ui.label(
        RichText::new(state.wizard.template.summary())
            .size(12.0)
            .color(pal.text_secondary),
    );
    ui.add_space(10.0);

    ui.label(RichText::new("2. Project Metadata & Target Configuration").strong());
    egui::Grid::new("wizard_form")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Game Name");
            ui.text_edit_singleline(&mut state.wizard.game_name);
            ui.end_row();

            ui.label("Project Location");
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut state.wizard.location);
                if ui.button("Browse...").clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder()
                {
                    state.wizard.location = dir.display().to_string();
                }
            });
            ui.end_row();

            ui.label("Description");
            ui.text_edit_singleline(&mut state.wizard.description);
            ui.end_row();

            ui.label("Project Icon (optional)");
            ui.text_edit_singleline(&mut state.wizard.icon_path);
            ui.end_row();

            ui.label("Target Platforms");
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.wizard.target_linux, "Linux x64");
                ui.checkbox(&mut state.wizard.target_windows, "Windows x64");
            });
            ui.end_row();

            ui.label("Rendering Profile");
            egui::ComboBox::from_id_salt("wizard_render_profile")
                .selected_text(format!("{:?}", state.wizard.rendering_profile))
                .show_ui(ui, |ui| {
                    for p in [
                        RenderingProfile::LowSpec,
                        RenderingProfile::Balanced,
                        RenderingProfile::High,
                        RenderingProfile::Ultra,
                        RenderingProfile::Headless,
                    ] {
                        ui.selectable_value(
                            &mut state.wizard.rendering_profile,
                            p,
                            format!("{p:?}"),
                        );
                    }
                });
            ui.end_row();

            ui.label("Network Mode");
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut state.wizard.network_mode,
                    NetworkMode::Singleplayer,
                    "Singleplayer",
                );
                ui.radio_value(
                    &mut state.wizard.network_mode,
                    NetworkMode::Multiplayer,
                    "Multiplayer",
                );
            });
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.label(RichText::new("3. Engine Features & Optional Modules").strong());
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut state.wizard.rust_scripting, "Rust Scripting");
        ui.checkbox(&mut state.wizard.visual_scripting, "Visual Scripting");
        ui.checkbox(&mut state.wizard.starter_content, "Starter Content");
        ui.checkbox(&mut state.wizard.git_integration, "Git Integration");
        ui.checkbox(&mut state.wizard.ai_integration, "AI Integration");
        ui.checkbox(&mut state.wizard.living_world, "Living World Engine");
        ui.checkbox(&mut state.wizard.npc_engine, "NPC Engine");
        ui.checkbox(&mut state.wizard.terrain_worldgen, "Terrain & WorldGen");
    });

    ui.collapsing("Optional Gameplay Modules (19 Toggleable Systems)", |ui| {
        ui.horizontal_wrapped(|ui| {
            for gm in GameplayModuleId::all() {
                let mut enabled = state.wizard.enabled_gameplay.contains(gm);
                if ui.checkbox(&mut enabled, gm.display_name()).changed() {
                    if enabled {
                        state.wizard.enabled_gameplay.insert(*gm);
                    } else {
                        state.wizard.enabled_gameplay.remove(gm);
                    }
                }
            }
        });
    });

    ui.add_space(12.0);
    let create_btn = egui::Button::new(
        RichText::new("Create Game")
            .strong()
            .color(egui::Color32::BLACK),
    )
    .fill(pal.accent_primary)
    .min_size(egui::vec2(160.0, 34.0));

    if ui.add(create_btn).clicked() {
        let req = aurex_project::CreateProjectRequest {
            name: state.wizard.game_name.clone(),
            location: PathBuf::from(&state.wizard.location),
            description: state.wizard.description.clone(),
            icon_path: if state.wizard.icon_path.trim().is_empty() {
                None
            } else {
                Some(state.wizard.icon_path.clone())
            },
            template: state.wizard.template,
            target_platforms: state.wizard.to_platforms(),
            rendering_profile: state.wizard.rendering_profile,
            network_mode: state.wizard.network_mode,
            starter_content: state.wizard.starter_content,
            git_integration: state.wizard.git_integration,
            ai_integration: state.wizard.ai_integration,
            modules: state.wizard.to_modules(),
        };
        match session.context.project_manager.create_project(req) {
            Ok((root, manifest)) => {
                if let Err(err) = session.context.open_project_at(&root) {
                    state.status_banner = format!("Created, but failed to open: {err}");
                } else {
                    for gm in &state.wizard.enabled_gameplay {
                        session.toggle_gameplay_module(*gm, true);
                    }
                    state.show_project_manager = false;
                    state.active_workspace = WorkspaceKind::World;
                    state.status_banner = format!("Opened new project: {}", manifest.name);
                    state.console_logs.push(format!(
                        "Created project '{}' at {}",
                        manifest.name,
                        root.display()
                    ));
                }
            }
            Err(err) => {
                state.status_banner = format!("Create failed: {err}");
            }
        }
    }
}

use crate::state::WorkspaceKind;

fn render_open_import(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        ui.label("Project Directory:");
        ui.text_edit_singleline(&mut state.open_path_input);
        if ui.button("Browse...").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            state.open_path_input = dir.display().to_string();
        }
        if ui.button("Open Project").clicked() {
            let path = PathBuf::from(&state.open_path_input);
            match session.context.open_project_at(&path) {
                Ok(()) => {
                    state.show_project_manager = false;
                    state.status_banner = format!("Opened {}", path.display());
                }
                Err(err) => {
                    state.status_banner = format!("Failed to open: {err}");
                }
            }
        }
    });
}

fn render_recent_projects(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let entries = session
        .context
        .project_manager
        .load_registry()
        .map(|r| r.recent)
        .unwrap_or_default();

    if entries.is_empty() {
        ui.label("No recent projects yet. Choose 'New Game' to create your first standalone game project.");
        return;
    }

    for entry in entries {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&entry.name).strong());
                    ui.label(
                        RichText::new(format!(
                            "{} | Template: {}",
                            entry.path.display(),
                            entry.template.display_name()
                        ))
                        .size(11.5),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Open").clicked() {
                        match session.context.open_project_at(&entry.path) {
                            Ok(()) => {
                                state.show_project_manager = false;
                                state.status_banner = format!("Opened {}", entry.name);
                            }
                            Err(err) => {
                                state.status_banner = format!("Open error: {err}");
                            }
                        }
                    }
                    if ui.button("Validate").clicked() {
                        match session
                            .context
                            .project_manager
                            .validate_project(&entry.path)
                        {
                            Ok(issues) => {
                                if issues.is_empty() {
                                    state.status_banner =
                                        format!("Project '{}' validated cleanly.", entry.name);
                                } else {
                                    state.status_banner =
                                        format!("Validation notes: {}", issues.join("; "));
                                }
                            }
                            Err(err) => {
                                state.status_banner = format!("Validate error: {err}");
                            }
                        }
                    }
                    let confirming = state.delete_confirm_path.as_ref() == Some(&entry.path);
                    if confirming {
                        if ui.button("Confirm Delete").clicked() {
                            let resp = session.execute(aurex_commands::CommandRequest {
                                command_id: "project.delete".into(),
                                params: serde_json::json!({
                                    "path": entry.path.display().to_string(),
                                    "confirm": true,
                                }),
                                dry_run: false,
                                agent_id: None,
                                transaction_id: None,
                            });
                            state.delete_confirm_path = None;
                            state.status_banner = if resp.ok {
                                format!("Deleted project '{}'", entry.name)
                            } else {
                                resp.error
                                    .map_or_else(|| "Delete failed".to_string(), |e| e.message)
                            };
                        }
                        if ui.button("Cancel").clicked() {
                            state.delete_confirm_path = None;
                        }
                    } else if ui.button("Delete").clicked() {
                        state.delete_confirm_path = Some(entry.path.clone());
                    }
                });
            });
        });
    }
}

fn render_duplicate_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.label("Source Project Folder:");
    ui.text_edit_singleline(&mut state.duplicate_source_input);
    ui.label("Destination Parent Folder:");
    ui.text_edit_singleline(&mut state.duplicate_dest_input);
    ui.label("New Project Name:");
    ui.text_edit_singleline(&mut state.duplicate_name_input);
    if ui.button("Duplicate Project").clicked() {
        let resp = session.execute(CommandRequest {
            command_id: "project.duplicate".into(),
            params: json!({
                "source": state.duplicate_source_input,
                "dest_parent": state.duplicate_dest_input,
                "new_name": state.duplicate_name_input,
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
        state.status_banner = if resp.ok {
            "Project duplicated".to_string()
        } else {
            format!("Duplicate failed: {:?}", resp.error)
        };
    }
}

fn render_rename_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    ui.label("Project Folder:");
    ui.text_edit_singleline(&mut state.rename_path_input);
    ui.label("New Name:");
    ui.text_edit_singleline(&mut state.rename_name_input);
    if ui.button("Rename Project").clicked() {
        let resp = session.execute(CommandRequest {
            command_id: "project.rename".into(),
            params: json!({
                "path": state.rename_path_input,
                "new_name": state.rename_name_input,
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        });
        state.status_banner = if resp.ok {
            "Project renamed".to_string()
        } else {
            format!("Rename failed: {:?}", resp.error)
        };
    }
}

fn render_templates_overview(ui: &mut Ui, state: &mut EditorUiState) {
    for tmpl in ProjectTemplateKind::all() {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(tmpl.display_name()).strong());
                    ui.label(tmpl.summary());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Use Template").clicked() {
                        state.wizard.template = *tmpl;
                        state.pm_section = ProjectManagerSection::NewGame;
                    }
                });
            });
        });
    }
}
