#![forbid(unsafe_code)]

use aurex_core::AssetId;
use serde::{Deserialize, Serialize};

/// Classification of an imported or generated project asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Mesh,
    Texture,
    Audio,
    Material,
    Skeleton,
    Animation,
    Prefab,
    Unknown,
}

/// Persistent metadata record for an asset stored in the project asset database and `.meta.ron` sidecars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetMetadata {
    pub id: AssetId,
    pub name: String,
    pub relative_path: String,
    pub kind: AssetKind,
    pub sha256: String,
    pub byte_size: u64,
    pub tags: Vec<String>,
    pub dependencies: Vec<AssetId>,
    pub imported_unix_secs: u64,
    pub compressed_cache_path: Option<String>,
}

/// CPU-side normalized mesh payload extracted at import time and cached as Zstd-compressed data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub submesh_names: Vec<String>,
    pub has_skeleton: bool,
    pub bone_names: Vec<String>,
    pub bounding_min: [f32; 3],
    pub bounding_max: [f32; 3],
}

impl MeshData {
    /// Approximate resident memory footprint in bytes for streaming cache budget accounting.
    #[must_use]
    pub fn approx_byte_size(&self) -> usize {
        let vertex_bytes = self
            .positions
            .len()
            .saturating_mul(std::mem::size_of::<[f32; 3]>())
            + self
                .normals
                .len()
                .saturating_mul(std::mem::size_of::<[f32; 3]>())
            + self
                .uvs
                .len()
                .saturating_mul(std::mem::size_of::<[f32; 2]>());
        let index_bytes = self
            .indices
            .len()
            .saturating_mul(std::mem::size_of::<u32>());
        let string_bytes: usize = self
            .submesh_names
            .iter()
            .chain(self.bone_names.iter())
            .map(|s| s.len() + std::mem::size_of::<String>())
            .sum();
        std::mem::size_of::<Self>() + vertex_bytes + index_bytes + string_bytes
    }
}

/// Decoded RGBA8 texture payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

impl TextureData {
    /// Resident memory footprint in bytes.
    #[must_use]
    pub fn byte_size(&self) -> usize {
        std::mem::size_of::<Self>() + self.rgba8.len()
    }
}
