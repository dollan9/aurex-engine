#![forbid(unsafe_code)]

use aurex_commands::{CommandContext, CommandEngine, CommandRequest, IpcClient, IpcServer};
use aurex_project::ProjectManager;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn command_engine_executes_dry_run_transactions_undo_and_ipc() {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut ctx = CommandContext::new(pm);
    let mut engine = CommandEngine::new();
    assert!(engine.registry.count() >= 35);

    let create_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "project.create".to_string(),
            params: json!({
                "name": "CommandTestGame",
                "location": dir.path(),
                "template": "empty_project",
                "starter_content": false
            }),
            dry_run: false,
            agent_id: Some("test-agent".to_string()),
            transaction_id: None,
        },
        None,
    );
    assert!(create_resp.ok, "{:?}", create_resp.error);

    let dry = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "entity.create".to_string(),
            params: json!({"name": "ShouldNotSpawn"}),
            dry_run: true,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(dry.ok);
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    let tx = engine.begin_transaction(&mut ctx);
    let spawn = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "entity.create".to_string(),
            params: json!({"name": "TxCube", "primitive": "cube"}),
            dry_run: false,
            agent_id: None,
            transaction_id: Some(tx),
        },
        None,
    );
    assert!(spawn.ok);
    assert_eq!(ctx.ecs_world.entity_count(), 1);
    assert!(engine.rollback_transaction(&mut ctx, tx).is_ok());
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    // Verify IPC server roundtrip
    let ipc_file = dir.path().join("ipc.json");
    let server = match IpcServer::bind_loopback(ipc_file.clone()) {
        Ok(s) => s,
        Err(e) => unreachable!("{e}"),
    };

    let client_handle = std::thread::spawn(move || {
        IpcClient::try_send(
            &ipc_file,
            CommandRequest {
                command_id: "engine.status".to_string(),
                params: json!({}),
                dry_run: false,
                agent_id: Some("cli-client".to_string()),
                transaction_id: None,
            },
        )
    });

    let mut handled = false;
    for _ in 0..100 {
        if let Some(call) = server.try_recv() {
            let resp = engine.execute(&mut ctx, call.request, None);
            let _ = call.reply_tx.send(resp);
            handled = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(handled);
    let client_res = match client_handle.join() {
        Ok(Ok(r)) => r,
        other => unreachable!("ipc client failed: {other:?}"),
    };
    assert!(client_res.ok);
    assert_eq!(client_res.data["project_loaded"], json!(true));
}

#[test]
fn batch_execute_commits_multi_step_edits_atomically_with_single_entry_undo() {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut ctx = CommandContext::new(pm);
    let mut engine = CommandEngine::new();

    let create_proj = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "project.create".to_string(),
            params: json!({
                "name": "BatchCommitTestGame",
                "location": dir.path(),
                "template": "empty_project",
                "starter_content": false
            }),
            dry_run: false,
            agent_id: Some("test-agent".to_string()),
            transaction_id: None,
        },
        None,
    );
    assert!(create_proj.ok, "{:?}", create_proj.error);
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    let batch_req = CommandRequest {
        command_id: "batch.execute".to_string(),
        params: json!({
            "commands": [
                {
                    "command_id": "entity.create",
                    "params": { "name": "BatchCube1", "position": [0.0, 1.0, 0.0], "primitive": "cube" }
                },
                {
                    "command_id": "entity.create",
                    "params": { "name": "BatchSphere2", "position": [3.0, 1.0, 0.0], "primitive": "sphere" }
                },
                {
                    "command_id": "entity.create",
                    "params": { "name": "BatchCylinder3", "position": [6.0, 1.0, 0.0], "primitive": "cylinder" }
                }
            ]
        }),
        dry_run: false,
        agent_id: Some("ai-batch-agent".to_string()),
        transaction_id: None,
    };

    let batch_resp = engine.execute(&mut ctx, batch_req, None);
    assert!(batch_resp.ok, "{:?}", batch_resp.error);
    assert_eq!(batch_resp.data["executed_count"], 3);
    assert!(batch_resp.data["transaction_id"].is_string());
    assert_eq!(batch_resp.data["results"].as_array().map(Vec::len), Some(3));
    assert!(batch_resp.undo_token.is_some());
    assert_eq!(ctx.ecs_world.entity_count(), 3);

    // Verify single-entry undo: ONE undo call rolls back all 3 entities
    let undo_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.undo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(undo_resp.ok, "{:?}", undo_resp.error);
    assert_eq!(undo_resp.data["undone"], true);
    assert_eq!(undo_resp.data["label"], "batch.execute");
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    // Verify redo: ONE redo call restores all 3 entities
    let redo_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.redo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(redo_resp.ok, "{:?}", redo_resp.error);
    assert_eq!(redo_resp.data["redone"], true);
    assert_eq!(redo_resp.data["label"], "batch.execute");
    assert_eq!(ctx.ecs_world.entity_count(), 3);
}

