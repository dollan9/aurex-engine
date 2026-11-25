#![forbid(unsafe_code)]

use crate::geometry::{GpuVertex, PrimitiveKind, mesh_to_gpu_vertices};
use aurex_assets::MeshData;
use aurex_core::AssetId;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// Default VRAM budget for deduplicated GPU mesh vertex/index buffers (512 MiB).
pub const DEFAULT_GPU_MESH_CACHE_BYTES: usize = 512 * 1024 * 1024;

/// Default RAM budget for the on-demand wireframe CPU mesh fallback cache (64 MiB).
pub const DEFAULT_CPU_MESH_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Dense typed handle identifying a deduplicated mesh key inside `AurexGpuRenderer`.
///
/// Handle values remain stable across GPU cache eviction and re-upload cycles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MeshHandle(u32);

impl MeshHandle {
    /// Raw dense slot index backing this handle.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// Cached GPU vertex/index buffers and local-space bounds for a single mesh.
#[derive(Debug)]
pub struct GpuMeshEntry {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub vertex_count: u32,
    pub index_count: u32,
    pub byte_size: usize,
    pub bounding_min: [f32; 3],
    pub bounding_max: [f32; 3],
}

/// Residency, deduplication, and LRU eviction telemetry for renderer mesh caches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MeshCacheStats {
    pub gpu_mesh_count: usize,
    pub gpu_unique_buffer_count: usize,
    pub gpu_vram_bytes: usize,
    pub gpu_budget_bytes: usize,
    pub gpu_evictions: u64,
    pub deduplicated_uploads: u64,
    pub cpu_mesh_count: usize,
    pub cpu_ram_bytes: usize,
    pub cpu_budget_bytes: usize,
    pub cpu_evictions: u64,
    pub hardware_wireframe_pipeline: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum MeshSourceKey {
    Primitive(PrimitiveKind),
    Asset(AssetId),
    Named,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ContentDigest {
    vertex_count: u32,
    index_count: u32,
    bounding_min_bits: [u32; 3],
    bounding_max_bits: [u32; 3],
    hash_fnv1a: u64,
    hash_splitmix: u64,
}

#[derive(Debug)]
struct SharedGpuMesh {
    gpu_id: u64,
    entry: GpuMeshEntry,
}

#[derive(Debug)]
struct LiveBufferInfo {
    digest: ContentDigest,
    byte_size: usize,
    refcount: usize,
}

#[derive(Debug)]
struct ResidentGpuSlot {
    shared: Arc<SharedGpuMesh>,
    last_used_frame: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct LruLinks {
    prev: Option<u32>,
    next: Option<u32>,
}

/// Safe O(1) intrusive doubly-linked list indexed by `u32` handle slots.
#[derive(Debug, Default)]
struct IntrusiveLru {
    links: Vec<Option<LruLinks>>,
    head: Option<u32>,
    tail: Option<u32>,
}

impl IntrusiveLru {
    fn ensure_slot(&mut self, id: u32) {
        let needed = (id as usize).saturating_add(1);
        if self.links.len() < needed {
            self.links.resize(needed, None);
        }
    }

    fn push_front(&mut self, id: u32) {
        self.ensure_slot(id);
        if self
            .links
            .get(id as usize)
            .and_then(|l| l.as_ref())
            .is_some()
        {
            self.remove(id);
        }
        let old_head = self.head;
        if let Some(head_id) = old_head
            && let Some(Some(head_links)) = self.links.get_mut(head_id as usize)
        {
            head_links.prev = Some(id);
        } else {
            self.tail = Some(id);
        }
        self.head = Some(id);
        if let Some(slot) = self.links.get_mut(id as usize) {
            *slot = Some(LruLinks {
                prev: None,
                next: old_head,
            });
        }
    }

    fn touch(&mut self, id: u32) {
        if self.head == Some(id) {
            return;
        }
        self.remove(id);
        self.push_front(id);
    }

    fn remove(&mut self, id: u32) {
        let Some(links) = self.links.get_mut(id as usize).and_then(Option::take) else {
            return;
        };
        if let Some(prev_id) = links.prev {
            if let Some(Some(prev_links)) = self.links.get_mut(prev_id as usize) {
                prev_links.next = links.next;
            }
        } else {
            self.head = links.next;
        }
        if let Some(next_id) = links.next {
            if let Some(Some(next_links)) = self.links.get_mut(next_id as usize) {
                next_links.prev = links.prev;
            }
        } else {
            self.tail = links.prev;
        }
    }

    fn prev_of(&self, id: u32) -> Option<u32> {
        self.links
            .get(id as usize)
            .and_then(|l| l.as_ref())
            .and_then(|l| l.prev)
    }

    fn clear(&mut self) {
        self.links.clear();
        self.head = None;
        self.tail = None;
    }
}

#[derive(Debug, Default)]
struct MeshInterner {
    primitive_handles: [Option<MeshHandle>; PrimitiveKind::COUNT],
    asset_handles: HashMap<AssetId, MeshHandle>,
    named_handles: HashMap<Box<str>, MeshHandle>,
    sources: Vec<MeshSourceKey>,
}

impl MeshInterner {
    fn intern_primitive(&mut self, kind: PrimitiveKind) -> Option<MeshHandle> {
        if let Some(handle) = self.primitive_handles[kind.index()] {
            return Some(handle);
        }
        let handle = self.allocate_handle(MeshSourceKey::Primitive(kind))?;
        self.primitive_handles[kind.index()] = Some(handle);
        Some(handle)
    }

    fn intern_asset(&mut self, asset_id: AssetId) -> Option<MeshHandle> {
        if let Some(&handle) = self.asset_handles.get(&asset_id) {
            return Some(handle);
        }
        let handle = self.allocate_handle(MeshSourceKey::Asset(asset_id))?;
        self.asset_handles.insert(asset_id, handle);
        Some(handle)
    }

    fn intern_str(&mut self, key: &str) -> Option<MeshHandle> {
        if let Some(kind) = PrimitiveKind::from_cache_key(key) {
            return self.intern_primitive(kind);
        }
        if let Some(&handle) = self.named_handles.get(key) {
            return Some(handle);
        }
        let handle = self.allocate_handle(MeshSourceKey::Named)?;
        self.named_handles.insert(Box::<str>::from(key), handle);
        Some(handle)
    }

    fn lookup_primitive(&self, kind: PrimitiveKind) -> Option<MeshHandle> {
        self.primitive_handles[kind.index()]
    }

    fn lookup_asset(&self, asset_id: AssetId) -> Option<MeshHandle> {
        self.asset_handles.get(&asset_id).copied()
    }

    fn lookup_str(&self, key: &str) -> Option<MeshHandle> {
        if let Some(kind) = PrimitiveKind::from_cache_key(key) {
            return self.lookup_primitive(kind);
        }
        self.named_handles.get(key).copied()
    }

    fn source_of(&self, handle: MeshHandle) -> Option<MeshSourceKey> {
        self.sources.get(handle.0 as usize).copied()
    }

    fn allocate_handle(&mut self, source: MeshSourceKey) -> Option<MeshHandle> {
        let raw = u32::try_from(self.sources.len()).ok()?;
        self.sources.push(source);
        Some(MeshHandle(raw))
    }
}

/// Result of attempting to upload or deduplicate a mesh into the GPU cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GpuEnsureResult {
    Hit,
    Uploaded(usize),
    SkippedBudgetOrEmpty,
}

/// Bounded LRU GPU mesh cache with typed handle interning and content deduplication.
#[derive(Debug)]
pub(crate) struct GpuMeshCache {
    interner: MeshInterner,
    slots: Vec<Option<ResidentGpuSlot>>,
    lru: IntrusiveLru,
    dedup_buffers: HashMap<ContentDigest, Weak<SharedGpuMesh>>,
    live_buffers: HashMap<u64, LiveBufferInfo>,
    next_gpu_id: u64,
    vram_bytes: usize,
    max_bytes: usize,
    resident_count: usize,
    evictions: u64,
    deduplicated_uploads: u64,
    current_frame: u64,
    in_frame: bool,
}

impl Default for GpuMeshCache {
    fn default() -> Self {
        Self::new(DEFAULT_GPU_MESH_CACHE_BYTES)
    }
}

impl GpuMeshCache {
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            interner: MeshInterner::default(),
            slots: Vec::new(),
            lru: IntrusiveLru::default(),
            dedup_buffers: HashMap::new(),
            live_buffers: HashMap::new(),
            next_gpu_id: 1,
            vram_bytes: 0,
            max_bytes,
            resident_count: 0,
            evictions: 0,
            deduplicated_uploads: 0,
            current_frame: 0,
            in_frame: false,
        }
    }

