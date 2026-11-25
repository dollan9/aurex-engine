#![forbid(unsafe_code)]

use crate::theme::{AurexPalette, EditorThemeMode};
use aurex_animation::{BlendNode1D, BlendTree1D, CharacterTemplate, EquipmentSocket, Skeleton};
use aurex_audio::AudioMixerState;
use aurex_core::{EngineSettings, EntityUuid, FeatureStatus, RenderingProfile};
use aurex_gameplay::{GameplayModuleId, RuntimeUiCanvas, RuntimeUiWidget, RuntimeUiWidgetKind};
use aurex_project::{ModuleSelection, NetworkMode, ProjectTemplateKind, TargetPlatform};
use aurex_rendering::{
    CameraMode, GizmoMode, MaterialConnection, MaterialGraph, MaterialNode, ParticleEmitterConfig,
    ParticleSystemRuntime, RenderMode, ViewportCamera,
};
use aurex_scripting::ScriptDiagnostic;
use egui_dock::DockState;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// High-level workspace domain categories to keep the studio ribbon structured and clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WorkspaceCategory {
    #[default]
    Core,
    CharactersAi,
    Simulation,
    Systems,
    Studio,
}

impl WorkspaceCategory {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Core,
            Self::CharactersAi,
            Self::Simulation,
            Self::Systems,
            Self::Studio,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Core => "Core 3D",
            Self::CharactersAi => "Characters & NPC",
            Self::Simulation => "Living World",
            Self::Systems => "Systems & Media",
            Self::Studio => "Studio & Build",
        }
    }

    #[must_use]
    pub fn workspaces(self) -> &'static [WorkspaceKind] {
        match self {
            Self::Core => &[
                WorkspaceKind::World,
                WorkspaceKind::Terrain,
                WorkspaceKind::Assets,
                WorkspaceKind::Materials,
            ],
            Self::CharactersAi => &[
                WorkspaceKind::Animation,
                WorkspaceKind::Characters,
                WorkspaceKind::NpcEngine,
                WorkspaceKind::BrainEditor,
                WorkspaceKind::Creatures,
                WorkspaceKind::Factions,
            ],
            Self::Simulation => &[
                WorkspaceKind::WorldGenerator,
                WorkspaceKind::Simulation,
                WorkspaceKind::WorldObserver,
            ],
            Self::Systems => &[
                WorkspaceKind::Gameplay,
                WorkspaceKind::VisualScripting,
                WorkspaceKind::UiDesigner,
                WorkspaceKind::Audio,
                WorkspaceKind::Effects,
                WorkspaceKind::ScriptEditor,
            ],
            Self::Studio => &[
                WorkspaceKind::Project,
                WorkspaceKind::AiAgents,
                WorkspaceKind::Profiler,
                WorkspaceKind::Debugger,
                WorkspaceKind::Plugins,
                WorkspaceKind::Build,
                WorkspaceKind::Settings,
            ],
        }
    }
}

/// Sorting modes for Project Manager list/cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSortMode {
    #[default]
    LastOpened,
    NameAsc,
    NameDesc,
    Template,
}

impl ProjectSortMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LastOpened => "Last Opened",
            Self::NameAsc => "Name A-Z",
            Self::NameDesc => "Name Z-A",
            Self::Template => "Template",
        }
    }
}

/// Grid vs compact list display mode for Project Manager and Asset Browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewDisplayMode {
    #[default]
    Grid,
    List,
}

/// 4-step workflow for the redesigned New Game Creator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewGameStep {
    #[default]
    Template,
    Configure,
    Modules,
    Review,
}

impl NewGameStep {
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Template => 0,
            Self::Configure => 1,
            Self::Modules => 2,
            Self::Review => 3,
        }
    }

    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Template, Self::Configure, Self::Modules, Self::Review]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Template => "Choose Template",
            Self::Configure => "Configure Project",
            Self::Modules => "Engine Modules",
            Self::Review => "Review & Create",
        }
    }
}

