#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use aurex_core::{EngineError, EngineResult};
use serde::{Deserialize, Serialize};

/// Supported runtime UI widget primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuntimeUiWidgetKind {
    Panel,
    Text,
    Button,
    ProgressBar,
    InventoryGrid,
    Minimap,
    SkillNode,
}

/// Normalized `[0.0, 1.0]` anchor range within the parent layout rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiAnchor {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl Default for UiAnchor {
    fn default() -> Self {
        Self::top_left()
    }
}

impl UiAnchor {
    #[must_use]
    pub const fn top_left() -> Self {
        Self {
            min: [0.0, 0.0],
            max: [0.0, 0.0],
        }
    }

    #[must_use]
    pub const fn top_right() -> Self {
        Self {
            min: [1.0, 0.0],
            max: [1.0, 0.0],
        }
    }

    #[must_use]
    pub const fn center() -> Self {
        Self {
            min: [0.5, 0.5],
            max: [0.5, 0.5],
        }
    }

    #[must_use]
    pub const fn bottom_center() -> Self {
        Self {
            min: [0.5, 1.0],
            max: [0.5, 1.0],
        }
    }

    #[must_use]
    pub const fn stretch() -> Self {
        Self {
            min: [0.0, 0.0],
            max: [1.0, 1.0],
        }
    }
}

/// 2D layout rectangle in logical screen pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Declarative binding from a gameplay data key to a widget property.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDataBinding {
    pub property: String,
    pub source_key: String,
    pub format: Option<String>,
}

/// Individual runtime UI widget node inside a `RuntimeUiCanvas`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeUiWidget {
    pub id: String,
    pub kind: RuntimeUiWidgetKind,
    pub anchor: UiAnchor,
    pub offset: UiRect,
    pub computed_rect: UiRect,
    pub text_key: Option<String>,
    pub bindings: Vec<UiDataBinding>,
    pub visible: bool,
    pub enabled: bool,
    pub children: Vec<String>,
}

impl RuntimeUiWidget {
    #[must_use]
    pub fn new(id: impl Into<String>, kind: RuntimeUiWidgetKind) -> Self {
        Self {
            id: id.into(),
            kind,
            anchor: UiAnchor::top_left(),
            offset: UiRect {
                x: 0.0,
                y: 0.0,
                width: 120.0,
                height: 36.0,
            },
            computed_rect: UiRect::default(),
            text_key: None,
            bindings: Vec::new(),
            visible: true,
            enabled: true,
            children: Vec::new(),
        }
    }
}

/// Runtime UI canvas managing anchored widget hierarchies, data bindings,
/// and localized string resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeUiCanvas {
    pub id: String,
    pub reference_resolution: [f32; 2],
    pub widgets: BTreeMap<String, RuntimeUiWidget>,
    pub root_widgets: Vec<String>,
    pub active_locale: String,
    pub localization: BTreeMap<String, BTreeMap<String, String>>,
    pub data_bindings: BTreeMap<String, String>,
}