    pub(crate) fn begin_frame(&mut self) {
        self.current_frame = self.current_frame.saturating_add(1);
        self.in_frame = true;
    }

    pub(crate) fn end_frame_and_evict(&mut self) -> usize {
        let evicted = self.evict_over_budget(None);
        self.in_frame = false;
        evicted
    }

    pub(crate) fn set_max_bytes(&mut self, max_bytes: usize) -> usize {
        self.max_bytes = max_bytes;
        self.evict_over_budget(None)
    }

    pub(crate) fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub(crate) fn vram_bytes(&self) -> usize {
        self.vram_bytes
    }

    pub(crate) fn resident_count(&self) -> usize {
        self.resident_count
    }

    pub(crate) fn unique_buffer_count(&self) -> usize {
        self.live_buffers.len()
    }

    pub(crate) fn evictions(&self) -> u64 {
        self.evictions
    }

    pub(crate) fn deduplicated_uploads(&self) -> u64 {
        self.deduplicated_uploads
    }

    pub(crate) fn source_of(&self, handle: MeshHandle) -> Option<MeshSourceKey> {
        self.interner.source_of(handle)
    }

    pub(crate) fn intern_str(&mut self, key: &str) -> Option<MeshHandle> {
        let handle = self.interner.intern_str(key)?;
        self.ensure_slot_capacity(handle);
        Some(handle)
    }

