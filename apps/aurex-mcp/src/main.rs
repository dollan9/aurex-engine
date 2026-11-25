#![forbid(unsafe_code)]

//! Native Aurex Model Context Protocol (MCP) Server (`aurex-mcp`).
//! Exposes every registered CommandEngine tool over JSON-RPC 2.0 (stdio default,
//! optional live editor IPC forwarding). Local-only access by default.

use aurex_commands::{CommandRequest, CommandResponse, IpcClient, IpcServer};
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
    /// Project root to load in headless mode.
    #[arg(long)]
    project: Option<PathBuf>,

    /// Require the live editor for tool calls and world snapshots.
    #[arg(long, conflicts_with = "project")]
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

impl JsonRpcResponse {
    fn failure(id: Value, error: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Supported Model Context Protocol (MCP) versions in order of preference.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2024-10-07"];

/// Default protocol version used for negotiation counter-offers.
pub const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

/// Negotiate an MCP protocol version from client initialization parameters.
///
/// According to the MCP lifecycle specification:
/// - If the client requests a supported version, that version is accepted.
/// - If the client requests an unknown version string, the server counter-offers with `DEFAULT_PROTOCOL_VERSION`.
/// - If the `protocolVersion` parameter is missing or not a string, a JSON-RPC error payload (`code: -32602`) is returned.
pub fn negotiate_protocol_version(params: &Value) -> Result<&'static str, Value> {
    let req_version = params.get("protocolVersion");
    match req_version {
        Some(Value::String(s)) => {
            if s == "latest" {
                return Ok(DEFAULT_PROTOCOL_VERSION);
            }
            if let Some(&matched) = SUPPORTED_PROTOCOL_VERSIONS.iter().find(|&&v| v == s) {
                Ok(matched)
            } else {
                // MCP lifecycle specification: counter-offer a supported version when the client's requested version is unsupported.
                Ok(DEFAULT_PROTOCOL_VERSION)
            }
        }
        Some(_) => Err(json!({
            "code": -32602,
            "message": "Invalid 'protocolVersion' parameter: expected a string",
            "data": {
                "reason": "INVALID_PROTOCOL_VERSION_TYPE"
            }
        })),
        None => Err(json!({
            "code": -32602,
            "message": "Missing required 'protocolVersion' parameter in initialize request",
            "data": {
                "reason": "MISSING_PROTOCOL_VERSION",
                "supported": SUPPORTED_PROTOCOL_VERSIONS,
            }
        })),
    }
}

fn command_request(command_id: &str, params: Value) -> CommandRequest {
    CommandRequest {
        command_id: command_id.to_owned(),
        params,
        dry_run: false,
        agent_id: Some("mcp-client".to_owned()),
        transaction_id: None,
    }
}

fn send_live(ipc_path: &PathBuf, request: CommandRequest) -> Result<CommandResponse, Value> {
    IpcClient::try_send(ipc_path, request).map_err(|err| {
        json!({
            "code": -32000,
            "message": format!("Live editor IPC failed: {err}"),
            "data": { "reason": "TARGET_UNAVAILABLE" }
        })
    })
}

fn read_live_world(ipc_path: &PathBuf) -> Result<String, Value> {
    let response = send_live(ipc_path, command_request("world.inspect", json!({})))?;
    if !response.ok {
        return Err(json!({
            "code": -32000,
            "message": "Live editor could not read the world snapshot",
            "data": response.error
        }));
    }
    let world = response
        .data
        .get("world")
        .filter(|value| value.is_object())
        .ok_or_else(|| {
            json!({
                "code": -32603,
                "message": "Live editor returned an invalid world snapshot"
            })
        })?;
    serde_json::to_string_pretty(world).map_err(|err| {
        json!({
            "code": -32603,
            "message": format!("Could not serialize the live world snapshot: {err}")
        })
    })
}

fn handle_rpc(
    session: &mut EngineSession,
    ipc_path: Option<&PathBuf>,
    req: JsonRpcRequest,
) -> Option<JsonRpcResponse> {
    let id = req.id?;
    match req.method.as_str() {
        "initialize" => {
            let negotiated_version = match negotiate_protocol_version(&req.params) {
                Ok(version) => version,
                Err(error) => return Some(JsonRpcResponse::failure(id, error)),
            };
            Some(JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "protocolVersion": negotiated_version,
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
            })
        }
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
            let name = req.params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let cmd_req = command_request(name, arguments);
            let cmd_resp = if let Some(ipc_path) = ipc_path {
                match send_live(ipc_path, cmd_req) {
                    Ok(r) => r,
                    Err(error) => return Some(JsonRpcResponse::failure(id, error)),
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
            let text = match uri {
                "aurex://engine/commands" => {
                    serde_json::to_string_pretty(&session.engine.registry.list())
                        .unwrap_or_default()
                }
                "aurex://engine/world" => {
                    if let Some(ipc_path) = ipc_path {
                        match read_live_world(ipc_path) {
                            Ok(text) => text,
                            Err(error) => return Some(JsonRpcResponse::failure(id, error)),
                        }
                    } else {
                        session.context.sync_world_doc_from_ecs();
                        serde_json::to_string_pretty(&session.context.world_doc).unwrap_or_default()
                    }
                }
                _ => {
                    return Some(JsonRpcResponse::failure(
                        id,
                        json!({
                            "code": -32002,
                            "message": "Resource not found",
                            "data": { "uri": uri }
                        }),
                    ));
                }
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
    let ipc_path = args.ipc.then(IpcServer::default_endpoint_path);

    if args.self_test {
        let init = handle_rpc(
            &mut session,
            None,
            JsonRpcRequest {
                jsonrpc: Some("2.0".into()),
                id: Some(json!(1)),
                method: "initialize".into(),
                params: json!({ "protocolVersion": DEFAULT_PROTOCOL_VERSION }),
            },
        );
        let list = handle_rpc(
            &mut session,
            None,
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
            && let Some(resp) = handle_rpc(&mut session, ipc_path.as_ref(), req)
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

#[cfg(test)]
mod tests;
