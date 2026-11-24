#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Machine-readable error categories returned across API, CLI, MCP, and Editor boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    NotFound,
    AlreadyExists,
    PermissionDenied,
    IoFailure,
    SerializationFailure,
    DatabaseFailure,
    ValidationFailed,
    CompileFailed,
    RenderFailure,
    SimulationConflict,
    UnsupportedOperation,
    InternalError,
}

/// Primary engine error type. Production code returns `EngineResult<T>` instead of panicking.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("[{code:?}] {message}")]
    Message { code: ErrorCode, message: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

impl EngineError {
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::Message {
            code,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    #[must_use]
    pub fn already_exists(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AlreadyExists, message)
    }

    #[must_use]
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationFailed, message)
    }

    #[must_use]
    pub fn permission_denied(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PermissionDenied, message)
    }

    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Message { code, .. } => *code,
            Self::Io(_) => ErrorCode::IoFailure,
            Self::Json(_) => ErrorCode::SerializationFailure,
        }
    }
}

pub type EngineResult<T> = Result<T, EngineError>;
