#![forbid(unsafe_code)]

//! Project lifecycle management: manifests, 12 project templates, optional module toggles,
//! recent/all project registry, disk creation, duplication, import, rename, and Git setup.

use aurex_core::{EngineError, EngineResult, ProjectId, RenderingProfile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PROJECT_MANIFEST_FILE: &str = "aurex.project.toml";

/// All 12 built-in project creation templates exposed in Project Manager -> New Game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectTemplateKind {
    EmptyProject,
    FirstPerson,
    ThirdPerson,
    TopDown,
    OpenWorld,
    Survival,
    Rpg,
    Sandbox,
    Simulation,
    LivingWorld,
    Multiplayer,
    CustomTemplate,
}

impl ProjectTemplateKind {
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::EmptyProject,
            Self::FirstPerson,
            Self::ThirdPerson,
            Self::TopDown,
            Self::OpenWorld,
            Self::Survival,
            Self::Rpg,
            Self::Sandbox,
            Self::Simulation,
            Self::LivingWorld,
            Self::Multiplayer,
            Self::CustomTemplate,
        ]
    }

    #[must_use]
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::EmptyProject => "Empty Project",
            Self::FirstPerson => "First Person",
            Self::ThirdPerson => "Third Person",
            Self::TopDown => "Top Down",
            Self::OpenWorld => "Open World",
            Self::Survival => "Survival",
            Self::Rpg => "RPG",
            Self::Sandbox => "Sandbox",
            Self::Simulation => "Simulation",
            Self::LivingWorld => "Living World",
            Self::Multiplayer => "Multiplayer",
            Self::CustomTemplate => "Custom Template",
        }
    }

    #[must_use]
    pub fn summary(&self) -> &'static str {
        match self {
            Self::EmptyProject => {
                "Clean empty project with zero prebuilt gameplay modules or scene objects."
            }
            Self::FirstPerson => {
                "First-person camera controller, physics capsule, and lit test ground."
            }
            Self::ThirdPerson => {
                "Orbiting third-person rig, character skeleton socket, and physics world."
            }
            Self::TopDown => "Isometric/top-down controller with click-to-navigate baseline.",
            Self::OpenWorld => "Chunk streaming, terrain partition, and world generation baseline.",
            Self::Survival => {
                "Toggleable survival, inventory, crafting, and building gameplay modules."
            }
            Self::Rpg => "Progression, skill trees, quests, dialogue, and equipment slots enabled.",
            Self::Sandbox => "Physics destruction, dynamic props, and runtime spawning tools.",
            Self::Simulation => {
                "Headless-ready simulation clock, economy, and deterministic world runner."
            }
            Self::LivingWorld => {
                "Autonomous NPCs, factions, offscreen raids, and Simulation LOD enabled."
            }
            Self::Multiplayer => {
                "Authoritative client/server replication and headless dedicated server config."
            }
            Self::CustomTemplate => "User-configured module matrix and custom starter template.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetPlatform {
    LinuxX64,
    WindowsX64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    Singleplayer,
    Multiplayer,
}

/// Optional engine and gameplay subsystems enabled for a specific game project.
/// Empty projects leave optional modules disabled unless explicitly selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleSelection {
    pub rust_scripting: bool,
    pub visual_scripting: bool,
    pub living_world: bool,
    pub npc_engine: bool,
    pub terrain_and_worldgen: bool,
    pub physics: bool,
    pub audio: bool,
    pub networking: bool,
    pub modding: bool,
    pub gameplay_modules: BTreeSet<String>,
}

impl Default for ModuleSelection {
    fn default() -> Self {
        Self {
            rust_scripting: true,
            visual_scripting: true,
            living_world: false,
            npc_engine: false,
            terrain_and_worldgen: false,
            physics: true,
            audio: true,
            networking: false,
            modding: false,
            gameplay_modules: BTreeSet::new(),
        }
    }
}