impl RuntimeUiCanvas {
    #[must_use]
    pub fn new(id: impl Into<String>, active_locale: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            reference_resolution: [1920.0, 1080.0],
            widgets: BTreeMap::new(),
            root_widgets: Vec::new(),
            active_locale: active_locale.into(),
            localization: BTreeMap::new(),
            data_bindings: BTreeMap::new(),
        }
    }

    pub fn add_widget(
        &mut self,
        parent_id: Option<&str>,
        widget: RuntimeUiWidget,
    ) -> EngineResult<()> {
        if widget.id.trim().is_empty() {
            return Err(EngineError::invalid_input("Widget id cannot be empty"));
        }
        if self.widgets.contains_key(&widget.id) {
            return Err(EngineError::already_exists(format!(
                "Widget '{}' already exists in canvas",
                widget.id
            )));
        }
        let child_id = widget.id.clone();
        if let Some(pid) = parent_id {
            let parent = self.widgets.get_mut(pid).ok_or_else(|| {
                EngineError::not_found(format!("Parent widget '{pid}' not found"))
            })?;
            parent.children.push(child_id.clone());
        } else {
            self.root_widgets.push(child_id.clone());
        }
        self.widgets.insert(child_id, widget);
        Ok(())
    }

    pub fn compute_layout(&mut self, viewport_width: f32, viewport_height: f32) {
        let root_rect = UiRect {
            x: 0.0,
            y: 0.0,
            width: viewport_width.max(0.0),
            height: viewport_height.max(0.0),
        };
        let roots = self.root_widgets.clone();
        for root_id in roots {
            self.compute_widget_layout(&root_id, root_rect);
        }
    }

    fn compute_widget_layout(&mut self, widget_id: &str, parent_rect: UiRect) {
        let Some((anchor, offset, children)) = self
            .widgets
            .get(widget_id)
            .map(|w| (w.anchor, w.offset, w.children.clone()))
        else {
            return;
        };

        let anchor_min_x = parent_rect.x + parent_rect.width * anchor.min[0];
        let anchor_min_y = parent_rect.y + parent_rect.height * anchor.min[1];
        let anchor_max_x = parent_rect.x + parent_rect.width * anchor.max[0];
        let anchor_max_y = parent_rect.y + parent_rect.height * anchor.max[1];

        let stretched_x = (anchor.max[0] - anchor.min[0]).abs() > 0.001;
        let stretched_y = (anchor.max[1] - anchor.min[1]).abs() > 0.001;

        let x = anchor_min_x + offset.x;
        let y = anchor_min_y + offset.y;
        let width = if stretched_x {
            (anchor_max_x - anchor_min_x - offset.x * 2.0).max(0.0)
        } else {
            offset.width.max(0.0)
        };
        let height = if stretched_y {
            (anchor_max_y - anchor_min_y - offset.y * 2.0).max(0.0)
        } else {
            offset.height.max(0.0)
        };

        let rect = UiRect {
            x,
            y,
            width,
            height,
        };
        if let Some(widget) = self.widgets.get_mut(widget_id) {
            widget.computed_rect = rect;
        }
        for child_id in children {
            self.compute_widget_layout(&child_id, rect);
        }
    }

    pub fn set_translation(
        &mut self,
        locale: impl Into<String>,
        key: impl Into<String>,
        text: impl Into<String>,
    ) {
        self.localization
            .entry(locale.into())
            .or_default()
            .insert(key.into(), text.into());
    }

    pub fn set_locale(&mut self, locale: impl Into<String>) {
        self.active_locale = locale.into();
    }

    #[must_use]
    pub fn localize(&self, key: &str) -> String {
        if let Some(table) = self.localization.get(&self.active_locale)
            && let Some(text) = table.get(key)
        {
            return text.clone();
        }
        if let Some(fallback) = self.localization.get("en")
            && let Some(text) = fallback.get(key)
        {
            return text.clone();
        }
        key.to_string()
    }

    pub fn set_binding_value(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.data_bindings.insert(key.into(), value.into());
    }

    pub fn resolve_widget_text(&self, widget_id: &str) -> EngineResult<String> {
        let widget = self
            .widgets
            .get(widget_id)
            .ok_or_else(|| EngineError::not_found(format!("UI widget '{widget_id}' not found")))?;
        let mut text = match &widget.text_key {
            Some(key) => self.localize(key),
            None => String::new(),
        };
        for binding in &widget.bindings {
            if let Some(val) = self.data_bindings.get(&binding.source_key) {
                let placeholder = format!("{{{}}}", binding.source_key);
                if text.contains(&placeholder) {
                    text = text.replace(&placeholder, val);
                } else if text.is_empty() && binding.property == "text" {
                    text = val.clone();
                }
            }
        }
        Ok(text)
    }
}
