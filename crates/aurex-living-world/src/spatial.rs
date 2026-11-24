#![forbid(unsafe_code)]

use aurex_core::EntityUuid;
use std::collections::HashMap;

type CellCoord = (i32, i32, i32);

#[derive(Debug, Clone, Copy)]
struct SpatialEntry {
    position: [f32; 3],
    cell: CellCoord,
}

/// Cell-based spatial hash grid for O(1) average-case insert, update, removal, and
/// radius/AABB neighbor queries across 50,000+ entities without all-to-all O(N^2) loops.
#[derive(Debug, Clone)]
pub struct SpatialHashGrid {
    cell_size: f32,
    cells: HashMap<CellCoord, Vec<EntityUuid>>,
    entries: HashMap<EntityUuid, SpatialEntry>,
}

impl Default for SpatialHashGrid {
    fn default() -> Self {
        Self::new(16.0)
    }
}

impl SpatialHashGrid {
    /// Creates a new spatial hash grid with the given cell size in meters.
    #[must_use]
    pub fn new(cell_size: f32) -> Self {
        let clamped = if cell_size.is_finite() && cell_size > 0.25 {
            cell_size
        } else {
            16.0
        };
        Self {
            cell_size: clamped,
            cells: HashMap::new(),
            entries: HashMap::new(),
        }
    }

    #[must_use]
    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    #[must_use]
    pub fn cell_coords(&self, position: [f32; 3]) -> (i32, i32, i32) {
        (
            (position[0] / self.cell_size).floor() as i32,
            (position[1] / self.cell_size).floor() as i32,
            (position[2] / self.cell_size).floor() as i32,
        )
    }

    /// Inserts or updates an entity's 3D world position in O(1) average time.
    pub fn upsert(&mut self, id: EntityUuid, position: [f32; 3]) {
        let new_cell = self.cell_coords(position);
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.position = position;
            if entry.cell == new_cell {
                return;
            }
            let prev_cell = entry.cell;
            entry.cell = new_cell;
            self.remove_from_cell(prev_cell, id);
            self.cells.entry(new_cell).or_default().push(id);
        } else {
            self.entries.insert(
                id,
                SpatialEntry {
                    position,
                    cell: new_cell,
                },
            );
            self.cells.entry(new_cell).or_default().push(id);
        }
    }

    /// Removes an entity from the grid in O(1) average time.
    pub fn remove(&mut self, id: EntityUuid) -> bool {
        if let Some(entry) = self.entries.remove(&id) {
            self.remove_from_cell(entry.cell, id);
            true
        } else {
            false
        }
    }

    fn remove_from_cell(&mut self, cell: CellCoord, id: EntityUuid) {
        let should_remove_cell = if let Some(bucket) = self.cells.get_mut(&cell) {
            if let Some(pos) = bucket.iter().position(|entry| *entry == id) {
                bucket.swap_remove(pos);
            }
            bucket.is_empty()
        } else {
            false
        };
        if should_remove_cell {
            self.cells.remove(&cell);
        }
    }

    #[must_use]
    pub fn position_of(&self, id: EntityUuid) -> Option<[f32; 3]> {
        self.entries.get(&id).map(|entry| entry.position)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    pub fn clear(&mut self) {
        self.cells.clear();
        self.entries.clear();
    }

    /// Queries all entities within `radius` meters of `center`, writing sorted results into `out`
    /// while reusing its existing heap capacity.
    pub fn query_radius_into(
        &self,
        center: [f32; 3],
        radius: f32,
        out: &mut Vec<(EntityUuid, f32)>,
    ) {
        out.clear();
        if !radius.is_finite() || radius < 0.0 || self.entries.is_empty() {
            return;
        }
        let radius_sq = radius * radius;
        let min_cell =
            self.cell_coords([center[0] - radius, center[1] - radius, center[2] - radius]);
        let max_cell =
            self.cell_coords([center[0] + radius, center[1] + radius, center[2] + radius]);

        for cx in min_cell.0..=max_cell.0 {
            for cy in min_cell.1..=max_cell.1 {
                for cz in min_cell.2..=max_cell.2 {
                    if let Some(bucket) = self.cells.get(&(cx, cy, cz)) {
                        for &id in bucket {
                            if let Some(entry) = self.entries.get(&id) {
                                let pos = entry.position;
                                let dx = pos[0] - center[0];
                                let dy = pos[1] - center[1];
                                let dz = pos[2] - center[2];
                                let dist_sq = dx * dx + dy * dy + dz * dz;
                                if dist_sq <= radius_sq {
                                    out.push((id, dist_sq.sqrt()));
                                }
                            }
                        }
                    }
                }
            }
        }

        if out.len() > 1 {
            out.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        }
    }

    /// Queries all entities within `radius` meters of `center`, sorted deterministically
    /// by ascending distance and then `EntityUuid`.
    #[must_use]
    pub fn query_radius(&self, center: [f32; 3], radius: f32) -> Vec<(EntityUuid, f32)> {
        let mut results = Vec::new();
        self.query_radius_into(center, radius, &mut results);
        results
    }

    /// Queries all entities inside an axis-aligned bounding box, sorted by `EntityUuid`.
    #[must_use]
    pub fn query_aabb(&self, min: [f32; 3], max: [f32; 3]) -> Vec<EntityUuid> {
        if self.entries.is_empty() || min[0] > max[0] || min[1] > max[1] || min[2] > max[2] {
            return Vec::new();
        }
        let min_cell = self.cell_coords(min);
        let max_cell = self.cell_coords(max);

        let mut results = Vec::new();
        for cx in min_cell.0..=max_cell.0 {
            for cy in min_cell.1..=max_cell.1 {
                for cz in min_cell.2..=max_cell.2 {
                    if let Some(bucket) = self.cells.get(&(cx, cy, cz)) {
                        for &id in bucket {
                            if let Some(entry) = self.entries.get(&id)
                                && entry.position[0] >= min[0]
                                && entry.position[0] <= max[0]
                                && entry.position[1] >= min[1]
                                && entry.position[1] <= max[1]
                                && entry.position[2] >= min[2]
                                && entry.position[2] <= max[2]
                            {
                                results.push(id);
                            }
                        }
                    }
                }
            }
        }
        results.sort();
        results
    }

    /// Counts entities within `radius` meters of `center` without sorting or allocating.
    #[must_use]
    pub fn count_in_radius(&self, center: [f32; 3], radius: f32) -> usize {
        if !radius.is_finite() || radius < 0.0 || self.entries.is_empty() {
            return 0;
        }
        let radius_sq = radius * radius;
        let min_cell =
            self.cell_coords([center[0] - radius, center[1] - radius, center[2] - radius]);
        let max_cell =
            self.cell_coords([center[0] + radius, center[1] + radius, center[2] + radius]);

        let mut count = 0usize;
        for cx in min_cell.0..=max_cell.0 {
            for cy in min_cell.1..=max_cell.1 {
                for cz in min_cell.2..=max_cell.2 {
                    if let Some(bucket) = self.cells.get(&(cx, cy, cz)) {
                        for &id in bucket {
                            if let Some(entry) = self.entries.get(&id) {
                                let pos = entry.position;
                                let dx = pos[0] - center[0];
                                let dy = pos[1] - center[1];
                                let dz = pos[2] - center[2];
                                if dx * dx + dy * dy + dz * dz <= radius_sq {
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        count
    }
}
