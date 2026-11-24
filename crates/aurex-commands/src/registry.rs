#![forbid(unsafe_code)]

use aurex_core::CommandId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandPermission {
    ReadOnly,
    SceneWrite,
    AssetWrite,
    ScriptWrite,
    SimulationControl,
    ProjectAdmin,
    BuildExport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandMetadata {
    pub id: CommandId,
    pub description: String,
    pub category: String,
    pub permission: CommandPermission,
    pub project_scoped: bool,
    pub supports_undo: bool,
    pub supports_transaction: bool,
    pub input_schema: Value,
    pub output_schema: Value,
    pub examples: Vec<Value>,
}

/// Machine-readable catalog of every command exposed across GUI, CLI, MCP, and API.
#[derive(Debug, Clone)]
pub struct CommandRegistry {
    commands: BTreeMap<String, CommandMetadata>,
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::with_builtin_commands()
    }
}

impl CommandRegistry {
    #[must_use]
    pub fn with_builtin_commands() -> Self {
        let mut reg = Self {
            commands: BTreeMap::new(),
        };
        for cmd in builtin_commands() {
            reg.commands.insert(cmd.id.0.clone(), cmd);
        }
        reg
    }

    pub fn register(&mut self, meta: CommandMetadata) {
        self.commands.insert(meta.id.0.clone(), meta);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&CommandMetadata> {
        self.commands.get(id)
    }

    #[must_use]
    pub fn list(&self) -> Vec<&CommandMetadata> {
        self.commands.values().collect()
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.commands.len()
    }
}

#[allow(clippy::too_many_arguments)]
fn def(
    id: &str,
    category: &str,
    description: &str,
    permission: CommandPermission,
    project_scoped: bool,
    supports_undo: bool,
    input_schema: Value,
    output_schema: Value,
    example: Value,
) -> CommandMetadata {
    CommandMetadata {
        id: CommandId::new(id),
        description: description.to_string(),
        category: category.to_string(),
        permission,
        project_scoped,
        supports_undo,
        supports_transaction: supports_undo,
        input_schema,
        output_schema,
        examples: vec![example],
    }
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": props,
        "required": required
    })
}

