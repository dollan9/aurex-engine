#![forbid(unsafe_code)]

use crate::registry::{CommandPermission, CommandRegistry};
use crate::schema::{COMMAND_CATALOG_VERSION, COMMAND_SCHEMA_VERSION, SchemaValidationError};
use aurex_assets::AssetDatabase;
use aurex_core::{EngineError, EngineResult, EntityUuid, ErrorCode};
use aurex_ecs::{
    AurexWorld, ComponentDescriptor, EntityMeta, FieldDescriptor, PropertyKind, PropertyValue,
    Transform3D,
};
use aurex_profiler::ProfilerRecorder;
use aurex_project::{
    CreateProjectRequest, ModuleSelection, NetworkMode, ProjectManager, ProjectManifest,
    ProjectTemplateKind, TargetPlatform,
};
use aurex_scene::{PieSession, PrefabDefinition, UndoRedoStack, WorldDocument};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use uuid::Uuid;

fn default_request_params() -> Value {
    Value::Object(serde_json::Map::new())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRequest {
    pub command_id: String,
    #[serde(default = "default_request_params")]
    pub params: Value,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub transaction_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandErrorInfo {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResponse {
    pub ok: bool,
    pub command_id: String,
    pub data: Value,
    pub error: Option<CommandErrorInfo>,
    pub undo_token: Option<Uuid>,
    pub duration_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub seq: u64,
    pub timestamp_unix_secs: u64,
    pub agent_id: String,
    pub command_id: String,
    pub dry_run: bool,
    pub ok: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Default)]
pub struct EngineActionLog {
    pub entries: Vec<AuditEntry>,
    next_seq: u64,
}

impl EngineActionLog {
    pub fn record(
        &mut self,
        agent_id: Option<&str>,
        command_id: &str,
        dry_run: bool,
        ok: bool,
        summary: String,
    ) {
        self.next_seq = self.next_seq.saturating_add(1);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if self.entries.len() >= 2000 {
            self.entries.remove(0);
        }
        self.entries.push(AuditEntry {
            seq: self.next_seq,
            timestamp_unix_secs: now,
            agent_id: agent_id.unwrap_or("local_user").to_string(),
            command_id: command_id.to_string(),
            dry_run,
            ok,
            summary,
        });
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportBuildReport {
    pub platform: String,
    pub profile: String,
    pub output_dir: String,
    pub executable_copied: bool,
    pub assets_packaged: usize,
    pub status_note: String,
}

/// Optional callback hooks allowing downstream crates (Blueprints, Living World, Viewport)
/// to attach domain handlers into the unified CommandEngine without circular crate dependencies.
pub trait LiveCommandHooks: Send {
    fn handle_custom_command(
        &mut self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
    ) -> Option<EngineResult<Value>>;

    /// Canonical list of command IDs handled by this hook provider for catalog parity checks.
    fn handled_command_ids(&self) -> &'static [&'static str] {
        &[]
    }
}

/// Mutable state owned by the active Editor, CLI session, or MCP server.
pub struct CommandContext {
    pub project_manager: ProjectManager,
    pub active_project_root: Option<PathBuf>,
    pub active_manifest: Option<ProjectManifest>,
    pub active_world_path: Option<PathBuf>,
    pub ecs_world: AurexWorld,
    pub world_doc: WorldDocument,
    pub asset_db: AssetDatabase,
    pub undo_stack: UndoRedoStack,
    pub pie_session: Option<PieSession>,
    pub selected_entities: Vec<EntityUuid>,
    pub profiler: ProfilerRecorder,
    pub audit_log: EngineActionLog,
    pub allowed_permissions: BTreeSet<CommandPermission>,
    pub render_mode_label: String,
}

impl CommandContext {
    #[must_use]
    pub fn new(project_manager: ProjectManager) -> Self {
        let mut perms = BTreeSet::new();
        for p in [
            CommandPermission::ReadOnly,
            CommandPermission::SceneWrite,
            CommandPermission::AssetWrite,
            CommandPermission::ScriptWrite,
            CommandPermission::SimulationControl,
            CommandPermission::ProjectAdmin,
            CommandPermission::BuildExport,
        ] {
            perms.insert(p);
        }
        Self {
            project_manager,
            active_project_root: None,
            active_manifest: None,
            active_world_path: None,
            ecs_world: AurexWorld::new(),
            world_doc: WorldDocument::new_empty("Main"),
            asset_db: AssetDatabase::default(),
            undo_stack: UndoRedoStack::new(),
            pie_session: None,
            selected_entities: Vec::new(),
            profiler: ProfilerRecorder::new(),
            audit_log: EngineActionLog::default(),
            allowed_permissions: perms,
            render_mode_label: "lit".to_string(),
        }
    }

    pub fn open_project_at(&mut self, root: &Path) -> EngineResult<()> {
        let manifest = self.project_manager.open_project(root)?;
        let world_path = root.join(&manifest.default_world);
        let world_doc = if world_path.exists() {
            WorldDocument::load_from_file(&world_path)?
        } else {
            WorldDocument::new_empty("Main")
        };
        let mut ecs_world = AurexWorld::new();
        world_doc.apply_to_aurex_world(&mut ecs_world)?;
        let asset_db = AssetDatabase::load_or_init(root)?;

        self.active_project_root = Some(root.to_path_buf());
        self.active_manifest = Some(manifest);
        self.active_world_path = Some(world_path);
        self.ecs_world = ecs_world;
        self.world_doc = world_doc;
        self.asset_db = asset_db;
        self.undo_stack.clear();
        self.pie_session = None;
        self.selected_entities.clear();
        Ok(())
    }

    pub fn sync_world_doc_from_ecs(&mut self) {
        let prev_id = self.world_doc.world_id;
        let prev_prefabs = std::mem::take(&mut self.world_doc.prefabs);
        let mut next = WorldDocument::from_aurex_world(
            &self.ecs_world,
            self.world_doc.world_name.clone(),
            self.world_doc.seed,
        );
        next.world_id = prev_id;
        next.prefabs = prev_prefabs;
        self.world_doc = next;
    }
}

/// Central dispatcher executing every GUI, CLI, MCP, and API mutation consistently.
pub struct CommandEngine {
    pub registry: CommandRegistry,
    active_transactions: Vec<(Uuid, WorldDocument)>,
}

impl Default for CommandEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandEngine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            registry: CommandRegistry::with_builtin_commands(),
            active_transactions: Vec::new(),
        }
    }

    /// Canonical list of built-in command IDs dispatched directly by `CommandEngine`.
    #[must_use]
    pub fn builtin_command_ids() -> &'static [&'static str] {
        &[
            "engine.status",
            "engine.list_commands",
            "batch.execute",
            "project.create",
            "project.open",
            "project.inspect",
            "project.duplicate",
            "project.rename",
            "project.delete",
            "project.validate",
            "world.create",
            "world.open",
            "world.save",
            "world.inspect",
            "asset.import",
            "asset.inspect",
            "asset.list",
            "asset.optimize",
            "entity.create",
            "entity.delete",
            "entity.transform",
            "entity.add_component",
            "entity.remove_component",
            "entity.duplicate",
            "entity.reparent",
            "prefab.create",
            "prefab.instantiate",
            "entity.set_property",
            "entity.inspect",
            "component.register",
            "component.list",
            "script.create",
            "editor.select",
            "editor.undo",
            "editor.redo",
            "game.play",
            "game.stop",
            "performance.profile",
        ]
    }

    pub fn begin_transaction(&mut self, ctx: &mut CommandContext) -> Uuid {
        ctx.sync_world_doc_from_ecs();
        let tx = Uuid::now_v7();
        self.active_transactions.push((tx, ctx.world_doc.clone()));
        tx
    }

    pub fn commit_transaction(&mut self, tx_id: Uuid) -> EngineResult<()> {
        if let Some(pos) = self
            .active_transactions
            .iter()
            .rposition(|(id, _)| *id == tx_id)
        {
            self.active_transactions.remove(pos);
            Ok(())
        } else {
            Err(EngineError::not_found("Transaction ID not active"))
        }
    }

    pub fn rollback_transaction(
        &mut self,
        ctx: &mut CommandContext,
        tx_id: Uuid,
    ) -> EngineResult<()> {
        if let Some(pos) = self
            .active_transactions
            .iter()
            .rposition(|(id, _)| *id == tx_id)
        {
            let (_, snapshot) = self.active_transactions.remove(pos);
            let mut restored = AurexWorld::new();
            snapshot.apply_to_aurex_world(&mut restored)?;
            ctx.world_doc = snapshot;
            ctx.ecs_world = restored;
            Ok(())
        } else {
            Err(EngineError::not_found("Transaction ID not active"))
        }
    }

    pub fn execute(
        &mut self,
        ctx: &mut CommandContext,
        req: CommandRequest,
        hooks: Option<&mut dyn LiveCommandHooks>,
    ) -> CommandResponse {
        self.execute_internal(ctx, req, hooks, true)
    }

    fn execute_internal(
        &mut self,
        ctx: &mut CommandContext,
        req: CommandRequest,
        mut hooks: Option<&mut dyn LiveCommandHooks>,
        record_undo: bool,
    ) -> CommandResponse {
        let start = Instant::now();
        let meta = match self.registry.get(&req.command_id) {
            Some(m) => m.clone(),
            None => {
                return self.finish_err(
                    ctx,
                    &req,
                    start,
                    EngineError::not_found(format!("Unknown command: {}", req.command_id)),
                );
            }
        };

        if !ctx.allowed_permissions.contains(&meta.permission) {
            return self.finish_err(
                ctx,
                &req,
                start,
                EngineError::permission_denied(format!(
                    "Permission {:?} denied for command {}",
                    meta.permission, req.command_id
                )),
            );
        }

        if meta.project_scoped && ctx.active_project_root.is_none() {
            return self.finish_err(
                ctx,
                &req,
                start,
                EngineError::validation("Active project required for this command"),
            );
        }

        if let Err(validation_err) = meta.validate_params(&req.params) {
            return self.finish_validation_err(ctx, &req, start, validation_err);
        }

        if req.dry_run {
            let dry_data = json!({
                "dry_run": true,
                "command_id": req.command_id,
                "schema_version": meta.schema_version,
                "permission": meta.permission,
                "valid": true
            });
            ctx.audit_log.record(
                req.agent_id.as_deref(),
                &req.command_id,
                true,
                true,
                "dry_run validated".to_string(),
            );
            return CommandResponse {
                ok: true,
                command_id: req.command_id,
                data: dry_data,
                error: None,
                undo_token: None,
                duration_us: start.elapsed().as_micros() as u64,
            };
        }

        if req.command_id == "batch.execute" {
            return self.execute_batch(ctx, &req, hooks, start, record_undo);
        }

        if let Some(ref mut h) = hooks
            && let Some(custom_res) = h.handle_custom_command(ctx, &req)
        {
            return match custom_res {
                Ok(data) => self.finish_ok(ctx, &req, start, data, None),
                Err(err) => self.finish_err(ctx, &req, start, err),
            };
        }

        if record_undo && meta.supports_undo {
            ctx.sync_world_doc_from_ecs();
            ctx.undo_stack
                .push_snapshot(req.command_id.clone(), ctx.world_doc.clone());
        }

        match self.dispatch_builtin(ctx, &req) {
            Ok((data, undo_token)) => self.finish_ok(ctx, &req, start, data, undo_token),
            Err(err) => self.finish_err(ctx, &req, start, err),
        }
    }

    fn execute_batch(
        &mut self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
        mut hooks: Option<&mut dyn LiveCommandHooks>,
        start: Instant,
        record_undo: bool,
    ) -> CommandResponse {
        let commands_val = match req.params.get("commands").and_then(Value::as_array) {
            Some(arr) if !arr.is_empty() => arr,
            _ => {
                return self.finish_err(
                    ctx,
                    req,
                    start,
                    EngineError::validation("batch.execute requires a non-empty 'commands' array"),
                );
            }
        };

        // Snapshot pre-batch world state for atomic rollback and single-entry undo.
        ctx.sync_world_doc_from_ecs();
        let pre_batch_doc = ctx.world_doc.clone();
        let tx_id = self.begin_transaction(ctx);

        let mut results = Vec::with_capacity(commands_val.len());

        for (index, item) in commands_val.iter().enumerate() {
            let cmd_id = item
                .get("command_id")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if cmd_id.is_empty() {
                let _ = self.rollback_transaction(ctx, tx_id);
                return self.finish_batch_err(
                    ctx,
                    req,
                    start,
                    tx_id,
                    index,
                    "",
                    ErrorCode::ValidationFailed,
                    format!("Command at index {index} is missing 'command_id'"),
                    None,
                );
            }

            let cmd_params = item
                .get("params")
                .or_else(|| item.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));

            let dry_run = item
                .get("dry_run")
                .and_then(Value::as_bool)
                .unwrap_or(req.dry_run);

            let agent_id = item
                .get("agent_id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| req.agent_id.clone());

            let child_req = CommandRequest {
                command_id: cmd_id.clone(),
                params: cmd_params,
                dry_run,
                agent_id,
                transaction_id: Some(tx_id),
            };

            // Execute child command without individual undo recording.
            let child_hooks = hooks
                .as_mut()
                .map(|h| &mut **h as &mut dyn LiveCommandHooks);
            let child_resp = self.execute_internal(ctx, child_req, child_hooks, false);

            if !child_resp.ok {
                // Roll back entire transaction on first error.
                let _ = self.rollback_transaction(ctx, tx_id);
                let (err_code, err_msg, err_details) = if let Some(e) = child_resp.error {
                    (e.code, e.message, e.details)
                } else {
                    (
                        ErrorCode::InternalError,
                        "Child command failed without error details".to_string(),
                        None,
                    )
                };
                return self.finish_batch_err(
                    ctx,
                    req,
                    start,
                    tx_id,
                    index,
                    &cmd_id,
                    err_code,
                    format!("Batch execution failed at index {index} ('{cmd_id}'): {err_msg}"),
                    err_details,
                );
            }

            results.push(json!({
                "command_id": child_resp.command_id,
                "data": child_resp.data,
            }));
        }

        // All commands succeeded: commit transaction and sync final world document.
        let _ = self.commit_transaction(tx_id);
        ctx.sync_world_doc_from_ecs();

        // Push a single undo snapshot for the whole batch if undo tracking is enabled.
        if record_undo {
            ctx.undo_stack
                .push_snapshot(req.command_id.clone(), pre_batch_doc);
        }

        let data = json!({
            "executed_count": results.len(),
            "transaction_id": tx_id.to_string(),
            "results": results,
        });

        self.finish_ok(ctx, req, start, data, Some(tx_id))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_batch_err(
        &self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
        start: Instant,
        tx_id: Uuid,
        failed_index: usize,
        command_id: &str,
        err_code: ErrorCode,
        message: String,
        child_details: Option<Value>,
    ) -> CommandResponse {
        let err_info = CommandErrorInfo {
            code: err_code,
            message: message.clone(),
            details: Some(json!({
                "reason": "BATCH_EXECUTION_FAILED",
                "failed_index": failed_index,
                "command_id": command_id,
                "transaction_id": tx_id.to_string(),
                "rolled_back": true,
                "child_error": child_details,
            })),
        };
        ctx.audit_log.record(
            req.agent_id.as_deref(),
            &req.command_id,
            req.dry_run,
            false,
            message,
        );
        CommandResponse {
            ok: false,
            command_id: req.command_id.clone(),
            data: json!({
                "rolled_back": true,
                "transaction_id": tx_id.to_string(),
                "executed_count": failed_index,
            }),
            error: Some(err_info),
            undo_token: None,
            duration_us: start.elapsed().as_micros() as u64,
        }
    }

    fn finish_ok(
        &self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
        start: Instant,
        data: Value,
        undo_token: Option<Uuid>,
    ) -> CommandResponse {
        ctx.audit_log.record(
            req.agent_id.as_deref(),
            &req.command_id,
            false,
            true,
            "ok".to_string(),
        );
        CommandResponse {
            ok: true,
            command_id: req.command_id.clone(),
            data,
            error: None,
            undo_token,
            duration_us: start.elapsed().as_micros() as u64,
        }
    }

    fn finish_err(
        &self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
        start: Instant,
        err: EngineError,
    ) -> CommandResponse {
        ctx.audit_log.record(
            req.agent_id.as_deref(),
            &req.command_id,
            req.dry_run,
            false,
            err.to_string(),
        );
        CommandResponse {
            ok: false,
            command_id: req.command_id.clone(),
            data: Value::Null,
            error: Some(CommandErrorInfo {
                code: err.code(),
                message: err.to_string(),
                details: None,
            }),
            undo_token: None,
            duration_us: start.elapsed().as_micros() as u64,
        }
    }

    fn finish_validation_err(
        &self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
        start: Instant,
        err: SchemaValidationError,
    ) -> CommandResponse {
        let message = err.summary();
        ctx.audit_log.record(
            req.agent_id.as_deref(),
            &req.command_id,
            req.dry_run,
            false,
            message.clone(),
        );
        CommandResponse {
            ok: false,
            command_id: req.command_id.clone(),
            data: Value::Null,
            error: Some(CommandErrorInfo {
                code: ErrorCode::InvalidInput,
                message,
                details: Some(err.to_details_json()),
            }),
            undo_token: None,
            duration_us: start.elapsed().as_micros() as u64,
        }
    }

    fn dispatch_builtin(
        &self,
        ctx: &mut CommandContext,
        req: &CommandRequest,
    ) -> EngineResult<(Value, Option<Uuid>)> {
        let p = &req.params;
        match req.command_id.as_str() {
            "engine.status" => Ok((
                json!({
                    "project_loaded": ctx.active_project_root.is_some(),
                    "project_name": ctx.active_manifest.as_ref().map(|m| m.name.clone()),
                    "entity_count": ctx.ecs_world.entity_count(),
                    "playing": ctx.pie_session.is_some(),
                    "registered_commands": self.registry.count(),
                    "schema_version": COMMAND_SCHEMA_VERSION,
                    "catalog_version": COMMAND_CATALOG_VERSION,
                }),
                None,
            )),
            "engine.list_commands" => Ok((
                json!({
                    "schema_version": COMMAND_SCHEMA_VERSION,
                    "catalog_version": COMMAND_CATALOG_VERSION,
                    "commands": self.registry.list(),
                }),
                None,
            )),
            "batch.execute" => Err(EngineError::validation(
                "batch.execute must be executed via CommandEngine::execute",
            )),
            "project.create" => {
                let name = req_str(p, "name")?;
                let location = PathBuf::from(req_str(p, "location")?);
                let template_str = p
                    .get("template")
                    .and_then(Value::as_str)
                    .unwrap_or("empty_project");
                let template = parse_template(template_str);
                let starter = p
                    .get("starter_content")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut create_req = CreateProjectRequest::empty(name, location);
                create_req.template = template;
                create_req.starter_content = starter;
                create_req.network_mode = if template == ProjectTemplateKind::Multiplayer {
                    NetworkMode::Multiplayer
                } else {
                    NetworkMode::Singleplayer
                };
                create_req.modules = ModuleSelection {
                    living_world: matches!(
                        template,
                        ProjectTemplateKind::LivingWorld | ProjectTemplateKind::Simulation
                    ),
                    npc_engine: matches!(template, ProjectTemplateKind::LivingWorld),
                    terrain_and_worldgen: matches!(
                        template,
                        ProjectTemplateKind::OpenWorld | ProjectTemplateKind::LivingWorld
                    ),
                    networking: template == ProjectTemplateKind::Multiplayer,
                    ..ModuleSelection::default()
                };
                create_req.target_platforms =
                    vec![TargetPlatform::LinuxX64, TargetPlatform::WindowsX64];
                let (root, manifest) = ctx.project_manager.create_project(create_req)?;
                ctx.open_project_at(&root)?;
                Ok((
                    json!({
                        "project_root": root,
                        "project_id": manifest.id,
                        "name": manifest.name
                    }),
                    None,
                ))
            }
            "project.open" => {
                let path = PathBuf::from(req_str(p, "path")?);
                ctx.open_project_at(&path)?;
                Ok((
                    json!({
                        "project_root": path,
                        "name": ctx.active_manifest.as_ref().map(|m| m.name.clone())
                    }),
                    None,
                ))
            }
            "project.inspect" => Ok((
                json!({
                    "project_root": ctx.active_project_root,
                    "manifest": ctx.active_manifest,
                    "asset_count": ctx.asset_db.list_all().len(),
                }),
                None,
            )),
            "project.duplicate" => {
                let source = PathBuf::from(req_str(p, "source")?);
                let dest_parent = PathBuf::from(req_str(p, "dest_parent")?);
                let new_name = req_str(p, "new_name")?;
                let (root, manifest) =
                    ctx.project_manager
                        .duplicate_project(&source, &dest_parent, &new_name)?;
                Ok((
                    json!({ "project_root": root, "project_id": manifest.id }),
                    None,
                ))
            }
            "project.rename" => {
                let path = PathBuf::from(req_str(p, "path")?);
                let new_name = req_str(p, "new_name")?;
                let manifest = ctx.project_manager.rename_project(&path, &new_name)?;
                Ok((json!({ "name": manifest.name }), None))
            }
            "project.delete" => {
                let path = PathBuf::from(req_str(p, "path")?);
                let confirm = p.get("confirm").and_then(Value::as_bool).unwrap_or(false);
                ctx.project_manager.delete_project(&path, confirm)?;
                if ctx.active_project_root.as_deref() == Some(path.as_path()) {
                    ctx.active_project_root = None;
                    ctx.active_manifest = None;
                    ctx.active_world_path = None;
                    ctx.ecs_world = AurexWorld::new();
                    ctx.world_doc = WorldDocument::new_empty("Main");
                }
                Ok((json!({ "deleted": true }), None))
            }
            "project.validate" => {
                let path = if let Some(raw) = p.get("path").and_then(Value::as_str) {
                    PathBuf::from(raw)
                } else {
                    ctx.active_project_root
                        .clone()
                        .ok_or_else(|| EngineError::validation("No project path supplied"))?
                };
                let warnings = ctx.project_manager.validate_project(&path)?;
                Ok((
                    json!({
                        "valid": warnings.is_empty(),
                        "warnings": warnings,
                        "path": path
                    }),
                    None,
                ))
            }
            "world.create" => {
                let root = ctx
                    .active_project_root
                    .as_ref()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let name = req_str(p, "name")?;
                let seed = p.get("seed").and_then(Value::as_u64).unwrap_or(1337);
                let mut doc = WorldDocument::new_empty(&name);
                doc.seed = seed;
                let rel = format!(
                    "worlds/{}.aurex_world.json",
                    name.to_lowercase().replace(' ', "_")
                );
                let full = root.join(&rel);
                doc.save_to_file(&full)?;
                let mut ecs = AurexWorld::new();
                doc.apply_to_aurex_world(&mut ecs)?;
                ctx.world_doc = doc;
                ctx.ecs_world = ecs;
                ctx.active_world_path = Some(full.clone());
                Ok((
                    json!({ "world_id": ctx.world_doc.world_id, "path": full }),
                    Some(Uuid::now_v7()),
                ))
            }
            "world.open" => {
                let root = ctx
                    .active_project_root
                    .as_ref()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let rel = req_str(p, "path")?;
                let full = if Path::new(&rel).is_absolute() {
                    PathBuf::from(&rel)
                } else {
                    root.join(&rel)
                };
                let doc = WorldDocument::load_from_file(&full)?;
                let mut ecs = AurexWorld::new();
                doc.apply_to_aurex_world(&mut ecs)?;
                let count = ecs.entity_count();
                ctx.world_doc = doc;
                ctx.ecs_world = ecs;
                ctx.active_world_path = Some(full);
                Ok((json!({ "entity_count": count }), None))
            }
            "world.save" => {
                ctx.sync_world_doc_from_ecs();
                let target = if let Some(explicit) = p.get("path").and_then(Value::as_str) {
                    let root = ctx
                        .active_project_root
                        .as_ref()
                        .ok_or_else(|| EngineError::validation("No active project"))?;
                    let pb = PathBuf::from(explicit);
                    if pb.is_absolute() { pb } else { root.join(pb) }
                } else if let Some(existing) = &ctx.active_world_path {
                    existing.clone()
                } else {
                    return Err(EngineError::validation("No world path set"));
                };
                ctx.world_doc.save_to_file(&target)?;
                ctx.active_world_path = Some(target.clone());
                Ok((json!({ "saved_path": target }), None))
            }
            "world.inspect" => {
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "world": ctx.world_doc }), None))
            }
            "asset.import" => {
                let root = ctx
                    .active_project_root
                    .clone()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let src = PathBuf::from(req_str(p, "source_path")?);
                let tags = p
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let meta = ctx.asset_db.import_file(&root, &src, tags)?;
                Ok((json!({ "asset_id": meta.id, "metadata": meta }), None))
            }
            "asset.inspect" => {
                let id_str = req_str(p, "asset_id")?;
                let uuid = uuid::Uuid::parse_str(&id_str)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let asset = ctx
                    .asset_db
                    .find_by_id(aurex_core::AssetId(uuid))
                    .ok_or_else(|| EngineError::not_found("Asset not found"))?;
                Ok((json!({ "metadata": asset }), None))
            }
            "asset.list" => Ok((json!({ "assets": ctx.asset_db.list_all() }), None)),
            "asset.optimize" => {
                let id_str = req_str(p, "asset_id")?;
                let uuid = uuid::Uuid::parse_str(&id_str)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let aid = aurex_core::AssetId(uuid);
                let root = ctx
                    .active_project_root
                    .clone()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let updated = ctx.asset_db.reimport(&root, aid)?;
                Ok((
                    json!({
                        "optimized": true,
                        "asset_id": updated.id,
                        "byte_size": updated.byte_size,
                        "compressed_cache_path": updated.compressed_cache_path
                    }),
                    None,
                ))
            }
            "entity.create" => {
                let name = req_str(p, "name")?;
                let pos = opt_vec3(p, "position")?.unwrap_or([0.0, 0.0, 0.0]);
                let asset_uuid = if let Some(asset_str) = p.get("asset_id").and_then(Value::as_str)
                {
                    Some(Uuid::parse_str(asset_str).map_err(|e| {
                        EngineError::invalid_input(format!("Invalid asset_id: {e}"))
                    })?)
                } else {
                    None
                };
                let uuid = ctx
                    .ecs_world
                    .spawn_named(&name, Transform3D::from_translation(pos[0], pos[1], pos[2]));
                if let Some(prim) = p.get("primitive").and_then(Value::as_str) {
                    ctx.ecs_world.add_component(uuid, "aurex.mesh_renderer")?;
                    ctx.ecs_world.set_property(
                        uuid,
                        "aurex.mesh_renderer",
                        "primitive",
                        PropertyValue::Enum {
                            selected: prim.to_string(),
                            variants: vec![
                                "none".into(),
                                "cube".into(),
                                "sphere".into(),
                                "capsule".into(),
                                "cylinder".into(),
                                "plane".into(),
                                "cone".into(),
                            ],
                        },
                    )?;
                }
                if let Some(parsed) = asset_uuid {
                    if ctx
                        .ecs_world
                        .world
                        .get::<aurex_ecs::DynamicComponents>(
                            ctx.ecs_world
                                .identities
                                .get_entity(uuid)
                                .ok_or_else(|| EngineError::not_found("Entity missing"))?,
                        )
                        .and_then(|d| d.get("aurex.mesh_renderer"))
                        .is_none()
                    {
                        ctx.ecs_world.add_component(uuid, "aurex.mesh_renderer")?;
                    }
                    ctx.ecs_world.set_property(
                        uuid,
                        "aurex.mesh_renderer",
                        "mesh_asset",
                        PropertyValue::AssetRef(Some(aurex_core::AssetId(parsed))),
                    )?;
                }
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "entity_uuid": uuid }), Some(Uuid::now_v7())))
            }
            "entity.delete" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let deleted = ctx.ecs_world.despawn(uuid);
                ctx.selected_entities.retain(|id| *id != uuid);
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "deleted": deleted }), Some(Uuid::now_v7())))
            }
            "entity.transform" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let entity = ctx
                    .ecs_world
                    .identities
                    .get_entity(uuid)
                    .ok_or_else(|| EngineError::not_found("Entity not found"))?;
                let next_pos = opt_vec3(p, "position")?;
                let next_rot = opt_vec3(p, "rotation_deg")?;
                let next_scale = opt_vec3(p, "scale")?;
                let mut tr = ctx
                    .ecs_world
                    .world
                    .get_mut::<Transform3D>(entity)
                    .ok_or_else(|| EngineError::not_found("Transform3D missing"))?;
                if let Some(pos) = next_pos {
                    tr.position = pos;
                }
                if let Some(rot) = next_rot {
                    tr.rotation_deg = rot;
                }
                if let Some(scale) = next_scale {
                    tr.scale = scale;
                }
                let updated = *tr;
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "transform": updated }), Some(Uuid::now_v7())))
            }
            "entity.add_component" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let type_id = req_str(p, "type_id")?;
                ctx.ecs_world.add_component(uuid, &type_id)?;
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "attached": true }), Some(Uuid::now_v7())))
            }
            "entity.remove_component" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let type_id = req_str(p, "type_id")?;
                let removed = ctx.ecs_world.remove_component(uuid, &type_id)?;
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "removed": removed }), Some(Uuid::now_v7())))
            }
            "entity.duplicate" => {
                let src_uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let offset = opt_vec3(p, "offset")?.unwrap_or([0.5, 0.0, 0.5]);
                ctx.sync_world_doc_from_ecs();
                let src_ser = ctx
                    .world_doc
                    .entities
                    .iter()
                    .find(|e| e.uuid == src_uuid)
                    .cloned()
                    .ok_or_else(|| EngineError::not_found("Source entity not found"))?;
                let new_uuid = EntityUuid::new();
                let mut tf = src_ser.transform;
                tf.position[0] += offset[0];
                tf.position[1] += offset[1];
                tf.position[2] += offset[2];
                let new_ent = ctx.ecs_world.spawn_with_uuid(
                    new_uuid,
                    format!("{}_Copy", src_ser.name),
                    tf,
                )?;
                if let Some(mut meta) = ctx.ecs_world.world.get_mut::<EntityMeta>(new_ent) {
                    meta.enabled = src_ser.enabled;
                    meta.tags = src_ser.tags;
                    meta.layer = src_ser.layer;
                }
                if let Some(mut dc) = ctx
                    .ecs_world
                    .world
                    .get_mut::<aurex_ecs::DynamicComponents>(new_ent)
                {
                    dc.components = src_ser.components;
                }
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "entity_uuid": new_uuid }), Some(Uuid::now_v7())))
            }
            "entity.reparent" => {
                let child_uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let parent_uuid = p
                    .get("parent_uuid")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(EntityUuid::parse)
                    .transpose()
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                ctx.ecs_world.set_parent(child_uuid, parent_uuid)?;
                ctx.sync_world_doc_from_ecs();
                Ok((
                    json!({ "reparented": true, "parent_uuid": parent_uuid }),
                    Some(Uuid::now_v7()),
                ))
            }
            "prefab.create" => {
                let root = ctx
                    .active_project_root
                    .clone()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let name = req_str(p, "name")?;
                let entity_uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                ctx.sync_world_doc_from_ecs();
                let ent = ctx
                    .world_doc
                    .entities
                    .iter()
                    .find(|e| e.uuid == entity_uuid)
                    .cloned()
                    .ok_or_else(|| EngineError::not_found("Entity not found"))?;
                let prefab_id = name.to_lowercase().replace(' ', "_");
                let def = PrefabDefinition {
                    id: prefab_id.clone(),
                    name: name.clone(),
                    root_entities: vec![ent],
                    nested_prefabs: Vec::new(),
                    destructible: true,
                    tags: vec!["prefab".to_string()],
                };
                ctx.world_doc.prefabs.insert(prefab_id.clone(), def.clone());
                let prefab_dir = root.join("prefabs");
                fs::create_dir_all(&prefab_dir)?;
                fs::write(
                    prefab_dir.join(format!("{prefab_id}.aurex_prefab.json")),
                    serde_json::to_string_pretty(&def)?,
                )?;
                Ok((json!({ "prefab_id": prefab_id }), Some(Uuid::now_v7())))
            }
            "prefab.instantiate" => {
                let prefab_id = req_str(p, "prefab_id")?;
                let pos = opt_vec3(p, "position")?.unwrap_or([0.0, 0.0, 0.0]);
                ctx.sync_world_doc_from_ecs();
                if !ctx.world_doc.prefabs.contains_key(&prefab_id)
                    && let Some(root) = &ctx.active_project_root
                {
                    let prefab_path = root
                        .join("prefabs")
                        .join(format!("{prefab_id}.aurex_prefab.json"));
                    if prefab_path.exists()
                        && let Ok(text) = fs::read_to_string(&prefab_path)
                        && let Ok(def) = serde_json::from_str::<PrefabDefinition>(&text)
                    {
                        ctx.world_doc.prefabs.insert(prefab_id.clone(), def);
                    }
                }
                let spawned = ctx.world_doc.instantiate_prefab(&prefab_id, pos)?;
                ctx.world_doc.apply_to_aurex_world(&mut ctx.ecs_world)?;
                Ok((json!({ "spawned_uuids": spawned }), Some(Uuid::now_v7())))
            }
            "entity.set_property" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                let type_id = req_str(p, "type_id")?;
                let field = req_str(p, "field")?;
                let val_json = p
                    .get("value")
                    .ok_or_else(|| EngineError::invalid_input("Missing 'value'"))?;
                let prop: PropertyValue = serde_json::from_value(val_json.clone())?;
                ctx.ecs_world.set_property(uuid, &type_id, &field, prop)?;
                ctx.sync_world_doc_from_ecs();
                Ok((json!({ "updated": true }), Some(Uuid::now_v7())))
            }
            "entity.inspect" => {
                let uuid = EntityUuid::parse(&req_str(p, "entity_uuid")?)
                    .map_err(|e| EngineError::invalid_input(e.to_string()))?;
                ctx.sync_world_doc_from_ecs();
                let ent = ctx
                    .world_doc
                    .entities
                    .iter()
                    .find(|e| e.uuid == uuid)
                    .ok_or_else(|| EngineError::not_found("Entity not found"))?;
                Ok((json!({ "entity": ent }), None))
            }
            "component.register" => {
                let type_id = req_str(p, "type_id")?;
                let display_name = req_str(p, "display_name")?;
                let category = p
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("Custom")
                    .to_string();
                let fields: Vec<FieldDescriptor> = if let Some(arr) = p.get("fields") {
                    parse_fields_array(arr)?
                } else {
                    Vec::new()
                };
                ctx.ecs_world.registry.register(ComponentDescriptor {
                    type_id: aurex_core::ComponentTypeId::new(type_id),
                    display_name,
                    category,
                    description: "Custom registered component".to_string(),
                    fields,
                    is_user_defined: true,
                })?;
                Ok((json!({ "registered": true }), None))
            }
            "component.list" => Ok((json!({ "components": ctx.ecs_world.registry.list() }), None)),
            "script.create" => {
                let root = ctx
                    .active_project_root
                    .as_ref()
                    .ok_or_else(|| EngineError::validation("No active project"))?;
                let name = req_str(p, "name")?;
                let code = p.get("code").and_then(Value::as_str).unwrap_or(
                    "#![forbid(unsafe_code)]\n\npub fn on_tick(dt: f64) -> f64 {\n    dt\n}\n",
                );
                let file_name = if name.ends_with(".rs") {
                    name
                } else {
                    format!("{name}.rs")
                };
                let target = root.join("scripts/src").join(file_name);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target, code)?;
                Ok((json!({ "path": target }), None))
            }
            "editor.select" => {
                let arr = p
                    .get("entity_uuids")
                    .and_then(Value::as_array)
                    .ok_or_else(|| EngineError::invalid_input("Expected entity_uuids array"))?;
                let mut ids = Vec::new();
                for item in arr {
                    if let Some(s) = item.as_str() {
                        ids.push(
                            EntityUuid::parse(s)
                                .map_err(|e| EngineError::invalid_input(e.to_string()))?,
                        );
                    }
                }
                ctx.selected_entities = ids;
                Ok((
                    json!({ "selected_count": ctx.selected_entities.len() }),
                    None,
                ))
            }
            "editor.undo" => {
                ctx.sync_world_doc_from_ecs();
                if let Some((label, prev)) = ctx.undo_stack.undo(&ctx.world_doc) {
                    let mut restored = AurexWorld::new();
                    prev.apply_to_aurex_world(&mut restored)?;
                    ctx.world_doc = prev;
                    ctx.ecs_world = restored;
                    Ok((json!({ "undone": true, "label": label }), None))
                } else {
                    Ok((json!({ "undone": false }), None))
                }
            }
            "editor.redo" => {
                ctx.sync_world_doc_from_ecs();
                if let Some((label, next_doc)) = ctx.undo_stack.redo(&ctx.world_doc) {
                    let mut restored = AurexWorld::new();
                    next_doc.apply_to_aurex_world(&mut restored)?;
                    ctx.world_doc = next_doc;
                    ctx.ecs_world = restored;
                    Ok((json!({ "redone": true, "label": label }), None))
                } else {
                    Ok((json!({ "redone": false }), None))
                }
            }
            "game.play" => {
                if ctx.pie_session.is_none() {
                    ctx.sync_world_doc_from_ecs();
                    ctx.pie_session = Some(PieSession::start(&ctx.world_doc)?);
                }
                Ok((json!({ "playing": true }), None))
            }
            "game.stop" => {
                if let Some(session) = ctx.pie_session.take() {
                    let restored_doc = session.stop();
                    let mut restored_world = AurexWorld::new();
                    restored_doc.apply_to_aurex_world(&mut restored_world)?;
                    ctx.world_doc = restored_doc;
                    ctx.ecs_world = restored_world;
                }
                Ok((json!({ "playing": false }), None))
            }
            "terrain.sculpt" => Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                "terrain.sculpt is catalogued but no terrain mutation backend is available in this runtime",
            )),
            "performance.profile" => {
                ctx.profiler.refresh_system_telemetry();
                Ok((
                    json!({
                        "frame_summary": ctx.profiler.summarize(),
                        "system": ctx.profiler.latest_system_telemetry(),
                    }),
                    None,
                ))
            }
            other => Err(EngineError::new(
                ErrorCode::UnsupportedOperation,
                format!("Command {other} requires runtime/editor hook handler"),
            )),
        }
    }
}

