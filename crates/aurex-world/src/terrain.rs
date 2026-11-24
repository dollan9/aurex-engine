#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;
use std::path::Path;

use aurex_core::{ChunkCoord, EngineError, EngineResult};
use image::{ImageFormat, Luma};
use serde::{Deserialize, Serialize};

/// Number of height samples along each horizontal axis of a terrain chunk.
pub const CHUNK_GRID_SIZE: usize = 64;
/// Total number of samples in a single 64x64 terrain chunk.
pub const CHUNK_SAMPLE_COUNT: usize = CHUNK_GRID_SIZE * CHUNK_GRID_SIZE;
/// Number of material splat channels per terrain sample.
pub const SPLAT_CHANNELS: usize = 4;

/// A 64x64 terrain chunk containing height samples, 4-channel material splat weights,
/// and a sparse 3D voxel excavation mask for tunnels, trenches, and overhangs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainChunk {
    pub coord: ChunkCoord,
    pub cell_size: f32,
    pub heights: Vec<f32>,
    pub splat_weights: Vec<[f32; SPLAT_CHANNELS]>,
    pub excavated_voxels: HashSet<[i32; 3]>,
}

impl TerrainChunk {
    #[must_use]
    pub fn new(coord: ChunkCoord) -> Self {
        Self {
            coord,
            cell_size: 1.0,
            heights: vec![0.0; CHUNK_SAMPLE_COUNT],
            splat_weights: vec![[1.0, 0.0, 0.0, 0.0]; CHUNK_SAMPLE_COUNT],
            excavated_voxels: HashSet::new(),
        }
    }

    #[must_use]
    pub fn sample_index(lx: usize, lz: usize) -> Option<usize> {
        if lx < CHUNK_GRID_SIZE && lz < CHUNK_GRID_SIZE {
            Some(lz * CHUNK_GRID_SIZE + lx)
        } else {
            None
        }
    }

    #[must_use]
    pub fn get_height(&self, lx: usize, lz: usize) -> Option<f32> {
        Self::sample_index(lx, lz).and_then(|idx| self.heights.get(idx).copied())
    }

    pub fn set_height(&mut self, lx: usize, lz: usize, height: f32) -> EngineResult<()> {
        let Some(idx) = Self::sample_index(lx, lz) else {
            return Err(EngineError::invalid_input(format!(
                "Local terrain sample ({lx}, {lz}) out of 64x64 bounds"
            )));
        };
        if !height.is_finite() {
            return Err(EngineError::invalid_input("Terrain height must be finite"));
        }
        if let Some(slot) = self.heights.get_mut(idx) {
            *slot = height;
            Ok(())
        } else {
            Err(EngineError::invalid_input("Terrain height buffer invalid"))
        }
    }

    #[must_use]
    pub fn get_splat(&self, lx: usize, lz: usize) -> Option<[f32; SPLAT_CHANNELS]> {
        Self::sample_index(lx, lz).and_then(|idx| self.splat_weights.get(idx).copied())
    }

    pub fn set_splat(
        &mut self,
        lx: usize,
        lz: usize,
        weights: [f32; SPLAT_CHANNELS],
    ) -> EngineResult<()> {
        let Some(idx) = Self::sample_index(lx, lz) else {
            return Err(EngineError::invalid_input(format!(
                "Local terrain splat ({lx}, {lz}) out of 64x64 bounds"
            )));
        };
        let normalized = normalize_splat(weights);
        if let Some(slot) = self.splat_weights.get_mut(idx) {
            *slot = normalized;
            Ok(())
        } else {
            Err(EngineError::invalid_input("Terrain splat buffer invalid"))
        }
    }

    /// Marks a local voxel coordinate `[vx, vy, vz]` as excavated.
    pub fn dig_voxel(&mut self, vx: i32, vy: i32, vz: i32) -> bool {
        self.excavated_voxels.insert([vx, vy, vz])
    }

    /// Restores a previously excavated voxel coordinate `[vx, vy, vz]`.
    pub fn fill_voxel(&mut self, vx: i32, vy: i32, vz: i32) -> bool {
        self.excavated_voxels.remove(&[vx, vy, vz])
    }