    pub(crate) fn intern_primitive(&mut self, kind: PrimitiveKind) -> Option<MeshHandle> {
        let handle = self.interner.intern_primitive(kind)?;
        self.ensure_slot_capacity(handle);
        Some(handle)
    }

    pub(crate) fn intern_asset(&mut self, asset_id: AssetId) -> Option<MeshHandle> {
        let handle = self.interner.intern_asset(asset_id)?;
        self.ensure_slot_capacity(handle);
        Some(handle)
    }

    pub(crate) fn lookup_str(&self, key: &str) -> Option<MeshHandle> {
        self.interner.lookup_str(key)
    }

    pub(crate) fn get_resident_primitive_and_touch(
        &mut self,
        kind: PrimitiveKind,
    ) -> Option<MeshHandle> {
        let handle = self.interner.lookup_primitive(kind)?;
        self.touch_if_resident(handle).then_some(handle)
    }

    pub(crate) fn get_resident_asset_and_touch(&mut self, asset_id: AssetId) -> Option<MeshHandle> {
        let handle = self.interner.lookup_asset(asset_id)?;
        self.touch_if_resident(handle).then_some(handle)
    }

    pub(crate) fn touch_if_resident(&mut self, handle: MeshHandle) -> bool {
        let idx = handle.0 as usize;
        if let Some(Some(slot)) = self.slots.get_mut(idx) {
            slot.last_used_frame = self.current_frame;
            self.lru.touch(handle.0);
            true
        } else {
            false
        }
    }

