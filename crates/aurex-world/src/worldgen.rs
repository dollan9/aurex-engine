#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use aurex_core::{ChunkCoord, DeterministicRng, EngineError, EngineResult, EntityUuid, FactionId};
use serde::{Deserialize, Serialize};

use crate::terrain::{
    CHUNK_GRID_SIZE, CHUNK_SAMPLE_COUNT, RoadSpline, TerrainChunk, normalize_splat,
};

/// Node types supported by the deterministic procedural world generation DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WorldGenNodeKind {
    SeedNoise,
    ClimateMap,
    BiomeClassifier,
    TerrainShaper,
    SettlementPlacer,
    RoadNetwork,
    BuildingLayout,
    VegetationScatter,
    ResourceLootScatter,
    FactionSeed,
}

/// Configurable node inside a `WorldGenGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldGenNode {
    pub id: String,
    pub kind: WorldGenNodeKind,
    pub inputs: Vec<String>,
    pub params: BTreeMap<String, f64>,
    pub enabled: bool,
}

impl WorldGenNode {
    #[must_use]
    pub fn new(id: impl Into<String>, kind: WorldGenNodeKind, inputs: Vec<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            inputs,
            params: BTreeMap::new(),
            enabled: true,
        }
    }

    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: f64) -> Self {
        self.params.insert(key.into(), value);
        self
    }

    fn param_f32(&self, key: &str, default: f32) -> f32 {
        self.params
            .get(key)
            .copied()
            .filter(|v| v.is_finite())
            .map_or(default, |v| v as f32)
    }
}

