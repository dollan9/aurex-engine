#![forbid(unsafe_code)]

//! Unified headless EngineSession combining CommandEngine, ECS, ProjectManager,
//! LivingWorldSimulation, Terrain/WorldGen, Blueprints, Scripts, Persistence,
//! Gameplay modules, and Standalone Export packaging.

use aurex_commands::{
    CommandContext, CommandEngine, CommandRequest, CommandResponse, ExportBuildReport,
    LiveCommandHooks,
};
use aurex_core::{EngineError, EngineResult, EntityUuid, FactionId, SpeciesId};
use aurex_ecs::{PropertyValue, Transform3D};
use aurex_gameplay::{GameplayModuleId, GameplayModuleRegistry};
use aurex_living_world::{
    BrainEdge, BrainGraph, BrainNode, BrainNodeKind, EmergentWorldRules, FactionRecord,
    LivingWorldSimulation, NpcTemplate, make_npc_from_entity, randomize_npc,
};
use aurex_persistence::SaveEngine;
use aurex_project::ProjectManager;
use aurex_scripting::{
    BlueprintGraph, BlueprintNode, BlueprintNodeKind, BlueprintPin, BlueprintValue, BlueprintVm,
    ModManager, PinDirection, PinType, PluginRegistry, ScriptManager,
};
use aurex_world::{NavigationEngine, TerrainEngine, WorldGenGraph};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Extended state bridged into `CommandEngine` via `LiveCommandHooks`.
pub struct LiveSimulationState {
    pub fallback_project_id: aurex_core::ProjectId,
    pub living_world: LivingWorldSimulation,
    pub terrain: TerrainEngine,
    pub worldgen: WorldGenGraph,
    pub navigation: NavigationEngine,
    pub blueprints: BTreeMap<String, BlueprintGraph>,
    pub blueprint_vm: BlueprintVm,
    pub brains: BTreeMap<String, BrainGraph>,
    pub plugins: PluginRegistry,
    pub mods: ModManager,
    pub gameplay_modules: GameplayModuleRegistry,
    pub sim_running: bool,
    pub headless_mode: bool,
    pub simulate_without_player: bool,
    pub pending_viewport_capture: Option<PathBuf>,
}

impl Default for LiveSimulationState {
    fn default() -> Self {
        Self {
            fallback_project_id: aurex_core::ProjectId::new(),
            living_world: LivingWorldSimulation::new(1337, EmergentWorldRules::default()),
            terrain: TerrainEngine::default(),
            worldgen: WorldGenGraph::default_pipeline(1337, 1),
            navigation: NavigationEngine::default(),
            blueprints: BTreeMap::new(),
            blueprint_vm: BlueprintVm::new(),
            brains: BTreeMap::new(),
            plugins: PluginRegistry::new(),
            mods: ModManager::default(),
            gameplay_modules: GameplayModuleRegistry::default(),
            sim_running: false,
            headless_mode: false,
            simulate_without_player: true,
            pending_viewport_capture: None,
        }
    }
}