    pub(crate) fn get(&self, handle: MeshHandle) -> Option<&GpuMeshEntry> {
        self.slots
            .get(handle.0 as usize)
            .and_then(|s| s.as_ref())
            .map(|slot| &slot.shared.entry)
    }

    pub(crate) fn is_resident(&self, handle: MeshHandle) -> bool {
        self.slots
            .get(handle.0 as usize)
            .is_some_and(Option::is_some)
    }

    /// Ensure `handle` has resident GPU buffers, reusing identical geometry when available.
    pub(crate) fn ensure_resident(
        &mut self,
        handle: MeshHandle,
        label: &str,
        mesh: &MeshData,
        remaining_frame_upload_budget: usize,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> GpuEnsureResult {
        if self.touch_if_resident(handle) {
            return GpuEnsureResult::Hit;
        }
        if mesh.positions.is_empty() || mesh.indices.is_empty() {
            return GpuEnsureResult::SkippedBudgetOrEmpty;
        }

        let gpu_vertices = mesh_to_gpu_vertices(mesh);
        let vertex_bytes = bytemuck::cast_slice::<GpuVertex, u8>(&gpu_vertices);
        let index_bytes = bytemuck::cast_slice::<u32, u8>(&mesh.indices);
        let vb_size = align_up(vertex_bytes.len(), 4);
        let ib_size = align_up(index_bytes.len(), 4);
        let total_bytes = vb_size.saturating_add(ib_size);

        let digest = compute_mesh_digest(
            vertex_bytes,
            index_bytes,
            gpu_vertices.len() as u32,
            mesh.indices.len() as u32,
            mesh.bounding_min,
            mesh.bounding_max,
        );

        if let Some(shared) = self.dedup_buffers.get(&digest).and_then(Weak::upgrade) {
            if let Some(info) = self.live_buffers.get_mut(&shared.gpu_id) {
                info.refcount = info.refcount.saturating_add(1);
            }
            self.deduplicated_uploads = self.deduplicated_uploads.saturating_add(1);
            self.insert_slot(handle, shared);
            let _ = self.evict_over_budget(Some(handle));
            return GpuEnsureResult::Hit;
        }

        if total_bytes > remaining_frame_upload_budget {
            return GpuEnsureResult::SkippedBudgetOrEmpty;
        }

        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: vb_size as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertex_buffer, 0, vertex_bytes);

        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: ib_size as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&index_buffer, 0, index_bytes);

        let gpu_id = self.next_gpu_id;
        self.next_gpu_id = self.next_gpu_id.saturating_add(1);

        let shared = Arc::new(SharedGpuMesh {
            gpu_id,
            entry: GpuMeshEntry {
                vertex_buffer,
                index_buffer,
                vertex_count: gpu_vertices.len() as u32,
                index_count: mesh.indices.len() as u32,
                byte_size: total_bytes,
                bounding_min: mesh.bounding_min,
                bounding_max: mesh.bounding_max,
            },
        });

