use super::*;
use aurex_core::EntityUuid;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("aurex-mcp-test-{}", EntityUuid::new()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rpc(
    session: &mut EngineSession,
    ipc_path: Option<&PathBuf>,
    method: &str,
    params: Value,
) -> Value {
    let response = handle_rpc(
        session,
        ipc_path,
        JsonRpcRequest {
            jsonrpc: Some("2.0".into()),
            id: Some(json!(1)),
            method: method.into(),
            params,
        },
    );
    json!(response)
}

fn read_world(session: &mut EngineSession, ipc_path: Option<&PathBuf>) -> Value {
    rpc(
        session,
        ipc_path,
        "resources/read",
        json!({ "uri": "aurex://engine/world" }),
    )
}

#[test]
fn ipc_errors_do_not_fall_back_to_the_headless_session() -> EngineResult<()> {
    let directory = TestDirectory::new()?;
    let endpoint = directory.0.join("ipc.json");
    let mut session = EngineSession::new(ProjectManager::new(directory.0.join("projects.json")));
    let status = json!({ "name": "engine.status" });

    assert_eq!(
        rpc(&mut session, None, "tools/call", status.clone())["result"]["isError"],
        false
    );
    assert!(read_world(&mut session, None)["result"].is_object());

    for malformed in [false, true] {
        if malformed {
            fs::write(&endpoint, "{")?;
        }
        let tool = rpc(&mut session, Some(&endpoint), "tools/call", status.clone());
        let world = read_world(&mut session, Some(&endpoint));
        for response in [tool, world] {
            assert_eq!(response["error"]["data"]["reason"], "TARGET_UNAVAILABLE");
            assert!(response.get("result").is_none());
        }
    }
    Ok(())
}

#[test]
fn ipc_world_read_sees_the_live_edit() -> EngineResult<()> {
    let directory = TestDirectory::new()?;
    let endpoint = directory.0.join("ipc.json");
    let server = IpcServer::bind_loopback(endpoint.clone())?;
    let project_dir = directory.0.clone();
    let worker = thread::spawn(move || {
        let mut editor = EngineSession::new(ProjectManager::new(project_dir.join("editor.json")));
        let created = editor.execute(command_request(
            "project.create",
            json!({
                "name": "Live Resource Test",
                "location": project_dir,
                "template": "empty_project",
                "starter_content": false
            }),
        ));
        assert!(created.ok, "{:?}", created.error);
        let deadline = Instant::now() + Duration::from_secs(5);
        for expected in ["entity.create", "world.inspect"] {
            let call = loop {
                if let Some(call) = server.try_recv() {
                    break call;
                }
                assert!(Instant::now() < deadline, "Missing IPC call: {expected}");
                thread::sleep(Duration::from_millis(2));
            };
            assert_eq!(call.request.command_id, expected);
            assert!(call.reply_tx.send(editor.execute(call.request)).is_ok());
        }
    });

    let mut session = EngineSession::new(ProjectManager::new(directory.0.join("headless.json")));
    let edit = rpc(
        &mut session,
        Some(&endpoint),
        "tools/call",
        json!({ "name": "entity.create", "arguments": { "name": "Live Cube" } }),
    );
    let snapshot = read_world(&mut session, Some(&endpoint));
    assert!(worker.join().is_ok());
    assert_eq!(edit["result"]["isError"], false, "{edit}");
    let world: Value = serde_json::from_str(
        snapshot["result"]["contents"][0]["text"]
            .as_str()
            .unwrap_or_default(),
    )?;
    assert_eq!(world["entities"][0]["name"], "Live Cube");
    assert_eq!(session.context.ecs_world.entity_count(), 0);
    Ok(())
}

#[test]
fn ipc_rejects_a_headless_project_flag_and_unknown_resource() {
    let args = McpArgs::try_parse_from(["dorex-mcp", "--ipc", "--project", "example"]);
    assert!(matches!(args, Err(e) if e.kind() == clap::error::ErrorKind::ArgumentConflict));

    let mut session = EngineSession::new(ProjectManager::new("unused.json"));
    let response = rpc(
        &mut session,
        None,
        "resources/read",
        json!({ "uri": "aurex://engine/missing" }),
    );
    assert_eq!(response["error"]["code"], -32002);
    assert!(response.get("result").is_none());
}

#[test]
fn initialize_negotiates_supported_protocol_versions() {
    let mut session = EngineSession::new(ProjectManager::new("test.json"));

    // Default current version
    let resp = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": "2024-11-05" }),
    );
    assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");
    assert!(resp["result"]["capabilities"]["tools"].is_object());
    assert_eq!(resp["result"]["serverInfo"]["name"], "dorex-mcp");
    assert!(resp.get("error").is_none());

    // Alternative supported version
    let resp_alt = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": "2024-10-07" }),
    );
    assert_eq!(resp_alt["result"]["protocolVersion"], "2024-10-07");
    assert!(resp_alt.get("error").is_none());

    // 'latest' negotiation alias
    let resp_latest = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": "latest" }),
    );
    assert_eq!(resp_latest["result"]["protocolVersion"], "2024-11-05");
    assert!(resp_latest.get("error").is_none());
}

