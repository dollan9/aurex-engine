#![forbid(unsafe_code)]

//! Unified Command Engine, JSON Schema Registry, Transactions, Audit Logging,
//! Local Loopback IPC Server/Client, and Dev-Time Drack Bridge.

pub mod engine;
pub mod ipc;
pub mod registry;

pub use engine::{
    AuditEntry, CommandContext, CommandEngine, CommandRequest, CommandResponse, EngineActionLog,
    ExportBuildReport, LiveCommandHooks,
};
pub use ipc::{IpcClient, IpcEndpointInfo, IpcServer};
pub use registry::{CommandMetadata, CommandPermission, CommandRegistry};