fn req_str(p: &Value, key: &str) -> EngineResult<String> {
    p.get(key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| EngineError::invalid_input(format!("Missing string parameter '{key}'")))
}

fn opt_vec3(p: &Value, key: &str) -> EngineResult<Option<[f32; 3]>> {
    let Some(raw) = p.get(key) else {
        return Ok(None);
    };
    let arr = raw.as_array().ok_or_else(|| {
        EngineError::invalid_input(format!("Parameter '{key}' must be a 3-number array"))
    })?;
    if arr.len() != 3 {
        return Err(EngineError::invalid_input(format!(
            "Parameter '{key}' must contain exactly 3 numbers"
        )));
    }
    let mut out = [0.0f32; 3];
    for (idx, val) in arr.iter().enumerate() {
        let num = val.as_f64().filter(|n| n.is_finite()).ok_or_else(|| {
            EngineError::invalid_input(format!("Parameter '{key}[{idx}]' must be a finite number"))
        })?;
        out[idx] = num as f32;
    }
    Ok(Some(out))
}

fn parse_template(s: &str) -> ProjectTemplateKind {
    match s {
        "first_person" => ProjectTemplateKind::FirstPerson,
        "third_person" => ProjectTemplateKind::ThirdPerson,
        "top_down" => ProjectTemplateKind::TopDown,
        "open_world" => ProjectTemplateKind::OpenWorld,
        "survival" => ProjectTemplateKind::Survival,
        "rpg" => ProjectTemplateKind::Rpg,
        "sandbox" => ProjectTemplateKind::Sandbox,
        "simulation" => ProjectTemplateKind::Simulation,
        "living_world" => ProjectTemplateKind::LivingWorld,
        "multiplayer" => ProjectTemplateKind::Multiplayer,
        "custom_template" => ProjectTemplateKind::CustomTemplate,
        _ => ProjectTemplateKind::EmptyProject,
    }
}

