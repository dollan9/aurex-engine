#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use aurex_core::{ChunkCoord, EngineError, EngineResult};
use serde::{Deserialize, Serialize};

use crate::terrain::{
    CHUNK_GRID_SIZE, CHUNK_SAMPLE_COUNT, TerrainChunk, TerrainEngine, WaterVolume,
    world_grid_to_chunk,
};

/// Traversal state of a single cell in a navigation grid chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NavCellState {
    Walkable,
    Road,
    Water,
    Blocked,
}

impl NavCellState {
    #[must_use]
    pub fn is_walkable(self) -> bool {
        !matches!(self, Self::Blocked)
    }

    #[must_use]
    pub fn cost_multiplier(self) -> f32 {
        match self {
            Self::Road => 0.75,
            Self::Walkable => 1.0,
            Self::Water => 2.5,
            Self::Blocked => f32::INFINITY,
        }
    }
}

/// 64x64 navigation grid aligned to a `TerrainChunk`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavGridChunk {
    pub coord: ChunkCoord,
    pub resolution: usize,
    pub cell_size: f32,
    pub cells: Vec<NavCellState>,
    pub heights: Vec<f32>,
}

impl NavGridChunk {
    #[must_use]
    pub fn new(coord: ChunkCoord) -> Self {
        Self {
            coord,
            resolution: CHUNK_GRID_SIZE,
            cell_size: 1.0,
            cells: vec![NavCellState::Walkable; CHUNK_SAMPLE_COUNT],
            heights: vec![0.0; CHUNK_SAMPLE_COUNT],
        }
    }