/// General-purpose biome classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BiomeId {
    Coast,
    Wetland,
    Grassland,
    TemperateForest,
    Highland,
    Arid,
    Tundra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettlementSite {
    pub id: EntityUuid,
    pub name: String,
    pub archetype: String,
    pub center: [f32; 3],
    pub radius: f32,
    pub capacity: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingFootprint {
    pub id: EntityUuid,
    pub archetype: String,
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub size: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScatterInstance {
    pub asset_tag: String,
    pub position: [f32; 3],
    pub yaw_deg: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LootSpawnPoint {
    pub id: EntityUuid,
    pub resource_kind: String,
    pub position: [f32; 3],
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactionTerritorySeed {
    pub faction_id: FactionId,
    pub name: String,
    pub center: [f32; 3],
    pub influence_radius: f32,
    pub traits: Vec<String>,
}

/// Deterministic chunk generation output produced solely from `(seed, generator_version, chunk)`
/// and the `WorldGenGraph` configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldGenOutput {
    pub seed: u64,
    pub generator_version: u32,
    pub chunk: ChunkCoord,
    pub terrain: TerrainChunk,
    pub biomes: Vec<BiomeId>,
    pub temperature_map: Vec<f32>,
    pub moisture_map: Vec<f32>,
    pub settlements: Vec<SettlementSite>,
    pub roads: Vec<RoadSpline>,
    pub buildings: Vec<BuildingFootprint>,
    pub vegetation: Vec<ScatterInstance>,
    pub resource_loot: Vec<LootSpawnPoint>,
    pub faction_territories: Vec<FactionTerritorySeed>,
    pub output_digest: u64,
}

/// Directed acyclic node graph for deterministic procedural world generation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldGenGraph {
    pub seed: u64,
    pub generator_version: u32,
    pub nodes: Vec<WorldGenNode>,
}

impl WorldGenGraph {
    #[must_use]
    pub fn new(seed: u64, generator_version: u32) -> Self {
        Self {
            seed,
            generator_version,
            nodes: Vec::new(),
        }
    }

    /// Creates a standard 10-stage deterministic world generation pipeline.
    #[must_use]
    pub fn default_pipeline(seed: u64, generator_version: u32) -> Self {
        let mut graph = Self::new(seed, generator_version);
        graph.nodes = vec![
            WorldGenNode::new("noise", WorldGenNodeKind::SeedNoise, vec![])
                .with_param("frequency", 0.018)
                .with_param("amplitude", 24.0),
            WorldGenNode::new(
                "climate",
                WorldGenNodeKind::ClimateMap,
                vec!["noise".into()],
            )
            .with_param("climate_scale", 0.006),
            WorldGenNode::new(
                "biomes",
                WorldGenNodeKind::BiomeClassifier,
                vec!["noise".into(), "climate".into()],
            ),
            WorldGenNode::new(
                "terrain",
                WorldGenNodeKind::TerrainShaper,
                vec!["noise".into(), "biomes".into()],
            )
            .with_param("base_elevation", 4.0),
            WorldGenNode::new(
                "settlements",
                WorldGenNodeKind::SettlementPlacer,
                vec!["terrain".into(), "biomes".into()],
            )
            .with_param("settlement_chance", 0.55),
            WorldGenNode::new(
                "roads",
                WorldGenNodeKind::RoadNetwork,
                vec!["terrain".into(), "settlements".into()],
            ),
            WorldGenNode::new(
                "buildings",
                WorldGenNodeKind::BuildingLayout,
                vec!["terrain".into(), "settlements".into(), "roads".into()],
            ),
            WorldGenNode::new(
                "vegetation",
                WorldGenNodeKind::VegetationScatter,
                vec![
                    "terrain".into(),
                    "biomes".into(),
                    "roads".into(),
                    "buildings".into(),
                ],
            )
            .with_param("density", 0.35),
            WorldGenNode::new(
                "loot",
                WorldGenNodeKind::ResourceLootScatter,
                vec!["terrain".into(), "biomes".into(), "buildings".into()],
            )
            .with_param("density", 0.25),
            WorldGenNode::new(
                "factions",
                WorldGenNodeKind::FactionSeed,
                vec!["settlements".into()],
            ),
        ];
        graph
    }

    /// Validates unique node IDs, valid input references, and acyclic DAG ordering.
    pub fn validate(&self) -> EngineResult<Vec<usize>> {
        let mut id_to_idx: BTreeMap<&str, usize> = BTreeMap::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            if node.id.trim().is_empty() {
                return Err(EngineError::validation("WorldGenNode id cannot be empty"));
            }
            if id_to_idx.insert(node.id.as_str(), idx).is_some() {
                return Err(EngineError::validation(format!(
                    "Duplicate WorldGenNode id '{}'",
                    node.id
                )));
            }
        }

        // Kahn's topological sort for cycle detection and deterministic execution order.
        let count = self.nodes.len();
        let mut in_degree = vec![0usize; count];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); count];

        for (idx, node) in self.nodes.iter().enumerate() {
            let mut seen_inputs = BTreeSet::new();
            for input_id in &node.inputs {
                let Some(&dep_idx) = id_to_idx.get(input_id.as_str()) else {
                    return Err(EngineError::validation(format!(
                        "WorldGenNode '{}' references unknown input '{}'",
                        node.id, input_id
                    )));
                };
                if dep_idx == idx {
                    return Err(EngineError::validation(format!(
                        "WorldGenNode '{}' cannot depend on itself",
                        node.id
                    )));
                }
                if seen_inputs.insert(dep_idx) {
                    in_degree[idx] += 1;
                    dependents[dep_idx].push(idx);
                }
            }
        }

        let mut ready: Vec<usize> = in_degree
            .iter()
            .enumerate()
            .filter_map(|(idx, &deg)| if deg == 0 { Some(idx) } else { None })
            .collect();
        let mut order = Vec::with_capacity(count);

        let mut cursor = 0usize;
        while cursor < ready.len() {
            let current = ready[cursor];
            cursor += 1;
            order.push(current);
            for &next in &dependents[current] {
                in_degree[next] -= 1;
                if in_degree[next] == 0 {
                    ready.push(next);
                }
            }
        }

        if order.len() != count {
            return Err(EngineError::validation(
                "WorldGenGraph contains a dependency cycle",
            ));
        }
        Ok(order)
    }

    /// Generates an entire chunk deterministically from `(self.seed, self.generator_version, coord)`.
    pub fn generate_chunk(&self, coord: ChunkCoord) -> EngineResult<WorldGenOutput> {
        let order = self.validate()?;
        let chunk_seed = derive_chunk_seed(self.seed, self.generator_version, coord);

        let mut noise_field = vec![0.0f32; CHUNK_SAMPLE_COUNT];
        let mut ridge_field = vec![0.0f32; CHUNK_SAMPLE_COUNT];
        let mut temperature_map = vec![0.5f32; CHUNK_SAMPLE_COUNT];
        let mut moisture_map = vec![0.5f32; CHUNK_SAMPLE_COUNT];
        let mut biomes = vec![BiomeId::Grassland; CHUNK_SAMPLE_COUNT];
        let mut terrain = TerrainChunk::new(coord);
        let mut settlements: Vec<SettlementSite> = Vec::new();
        let mut roads: Vec<RoadSpline> = Vec::new();
        let mut buildings: Vec<BuildingFootprint> = Vec::new();
        let mut vegetation: Vec<ScatterInstance> = Vec::new();
        let mut resource_loot: Vec<LootSpawnPoint> = Vec::new();
        let mut faction_territories: Vec<FactionTerritorySeed> = Vec::new();

        for node_idx in order {
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if !node.enabled {
                continue;
            }
            match node.kind {
                WorldGenNodeKind::SeedNoise => {
                    let freq = node.param_f32("frequency", 0.018).max(0.001);
                    let amp = node.param_f32("amplitude", 24.0);
                    let n_seed = derive_stage_seed(chunk_seed, 1);
                    for lz in 0..CHUNK_GRID_SIZE {
                        for lx in 0..CHUNK_GRID_SIZE {
                            let wx = (coord.x * CHUNK_GRID_SIZE as i32 + lx as i32) as f32;
                            let wz = (coord.z * CHUNK_GRID_SIZE as i32 + lz as i32) as f32;
                            let idx = lz * CHUNK_GRID_SIZE + lx;
                            let base = fbm_2d(wx * freq, wz * freq, n_seed, 4);
                            let ridge = 1.0
                                - fbm_2d(wx * freq * 1.7, wz * freq * 1.7, n_seed ^ 0x517c_c1b7, 3)
                                    .abs();
                            noise_field[idx] = base * amp;
                            ridge_field[idx] = ridge * (amp * 0.45);
                        }
                    }
                }
                WorldGenNodeKind::ClimateMap => {
                    let scale = node.param_f32("climate_scale", 0.006).max(0.0005);
                    let c_seed =
                        derive_stage_seed(self.seed ^ u64::from(self.generator_version), 2);
                    for lz in 0..CHUNK_GRID_SIZE {
                        for lx in 0..CHUNK_GRID_SIZE {
                            let wx = (coord.x * CHUNK_GRID_SIZE as i32 + lx as i32) as f32;
                            let wz = (coord.z * CHUNK_GRID_SIZE as i32 + lz as i32) as f32;
                            let idx = lz * CHUNK_GRID_SIZE + lx;
                            let elev_norm = (noise_field[idx] / 30.0).clamp(-1.0, 1.0);
                            let temp = ((fbm_2d(wx * scale, wz * scale, c_seed, 3) + 1.0) * 0.5
                                - elev_norm * 0.25)
                                .clamp(0.0, 1.0);
                            let moist = ((fbm_2d(
                                wx * scale + 131.7,
                                wz * scale - 73.1,
                                c_seed ^ 0x9e37,
                                3,
                            ) + 1.0)
                                * 0.5)
                                .clamp(0.0, 1.0);
                            temperature_map[idx] = temp;
                            moisture_map[idx] = moist;
                        }
                    }
                }
                WorldGenNodeKind::BiomeClassifier => {
                    for idx in 0..CHUNK_SAMPLE_COUNT {
                        let elev = noise_field[idx] + ridge_field[idx] * 0.5;
                        let temp = temperature_map[idx];
                        let moist = moisture_map[idx];
                        biomes[idx] = classify_biome(elev, temp, moist);
                    }
                }
                WorldGenNodeKind::TerrainShaper => {
                    let base_elev = node.param_f32("base_elevation", 4.0);
                    for lz in 0..CHUNK_GRID_SIZE {
                        for lx in 0..CHUNK_GRID_SIZE {
                            let idx = lz * CHUNK_GRID_SIZE + lx;
                            let biome = biomes[idx];
                            let raw_h = base_elev + noise_field[idx] + ridge_field[idx];
                            let shaped_h = match biome {
                                BiomeId::Coast => raw_h * 0.35 - 1.5,
                                BiomeId::Wetland => raw_h * 0.25 + 0.5,
                                BiomeId::Grassland => raw_h * 0.65 + 2.0,
                                BiomeId::TemperateForest => raw_h * 0.8 + 4.0,
                                BiomeId::Highland => raw_h * 1.25 + 14.0,
                                BiomeId::Arid => raw_h * 0.75 + 3.0,
                                BiomeId::Tundra => raw_h * 0.9 + 8.0,
                            };
                            terrain.set_height(lx, lz, shaped_h)?;
                            let splat = splat_for_biome(biome);
                            terrain.set_splat(lx, lz, splat)?;
                        }
                    }
                }
                WorldGenNodeKind::SettlementPlacer => {
                    let chance = node.param_f32("settlement_chance", 0.55).clamp(0.0, 1.0);
                    let mut rng = DeterministicRng::from_seed(derive_stage_seed(chunk_seed, 5));
                    if rng.next_f32() <= chance {
                        let lx = 16 + rng.range_u64(32) as usize;
                        let lz = 16 + rng.range_u64(32) as usize;
                        let idx = lz * CHUNK_GRID_SIZE + lx;
                        if !matches!(biomes[idx], BiomeId::Coast) {
                            let wx = (coord.x * CHUNK_GRID_SIZE as i32 + lx as i32) as f32;
                            let wz = (coord.z * CHUNK_GRID_SIZE as i32 + lz as i32) as f32;
                            let wy = terrain.get_height(lx, lz).unwrap_or(0.0);
                            let archetypes = ["Hamlet", "Outpost", "MarketTown", "Crossroads"];
                            let archetype_idx = rng.range_u64(archetypes.len() as u64) as usize;
                            let archetype = archetypes[archetype_idx].to_string();
                            let id = EntityUuid::from_seed_and_index(chunk_seed, 5001);
                            let radius = rng.range_f32(10.0, 18.0);
                            let capacity = 8 + rng.range_u64(24) as u32;
                            settlements.push(SettlementSite {
                                id,
                                name: format!("{archetype}_{}_{}", coord.x, coord.z),
                                archetype,
                                center: [wx, wy, wz],
                                radius,
                                capacity,
                            });
                        }
                    }
                }
                WorldGenNodeKind::RoadNetwork => {
                    let chunk_origin_x = (coord.x * CHUNK_GRID_SIZE as i32) as f32;
                    let chunk_origin_z = (coord.z * CHUNK_GRID_SIZE as i32) as f32;
                    let mid_y = terrain.get_height(32, 32).unwrap_or(0.0);
                    if let Some(site) = settlements.first() {
                        let start_y = terrain.get_height(0, 32).unwrap_or(mid_y);
                        let end_y = terrain.get_height(63, 32).unwrap_or(mid_y);
                        roads.push(RoadSpline {
                            id: format!("road_{}_{}_ew", coord.x, coord.z),
                            name: "Regional Road".to_string(),
                            control_points: vec![
                                [chunk_origin_x, start_y, chunk_origin_z + 32.0],
                                site.center,
                                [chunk_origin_x + 63.0, end_y, chunk_origin_z + 32.0],
                            ],
                            width: 4.0,
                            shoulder_width: 1.5,
                            material_channel: 2,
                        });
                        // Paint road splat along road centerline inside the chunk.
                        for lx in 0..CHUNK_GRID_SIZE {
                            let wx = chunk_origin_x + lx as f32;
                            for lz in 28..=36 {
                                let wz = chunk_origin_z + lz as f32;
                                if let Some(road) = roads.last()
                                    && let Some((dist, road_y)) =
                                        road.closest_distance_and_height(wx, wz)
                                    && dist <= 2.5
                                {
                                    let _ = terrain.set_height(lx, lz, road_y);
                                    let _ = terrain.set_splat(lx, lz, [0.1, 0.1, 0.8, 0.0]);
                                }
                            }
                        }
                    }
                }
                WorldGenNodeKind::BuildingLayout => {
                    let mut rng = DeterministicRng::from_seed(derive_stage_seed(chunk_seed, 7));
                    let archetypes = ["TimberHall", "Workshop", "Storehouse", "Watchtower"];
                    for (s_idx, site) in settlements.iter().enumerate() {
                        let count = 2 + rng.range_u64(3) as usize;
                        for b_idx in 0..count {
                            let angle = (b_idx as f32 / count as f32) * std::f32::consts::TAU
                                + rng.range_f32(-0.2, 0.2);
                            let dist = rng.range_f32(5.0, site.radius.max(6.0));
                            let bx = (site.center[0] + angle.cos() * dist).clamp(
                                (coord.x * CHUNK_GRID_SIZE as i32 + 2) as f32,
                                (coord.x * CHUNK_GRID_SIZE as i32 + 61) as f32,
                            );
                            let bz = (site.center[2] + angle.sin() * dist).clamp(
                                (coord.z * CHUNK_GRID_SIZE as i32 + 2) as f32,
                                (coord.z * CHUNK_GRID_SIZE as i32 + 61) as f32,
                            );
                            let lx = (bx - (coord.x * CHUNK_GRID_SIZE as i32) as f32)
                                .round()
                                .clamp(0.0, 63.0) as usize;
                            let lz = (bz - (coord.z * CHUNK_GRID_SIZE as i32) as f32)
                                .round()
                                .clamp(0.0, 63.0) as usize;
                            let by = terrain.get_height(lx, lz).unwrap_or(site.center[1]);
                            let arch_idx = rng.range_u64(archetypes.len() as u64) as usize;
                            buildings.push(BuildingFootprint {
                                id: EntityUuid::from_seed_and_index(
                                    chunk_seed,
                                    7000 + (s_idx as u64) * 32 + (b_idx as u64),
                                ),
                                archetype: archetypes[arch_idx].to_string(),
                                position: [bx, by, bz],
                                yaw_deg: rng.range_f32(0.0, 360.0),
                                size: [6.0, 4.0, 6.0],
                            });
                        }
                    }
                }
                WorldGenNodeKind::VegetationScatter => {
                    let density = node.param_f32("density", 0.35).clamp(0.0, 1.0);
                    let mut rng = DeterministicRng::from_seed(derive_stage_seed(chunk_seed, 8));
                    let target_attempts = (density * 64.0).round() as usize;
                    for _ in 0..target_attempts {
                        let lx = rng.range_u64(CHUNK_GRID_SIZE as u64) as usize;
                        let lz = rng.range_u64(CHUNK_GRID_SIZE as u64) as usize;
                        let idx = lz * CHUNK_GRID_SIZE + lx;
                        let biome = biomes[idx];
                        let tag = match biome {
                            BiomeId::TemperateForest => "tree_broadleaf",
                            BiomeId::Grassland => "shrub_meadow",
                            BiomeId::Highland => "pine_alpine",
                            BiomeId::Wetland => "reed_marsh",
                            BiomeId::Arid => "scrub_arid",
                            BiomeId::Tundra => "spruce_boreal",
                            BiomeId::Coast => continue,
                        };
                        let wx = (coord.x * CHUNK_GRID_SIZE as i32 + lx as i32) as f32
                            + rng.range_f32(0.1, 0.9);
                        let wz = (coord.z * CHUNK_GRID_SIZE as i32 + lz as i32) as f32
                            + rng.range_f32(0.1, 0.9);
                        let blocked_by_building = buildings.iter().any(|b| {
                            (b.position[0] - wx).abs() < 4.5 && (b.position[2] - wz).abs() < 4.5
                        });
                        if blocked_by_building {
                            continue;
                        }
                        let wy = terrain.get_height(lx, lz).unwrap_or(0.0);
                        vegetation.push(ScatterInstance {
                            asset_tag: tag.to_string(),
                            position: [wx, wy, wz],
                            yaw_deg: rng.range_f32(0.0, 360.0),
                            scale: rng.range_f32(0.75, 1.35),
                        });
                    }
                }
                WorldGenNodeKind::ResourceLootScatter => {
                    let density = node.param_f32("density", 0.25).clamp(0.0, 1.0);
                    let mut rng = DeterministicRng::from_seed(derive_stage_seed(chunk_seed, 9));
                    let count = (density * 16.0).round() as usize;
                    for i in 0..count {
                        let lx = rng.range_u64(CHUNK_GRID_SIZE as u64) as usize;
                        let lz = rng.range_u64(CHUNK_GRID_SIZE as u64) as usize;
                        let idx = lz * CHUNK_GRID_SIZE + lx;
                        let resource_kind = match biomes[idx] {
                            BiomeId::Highland => "mineral_ore",
                            BiomeId::TemperateForest => "timber_bundle",
                            BiomeId::Wetland => "plant_fiber",
                            BiomeId::Arid => "salvage_scrap",
                            _ => "supply_cache",
                        };
                        let wx = (coord.x * CHUNK_GRID_SIZE as i32 + lx as i32) as f32;
                        let wz = (coord.z * CHUNK_GRID_SIZE as i32 + lz as i32) as f32;
                        let wy = terrain.get_height(lx, lz).unwrap_or(0.0);
                        resource_loot.push(LootSpawnPoint {
                            id: EntityUuid::from_seed_and_index(chunk_seed, 9000 + i as u64),
                            resource_kind: resource_kind.to_string(),
                            position: [wx, wy, wz],
                            quantity: 1 + rng.range_u64(5) as u32,
                        });
                    }
                }
                WorldGenNodeKind::FactionSeed => {
                    // Deterministic region-level faction territory so neighboring chunks agree.
                    let region_x = coord.x.div_euclid(4);
                    let region_z = coord.z.div_euclid(4);
                    let region_seed = derive_chunk_seed(
                        self.seed,
                        self.generator_version,
                        ChunkCoord::new(region_x, region_z),
                    );
                    let mut rng = DeterministicRng::from_seed(derive_stage_seed(region_seed, 10));
                    let traits_pool = [
                        "Mercantile",
                        "Agrarian",
                        "Industrial",
                        "Frontier",
                        "Scholarly",
                    ];
                    let t1 = traits_pool[rng.range_u64(traits_pool.len() as u64) as usize];
                    let t2 = traits_pool[rng.range_u64(traits_pool.len() as u64) as usize];
                    let uuid = EntityUuid::from_seed_and_index(region_seed, 10_001);
                    let faction_id = FactionId(uuid.0);
                    let cx = (region_x * 4 * CHUNK_GRID_SIZE as i32 + 128) as f32;
                    let cz = (region_z * 4 * CHUNK_GRID_SIZE as i32 + 128) as f32;
                    let mut traits = vec![t1.to_string()];
                    if t2 != t1 {
                        traits.push(t2.to_string());
                    }
                    faction_territories.push(FactionTerritorySeed {
                        faction_id,
                        name: format!("Faction_{}_{}", region_x, region_z),
                        center: [cx, 0.0, cz],
                        influence_radius: 192.0,
                        traits,
                    });
                }
            }
        }

        let output_digest = compute_output_digest(
            self.seed,
            self.generator_version,
            coord,
            &terrain,
            &settlements,
            &buildings,
            &vegetation,
            &resource_loot,
        );

        Ok(WorldGenOutput {
            seed: self.seed,
            generator_version: self.generator_version,
            chunk: coord,
            terrain,
            biomes,
            temperature_map,
            moisture_map,
            settlements,
            roads,
            buildings,
            vegetation,
            resource_loot,
            faction_territories,
            output_digest,
        })
    }
}

