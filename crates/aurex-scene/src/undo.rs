#![forbid(unsafe_code)]

use crate::document::WorldDocument;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const DEFAULT_UNDO_HISTORY_LIMIT: usize = 100;

/// Single labeled world snapshot stored in the editor undo/redo history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoAction {
    pub label: String,
    pub snapshot: WorldDocument,
}

/// Bounded snapshot-based undo/redo history stack (default max 100 entries).
#[derive(Debug, Clone)]
pub struct UndoRedoStack {
    undo_stack: VecDeque<UndoAction>,
    redo_stack: VecDeque<UndoAction>,
    max_history: usize,
}

impl Default for UndoRedoStack {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoRedoStack {
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_history(DEFAULT_UNDO_HISTORY_LIMIT)
    }

    #[must_use]
    pub fn with_max_history(max_history: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history: max_history.max(1),
        }
    }

    /// Record the pre-edit snapshot under `label` and clear any pending redo branch.
    pub fn push_snapshot(&mut self, label: impl Into<String>, snapshot: WorldDocument) {
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(UndoAction {
            label: label.into(),
            snapshot,
        });
    }

    /// Revert to the most recent snapshot, pushing `current` onto the redo stack.
    pub fn undo(&mut self, current: &WorldDocument) -> Option<(String, WorldDocument)> {
        let action = self.undo_stack.pop_back()?;
        if self.redo_stack.len() >= self.max_history {
            self.redo_stack.pop_front();
        }
        self.redo_stack.push_back(UndoAction {
            label: action.label.clone(),
            snapshot: current.clone(),
        });
        Some((action.label, action.snapshot))
    }

    /// Re-apply the most recently undone snapshot, pushing `current` onto the undo stack.
    pub fn redo(&mut self, current: &WorldDocument) -> Option<(String, WorldDocument)> {
        let action = self.redo_stack.pop_back()?;
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(UndoAction {
            label: action.label.clone(),
            snapshot: current.clone(),
        });
        Some((action.label, action.snapshot))
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    #[must_use]
    pub fn max_history(&self) -> usize {
        self.max_history
    }
}