    #[must_use]
    pub fn from_terrain_chunk(
        terrain: &TerrainChunk,
        max_slope: f32,
        water_volumes: &[WaterVolume],
    ) -> Self {
        let mut grid = Self::new(terrain.coord);
        grid.cell_size = terrain.cell_size;
        let origin_x = (terrain.coord.x * CHUNK_GRID_SIZE as i32) as f32;
        let origin_z = (terrain.coord.z * CHUNK_GRID_SIZE as i32) as f32;

        for lz in 0..CHUNK_GRID_SIZE {
            for lx in 0..CHUNK_GRID_SIZE {
                let idx = lz * CHUNK_GRID_SIZE + lx;
                let h = terrain.get_height(lx, lz).unwrap_or(0.0);
                grid.heights[idx] = h;

                // Check slope against local cardinal neighbors.
                let mut steep = false;
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = lx as isize + dx;
                    let nz = lz as isize + dz;
                    if nx >= 0
                        && nz >= 0
                        && (nx as usize) < CHUNK_GRID_SIZE
                        && (nz as usize) < CHUNK_GRID_SIZE
                        && let Some(nh) = terrain.get_height(nx as usize, nz as usize)
                        && (nh - h).abs() > max_slope
                    {
                        steep = true;
                        break;
                    }
                }

                // Check if surface voxel column has been excavated into a pit or trench.
                let surface_vy = h.round() as i32;
                let excavated =
                    (-3..=1).any(|dy| terrain.is_excavated(lx as i32, surface_vy + dy, lz as i32));

                if steep || excavated {
                    grid.cells[idx] = NavCellState::Blocked;
                    continue;
                }

                let wx = origin_x + lx as f32;
                let wz = origin_z + lz as f32;
                let mut water_depth = 0.0f32;
                for vol in water_volumes {
                    water_depth = water_depth.max(vol.depth_at(wx, wz, h));
                }
                if water_depth > 1.25 {
                    grid.cells[idx] = NavCellState::Blocked;
                    continue;
                } else if water_depth > 0.05 {
                    grid.cells[idx] = NavCellState::Water;
                    continue;
                }

                let splat = terrain.get_splat(lx, lz).unwrap_or([1.0, 0.0, 0.0, 0.0]);
                if splat[2] >= 0.5 {
                    grid.cells[idx] = NavCellState::Road;
                } else {
                    grid.cells[idx] = NavCellState::Walkable;
                }
            }
        }
        grid
    }

    #[must_use]
    pub fn cell_index(&self, lx: usize, lz: usize) -> Option<usize> {
        if lx < self.resolution && lz < self.resolution {
            Some(lz * self.resolution + lx)
        } else {
            None
        }
    }

    #[must_use]
    pub fn get_cell(&self, lx: usize, lz: usize) -> Option<NavCellState> {
        self.cell_index(lx, lz)
            .and_then(|idx| self.cells.get(idx).copied())
    }

    pub fn set_cell(&mut self, lx: usize, lz: usize, state: NavCellState) -> EngineResult<()> {
        let Some(idx) = self.cell_index(lx, lz) else {
            return Err(EngineError::invalid_input(format!(
                "NavGridChunk local cell ({lx}, {lz}) out of bounds"
            )));
        };
        if let Some(slot) = self.cells.get_mut(idx) {
            *slot = state;
            Ok(())
        } else {
            Err(EngineError::invalid_input("NavGridChunk buffer invalid"))
        }
    }

    pub fn set_blocked(&mut self, lx: usize, lz: usize, blocked: bool) -> EngineResult<()> {
        self.set_cell(
            lx,
            lz,
            if blocked {
                NavCellState::Blocked
            } else {
                NavCellState::Walkable
            },
        )
    }

    #[must_use]
    pub fn is_walkable(&self, lx: usize, lz: usize) -> bool {
        self.get_cell(lx, lz).is_some_and(NavCellState::is_walkable)
    }

    #[must_use]
    pub fn get_height(&self, lx: usize, lz: usize) -> f32 {
        self.cell_index(lx, lz)
            .and_then(|idx| self.heights.get(idx).copied())
            .unwrap_or(0.0)
    }

    /// Checks whether any cell along the specified cardinal border `(dx, dz)` is walkable.
    #[must_use]
    pub fn has_walkable_border(&self, dx: i32, dz: i32) -> bool {
        let max_idx = self.resolution.saturating_sub(1);
        match (dx, dz) {
            (-1, 0) => (0..self.resolution).any(|lz| self.is_walkable(0, lz)),
            (1, 0) => (0..self.resolution).any(|lz| self.is_walkable(max_idx, lz)),
            (0, -1) => (0..self.resolution).any(|lx| self.is_walkable(lx, 0)),
            (0, 1) => (0..self.resolution).any(|lx| self.is_walkable(lx, max_idx)),
            _ => false,
        }
    }
}

/// Hierarchical A* navigation engine: performs chunk-level connectivity routing first,
/// followed by 8-connected cell-level A* with corner-cutting prevention.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationEngine {
    pub chunks: BTreeMap<(i32, i32), NavGridChunk>,
    pub max_slope: f32,
}

