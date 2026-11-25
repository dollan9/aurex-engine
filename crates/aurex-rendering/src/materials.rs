#![forbid(unsafe_code)]

use crate::geometry::GpuVertex;
use crate::pbr::sanitize_scalar;
use aurex_core::AssetId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Supported node types in a data-driven PBR material graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialNodeKind {
    TextureSample,
    ColorConstant,
    Scalar,
    Multiply,
    Lerp,
    Fresnel,
    PbrOutput,
}

/// Single node inside a `MaterialGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialNode {
    pub id: u32,
    pub kind: MaterialNodeKind,
    pub label: String,
    pub color: [f32; 4],
    pub scalar: f32,
    pub texture_asset: Option<AssetId>,
}

impl MaterialNode {
    #[must_use]
    pub fn color_constant(id: u32, color: [f32; 4]) -> Self {
        Self {
            id,
            kind: MaterialNodeKind::ColorConstant,
            label: "Color".to_string(),
            color,
            scalar: 1.0,
            texture_asset: None,
        }
    }

    #[must_use]
    pub fn scalar(id: u32, value: f32) -> Self {
        Self {
            id,
            kind: MaterialNodeKind::Scalar,
            label: "Scalar".to_string(),
            color: [value, value, value, 1.0],
            scalar: value,
            texture_asset: None,
        }
    }

    #[must_use]
    pub fn pbr_output(id: u32) -> Self {
        Self {
            id,
            kind: MaterialNodeKind::PbrOutput,
            label: "PBR Output".to_string(),
            color: [0.78, 0.80, 0.84, 1.0],
            scalar: 0.0,
            texture_asset: None,
        }
    }
}

/// Directed link between an output slot of one node and an input slot of another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialConnection {
    pub from_node: u32,
    pub from_slot: String,
    pub to_node: u32,
    pub to_slot: String,
}

/// Evaluated scalar and color PBR parameters consumed by the GPU shader uniform.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaterialParams {
    pub albedo: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: f32,
}

impl Default for MaterialParams {
    fn default() -> Self {
        Self {
            albedo: [0.78, 0.80, 0.84, 1.0],
            metallic: 0.1,
            roughness: 0.55,
            emissive: 0.0,
        }
    }
}

/// Serializable node-based PBR material definition.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MaterialGraph {
    pub nodes: Vec<MaterialNode>,
    pub connections: Vec<MaterialConnection>,
}

impl MaterialGraph {
    /// Evaluate the graph into final `MaterialParams` starting from the first `PbrOutput` node.
    #[must_use]
    pub fn evaluate_pbr_params(&self) -> MaterialParams {
        let Some(output_node) = self
            .nodes
            .iter()
            .find(|n| n.kind == MaterialNodeKind::PbrOutput)
        else {
            return MaterialParams::default();
        };

        let mut visited = HashSet::new();
        let defaults = MaterialParams::default();

        let raw_albedo = self
            .eval_input_rgba(output_node.id, &["albedo", "base_color"], &mut visited)
            .unwrap_or(output_node.color);
        let albedo = [
            sanitize_scalar(raw_albedo[0], 0.0, 1.0, defaults.albedo[0]),
            sanitize_scalar(raw_albedo[1], 0.0, 1.0, defaults.albedo[1]),
            sanitize_scalar(raw_albedo[2], 0.0, 1.0, defaults.albedo[2]),
            sanitize_scalar(raw_albedo[3], 0.0, 1.0, defaults.albedo[3]),
        ];
        let metallic = sanitize_scalar(
            self.eval_input_scalar(output_node.id, &["metallic"], &mut visited)
                .unwrap_or(defaults.metallic),
            0.0,
            1.0,
            defaults.metallic,
        );
        let roughness = sanitize_scalar(
            self.eval_input_scalar(output_node.id, &["roughness"], &mut visited)
                .unwrap_or(defaults.roughness),
            0.05,
            1.0,
            defaults.roughness,
        );
        let emissive = sanitize_scalar(
            self.eval_input_scalar(output_node.id, &["emissive"], &mut visited)
                .unwrap_or(output_node.scalar),
            0.0,
            1.0e4,
            0.0,
        );

        MaterialParams {
            albedo,
            metallic,
            roughness,
            emissive,
        }
    }

    fn find_node(&self, id: u32) -> Option<&MaterialNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn find_source_node(&self, to_node: u32, slots: &[&str]) -> Option<u32> {
        self.connections
            .iter()
            .find(|c| {
                c.to_node == to_node
                    && slots
                        .iter()
                        .any(|slot| c.to_slot.eq_ignore_ascii_case(slot))
            })
            .map(|c| c.from_node)
    }

