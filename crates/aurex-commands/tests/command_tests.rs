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