fn builtin_commands() -> Vec<CommandMetadata> {
    vec![
        def(
            "engine.status",
            "Engine",
            "Inspect engine runtime status, loaded project, and entity counts.",
            CommandPermission::ReadOnly,
            false,
            false,
            obj(json!({}), &[]),
            obj(json!({"project_loaded": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "engine.list_commands",
            "Engine",
            "List all registered machine-readable commands and schemas.",
            CommandPermission::ReadOnly,
            false,
            false,
            obj(json!({}), &[]),
            obj(json!({"commands": {"type": "array"}}), &[]),
            json!({}),
        ),
        def(
            "project.create",
            "Project",
            "Create a new standalone Aurex game project on disk.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            obj(
                json!({"name": {"type": "string"}, "location": {"type": "string"}, "template": {"type": "string"}, "starter_content": {"type": "boolean"}}),
                &["name", "location"],
            ),
            obj(json!({"project_root": {"type": "string"}}), &[]),
            json!({"name": "MyGame", "location": "/tmp", "template": "empty_project"}),
        ),
        def(
            "project.open",
            "Project",
            "Open an existing Aurex game project from disk.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            obj(json!({"path": {"type": "string"}}), &["path"]),
            obj(json!({"name": {"type": "string"}}), &[]),
            json!({"path": "/tmp/mygame"}),
        ),
        def(
            "project.inspect",
            "Project",
            "Inspect manifest, module flags, and worlds of the active project.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"manifest": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "project.duplicate",
            "Project",
            "Duplicate an existing project into a new folder.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            obj(
                json!({"source": {"type": "string"}, "dest_parent": {"type": "string"}, "new_name": {"type": "string"}}),
                &["source", "dest_parent", "new_name"],
            ),
            obj(json!({"project_root": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "project.rename",
            "Project",
            "Rename an existing project manifest.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            obj(
                json!({"path": {"type": "string"}, "new_name": {"type": "string"}}),
                &["path", "new_name"],
            ),
            obj(json!({"name": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "world.create",
            "World",
            "Create a new world file in the active project.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"name": {"type": "string"}, "seed": {"type": "integer"}}),
                &["name"],
            ),
            obj(json!({"world_id": {"type": "string"}}), &[]),
            json!({"name": "Overworld", "seed": 42}),
        ),
        def(
            "world.open",
            "World",
            "Load a world file from the active project.",
            CommandPermission::SceneWrite,
            true,
            false,
            obj(json!({"path": {"type": "string"}}), &["path"]),
            obj(json!({"entity_count": {"type": "integer"}}), &[]),
            json!({"path": "worlds/main.aurex_world.json"}),
        ),
        def(
            "world.save",
            "World",
            "Save the active world to disk.",
            CommandPermission::SceneWrite,
            true,
            false,
            obj(json!({"path": {"type": "string"}}), &[]),
            obj(json!({"saved_path": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "world.inspect",
            "World",
            "Return structured scene hierarchy, entities, and components.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"entities": {"type": "array"}}), &[]),
            json!({}),
        ),
        def(
            "world.generate",
            "World",
            "Generate procedural terrain, biomes, settlements, or populations into a world.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"seed": {"type": "integer"}, "size_chunks": {"type": "integer"}}),
                &[],
            ),
            obj(json!({"generated": {"type": "boolean"}}), &[]),
            json!({"seed": 1337, "size_chunks": 8}),
        ),
        def(
            "asset.import",
            "Asset",
            "Import a 3D model, texture, or audio asset into the active project.",
            CommandPermission::AssetWrite,
            true,
            false,
            obj(
                json!({"source_path": {"type": "string"}, "tags": {"type": "array"}}),
                &["source_path"],
            ),
            obj(json!({"asset_id": {"type": "string"}}), &[]),
            json!({"source_path": "crate.glb"}),
        ),
        def(
            "asset.inspect",
            "Asset",
            "Inspect asset metadata, SHA-256 hash, and dependencies.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({"asset_id": {"type": "string"}}), &["asset_id"]),
            obj(json!({"metadata": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "asset.list",
            "Asset",
            "List all imported assets in the active project.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"assets": {"type": "array"}}), &[]),
            json!({}),
        ),
        def(
            "asset.optimize",
            "Asset",
            "Run compression/cache optimization on an imported asset.",
            CommandPermission::AssetWrite,
            true,
            false,
            obj(json!({"asset_id": {"type": "string"}}), &["asset_id"]),
            obj(json!({"optimized": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "entity.create",
            "Entity",
            "Spawn a new entity in the active world with optional primitive or asset.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"name": {"type": "string"}, "position": {"type": "array"}, "primitive": {"type": "string"}, "asset_id": {"type": "string"}}),
                &["name"],
            ),
            obj(json!({"entity_uuid": {"type": "string"}}), &[]),
            json!({"name": "Crate", "position": [0.0, 1.0, 0.0], "primitive": "cube"}),
        ),
        def(
            "entity.delete",
            "Entity",
            "Remove an entity by persistent EntityUuid.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(json!({"entity_uuid": {"type": "string"}}), &["entity_uuid"]),
            obj(json!({"deleted": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "entity.transform",
            "Entity",
            "Set position, rotation_deg, or scale on an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"entity_uuid": {"type": "string"}, "position": {"type": "array"}, "rotation_deg": {"type": "array"}, "scale": {"type": "array"}}),
                &["entity_uuid"],
            ),
            obj(json!({"transform": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "entity.add_component",
            "Entity",
            "Attach a registered component to an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"entity_uuid": {"type": "string"}, "type_id": {"type": "string"}}),
                &["entity_uuid", "type_id"],
            ),
            obj(json!({"attached": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "entity.remove_component",
            "Entity",
            "Detach a component from an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"entity_uuid": {"type": "string"}, "type_id": {"type": "string"}}),
                &["entity_uuid", "type_id"],
            ),
            obj(json!({"removed": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "entity.set_property",
            "Entity",
            "Set a reflected field value on an entity component.",
            CommandPermission::SceneWrite,
            true,
            true,
            obj(
                json!({"entity_uuid": {"type": "string"}, "type_id": {"type": "string"}, "field": {"type": "string"}, "value": {}}),
                &["entity_uuid", "type_id", "field", "value"],
            ),
            obj(json!({"updated": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "entity.inspect",
            "Entity",
            "Inspect all metadata, transform, and components on an entity.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({"entity_uuid": {"type": "string"}}), &["entity_uuid"]),
            obj(json!({"entity": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "component.register",
            "Component",
            "Register a custom reflected component descriptor in the project.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(
                json!({"type_id": {"type": "string"}, "display_name": {"type": "string"}, "category": {"type": "string"}, "fields": {"type": "array"}}),
                &["type_id", "display_name"],
            ),
            obj(json!({"registered": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "component.list",
            "Component",
            "List all built-in and custom registered components.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"components": {"type": "array"}}), &[]),
            json!({}),
        ),
        def(
            "script.create",
            "Script",
            "Create a new Rust script file inside the project scripts crate.",
            CommandPermission::ScriptWrite,
            true,
            false,
            obj(
                json!({"name": {"type": "string"}, "code": {"type": "string"}}),
                &["name"],
            ),
            obj(json!({"path": {"type": "string"}}), &[]),
            json!({"name": "spin_cube"}),
        ),
        def(
            "script.compile",
            "Script",
            "Compile and validate the project Rust scripts crate.",
            CommandPermission::ScriptWrite,
            true,
            false,
            obj(json!({}), &[]),
            obj(
                json!({"success": {"type": "boolean"}, "diagnostics": {"type": "array"}}),
                &[],
            ),
            json!({}),
        ),
        def(
            "blueprint.create",
            "Blueprint",
            "Create a new Universal Blueprint visual script graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(json!({"name": {"type": "string"}}), &["name"]),
            obj(json!({"graph_path": {"type": "string"}}), &[]),
            json!({"name": "DoorTrigger"}),
        ),
        def(
            "blueprint.add_node",
            "Blueprint",
            "Add a typed node to a Blueprint graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(
                json!({"graph_path": {"type": "string"}, "node_kind": {"type": "string"}, "position": {"type": "array"}, "config": {"type": "object"}}),
                &["graph_path", "node_kind"],
            ),
            obj(json!({"node_id": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "blueprint.connect_nodes",
            "Blueprint",
            "Connect an output pin to an input pin in a Blueprint graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(
                json!({"graph_path": {"type": "string"}, "from_node": {"type": "string"}, "from_pin": {"type": "string"}, "to_node": {"type": "string"}, "to_pin": {"type": "string"}}),
                &["graph_path", "from_node", "from_pin", "to_node", "to_pin"],
            ),
            obj(json!({"connected": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "blueprint.inspect",
            "Blueprint",
            "Inspect nodes, pins, wires, and validation state of a Blueprint graph.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({"graph_path": {"type": "string"}}), &["graph_path"]),
            obj(json!({"graph": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "npc.create",
            "LivingWorld",
            "Create an autonomous NPC record or promote an existing entity via Make NPC.",
            CommandPermission::SimulationControl,
            true,
            true,
            obj(
                json!({"name": {"type": "string"}, "entity_uuid": {"type": "string"}, "species": {"type": "string"}}),
                &["name"],
            ),
            obj(json!({"npc_id": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "npc.configure",
            "LivingWorld",
            "Update personality, needs, skills, perception, or faction on an NPC.",
            CommandPermission::SimulationControl,
            true,
            true,
            obj(
                json!({"npc_id": {"type": "string"}, "fields": {"type": "object"}}),
                &["npc_id", "fields"],
            ),
            obj(json!({"updated": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "npc.inspect",
            "LivingWorld",
            "Inspect full NPC identity, needs, memory, knowledge, relationships, and decision trace.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({"npc_id": {"type": "string"}}), &["npc_id"]),
            obj(json!({"npc": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "brain.create_graph",
            "LivingWorld",
            "Create a visual NPC Brain Graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(json!({"name": {"type": "string"}}), &["name"]),
            obj(json!({"graph_path": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "brain.add_node",
            "LivingWorld",
            "Add a Perception, Utility, GOAP, BT, or Custom Rust node to a Brain Graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            obj(
                json!({"graph_path": {"type": "string"}, "node_kind": {"type": "string"}}),
                &["graph_path", "node_kind"],
            ),
            obj(json!({"node_id": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "faction.create",
            "LivingWorld",
            "Create an autonomous faction with ideology, territory, and resources.",
            CommandPermission::SimulationControl,
            true,
            true,
            obj(
                json!({"name": {"type": "string"}, "ideology": {"type": "string"}}),
                &["name"],
            ),
            obj(json!({"faction_id": {"type": "string"}}), &[]),
            json!({}),
        ),
        def(
            "simulation.start",
            "Simulation",
            "Start or resume the Living World simulation clock.",
            CommandPermission::SimulationControl,
            true,
            false,
            obj(json!({"headless": {"type": "boolean"}}), &[]),
            obj(json!({"running": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "simulation.pause",
            "Simulation",
            "Pause the simulation clock.",
            CommandPermission::SimulationControl,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"paused": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "simulation.advance",
            "Simulation",
            "Advance simulation deterministically by seconds, hours, or days.",
            CommandPermission::SimulationControl,
            true,
            false,
            obj(json!({"seconds": {"type": "number"}}), &["seconds"]),
            obj(
                json!({"sim_tick": {"type": "integer"}, "elapsed_sim_seconds": {"type": "number"}}),
                &[],
            ),
            json!({"seconds": 3600.0}),
        ),
        def(
            "simulation.inspect",
            "Simulation",
            "Inspect simulation clock, LOD distribution, factions, raids, and populations.",
            CommandPermission::ReadOnly,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"summary": {"type": "object"}}), &[]),
            json!({}),
        ),
        def(
            "editor.select",
            "Editor",
            "Select entities in the editor Outliner and Inspector.",
            CommandPermission::SceneWrite,
            true,
            false,
            obj(
                json!({"entity_uuids": {"type": "array"}}),
                &["entity_uuids"],
            ),
            obj(json!({"selected_count": {"type": "integer"}}), &[]),
            json!({}),
        ),
        def(
            "editor.viewport",
            "Editor",
            "Set viewport camera pose, render mode, or capture an offscreen screenshot.",
            CommandPermission::SceneWrite,
            false,
            false,
            obj(
                json!({"render_mode": {"type": "string"}, "capture_path": {"type": "string"}}),
                &[],
            ),
            obj(json!({"ok": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "editor.undo",
            "Editor",
            "Undo the most recent reversible editor mutation.",
            CommandPermission::SceneWrite,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"undone": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "editor.redo",
            "Editor",
            "Redo the most recently undone editor mutation.",
            CommandPermission::SceneWrite,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"redone": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "game.play",
            "Runtime",
            "Start isolated Play-In-Editor session from current world snapshot.",
            CommandPermission::SimulationControl,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"playing": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "game.stop",
            "Runtime",
            "Stop Play-In-Editor session and restore editor scene snapshot.",
            CommandPermission::SimulationControl,
            true,
            false,
            obj(json!({}), &[]),
            obj(json!({"playing": {"type": "boolean"}}), &[]),
            json!({}),
        ),
        def(
            "game.build",
            "Build",
            "Export standalone runnable game package for target platform.",
            CommandPermission::BuildExport,
            true,
            false,
            obj(
                json!({"platform": {"type": "string"}, "profile": {"type": "string"}, "output_dir": {"type": "string"}}),
                &[],
            ),
            obj(json!({"output_dir": {"type": "string"}}), &[]),
            json!({"platform": "linux_x64", "profile": "release"}),
        ),
        def(
            "performance.profile",
            "Performance",
            "Return real measured frame times, RAM/VRAM, CPU, and simulation counters.",
            CommandPermission::ReadOnly,
            false,
            false,
            obj(json!({}), &[]),
            obj(
                json!({"frame_summary": {"type": "object"}, "system": {"type": "object"}}),
                &[],
            ),
            json!({}),
        ),
        def(
            "test.run",
            "QA",
            "Run project script tests or engine acceptance checks.",
            CommandPermission::ScriptWrite,
            true,
            false,
            obj(json!({"suite": {"type": "string"}}), &[]),
            obj(json!({"passed": {"type": "boolean"}}), &[]),
            json!({}),
        ),
    ]
}