    #[must_use]
    pub fn is_excavated(&self, vx: i32, vy: i32, vz: i32) -> bool {
        self.excavated_voxels.contains(&[vx, vy, vz])
    }
}

/// Sculpting, painting, and voxel excavation brush modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TerrainBrushKind {
    Raise,
    Lower,
    Smooth,
    Flatten,
    PaintMaterial,
    DigVoxel,
}

/// Parameters controlling a single brush stroke on terrain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainBrush {
    pub kind: TerrainBrushKind,
    pub radius: f32,
    pub strength: f32,
    pub target_height: f32,
    pub material_channel: usize,
    pub falloff: f32,
}

impl Default for TerrainBrush {
    fn default() -> Self {
        Self {
            kind: TerrainBrushKind::Raise,
            radius: 4.0,
            strength: 1.0,
            target_height: 0.0,
            material_channel: 0,
            falloff: 0.5,
        }
    }
}

/// Polyline/spline road path carved or painted across terrain chunks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadSpline {
    pub id: String,
    pub name: String,
    pub control_points: Vec<[f32; 3]>,
    pub width: f32,
    pub shoulder_width: f32,
    pub material_channel: usize,
}

impl RoadSpline {
    #[must_use]
    pub fn evaluate(&self, t: f32) -> Option<[f32; 3]> {
        if self.control_points.is_empty() {
            return None;
        }
        if self.control_points.len() == 1 {
            return self.control_points.first().copied();
        }
        let clamped_t = t.clamp(0.0, 1.0);
        let segments = self.control_points.len() - 1;
        let scaled = clamped_t * (segments as f32);
        let idx = (scaled.floor() as usize).min(segments - 1);
        let local_t = scaled - (idx as f32);
        let a = self.control_points.get(idx)?;
        let b = self.control_points.get(idx + 1)?;
        Some([
            a[0] + (b[0] - a[0]) * local_t,
            a[1] + (b[1] - a[1]) * local_t,
            a[2] + (b[2] - a[2]) * local_t,
        ])
    }

    #[must_use]
    pub fn closest_distance_and_height(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        if self.control_points.is_empty() {
            return None;
        }
        if self.control_points.len() == 1 {
            let p = self.control_points.first()?;
            let dist = ((x - p[0]).powi(2) + (z - p[2]).powi(2)).sqrt();
            return Some((dist, p[1]));
        }
        let mut best_dist = f32::MAX;
        let mut best_y = 0.0;
        for pair in self.control_points.windows(2) {
            let Some(a) = pair.first() else { continue };
            let Some(b) = pair.get(1) else { continue };
            let dx = b[0] - a[0];
            let dz = b[2] - a[2];
            let len_sq = dx * dx + dz * dz;
            let t = if len_sq <= f32::EPSILON {
                0.0
            } else {
                (((x - a[0]) * dx + (z - a[2]) * dz) / len_sq).clamp(0.0, 1.0)
            };
            let px = a[0] + dx * t;
            let pz = a[2] + dz * t;
            let py = a[1] + (b[1] - a[1]) * t;
            let dist = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
            if dist < best_dist {
                best_dist = dist;
                best_y = py;
            }
        }
        Some((best_dist, best_y))
    }
}

/// Axis-aligned water body volume for lakes, rivers, and oceans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterVolume {
    pub id: String,
    pub name: String,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub surface_y: f32,
    pub flow_direction: [f32; 2],
    pub density: f32,
}

impl WaterVolume {
    #[must_use]
    pub fn contains_xz(&self, x: f32, z: f32) -> bool {
        x >= self.bounds_min[0]
            && x <= self.bounds_max[0]
            && z >= self.bounds_min[2]
            && z <= self.bounds_max[2]
    }

    #[must_use]
    pub fn contains_point(&self, x: f32, y: f32, z: f32) -> bool {
        self.contains_xz(x, z) && y >= self.bounds_min[1] && y <= self.surface_y
    }

    #[must_use]
    pub fn depth_at(&self, x: f32, z: f32, terrain_height: f32) -> f32 {
        if !self.contains_xz(x, z) {
            return 0.0;
        }
        (self.surface_y - terrain_height).max(0.0)
    }
}