/// Sub-tabs inside the dedicated NPC Engine workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcEditorTab {
    #[default]
    Overview,
    Personality,
    Needs,
    Memories,
    Relationships,
    Equipment,
    Intelligence,
}

impl NpcEditorTab {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Overview,
            Self::Personality,
            Self::Needs,
            Self::Memories,
            Self::Relationships,
            Self::Equipment,
            Self::Intelligence,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Personality => "Personality",
            Self::Needs => "Needs",
            Self::Memories => "Memories",
            Self::Relationships => "Relationships",
            Self::Equipment => "Equipment",
            Self::Intelligence => "Intelligence",
        }
    }
}

/// Dedicated Asset Browser UI state shared across Assets workspace and Bottom Panel.
#[derive(Debug, Clone)]
pub struct AssetBrowserState {
    pub active_folder: String,
    pub search_query: String,
    pub filter_kind: Option<String>,
    pub view_mode: ViewDisplayMode,
    pub thumb_size: f32,
    pub selected_asset: Option<aurex_core::AssetId>,
    pub import_modal_open: bool,
}

impl Default for AssetBrowserState {
    fn default() -> Self {
        Self {
            active_folder: "All Assets".to_string(),
            search_query: String::new(),
            filter_kind: None,
            view_mode: ViewDisplayMode::Grid,
            thumb_size: 96.0,
            selected_asset: None,
            import_modal_open: false,
        }
    }
}

/// Sorting modes for the World Outliner entity hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutlinerSortMode {
    #[default]
    NameAsc,
    NameDesc,
    EnabledFirst,
    ComponentsDesc,
}

impl OutlinerSortMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "A-Z",
            Self::NameDesc => "Z-A",
            Self::EnabledFirst => "Active",
            Self::ComponentsDesc => "Components",
        }
    }
}

/// Category filters for the World Outliner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutlinerFilterMode {
    #[default]
    All,
    Meshes,
    Lights,
    Npcs,
}

impl OutlinerFilterMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Meshes => "Meshes",
            Self::Lights => "Lights",
            Self::Npcs => "NPCs",
        }
    }
}

/// All 26 mandatory Editor Workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkspaceKind {
    Project,
    World,
    Terrain,
    Assets,
    Materials,
    Animation,
    Characters,
    NpcEngine,
    BrainEditor,
    Creatures,
    Factions,
    WorldGenerator,
    Simulation,
    WorldObserver,
    Gameplay,
    VisualScripting,
    UiDesigner,
    Audio,
    Effects,
    AiAgents,
    Profiler,
    Debugger,
    Plugins,
    Build,
    Settings,
    ScriptEditor,
}

