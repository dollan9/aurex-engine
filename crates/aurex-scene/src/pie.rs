#![forbid(unsafe_code)]

use crate::document::WorldDocument;
use aurex_core::EngineResult;
use aurex_ecs::AurexWorld;

/// Isolated Play-In-Editor (PIE) runtime session.
///
/// Captures an immutable `editor_backup` of the active `WorldDocument` before spawning
/// an isolated `AurexWorld` for live simulation so gameplay mutations never corrupt
/// the editor scene.
pub struct PieSession {
    pub editor_backup: WorldDocument,
    pub runtime_world: AurexWorld,
}

impl PieSession {
    /// Start an isolated PIE session from `editor_scene`.
    pub fn start(editor_scene: &WorldDocument) -> EngineResult<Self> {
        let editor_backup = editor_scene.clone();
        let mut runtime_world = AurexWorld::new();
        editor_backup.apply_to_aurex_world(&mut runtime_world)?;
        Ok(Self {
            editor_backup,
            runtime_world,
        })
    }

    /// Stop the PIE session, discard the runtime ECS world, and return the pristine editor scene.
    #[must_use]
    pub fn stop(self) -> WorldDocument {
        self.editor_backup
    }
}