        self.dedup_buffers.insert(digest, Arc::downgrade(&shared));
        self.live_buffers.insert(
            gpu_id,
            LiveBufferInfo {
                digest,
                byte_size: total_bytes,
                refcount: 1,
            },
        );
        self.vram_bytes = self.vram_bytes.saturating_add(total_bytes);
        self.insert_slot(handle, shared);
        let _ = self.evict_over_budget(Some(handle));
        GpuEnsureResult::Uploaded(total_bytes)
    }

    pub(crate) fn evict_over_budget(&mut self, protected_handle: Option<MeshHandle>) -> usize {
        let mut evicted = 0_usize;
        let mut cursor = self.lru.tail;
        while self.vram_bytes > self.max_bytes {
            let Some(slot_id) = cursor else {
                break;
            };
            let prev_id = self.lru.prev_of(slot_id);
            cursor = prev_id;

            if protected_handle.is_some_and(|h| h.0 == slot_id) {
                continue;
            }
            if self.in_frame
                && let Some(Some(slot)) = self.slots.get(slot_id as usize)
                && slot.last_used_frame == self.current_frame
            {
                continue;
            }

            if self.evict_slot(slot_id) {
                evicted = evicted.saturating_add(1);
            }
        }
        evicted
    }

    fn ensure_slot_capacity(&mut self, handle: MeshHandle) {
        let needed = (handle.0 as usize).saturating_add(1);
        if self.slots.len() < needed {
            self.slots.resize_with(needed, || None);
        }
    }

    fn insert_slot(&mut self, handle: MeshHandle, shared: Arc<SharedGpuMesh>) {
        self.ensure_slot_capacity(handle);
        let idx = handle.0 as usize;
        if self.slots.get(idx).is_some_and(Option::is_some) {
            let _ = self.evict_slot_internal(handle.0, false);
        }
        if let Some(slot_ref) = self.slots.get_mut(idx) {
            *slot_ref = Some(ResidentGpuSlot {
                shared,
                last_used_frame: self.current_frame,
            });
            self.resident_count = self.resident_count.saturating_add(1);
            self.lru.push_front(handle.0);
        }
    }

    fn evict_slot(&mut self, slot_id: u32) -> bool {
        self.evict_slot_internal(slot_id, true)
    }

    fn evict_slot_internal(&mut self, slot_id: u32, count_eviction: bool) -> bool {
        let Some(taken) = self.slots.get_mut(slot_id as usize).and_then(Option::take) else {
            return false;
        };
        self.lru.remove(slot_id);
        self.resident_count = self.resident_count.saturating_sub(1);
        if count_eviction {
            self.evictions = self.evictions.saturating_add(1);
        }

        let gpu_id = taken.shared.gpu_id;
        drop(taken);

        if let Some(info) = self.live_buffers.get_mut(&gpu_id) {
            info.refcount = info.refcount.saturating_sub(1);
            if info.refcount == 0
                && let Some(removed) = self.live_buffers.remove(&gpu_id)
            {
                self.vram_bytes = self.vram_bytes.saturating_sub(removed.byte_size);
                self.dedup_buffers.remove(&removed.digest);
            }
        }
        true
    }
}

#[derive(Debug)]
struct CpuMeshSlot {
    mesh: Arc<MeshData>,
    byte_size: usize,
}

/// Bounded LRU CPU mesh cache used only when hardware `POLYGON_MODE_LINE` wireframe is unavailable.
#[derive(Debug)]
pub(crate) struct BoundedCpuMeshCache {
    slots: Vec<Option<CpuMeshSlot>>,
    lru: IntrusiveLru,
    ram_bytes: usize,
    max_bytes: usize,
    count: usize,
    evictions: u64,
}

impl Default for BoundedCpuMeshCache {
    fn default() -> Self {
        Self::new(DEFAULT_CPU_MESH_CACHE_BYTES)
    }
}