impl WorkspaceKind {
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::Project,
            Self::World,
            Self::Terrain,
            Self::Assets,
            Self::Materials,
            Self::Animation,
            Self::Characters,
            Self::NpcEngine,
            Self::BrainEditor,
            Self::Creatures,
            Self::Factions,
            Self::WorldGenerator,
            Self::Simulation,
            Self::WorldObserver,
            Self::Gameplay,
            Self::VisualScripting,
            Self::UiDesigner,
            Self::Audio,
            Self::Effects,
            Self::AiAgents,
            Self::Profiler,
            Self::Debugger,
            Self::Plugins,
            Self::Build,
            Self::Settings,
            Self::ScriptEditor,
        ]
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::World => "World",
            Self::Terrain => "Terrain",
            Self::Assets => "Assets",
            Self::Materials => "Materials",
            Self::Animation => "Animation",
            Self::Characters => "Characters",
            Self::NpcEngine => "NPC Engine",
            Self::BrainEditor => "Brain Editor",
            Self::Creatures => "Creatures",
            Self::Factions => "Factions",
            Self::WorldGenerator => "World Generator",
            Self::Simulation => "Simulation",
            Self::WorldObserver => "World Observer",
            Self::Gameplay => "Gameplay",
            Self::VisualScripting => "Visual Scripting",
            Self::UiDesigner => "UI Designer",
            Self::Audio => "Audio",
            Self::Effects => "Effects",
            Self::AiAgents => "AI Agents",
            Self::Profiler => "Profiler",
            Self::Debugger => "Debugger",
            Self::Plugins => "Plugins",
            Self::Build => "Build",
            Self::Settings => "Settings",
            Self::ScriptEditor => "Script Editor",
        }
    }

    #[must_use]
    pub fn backend_status(&self) -> FeatureStatus {
        match self {
            Self::World | Self::Assets | Self::NpcEngine | Self::WorldObserver => {
                FeatureStatus::Implemented
            }
            Self::Project
            | Self::Terrain
            | Self::Materials
            | Self::Animation
            | Self::Characters
            | Self::BrainEditor
            | Self::Creatures
            | Self::Factions
            | Self::WorldGenerator
            | Self::Simulation
            | Self::Gameplay
            | Self::VisualScripting
            | Self::UiDesigner
            | Self::Audio
            | Self::Effects
            | Self::AiAgents
            | Self::Profiler
            | Self::Debugger
            | Self::Plugins
            | Self::Build
            | Self::Settings
            | Self::ScriptEditor => FeatureStatus::InDevelopment,
        }
    }

    #[must_use]
    pub fn category(self) -> WorkspaceCategory {
        match self {
            Self::World | Self::Terrain | Self::Assets | Self::Materials => WorkspaceCategory::Core,
            Self::Animation
            | Self::Characters
            | Self::NpcEngine
            | Self::BrainEditor
            | Self::Creatures
            | Self::Factions => WorkspaceCategory::CharactersAi,
            Self::WorldGenerator | Self::Simulation | Self::WorldObserver => {
                WorkspaceCategory::Simulation
            }
            Self::Gameplay
            | Self::VisualScripting
            | Self::UiDesigner
            | Self::Audio
            | Self::Effects
            | Self::ScriptEditor => WorkspaceCategory::Systems,
            Self::Project
            | Self::AiAgents
            | Self::Profiler
            | Self::Debugger
            | Self::Plugins
            | Self::Build
            | Self::Settings => WorkspaceCategory::Studio,
        }
    }

    #[must_use]
    pub fn from_cli_name(name: &str) -> Option<Self> {
        let low = name
            .trim()
            .to_ascii_lowercase()
            .replace(['_', ' ', '-'], "");
        Self::all()
            .iter()
            .copied()
            .find(|w| w.label().to_ascii_lowercase().replace(' ', "") == low)
    }
}

/// All 10 specialized sub-editors inside Gameplay / Domain views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecializedEditorKind {
    Relationships,
    Economy,
    Inventory,
    Crafting,
    Skills,
    Weapons,
    Vehicles,
    Physics,
    Saves,
    Networking,
}

impl SpecializedEditorKind {
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::Relationships,
            Self::Economy,
            Self::Inventory,
            Self::Crafting,
            Self::Skills,
            Self::Weapons,
            Self::Vehicles,
            Self::Physics,
            Self::Saves,
            Self::Networking,
        ]
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Relationships => "Relationships",
            Self::Economy => "Economy",
            Self::Inventory => "Inventory",
            Self::Crafting => "Crafting",
            Self::Skills => "Skills",
            Self::Weapons => "Weapons",
            Self::Vehicles => "Vehicles",
            Self::Physics => "Physics",
            Self::Saves => "Saves",
            Self::Networking => "Networking",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BottomTabKind {
    AssetBrowser,
    Console,
    OutputLog,
    Problems,
    Terminal,
    BuildOutput,
    AiActivity,
    Profiler,
    Timeline,
    Debugger,
}