fn parse_fields_array(arr: &Value) -> EngineResult<Vec<FieldDescriptor>> {
    let items = arr
        .as_array()
        .ok_or_else(|| EngineError::invalid_input("fields must be an array"))?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                EngineError::invalid_input("Each field requires a non-empty string 'name'")
            })?
            .to_string();
        let display_name = item
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or(&name)
            .to_string();
        let kind_str = item.get("kind").and_then(Value::as_str).unwrap_or("float");
        let (kind, default_value) = match kind_str {
            "bool" => (PropertyKind::Bool, PropertyValue::Bool(false)),
            "int" => (PropertyKind::Int, PropertyValue::Int(0)),
            "float" => (PropertyKind::Float, PropertyValue::Float(0.0)),
            "string" => (PropertyKind::String, PropertyValue::String(String::new())),
            "vec3" => (PropertyKind::Vec3, PropertyValue::Vec3([0.0, 0.0, 0.0])),
            other => {
                return Err(EngineError::invalid_input(format!(
                    "Unsupported field kind '{other}'"
                )));
            }
        };
        out.push(FieldDescriptor {
            name,
            display_name,
            kind,
            default_value,
            tooltip: String::new(),
            min: None,
            max: None,
            read_only: false,
        });
    }
    Ok(out)
}
