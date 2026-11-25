#![forbid(unsafe_code)]

use crate::database::AssetDatabase;
use crate::types::MeshData;
use aurex_core::{AssetId, EngineResult};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone)]
struct LruNode {
    asset_id: AssetId,
    data: Arc<MeshData>,
    byte_size: usize,
    prev: Option<usize>,
    next: Option<usize>,
}

/// Bounded byte-budget LRU cache for CPU-side `MeshData` payloads.
///
/// Backed by a safe intrusive-index doubly-linked list for O(1) touch/insert and
/// single-pass tail-to-head eviction without O(E * N) scans.
#[derive(Debug)]
pub struct AssetStreamingCache {
    max_bytes: usize,
    loaded_bytes: usize,
    index: HashMap<AssetId, usize>,
    nodes: Vec<Option<LruNode>>,
    free_slots: Vec<usize>,
    head: Option<usize>,
    tail: Option<usize>,
}

impl AssetStreamingCache {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            loaded_bytes: 0,
            index: HashMap::new(),
            nodes: Vec::new(),
            free_slots: Vec::new(),
            head: None,
            tail: None,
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
        self.index.len()
    }

    #[must_use]
    pub fn contains(&self, asset_id: AssetId) -> bool {
        self.index.contains_key(&asset_id)
    }

    /// Insert or replace a `MeshData` entry directly, promote it to MRU, and evict
    /// unpinned LRU entries if resident bytes exceed `max_bytes`.
    pub fn insert_mesh(&mut self, asset_id: AssetId, mesh: MeshData) -> Arc<MeshData> {
        let byte_size = mesh.approx_byte_size();
        let arc = Arc::new(mesh);

        if let Some(&slot) = self.index.get(&asset_id) {
            if let Some(Some(node)) = self.nodes.get_mut(slot) {
                self.loaded_bytes = self.loaded_bytes.saturating_sub(node.byte_size);
                node.data = Arc::clone(&arc);
                node.byte_size = byte_size;
                self.loaded_bytes = self.loaded_bytes.saturating_add(byte_size);
            }
            self.move_to_front(slot);
        } else {
            let node = LruNode {
                asset_id,
                data: Arc::clone(&arc),
                byte_size,
                prev: None,
                next: None,
            };
            let slot = self.allocate_slot(node);
            self.index.insert(asset_id, slot);
            self.push_front(slot);
            self.loaded_bytes = self.loaded_bytes.saturating_add(byte_size);
        }

        if self.loaded_bytes > self.max_bytes {
            let _ = self.evict_unused_over_budget();
        }
        arc
    }

    /// Return a cached `MeshData` handle and promote it to MRU, or load it from `AssetDatabase`.
    /// When loading pushes `loaded_bytes()` above `max_bytes()`, unpinned LRU entries are evicted.
    pub fn touch_or_load_mesh(
        &mut self,
        db: &AssetDatabase,
        asset_id: AssetId,
    ) -> EngineResult<Arc<MeshData>> {
        if let Some(&slot) = self.index.get(&asset_id) {
            self.move_to_front(slot);
            if let Some(Some(node)) = self.nodes.get(slot) {
                return Ok(Arc::clone(&node.data));
            }
        }

        let mesh = db.load_mesh_data(asset_id)?;
        Ok(self.insert_mesh(asset_id, mesh))
    }

    /// Evict least-recently-used unpinned mesh entries until `loaded_bytes() <= max_bytes`
    /// or no unpinned entries remain. Returns the number of evicted entries.
    pub fn evict_unused_over_budget(&mut self) -> usize {
        let mut evicted = 0usize;
        let mut cursor = self.tail;

        while self.loaded_bytes > self.max_bytes {
            let Some(slot) = cursor else {
                break;
            };

            let Some((asset_id, prev_slot, byte_size, is_unpinned)) =
                self.nodes.get(slot).and_then(Option::as_ref).map(|node| {
                    (
                        node.asset_id,
                        node.prev,
                        node.byte_size,
                        Arc::strong_count(&node.data) == 1,
                    )
                })
            else {
                break;
            };

            cursor = prev_slot;

            if is_unpinned {
                self.unlink(slot);
                if let Some(slot_entry) = self.nodes.get_mut(slot) {
                    *slot_entry = None;
                }
                self.free_slots.push(slot);
                self.index.remove(&asset_id);
                self.loaded_bytes = self.loaded_bytes.saturating_sub(byte_size);
                evicted = evicted.saturating_add(1);
            }
        }

        evicted
    }

    fn allocate_slot(&mut self, node: LruNode) -> usize {
        if let Some(slot) = self.free_slots.pop()
            && let Some(entry) = self.nodes.get_mut(slot)
        {
            *entry = Some(node);
            return slot;
        }
        let slot = self.nodes.len();
        self.nodes.push(Some(node));
        slot
    }

    fn unlink(&mut self, slot: usize) {
        let Some((prev, next)) = self
            .nodes
            .get(slot)
            .and_then(Option::as_ref)
            .map(|n| (n.prev, n.next))
        else {
            return;
        };

        if let Some(prev_slot) = prev {
            if let Some(Some(prev_node)) = self.nodes.get_mut(prev_slot) {
                prev_node.next = next;
            }
        } else {
            self.head = next;
        }

        if let Some(next_slot) = next {
            if let Some(Some(next_node)) = self.nodes.get_mut(next_slot) {
                next_node.prev = prev;
            }
        } else {
            self.tail = prev;
        }

        if let Some(Some(node)) = self.nodes.get_mut(slot) {
            node.prev = None;
            node.next = None;
        }
    }

    fn push_front(&mut self, slot: usize) {
        let old_head = self.head;
        if let Some(Some(node)) = self.nodes.get_mut(slot) {
            node.prev = None;
            node.next = old_head;
        }
        if let Some(head_slot) = old_head {
            if let Some(Some(head_node)) = self.nodes.get_mut(head_slot) {
                head_node.prev = Some(slot);
            }
        } else {
            self.tail = Some(slot);
        }
        self.head = Some(slot);
    }

    fn move_to_front(&mut self, slot: usize) {
        if self.head == Some(slot) {
            return;
        }
        self.unlink(slot);
        self.push_front(slot);
    }
}
