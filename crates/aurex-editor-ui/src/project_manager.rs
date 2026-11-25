#![forbid(unsafe_code)]

use crate::state::{EditorUiState, ProjectManagerSection, ProjectSortMode, WorkspaceKind};
use crate::theme::AurexPalette;
use crate::ui_kit::{
    animate_hover, lerp_color, nav_pill_button, paint_dorex_emblem, section_card, segmented_pill,
    status_pill,
};
use aurex_commands::CommandRequest;
use aurex_core::RenderingProfile;
use aurex_gameplay::GameplayModuleId;
use aurex_project::{NetworkMode, ProjectTemplateKind};
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use serde_json::json;
use std::path::PathBuf;

fn template_accent(tmpl: ProjectTemplateKind, pal: &AurexPalette) -> Color32 {
    match tmpl {
        ProjectTemplateKind::LivingWorld | ProjectTemplateKind::Simulation => pal.accent_primary,
        ProjectTemplateKind::OpenWorld
        | ProjectTemplateKind::FirstPerson
        | ProjectTemplateKind::ThirdPerson => pal.accent_selection,
        ProjectTemplateKind::EmptyProject => pal.status_ok,
        ProjectTemplateKind::Multiplayer => Color32::from_rgb(168, 85, 247),
        ProjectTemplateKind::TopDown | ProjectTemplateKind::Sandbox => {
            Color32::from_rgb(236, 72, 153)
        }
        ProjectTemplateKind::Survival | ProjectTemplateKind::Rpg => pal.status_warn,
        ProjectTemplateKind::CustomTemplate => pal.accent_selection,
    }
}