/// Complete serialized project manifest (`aurex.project.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub schema_version: u32,
    pub id: ProjectId,
    pub name: String,
    pub description: String,
    pub engine_version: String,
    pub template: ProjectTemplateKind,
    pub icon_path: Option<String>,
    pub target_platforms: Vec<TargetPlatform>,
    pub rendering_profile: RenderingProfile,
    pub network_mode: NetworkMode,
    pub starter_content: bool,
    pub git_integration: bool,
    pub ai_integration: bool,
    pub default_world: String,
    pub modules: ModuleSelection,
    pub created_unix_secs: u64,
    pub last_opened_unix_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    pub location: PathBuf,
    pub description: String,
    pub icon_path: Option<String>,
    pub template: ProjectTemplateKind,
    pub target_platforms: Vec<TargetPlatform>,
    pub rendering_profile: RenderingProfile,
    pub network_mode: NetworkMode,
    pub starter_content: bool,
    pub git_integration: bool,
    pub ai_integration: bool,
    pub modules: ModuleSelection,
}

impl CreateProjectRequest {
    #[must_use]
    pub fn empty(name: impl Into<String>, location: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            location: location.into(),
            description: String::new(),
            icon_path: None,
            template: ProjectTemplateKind::EmptyProject,
            target_platforms: vec![TargetPlatform::LinuxX64, TargetPlatform::WindowsX64],
            rendering_profile: RenderingProfile::Balanced,
            network_mode: NetworkMode::Singleplayer,
            starter_content: false,
            git_integration: true,
            ai_integration: true,
            modules: ModuleSelection::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectIndexEntry {
    pub id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    pub template: ProjectTemplateKind,
    pub last_opened_unix_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectRegistryIndex {
    pub recent: Vec<ProjectIndexEntry>,
}

/// Manages project creation, validation, indexing, duplication, import, and renaming.
#[derive(Debug, Clone)]
pub struct ProjectManager {
    registry_file: PathBuf,
}

impl ProjectManager {
    #[must_use]
    pub fn new(registry_file: impl Into<PathBuf>) -> Self {
        Self {
            registry_file: registry_file.into(),
        }
    }

    #[must_use]
    pub fn default_user_registry() -> Self {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join(".config/aurex-engine/projects.json"))
    }

    pub fn load_registry(&self) -> EngineResult<ProjectRegistryIndex> {
        if !self.registry_file.exists() {
            return Ok(ProjectRegistryIndex::default());
        }
        let text = fs::read_to_string(&self.registry_file)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn save_registry(&self, index: &ProjectRegistryIndex) -> EngineResult<()> {
        if let Some(parent) = self.registry_file.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(index)?;
        fs::write(&self.registry_file, json)?;
        Ok(())
    }

    /// Create a complete standalone Aurex game project on disk with real directories,
    /// manifest, default world file, optional script crate, and optional Git repository.
    pub fn create_project(
        &self,
        req: CreateProjectRequest,
    ) -> EngineResult<(PathBuf, ProjectManifest)> {
        let trimmed_name = req.name.trim();
        if trimmed_name.is_empty() {
            return Err(EngineError::validation("Project name cannot be empty"));
        }

        let slug = sanitize_slug(trimmed_name);
        let project_root = if req.location.file_name().and_then(|n| n.to_str()) == Some(&slug) {
            req.location.clone()
        } else {
            req.location.join(&slug)
        };

        if project_root.join(PROJECT_MANIFEST_FILE).exists() {
            return Err(EngineError::already_exists(format!(
                "A project already exists at {}",
                project_root.display()
            )));
        }

        let now = current_unix_secs();
        let default_world = "worlds/main.aurex_world.json".to_string();
        let manifest = ProjectManifest {
            schema_version: 1,
            id: ProjectId::new(),
            name: trimmed_name.to_string(),
            description: req.description,
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            template: req.template,
            icon_path: req.icon_path,
            target_platforms: if req.target_platforms.is_empty() {
                vec![TargetPlatform::LinuxX64]
            } else {
                req.target_platforms
            },
            rendering_profile: req.rendering_profile,
            network_mode: req.network_mode,
            starter_content: req.starter_content,
            git_integration: req.git_integration,
            ai_integration: req.ai_integration,
            default_world: default_world.clone(),
            modules: req.modules,
            created_unix_secs: now,
            last_opened_unix_secs: now,
        };

        for dir in [
            "assets/meshes",
            "assets/textures",
            "assets/audio",
            "assets/materials",
            "blueprints",
            "brains",
            "prefabs",
            "worlds",
            "saves",
            "mods",
            "build",
            "config",
            "scripts/src",
        ] {
            fs::create_dir_all(project_root.join(dir))?;
        }

        let toml_str = toml::to_string_pretty(&manifest)
            .map_err(|e| EngineError::validation(format!("Failed to serialize manifest: {e}")))?;
        fs::write(project_root.join(PROJECT_MANIFEST_FILE), toml_str)?;

        // Write an honest initial world file. For EmptyProject without starter content,
        // the entities array is strictly empty (`[]`).
        let initial_entities =
            if manifest.template != ProjectTemplateKind::EmptyProject && manifest.starter_content {
                serde_json::json!([
                    {
                        "name": "SunLight",
                        "position": [0.0, 12.0, 0.0],
                        "rotation_deg": [-48.0, 35.0, 0.0],
                        "scale": [1.0, 1.0, 1.0],
                        "primitive": "none"
                    },
                    {
                        "name": "GroundPlane",
                        "position": [0.0, 0.0, 0.0],
                        "rotation_deg": [0.0, 0.0, 0.0],
                        "scale": [40.0, 1.0, 40.0],
                        "primitive": "plane"
                    }
                ])
            } else {
                serde_json::json!([])
            };

        let world_doc = serde_json::json!({
            "schema_version": 1,
            "world_name": "Main",
            "seed": 1337,
            "entities": initial_entities,
            "is_empty_template": manifest.template == ProjectTemplateKind::EmptyProject && !manifest.starter_content
        });
        fs::write(
            project_root.join(&default_world),
            serde_json::to_string_pretty(&world_doc)?,
        )?;

        if manifest.modules.rust_scripting {
            let cargo_toml = format!(
                "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n",
                slug.replace('-', "_")
            );
            fs::write(project_root.join("scripts/Cargo.toml"), cargo_toml)?;
            fs::write(
                project_root.join("scripts/src/lib.rs"),
                "#![forbid(unsafe_code)]\n\n// User gameplay scripts and custom components for this project.\n",
            )?;
        }

        if manifest.git_integration {
            let _ = fs::write(
                project_root.join(".gitignore"),
                "target/\nsaves/\nbuild/\n*.tmp\n",
            );
            let _ = Command::new("git")
                .arg("init")
                .arg("-b")
                .arg("main")
                .current_dir(&project_root)
                .output();
        }

        self.register_recent(&project_root, &manifest)?;
        Ok((project_root, manifest))
    }

    pub fn open_project(&self, project_root: &Path) -> EngineResult<ProjectManifest> {
        let manifest_path = project_root.join(PROJECT_MANIFEST_FILE);
        if !manifest_path.exists() {
            return Err(EngineError::not_found(format!(
                "No {} found in {}",
                PROJECT_MANIFEST_FILE,
                project_root.display()
            )));
        }
        let text = fs::read_to_string(&manifest_path)?;
        let mut manifest: ProjectManifest = toml::from_str(&text)
            .map_err(|e| EngineError::validation(format!("Invalid project manifest: {e}")))?;
        manifest.last_opened_unix_secs = current_unix_secs();
        let updated = toml::to_string_pretty(&manifest)
            .map_err(|e| EngineError::validation(format!("Serialize error: {e}")))?;
        fs::write(&manifest_path, updated)?;
        self.register_recent(project_root, &manifest)?;
        Ok(manifest)
    }

    pub fn import_project(&self, project_root: &Path) -> EngineResult<ProjectManifest> {
        self.open_project(project_root)
    }

    pub fn rename_project(
        &self,
        project_root: &Path,
        new_name: &str,
    ) -> EngineResult<ProjectManifest> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(EngineError::validation("New project name cannot be empty"));
        }
        let mut manifest = self.open_project(project_root)?;
        manifest.name = trimmed.to_string();
        let updated = toml::to_string_pretty(&manifest)
            .map_err(|e| EngineError::validation(format!("Serialize error: {e}")))?;
        fs::write(project_root.join(PROJECT_MANIFEST_FILE), updated)?;
        self.register_recent(project_root, &manifest)?;
        Ok(manifest)
    }

    pub fn duplicate_project(
        &self,
        source_root: &Path,
        dest_parent: &Path,
        new_name: &str,
    ) -> EngineResult<(PathBuf, ProjectManifest)> {
        let source_manifest = self.open_project(source_root)?;
        let slug = sanitize_slug(new_name);
        let dest_root = dest_parent.join(&slug);
        if dest_root.exists() {
            return Err(EngineError::already_exists(format!(
                "Destination {} already exists",
                dest_root.display()
            )));
        }
        copy_dir_recursive(source_root, &dest_root)?;
        let mut new_manifest = source_manifest;
        new_manifest.id = ProjectId::new();
        new_manifest.name = new_name.trim().to_string();
        new_manifest.created_unix_secs = current_unix_secs();
        new_manifest.last_opened_unix_secs = new_manifest.created_unix_secs;
        let toml_str = toml::to_string_pretty(&new_manifest)
            .map_err(|e| EngineError::validation(format!("Serialize error: {e}")))?;
        fs::write(dest_root.join(PROJECT_MANIFEST_FILE), toml_str)?;
        self.register_recent(&dest_root, &new_manifest)?;
        Ok((dest_root, new_manifest))
    }

    /// Safely deletes an existing project directory only when `confirm == true` and a manifest is present.
    pub fn delete_project(&self, project_root: &Path, confirm: bool) -> EngineResult<()> {
        if !confirm {
            return Err(EngineError::validation(
                "Project deletion requires explicit confirm=true flag",
            ));
        }
        let manifest_path = project_root.join(PROJECT_MANIFEST_FILE);
        if !manifest_path.exists() {
            return Err(EngineError::not_found(format!(
                "No {} found in {}",
                PROJECT_MANIFEST_FILE,
                project_root.display()
            )));
        }
        let canonical =
            fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
        fs::remove_dir_all(project_root)?;
        let mut index = self.load_registry()?;
        index.recent.retain(|e| e.path != canonical);
        self.save_registry(&index)?;
        Ok(())
    }

    /// Validates project manifest, default world file, and required directory layout.
    pub fn validate_project(&self, project_root: &Path) -> EngineResult<Vec<String>> {
        let manifest_path = project_root.join(PROJECT_MANIFEST_FILE);
        if !manifest_path.exists() {
            return Err(EngineError::not_found(format!(
                "Missing {}",
                PROJECT_MANIFEST_FILE
            )));
        }
        let text = fs::read_to_string(&manifest_path)?;
        let manifest: ProjectManifest = toml::from_str(&text)
            .map_err(|e| EngineError::validation(format!("Invalid manifest: {e}")))?;

        let mut warnings = Vec::new();
        if !project_root.join(&manifest.default_world).exists() {
            warnings.push(format!(
                "Missing default world file: {}",
                manifest.default_world
            ));
        }
        for dir in ["worlds", "assets"] {
            if !project_root.join(dir).is_dir() {
                warnings.push(format!("Missing standard directory: {dir}/"));
            }
        }
        if manifest.modules.rust_scripting && !project_root.join("scripts/Cargo.toml").exists() {
            warnings.push("rust_scripting enabled but scripts/Cargo.toml missing".to_string());
        }
        Ok(warnings)
    }

    fn register_recent(&self, project_root: &Path, manifest: &ProjectManifest) -> EngineResult<()> {
        let mut index = self.load_registry()?;
        let canonical =
            fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
        index
            .recent
            .retain(|entry| entry.path != canonical && entry.id != manifest.id);
        index.recent.insert(
            0,
            ProjectIndexEntry {
                id: manifest.id,
                name: manifest.name.clone(),
                path: canonical,
                template: manifest.template,
                last_opened_unix_secs: manifest.last_opened_unix_secs,
            },
        );
        index.recent.truncate(50);
        self.save_registry(&index)
    }
}

fn sanitize_slug(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "aurex-game".to_string()
    } else {
        trimmed
    }
}

fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> EngineResult<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" || name == "target" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(name);
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}