/// Multi-chunk terrain engine supporting sculpting, splat painting, voxel excavation,
/// road splines, water volumes, and 16-bit PNG heightmap import/export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainEngine {
    pub chunk_size: f32,
    pub min_height: f32,
    pub max_height: f32,
    pub chunks: BTreeMap<(i32, i32), TerrainChunk>,
    pub roads: Vec<RoadSpline>,
    pub water_volumes: Vec<WaterVolume>,
}

impl Default for TerrainEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TerrainEngine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            chunk_size: CHUNK_GRID_SIZE as f32,
            min_height: -256.0,
            max_height: 512.0,
            chunks: BTreeMap::new(),
            roads: Vec::new(),
            water_volumes: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_height_bounds(min_height: f32, max_height: f32) -> Self {
        let mut engine = Self::new();
        engine.min_height = min_height;
        engine.max_height = max_height;
        engine
    }

    pub fn ensure_chunk(&mut self, coord: ChunkCoord) -> &mut TerrainChunk {
        self.chunks
            .entry((coord.x, coord.z))
            .or_insert_with(|| TerrainChunk::new(coord))
    }

    pub fn insert_chunk(&mut self, chunk: TerrainChunk) {
        self.chunks.insert((chunk.coord.x, chunk.coord.z), chunk);
    }

    #[must_use]
    pub fn get_chunk(&self, coord: ChunkCoord) -> Option<&TerrainChunk> {
        self.chunks.get(&(coord.x, coord.z))
    }

    pub fn get_chunk_mut(&mut self, coord: ChunkCoord) -> Option<&mut TerrainChunk> {
        self.chunks.get_mut(&(coord.x, coord.z))
    }

    /// Applies a terrain brush at world coordinates `[x, y, z]`.
    /// Returns the number of modified terrain samples or voxels.
    pub fn apply_brush(
        &mut self,
        world_pos: [f32; 3],
        brush: &TerrainBrush,
    ) -> EngineResult<usize> {
        if !brush.radius.is_finite() || brush.radius <= 0.0 {
            return Err(EngineError::invalid_input(
                "Terrain brush radius must be finite and greater than zero",
            ));
        }
        if !brush.strength.is_finite() || brush.strength < 0.0 {
            return Err(EngineError::invalid_input(
                "Terrain brush strength must be finite and non-negative",
            ));
        }
        if matches!(brush.kind, TerrainBrushKind::PaintMaterial)
            && brush.material_channel >= SPLAT_CHANNELS
        {
            return Err(EngineError::invalid_input(format!(
                "Material channel {} exceeds supported {SPLAT_CHANNELS} channels",
                brush.material_channel
            )));
        }
        if !world_pos[0].is_finite() || !world_pos[1].is_finite() || !world_pos[2].is_finite() {
            return Err(EngineError::invalid_input(
                "Brush world position must be finite",
            ));
        }

        if matches!(brush.kind, TerrainBrushKind::DigVoxel) {
            return self.apply_dig_voxel_brush(world_pos, brush);
        }

        let min_gx = (world_pos[0] - brush.radius).floor() as i32;
        let max_gx = (world_pos[0] + brush.radius).ceil() as i32;
        let min_gz = (world_pos[2] - brush.radius).floor() as i32;
        let max_gz = (world_pos[2] + brush.radius).ceil() as i32;

        // Pre-sample neighborhood averages for Smooth brush so iteration order is unbiased.
        let mut smooth_targets: Vec<(i32, i32, f32)> = Vec::new();
        if matches!(brush.kind, TerrainBrushKind::Smooth) {
            for gz in min_gz..=max_gz {
                for gx in min_gx..=max_gx {
                    let dist = ((gx as f32 - world_pos[0]).powi(2)
                        + (gz as f32 - world_pos[2]).powi(2))
                    .sqrt();
                    if dist <= brush.radius {
                        let avg = self.average_neighbor_height(gx, gz);
                        smooth_targets.push((gx, gz, avg));
                    }
                }
            }
        }

        let mut modified = 0usize;
        if matches!(brush.kind, TerrainBrushKind::Smooth) {
            for (gx, gz, avg) in smooth_targets {
                let dist = ((gx as f32 - world_pos[0]).powi(2)
                    + (gz as f32 - world_pos[2]).powi(2))
                .sqrt();
                let weight = compute_falloff(dist, brush.radius, brush.falloff)
                    * brush.strength.clamp(0.0, 1.0);
                let current = self.grid_height_or_zero(gx, gz);
                let next =
                    (current + (avg - current) * weight).clamp(self.min_height, self.max_height);
                self.set_grid_height(gx, gz, next)?;
                modified += 1;
            }
            return Ok(modified);
        }

        for gz in min_gz..=max_gz {
            for gx in min_gx..=max_gx {
                let dist = ((gx as f32 - world_pos[0]).powi(2)
                    + (gz as f32 - world_pos[2]).powi(2))
                .sqrt();
                if dist > brush.radius {
                    continue;
                }
                let falloff_weight = compute_falloff(dist, brush.radius, brush.falloff);
                match brush.kind {
                    TerrainBrushKind::Raise => {
                        let current = self.grid_height_or_zero(gx, gz);
                        let next = (current + brush.strength * falloff_weight)
                            .clamp(self.min_height, self.max_height);
                        self.set_grid_height(gx, gz, next)?;
                        modified += 1;
                    }
                    TerrainBrushKind::Lower => {
                        let current = self.grid_height_or_zero(gx, gz);
                        let next = (current - brush.strength * falloff_weight)
                            .clamp(self.min_height, self.max_height);
                        self.set_grid_height(gx, gz, next)?;
                        modified += 1;
                    }
                    TerrainBrushKind::Flatten => {
                        let current = self.grid_height_or_zero(gx, gz);
                        let blend = (brush.strength * falloff_weight).clamp(0.0, 1.0);
                        let target = brush.target_height.clamp(self.min_height, self.max_height);
                        let next = current + (target - current) * blend;
                        self.set_grid_height(gx, gz, next)?;
                        modified += 1;
                    }
                    TerrainBrushKind::PaintMaterial => {
                        let blend = (brush.strength * falloff_weight).clamp(0.0, 1.0);
                        let mut weights = self.grid_splat_or_default(gx, gz);
                        let mut target = [0.0f32; SPLAT_CHANNELS];
                        if let Some(slot) = target.get_mut(brush.material_channel) {
                            *slot = 1.0;
                        }
                        for ch in 0..SPLAT_CHANNELS {
                            weights[ch] = weights[ch] + (target[ch] - weights[ch]) * blend;
                        }
                        self.set_grid_splat(gx, gz, weights)?;
                        modified += 1;
                    }
                    TerrainBrushKind::Smooth | TerrainBrushKind::DigVoxel => {}
                }
            }
        }

        Ok(modified)
    }

    fn apply_dig_voxel_brush(
        &mut self,
        world_pos: [f32; 3],
        brush: &TerrainBrush,
    ) -> EngineResult<usize> {
        let min_vx = (world_pos[0] - brush.radius).floor() as i32;
        let max_vx = (world_pos[0] + brush.radius).ceil() as i32;
        let min_vy = (world_pos[1] - brush.radius).floor() as i32;
        let max_vy = (world_pos[1] + brush.radius).ceil() as i32;
        let min_vz = (world_pos[2] - brush.radius).floor() as i32;
        let max_vz = (world_pos[2] + brush.radius).ceil() as i32;

        let mut excavated_count = 0usize;
        for vz in min_vz..=max_vz {
            for vy in min_vy..=max_vy {
                for vx in min_vx..=max_vx {
                    let dx = (vx as f32 + 0.5) - world_pos[0];
                    let dy = (vy as f32 + 0.5) - world_pos[1];
                    let dz = (vz as f32 + 0.5) - world_pos[2];
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    if dist <= brush.radius {
                        let (coord, lx, lz) = world_grid_to_chunk(vx, vz);
                        let chunk = self.ensure_chunk(coord);
                        if chunk.dig_voxel(lx as i32, vy, lz as i32) {
                            excavated_count += 1;
                        }
                    }
                }
            }
        }
        Ok(excavated_count)
    }

    /// Samples bilinearly interpolated height at arbitrary world `(x, z)` coordinates.
    #[must_use]
    pub fn sample_height(&self, x: f32, z: f32) -> f32 {
        let gx0 = x.floor() as i32;
        let gz0 = z.floor() as i32;
        let tx = (x - gx0 as f32).clamp(0.0, 1.0);
        let tz = (z - gz0 as f32).clamp(0.0, 1.0);

        let h00 = self.grid_height_or_zero(gx0, gz0);
        let h10 = self.grid_height_or_zero(gx0 + 1, gz0);
        let h01 = self.grid_height_or_zero(gx0, gz0 + 1);
        let h11 = self.grid_height_or_zero(gx0 + 1, gz0 + 1);

        let hx0 = h00 + (h10 - h00) * tx;
        let hx1 = h01 + (h11 - h01) * tx;
        hx0 + (hx1 - hx0) * tz
    }

    /// Samples normalized 4-channel material splat weights at world `(x, z)`.
    #[must_use]
    pub fn sample_splat(&self, x: f32, z: f32) -> [f32; SPLAT_CHANNELS] {
        let gx = x.round() as i32;
        let gz = z.round() as i32;
        self.grid_splat_or_default(gx, gz)
    }

    #[must_use]
    pub fn is_voxel_excavated(&self, wx: i32, wy: i32, wz: i32) -> bool {
        let (coord, lx, lz) = world_grid_to_chunk(wx, wz);
        self.get_chunk(coord)
            .is_some_and(|chunk| chunk.is_excavated(lx as i32, wy, lz as i32))
    }

    pub fn add_road(&mut self, road: RoadSpline) -> EngineResult<()> {
        if road.control_points.len() < 2 {
            return Err(EngineError::invalid_input(
                "RoadSpline requires at least two control points",
            ));
        }
        if road.material_channel >= SPLAT_CHANNELS {
            return Err(EngineError::invalid_input(
                "RoadSpline material channel out of range",
            ));
        }
        self.roads.push(road);
        Ok(())
    }

    /// Applies a registered road spline to underlying terrain heights and splat channels.
    pub fn apply_road(&mut self, road_index: usize) -> EngineResult<usize> {
        let road =
            self.roads.get(road_index).cloned().ok_or_else(|| {
                EngineError::not_found(format!("Road index {road_index} not found"))
            })?;

        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_z = f32::MAX;
        let mut max_z = f32::MIN;
        for pt in &road.control_points {
            min_x = min_x.min(pt[0]);
            max_x = max_x.max(pt[0]);
            min_z = min_z.min(pt[2]);
            max_z = max_z.max(pt[2]);
        }
        let pad = road.width * 0.5 + road.shoulder_width;
        let min_gx = (min_x - pad).floor() as i32;
        let max_gx = (max_x + pad).ceil() as i32;
        let min_gz = (min_z - pad).floor() as i32;
        let max_gz = (max_z + pad).ceil() as i32;

        let half_width = (road.width * 0.5).max(0.5);
        let mut modified = 0usize;
        for gz in min_gz..=max_gz {
            for gx in min_gx..=max_gx {
                let Some((dist, road_y)) = road.closest_distance_and_height(gx as f32, gz as f32)
                else {
                    continue;
                };
                let total_width = half_width + road.shoulder_width.max(0.0);
                if dist > total_width {
                    continue;
                }
                let blend = if dist <= half_width {
                    1.0
                } else {
                    1.0 - ((dist - half_width) / road.shoulder_width.max(0.001)).clamp(0.0, 1.0)
                };
                let cur_h = self.grid_height_or_zero(gx, gz);
                let new_h =
                    (cur_h + (road_y - cur_h) * blend).clamp(self.min_height, self.max_height);
                self.set_grid_height(gx, gz, new_h)?;

                let mut weights = self.grid_splat_or_default(gx, gz);
                let mut target = [0.0f32; SPLAT_CHANNELS];
                if let Some(slot) = target.get_mut(road.material_channel) {
                    *slot = 1.0;
                }
                for ch in 0..SPLAT_CHANNELS {
                    weights[ch] = weights[ch] + (target[ch] - weights[ch]) * blend;
                }
                self.set_grid_splat(gx, gz, weights)?;
                modified += 1;
            }
        }
        Ok(modified)
    }

    pub fn add_water_volume(&mut self, water: WaterVolume) -> EngineResult<()> {
        if water.bounds_max[0] <= water.bounds_min[0] || water.bounds_max[2] <= water.bounds_min[2]
        {
            return Err(EngineError::invalid_input(
                "WaterVolume bounds_max must exceed bounds_min on X and Z axes",
            ));
        }
        self.water_volumes.push(water);
        Ok(())
    }

    #[must_use]
    pub fn water_surface_at(&self, x: f32, z: f32) -> Option<f32> {
        self.water_volumes
            .iter()
            .filter(|vol| vol.contains_xz(x, z))
            .map(|vol| vol.surface_y)
            .reduce(f32::max)
    }

    /// Exports a chunk's 64x64 heightmap to a 16-bit grayscale PNG file.
    pub fn export_heightmap_png(
        &self,
        path: &Path,
        coord: ChunkCoord,
        min_h: f32,
        max_h: f32,
    ) -> EngineResult<()> {
        let bytes = self.export_heightmap_png_bytes(coord, min_h, max_h)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }

    /// Imports a 16-bit/8-bit grayscale PNG heightmap from disk into a 64x64 chunk.
    pub fn import_heightmap_png(
        &mut self,
        path: &Path,
        coord: ChunkCoord,
        min_h: f32,
        max_h: f32,
    ) -> EngineResult<()> {
        let bytes = std::fs::read(path)?;
        self.import_heightmap_png_bytes(&bytes, coord, min_h, max_h)
    }

    /// Encodes a chunk's 64x64 heightmap as 16-bit grayscale PNG bytes.
    pub fn export_heightmap_png_bytes(
        &self,
        coord: ChunkCoord,
        min_h: f32,
        max_h: f32,
    ) -> EngineResult<Vec<u8>> {
        if max_h <= min_h {
            return Err(EngineError::invalid_input(
                "Heightmap export max_h must exceed min_h",
            ));
        }
        let chunk = self.get_chunk(coord).ok_or_else(|| {
            EngineError::not_found(format!(
                "Terrain chunk ({}, {}) not found for heightmap export",
                coord.x, coord.z
            ))
        })?;
        let mut img = image::ImageBuffer::<Luma<u16>, Vec<u16>>::new(
            CHUNK_GRID_SIZE as u32,
            CHUNK_GRID_SIZE as u32,
        );
        let span = max_h - min_h;
        for lz in 0..CHUNK_GRID_SIZE {
            for lx in 0..CHUNK_GRID_SIZE {
                let h = chunk.get_height(lx, lz).unwrap_or(min_h);
                let norm = ((h - min_h) / span).clamp(0.0, 1.0);
                let value = (norm * f32::from(u16::MAX)).round() as u16;
                img.put_pixel(lx as u32, lz as u32, Luma([value]));
            }
        }
        let dyn_img = image::DynamicImage::ImageLuma16(img);
        let mut cursor = Cursor::new(Vec::new());
        dyn_img
            .write_to(&mut cursor, ImageFormat::Png)
            .map_err(|err| {
                EngineError::new(
                    aurex_core::ErrorCode::SerializationFailure,
                    format!("PNG encoding failed: {err}"),
                )
            })?;
        Ok(cursor.into_inner())
    }

    /// Decodes a PNG heightmap byte slice and populates the target 64x64 chunk.
    pub fn import_heightmap_png_bytes(
        &mut self,
        png_bytes: &[u8],
        coord: ChunkCoord,
        min_h: f32,
        max_h: f32,
    ) -> EngineResult<()> {
        if max_h <= min_h {
            return Err(EngineError::invalid_input(
                "Heightmap import max_h must exceed min_h",
            ));
        }
        let decoded =
            image::load_from_memory_with_format(png_bytes, ImageFormat::Png).map_err(|err| {
                EngineError::invalid_input(format!("Invalid PNG heightmap bytes: {err}"))
            })?;
        let luma16 = decoded.to_luma16();
        let (width, height) = luma16.dimensions();
        if width == 0 || height == 0 {
            return Err(EngineError::invalid_input(
                "PNG heightmap must have non-zero dimensions",
            ));
        }

        let span = max_h - min_h;
        let min_bounds = self.min_height;
        let max_bounds = self.max_height;
        let chunk = self.ensure_chunk(coord);
        for lz in 0..CHUNK_GRID_SIZE {
            for lx in 0..CHUNK_GRID_SIZE {
                let sx = if width == CHUNK_GRID_SIZE as u32 {
                    lx as u32
                } else {
                    ((lx as u32) * width / CHUNK_GRID_SIZE as u32).min(width - 1)
                };
                let sz = if height == CHUNK_GRID_SIZE as u32 {
                    lz as u32
                } else {
                    ((lz as u32) * height / CHUNK_GRID_SIZE as u32).min(height - 1)
                };
                let pixel = luma16.get_pixel(sx, sz).0[0];
                let norm = f32::from(pixel) / f32::from(u16::MAX);
                let world_h = (min_h + norm * span).clamp(min_bounds, max_bounds);
                chunk.set_height(lx, lz, world_h)?;
            }
        }
        Ok(())
    }

    fn grid_height_or_zero(&self, gx: i32, gz: i32) -> f32 {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        self.get_chunk(coord)
            .and_then(|chunk| chunk.get_height(lx, lz))
            .unwrap_or(0.0)
    }

    fn set_grid_height(&mut self, gx: i32, gz: i32, height: f32) -> EngineResult<()> {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        let chunk = self.ensure_chunk(coord);
        chunk.set_height(lx, lz, height)
    }

    fn grid_splat_or_default(&self, gx: i32, gz: i32) -> [f32; SPLAT_CHANNELS] {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        self.get_chunk(coord)
            .and_then(|chunk| chunk.get_splat(lx, lz))
            .unwrap_or([1.0, 0.0, 0.0, 0.0])
    }

    fn set_grid_splat(
        &mut self,
        gx: i32,
        gz: i32,
        weights: [f32; SPLAT_CHANNELS],
    ) -> EngineResult<()> {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        let chunk = self.ensure_chunk(coord);
        chunk.set_splat(lx, lz, weights)
    }

    fn average_neighbor_height(&self, gx: i32, gz: i32) -> f32 {
        let mut sum = 0.0f32;
        let mut count = 0.0f32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                sum += self.grid_height_or_zero(gx + dx, gz + dz);
                count += 1.0;
            }
        }
        if count > 0.0 { sum / count } else { 0.0 }
    }
}

