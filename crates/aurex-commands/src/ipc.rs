#![forbid(unsafe_code)]

use crate::engine::{CommandRequest, CommandResponse};
use aurex_core::{EngineError, EngineResult, ErrorCode};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEndpointInfo {
    pub addr: String,
    pub auth_token: String,
    pub pid: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct IpcEnvelope {
    token: String,
    request: CommandRequest,
}

pub struct PendingIpcCall {
    pub request: CommandRequest,
    pub reply_tx: Sender<CommandResponse>,
}

/// Loopback-only authenticated TCP JSON-line server hosted by the live Editor so
/// external `aurex` CLI and `aurex-mcp` calls execute directly inside the open GUI.
pub struct IpcServer {
    pub info: IpcEndpointInfo,
    info_path: PathBuf,
    rx: Receiver<PendingIpcCall>,
}

impl IpcServer {
    #[must_use]
    pub fn default_endpoint_path() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".local/state/aurex-engine/ipc.json")
    }

    pub fn bind_loopback(info_path: PathBuf) -> EngineResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let auth_token = Uuid::new_v4().to_string();
        let info = IpcEndpointInfo {
            addr,
            auth_token: auth_token.clone(),
            pid: std::process::id(),
        };
        if let Some(parent) = info_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&info_path, serde_json::to_string_pretty(&info)?)?;

        let (tx, rx) = mpsc::channel::<PendingIpcCall>();
        thread::Builder::new()
            .name("aurex-ipc-listener".to_string())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let tx_clone = tx.clone();
                    let expected_token = auth_token.clone();
                    let _ = handle_connection(stream, &expected_token, tx_clone);
                }
            })?;

        Ok(Self {
            info,
            info_path,
            rx,
        })
    }

    pub fn try_recv(&self) -> Option<PendingIpcCall> {
        self.rx.try_recv().ok()
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.info_path);
    }
}

fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    tx: Sender<PendingIpcCall>,
) -> EngineResult<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    let read_bytes = reader.read_line(&mut line)?;
    if read_bytes == 0 {
        return Ok(());
    }
    let env: IpcEnvelope = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => {
            let err_resp = CommandResponse {
                ok: false,
                command_id: "ipc.invalid".to_string(),
                data: serde_json::Value::Null,
                error: Some(crate::engine::CommandErrorInfo {
                    code: ErrorCode::InvalidInput,
                    message: format!("Malformed IPC request: {e}"),
                    details: None,
                }),
                undo_token: None,
                duration_us: 0,
            };
            writeln!(stream, "{}", serde_json::to_string(&err_resp)?)?;
            return Ok(());
        }
    };

    if env.token != expected_token {
        let err_resp = CommandResponse {
            ok: false,
            command_id: env.request.command_id,
            data: serde_json::Value::Null,
            error: Some(crate::engine::CommandErrorInfo {
                code: ErrorCode::PermissionDenied,
                message: "Invalid IPC auth token".to_string(),
                details: None,
            }),
            undo_token: None,
            duration_us: 0,
        };
        writeln!(stream, "{}", serde_json::to_string(&err_resp)?)?;
        return Ok(());
    }

    let (reply_tx, reply_rx) = mpsc::channel();
    if tx
        .send(PendingIpcCall {
            request: env.request,
            reply_tx,
        })
        .is_err()
    {
        return Ok(());
    }

    if let Ok(resp) = reply_rx.recv_timeout(Duration::from_secs(30)) {
        writeln!(stream, "{}", serde_json::to_string(&resp)?)?;
        stream.flush()?;
    }
    Ok(())
}

pub struct IpcClient;

impl IpcClient {
    pub fn try_send(info_path: &PathBuf, request: CommandRequest) -> EngineResult<CommandResponse> {
        if !info_path.exists() {
            return Err(EngineError::not_found(
                "No live Aurex Editor IPC endpoint found",
            ));
        }
        let info: IpcEndpointInfo = serde_json::from_str(&fs::read_to_string(info_path)?)?;
        let mut stream = TcpStream::connect(&info.addr)?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let env = IpcEnvelope {
            token: info.auth_token,
            request,
        };
        writeln!(stream, "{}", serde_json::to_string(&env)?)?;
        stream.flush()?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }
}