#[test]
fn batch_execute_rolls_back_cleanly_on_mid_batch_failure() {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut ctx = CommandContext::new(pm);
    let mut engine = CommandEngine::new();

    let create_proj = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "project.create".to_string(),
            params: json!({
                "name": "BatchRollbackTestGame",
                "location": dir.path(),
                "template": "empty_project",
                "starter_content": false
            }),
            dry_run: false,
            agent_id: Some("test-agent".to_string()),
            transaction_id: None,
        },
        None,
    );
    assert!(create_proj.ok, "{:?}", create_proj.error);
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    let initial_undo_len = ctx.undo_stack.undo_len();

    // Execute batch where command 0 succeeds, command 1 fails, command 2 is never reached
    let batch_req = CommandRequest {
        command_id: "batch.execute".to_string(),
        params: json!({
            "commands": [
                {
                    "command_id": "entity.create",
                    "params": { "name": "RollbackCube", "position": [0.0, 0.0, 0.0], "primitive": "cube" }
                },
                {
                    // Command 1: Fails because entity UUID does not exist
                    "command_id": "entity.transform",
                    "params": {
                        "entity_uuid": "00000000-0000-4000-8000-000000000099",
                        "position": [10.0, 10.0, 10.0]
                    }
                },
                {
                    "command_id": "entity.create",
                    "params": { "name": "ShouldNeverBeCreated", "position": [5.0, 0.0, 0.0], "primitive": "cube" }
                }
            ]
        }),
        dry_run: false,
        agent_id: Some("ai-batch-agent".to_string()),
        transaction_id: None,
    };

    let batch_resp = engine.execute(&mut ctx, batch_req, None);
    assert!(!batch_resp.ok);
    assert_eq!(batch_resp.data["rolled_back"], true);
    assert_eq!(batch_resp.data["executed_count"], 1);

    // Verify structured error details indicating failing command index and ID
    let err = match &batch_resp.error {
        Some(e) => e,
        None => unreachable!("Expected error info on batch failure"),
    };
    let details = match &err.details {
        Some(d) => d,
        None => unreachable!("Expected structured details"),
    };
    assert_eq!(details["reason"], "BATCH_EXECUTION_FAILED");
    assert_eq!(details["failed_index"], 1);
    assert_eq!(details["command_id"], "entity.transform");
    assert_eq!(details["rolled_back"], true);
    assert!(details["transaction_id"].is_string());

    // Verify complete state rollback: entity count is 0
    assert_eq!(ctx.ecs_world.entity_count(), 0);

    // Verify undo stack was not contaminated by the failed batch
    assert_eq!(ctx.undo_stack.undo_len(), initial_undo_len);
}