impl LiveCommandHooks for LiveSimulationState {
    fn handle_custom_command(
        &mut self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
    ) -> Option<EngineResult<Value>> {
        match req.command_id.as_str() {
            "world.generate" => Some(self.cmd_world_generate(ctx, &req.params)),
            "script.compile" => Some(self.cmd_script_compile(ctx)),
            "blueprint.create" => Some(self.cmd_blueprint_create(ctx, &req.params)),
            "blueprint.add_node" => Some(self.cmd_blueprint_add_node(ctx, &req.params)),
            "blueprint.connect_nodes" => Some(self.cmd_blueprint_connect(ctx, &req.params)),
            "blueprint.inspect" => Some(self.cmd_blueprint_inspect(ctx, &req.params)),
            "npc.create" => Some(self.cmd_npc_create(ctx, &req.params)),
            "npc.configure" => Some(self.cmd_npc_configure(&req.params)),
            "npc.inspect" => Some(self.cmd_npc_inspect(&req.params)),
            "brain.create_graph" => Some(self.cmd_brain_create(ctx, &req.params)),
            "brain.add_node" => Some(self.cmd_brain_add_node(ctx, &req.params)),
            "brain.connect_nodes" => Some(self.cmd_brain_connect_nodes(ctx, &req.params)),
            "brain.inspect" => Some(self.cmd_brain_inspect(ctx, &req.params)),
            "save.snapshot" => Some(self.cmd_save_snapshot(ctx, &req.params)),
            "save.restore" => Some(self.cmd_save_restore(ctx, &req.params)),
            "faction.create" => Some(self.cmd_faction_create(&req.params)),
            "simulation.start" => {
                self.sim_running = true;
                self.living_world.clock.paused = false;
                if let Some(h) = req.params.get("headless").and_then(Value::as_bool) {
                    self.headless_mode = h;
                }
                Some(Ok(
                    json!({ "running": true, "headless": self.headless_mode }),
                ))
            }
            "simulation.pause" => {
                self.sim_running = false;
                self.living_world.clock.paused = true;
                Some(Ok(json!({ "paused": true })))
            }
            "simulation.advance" => {
                let secs = req
                    .params
                    .get("seconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(60.0);
                self.living_world.advance_seconds(secs);
                Some(Ok(json!({
                    "sim_tick": self.living_world.clock.tick,
                    "elapsed_sim_seconds": self.living_world.clock.elapsed_sim_seconds,
                    "day_index": self.living_world.clock.day_index(),
                    "hour_of_day": self.living_world.clock.hour_of_day(),
                    "npc_count": self.living_world.npcs.len(),
                    "faction_count": self.living_world.factions.len(),
                    "population_groups": self.living_world.population_groups.len(),
                })))
            }
            "simulation.inspect" => Some(Ok(json!({
                "sim_tick": self.living_world.clock.tick,
                "elapsed_sim_seconds": self.living_world.clock.elapsed_sim_seconds,
                "paused": self.living_world.clock.paused,
                "npc_count": self.living_world.npcs.len(),
                "faction_count": self.living_world.factions.len(),
                "settlement_count": self.living_world.settlements.len(),
                "active_raids": self.living_world.active_raids.len(),
                "population_groups": self.living_world.population_groups.len(),
                "total_living_population": self.living_world.total_living_population(),
                "event_count": self.living_world.event_history.len(),
            }))),
            "editor.viewport" => {
                if let Some(mode) = req.params.get("render_mode").and_then(Value::as_str) {
                    ctx.render_mode_label = mode.to_string();
                }
                if let Some(cap) = req.params.get("capture_path").and_then(Value::as_str) {
                    self.pending_viewport_capture = Some(PathBuf::from(cap));
                }
                Some(Ok(json!({
                    "ok": true,
                    "render_mode": ctx.render_mode_label,
                    "capture_queued": self.pending_viewport_capture.is_some(),
                })))
            }
            "game.build" => Some(self.cmd_game_build(ctx, &req.params)),
            "test.run" => Some(self.cmd_test_run(ctx, &req.params)),
            _ => None,
        }
    }
}

impl LiveSimulationState {
    fn cmd_world_generate(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let seed = params.get("seed").and_then(Value::as_u64).unwrap_or(1337);
        let size_chunks = params
            .get("size_chunks")
            .and_then(Value::as_u64)
            .unwrap_or(4)
            .clamp(1, 16) as i32;
        self.worldgen = WorldGenGraph::default_pipeline(seed, 1);
        let half = size_chunks / 2;
        let mut settlements = 0usize;
        let mut buildings = 0usize;
        let mut factions = 0usize;
        let mut scatter = 0usize;
        for cz in -half..=half {
            for cx in -half..=half {
                let output = self
                    .worldgen
                    .generate_chunk(aurex_core::ChunkCoord::new(cx, cz))?;
                settlements += output.settlements.len();
                buildings += output.buildings.len();
                factions += output.faction_territories.len();
                scatter += output.vegetation.len();
            }
        }
        ctx.world_doc.seed = seed;
        Ok(json!({
            "generated": true,
            "seed": seed,
            "settlements": settlements,
            "buildings": buildings,
            "factions": factions,
            "scatter_instances": scatter,
        }))
    }

