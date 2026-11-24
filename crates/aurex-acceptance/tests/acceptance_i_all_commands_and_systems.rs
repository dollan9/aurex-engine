#![forbid(unsafe_code)]

use aurex_commands::CommandRequest;
use aurex_core::{ErrorCode, FeatureStatus};
use aurex_editor_ui::{AurexEditorApp, WorkspaceKind};
use aurex_project::ProjectManager;
use aurex_session::EngineSession;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn acceptance_i_zero_unhandled_commands_full_crud_and_all_26_workspaces()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut session = EngineSession::new(pm.clone());

    let create = session.execute(CommandRequest {
        command_id: "project.create".into(),
        params: json!({
            "name": "AcceptanceIProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(create.ok);
    let project_path = create.data["project_root"]
        .as_str()
        .ok_or("missing project path")?
        .to_string();

    // Every single registered command must have a real handler (never UnsupportedOperation).
    let ids: Vec<String> = session
        .engine
        .registry
        .list()
        .into_iter()
        .map(|m| m.id.0.clone())
        .collect();
    assert_eq!(ids.len(), 60);

    for cmd_id in &ids {
        if cmd_id == "project.delete" {
            // Checked safely below on a dedicated project so active session files remain intact.
            continue;
        }
        let resp = session.execute(CommandRequest {
            command_id: cmd_id.clone(),
            params: json!({}),
            dry_run: true,
            agent_id: None,
            transaction_id: None,
        });
        if let Some(err) = &resp.error {
            assert_ne!(
                err.code,
                ErrorCode::UnsupportedOperation,
                "Command '{cmd_id}' returned UnsupportedOperation"
            );
        }
    }

    // Exercise the newly added / fixed commands end-to-end.
    let validate = session.execute(CommandRequest {
        command_id: "project.validate".into(),
        params: json!({ "path": project_path }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(validate.ok);
    assert_eq!(validate.data["valid"], json!(true));

    let e1 = session.execute(CommandRequest {
        command_id: "entity.create".into(),
        params: json!({ "name": "ParentObj", "position": [0.0, 1.0, 0.0], "primitive": "cube" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(e1.ok);
    let e1_id = e1.data["entity_uuid"]
        .as_str()
        .ok_or("missing e1 uuid")?
        .to_string();

    let dup = session.execute(CommandRequest {
        command_id: "entity.duplicate".into(),
        params: json!({ "entity_uuid": e1_id }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(dup.ok);
    let dup_id = dup.data["entity_uuid"]
        .as_str()
        .ok_or("missing dup uuid")?
        .to_string();

    let reparent = session.execute(CommandRequest {
        command_id: "entity.reparent".into(),
        params: json!({ "entity_uuid": dup_id, "parent_uuid": e1_id }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(reparent.ok);

    let add_comp = session.execute(CommandRequest {
        command_id: "entity.add_component".into(),
        params: json!({ "entity_uuid": dup_id, "type_id": "aurex.tag_extra" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    let _ = add_comp;

    let rem_comp = session.execute(CommandRequest {
        command_id: "entity.remove_component".into(),
        params: json!({ "entity_uuid": dup_id, "type_id": "aurex.mesh_renderer" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(rem_comp.ok);
    assert_eq!(rem_comp.data["removed"], json!(true));

    let prefab_create = session.execute(CommandRequest {
        command_id: "prefab.create".into(),
        params: json!({ "name": "CrateModule", "entity_uuid": e1_id }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(prefab_create.ok);
    let prefab_id = prefab_create.data["prefab_id"]
        .as_str()
        .ok_or("missing prefab id")?
        .to_string();

    let prefab_inst = session.execute(CommandRequest {
        command_id: "prefab.instantiate".into(),
        params: json!({ "prefab_id": prefab_id, "position": [5.0, 0.0, 5.0] }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(
        prefab_inst.ok,
        "prefab_inst failed: {:?}",
        prefab_inst.error
    );

    let snap = session.execute(CommandRequest {
        command_id: "save.snapshot".into(),
        params: json!({ "snapshot_id": "cp_i" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(snap.ok);

    let restore = session.execute(CommandRequest {
        command_id: "save.restore".into(),
        params: json!({ "snapshot_id": "cp_i" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(restore.ok, "restore failed: {:?}", restore.error);

    // Safe project deletion with explicit confirm check.
    let mut del_sess = EngineSession::new(pm.clone());
    let del_create = del_sess.execute(CommandRequest {
        command_id: "project.create".into(),
        params: json!({
            "name": "ToDeleteProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(del_create.ok);
    let del_path_str = del_create.data["project_root"]
        .as_str()
        .ok_or("missing delete project path")?
        .to_string();
    let del_path = std::path::PathBuf::from(&del_path_str);
    let del_denied = session.execute(CommandRequest {
        command_id: "project.delete".into(),
        params: json!({ "path": del_path_str, "confirm": false }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(!del_denied.ok);
    let del_ok = session.execute(CommandRequest {
        command_id: "project.delete".into(),
        params: json!({ "path": del_path_str, "confirm": true }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(del_ok.ok);
    assert!(!del_path.exists());

    // All 26 editor workspaces implemented cleanly without placeholder banners.
    let mut app = AurexEditorApp::new(pm, false);
    app.load_demo_showcase();
    let ctx = egui::Context::default();
    for ws in WorkspaceKind::all() {
        assert_eq!(ws.backend_status(), FeatureStatus::Implemented);
        app.focus_workspace(*ws);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
        assert!(!app.state.status_banner.contains("IN DEVELOPMENT"));
    }

    Ok(())
}
