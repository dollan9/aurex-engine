#![forbid(unsafe_code)]

//! Core foundational identifiers, error taxonomy, deterministic simulation clock,
//! deterministic PRNG, Simulation LOD authority tokens, and engine configuration.

pub mod config;
pub mod error;
pub mod ids;
pub mod rng;
pub mod simulation;
pub mod status;
pub mod time;

pub use config::{EngineSettings, PerformanceBudgetConfig, RenderingProfile};
pub use error::{EngineError, EngineResult, ErrorCode};
pub use ids::{
    AgentSessionId, AssetId, ChunkCoord, CommandId, ComponentTypeId, EntityUuid, FactionId,
    ProjectId, SpeciesId, StructuralPartId, WorldId,
};
pub use rng::DeterministicRng;
pub use simulation::{AuthorityState, AuthorityToken, LodHysteresisConfig, SimulationLod};
pub use status::{FeatureStatus, SystemStatusRecord};
pub use time::SimulationClock;