pub fn render_project_manager(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    exit_requested: &mut bool,
) {
    let pal = state.palette();
    let recent_count = session
        .context
        .project_manager
        .load_registry()
        .map(|r| r.recent.len())
        .unwrap_or(0);

    egui::Panel::left("pm_sidebar")
        .exact_size(246.0)
        .frame(
            Frame::new()
                .fill(pal.surface)
                .inner_margin(Margin::symmetric(12, 14))
                .stroke(Stroke::new(1.0, pal.border_subtle)),
        )
        .show(ui, |ui| {
            // Brand header with custom geometric Dorex emblem
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::new(38.0, 38.0), Sense::hover());
                paint_dorex_emblem(ui.painter(), logo_rect.center(), 17.5, &pal);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("DOREX")
                                .strong()
                                .size(15.5)
                                .color(pal.text_primary),
                        );
                        status_pill(
                            ui,
                            concat!("v", env!("CARGO_PKG_VERSION")),
                            pal.accent_primary,
                            30,
                        );
                    });
                    ui.label(
                        RichText::new("Native 3D Engine Studio")
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                });
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);

            ScrollArea::vertical()
                .id_salt("pm_nav_scroll")
                .max_height((ui.available_height() - 86.0).max(160.0))
                .show(ui, |ui| {
                    let count_badge = if recent_count > 0 {
                        Some(recent_count.to_string())
                    } else {
                        None
                    };

                    render_nav_group_header(ui, &pal, "PROJECTS");
                    for (section, badge) in [
                        (
                            ProjectManagerSection::RecentProjects,
                            count_badge.as_deref(),
                        ),
                        (ProjectManagerSection::NewGame, Some("+")),
                        (ProjectManagerSection::OpenGame, None),
                        (ProjectManagerSection::AllProjects, None),
                        (ProjectManagerSection::ImportProject, None),
                        (ProjectManagerSection::DuplicateProject, None),
                        (ProjectManagerSection::RenameProject, None),
                    ] {
                        let selected = state.pm_section == section;
                        if nav_pill_button(
                            ui,
                            &pal,
                            section.label(),
                            section.label(),
                            badge,
                            selected,
                        )
                        .clicked()
                        {
                            state.pm_section = section;
                        }
                    }

                    ui.add_space(10.0);
                    render_nav_group_header(ui, &pal, "LIBRARY");
                    for section in [
                        ProjectManagerSection::ProjectTemplates,
                        ProjectManagerSection::AssetLibrary,
                        ProjectManagerSection::PluginManager,
                    ] {
                        let selected = state.pm_section == section;
                        if nav_pill_button(
                            ui,
                            &pal,
                            section.label(),
                            section.label(),
                            None,
                            selected,
                        )
                        .clicked()
                        {
                            state.pm_section = section;
                        }
                    }

                    ui.add_space(10.0);
                    render_nav_group_header(ui, &pal, "STUDIO");
                    for section in [
                        ProjectManagerSection::EngineSettings,
                        ProjectManagerSection::AiConnections,
                        ProjectManagerSection::Documentation,
                    ] {
                        let selected = state.pm_section == section;
                        if nav_pill_button(
                            ui,
                            &pal,
                            section.label(),
                            section.label(),
                            None,
                            selected,
                        )
                        .clicked()
                        {
                            state.pm_section = section;
                        }
                    }
                });

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                let exit_btn = egui::Button::new(
                    RichText::new("Exit Engine")
                        .size(12.0)
                        .color(pal.status_err),
                )
                .fill(Color32::from_rgba_unmultiplied(
                    pal.status_err.r(),
                    pal.status_err.g(),
                    pal.status_err.b(),
                    20,
                ))
                .stroke(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        pal.status_err.r(),
                        pal.status_err.g(),
                        pal.status_err.b(),
                        80,
                    ),
                ))
                .min_size(Vec2::new(220.0, 28.0));
                if ui.add(exit_btn).clicked() {
                    *exit_requested = true;
                }
                ui.add_space(5.0);
                let theme_label = match state.theme_mode {
                    crate::theme::EditorThemeMode::IndustrialDark => "Theme: Industrial Dark",
                    crate::theme::EditorThemeMode::StudioLight => "Theme: Studio Light",
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(theme_label).size(11.5))
                            .min_size(Vec2::new(220.0, 26.0)),
                    )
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
        .frame(Frame::new().fill(pal.bg).inner_margin(Margin::same(22)))
        .show(ui, |ui| {
            // Top page header bar
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(state.pm_section.label())
                            .size(22.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.label(
                        RichText::new("Create, manage, validate, and launch standalone 3D game projects.")
                            .size(12.0)
                            .color(pal.text_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if state.pm_section != ProjectManagerSection::NewGame {
                        let new_cta = egui::Button::new(
                            RichText::new("+ New Game")
                                .strong()
                                .size(12.5)
                                .color(Color32::from_rgb(12, 14, 18)),
                        )
                        .fill(pal.accent_primary)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(112.0, 30.0));
                        if ui.add(new_cta).clicked() {
                            state.pm_section = ProjectManagerSection::NewGame;
                        }
                    }
                    ui.add_space(8.0);
                    status_pill(ui, &state.status_banner, pal.accent_selection, 24);
                });
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(12.0);

            ScrollArea::vertical().show(ui, |ui| match state.pm_section {
                ProjectManagerSection::NewGame => render_new_game_wizard(ui, session, state),
                ProjectManagerSection::OpenGame | ProjectManagerSection::ImportProject => {
                    render_open_import(ui, session, state)
                }
                ProjectManagerSection::RecentProjects | ProjectManagerSection::AllProjects => {
                    render_recent_projects(ui, session, state)
                }
                ProjectManagerSection::DuplicateProject => {
                    render_duplicate_project(ui, session, state)
                }
                ProjectManagerSection::RenameProject => render_rename_project(ui, session, state),
                ProjectManagerSection::ProjectTemplates => render_templates_overview(ui, state),
                ProjectManagerSection::AssetLibrary => {
                    section_card(
                        ui,
                        &pal,
                        Some("Global Asset Pipeline"),
                        Some(pal.accent_selection),
                        |ui| {
                            ui.label("Indexes meshes, textures, audio clips, and Blender conversions across your projects.");
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Supported formats: .gltf, .glb, .obj, .png, .wav, .blend")
                                    .color(pal.text_secondary),
                            );
                        },
                    );
                }
                ProjectManagerSection::PluginManager => {
                    section_card(
                        ui,
                        &pal,
                        Some("Native Rust Plugins & Sandboxed Mods"),
                        Some(pal.accent_primary),
                        |ui| {
                            ui.label("Native Rust plugins and sandboxed mods load per project with topological dependency ordering.");
                            ui.add_space(6.0);
                            status_pill(
                                ui,
                                &format!(
                                    "Active Plugins: {}",
                                    session.simulation.plugins.list_plugins().len()
                                ),
                                pal.status_ok,
                                28,
                            );
                        },
                    );
                }
                ProjectManagerSection::EngineSettings => {
                    section_card(
                        ui,
                        &pal,
                        Some("Studio Defaults & Runtime"),
                        Some(pal.accent_primary),
                        |ui| {
                            ui.label(format!(
                                "Default Projects Directory: {}",
                                state.settings.default_projects_dir
                            ));
                            ui.add_space(6.0);
                            ui.checkbox(&mut state.settings.vsync, "Enable VSync");
                            ui.checkbox(
                                &mut state.settings.enable_local_ipc,
                                "Enable Local Loopback IPC (127.0.0.1)",
                            );
                            ui.checkbox(
                                &mut state.settings.enable_drack_dev_bridge,
                                "Enable Dev-Time Drack Knowledge Bridge",
                            );
                        },
                    );
                }
                ProjectManagerSection::AiConnections => {
                    section_card(
                        ui,
                        &pal,
                        Some("Local AI & Automation Endpoints"),
                        Some(pal.accent_selection),
                        |ui| {
                            ui.label("All automation endpoints bind strictly to local-only loopback or stdio.");
                            ui.add_space(6.0);
                            ui.monospace("CLI Binary:  dorex");
                            ui.monospace("MCP Server:  dorex-mcp (JSON-RPC 2.0 over stdio)");
                            ui.monospace(format!(
                                "IPC Bridge:  ~/.local/state/aurex-engine/ipc.json (port {})",
                                state.settings.ipc_port
                            ));
                        },
                    );
                }
                ProjectManagerSection::Documentation => {
                    section_card(
                        ui,
                        &pal,
                        Some("Engine Architecture & Guides"),
                        Some(pal.status_ok),
                        |ui| {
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
                        },
                    );
                }
            });
        });
}

