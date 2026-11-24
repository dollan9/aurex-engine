#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use aurex_editor_ui::{AurexEditorApp, EditorThemeMode, ProjectManagerSection, WorkspaceKind};
use aurex_project::ProjectManager;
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
        app.state.outliner_selected = Some(id);
    }

    for ws in WorkspaceKind::all() {
        assert_eq!(ws.backend_status(), aurex_core::FeatureStatus::Implemented);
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
