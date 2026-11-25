#![forbid(unsafe_code)]

use crate::schema::{
    COMMAND_CATALOG_VERSION, COMMAND_SCHEMA_VERSION, JSON_SCHEMA_DRAFT_2020_12,
    SchemaValidationError, validate_against_schema,
};
use aurex_core::CommandId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn default_schema_version() -> String {
    COMMAND_SCHEMA_VERSION.to_owned()
}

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
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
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

impl CommandMetadata {
    /// Validate a JSON parameter payload against this command's versioned input schema.
    pub fn validate_params(&self, params: &Value) -> Result<(), SchemaValidationError> {
        validate_against_schema(&self.id.0, &self.schema_version, &self.input_schema, params)
    }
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

    #[must_use]
    pub fn schema_version(&self) -> &'static str {
        COMMAND_SCHEMA_VERSION
    }

    #[must_use]
    pub fn catalog_version(&self) -> &'static str {
        COMMAND_CATALOG_VERSION
    }

    /// Validate parameters for a registered command ID. Returns `None` if the command is unknown.
    pub fn validate_command_params(
        &self,
        command_id: &str,
        params: &Value,
    ) -> Option<Result<(), SchemaValidationError>> {
        self.get(command_id)
            .map(|meta| meta.validate_params(params))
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
    input_props: Value,
    input_required: &[&str],
    output_props: Value,
    output_required: &[&str],
    example: Value,
) -> CommandMetadata {
    CommandMetadata {
        id: CommandId::new(id),
        schema_version: COMMAND_SCHEMA_VERSION.to_owned(),
        description: description.to_string(),
        category: category.to_string(),
        permission,
        project_scoped,
        supports_undo,
        supports_transaction: supports_undo,
        input_schema: input_obj(id, input_props, input_required),
        output_schema: output_obj(id, output_props, output_required),
        examples: vec![example],
    }
}

fn input_obj(id: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "$schema": JSON_SCHEMA_DRAFT_2020_12,
        "$id": format!("https://dorex.engine/schemas/commands/{id}/input/v{COMMAND_SCHEMA_VERSION}.json"),
        "x-schema-version": COMMAND_SCHEMA_VERSION,
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

fn output_obj(id: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "$schema": JSON_SCHEMA_DRAFT_2020_12,
        "$id": format!("https://dorex.engine/schemas/commands/{id}/output/v{COMMAND_SCHEMA_VERSION}.json"),
        "x-schema-version": COMMAND_SCHEMA_VERSION,
        "type": "object",
        "properties": props,
        "required": required
    })
}

fn non_empty_str() -> Value {
    json!({ "type": "string", "minLength": 1 })
}

fn uuid_str() -> Value {
    json!({ "type": "string", "format": "uuid" })
}

fn vec3_schema() -> Value {
    json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 3,
        "maxItems": 3
    })
}

fn vec2_schema() -> Value {
    json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 2,
        "maxItems": 2
    })
}

const EXAMPLE_UUID: &str = "00000000-0000-4000-8000-000000000001";
const EXAMPLE_UUID_2: &str = "00000000-0000-4000-8000-000000000002";