    fn eval_input_rgba(
        &self,
        node_id: u32,
        slots: &[&str],
        visited: &mut HashSet<u32>,
    ) -> Option<[f32; 4]> {
        let src_id = self.find_source_node(node_id, slots)?;
        Some(self.eval_node_rgba(src_id, visited))
    }

    fn eval_input_scalar(
        &self,
        node_id: u32,
        slots: &[&str],
        visited: &mut HashSet<u32>,
    ) -> Option<f32> {
        let src_id = self.find_source_node(node_id, slots)?;
        Some(self.eval_node_scalar(src_id, visited))
    }

    fn eval_node_rgba(&self, node_id: u32, visited: &mut HashSet<u32>) -> [f32; 4] {
        if !visited.insert(node_id) {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let result = match self.find_node(node_id) {
            None => [1.0, 1.0, 1.0, 1.0],
            Some(node) => match node.kind {
                MaterialNodeKind::ColorConstant
                | MaterialNodeKind::TextureSample
                | MaterialNodeKind::PbrOutput => node.color,
                MaterialNodeKind::Scalar => [node.scalar, node.scalar, node.scalar, 1.0],
                MaterialNodeKind::Multiply => {
                    let a = self
                        .eval_input_rgba(node.id, &["a", "lhs"], visited)
                        .unwrap_or(node.color);
                    let b = self
                        .eval_input_rgba(node.id, &["b", "rhs"], visited)
                        .unwrap_or([node.scalar, node.scalar, node.scalar, 1.0]);
                    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
                }
                MaterialNodeKind::Lerp => {
                    let a = self
                        .eval_input_rgba(node.id, &["a"], visited)
                        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    let b = self
                        .eval_input_rgba(node.id, &["b"], visited)
                        .unwrap_or(node.color);
                    let t = self
                        .eval_input_scalar(node.id, &["t", "alpha", "factor"], visited)
                        .unwrap_or(node.scalar)
                        .clamp(0.0, 1.0);
                    [
                        a[0] + (b[0] - a[0]) * t,
                        a[1] + (b[1] - a[1]) * t,
                        a[2] + (b[2] - a[2]) * t,
                        a[3] + (b[3] - a[3]) * t,
                    ]
                }
                MaterialNodeKind::Fresnel => {
                    let v = self.eval_node_scalar(node.id, visited);
                    [v, v, v, 1.0]
                }
            },
        };
        visited.remove(&node_id);
        result
    }

    fn eval_node_scalar(&self, node_id: u32, visited: &mut HashSet<u32>) -> f32 {
        if !visited.insert(node_id) {
            return 0.0;
        }
        let result = match self.find_node(node_id) {
            None => 0.0,
            Some(node) => match node.kind {
                MaterialNodeKind::Scalar | MaterialNodeKind::PbrOutput => node.scalar,
                MaterialNodeKind::ColorConstant | MaterialNodeKind::TextureSample => {
                    (node.color[0] + node.color[1] + node.color[2]) / 3.0
                }
                MaterialNodeKind::Multiply => {
                    let a = self
                        .eval_input_scalar(node.id, &["a", "lhs"], visited)
                        .unwrap_or(1.0);
                    let b = self
                        .eval_input_scalar(node.id, &["b", "rhs"], visited)
                        .unwrap_or(node.scalar);
                    a * b
                }
                MaterialNodeKind::Lerp => {
                    let a = self
                        .eval_input_scalar(node.id, &["a"], visited)
                        .unwrap_or(0.0);
                    let b = self
                        .eval_input_scalar(node.id, &["b"], visited)
                        .unwrap_or(1.0);
                    let t = self
                        .eval_input_scalar(node.id, &["t", "alpha", "factor"], visited)
                        .unwrap_or(node.scalar)
                        .clamp(0.0, 1.0);
                    a + (b - a) * t
                }
                MaterialNodeKind::Fresnel => {
                    let power = self
                        .eval_input_scalar(node.id, &["power", "exponent"], visited)
                        .unwrap_or(node.scalar.max(1.0));
                    let cos_theta = self
                        .eval_input_scalar(node.id, &["cos_theta", "n_dot_v"], visited)
                        .unwrap_or(0.5)
                        .clamp(0.0, 1.0);
                    (1.0 - cos_theta).powf(power)
                }
            },
        };
        visited.remove(&node_id);
        result
    }
}

/// Configuration for a CPU-simulated particle emitter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEmitterConfig {
    pub max_particles: usize,
    pub emit_rate: f32,
    pub lifetime_secs: f32,
    pub initial_speed: f32,
    pub spread_rad: f32,
    pub gravity: [f32; 3],
    pub start_size: f32,
    pub end_size: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
}