fn render_nav_group_header(ui: &mut Ui, pal: &AurexPalette, label: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(
            RichText::new(label)
                .size(9.5)
                .strong()
                .color(pal.text_muted),
        );
    });
    ui.add_space(3.0);
}

fn render_new_game_wizard(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();

    section_card(
        ui,
        &pal,
        Some("1. Select Project Template"),
        Some(pal.accent_primary),
        |ui| {
            egui::Grid::new("template_grid")
                .num_columns(4)
                .spacing([8.0, 8.0])
                .show(ui, |ui| {
                    for (idx, tmpl) in ProjectTemplateKind::all().iter().enumerate() {
                        let selected = state.wizard.template == *tmpl;
                        let accent = template_accent(*tmpl, &pal);
                        let resp = segmented_pill(
                            ui,
                            &pal,
                            tmpl.display_name(),
                            tmpl.display_name(),
                            selected,
                            accent,
                        );
                        if resp.clicked() {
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
            ui.add_space(6.0);
            ui.label(
                RichText::new(state.wizard.template.summary())
                    .size(12.0)
                    .color(pal.text_secondary),
            );
        },
    );

    ui.add_space(10.0);
    section_card(
        ui,
        &pal,
        Some("2. Project Metadata & Target Configuration"),
        Some(pal.accent_selection),
        |ui| {
            egui::Grid::new("wizard_form")
                .num_columns(2)
                .spacing([14.0, 8.0])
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
        },
    );

    ui.add_space(10.0);
    section_card(
        ui,
        &pal,
        Some("3. Engine Features & Optional Modules"),
        Some(pal.status_ok),
        |ui| {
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

            ui.add_space(6.0);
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
        },
    );

    ui.add_space(14.0);
    let create_btn = egui::Button::new(
        RichText::new("Create Game Project")
            .strong()
            .size(13.5)
            .color(Color32::from_rgb(10, 12, 16)),
    )
    .fill(pal.accent_primary)
    .corner_radius(CornerRadius::same(7))
    .min_size(Vec2::new(190.0, 38.0));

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
            modules: state.wizard.to_modules(),
            starter_content: state.wizard.starter_content,
            git_integration: state.wizard.git_integration,
            ai_integration: state.wizard.ai_integration,
        };
        match session.context.project_manager.create_project(req) {
            Ok((root, manifest)) => {
                if let Err(err) = session.context.open_project_at(&root) {
                    state.status_banner = format!("Created but open failed: {err}");
                } else {
                    state.show_project_manager = false;
                    state.active_workspace = WorkspaceKind::World;
                    state.active_workspace_category = WorkspaceKind::World.category();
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

fn render_open_import(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    section_card(
        ui,
        &pal,
        Some("Open Existing Dorex Project Folder"),
        Some(pal.accent_selection),
        |ui| {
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
        },
    );
}

fn render_recent_projects(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    let mut entries = session
        .context
        .project_manager
        .load_registry()
        .map(|r| r.recent)
        .unwrap_or_default();

    // Filter, Search & Sort Control Bar
    section_card(ui, &pal, None, None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Filter:")
                    .size(11.5)
                    .color(pal.text_secondary),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.pm_search)
                    .hint_text("Search projects by name or path...")
                    .desired_width(240.0),
            );
            ui.separator();
            ui.label(RichText::new("Sort:").size(11.5).color(pal.text_secondary));
            egui::ComboBox::from_id_salt("pm_sort_combo")
                .selected_text(state.pm_sort.label())
                .show_ui(ui, |ui| {
                    for mode in [
                        ProjectSortMode::NameAsc,
                        ProjectSortMode::NameDesc,
                        ProjectSortMode::Template,
                    ] {
                        ui.selectable_value(&mut state.pm_sort, mode, mode.label());
                    }
                });
            ui.separator();
            if segmented_pill(
                ui,
                &pal,
                "pm_filter_all",
                "All",
                state.pm_filter_template.is_none(),
                pal.accent_selection,
            )
            .clicked()
            {
                state.pm_filter_template = None;
            }
            for tmpl in [
                ProjectTemplateKind::LivingWorld,
                ProjectTemplateKind::EmptyProject,
                ProjectTemplateKind::OpenWorld,
                ProjectTemplateKind::FirstPerson,
            ] {
                let active = state.pm_filter_template == Some(tmpl);
                let accent = template_accent(tmpl, &pal);
                if segmented_pill(
                    ui,
                    &pal,
                    tmpl.display_name(),
                    tmpl.display_name(),
                    active,
                    accent,
                )
                .clicked()
                {
                    state.pm_filter_template = if active { None } else { Some(tmpl) };
                }
            }
        });
    });

    ui.add_space(10.0);

    let query = state.pm_search.trim().to_ascii_lowercase();
    entries.retain(|e| {
        let matches_q = query.is_empty()
            || e.name.to_ascii_lowercase().contains(&query)
            || e.path
                .display()
                .to_string()
                .to_ascii_lowercase()
                .contains(&query);
        let matches_tmpl = state
            .pm_filter_template
            .is_none_or(|wanted| e.template == wanted);
        matches_q && matches_tmpl
    });

    match state.pm_sort {
        ProjectSortMode::NameAsc => {
            entries.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            });
        }
        ProjectSortMode::NameDesc => {
            entries.sort_by(|a, b| {
                b.name
                    .to_ascii_lowercase()
                    .cmp(&a.name.to_ascii_lowercase())
            });
        }
        ProjectSortMode::Template => {
            entries.sort_by(|a, b| {
                a.template
                    .display_name()
                    .cmp(b.template.display_name())
                    .then_with(|| a.name.cmp(&b.name))
            });
        }
    }

    if entries.is_empty() {
        section_card(
            ui,
            &pal,
            Some("No Matching Projects"),
            Some(pal.text_muted),
            |ui| {
                ui.label("Create a new standalone game project with '+ New Game' or clear your search filters.");
            },
        );
        return;
    }

    // Two-column visual project cards grid
    let avail_w = ui.available_width().max(420.0);
    let cols: usize = if avail_w >= 820.0 { 2 } else { 1 };
    let gap = 12.0;
    let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32)
        .floor()
        .max(320.0);
    let inner_w = (card_w - 30.0).max(260.0);

    for row in entries.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for entry in row {
                let accent = template_accent(entry.template, &pal);
                let card_id = ui.make_persistent_id(&entry.path);
                let hovered_prev = ui
                    .ctx()
                    .memory(|m| m.data.get_temp::<bool>(card_id).unwrap_or(false));
                let hover_t = animate_hover(ui, card_id.with("anim"), hovered_prev);
                let border_col = lerp_color(pal.border_subtle, accent, hover_t * 0.75);

                let resp = Frame::new()
                    .fill(lerp_color(
                        pal.surface_card,
                        pal.surface_elevated,
                        hover_t * 0.5,
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(1.0, border_col))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.horizontal(|ui| {
                                // Project monogram badge thumbnail
                                let (thumb_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
                                let p = ui.painter();
                                let soft_fill = Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    32,
                                );
                                p.rect_filled(thumb_rect, CornerRadius::same(8), soft_fill);
                                p.rect_stroke(
                                    thumb_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(1.2, accent),
                                    egui::StrokeKind::Inside,
                                );
                                let initials: String = entry
                                    .name
                                    .split_whitespace()
                                    .filter_map(|w| w.chars().next())
                                    .take(2)
                                    .collect::<String>()
                                    .to_ascii_uppercase();
                                p.text(
                                    thumb_rect.center(),
                                    Align2::CENTER_CENTER,
                                    if initials.is_empty() { "DX" } else { &initials },
                                    FontId::proportional(15.0),
                                    accent,
                                );

                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.set_max_width((inner_w - 58.0).max(160.0));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&entry.name)
                                                .strong()
                                                .size(15.0)
                                                .color(pal.text_primary),
                                        );
                                        status_pill(ui, entry.template.display_name(), accent, 28);
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(entry.path.display().to_string())
                                                .size(11.0)
                                                .color(pal.text_muted),
                                        )
                                        .truncate(),
                                    );
                                });
                            });

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);

                            ui.allocate_ui_with_layout(
                                Vec2::new(inner_w, 26.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    let open_btn = egui::Button::new(
                                        RichText::new("Open Studio")
                                            .strong()
                                            .size(12.0)
                                            .color(Color32::from_rgb(10, 12, 16)),
                                    )
                                    .fill(pal.accent_primary)
                                    .corner_radius(CornerRadius::same(5));
                                    if ui.add(open_btn).clicked() {
                                        match session.context.open_project_at(&entry.path) {
                                            Ok(()) => {
                                                state.show_project_manager = false;
                                                state.status_banner =
                                                    format!("Opened {}", entry.name);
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
                                                    state.status_banner = format!(
                                                        "Project '{}' validated cleanly.",
                                                        entry.name
                                                    );
                                                } else {
                                                    state.status_banner = format!(
                                                        "Validation notes: {}",
                                                        issues.join("; ")
                                                    );
                                                }
                                            }
                                            Err(err) => {
                                                state.status_banner =
                                                    format!("Validate error: {err}");
                                            }
                                        }
                                    }

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let confirming =
                                            state.delete_confirm_path.as_ref() == Some(&entry.path);
                                        if confirming {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Confirm Delete")
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(pal.status_err),
                                                )
                                                .clicked()
                                            {
                                                let resp = session.execute(CommandRequest {
                                                    command_id: "project.delete".into(),
                                                    params: json!({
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
                                                    resp.error.map_or_else(
                                                        || "Delete failed".to_string(),
                                                        |e| e.message,
                                                    )
                                                };
                                            }
                                            if ui.button("Cancel").clicked() {
                                                state.delete_confirm_path = None;
                                            }
                                        } else if ui
                                            .button(RichText::new("Delete").color(pal.text_muted))
                                            .clicked()
                                        {
                                            state.delete_confirm_path = Some(entry.path.clone());
                                        }
                                    });
                                },
                            );
                        });
                    });

                // Paint top accent bar inside card edge
                let rect = resp.response.rect;
                let bar = Rect::from_min_size(
                    Pos2::new(rect.left() + 10.0, rect.top() + 1.0),
                    Vec2::new(rect.width() - 20.0, 2.0),
                );
                ui.painter().rect_filled(bar, 1.0, accent);
                ui.ctx().memory_mut(|m| {
                    m.data.insert_temp(card_id, resp.response.hovered());
                });
            }
        });
        ui.add_space(10.0);
    }
}