fn builtin_commands() -> Vec<CommandMetadata> {
    vec![
        def(
            "engine.status",
            "Engine",
            "Inspect engine runtime status, loaded project, and entity counts.",
            CommandPermission::ReadOnly,
            false,
            false,
            json!({}),
            &[],
            json!({
                "project_loaded": { "type": "boolean" },
                "project_name": { "type": ["string", "null"] },
                "entity_count": { "type": "integer" },
                "playing": { "type": "boolean" },
                "registered_commands": { "type": "integer" },
                "schema_version": { "type": "string" },
                "catalog_version": { "type": "string" }
            }),
            &[
                "project_loaded",
                "entity_count",
                "playing",
                "registered_commands",
            ],
            json!({}),
        ),
        def(
            "engine.list_commands",
            "Engine",
            "List all registered machine-readable commands and schemas.",
            CommandPermission::ReadOnly,
            false,
            false,
            json!({}),
            &[],
            json!({
                "schema_version": { "type": "string" },
                "catalog_version": { "type": "string" },
                "commands": { "type": "array", "items": { "type": "object" } }
            }),
            &["schema_version", "catalog_version", "commands"],
            json!({}),
        ),
        def(
            "batch.execute",
            "Batch",
            "Execute a batch of commands atomically inside a single transaction with automatic rollback on error.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "commands": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "command_id": non_empty_str(),
                            "name": non_empty_str(),
                            "params": { "type": "object" },
                            "arguments": { "type": "object" },
                            "dry_run": { "type": "boolean" },
                            "agent_id": { "type": "string" }
                        },
                        "required": ["command_id"]
                    },
                    "minItems": 1
                }
            }),
            &["commands"],
            json!({
                "executed_count": { "type": "integer" },
                "transaction_id": { "type": "string" },
                "results": {
                    "type": "array",
                    "items": { "type": "object" }
                }
            }),
            &["executed_count", "transaction_id", "results"],
            json!({
                "commands": [
                    {
                        "command_id": "entity.create",
                        "params": { "name": "BatchCubeA", "position": [0.0, 0.0, 0.0], "primitive": "cube" }
                    },
                    {
                        "command_id": "entity.create",
                        "params": { "name": "BatchCubeB", "position": [2.0, 0.0, 0.0], "primitive": "cube" }
                    }
                ]
            }),
        ),
        def(
            "project.create",
            "Project",
            "Create a new standalone Aurex game project on disk.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            json!({
                "name": non_empty_str(),
                "location": non_empty_str(),
                "template": {
                    "type": "string",
                    "enum": [
                        "empty_project",
                        "first_person",
                        "third_person",
                        "top_down",
                        "open_world",
                        "survival",
                        "rpg",
                        "sandbox",
                        "simulation",
                        "living_world",
                        "multiplayer",
                        "custom_template"
                    ]
                },
                "starter_content": { "type": "boolean" }
            }),
            &["name", "location"],
            json!({
                "project_root": { "type": "string" },
                "project_id": { "type": "string" },
                "name": { "type": "string" }
            }),
            &["project_root", "project_id", "name"],
            json!({"name": "MyGame", "location": "/tmp", "template": "empty_project", "starter_content": false}),
        ),
        def(
            "project.open",
            "Project",
            "Open an existing Aurex game project from disk.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            json!({"path": non_empty_str()}),
            &["path"],
            json!({"project_root": { "type": "string" }, "name": { "type": ["string", "null"] }}),
            &["project_root"],
            json!({"path": "/tmp/mygame"}),
        ),
        def(
            "project.inspect",
            "Project",
            "Inspect manifest, module flags, and worlds of the active project.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({}),
            &[],
            json!({
                "project_root": { "type": ["string", "null"] },
                "manifest": { "type": ["object", "null"] },
                "asset_count": { "type": "integer" }
            }),
            &["asset_count"],
            json!({}),
        ),
        def(
            "project.duplicate",
            "Project",
            "Duplicate an existing project into a new folder.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            json!({
                "source": non_empty_str(),
                "dest_parent": non_empty_str(),
                "new_name": non_empty_str()
            }),
            &["source", "dest_parent", "new_name"],
            json!({"project_root": { "type": "string" }, "project_id": { "type": "string" }}),
            &["project_root", "project_id"],
            json!({"source": "/tmp/mygame", "dest_parent": "/tmp", "new_name": "MyGameCopy"}),
        ),
        def(
            "project.rename",
            "Project",
            "Rename an existing project manifest.",
            CommandPermission::ProjectAdmin,
            false,
            false,
            json!({"path": non_empty_str(), "new_name": non_empty_str()}),
            &["path", "new_name"],
            json!({"name": { "type": "string" }}),
            &["name"],
            json!({"path": "/tmp/mygame", "new_name": "RenamedGame"}),
        ),
        def(
            "world.create",
            "World",
            "Create a new world file in the active project.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "name": non_empty_str(),
                "seed": { "type": "integer", "minimum": 0 }
            }),
            &["name"],
            json!({"world_id": { "type": "string" }, "path": { "type": "string" }}),
            &["world_id", "path"],
            json!({"name": "Overworld", "seed": 42}),
        ),
        def(
            "world.open",
            "World",
            "Load a world file from the active project.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({"path": non_empty_str()}),
            &["path"],
            json!({"entity_count": { "type": "integer" }}),
            &["entity_count"],
            json!({"path": "worlds/main.aurex_world.json"}),
        ),
        def(
            "world.save",
            "World",
            "Save the active world to disk.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({"path": non_empty_str()}),
            &[],
            json!({"saved_path": { "type": "string" }}),
            &["saved_path"],
            json!({}),
        ),
        def(
            "world.inspect",
            "World",
            "Return structured scene hierarchy, entities, and components.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({}),
            &[],
            json!({"world": { "type": "object" }}),
            &["world"],
            json!({}),
        ),
        def(
            "world.generate",
            "World",
            "Generate procedural terrain, biomes, settlements, or populations into a world.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "seed": { "type": "integer", "minimum": 0 },
                "size_chunks": { "type": "integer", "minimum": 1, "maximum": 16 }
            }),
            &[],
            json!({
                "generated": { "type": "boolean" },
                "seed": { "type": "integer" },
                "settlements": { "type": "integer" },
                "buildings": { "type": "integer" },
                "factions": { "type": "integer" },
                "scatter_instances": { "type": "integer" }
            }),
            &["generated", "seed"],
            json!({"seed": 1337, "size_chunks": 4}),
        ),
        def(
            "terrain.sculpt",
            "World",
            "Apply a terrain sculpting, splat material painting, or voxel excavation brush stroke at a world position.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({
                "position": vec3_schema(),
                "brush_kind": {
                    "type": "string",
                    "enum": ["raise", "lower", "smooth", "flatten", "paint_material", "dig_voxel"]
                },
                "radius": { "type": "number", "exclusiveMinimum": 0.0 },
                "strength": { "type": "number", "minimum": 0.0 },
                "target_height": { "type": "number" },
                "material_channel": { "type": "integer", "minimum": 0, "maximum": 3 },
                "falloff": { "type": "number", "minimum": 0.0, "maximum": 1.0 }
            }),
            &["position"],
            json!({
                "modified_samples": { "type": "integer" },
                "chunk_count": { "type": "integer" },
                "sampled_height": { "type": "number" },
                "brush_kind": { "type": "string" }
            }),
            &[
                "modified_samples",
                "chunk_count",
                "sampled_height",
                "brush_kind",
            ],
            json!({"position": [0.0, 0.0, 0.0], "brush_kind": "raise", "radius": 4.0, "strength": 1.0}),
        ),
        def(
            "asset.import",
            "Asset",
            "Import a 3D model, texture, or audio asset into the active project.",
            CommandPermission::AssetWrite,
            true,
            false,
            json!({
                "source_path": non_empty_str(),
                "tags": { "type": "array", "items": { "type": "string" } }
            }),
            &["source_path"],
            json!({"asset_id": { "type": "string" }, "metadata": { "type": "object" }}),
            &["asset_id", "metadata"],
            json!({"source_path": "crate.glb", "tags": ["prop"]}),
        ),
        def(
            "asset.inspect",
            "Asset",
            "Inspect asset metadata, SHA-256 hash, and dependencies.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({"asset_id": uuid_str()}),
            &["asset_id"],
            json!({"metadata": { "type": "object" }}),
            &["metadata"],
            json!({"asset_id": EXAMPLE_UUID}),
        ),
        def(
            "asset.list",
            "Asset",
            "List all imported assets in the active project.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({}),
            &[],
            json!({"assets": { "type": "array", "items": { "type": "object" } }}),
            &["assets"],
            json!({}),
        ),
        def(
            "asset.optimize",
            "Asset",
            "Run compression/cache optimization on an imported asset.",
            CommandPermission::AssetWrite,
            true,
            false,
            json!({"asset_id": uuid_str()}),
            &["asset_id"],
            json!({
                "optimized": { "type": "boolean" },
                "asset_id": { "type": "string" },
                "byte_size": { "type": "integer" }
            }),
            &["optimized", "asset_id"],
            json!({"asset_id": EXAMPLE_UUID}),
        ),
        def(
            "entity.create",
            "Entity",
            "Spawn a new entity in the active world with optional primitive or asset.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "name": non_empty_str(),
                "position": vec3_schema(),
                "primitive": {
                    "type": "string",
                    "enum": ["none", "cube", "sphere", "capsule", "cylinder", "plane", "cone"]
                },
                "asset_id": uuid_str()
            }),
            &["name"],
            json!({"entity_uuid": { "type": "string" }}),
            &["entity_uuid"],
            json!({"name": "Crate", "position": [0.0, 1.0, 0.0], "primitive": "cube"}),
        ),
        def(
            "entity.delete",
            "Entity",
            "Remove an entity by persistent EntityUuid.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({"entity_uuid": uuid_str()}),
            &["entity_uuid"],
            json!({"deleted": { "type": "boolean" }}),
            &["deleted"],
            json!({"entity_uuid": EXAMPLE_UUID}),
        ),
        def(
            "entity.transform",
            "Entity",
            "Set position, rotation_deg, or scale on an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "entity_uuid": uuid_str(),
                "position": vec3_schema(),
                "rotation_deg": vec3_schema(),
                "scale": vec3_schema()
            }),
            &["entity_uuid"],
            json!({"transform": { "type": "object" }}),
            &["transform"],
            json!({"entity_uuid": EXAMPLE_UUID, "position": [1.0, 2.0, 3.0]}),
        ),
        def(
            "entity.add_component",
            "Entity",
            "Attach a registered component to an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({"entity_uuid": uuid_str(), "type_id": non_empty_str()}),
            &["entity_uuid", "type_id"],
            json!({"attached": { "type": "boolean" }}),
            &["attached"],
            json!({"entity_uuid": EXAMPLE_UUID, "type_id": "aurex.mesh_renderer"}),
        ),
        def(
            "entity.remove_component",
            "Entity",
            "Detach a component from an entity.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({"entity_uuid": uuid_str(), "type_id": non_empty_str()}),
            &["entity_uuid", "type_id"],
            json!({"removed": { "type": "boolean" }}),
            &["removed"],
            json!({"entity_uuid": EXAMPLE_UUID, "type_id": "aurex.mesh_renderer"}),
        ),
        def(
            "entity.set_property",
            "Entity",
            "Set a reflected field value on an entity component.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "entity_uuid": uuid_str(),
                "type_id": non_empty_str(),
                "field": non_empty_str(),
                "value": {}
            }),
            &["entity_uuid", "type_id", "field", "value"],
            json!({"updated": { "type": "boolean" }}),
            &["updated"],
            json!({
                "entity_uuid": EXAMPLE_UUID,
                "type_id": "aurex.mesh_renderer",
                "field": "visible",
                "value": { "Bool": true }
            }),
        ),
        def(
            "entity.inspect",
            "Entity",
            "Inspect all metadata, transform, and components on an entity.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({"entity_uuid": uuid_str()}),
            &["entity_uuid"],
            json!({"entity": { "type": "object" }}),
            &["entity"],
            json!({"entity_uuid": EXAMPLE_UUID}),
        ),
        def(
            "component.register",
            "Component",
            "Register a custom reflected component descriptor in the project.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({
                "type_id": non_empty_str(),
                "display_name": non_empty_str(),
                "category": non_empty_str(),
                "fields": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": non_empty_str(),
                            "display_name": non_empty_str(),
                            "kind": {
                                "type": "string",
                                "enum": ["bool", "int", "float", "string", "vec3"]
                            }
                        },
                        "required": ["name"],
                        "additionalProperties": false
                    }
                }
            }),
            &["type_id", "display_name"],
            json!({"registered": { "type": "boolean" }}),
            &["registered"],
            json!({
                "type_id": "game.health",
                "display_name": "Health",
                "category": "Gameplay",
                "fields": [{"name": "hp", "kind": "float"}]
            }),
        ),
        def(
            "component.list",
            "Component",
            "List all built-in and custom registered components.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({}),
            &[],
            json!({"components": { "type": "array", "items": { "type": "object" } }}),
            &["components"],
            json!({}),
        ),
        def(
            "script.create",
            "Script",
            "Create a new Rust script file inside the project scripts crate.",
            CommandPermission::ScriptWrite,
            true,
            false,
            json!({"name": non_empty_str(), "code": { "type": "string" }}),
            &["name"],
            json!({"path": { "type": "string" }}),
            &["path"],
            json!({"name": "spin_cube"}),
        ),
        def(
            "script.compile",
            "Script",
            "Compile and validate the project Rust scripts crate.",
            CommandPermission::ScriptWrite,
            true,
            false,
            json!({}),
            &[],
            json!({"success": { "type": "boolean" }, "diagnostics": { "type": "array" }}),
            &["success", "diagnostics"],
            json!({}),
        ),
        def(
            "blueprint.create",
            "Blueprint",
            "Create a new Universal Blueprint visual script graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({"name": non_empty_str()}),
            &["name"],
            json!({"graph_path": { "type": "string" }}),
            &["graph_path"],
            json!({"name": "DoorTrigger"}),
        ),
        def(
            "blueprint.add_node",
            "Blueprint",
            "Add a typed node to a Blueprint graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({
                "graph_path": non_empty_str(),
                "node_kind": non_empty_str(),
                "node_id": non_empty_str(),
                "position": vec2_schema(),
                "config": { "type": "object" }
            }),
            &["graph_path", "node_kind"],
            json!({"node_id": { "type": "string" }}),
            &["node_id"],
            json!({"graph_path": "blueprints/door_trigger.aurex_bp.json", "node_kind": "Branch", "position": [120.0, 80.0]}),
        ),
        def(
            "blueprint.connect_nodes",
            "Blueprint",
            "Connect an output pin to an input pin in a Blueprint graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({
                "graph_path": non_empty_str(),
                "from_node": non_empty_str(),
                "from_pin": non_empty_str(),
                "to_node": non_empty_str(),
                "to_pin": non_empty_str()
            }),
            &["graph_path", "from_node", "from_pin", "to_node", "to_pin"],
            json!({"connected": { "type": "boolean" }}),
            &["connected"],
            json!({
                "graph_path": "blueprints/door_trigger.aurex_bp.json",
                "from_node": "node_1",
                "from_pin": "exec_out",
                "to_node": "node_2",
                "to_pin": "exec_in"
            }),
        ),
        def(
            "blueprint.inspect",
            "Blueprint",
            "Inspect nodes, pins, wires, and validation state of a Blueprint graph.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({"graph_path": non_empty_str()}),
            &["graph_path"],
            json!({"graph": { "type": "object" }}),
            &["graph"],
            json!({"graph_path": "blueprints/door_trigger.aurex_bp.json"}),
        ),
        def(
            "npc.create",
            "LivingWorld",
            "Create an autonomous NPC record or promote an existing entity via Make NPC.",
            CommandPermission::SimulationControl,
            true,
            true,
            json!({
                "name": non_empty_str(),
                "entity_uuid": uuid_str(),
                "species": non_empty_str(),
                "randomize": { "type": "boolean" }
            }),
            &["name"],
            json!({"npc_id": { "type": "string" }}),
            &["npc_id"],
            json!({"name": "Scout", "species": "human"}),
        ),
        def(
            "npc.configure",
            "LivingWorld",
            "Update personality, needs, skills, perception, or faction on an NPC.",
            CommandPermission::SimulationControl,
            true,
            true,
            json!({
                "npc_id": uuid_str(),
                "fields": {
                    "type": "object",
                    "properties": {
                        "aggression": { "type": "number" },
                        "empathy": { "type": "number" },
                        "courage": { "type": "number" },
                        "occupation": { "type": "string" },
                        "brain_graph_id": { "type": "string" }
                    },
                    "additionalProperties": false
                }
            }),
            &["npc_id", "fields"],
            json!({"updated": { "type": "boolean" }}),
            &["updated"],
            json!({"npc_id": EXAMPLE_UUID, "fields": {"aggression": 0.4, "occupation": "Guard"}}),
        ),
        def(
            "npc.inspect",
            "LivingWorld",
            "Inspect full NPC identity, needs, memory, knowledge, relationships, and decision trace.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({"npc_id": uuid_str()}),
            &["npc_id"],
            json!({"npc": { "type": "object" }}),
            &["npc"],
            json!({"npc_id": EXAMPLE_UUID}),
        ),
        def(
            "brain.create_graph",
            "LivingWorld",
            "Create a visual NPC Brain Graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({"name": non_empty_str()}),
            &["name"],
            json!({"graph_path": { "type": "string" }}),
            &["graph_path"],
            json!({"name": "GuardBrain"}),
        ),
        def(
            "brain.add_node",
            "LivingWorld",
            "Add a Perception, Utility, GOAP, BT, or Custom Rust node to a Brain Graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({"graph_path": non_empty_str(), "node_kind": non_empty_str()}),
            &["graph_path", "node_kind"],
            json!({"node_id": { "type": "string" }}),
            &["node_id"],
            json!({"graph_path": "brains/guardbrain.aurex_brain.json", "node_kind": "Perception"}),
        ),
        def(
            "faction.create",
            "LivingWorld",
            "Create an autonomous faction with ideology, territory, and resources.",
            CommandPermission::SimulationControl,
            true,
            true,
            json!({"name": non_empty_str(), "ideology": non_empty_str()}),
            &["name"],
            json!({"faction_id": { "type": "string" }}),
            &["faction_id"],
            json!({"name": "Iron Guild", "ideology": "Mercantile"}),
        ),
        def(
            "simulation.start",
            "Simulation",
            "Start or resume the Living World simulation clock.",
            CommandPermission::SimulationControl,
            true,
            false,
            json!({"headless": { "type": "boolean" }}),
            &[],
            json!({"running": { "type": "boolean" }, "headless": { "type": "boolean" }}),
            &["running"],
            json!({"headless": true}),
        ),
        def(
            "simulation.pause",
            "Simulation",
            "Pause the simulation clock.",
            CommandPermission::SimulationControl,
            true,
            false,
            json!({}),
            &[],
            json!({"paused": { "type": "boolean" }}),
            &["paused"],
            json!({}),
        ),
        def(
            "simulation.advance",
            "Simulation",
            "Advance simulation deterministically by seconds, hours, or days.",
            CommandPermission::SimulationControl,
            true,
            false,
            json!({"seconds": { "type": "number", "minimum": 0.0 }}),
            &["seconds"],
            json!({"sim_tick": { "type": "integer" }, "elapsed_sim_seconds": { "type": "number" }}),
            &["sim_tick", "elapsed_sim_seconds"],
            json!({"seconds": 3600.0}),
        ),
        def(
            "simulation.inspect",
            "Simulation",
            "Inspect simulation clock, LOD distribution, factions, raids, and populations.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({}),
            &[],
            json!({
                "sim_tick": { "type": "integer" },
                "elapsed_sim_seconds": { "type": "number" },
                "paused": { "type": "boolean" },
                "npc_count": { "type": "integer" },
                "faction_count": { "type": "integer" }
            }),
            &["sim_tick", "elapsed_sim_seconds", "paused"],
            json!({}),
        ),
        def(
            "editor.select",
            "Editor",
            "Select entities in the editor Outliner and Inspector.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({"entity_uuids": { "type": "array", "items": uuid_str() }}),
            &["entity_uuids"],
            json!({"selected_count": { "type": "integer" }}),
            &["selected_count"],
            json!({"entity_uuids": [EXAMPLE_UUID]}),
        ),
        def(
            "editor.viewport",
            "Editor",
            "Set viewport camera pose, render mode, or capture an offscreen screenshot.",
            CommandPermission::SceneWrite,
            false,
            false,
            json!({"render_mode": non_empty_str(), "capture_path": non_empty_str()}),
            &[],
            json!({"ok": { "type": "boolean" }, "render_mode": { "type": "string" }}),
            &["ok"],
            json!({"render_mode": "lit"}),
        ),
        def(
            "editor.undo",
            "Editor",
            "Undo the most recent reversible editor mutation.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({}),
            &[],
            json!({"undone": { "type": "boolean" }}),
            &["undone"],
            json!({}),
        ),
        def(
            "editor.redo",
            "Editor",
            "Redo the most recently undone editor mutation.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({}),
            &[],
            json!({"redone": { "type": "boolean" }}),
            &["redone"],
            json!({}),
        ),
        def(
            "game.play",
            "Runtime",
            "Start isolated Play-In-Editor session from current world snapshot.",
            CommandPermission::SimulationControl,
            true,
            false,
            json!({}),
            &[],
            json!({"playing": { "type": "boolean" }}),
            &["playing"],
            json!({}),
        ),
        def(
            "game.stop",
            "Runtime",
            "Stop Play-In-Editor session and restore editor scene snapshot.",
            CommandPermission::SimulationControl,
            true,
            false,
            json!({}),
            &[],
            json!({"playing": { "type": "boolean" }}),
            &["playing"],
            json!({}),
        ),
        def(
            "game.build",
            "Build",
            "Export standalone runnable game package for target platform.",
            CommandPermission::BuildExport,
            true,
            false,
            json!({
                "platform": non_empty_str(),
                "profile": non_empty_str(),
                "output_dir": non_empty_str()
            }),
            &[],
            json!({"output_dir": { "type": "string" }, "platform": { "type": "string" }}),
            &["output_dir"],
            json!({"platform": "linux_x64", "profile": "release"}),
        ),
        def(
            "performance.profile",
            "Performance",
            "Return real measured frame times, RAM/VRAM, CPU, and simulation counters.",
            CommandPermission::ReadOnly,
            false,
            false,
            json!({}),
            &[],
            json!({"frame_summary": { "type": "object" }, "system": { "type": "object" }}),
            &["frame_summary", "system"],
            json!({}),
        ),
        def(
            "test.run",
            "QA",
            "Run project script tests or engine acceptance checks.",
            CommandPermission::ScriptWrite,
            true,
            false,
            json!({"suite": non_empty_str()}),
            &[],
            json!({"passed": { "type": "boolean" }}),
            &["passed"],
            json!({"suite": "scripts"}),
        ),
        def(
            "entity.duplicate",
            "Entity",
            "Duplicate an existing entity including transform, metadata, and attached components.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({"entity_uuid": uuid_str(), "offset": vec3_schema()}),
            &["entity_uuid"],
            json!({"entity_uuid": { "type": "string" }}),
            &["entity_uuid"],
            json!({"entity_uuid": EXAMPLE_UUID, "offset": [0.5, 0.0, 0.5]}),
        ),
        def(
            "entity.reparent",
            "Entity",
            "Attach an entity under a parent entity or detach to world root.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({
                "entity_uuid": uuid_str(),
                "parent_uuid": { "type": ["string", "null"] }
            }),
            &["entity_uuid"],
            json!({"reparented": { "type": "boolean" }}),
            &["reparented"],
            json!({"entity_uuid": EXAMPLE_UUID, "parent_uuid": EXAMPLE_UUID_2}),
        ),
        def(
            "prefab.create",
            "Prefab",
            "Save a scene entity subtree as a reusable Prefab asset.",
            CommandPermission::AssetWrite,
            true,
            true,
            json!({"name": non_empty_str(), "entity_uuid": uuid_str()}),
            &["name", "entity_uuid"],
            json!({"prefab_id": { "type": "string" }}),
            &["prefab_id"],
            json!({"name": "CratePrefab", "entity_uuid": EXAMPLE_UUID}),
        ),
        def(
            "prefab.instantiate",
            "Prefab",
            "Instantiate a registered Prefab at a world position.",
            CommandPermission::SceneWrite,
            true,
            true,
            json!({"prefab_id": non_empty_str(), "position": vec3_schema()}),
            &["prefab_id"],
            json!({"spawned_uuids": { "type": "array", "items": { "type": "string" } }}),
            &["spawned_uuids"],
            json!({"prefab_id": "crate_prefab", "position": [0.0, 0.0, 0.0]}),
        ),
        def(
            "project.delete",
            "Project",
            "Delete a project folder on disk (requires confirm=true).",
            CommandPermission::ProjectAdmin,
            false,
            false,
            json!({"path": non_empty_str(), "confirm": { "type": "boolean" }}),
            &["path", "confirm"],
            json!({"deleted": { "type": "boolean" }}),
            &["deleted"],
            json!({"path": "/tmp/mygame", "confirm": true}),
        ),
        def(
            "project.validate",
            "Project",
            "Validate a project manifest, world files, assets, and scripts on disk.",
            CommandPermission::ReadOnly,
            false,
            false,
            json!({"path": non_empty_str()}),
            &[],
            json!({"valid": { "type": "boolean" }, "warnings": { "type": "array" }}),
            &["valid", "warnings"],
            json!({"path": "/tmp/mygame"}),
        ),
        def(
            "brain.connect_nodes",
            "LivingWorld",
            "Connect two nodes with a weighted directed edge inside an NPC Brain Graph.",
            CommandPermission::ScriptWrite,
            true,
            true,
            json!({
                "graph_path": non_empty_str(),
                "from_node": non_empty_str(),
                "to_node": non_empty_str(),
                "weight": { "type": "number" }
            }),
            &["graph_path", "from_node", "to_node"],
            json!({"connected": { "type": "boolean" }}),
            &["connected"],
            json!({
                "graph_path": "brains/guardbrain.aurex_brain.json",
                "from_node": "brain_node_1",
                "to_node": "brain_node_2",
                "weight": 1.0
            }),
        ),
        def(
            "brain.inspect",
            "LivingWorld",
            "Inspect nodes, edges, and blackboard configuration of a Brain Graph.",
            CommandPermission::ReadOnly,
            true,
            false,
            json!({"graph_path": non_empty_str()}),
            &["graph_path"],
            json!({"graph": { "type": "object" }}),
            &["graph"],
            json!({"graph_path": "brains/guardbrain.aurex_brain.json"}),
        ),
        def(
            "save.snapshot",
            "Persistence",
            "Capture a compressed SQLite+Zstd world snapshot inside the active project.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({"snapshot_id": non_empty_str()}),
            &[],
            json!({"snapshot": { "type": "object" }}),
            &["snapshot"],
            json!({"snapshot_id": "checkpoint_1"}),
        ),
        def(
            "save.restore",
            "Persistence",
            "Restore a previously captured world snapshot from the project save database.",
            CommandPermission::SceneWrite,
            true,
            false,
            json!({"snapshot_id": non_empty_str()}),
            &["snapshot_id"],
            json!({"restored": { "type": "boolean" }, "entity_count": { "type": "integer" }}),
            &["restored"],
            json!({"snapshot_id": "checkpoint_1"}),
        ),
    ]
}

#[cfg(test)]
mod contract_tests {
    use super::*;

    #[test]
    fn catalog_entries_have_versioned_schemas_and_validate_examples() {
        let registry = CommandRegistry::with_builtin_commands();
        assert!(registry.count() > 0);
        assert!(registry.get("terrain.sculpt").is_some());
        for command in registry.list() {
            assert_eq!(
                command.schema_version, COMMAND_SCHEMA_VERSION,
                "{}",
                command.id.0
            );
            assert_eq!(
                command.input_schema["x-schema-version"],
                COMMAND_SCHEMA_VERSION
            );
            for example in &command.examples {
                assert!(
                    command.validate_params(example).is_ok(),
                    "invalid example for {}: {:?}",
                    command.id.0,
                    command.validate_params(example)
                );
            }
        }
    }
}