impl BottomTabKind {
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::AssetBrowser,
            Self::Console,
            Self::OutputLog,
            Self::Problems,
            Self::Terminal,
            Self::BuildOutput,
            Self::AiActivity,
            Self::Profiler,
            Self::Timeline,
            Self::Debugger,
        ]
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::AssetBrowser => "Asset Browser",
            Self::Console => "Console",
            Self::OutputLog => "Output Log",
            Self::Problems => "Problems",
            Self::Terminal => "Terminal",
            Self::BuildOutput => "Build Output",
            Self::AiActivity => "AI Activity",
            Self::Profiler => "Profiler",
            Self::Timeline => "Timeline",
            Self::Debugger => "Debugger",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectManagerSection {
    Home,
    NewGame,
    OpenGame,
    RecentProjects,
    AllProjects,
    ImportProject,
    DuplicateProject,
    RenameProject,
    ProjectTemplates,
    AssetLibrary,
    PluginManager,
    EngineSettings,
    AiConnections,
    Documentation,
}

impl ProjectManagerSection {
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::NewGame => "New Game",
            Self::OpenGame => "Open Game",
            Self::RecentProjects => "Recent Projects",
            Self::AllProjects => "All Projects",
            Self::ImportProject => "Import Project",
            Self::DuplicateProject => "Duplicate Project",
            Self::RenameProject => "Rename Project",
            Self::ProjectTemplates => "Templates",
            Self::AssetLibrary => "Asset Library",
            Self::PluginManager => "Plugins",
            Self::EngineSettings => "Settings",
            Self::AiConnections => "AI Connections",
            Self::Documentation => "Documentation",
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewGameWizardState {
    pub template: ProjectTemplateKind,
    pub game_name: String,
    pub location: String,
    pub description: String,
    pub icon_path: String,
    pub target_linux: bool,
    pub target_windows: bool,
    pub rendering_profile: RenderingProfile,
    pub network_mode: NetworkMode,
    pub rust_scripting: bool,
    pub visual_scripting: bool,
    pub living_world: bool,
    pub npc_engine: bool,
    pub terrain_worldgen: bool,
    pub starter_content: bool,
    pub git_integration: bool,
    pub ai_integration: bool,
    pub enabled_gameplay: BTreeSet<GameplayModuleId>,
}

impl Default for NewGameWizardState {
    fn default() -> Self {
        Self {
            template: ProjectTemplateKind::EmptyProject,
            game_name: "Untitled Game".to_string(),
            location: "/home/dollan/Workspace/DorexProjects".to_string(),
            description: String::new(),
            icon_path: String::new(),
            target_linux: true,
            target_windows: true,
            rendering_profile: RenderingProfile::Balanced,
            network_mode: NetworkMode::Singleplayer,
            rust_scripting: true,
            visual_scripting: true,
            living_world: false,
            npc_engine: false,
            terrain_worldgen: false,
            starter_content: false,
            git_integration: true,
            ai_integration: true,
            enabled_gameplay: BTreeSet::new(),
        }
    }
}

impl NewGameWizardState {
    #[must_use]
    pub fn to_modules(&self) -> ModuleSelection {
        ModuleSelection {
            rust_scripting: self.rust_scripting,
            visual_scripting: self.visual_scripting,
            living_world: self.living_world,
            npc_engine: self.npc_engine,
            terrain_and_worldgen: self.terrain_worldgen,
            physics: true,
            audio: true,
            networking: self.network_mode == NetworkMode::Multiplayer,
            modding: false,
            gameplay_modules: self
                .enabled_gameplay
                .iter()
                .map(|m| m.id_str().to_string())
                .collect(),
        }
    }

    #[must_use]
    pub fn to_platforms(&self) -> Vec<TargetPlatform> {
        let mut p = Vec::new();
        if self.target_linux {
            p.push(TargetPlatform::LinuxX64);
        }
        if self.target_windows {
            p.push(TargetPlatform::WindowsX64);
        }
        if p.is_empty() {
            p.push(TargetPlatform::LinuxX64);
        }
        p
    }
}

/// Docked panel identifiers inside the Main Editor `DockArea`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockTab {
    WorldOutliner,
    Viewport3D,
    WorkspaceCanvas,
    Inspector,
    BottomDeck,
}

impl DockTab {
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self {
            Self::WorldOutliner => "World Outliner",
            Self::Viewport3D => "3D Viewport",
            Self::WorkspaceCanvas => "Active Workspace",
            Self::Inspector => "Inspector",
            Self::BottomDeck => "Bottom Panel",
        }
    }
}

