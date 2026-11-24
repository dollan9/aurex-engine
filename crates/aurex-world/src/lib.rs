#![forbid(unsafe_code)]

//! Terrain sculpting, sparse voxel excavation, deterministic world generation,
//! and hierarchical A* navigation for Aurex Engine.

pub mod navigation;
pub mod terrain;
pub mod worldgen;

pub use navigation::{NavCellState, NavGridChunk, NavigationEngine};
pub use terrain::{
    CHUNK_GRID_SIZE, CHUNK_SAMPLE_COUNT, RoadSpline, SPLAT_CHANNELS, TerrainBrush,
    TerrainBrushKind, TerrainChunk, TerrainEngine, WaterVolume, normalize_splat,
    world_grid_to_chunk,
};
pub use worldgen::{
    BiomeId, BuildingFootprint, FactionTerritorySeed, LootSpawnPoint, ScatterInstance,
    SettlementSite, WorldGenGraph, WorldGenNode, WorldGenNodeKind, WorldGenOutput,
};