fn derive_chunk_seed(seed: u64, generator_version: u32, coord: ChunkCoord) -> u64 {
    let mut h = seed ^ (u64::from(generator_version).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    h = mix_u64(h ^ (coord.x as i64 as u64));
    h = mix_u64(h ^ (coord.z as i64 as u64).rotate_left(21));
    h = mix_u64(h ^ (coord.layer as i64 as u64).rotate_left(43));
    h
}

fn derive_stage_seed(base_seed: u64, stage_id: u64) -> u64 {
    mix_u64(base_seed ^ stage_id.wrapping_mul(0xbf58_476d_1ce4_e5b9))
}

fn mix_u64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn hash_2d_to_f32(ix: i32, iz: i32, seed: u64) -> f32 {
    let x = (ix as i64 as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    let z = (iz as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mixed = mix_u64(seed ^ x ^ z.rotate_left(17));
    let norm = ((mixed >> 40) as f32) / ((1u32 << 24) as f32);
    norm * 2.0 - 1.0
}

fn smooth_noise_2d(x: f32, z: f32, seed: u64) -> f32 {
    let x0 = x.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = x - x0 as f32;
    let fz = z - z0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);

    let n00 = hash_2d_to_f32(x0, z0, seed);
    let n10 = hash_2d_to_f32(x0 + 1, z0, seed);
    let n01 = hash_2d_to_f32(x0, z0 + 1, seed);
    let n11 = hash_2d_to_f32(x0 + 1, z0 + 1, seed);

    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sz
}

fn fbm_2d(x: f32, z: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut max_amp = 0.0f32;
    for oct in 0..octaves {
        let oct_seed = derive_stage_seed(seed, u64::from(oct) + 100);
        sum += smooth_noise_2d(x * freq, z * freq, oct_seed) * amp;
        max_amp += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    if max_amp > 0.0 { sum / max_amp } else { 0.0 }
}

fn classify_biome(elev: f32, temp: f32, moist: f32) -> BiomeId {
    if elev < -4.0 {
        BiomeId::Coast
    } else if elev > 14.0 {
        if temp < 0.35 {
            BiomeId::Tundra
        } else {
            BiomeId::Highland
        }
    } else if temp < 0.25 {
        BiomeId::Tundra
    } else if moist > 0.72 && elev < 4.0 {
        BiomeId::Wetland
    } else if temp > 0.68 && moist < 0.35 {
        BiomeId::Arid
    } else if moist > 0.52 {
        BiomeId::TemperateForest
    } else {
        BiomeId::Grassland
    }
}

fn splat_for_biome(biome: BiomeId) -> [f32; 4] {
    let raw = match biome {
        BiomeId::Grassland => [0.85, 0.15, 0.0, 0.0],
        BiomeId::TemperateForest => [0.7, 0.2, 0.0, 0.1],
        BiomeId::Highland => [0.15, 0.75, 0.0, 0.1],
        BiomeId::Wetland => [0.4, 0.1, 0.0, 0.5],
        BiomeId::Arid => [0.1, 0.3, 0.6, 0.0],
        BiomeId::Tundra => [0.2, 0.3, 0.0, 0.5],
        BiomeId::Coast => [0.05, 0.15, 0.8, 0.0],
    };
    normalize_splat(raw)
}

#[allow(clippy::too_many_arguments)]
fn compute_output_digest(
    seed: u64,
    generator_version: u32,
    coord: ChunkCoord,
    terrain: &TerrainChunk,
    settlements: &[SettlementSite],
    buildings: &[BuildingFootprint],
    vegetation: &[ScatterInstance],
    loot: &[LootSpawnPoint],
) -> u64 {
    let mut acc = derive_chunk_seed(seed, generator_version, coord);
    for h in &terrain.heights {
        acc = mix_u64(acc ^ u64::from(h.to_bits()));
    }
    acc = mix_u64(acc ^ settlements.len() as u64);
    acc = mix_u64(acc ^ buildings.len() as u64);
    acc = mix_u64(acc ^ vegetation.len() as u64);
    acc = mix_u64(acc ^ loot.len() as u64);
    acc
}