#[test]
fn initialize_counter_offers_default_for_unknown_protocol_version() {
    let mut session = EngineSession::new(ProjectManager::new("test.json"));

    // Unknown past version string counter-offers DEFAULT_PROTOCOL_VERSION
    let resp = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": "2023-01-01" }),
    );
    assert!(resp.get("error").is_none());
    assert_eq!(resp["result"]["protocolVersion"], DEFAULT_PROTOCOL_VERSION);

    // Arbitrary unsupported future version string counter-offers DEFAULT_PROTOCOL_VERSION
    let resp_future = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": "9999-12-31" }),
    );
    assert!(resp_future.get("error").is_none());
    assert_eq!(
        resp_future["result"]["protocolVersion"],
        DEFAULT_PROTOCOL_VERSION
    );
}

#[test]
fn initialize_rejects_missing_or_invalid_protocol_version() {
    let mut session = EngineSession::new(ProjectManager::new("test.json"));

    // Missing protocolVersion in params
    let resp_missing = rpc(&mut session, None, "initialize", json!({}));
    assert_eq!(resp_missing["error"]["code"], -32602);
    assert_eq!(
        resp_missing["error"]["data"]["reason"],
        "MISSING_PROTOCOL_VERSION"
    );
    assert!(resp_missing.get("result").is_none());

    // Invalid type (integer)
    let resp_invalid = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": 42 }),
    );
    assert_eq!(resp_invalid["error"]["code"], -32602);
    assert_eq!(
        resp_invalid["error"]["data"]["reason"],
        "INVALID_PROTOCOL_VERSION_TYPE"
    );
    assert!(resp_invalid.get("result").is_none());

    // Invalid type (array is not part of initialize schema)
    let resp_array = rpc(
        &mut session,
        None,
        "initialize",
        json!({ "protocolVersion": ["2024-11-05"] }),
    );
    assert_eq!(resp_array["error"]["code"], -32602);
    assert_eq!(
        resp_array["error"]["data"]["reason"],
        "INVALID_PROTOCOL_VERSION_TYPE"
    );
    assert!(resp_array.get("result").is_none());
}

#[test]
fn mcp_tools_call_batch_execute_commits_and_rolls_back() -> EngineResult<()> {
    let directory = TestDirectory::new()?;
    let mut session = EngineSession::new(ProjectManager::new(directory.0.join("mcp-batch.json")));

    let created = session.execute(command_request(
        "project.create",
        json!({
            "name": "McpBatchGame",
            "location": directory.0,
            "template": "empty_project",
            "starter_content": false
        }),
    ));
    assert!(created.ok, "{:?}", created.error);

    // Call batch.execute over MCP tools/call (success case)
    let batch_success = rpc(
        &mut session,
        None,
        "tools/call",
        json!({
            "name": "batch.execute",
            "arguments": {
                "commands": [
                    { "command_id": "entity.create", "params": { "name": "McpBatchCubeA" } },
                    { "command_id": "entity.create", "params": { "name": "McpBatchCubeB" } }
                ]
            }
        }),
    );
    assert_eq!(batch_success["result"]["isError"], false);
    assert_eq!(
        batch_success["result"]["structuredContent"]["data"]["executed_count"],
        2
    );
    assert_eq!(session.context.ecs_world.entity_count(), 2);

    // Call batch.execute over MCP tools/call (failure & rollback case)
    let batch_failure = rpc(
        &mut session,
        None,
        "tools/call",
        json!({
            "name": "batch.execute",
            "arguments": {
                "commands": [
                    { "command_id": "entity.create", "params": { "name": "McpFailCube" } },
                    {
                        "command_id": "entity.transform",
                        "params": {
                            "entity_uuid": "00000000-0000-4000-8000-000000000099",
                            "position": [1.0, 2.0, 3.0]
                        }
                    }
                ]
            }
        }),
    );
    assert_eq!(batch_failure["result"]["isError"], true);
    let details = &batch_failure["result"]["structuredContent"]["error"]["details"];
    assert_eq!(details["reason"], "BATCH_EXECUTION_FAILED");
    assert_eq!(details["failed_index"], 1);
    assert_eq!(details["command_id"], "entity.transform");
    assert_eq!(details["rolled_back"], true);

    // Entity count remains 2 (McpFailCube was rolled back)
    assert_eq!(session.context.ecs_world.entity_count(), 2);
    Ok(())
}