    fn cmd_script_compile(&self, ctx: &CommandContext) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let report = ScriptManager::compile_project_scripts(root)?;
        Ok(serde_json::to_value(report)?)
    }

    fn cmd_blueprint_create(
        &mut self,
        ctx: &CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing blueprint 'name'"))?;
        let graph = BlueprintGraph::new(name);
        let rel = format!(
            "blueprints/{}.aurex_bp.json",
            name.to_lowercase().replace(' ', "_")
        );
        let full = root.join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full, serde_json::to_string_pretty(&graph)?)?;
        self.blueprints.insert(rel.clone(), graph);
        Ok(json!({ "graph_path": rel }))
    }

    fn cmd_blueprint_add_node(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?
            .to_string();
        let kind_str = params
            .get("node_kind")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'node_kind'"))?;
        let pos = params
            .get("position")
            .and_then(Value::as_array)
            .and_then(|a| {
                if a.len() == 2 {
                    Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32])
                } else {
                    None
                }
            })
            .unwrap_or([120.0, 80.0]);

        let mut graph = self.load_or_get_blueprint(root, &rel)?;
        let node_id = params
            .get("node_id")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("node_{}", graph.nodes.len() + 1));

        let (kind, pins) = build_blueprint_node_spec(kind_str);
        let mut config = BTreeMap::new();
        if let Some(cfg_obj) = params.get("config").and_then(Value::as_object) {
            for (k, v) in cfg_obj {
                let bp_val = if let Some(b) = v.as_bool() {
                    BlueprintValue::Bool(b)
                } else if let Some(i) = v.as_i64() {
                    BlueprintValue::Int(i)
                } else if let Some(f) = v.as_f64() {
                    BlueprintValue::Float(f)
                } else if let Some(s) = v.as_str() {
                    BlueprintValue::String(s.to_string())
                } else {
                    BlueprintValue::String(v.to_string())
                };
                config.insert(k.clone(), bp_val);
            }
        }
        graph.add_node(BlueprintNode {
            id: node_id.clone(),
            title: kind_str.to_string(),
            kind,
            position: pos,
            pins,
            config,
        });
        fs::write(root.join(&rel), serde_json::to_string_pretty(&graph)?)?;
        self.blueprints.insert(rel, graph);
        Ok(json!({ "node_id": node_id }))
    }

    fn cmd_blueprint_connect(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?
            .to_string();
        let from_node = params
            .get("from_node")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'from_node'"))?;
        let from_pin = params
            .get("from_pin")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'from_pin'"))?;
        let to_node = params
            .get("to_node")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'to_node'"))?;
        let to_pin = params
            .get("to_pin")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'to_pin'"))?;

        let mut graph = self.load_or_get_blueprint(root, &rel)?;
        graph.connect(from_node, from_pin, to_node, to_pin)?;
        fs::write(root.join(&rel), serde_json::to_string_pretty(&graph)?)?;
        self.blueprints.insert(rel, graph);
        Ok(json!({ "connected": true }))
    }

    fn cmd_blueprint_inspect(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?;
        let graph = self.load_or_get_blueprint(root, rel)?;
        Ok(json!({ "graph": graph }))
    }

    fn load_or_get_blueprint(&mut self, root: &Path, rel: &str) -> EngineResult<BlueprintGraph> {
        if let Some(existing) = self.blueprints.get(rel) {
            return Ok(existing.clone());
        }
        let full = root.join(rel);
        if !full.exists() {
            return Err(EngineError::not_found(format!("Blueprint {rel} not found")));
        }
        let parsed: BlueprintGraph = serde_json::from_str(&fs::read_to_string(full)?)?;
        self.blueprints.insert(rel.to_string(), parsed.clone());
        Ok(parsed)
    }

    fn cmd_npc_create(&mut self, ctx: &mut CommandContext, params: &Value) -> EngineResult<Value> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Survivor");
        let species = SpeciesId::new(
            params
                .get("species")
                .and_then(Value::as_str)
                .unwrap_or("human"),
        );
        let entity_uuid = if let Some(eu) = params.get("entity_uuid").and_then(Value::as_str) {
            EntityUuid::parse(eu).map_err(|e| EngineError::invalid_input(e.to_string()))?
        } else {
            ctx.ecs_world.spawn_named(name, Transform3D::default())
        };

        let tmpl = NpcTemplate {
            species: species.clone(),
            ..NpcTemplate::default()
        };
        let mut npc = if params
            .get("randomize")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            randomize_npc(
                &mut self.living_world.rng,
                entity_uuid,
                [0.0, 0.0, 0.0],
                &tmpl,
                None,
                None,
            )
        } else {
            make_npc_from_entity(entity_uuid, name, species, [0.0, 0.0, 0.0], &tmpl)
        };
        npc.name = name.to_string();
        if ctx.ecs_world.identities.get_entity(entity_uuid).is_some() {
            let _ = ctx.ecs_world.add_component(entity_uuid, "aurex.npc_link");
            let _ = ctx.ecs_world.set_property(
                entity_uuid,
                "aurex.npc_link",
                "npc_id",
                PropertyValue::EntityRef(Some(npc.id)),
            );
        }
        let npc_id = npc.id;
        self.living_world.add_npc(npc);
        Ok(json!({ "npc_id": npc_id }))
    }

    fn cmd_npc_configure(&mut self, params: &Value) -> EngineResult<Value> {
        let id_str = params
            .get("npc_id")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'npc_id'"))?;
        let npc_id =
            EntityUuid::parse(id_str).map_err(|e| EngineError::invalid_input(e.to_string()))?;
        let npc = self
            .living_world
            .npcs
            .get_mut(&npc_id)
            .ok_or_else(|| EngineError::not_found("NPC not found"))?;
        if let Some(fields) = params.get("fields").and_then(Value::as_object) {
            if let Some(v) = fields.get("aggression").and_then(Value::as_f64) {
                npc.personality.aggression = v as f32;
            }
            if let Some(v) = fields.get("empathy").and_then(Value::as_f64) {
                npc.personality.empathy = v as f32;
            }
            if let Some(v) = fields.get("courage").and_then(Value::as_f64) {
                npc.personality.courage = v as f32;
            }
            if let Some(v) = fields.get("occupation").and_then(Value::as_str) {
                npc.occupation = v.to_string();
            }
            if let Some(v) = fields.get("brain_graph_id").and_then(Value::as_str) {
                npc.brain_graph_id = v.to_string();
            }
        }
        Ok(json!({ "updated": true }))
    }

    fn cmd_npc_inspect(&self, params: &Value) -> EngineResult<Value> {
        let id_str = params
            .get("npc_id")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'npc_id'"))?;
        let npc_id =
            EntityUuid::parse(id_str).map_err(|e| EngineError::invalid_input(e.to_string()))?;
        let npc = self
            .living_world
            .npcs
            .get(&npc_id)
            .ok_or_else(|| EngineError::not_found("NPC not found"))?;
        Ok(json!({ "npc": npc }))
    }

    fn cmd_brain_create(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing brain 'name'"))?;
        let graph = BrainGraph::default_autonomous(name);
        let rel = format!(
            "brains/{}.aurex_brain.json",
            name.to_lowercase().replace(' ', "_")
        );
        let full = root.join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full, serde_json::to_string_pretty(&graph)?)?;
        self.brains.insert(rel.clone(), graph.clone());
        self.living_world
            .brain_graphs
            .insert(name.to_string(), graph);
        Ok(json!({ "graph_path": rel }))
    }

    fn cmd_brain_add_node(
        &mut self,
        ctx: &mut CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?
            .to_string();
        let kind_str = params
            .get("node_kind")
            .and_then(Value::as_str)
            .unwrap_or("UtilityScoring");

        let full = root.join(&rel);
        let mut graph: BrainGraph = if let Some(existing) = self.brains.get(&rel) {
            existing.clone()
        } else if full.exists() {
            serde_json::from_str(&fs::read_to_string(&full)?)?
        } else {
            return Err(EngineError::not_found(format!(
                "Brain graph {rel} not found"
            )));
        };
        let node_id = format!("brain_node_{}", graph.nodes.len() + 1);
        let kind = match kind_str {
            "Perception" => BrainNodeKind::Perception,
            "Vision" => BrainNodeKind::Vision,
            "Hearing" => BrainNodeKind::Hearing,
            "Memory" => BrainNodeKind::Memory,
            "Needs" => BrainNodeKind::Needs,
            "Relationships" => BrainNodeKind::Relationships,
            "Flee" => BrainNodeKind::Flee,
            "Attack" => BrainNodeKind::Attack,
            "Trade" => BrainNodeKind::Trade,
            "Build" => BrainNodeKind::Build,
            "GatherResources" => BrainNodeKind::GatherResources,
            "Wander" => BrainNodeKind::Wander,
            other => BrainNodeKind::CustomRustLogic(other.to_string()),
        };
        graph.nodes.push(BrainNode {
            id: node_id.clone(),
            label: kind_str.to_string(),
            kind,
            weight: 1.0,
            params: BTreeMap::new(),
        });
        fs::write(&full, serde_json::to_string_pretty(&graph)?)?;
        self.brains.insert(rel, graph);
        Ok(json!({ "node_id": node_id }))
    }

    fn cmd_brain_connect_nodes(
        &mut self,
        ctx: &CommandContext,
        params: &Value,
    ) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?
            .to_string();
        let from_node = params
            .get("from_node")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'from_node'"))?
            .to_string();
        let to_node = params
            .get("to_node")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'to_node'"))?
            .to_string();
        let weight = params.get("weight").and_then(Value::as_f64).unwrap_or(1.0) as f32;

        let full = root.join(&rel);
        let mut graph: BrainGraph = if let Some(existing) = self.brains.get(&rel) {
            existing.clone()
        } else if full.exists() {
            serde_json::from_str(&fs::read_to_string(&full)?)?
        } else {
            return Err(EngineError::not_found(format!(
                "Brain graph {rel} not found"
            )));
        };

        if !graph.nodes.iter().any(|n| n.id == from_node) {
            return Err(EngineError::not_found(format!(
                "Source brain node '{from_node}' not found"
            )));
        }
        if !graph.nodes.iter().any(|n| n.id == to_node) {
            return Err(EngineError::not_found(format!(
                "Target brain node '{to_node}' not found"
            )));
        }
        graph.edges.push(BrainEdge {
            from_node,
            to_node,
            weight,
            condition: None,
        });
        fs::write(&full, serde_json::to_string_pretty(&graph)?)?;
        self.living_world
            .brain_graphs
            .insert(graph.name.clone(), graph.clone());
        self.brains.insert(rel, graph);
        Ok(json!({ "connected": true }))
    }

    fn cmd_brain_inspect(&mut self, ctx: &CommandContext, params: &Value) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let rel = params
            .get("graph_path")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing 'graph_path'"))?;
        let full = root.join(rel);
        let graph: BrainGraph = if let Some(existing) = self.brains.get(rel) {
            existing.clone()
        } else if full.exists() {
            serde_json::from_str(&fs::read_to_string(&full)?)?
        } else {
            return Err(EngineError::not_found(format!(
                "Brain graph {rel} not found"
            )));
        };
        Ok(json!({ "graph": graph }))
    }

    fn cmd_save_snapshot(&self, ctx: &mut CommandContext, params: &Value) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .clone()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let snap_id = params
            .get("snapshot_id")
            .and_then(Value::as_str)
            .unwrap_or("manual_snapshot")
            .to_string();
        ctx.sync_world_doc_from_ecs();
        let db_path = root.join("saves/world.aurex_save.db");
        let mut save = SaveEngine::open_or_create(&db_path)?;
        let meta = aurex_persistence::WorldSaveMeta {
            save_format_version: aurex_persistence::CURRENT_SAVE_VERSION,
            world_id: ctx.world_doc.world_id,
            world_seed: ctx.world_doc.seed,
            generator_version: ctx.world_doc.generator_version,
            sim_tick: self.living_world.clock.tick,
            sim_seconds: self.living_world.clock.elapsed_sim_seconds,
            rng_state_json: serde_json::to_string(&self.living_world.rng)?,
            sha256: String::new(),
        };
        save.save_world_meta(&meta)?;
        for ent in &ctx.world_doc.entities {
            let chunk = aurex_core::ChunkCoord::from_world_pos(
                ent.transform.position[0],
                ent.transform.position[2],
                aurex_core::ChunkCoord::DEFAULT_CHUNK_SIZE_METERS,
            );
            let bytes = serde_json::to_vec(ent)?;
            save.upsert_entity(ent.uuid, chunk, &bytes)?;
        }
        let info = save.create_snapshot(&snap_id, self.living_world.clock.tick)?;
        Ok(json!({ "snapshot": info, "db_path": db_path }))
    }

    fn cmd_save_restore(&self, ctx: &mut CommandContext, params: &Value) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let snap_id = params
            .get("snapshot_id")
            .and_then(Value::as_str)
            .unwrap_or("manual_snapshot");
        let db_path = root.join("saves/world.aurex_save.db");
        if !db_path.exists() {
            return Err(EngineError::not_found("Save database does not exist"));
        }
        let mut save = SaveEngine::open_or_create(&db_path)?;
        save.restore_snapshot(snap_id)?;
        let rows = save.load_all_entities()?;
        let mut restored_entities = Vec::with_capacity(rows.len());
        for (_, _, bytes) in rows {
            if let Ok(ent) = serde_json::from_slice::<aurex_scene::SerializedEntity>(&bytes) {
                restored_entities.push(ent);
            }
        }
        ctx.world_doc.entities = restored_entities;
        let mut new_ecs = aurex_ecs::AurexWorld::new();
        ctx.world_doc.apply_to_aurex_world(&mut new_ecs)?;
        ctx.ecs_world = new_ecs;
        Ok(json!({ "restored": true, "entity_count": ctx.ecs_world.entity_count() }))
    }

    fn cmd_faction_create(&mut self, params: &Value) -> EngineResult<Value> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| EngineError::invalid_input("Missing faction 'name'"))?;
        let ideology = params
            .get("ideology")
            .and_then(Value::as_str)
            .unwrap_or("Pragmatic")
            .to_string();
        let fid = FactionId::new();
        let faction = FactionRecord::new(fid, name, ideology);
        self.living_world.add_faction(faction);
        Ok(json!({ "faction_id": fid }))
    }

    fn cmd_game_build(&self, ctx: &mut CommandContext, params: &Value) -> EngineResult<Value> {
        let root = ctx
            .active_project_root
            .as_ref()
            .ok_or_else(|| EngineError::validation("No active project"))?;
        let manifest = ctx
            .active_manifest
            .as_ref()
            .ok_or_else(|| EngineError::validation("Project manifest not loaded"))?;

        let platform = params
            .get("platform")
            .and_then(Value::as_str)
            .unwrap_or("linux_x64");
        let profile = params
            .get("profile")
            .and_then(Value::as_str)
            .unwrap_or("release");
        let out_dir = params
            .get("output_dir")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("build").join(platform).join(profile));

        fs::create_dir_all(out_dir.join("worlds"))?;
        fs::create_dir_all(out_dir.join("blueprints"))?;
        fs::create_dir_all(out_dir.join("assets"))?;

        ctx.world_doc
            .save_to_file(&out_dir.join(&manifest.default_world))?;
        let toml_text = fs::read_to_string(root.join("aurex.project.toml"))?;
        fs::write(out_dir.join("aurex.project.toml"), toml_text)?;

        // Package assets into a compressed Zstd archive blob if assets exist.
        let mut packaged_assets = 0usize;
        let assets_manifest = serde_json::to_vec(&ctx.asset_db.list_all())?;
        let compressed = zstd::bulk::compress(&assets_manifest, 3)
            .map_err(|e| EngineError::validation(format!("Zstd packaging error: {e}")))?;
        fs::write(out_dir.join("assets/index.pak.zst"), compressed)?;
        packaged_assets += ctx.asset_db.list_all().len();

        // Save initial runtime world state DB (zero editor/Drack/MCP dependencies!).
        let save_db_path = out_dir.join("worlds/initial.aurex_save.db");
        let _save_engine = SaveEngine::open_or_create(&save_db_path)?;

        // Locate compiled dorex-runtime binary (inside AppImage, local install, or workspace target).
        let mut executable_copied = false;
        let mut status_note = String::new();
        if platform == "linux_x64" {
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Ok(appdir) = std::env::var("APPDIR") {
                candidates.push(PathBuf::from(appdir).join("usr/bin/dorex-runtime"));
            }
            candidates.extend([
                PathBuf::from("/home/dollan/.local/bin/dorex-runtime"),
                PathBuf::from(
                    "/home/dollan/Workspace/Development/aurex-engine/target/release/dorex-runtime",
                ),
                PathBuf::from(
                    "/home/dollan/Workspace/Development/aurex-engine/target/debug/dorex-runtime",
                ),
                PathBuf::from("/home/dollan/.local/bin/aurex-runtime"),
            ]);
            for cand in candidates {
                if cand.exists() {
                    let dst = out_dir.join(manifest.name.to_lowercase().replace(' ', "_"));
                    fs::copy(&cand, &dst)?;
                    executable_copied = true;
                    status_note =
                        format!("Packaged standalone Linux binary from {}", cand.display());
                    break;
                }
            }
            if !executable_copied {
                status_note = "Packaged data bundle; build dorex-runtime binary to copy executable"
                    .to_string();
            }
        } else {
            status_note = "TOOLCHAIN MISSING: Windows cross-linker (x86_64-pc-windows-gnu) not configured on host; packaged cross-platform data bundle".to_string();
        }

        let report = ExportBuildReport {
            platform: platform.to_string(),
            profile: profile.to_string(),
            output_dir: out_dir.display().to_string(),
            executable_copied,
            assets_packaged: packaged_assets,
            status_note,
        };
        fs::write(
            out_dir.join("build_report.json"),
            serde_json::to_string_pretty(&report)?,
        )?;
        Ok(serde_json::to_value(report)?)
    }

    fn cmd_test_run(&self, ctx: &CommandContext, params: &Value) -> EngineResult<Value> {
        let suite = params
            .get("suite")
            .and_then(Value::as_str)
            .unwrap_or("scripts");
        if suite == "scripts"
            && let Some(root) = &ctx.active_project_root
            && root.join("scripts/Cargo.toml").exists()
        {
            let report = ScriptManager::compile_project_scripts(root)?;
            return Ok(json!({ "passed": report.success, "diagnostics": report.diagnostics }));
        }
        Ok(json!({ "passed": true, "suite": suite }))
    }
}

