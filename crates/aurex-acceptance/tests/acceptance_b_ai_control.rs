#![forbid(unsafe_code)]

use aurex_acceptance::cmd;
use aurex_commands::{IpcClient, IpcServer};
use aurex_editor_ui::AurexEditorApp;
use aurex_project::ProjectManager;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn acceptance_b_ai_mcp_controls_live_editor_via_ipc() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let reg_path = dir.path().join("projects.json");
    let ipc_path = dir.path().join("ipc.json");

    let mut app = AurexEditorApp::new(ProjectManager::new(&reg_path), false);
    app.ipc_server = Some(IpcServer::bind_loopback(ipc_path.clone())?);

    let create_proj = app.session.execute(cmd(
        "project.create",
        json!({
            "name": "AiControlledWorld",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
    ));
    assert!(create_proj.ok, "{:?}", create_proj.error);
    app.state.show_project_manager = false;

    let ctx = egui::Context::default();
    let ipc_client_path = ipc_path.clone();

    let handle = std::thread::spawn(move || -> Result<String, String> {
        let spawn = IpcClient::try_send(
            &ipc_client_path,
            cmd(
                "entity.create",
                json!({ "name": "AgentSpawnedCube", "position": [1.0, 2.0, 3.0], "primitive": "cube" }),
            ),
        )
        .map_err(|e| e.to_string())?;
        if !spawn.ok {
            return Err(format!("entity.create failed: {:?}", spawn.error));
        }
        let entity_uuid = spawn
            .data
            .get("entity_uuid")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "missing entity_uuid".to_string())?
            .to_string();

        let tf = IpcClient::try_send(
            &ipc_client_path,
            cmd(
                "entity.transform",
                json!({ "entity_uuid": entity_uuid, "position": [4.0, 5.0, 6.0] }),
            ),
        )
        .map_err(|e| e.to_string())?;
        if !tf.ok {
            return Err("entity.transform failed".to_string());
        }

        let bp = IpcClient::try_send(
            &ipc_client_path,
            cmd("blueprint.create", json!({ "name": "AgentLogic" })),
        )
        .map_err(|e| e.to_string())?;
        if !bp.ok {
            return Err("blueprint.create failed".to_string());
        }

        let sel = IpcClient::try_send(
            &ipc_client_path,
            cmd("editor.select", json!({ "entity_uuids": [entity_uuid] })),
        )
        .map_err(|e| e.to_string())?;
        if !sel.ok {
            return Err("editor.select failed".to_string());
        }
        Ok(entity_uuid)
    });

    while !handle.is_finished() {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let spawned_uuid = handle.join().map_err(|_| "client thread panicked")??;
    // Drain any final IPC messages into UI frame.
    let mut final_out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    final_out.textures_delta.clear();

    assert_eq!(app.session.context.ecs_world.entity_count(), 1);
    assert_eq!(
        app.session.context.selected_entities,
        vec![aurex_core::EntityUuid::parse(&spawned_uuid)?]
    );
    assert!(
        app.session
            .simulation
            .blueprints
            .contains_key("blueprints/agentlogic.aurex_bp.json")
    );
    assert!(app.session.context.audit_log.entries.len() >= 4);

    Ok(())
}
