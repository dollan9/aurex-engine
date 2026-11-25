#![forbid(unsafe_code)]

//! Native Aurex Model Context Protocol (MCP) Server (`aurex-mcp`).
//! Exposes every registered CommandEngine tool over JSON-RPC 2.0 (stdio default,
//! optional live editor IPC forwarding). Local-only access by default.

use aurex_commands::{CommandRequest, IpcClient, IpcServer};
use aurex_core::EngineResult;
use aurex_project::ProjectManager;
use aurex_session::EngineSession;
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "dorex-mcp", version, about = "Dorex Engine Native MCP Server")]
struct McpArgs {
    /// Optional project root to load at startup.
    #[arg(long)]
    project: Option<PathBuf>,

    /// Forward tool calls to an active Aurex Editor instance via local loopback IPC.
    #[arg(long)]
    ipc: bool,

    /// Run built-in protocol self-test and exit 0.
    #[arg(long)]
    self_test: bool,
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

fn handle_rpc(
    session: &mut EngineSession,
    use_ipc: bool,
    ipc_path: &PathBuf,
    req: JsonRpcRequest,
) -> Option<JsonRpcResponse> {
    let id = req.id?;
    match req.method.as_str() {
        "initialize" => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "dorex-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })),
            error: None,
        }),
        "tools/list" => {
            let tools: Vec<Value> = session
                .engine
                .registry
                .list()
                .into_iter()
                .map(|m| {
                    json!({
                        "name": m.id.0,
                        "description": m.description,
                        "inputSchema": m.input_schema,
                    })
                })
                .collect();
            Some(JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({ "tools": tools })),
                error: None,
            })
        }
        "tools/call" => {
            let name = req
                .params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let arguments = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let cmd_req = CommandRequest {
                command_id: name,
                params: arguments,
                dry_run: false,
                agent_id: Some("mcp-client".to_string()),
                transaction_id: None,
            };
            let cmd_resp = if use_ipc && ipc_path.exists() {
                match IpcClient::try_send(ipc_path, cmd_req) {
                    Ok(r) => r,
                    Err(e) => {
                        return Some(JsonRpcResponse {
                            jsonrpc: "2.0",
                            id,
                            result: None,
                            error: Some(json!({ "code": -32000, "message": e.to_string() })),
                        });
                    }
                }
            } else {
                session.execute(cmd_req)
            };

            let text_payload = serde_json::to_string_pretty(&cmd_resp).unwrap_or_default();
            Some(JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "content": [{ "type": "text", "text": text_payload }],
                    "isError": !cmd_resp.ok,
                    "structuredContent": cmd_resp,
                })),
                error: None,
            })
        }
        "resources/list" => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "resources": [
                    { "uri": "aurex://engine/commands", "name": "Command Registry", "mimeType": "application/json" },
                    { "uri": "aurex://engine/world", "name": "Active World Snapshot", "mimeType": "application/json" }
                ]
            })),
            error: None,
        }),
        "resources/read" => {
            let uri = req.params.get("uri").and_then(Value::as_str).unwrap_or("");
            let text = if uri == "aurex://engine/commands" {
                serde_json::to_string_pretty(&session.engine.registry.list()).unwrap_or_default()
            } else {
                session.context.sync_world_doc_from_ecs();
                serde_json::to_string_pretty(&session.context.world_doc).unwrap_or_default()
            };
            Some(JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }]
                })),
                error: None,
            })
        }
        _ => Some(JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(
                json!({ "code": -32601, "message": format!("Method not found: {}", req.method) }),
            ),
        }),
    }
}

fn run_mcp() -> EngineResult<()> {
    let args = McpArgs::parse();
    let mut session = EngineSession::new(ProjectManager::default_user_registry());
    if let Some(proj) = &args.project {
        session.context.open_project_at(proj)?;
    }
    let ipc_path = IpcServer::default_endpoint_path();

    if args.self_test {
        let init = handle_rpc(
            &mut session,
            false,
            &ipc_path,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "initialize".into(),
                params: json!({}),
            },
        );
        let list = handle_rpc(
            &mut session,
            false,
            &ipc_path,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(2)),
                method: "tools/list".into(),
                params: json!({}),
            },
        );
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({ "self_test": "ok", "init": init, "tools_list": list })
            )?
        );
        return Ok(());
    }

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(req) = serde_json::from_str::<JsonRpcRequest>(trimmed)
            && let Some(resp) = handle_rpc(&mut session, args.ipc, &ipc_path, req)
        {
            writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn main() {
    if let Err(err) = run_mcp() {
        eprintln!("dorex-mcp error: {err}");
        std::process::exit(1);
    }
}
