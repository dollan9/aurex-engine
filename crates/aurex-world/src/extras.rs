#![forbid(unsafe_code)]

//! Genre-neutral world building blocks for future games:
//! 3D Catmull-Rom splines, deterministic procedural dungeon layouts,
//! and dynamic atmosphere / day-night weather state.

use aurex_core::DeterministicRng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Smooth 3D Catmull-Rom spline usable for camera rails, roads, rivers, or patrol paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spline3D {
    pub id: String,
    pub control_points: Vec<[f32; 3]>,
    pub closed: bool,
}

impl Spline3D {
    #[must_use]
    pub fn new(id: impl Into<String>, control_points: Vec<[f32; 3]>, closed: bool) -> Self {
        Self {
            id: id.into(),
            control_points,
            closed,
        }
    }

    /// Evaluates the interpolated world position at normalized parameter `t` in `0.0..=1.0`.
    #[must_use]
    pub fn sample_position(&self, t: f32) -> [f32; 3] {
        let n = self.control_points.len();
        if n == 0 {
            return [0.0, 0.0, 0.0];
        }
        if n == 1 {
            return self.control_points[0];
        }
        let segments = if self.closed { n } else { n - 1 };
        let t_clamped = if self.closed {
            t.rem_euclid(1.0)
        } else {
            t.clamp(0.0, 1.0)
        };
        let scaled = t_clamped * segments as f32;
        let seg = (scaled.floor() as usize).min(segments - 1);
        let local_t = scaled - seg as f32;

        let idx = |offset: isize| -> usize {
            let i = seg as isize + offset;
            if self.closed {
                i.rem_euclid(n as isize) as usize
            } else {
                i.clamp(0, (n - 1) as isize) as usize
            }
        };

        let p0 = self.control_points[idx(-1)];
        let p1 = self.control_points[idx(0)];
        let p2 = self.control_points[idx(1)];
        let p3 = self.control_points[idx(2)];

        catmull_rom(p0, p1, p2, p3, local_t)
    }

    /// Approximates normalized forward tangent direction at normalized `t`.
    #[must_use]
    pub fn sample_tangent(&self, t: f32) -> [f32; 3] {
        let eps = 0.005;
        let a = self.sample_position((t - eps).max(0.0));
        let b = self.sample_position((t + eps).min(1.0));
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let dz = b[2] - a[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        if len > 1e-6 {
            [dx / len, dy / len, dz / len]
        } else {
            [0.0, 0.0, 1.0]
        }
    }

    /// Computes total spline arc length in meters over `subdivisions` samples.
    #[must_use]
    pub fn arc_length(&self, subdivisions: usize) -> f32 {
        if self.control_points.len() < 2 {
            return 0.0;
        }
        let steps = subdivisions.max(4);
        let mut total = 0.0f32;
        let mut prev = self.sample_position(0.0);
        for i in 1..=steps {
            let curr = self.sample_position(i as f32 / steps as f32);
            let dx = curr[0] - prev[0];
            let dy = curr[1] - prev[1];
            let dz = curr[2] - prev[2];
            total += (dx * dx + dy * dy + dz * dz).sqrt();
            prev = curr;
        }
        total
    }
}

fn catmull_rom(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], t: f32) -> [f32; 3] {
    let t2 = t * t;
    let t3 = t2 * t;
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        out[c] = 0.5
            * ((2.0 * p1[c])
                + (-p0[c] + p2[c]) * t
                + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2
                + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * t3);
    }
    out
}

/// Registry holding named 3D splines in a world scene.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SplineSystem {
    pub splines: BTreeMap<String, Spline3D>,
}

impl SplineSystem {
    pub fn insert(&mut self, spline: Spline3D) {
        self.splines.insert(spline.id.clone(), spline);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Spline3D> {
        self.splines.get(id)
    }
}

/// Single room inside a procedurally generated dungeon layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DungeonRoom {
    pub id: usize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub kind: String,
}

impl DungeonRoom {
    #[must_use]
    pub fn center(&self) -> [i32; 2] {
        [self.x + self.width / 2, self.y + self.height / 2]
    }
}

/// L-shaped corridor linking two room centers in a generated dungeon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DungeonCorridor {
    pub from_room: usize,
    pub to_room: usize,
    pub points: Vec<[i32; 2]>,
}

/// Door connector placed at the perimeter of a connected dungeon room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DungeonDoor {
    pub grid_pos: [i32; 2],
    pub room_id: usize,
}

/// Deterministic modular dungeon / interior floorplan layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DungeonLayout {
    pub seed: u64,
    pub grid_size: [i32; 2],
    pub rooms: Vec<DungeonRoom>,
    pub corridors: Vec<DungeonCorridor>,
    pub doors: Vec<DungeonDoor>,
    pub spawn_points: Vec<[f32; 3]>,
}