#[test]
fn incremental_undo_in_place_without_rebuilding_world() {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut ctx = CommandContext::new(pm);
    let mut engine = CommandEngine::new();

    // 1. Create project
    let create_proj = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "project.create".to_string(),
            params: json!({
                "name": "UndoTestGame",
                "location": dir.path(),
                "template": "empty_project",
                "starter_content": false
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(create_proj.ok, "{:?}", create_proj.error);

    // 2. Spawn entity
    let create_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "entity.create".to_string(),
            params: json!({"name": "TestCube", "primitive": "cube"}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(create_resp.ok, "{:?}", create_resp.error);
    let entity_uuid = match create_resp.data["entity_uuid"].as_str() {
        Some(s) => s.to_string(),
        None => unreachable!("Expected entity_uuid string"),
    };
    assert_eq!(ctx.ecs_world.entity_count(), 1);
    assert_eq!(ctx.undo_stack.undo_len(), 1);

    // 3. Transform entity
    let transform_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "entity.transform".to_string(),
            params: json!({
                "entity_uuid": entity_uuid,
                "position": [10.0, 20.0, 30.0]
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(transform_resp.ok, "{:?}", transform_resp.error);
    assert_eq!(ctx.undo_stack.undo_len(), 2);
    assert!(ctx.undo_stack.total_stored_entity_deltas() >= 2);

    // 4. Undo transform in-place
    let undo1 = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.undo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(undo1.ok, "{:?}", undo1.error);
    assert_eq!(undo1.data["undone"], true);
    assert_eq!(undo1.data["label"], "entity.transform");
    assert_eq!(ctx.ecs_world.entity_count(), 1);
    let ent_after_undo = match ctx
        .world_doc
        .entities
        .iter()
        .find(|e| e.uuid.to_string() == entity_uuid)
    {
        Some(e) => e,
        None => unreachable!("Entity must exist in world_doc"),
    };
    assert_eq!(ent_after_undo.transform.position, [0.0, 0.0, 0.0]);

    // 5. Undo create in-place
    let undo2 = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.undo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(undo2.ok, "{:?}", undo2.error);
    assert_eq!(undo2.data["undone"], true);
    assert_eq!(undo2.data["label"], "entity.create");
    assert_eq!(ctx.ecs_world.entity_count(), 0);
    assert_eq!(ctx.world_doc.entities.len(), 0);

    // 6. Redo create in-place
    let redo1 = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.redo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(redo1.ok, "{:?}", redo1.error);
    assert_eq!(redo1.data["redone"], true);
    assert_eq!(redo1.data["label"], "entity.create");
    assert_eq!(ctx.ecs_world.entity_count(), 1);

    // 7. Redo transform in-place
    let redo2 = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.redo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(redo2.ok, "{:?}", redo2.error);
    assert_eq!(redo2.data["redone"], true);
    assert_eq!(redo2.data["label"], "entity.transform");
    let ent_after_redo = match ctx
        .world_doc
        .entities
        .iter()
        .find(|e| e.uuid.to_string() == entity_uuid)
    {
        Some(e) => e,
        None => unreachable!("Entity must exist in world_doc"),
    };
    assert_eq!(ent_after_redo.transform.position, [10.0, 20.0, 30.0]);
}

#[test]
fn batch_execute_atomic_single_entry_delta_undo_and_redo_with_mutations() {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut ctx = CommandContext::new(pm);
    let mut engine = CommandEngine::new();

    let _ = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "project.create".to_string(),
            params: json!({
                "name": "BatchDeltaTestGame",
                "location": dir.path(),
                "template": "empty_project",
                "starter_content": false
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );

    // Pre-create entity 1
    let ent1 = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "entity.create".to_string(),
            params: json!({"name": "PreEntity", "primitive": "cube"}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    let pre_uuid = match ent1.data["entity_uuid"].as_str() {
        Some(s) => s.to_string(),
        None => unreachable!("Expected entity_uuid string"),
    };
    assert_eq!(ctx.ecs_world.entity_count(), 1);

    // Execute batch: create new entity, modify existing entity, then delete nothing or modify again
    let batch_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "batch.execute".to_string(),
            params: json!({
                "commands": [
                    {
                        "command_id": "entity.create",
                        "params": {"name": "BatchNewEntity", "primitive": "sphere"}
                    },
                    {
                        "command_id": "entity.transform",
                        "params": {"entity_uuid": pre_uuid, "position": [5.0, 0.0, 5.0]}
                    }
                ]
            }),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(batch_resp.ok, "{:?}", batch_resp.error);
    assert_eq!(ctx.ecs_world.entity_count(), 2);

    // Verify batch created only ONE undo entry
    let undo_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.undo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(undo_resp.ok, "{:?}", undo_resp.error);
    assert_eq!(undo_resp.data["undone"], true);
    assert_eq!(undo_resp.data["label"], "batch.execute");

    // Single undo must have restored entity count to 1 and reverted pre_uuid position to [0,0,0]
    assert_eq!(ctx.ecs_world.entity_count(), 1);
    let reverted_pre = match ctx
        .world_doc
        .entities
        .iter()
        .find(|e| e.uuid.to_string() == pre_uuid)
    {
        Some(e) => e,
        None => unreachable!("PreEntity must exist in world_doc"),
    };
    assert_eq!(reverted_pre.transform.position, [0.0, 0.0, 0.0]);

    // Redo should restore entity count to 2 and new position to [5,0,5]
    let redo_resp = engine.execute(
        &mut ctx,
        CommandRequest {
            command_id: "editor.redo".to_string(),
            params: json!({}),
            dry_run: false,
            agent_id: None,
            transaction_id: None,
        },
        None,
    );
    assert!(redo_resp.ok, "{:?}", redo_resp.error);
    assert_eq!(redo_resp.data["redone"], true);
    assert_eq!(redo_resp.data["label"], "batch.execute");
    assert_eq!(ctx.ecs_world.entity_count(), 2);
    let redone_pre = match ctx
        .world_doc
        .entities
        .iter()
        .find(|e| e.uuid.to_string() == pre_uuid)
    {
        Some(e) => e,
        None => unreachable!("PreEntity must exist in world_doc after redo"),
    };
    assert_eq!(redone_pre.transform.position, [5.0, 0.0, 5.0]);
}
