#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, FeatureStatus};
use aurex_editor_ui::ui_kit::lerp_color;
use aurex_editor_ui::{
    AurexEditorApp, AurexPalette, EditorThemeMode, ProjectManagerSection, WorkspaceKind,
    format_fps_readout, mcp_status_display, sync_selection_to_session, wcag_contrast_ratio,
};
use aurex_profiler::FrameMetricsSummary;
use aurex_project::ProjectManager;
use aurex_rendering::RenderStats;
use egui::Color32;
use tempfile::tempdir;

#[test]
fn editor_ui_renders_project_manager_and_all_26_workspaces_without_panic()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    assert!(app.syntax_highlighter_ready());

    let ctx = egui::Context::default();
    // 1. Render Project Manager
    app.state.pm_section = ProjectManagerSection::NewGame;
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();

    // 2. Open a real project via CommandEngine and switch through every workspace
    let resp = app.session.execute(aurex_commands::CommandRequest {
        command_id: "project.create".into(),
        params: serde_json::json!({
            "name": "EditorTestProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(resp.ok);
    app.state.show_project_manager = false;

    let spawn = app.session.execute(aurex_commands::CommandRequest {
        command_id: "entity.create".into(),
        params: serde_json::json!({ "name": "TestCube", "primitive": "cube" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(spawn.ok);
    if let Some(s) = spawn.data.get("entity_uuid").and_then(|v| v.as_str())
        && let Ok(id) = EntityUuid::parse(s)
    {
        app.state.set_single_selection(Some(id));
    }

    for ws in WorkspaceKind::all() {
        assert!(matches!(
            ws.backend_status(),
            FeatureStatus::Implemented | FeatureStatus::InDevelopment
        ));
        app.state.active_workspace = *ws;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }

    // 3. Verify theme toggle works cleanly
    app.state.theme_mode = EditorThemeMode::StudioLight;
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();
    Ok(())
}

#[test]
fn workspace_backend_status_honestly_distinguishes_implemented_and_in_development() {
    let implemented: Vec<WorkspaceKind> = WorkspaceKind::all()
        .iter()
        .copied()
        .filter(|ws| ws.backend_status() == FeatureStatus::Implemented)
        .collect();
    let in_dev: Vec<WorkspaceKind> = WorkspaceKind::all()
        .iter()
        .copied()
        .filter(|ws| ws.backend_status() == FeatureStatus::InDevelopment)
        .collect();

    assert_eq!(
        implemented,
        vec![
            WorkspaceKind::World,
            WorkspaceKind::Assets,
            WorkspaceKind::NpcEngine,
            WorkspaceKind::WorldObserver,
        ]
    );
    assert_eq!(in_dev.len(), 22);
    assert_eq!(
        WorkspaceKind::ScriptEditor.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::Gameplay.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::WorldGenerator.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::Plugins.backend_status(),
        FeatureStatus::InDevelopment
    );
}

#[test]
fn fps_readout_and_mcp_status_reflect_real_state() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);

    // Zero samples -> honest placeholder, never fabricated "60 FPS"
    let empty_sum = app.session.context.profiler.summarize();
    assert_eq!(empty_sum.sample_count, 0);
    assert_eq!(format_fps_readout(&empty_sum), "-- FPS");
    assert_eq!(
        format_fps_readout(&FrameMetricsSummary::default()),
        "-- FPS"
    );

    // Recording real RenderStats + frame timing populates profiler accurately
    let stats = RenderStats {
        draw_calls: 14,
        triangles: 6400,
        uploaded_bytes: 1024,
        culled_objects: 2,
        instanced_batches: 4,
        instances_drawn: 18,
    };
    app.record_frame_timing(16.0, 4.5, Some(&stats));
    let latest = app.session.context.profiler.latest_frame();
    assert!(latest.is_some());
    if let Some(sample) = latest {
        assert!((sample.frame_ms - 16.0).abs() < 0.01);
        assert!((sample.render_ms - 4.5).abs() < 0.01);
        assert_eq!(sample.draw_calls, 14);
        assert_eq!(sample.triangles, 6400);
    }
    let real_sum = app.session.context.profiler.summarize();
    assert_eq!(real_sum.sample_count, 1);
    assert_eq!(format_fps_readout(&real_sum), "62 FPS (16.0 ms)");

    // MCP status reflects actual IPC server state
    assert!(!app.state.mcp_ipc_active);
    let pal = AurexPalette::industrial_dark();
    let (off_lbl, off_col, _) = mcp_status_display(false, &pal);
    assert_eq!(off_lbl, "MCP Offline");
    assert_eq!(off_col, pal.text_muted);

    let (on_lbl, on_col, _) = mcp_status_display(true, &pal);
    assert_eq!(on_lbl, "MCP Ready");
    assert_eq!(on_col, pal.success);
    Ok(())
}

#[test]
fn selection_syncs_bidirectionally_between_ui_and_session() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    app.state.show_project_manager = false;

    let id_a = app.session.context.ecs_world.spawn_named(
        "EntityA",
        aurex_ecs::Transform3D::from_translation(0.0, 0.0, 0.0),
    );
    let id_b = app.session.context.ecs_world.spawn_named(
        "EntityB",
        aurex_ecs::Transform3D::from_translation(2.0, 0.0, 0.0),
    );

    // UI single selection -> session.context.selected_entities
    app.state.set_single_selection(Some(id_a));
    sync_selection_to_session(&app.state, &mut app.session);
    assert_eq!(app.session.context.selected_entities, vec![id_a]);

    // UI multi-selection -> session.context.selected_entities contains both
    app.state.toggle_multi_selection(id_b);
    sync_selection_to_session(&app.state, &mut app.session);
    assert_eq!(app.session.context.selected_entities.len(), 2);
    assert!(app.session.context.selected_entities.contains(&id_a));
    assert!(app.session.context.selected_entities.contains(&id_b));

    // Render one frame to lock in synced selection
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();

    // External IPC/command selection change -> propagates back to UI outliner_selected
    app.session.context.selected_entities = vec![id_b];
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();
    assert_eq!(app.state.outliner_selected, Some(id_b));
    assert_eq!(app.session.context.selected_entities, vec![id_b]);
    Ok(())
}

#[test]
fn theme_apply_and_project_registry_avoid_per_frame_churn() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    app.state.show_project_manager = true;
    app.state.pm_section = ProjectManagerSection::RecentProjects;

    // 1. Style caching in theme.rs
    let ctx = egui::Context::default();
    let dark = AurexPalette::industrial_dark();
    let light = AurexPalette::studio_light();
    assert!(dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(!dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(!dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.0));
    assert!(!light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.0));
    assert!(light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.25));
    assert!(!light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.25));

    // 2. Project registry disk-read caching across consecutive frames
    let pm_ctx = egui::Context::default();
    for _ in 0..5 {
        let mut out = pm_ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }
    assert_eq!(app.state.pm_registry_loads, 1);

    app.state.invalidate_project_registry_cache();
    for _ in 0..3 {
        let mut out = pm_ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }
    assert_eq!(app.state.pm_registry_loads, 2);
    Ok(())
}

#[test]
fn wcag_aa_contrast_passes_for_primary_buttons_and_muted_text() {
    let dark = AurexPalette::industrial_dark();
    for bg in [
        dark.primary_fill,
        dark.accent_hover,
        dark.accent_pressed,
        lerp_color(dark.primary_fill, Color32::WHITE, 0.05),
        lerp_color(dark.accent_hover, Color32::WHITE, 0.05),
        lerp_color(dark.accent_pressed, Color32::BLACK, 0.16),
    ] {
        let ratio = wcag_contrast_ratio(dark.on_accent, bg);
        assert!(
            ratio >= 4.5,
            "Dark primary button contrast too low ({ratio:.2}:1) for bg={bg:?}"
        );
    }
    for surface in [
        dark.bg,
        dark.input_bg,
        dark.sidebar,
        dark.panel,
        dark.surface_elevated,
    ] {
        let ratio = wcag_contrast_ratio(dark.text_muted, surface);
        assert!(
            ratio >= 4.5,
            "Dark text_muted contrast too low ({ratio:.2}:1) on surface={surface:?}"
        );
    }

    let light = AurexPalette::studio_light();
    for bg in [
        light.primary_fill,
        light.accent_hover,
        light.accent_pressed,
        lerp_color(light.primary_fill, Color32::WHITE, 0.05),
        lerp_color(light.accent_hover, Color32::WHITE, 0.05),
    ] {
        let ratio = wcag_contrast_ratio(light.on_accent, bg);
        assert!(
            ratio >= 4.5,
            "Light primary button contrast too low ({ratio:.2}:1) for bg={bg:?}"
        );
    }
    for surface in [light.bg, light.sidebar, light.panel, light.surface_elevated] {
        let ratio = wcag_contrast_ratio(light.text_muted, surface);
        assert!(
            ratio >= 4.5,
            "Light text_muted contrast too low ({ratio:.2}:1) on surface={surface:?}"
        );
    }
}

#[test]
fn idle_editor_does_not_request_continuous_redraw_until_active_sim_or_pie()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);

    // Startup on Project Manager boots paused and idle
    assert!(app.state.show_project_manager);
    assert!(app.session.simulation.living_world.clock.paused);
    assert!(!app.needs_continuous_redraw());

    // Idle Edit mode (outside Project Manager) remains idle
    app.state.show_project_manager = false;
    assert!(!app.needs_continuous_redraw());

    // Unpausing simulation while on Project Manager must still suppress continuous redraws
    app.state.show_project_manager = true;
    app.session.simulation.living_world.clock.paused = false;
    assert!(!app.needs_continuous_redraw());

    // Returning to Edit mode with unpaused simulation requests continuous redraws
    app.state.show_project_manager = false;
    assert!(app.needs_continuous_redraw());

    // Re-pausing simulation returns Edit mode to idle
    app.session.simulation.living_world.clock.paused = true;
    assert!(!app.needs_continuous_redraw());

    // Starting PIE in Edit mode requests continuous redraws, even when simulation clock is paused
    let create = app.session.execute(aurex_commands::CommandRequest {
        command_id: "project.create".into(),
        params: serde_json::json!({
            "name": "RedrawRegressionProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(create.ok, "project.create failed: {:?}", create.error);
    assert!(!app.needs_continuous_redraw());

    let play = app.session.execute(aurex_commands::CommandRequest {
        command_id: "game.play".into(),
        params: serde_json::json!({}),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(play.ok, "game.play failed: {:?}", play.error);
    assert!(app.session.context.pie_session.is_some());
    assert!(app.needs_continuous_redraw());

    // Project Manager suppresses continuous redraws even if PIE is active
    app.state.show_project_manager = true;
    assert!(!app.needs_continuous_redraw());
    app.state.show_project_manager = false;
    assert!(app.needs_continuous_redraw());

    // Stopping PIE returns Edit mode to idle
    let stop = app.session.execute(aurex_commands::CommandRequest {
        command_id: "game.stop".into(),
        params: serde_json::json!({}),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(stop.ok, "game.stop failed: {:?}", stop.error);
    assert!(app.session.context.pie_session.is_none());
    assert!(!app.needs_continuous_redraw());

    Ok(())
}
