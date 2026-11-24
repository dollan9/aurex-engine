#![forbid(unsafe_code)]

use crate::database::AssetDatabase;
use crate::types::MeshData;
use aurex_core::{AssetId, EngineResult};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone)]
struct CachedMeshEntry {
    data: Arc<MeshData>,
    byte_size: usize,
    last_used_tick: u64,
}

/// Bounded byte-budget LRU cache for CPU-side `MeshData` payloads.
#[derive(Debug)]
pub struct AssetStreamingCache {
    max_bytes: usize,
    loaded_bytes: usize,
    access_tick: u64,
    entries: HashMap<AssetId, CachedMeshEntry>,
}

impl AssetStreamingCache {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            loaded_bytes: 0,
            access_tick: 0,
            entries: HashMap::new(),
        }
    }

    #[must_use]
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    #[must_use]
    pub fn loaded_bytes(&self) -> usize {
        self.loaded_bytes
    }

    #[must_use]
    pub fn loaded_count(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn contains(&self, asset_id: AssetId) -> bool {
        self.entries.contains_key(&asset_id)
    }

    /// Return a cached `MeshData` handle and update its LRU timestamp, or load it from `AssetDatabase`.
    pub fn touch_or_load_mesh(
        &mut self,
        db: &AssetDatabase,
        asset_id: AssetId,
    ) -> EngineResult<Arc<MeshData>> {
        self.access_tick = self.access_tick.saturating_add(1);
        let tick = self.access_tick;

        if let Some(entry) = self.entries.get_mut(&asset_id) {
            entry.last_used_tick = tick;
            return Ok(Arc::clone(&entry.data));
        }

        let mesh = db.load_mesh_data(asset_id)?;
        let byte_size = mesh.approx_byte_size();
        let arc = Arc::new(mesh);
        self.loaded_bytes = self.loaded_bytes.saturating_add(byte_size);
        self.entries.insert(
            asset_id,
            CachedMeshEntry {
                data: Arc::clone(&arc),
                byte_size,
                last_used_tick: tick,
            },
        );
        Ok(arc)
    }

    /// Evict least-recently-used unpinned mesh entries until `loaded_bytes() <= max_bytes`
    /// or no unpinned entries remain. Returns the number of evicted entries.
    pub fn evict_unused_over_budget(&mut self) -> usize {
        let mut evicted = 0usize;
        while self.loaded_bytes > self.max_bytes {
            let lru_candidate = self
                .entries
                .iter()
                .filter(|(_, entry)| Arc::strong_count(&entry.data) == 1)
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(id, _)| *id);

            let Some(victim_id) = lru_candidate else {
                break;
            };

            if let Some(removed) = self.entries.remove(&victim_id) {
                self.loaded_bytes = self.loaded_bytes.saturating_sub(removed.byte_size);
                evicted = evicted.saturating_add(1);
            }
        }
        evicted
    }
}
