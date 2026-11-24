#![forbid(unsafe_code)]

//! Asset pipeline: deterministic importing, SHA-256 deduplication, `.meta.ron` sidecars,
//! Zstd `.aurex_cache/` payload caching, and bounded-budget LRU streaming cache.

pub mod cache;
pub mod database;
pub mod importer;
pub mod types;

pub use cache::AssetStreamingCache;
pub use database::AssetDatabase;
pub use types::{AssetKind, AssetMetadata, MeshData, TextureData};
