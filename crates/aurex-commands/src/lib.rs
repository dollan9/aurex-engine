#![forbid(unsafe_code)]

//! Unified Command Engine, JSON Schema Registry, Transactions, Audit Logging,
//! Local Loopback IPC Server/Client, and Dev-Time Drack Bridge.

pub mod engine;
pub mod ipc;
pub mod registry;
pub mod schema;

pub use engine::{
    AuditEntry, CommandContext, CommandEngine, CommandErrorInfo, CommandRequest, CommandResponse,
    EngineActionLog, ExportBuildReport, LiveCommandHooks,
};
pub use ipc::{IpcClient, IpcEndpointInfo, IpcServer};
pub use registry::{CommandMetadata, CommandPermission, CommandRegistry};
pub use schema::{
    COMMAND_CATALOG_VERSION, COMMAND_SCHEMA_VERSION, JSON_SCHEMA_DRAFT_2020_12,
    SchemaValidationError, ValidationIssue, validate_against_schema,
};