#[must_use]
pub fn world_grid_to_chunk(gx: i32, gz: i32) -> (ChunkCoord, usize, usize) {
    let size = CHUNK_GRID_SIZE as i32;
    let cx = gx.div_euclid(size);
    let cz = gz.div_euclid(size);
    let lx = gx.rem_euclid(size) as usize;
    let lz = gz.rem_euclid(size) as usize;
    (ChunkCoord::new(cx, cz), lx, lz)
}

fn compute_falloff(distance: f32, radius: f32, falloff: f32) -> f32 {
    if radius <= f32::EPSILON {
        return 1.0;
    }
    let norm = (distance / radius).clamp(0.0, 1.0);
    let inner = (1.0 - falloff.clamp(0.0, 1.0)).clamp(0.0, 0.99);
    if norm <= inner {
        return 1.0;
    }
    let t = ((norm - inner) / (1.0 - inner)).clamp(0.0, 1.0);
    // Smooth cubic Hermite falloff: 1 - (3t^2 - 2t^3).
    1.0 - (t * t * (3.0 - 2.0 * t))
}

#[must_use]
pub fn normalize_splat(weights: [f32; SPLAT_CHANNELS]) -> [f32; SPLAT_CHANNELS] {
    let clamped = [
        weights[0].max(0.0),
        weights[1].max(0.0),
        weights[2].max(0.0),
        weights[3].max(0.0),
    ];
    let sum = clamped[0] + clamped[1] + clamped[2] + clamped[3];
    if sum <= f32::EPSILON {
        [1.0, 0.0, 0.0, 0.0]
    } else {
        [
            clamped[0] / sum,
            clamped[1] / sum,
            clamped[2] / sum,
            clamped[3] / sum,
        ]
    }
}