/// Deterministic room-and-corridor procedural dungeon generator.
#[derive(Debug, Default, Clone, Copy)]
pub struct DungeonGenerator;

impl DungeonGenerator {
    #[must_use]
    pub fn generate(seed: u64, room_count: usize, grid_size: [i32; 2]) -> DungeonLayout {
        let mut rng = DeterministicRng::from_seed(seed);
        let max_w = grid_size[0].max(24);
        let max_h = grid_size[1].max(24);
        let target_rooms = room_count.max(1);
        let mut rooms: Vec<DungeonRoom> = Vec::new();

        for attempt in 0..(target_rooms * 12) {
            if rooms.len() >= target_rooms {
                break;
            }
            let rw = 4 + (rng.range_u64(5) as i32);
            let rh = 4 + (rng.range_u64(5) as i32);
            let rx = 1 + (rng.range_u64((max_w - rw - 2).max(1) as u64) as i32);
            let ry = 1 + (rng.range_u64((max_h - rh - 2).max(1) as u64) as i32);

            let overlaps = rooms.iter().any(|r| {
                rx < r.x + r.width + 1
                    && rx + rw + 1 > r.x
                    && ry < r.y + r.height + 1
                    && ry + rh + 1 > r.y
            });
            if !overlaps || attempt + 1 == target_rooms * 12 && rooms.is_empty() {
                let id = rooms.len();
                let kind = if id == 0 {
                    "entrance"
                } else if id + 1 == target_rooms {
                    "vault"
                } else {
                    "chamber"
                };
                rooms.push(DungeonRoom {
                    id,
                    x: rx,
                    y: ry,
                    width: rw,
                    height: rh,
                    kind: kind.to_string(),
                });
            }
        }

        let mut corridors = Vec::new();
        let mut doors = Vec::new();
        for i in 1..rooms.len() {
            let a = rooms[i - 1].center();
            let b = rooms[i].center();
            let points = vec![a, [b[0], a[1]], b];
            doors.push(DungeonDoor {
                grid_pos: [rooms[i - 1].x + rooms[i - 1].width, a[1]],
                room_id: rooms[i - 1].id,
            });
            doors.push(DungeonDoor {
                grid_pos: [b[0], rooms[i].y],
                room_id: rooms[i].id,
            });
            corridors.push(DungeonCorridor {
                from_room: rooms[i - 1].id,
                to_room: rooms[i].id,
                points,
            });
        }

        let spawn_points = rooms
            .iter()
            .map(|r| {
                let c = r.center();
                [c[0] as f32 * 2.0, 0.0, c[1] as f32 * 2.0]
            })
            .collect();

        DungeonLayout {
            seed,
            grid_size: [max_w, max_h],
            rooms,
            corridors,
            doors,
            spawn_points,
        }
    }
}

/// Weather states driving dynamic atmosphere lighting, wind, and temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    #[default]
    Clear,
    Overcast,
    Rain,
    Storm,
    Fog,
    Snow,
    Sandstorm,
}

/// Continuous day/night cycle and environmental atmosphere state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtmosphereSystem {
    pub time_of_day_hours: f32,
    pub day_length_seconds: f32,
    pub weather: WeatherKind,
    pub wind_velocity: [f32; 3],
    pub temperature_celsius: f32,
}

impl Default for AtmosphereSystem {
    fn default() -> Self {
        Self {
            time_of_day_hours: 12.0,
            day_length_seconds: 1200.0,
            weather: WeatherKind::Clear,
            wind_velocity: [2.0, 0.0, 0.5],
            temperature_celsius: 20.0,
        }
    }
}

impl AtmosphereSystem {
    pub fn advance(&mut self, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        let day_len = self.day_length_seconds.max(1.0);
        let delta_hours = (dt_seconds / day_len) * 24.0;
        self.time_of_day_hours = (self.time_of_day_hours + delta_hours).rem_euclid(24.0);
    }

    #[must_use]
    pub fn solar_elevation_deg(&self) -> f32 {
        let phase = (self.time_of_day_hours - 6.0) / 24.0 * std::f32::consts::TAU;
        (phase.sin() * 90.0).clamp(-90.0, 90.0)
    }

    #[must_use]
    pub fn ambient_intensity(&self) -> f32 {
        let elev = self.solar_elevation_deg();
        let sun_factor = ((elev + 12.0) / 102.0).clamp(0.08, 1.0);
        let weather_atten = match self.weather {
            WeatherKind::Clear => 1.0,
            WeatherKind::Overcast | WeatherKind::Fog => 0.72,
            WeatherKind::Rain | WeatherKind::Snow => 0.62,
            WeatherKind::Storm | WeatherKind::Sandstorm => 0.45,
        };
        (sun_factor * weather_atten).clamp(0.05, 1.0)
    }
}