#[must_use]
pub fn default_dock_state() -> DockState<DockTab> {
    let mut dock = DockState::new(vec![DockTab::Viewport3D, DockTab::WorkspaceCanvas]);
    let surface = dock.main_surface_mut();
    let [center, _right] =
        surface.split_right(egui_dock::NodeIndex::root(), 0.77, vec![DockTab::Inspector]);
    let [center_main, _left] = surface.split_left(center, 0.23, vec![DockTab::WorldOutliner]);
    let [_top, _bottom] = surface.split_below(center_main, 0.72, vec![DockTab::BottomDeck]);
    dock
}

#[derive(Debug, Clone)]
pub struct ScriptEditorState {
    pub active_file: Option<PathBuf>,
    pub buffer: String,
    pub diagnostics: Vec<ScriptDiagnostic>,
    pub find_query: String,
    pub replace_query: String,
    pub show_line_numbers: bool,
    pub last_compile_output: String,
}

impl Default for ScriptEditorState {
    fn default() -> Self {
        Self {
            active_file: None,
            buffer: "#![forbid(unsafe_code)]\n\n// Open or create a Rust script file from the project tree.\n".to_string(),
            diagnostics: Vec::new(),
            find_query: String::new(),
            replace_query: String::new(),
            show_line_numbers: true,
            last_compile_output: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NodeCanvasState {
    pub pan: [f32; 2],
    pub zoom: f32,
    pub active_blueprint: String,
    pub active_brain: String,
    pub selected_node_id: Option<String>,
    pub wire_source_node: Option<String>,
    pub search_query: String,
    pub show_minimap: bool,
    pub show_library: bool,
    pub show_inspector: bool,
    pub comment_groups: Vec<(String, [f32; 2], [f32; 2])>,
}

impl Default for NodeCanvasState {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            zoom: 1.0,
            active_blueprint: String::new(),
            active_brain: String::new(),
            selected_node_id: None,
            wire_source_node: None,
            search_query: String::new(),
            show_minimap: true,
            show_library: true,
            show_inspector: true,
            comment_groups: vec![(
                "Main Execution Flow".to_string(),
                [24.0, 44.0],
                [460.0, 148.0],
            )],
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorldObserverState {
    pub pan: [f32; 2],
    pub zoom: f32,
    pub selected_npc: Option<EntityUuid>,
    pub show_chunks: bool,
    pub show_routes: bool,
    pub show_settlements: bool,
    pub show_groups: bool,
    pub show_lod_rings: bool,
    pub sim_speed: f64,
    pub timeline_hour: f32,
}

impl Default for WorldObserverState {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            zoom: 1.0,
            selected_npc: None,
            show_chunks: true,
            show_routes: true,
            show_settlements: true,
            show_groups: true,
            show_lod_rings: true,
            sim_speed: 1.0,
            timeline_hour: 12.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditorUiState {
    pub show_project_manager: bool,
    pub pm_section: ProjectManagerSection,
    pub pm_search: String,
    pub pm_sort: ProjectSortMode,
    pub pm_view_mode: ViewDisplayMode,
    pub pm_filter_template: Option<ProjectTemplateKind>,
    pub pm_registry_cache: Option<aurex_project::ProjectRegistryIndex>,
    pub pm_registry_dirty: bool,
    pub pm_registry_loads: u64,
    pub mcp_ipc_active: bool,
    pub wizard: NewGameWizardState,
    pub wizard_step: NewGameStep,
    pub wizard_module_search: String,
    pub wizard_module_category: String,
    pub open_path_input: String,
    pub duplicate_source_input: String,
    pub duplicate_dest_input: String,
    pub duplicate_name_input: String,
    pub rename_path_input: String,
    pub rename_name_input: String,
    pub theme_mode: EditorThemeMode,
    pub ui_scale: f32,
    pub settings: EngineSettings,
    pub active_workspace: WorkspaceKind,
    pub active_workspace_category: WorkspaceCategory,
    pub active_specialized: SpecializedEditorKind,
    pub active_bottom_tab: BottomTabKind,
    pub bottom_panel_collapsed: bool,
    pub notifications_open: bool,
    pub notifications: Vec<String>,
    pub outliner_search: String,
    pub outliner_sort: OutlinerSortMode,
    pub outliner_filter: OutlinerFilterMode,
    pub outliner_selected: Option<EntityUuid>,
    pub outliner_multi_selected: BTreeSet<EntityUuid>,
    pub outliner_hidden: BTreeSet<EntityUuid>,
    pub outliner_locked: BTreeSet<EntityUuid>,
    pub inspector_add_comp_open: bool,
    pub inspector_add_comp_search: String,
    pub viewport_show_hud: bool,
    pub viewport_ortho: bool,
    pub viewport_show_grid: bool,
    pub viewport_show_gizmos: bool,
    pub viewport_camera: ViewportCamera,
    pub camera_mode: CameraMode,
    pub render_mode: RenderMode,
    pub gizmo_mode: GizmoMode,
    pub select_tool_active: bool,
    pub local_space: bool,
    pub pivot_center: bool,
    pub grid_snap: bool,
    pub rotation_snap: bool,
    pub viewport_maximized: bool,
    pub command_palette_open: bool,
    pub command_palette_query: String,
    pub console_input: String,
    pub console_logs: Vec<String>,
    pub build_output_logs: Vec<String>,
    pub status_banner: String,
    pub dirty: bool,
    pub script_editor: ScriptEditorState,
    pub node_canvas: NodeCanvasState,
    pub observer: WorldObserverState,
    pub asset_browser: AssetBrowserState,
    pub npc_tab: NpcEditorTab,
    pub npc_search: String,
    pub material_graph: MaterialGraph,
    pub terrain_brush_radius: f32,
    pub terrain_brush_strength: f32,
    pub terrain_brush_kind: usize,
    pub new_component_id: String,
    pub new_component_name: String,
    pub new_script_name: String,
    pub new_blueprint_name: String,
    pub new_brain_name: String,
    pub new_faction_name: String,
    pub import_asset_path: String,
    pub selected_npc_inspect: Option<EntityUuid>,
    pub delete_confirm_path: Option<PathBuf>,
    pub anim_skeleton: Skeleton,
    pub anim_blend_speed: f32,
    pub anim_blend_tree: BlendTree1D,
    pub anim_ik_target: [f32; 3],
    pub char_template: CharacterTemplate,
    pub char_validation_msg: String,
    pub ui_canvas: RuntimeUiCanvas,
    pub ui_new_widget_id: String,
    pub ui_new_widget_kind: usize,
    pub audio_mixer: AudioMixerState,
    pub audio_emitter_pos: [f32; 3],
    pub audio_emitter_max_dist: f32,
    pub audio_emitter_occluded: bool,
    pub vfx_runtime: ParticleSystemRuntime,
}

impl Default for EditorUiState {
    fn default() -> Self {
        let anim_skeleton = Skeleton::humanoid_default();
        let anim_blend_tree = BlendTree1D {
            name: "Locomotion".into(),
            entries: vec![
                BlendNode1D {
                    threshold: 0.0,
                    clip_name: "Idle".into(),
                },
                BlendNode1D {
                    threshold: 2.2,
                    clip_name: "Walk".into(),
                },
                BlendNode1D {
                    threshold: 6.0,
                    clip_name: "Run".into(),
                },
            ],
        };
        let char_template = CharacterTemplate {
            name: "BaseCharacter".into(),
            height_m: 1.78,
            body_variation: 0.5,
            clothing_slots: BTreeMap::new(),
            hair_asset: None,
            sockets: vec![EquipmentSocket {
                name: "headgear".into(),
                bone_name: "head".into(),
                offset: [0.0, 0.1, 0.0],
            }],
            movement_speed_walk: 2.2,
            movement_speed_run: 6.0,
        };
        let mut ui_canvas = RuntimeUiCanvas::new("MainHUD", "en");
        let _ = ui_canvas.add_widget(
            None,
            RuntimeUiWidget::new("health_bar", RuntimeUiWidgetKind::ProgressBar),
        );
        ui_canvas.compute_layout(1280.0, 720.0);

        let mut base_color = MaterialNode::color_constant(1, [0.56, 0.60, 0.68, 1.0]);
        base_color.label = "Base Color".to_string();
        let mut metallic = MaterialNode::scalar(2, 0.35);
        metallic.label = "Metallic".to_string();
        let mut roughness = MaterialNode::scalar(3, 0.32);
        roughness.label = "Roughness".to_string();
        let mut pbr_out = MaterialNode::pbr_output(4);
        pbr_out.label = "PBR Surface".to_string();
        let material_graph = MaterialGraph {
            nodes: vec![base_color, metallic, roughness, pbr_out],
            connections: vec![
                MaterialConnection {
                    from_node: 1,
                    from_slot: "rgba".to_string(),
                    to_node: 4,
                    to_slot: "base_color".to_string(),
                },
                MaterialConnection {
                    from_node: 2,
                    from_slot: "value".to_string(),
                    to_node: 4,
                    to_slot: "metallic".to_string(),
                },
                MaterialConnection {
                    from_node: 3,
                    from_slot: "value".to_string(),
                    to_node: 4,
                    to_slot: "roughness".to_string(),
                },
            ],
        };

        Self {
            show_project_manager: true,
            pm_section: ProjectManagerSection::RecentProjects,
            pm_search: String::new(),
            pm_sort: ProjectSortMode::LastOpened,
            pm_view_mode: ViewDisplayMode::Grid,
            pm_filter_template: None,
            pm_registry_cache: None,
            pm_registry_dirty: true,
            pm_registry_loads: 0,
            mcp_ipc_active: false,
            wizard: NewGameWizardState::default(),
            wizard_step: NewGameStep::Template,
            wizard_module_search: String::new(),
            wizard_module_category: "All".to_string(),
            open_path_input: String::new(),
            duplicate_source_input: String::new(),
            duplicate_dest_input: "/home/dollan/Workspace/DorexProjects".to_string(),
            duplicate_name_input: String::new(),
            rename_path_input: String::new(),
            rename_name_input: String::new(),
            theme_mode: EditorThemeMode::IndustrialDark,
            ui_scale: 1.0,
            settings: EngineSettings::default(),
            active_workspace: WorkspaceKind::World,
            active_workspace_category: WorkspaceCategory::Core,
            active_specialized: SpecializedEditorKind::Inventory,
            active_bottom_tab: BottomTabKind::AssetBrowser,
            bottom_panel_collapsed: false,
            notifications_open: false,
            notifications: vec!["Dorex Engine studio initialized cleanly.".to_string()],
            outliner_search: String::new(),
            outliner_sort: OutlinerSortMode::NameAsc,
            outliner_filter: OutlinerFilterMode::All,
            outliner_selected: None,
            outliner_multi_selected: BTreeSet::new(),
            outliner_hidden: BTreeSet::new(),
            outliner_locked: BTreeSet::new(),
            inspector_add_comp_open: false,
            inspector_add_comp_search: String::new(),
            viewport_show_hud: true,
            viewport_ortho: false,
            viewport_show_grid: true,
            viewport_show_gizmos: true,
            viewport_camera: ViewportCamera::default(),
            camera_mode: CameraMode::FreeFly,
            render_mode: RenderMode::Lit,
            gizmo_mode: GizmoMode::Move,
            select_tool_active: false,
            local_space: false,
            pivot_center: true,
            grid_snap: true,
            rotation_snap: true,
            viewport_maximized: false,
            command_palette_open: false,
            command_palette_query: String::new(),
            console_input: String::new(),
            console_logs: vec!["Dorex Engine initialized cleanly.".to_string()],
            build_output_logs: Vec::new(),
            status_banner: "Ready".to_string(),
            dirty: false,
            script_editor: ScriptEditorState::default(),
            node_canvas: NodeCanvasState::default(),
            observer: WorldObserverState::default(),
            asset_browser: AssetBrowserState::default(),
            npc_tab: NpcEditorTab::Overview,
            npc_search: String::new(),
            material_graph,
            terrain_brush_radius: 4.0,
            terrain_brush_strength: 0.4,
            terrain_brush_kind: 0,
            new_component_id: "game.custom_component".to_string(),
            new_component_name: "Custom Component".to_string(),
            new_script_name: "custom_behavior".to_string(),
            new_blueprint_name: "NewBlueprint".to_string(),
            new_brain_name: "DefaultNpcBrain".to_string(),
            new_faction_name: "Settlers".to_string(),
            import_asset_path: String::new(),
            selected_npc_inspect: None,
            delete_confirm_path: None,
            anim_skeleton,
            anim_blend_speed: 1.8,
            anim_blend_tree,
            anim_ik_target: [0.0, -0.75, 0.2],
            char_template,
            char_validation_msg: "Valid rig".to_string(),
            ui_canvas,
            ui_new_widget_id: "ammo_counter".to_string(),
            ui_new_widget_kind: 1,
            audio_mixer: AudioMixerState::default(),
            audio_emitter_pos: [3.0, 1.0, 0.0],
            audio_emitter_max_dist: 32.0,
            audio_emitter_occluded: false,
            vfx_runtime: ParticleSystemRuntime::new(
                ParticleEmitterConfig::default(),
                [0.0, 0.0, 0.0],
            ),
        }
    }
}

impl EditorUiState {
    #[must_use]
    pub fn palette(&self) -> AurexPalette {
        AurexPalette::for_mode(self.theme_mode)
    }

    /// Returns cached project registry entries, reading from disk only on initial load
    /// or after `invalidate_project_registry_cache()` is called.
    pub fn cached_project_entries(
        &mut self,
        pm: &aurex_project::ProjectManager,
    ) -> &[aurex_project::ProjectIndexEntry] {
        if self.pm_registry_cache.is_none() || self.pm_registry_dirty {
            let loaded = pm.load_registry().unwrap_or_default();
            self.pm_registry_cache = Some(loaded);
            self.pm_registry_dirty = false;
            self.pm_registry_loads = self.pm_registry_loads.saturating_add(1);
        }
        self.pm_registry_cache
            .as_ref()
            .map_or(&[], |r| r.recent.as_slice())
    }

    /// Marks the cached project registry dirty so the next Project Manager draw reloads it once.
    pub fn invalidate_project_registry_cache(&mut self) {
        self.pm_registry_dirty = true;
    }

    /// Replaces the current Outliner/Viewport selection with a single entity (or clears it).
    pub fn set_single_selection(&mut self, entity: Option<EntityUuid>) {
        self.outliner_multi_selected.clear();
        self.outliner_selected = entity;
    }

    /// Toggles an entity inside the multi-selection set and keeps `outliner_selected` consistent.
    pub fn toggle_multi_selection(&mut self, entity: EntityUuid) {
        if let Some(prev) = self.outliner_selected {
            self.outliner_multi_selected.insert(prev);
        }
        if !self.outliner_multi_selected.insert(entity) {
            self.outliner_multi_selected.remove(&entity);
            if self.outliner_selected == Some(entity) {
                self.outliner_selected = self.outliner_multi_selected.iter().next().copied();
            }
        } else {
            self.outliner_selected = Some(entity);
        }
    }

    /// Builds the ordered selection list mirrored into `CommandContext::selected_entities`.
    #[must_use]
    pub fn selected_entity_list(&self) -> Vec<EntityUuid> {
        let mut selected = Vec::with_capacity(self.outliner_multi_selected.len() + 1);
        if let Some(primary) = self.outliner_selected {
            selected.push(primary);
        }
        for id in &self.outliner_multi_selected {
            if !selected.contains(id) {
                selected.push(*id);
            }
        }
        selected
    }
}