impl Default for NavigationEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NavigationEngine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            chunks: BTreeMap::new(),
            max_slope: 2.0,
        }
    }

    #[must_use]
    pub fn with_max_slope(max_slope: f32) -> Self {
        Self {
            chunks: BTreeMap::new(),
            max_slope: max_slope.max(0.1),
        }
    }

    pub fn insert_chunk(&mut self, chunk: NavGridChunk) {
        self.chunks.insert((chunk.coord.x, chunk.coord.z), chunk);
    }

    pub fn rebuild_chunk_from_terrain(
        &mut self,
        terrain: &TerrainChunk,
        water_volumes: &[WaterVolume],
    ) {
        let nav = NavGridChunk::from_terrain_chunk(terrain, self.max_slope, water_volumes);
        self.insert_chunk(nav);
    }

    pub fn rebuild_from_terrain(&mut self, terrain: &TerrainEngine) {
        self.chunks.clear();
        for chunk in terrain.chunks.values() {
            self.rebuild_chunk_from_terrain(chunk, &terrain.water_volumes);
        }
    }

    pub fn set_obstacle(&mut self, world_x: f32, world_z: f32, blocked: bool) -> EngineResult<()> {
        let gx = world_x.floor() as i32;
        let gz = world_z.floor() as i32;
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        let chunk = self.chunks.get_mut(&(coord.x, coord.z)).ok_or_else(|| {
            EngineError::not_found(format!(
                "NavGridChunk ({}, {}) not loaded",
                coord.x, coord.z
            ))
        })?;
        chunk.set_blocked(lx, lz, blocked)
    }

    #[must_use]
    pub fn is_walkable_world(&self, world_x: f32, world_z: f32) -> bool {
        let gx = world_x.floor() as i32;
        let gz = world_z.floor() as i32;
        self.cell_state_grid(gx, gz)
            .is_some_and(NavCellState::is_walkable)
    }

    /// Finds a hierarchical A* waypoint path from `start` to `goal`, routing around
    /// blocked slopes, obstacles, and excavated voxels.
    pub fn find_path(&self, start: [f32; 3], goal: [f32; 3]) -> EngineResult<Vec<[f32; 3]>> {
        if !start[0].is_finite()
            || !start[1].is_finite()
            || !start[2].is_finite()
            || !goal[0].is_finite()
            || !goal[1].is_finite()
            || !goal[2].is_finite()
        {
            return Err(EngineError::invalid_input(
                "Navigation start and goal coordinates must be finite",
            ));
        }

        let start_gx = start[0].floor() as i32;
        let start_gz = start[2].floor() as i32;
        let goal_gx = goal[0].floor() as i32;
        let goal_gz = goal[2].floor() as i32;

        let Some(start_state) = self.cell_state_grid(start_gx, start_gz) else {
            return Err(EngineError::not_found(
                "Start position is outside loaded navigation chunks",
            ));
        };
        if !start_state.is_walkable() {
            return Err(EngineError::validation(
                "Start position is inside a blocked or excavated cell",
            ));
        }
        let Some(goal_state) = self.cell_state_grid(goal_gx, goal_gz) else {
            return Err(EngineError::not_found(
                "Goal position is outside loaded navigation chunks",
            ));
        };
        if !goal_state.is_walkable() {
            return Err(EngineError::validation(
                "Goal position is inside a blocked or excavated cell",
            ));
        }

        if start_gx == goal_gx && start_gz == goal_gz {
            let sy = self.cell_height_grid(start_gx, start_gz);
            let gy = self.cell_height_grid(goal_gx, goal_gz);
            return Ok(vec![[start[0], sy, start[2]], [goal[0], gy, goal[2]]]);
        }

        let (start_chunk, _, _) = world_grid_to_chunk(start_gx, start_gz);
        let (goal_chunk, _, _) = world_grid_to_chunk(goal_gx, goal_gz);

        // Stage 1: Coarse chunk-graph A*.
        let corridor =
            self.find_chunk_corridor((start_chunk.x, start_chunk.z), (goal_chunk.x, goal_chunk.z))?;

        // Stage 2: Fine cell-level A* inside the chunk corridor (with 1-chunk margin).
        let mut allowed_chunks = BTreeSet::new();
        for (cx, cz) in &corridor {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let neighbor = (cx + dx, cz + dz);
                    if self.chunks.contains_key(&neighbor) {
                        allowed_chunks.insert(neighbor);
                    }
                }
            }
        }

        let grid_path = match self.find_cell_path(
            (start_gx, start_gz),
            (goal_gx, goal_gz),
            Some(&allowed_chunks),
        ) {
            Ok(path) => path,
            Err(_) => {
                // Fallback across all loaded chunks if local chunk partitions require wider detours.
                self.find_cell_path((start_gx, start_gz), (goal_gx, goal_gz), None)?
            }
        };

        let simplified = simplify_collinear_grid_path(&grid_path);
        let mut waypoints = Vec::with_capacity(simplified.len());
        for (i, &(gx, gz)) in simplified.iter().enumerate() {
            let wy = self.cell_height_grid(gx, gz);
            if i == 0 {
                waypoints.push([start[0], wy, start[2]]);
            } else if i + 1 == simplified.len() {
                waypoints.push([goal[0], wy, goal[2]]);
            } else {
                waypoints.push([gx as f32 + 0.5, wy, gz as f32 + 0.5]);
            }
        }
        Ok(waypoints)
    }

    fn find_chunk_corridor(
        &self,
        start: (i32, i32),
        goal: (i32, i32),
    ) -> EngineResult<Vec<(i32, i32)>> {
        if start == goal {
            return Ok(vec![start]);
        }
        let mut open = BinaryHeap::new();
        let mut g_score: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        let mut came_from: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
        let mut closed = BTreeSet::new();

        g_score.insert(start, 0.0);
        open.push(HeapNode {
            f_cost: chunk_heuristic(start, goal),
            g_cost: 0.0,
            pos: start,
        });

        while let Some(current) = open.pop() {
            if current.pos == goal {
                let mut rev = vec![goal];
                let mut cur = goal;
                while let Some(&prev) = came_from.get(&cur) {
                    rev.push(prev);
                    if prev == start {
                        break;
                    }
                    cur = prev;
                }
                rev.reverse();
                return Ok(rev);
            }
            if !closed.insert(current.pos) {
                continue;
            }
            let Some(cur_chunk) = self.chunks.get(&current.pos) else {
                continue;
            };
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let next = (current.pos.0 + dx, current.pos.1 + dz);
                if closed.contains(&next) {
                    continue;
                }
                let Some(next_chunk) = self.chunks.get(&next) else {
                    continue;
                };
                if !cur_chunk.has_walkable_border(dx, dz)
                    || !next_chunk.has_walkable_border(-dx, -dz)
                {
                    continue;
                }
                let tentative_g = current.g_cost + 1.0;
                let prev_best = g_score.get(&next).copied().unwrap_or(f32::INFINITY);
                if tentative_g < prev_best {
                    came_from.insert(next, current.pos);
                    g_score.insert(next, tentative_g);
                    open.push(HeapNode {
                        f_cost: tentative_g + chunk_heuristic(next, goal),
                        g_cost: tentative_g,
                        pos: next,
                    });
                }
            }
        }

        Err(EngineError::not_found(
            "No connected navigation chunk corridor between start and goal",
        ))
    }

    fn find_cell_path(
        &self,
        start: (i32, i32),
        goal: (i32, i32),
        allowed_chunks: Option<&BTreeSet<(i32, i32)>>,
    ) -> EngineResult<Vec<(i32, i32)>> {
        let mut open = BinaryHeap::new();
        let mut g_score: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        let mut came_from: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
        let mut closed = BTreeSet::new();

        g_score.insert(start, 0.0);
        open.push(HeapNode {
            f_cost: octile_heuristic(start, goal),
            g_cost: 0.0,
            pos: start,
        });

        let neighbors: [(i32, i32, f32); 8] = [
            (1, 0, 1.0),
            (-1, 0, 1.0),
            (0, 1, 1.0),
            (0, -1, 1.0),
            (1, 1, std::f32::consts::SQRT_2),
            (1, -1, std::f32::consts::SQRT_2),
            (-1, 1, std::f32::consts::SQRT_2),
            (-1, -1, std::f32::consts::SQRT_2),
        ];

        while let Some(current) = open.pop() {
            if current.pos == goal {
                let mut rev = vec![goal];
                let mut cur = goal;
                while let Some(&prev) = came_from.get(&cur) {
                    rev.push(prev);
                    if prev == start {
                        break;
                    }
                    cur = prev;
                }
                rev.reverse();
                return Ok(rev);
            }
            if !closed.insert(current.pos) {
                continue;
            }

            for (dx, dz, step_dist) in neighbors {
                let nx = current.pos.0 + dx;
                let nz = current.pos.1 + dz;
                if closed.contains(&(nx, nz)) {
                    continue;
                }
                if let Some(allowed) = allowed_chunks {
                    let (chunk_coord, _, _) = world_grid_to_chunk(nx, nz);
                    if !allowed.contains(&(chunk_coord.x, chunk_coord.z)) {
                        continue;
                    }
                }
                let Some(next_state) = self.cell_state_grid(nx, nz) else {
                    continue;
                };
                if !next_state.is_walkable() {
                    continue;
                }
                // Prevent diagonal corner cutting across blocked adjacent cells.
                if dx != 0 && dz != 0 {
                    let side_x = self
                        .cell_state_grid(current.pos.0 + dx, current.pos.1)
                        .is_some_and(NavCellState::is_walkable);
                    let side_z = self
                        .cell_state_grid(current.pos.0, current.pos.1 + dz)
                        .is_some_and(NavCellState::is_walkable);
                    if !side_x || !side_z {
                        continue;
                    }
                }

                let step_cost = step_dist * next_state.cost_multiplier();
                let tentative_g = current.g_cost + step_cost;
                let prev_best = g_score.get(&(nx, nz)).copied().unwrap_or(f32::INFINITY);
                if tentative_g < prev_best {
                    came_from.insert((nx, nz), current.pos);
                    g_score.insert((nx, nz), tentative_g);
                    open.push(HeapNode {
                        f_cost: tentative_g + octile_heuristic((nx, nz), goal),
                        g_cost: tentative_g,
                        pos: (nx, nz),
                    });
                }
            }
        }

        Err(EngineError::not_found(
            "No valid navigation path found around obstacles",
        ))
    }

    fn cell_state_grid(&self, gx: i32, gz: i32) -> Option<NavCellState> {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        self.chunks
            .get(&(coord.x, coord.z))
            .and_then(|chunk| chunk.get_cell(lx, lz))
    }

    fn cell_height_grid(&self, gx: i32, gz: i32) -> f32 {
        let (coord, lx, lz) = world_grid_to_chunk(gx, gz);
        self.chunks
            .get(&(coord.x, coord.z))
            .map_or(0.0, |chunk| chunk.get_height(lx, lz))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct HeapNode {
    f_cost: f32,
    g_cost: f32,
    pos: (i32, i32),
}

impl Eq for HeapNode {}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap ordering by reverse f_cost, then g_cost, then deterministic coordinates.
        other
            .f_cost
            .total_cmp(&self.f_cost)
            .then_with(|| other.g_cost.total_cmp(&self.g_cost))
            .then_with(|| self.pos.cmp(&other.pos))
    }
}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn chunk_heuristic(a: (i32, i32), b: (i32, i32)) -> f32 {
    let dx = (a.0 - b.0).abs() as f32;
    let dz = (a.1 - b.1).abs() as f32;
    dx + dz
}

fn octile_heuristic(a: (i32, i32), b: (i32, i32)) -> f32 {
    let dx = (a.0 - b.0).abs() as f32;
    let dz = (a.1 - b.1).abs() as f32;
    let min_d = dx.min(dz);
    let max_d = dx.max(dz);
    (max_d - min_d) + min_d * std::f32::consts::SQRT_2
}

fn simplify_collinear_grid_path(path: &[(i32, i32)]) -> Vec<(i32, i32)> {
    if path.len() <= 2 {
        return path.to_vec();
    }
    let mut simplified = Vec::with_capacity(path.len());
    simplified.push(path[0]);
    for idx in 1..(path.len() - 1) {
        let prev = path[idx - 1];
        let curr = path[idx];
        let next = path[idx + 1];
        let dir1 = (curr.0 - prev.0, curr.1 - prev.1);
        let dir2 = (next.0 - curr.0, next.1 - curr.1);
        if dir1 != dir2 {
            simplified.push(curr);
        }
    }
    simplified.push(path[path.len() - 1]);
    simplified
}