impl BoundedCpuMeshCache {
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            slots: Vec::new(),
            lru: IntrusiveLru::default(),
            ram_bytes: 0,
            max_bytes,
            count: 0,
            evictions: 0,
        }
    }

    pub(crate) fn ram_bytes(&self) -> usize {
        self.ram_bytes
    }

    pub(crate) fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    pub(crate) fn evictions(&self) -> u64 {
        self.evictions
    }

    pub(crate) fn set_max_bytes(&mut self, max_bytes: usize) -> usize {
        self.max_bytes = max_bytes;
        self.evict_over_budget(None)
    }

    pub(crate) fn clear(&mut self) {
        for slot in &mut self.slots {
            *slot = None;
        }
        self.lru.clear();
        self.ram_bytes = 0;
        self.count = 0;
    }

    pub(crate) fn get_and_touch(&mut self, handle: MeshHandle) -> Option<Arc<MeshData>> {
        let entry = self.slots.get(handle.0 as usize).and_then(|s| s.as_ref())?;
        let arc = Arc::clone(&entry.mesh);
        self.lru.touch(handle.0);
        Some(arc)
    }

    pub(crate) fn insert(&mut self, handle: MeshHandle, mesh: MeshData) -> Arc<MeshData> {
        let needed = (handle.0 as usize).saturating_add(1);
        if self.slots.len() < needed {
            self.slots.resize_with(needed, || None);
        }
        let byte_size = mesh.approx_byte_size();
        let arc = Arc::new(mesh);
        if let Some(prev) = self.slots.get_mut(handle.0 as usize).and_then(Option::take) {
            self.ram_bytes = self.ram_bytes.saturating_sub(prev.byte_size);
            self.count = self.count.saturating_sub(1);
            self.lru.remove(handle.0);
        }
        if let Some(slot) = self.slots.get_mut(handle.0 as usize) {
            *slot = Some(CpuMeshSlot {
                mesh: Arc::clone(&arc),
                byte_size,
            });
            self.ram_bytes = self.ram_bytes.saturating_add(byte_size);
            self.count = self.count.saturating_add(1);
            self.lru.push_front(handle.0);
        }
        let _ = self.evict_over_budget(Some(handle));
        arc
    }

    fn evict_over_budget(&mut self, protected_handle: Option<MeshHandle>) -> usize {
        let mut evicted = 0_usize;
        let mut cursor = self.lru.tail;
        while self.ram_bytes > self.max_bytes {
            let Some(slot_id) = cursor else {
                break;
            };
            let prev_id = self.lru.prev_of(slot_id);
            cursor = prev_id;

            if protected_handle.is_some_and(|h| h.0 == slot_id) {
                continue;
            }
            if let Some(removed) = self.slots.get_mut(slot_id as usize).and_then(Option::take) {
                self.lru.remove(slot_id);
                self.ram_bytes = self.ram_bytes.saturating_sub(removed.byte_size);
                self.count = self.count.saturating_sub(1);
                self.evictions = self.evictions.saturating_add(1);
                evicted = evicted.saturating_add(1);
            }
        }
        evicted
    }
}

pub(crate) fn align_up(value: usize, align: usize) -> usize {
    if align <= 1 {
        value
    } else {
        value.div_ceil(align) * align
    }
}

fn canonical_f32_bits(v: f32) -> u32 {
    if v == 0.0 {
        0.0_f32.to_bits()
    } else if v.is_nan() {
        f32::NAN.to_bits()
    } else {
        v.to_bits()
    }
}

fn compute_mesh_digest(
    vertex_bytes: &[u8],
    index_bytes: &[u8],
    vertex_count: u32,
    index_count: u32,
    bounding_min: [f32; 3],
    bounding_max: [f32; 3],
) -> ContentDigest {
    let mut fnv: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix: u64 = 0x9e37_79b9_7f4a_7c15;

    let mut feed_bytes = |bytes: &[u8]| {
        for &b in bytes {
            fnv ^= u64::from(b);
            fnv = fnv.wrapping_mul(0x0100_0000_01b3);

            mix = mix.wrapping_add(u64::from(b).wrapping_mul(0xbf58_476d_1ce4_e5b9));
            mix ^= mix >> 30;
            mix = mix.wrapping_mul(0x94d0_49bb_1331_11eb);
        }
    };

    feed_bytes(&vertex_count.to_le_bytes());
    feed_bytes(&index_count.to_le_bytes());
    feed_bytes(vertex_bytes);
    feed_bytes(index_bytes);

    ContentDigest {
        vertex_count,
        index_count,
        bounding_min_bits: bounding_min.map(canonical_f32_bits),
        bounding_max_bits: bounding_max.map(canonical_f32_bits),
        hash_fnv1a: fnv,
        hash_splitmix: mix,
    }
}
