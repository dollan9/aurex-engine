#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Verification and implementation lifecycle status for every engine system and workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FeatureStatus {
    Specified,
    InDevelopment,
    Implemented,
    Tested,
    Verified,
    Blocked,
}

impl FeatureStatus {
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Specified => "SPECIFIED",
            Self::InDevelopment => "IN DEVELOPMENT",
            Self::Implemented => "IMPLEMENTED",
            Self::Tested => "TESTED",
            Self::Verified => "VERIFIED",
            Self::Blocked => "BLOCKED",
        }
    }
}

/// Traceable status entry for one of the 46 core engine systems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatusRecord {
    pub id: u8,
    pub name: String,
    pub category: String,
    pub status: FeatureStatus,
    pub crate_owner: String,
    pub verification_evidence: String,
}