impl Default for ParticleEmitterConfig {
    fn default() -> Self {
        Self {
            max_particles: 256,
            emit_rate: 32.0,
            lifetime_secs: 1.5,
            initial_speed: 3.0,
            spread_rad: 0.45,
            gravity: [0.0, -4.0, 0.0],
            start_size: 0.25,
            end_size: 0.05,
            start_color: [1.0, 0.8, 0.35, 1.0],
            end_color: [0.4, 0.2, 0.1, 0.0],
        }
    }
}

/// Live state of an active particle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Particle {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub age: f32,
    pub lifetime: f32,
    pub size: f32,
    pub color: [f32; 4],
}

/// Deterministic CPU particle system runtime with camera-facing billboard mesh builder.
#[derive(Debug, Clone)]
pub struct ParticleSystemRuntime {
    pub config: ParticleEmitterConfig,
    pub origin: [f32; 3],
    pub particles: Vec<Particle>,
    pub emit_accumulator: f32,
    rng_state: u64,
}

impl ParticleSystemRuntime {
    #[must_use]
    pub fn new(config: ParticleEmitterConfig, origin: [f32; 3]) -> Self {
        Self {
            config,
            origin,
            particles: Vec::new(),
            emit_accumulator: 0.0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.particles.len()
    }

    /// Advance particle simulation by `dt_secs`, retiring expired particles and emitting new ones.
    pub fn step(&mut self, dt_secs: f32) {
        let dt = dt_secs.max(0.0);
        if dt <= 0.0 {
            return;
        }

        let gravity = Vec3::from_array(self.config.gravity);
        let start_size = self.config.start_size;
        let end_size = self.config.end_size;
        let start_color = self.config.start_color;
        let end_color = self.config.end_color;

        self.particles.retain_mut(|p| {
            p.age += dt;
            if p.age >= p.lifetime {
                return false;
            }
            let vel = Vec3::from_array(p.velocity) + gravity * dt;
            let pos = Vec3::from_array(p.position) + vel * dt;
            p.velocity = vel.to_array();
            p.position = pos.to_array();

            let t = (p.age / p.lifetime.max(1e-5)).clamp(0.0, 1.0);
            p.size = start_size + (end_size - start_size) * t;
            for i in 0..4 {
                p.color[i] = start_color[i] + (end_color[i] - start_color[i]) * t;
            }
            true
        });

        self.emit_accumulator += self.config.emit_rate.max(0.0) * dt;
        let to_emit = self.emit_accumulator.floor() as usize;
        if to_emit > 0 {
            self.emit_accumulator -= to_emit as f32;
            let lifetime = self.config.lifetime_secs.max(0.05);
            for _ in 0..to_emit {
                if self.particles.len() >= self.config.max_particles {
                    break;
                }
                let rx = (self.next_unit_f32() * 2.0 - 1.0) * self.config.spread_rad;
                let rz = (self.next_unit_f32() * 2.0 - 1.0) * self.config.spread_rad;
                let dir = Vec3::new(rx.sin(), 1.0, rz.sin()).normalize_or_zero();
                let vel = dir * self.config.initial_speed;
                self.particles.push(Particle {
                    position: self.origin,
                    velocity: vel.to_array(),
                    age: 0.0,
                    lifetime,
                    size: self.config.start_size,
                    color: self.config.start_color,
                });
            }
        }
    }

    /// Generate camera-aligned quad vertices and triangle indices for all active particles.
    #[must_use]
    pub fn build_billboard_vertices(
        &self,
        camera_right: [f32; 3],
        camera_up: [f32; 3],
    ) -> (Vec<GpuVertex>, Vec<u32>) {
        let right = Vec3::from_array(camera_right).normalize_or_zero();
        let up = Vec3::from_array(camera_up).normalize_or_zero();
        let normal = right.cross(up).normalize_or_zero().to_array();

        let mut vertices = Vec::with_capacity(self.particles.len() * 4);
        let mut indices = Vec::with_capacity(self.particles.len() * 6);

        for (idx, p) in self.particles.iter().enumerate() {
            let center = Vec3::from_array(p.position);
            let half = p.size * 0.5;
            let r = right * half;
            let u = up * half;

            let corners = [
                (center - r - u, [0.0, 1.0]),
                (center + r - u, [1.0, 1.0]),
                (center + r + u, [1.0, 0.0]),
                (center - r + u, [0.0, 0.0]),
            ];
            let base = (idx as u32) * 4;
            for (pos, uv) in corners {
                vertices.push(GpuVertex {
                    position: pos.to_array(),
                    normal,
                    uv,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        (vertices, indices)
    }

    fn next_unit_f32(&mut self) -> f32 {
        // SplitMix64 step
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let bits = (z >> 40) as u32;
        bits as f32 / ((1_u32 << 24) as f32)
    }
}