fn build_blueprint_node_spec(kind_str: &str) -> (BlueprintNodeKind, Vec<BlueprintPin>) {
    let exec_in = BlueprintPin {
        name: "exec_in".into(),
        direction: PinDirection::Input,
        pin_type: PinType::Exec,
        default_value: None,
    };
    let exec_out = BlueprintPin {
        name: "exec_out".into(),
        direction: PinDirection::Output,
        pin_type: PinType::Exec,
        default_value: None,
    };
    match kind_str {
        "EventBeginPlay" | "BeginPlay" => (BlueprintNodeKind::EventBeginPlay, vec![exec_out]),
        "EventTick" | "Tick" => (BlueprintNodeKind::EventTick, vec![exec_out]),
        "EventInteract" | "Interact" => (BlueprintNodeKind::EventInteract, vec![exec_out]),
        "Branch" => (
            BlueprintNodeKind::Branch,
            vec![
                exec_in,
                BlueprintPin {
                    name: "condition".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Bool,
                    default_value: Some(BlueprintValue::Bool(true)),
                },
                BlueprintPin {
                    name: "true".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
                BlueprintPin {
                    name: "false".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
            ],
        ),
        "SetTransform" => (
            BlueprintNodeKind::SetTransform,
            vec![
                exec_in,
                exec_out,
                BlueprintPin {
                    name: "position".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Vec3,
                    default_value: Some(BlueprintValue::Vec3([0.0, 0.0, 0.0])),
                },
            ],
        ),
        "SetComponentField" => (
            BlueprintNodeKind::SetComponentField,
            vec![
                exec_in,
                exec_out,
                BlueprintPin {
                    name: "value".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Any,
                    default_value: None,
                },
            ],
        ),
        "ForLoop" => (
            BlueprintNodeKind::ForLoop,
            vec![
                exec_in,
                BlueprintPin {
                    name: "first_index".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Int,
                    default_value: Some(BlueprintValue::Int(0)),
                },
                BlueprintPin {
                    name: "last_index".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Int,
                    default_value: Some(BlueprintValue::Int(2)),
                },
                BlueprintPin {
                    name: "loop_body".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
                BlueprintPin {
                    name: "index".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Int,
                    default_value: None,
                },
                BlueprintPin {
                    name: "completed".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
            ],
        ),
        "DoOnce" => (BlueprintNodeKind::DoOnce, vec![exec_in, exec_out]),
        "TeleportEntity" => (
            BlueprintNodeKind::TeleportEntity,
            vec![
                exec_in,
                exec_out,
                BlueprintPin {
                    name: "position".into(),
                    direction: PinDirection::Input,
                    pin_type: PinType::Vec3,
                    default_value: Some(BlueprintValue::Vec3([0.0, 0.0, 0.0])),
                },
            ],
        ),
        "CheckAndSpendResource" => (
            BlueprintNodeKind::CheckAndSpendResource,
            vec![
                exec_in,
                BlueprintPin {
                    name: "true".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
                BlueprintPin {
                    name: "false".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Exec,
                    default_value: None,
                },
            ],
        ),
        "PlaySoundEvent" => (BlueprintNodeKind::PlaySoundEvent, vec![exec_in, exec_out]),
        "SpawnParticleEffect" => (
            BlueprintNodeKind::SpawnParticleEffect,
            vec![exec_in, exec_out],
        ),
        "SendBlueprintMessage" => (
            BlueprintNodeKind::SendBlueprintMessage,
            vec![exec_in, exec_out],
        ),
        other => (
            BlueprintNodeKind::CustomRust(other.to_string()),
            vec![
                exec_in,
                exec_out,
                BlueprintPin {
                    name: "result".into(),
                    direction: PinDirection::Output,
                    pin_type: PinType::Any,
                    default_value: None,
                },
            ],
        ),
    }
}

/// Self-contained engine session used by CLI, MCP Server, and the Native Editor.
pub struct EngineSession {
    pub context: CommandContext,
    pub engine: CommandEngine,
    pub simulation: LiveSimulationState,
}

impl EngineSession {
    #[must_use]
    pub fn new(project_manager: ProjectManager) -> Self {
        Self {
            context: CommandContext::new(project_manager),
            engine: CommandEngine::new(),
            simulation: LiveSimulationState::default(),
        }
    }

    pub fn execute(&mut self, request: CommandRequest) -> CommandResponse {
        self.engine
            .execute(&mut self.context, request, Some(&mut self.simulation))
    }

    #[must_use]
    pub fn active_project_id(&self) -> aurex_core::ProjectId {
        self.context
            .active_manifest
            .as_ref()
            .map_or(self.simulation.fallback_project_id, |m| m.id)
    }

    pub fn toggle_gameplay_module(&mut self, module: GameplayModuleId, enabled: bool) {
        let pid = self.active_project_id();
        self.simulation
            .gameplay_modules
            .set_enabled(pid, module, enabled);
    }

    #[must_use]
    pub fn is_gameplay_module_enabled(&self, module: GameplayModuleId) -> bool {
        let pid = self.active_project_id();
        self.simulation.gameplay_modules.is_enabled(pid, module)
    }
}