fn render_duplicate_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    section_card(
        ui,
        &pal,
        Some("Duplicate Project"),
        Some(pal.accent_primary),
        |ui| {
            ui.label("Source Project Folder:");
            ui.text_edit_singleline(&mut state.duplicate_source_input);
            ui.label("Destination Parent Folder:");
            ui.text_edit_singleline(&mut state.duplicate_dest_input);
            ui.label("New Project Name:");
            ui.text_edit_singleline(&mut state.duplicate_name_input);
            ui.add_space(6.0);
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
        },
    );
}

fn render_rename_project(ui: &mut Ui, session: &mut EngineSession, state: &mut EditorUiState) {
    let pal = state.palette();
    section_card(
        ui,
        &pal,
        Some("Rename Project"),
        Some(pal.accent_selection),
        |ui| {
            ui.label("Project Folder:");
            ui.text_edit_singleline(&mut state.rename_path_input);
            ui.label("New Name:");
            ui.text_edit_singleline(&mut state.rename_name_input);
            ui.add_space(6.0);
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
        },
    );
}

fn render_templates_overview(ui: &mut Ui, state: &mut EditorUiState) {
    let pal = state.palette();
    for tmpl in ProjectTemplateKind::all() {
        let accent = template_accent(*tmpl, &pal);
        section_card(ui, &pal, None, None, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tmpl.display_name()).strong().size(14.0));
                        status_pill(ui, "Template", accent, 26);
                    });
                    ui.label(RichText::new(tmpl.summary()).color(pal.text_secondary));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Use Template").clicked() {
                        state.wizard.template = *tmpl;
                        state.pm_section = ProjectManagerSection::NewGame;
                    }
                });
            });
        });
        ui.add_space(6.0);
    }
}
