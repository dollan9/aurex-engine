#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult, EntityUuid};
use aurex_ecs::{AurexWorld, PropertyValue, Transform3D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinType {
    Exec,
    Bool,
    Int,
    Float,
    Vec3,
    String,
    EntityRef,
    Array,
    Map,
    Struct,
    Any,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlueprintValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Vec3([f32; 3]),
    String(String),
    EntityRef(Option<EntityUuid>),
    Array(Vec<BlueprintValue>),
    Map(BTreeMap<String, BlueprintValue>),
    Struct(BTreeMap<String, BlueprintValue>),
}

impl BlueprintValue {
    #[must_use]
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(i) => *i != 0,
            Self::Float(f) => *f != 0.0,
            _ => false,
        }
    }

    #[must_use]
    pub fn as_f64(&self) -> f64 {
        match self {
            Self::Float(f) => *f,
            Self::Int(i) => *i as f64,
            Self::Bool(true) => 1.0,
            Self::Bool(false) => 0.0,
            _ => 0.0,
        }
    }

    #[must_use]
    pub fn to_property_value(&self) -> PropertyValue {
        match self {
            Self::Bool(b) => PropertyValue::Bool(*b),
            Self::Int(i) => PropertyValue::Int(*i),
            Self::Float(f) => PropertyValue::Float(*f),
            Self::Vec3(v) => PropertyValue::Vec3(*v),
            Self::String(s) => PropertyValue::String(s.clone()),
            Self::EntityRef(e) => PropertyValue::EntityRef(*e),
            Self::Array(arr) => {
                PropertyValue::List(arr.iter().map(Self::to_property_value).collect())
            }
            Self::Map(m) | Self::Struct(m) => PropertyValue::Map(
                m.iter()
                    .map(|(k, v)| (k.clone(), v.to_property_value()))
                    .collect(),
            ),
        }
    }

    #[must_use]
    pub fn from_property_value(val: &PropertyValue) -> Self {
        match val {
            PropertyValue::Bool(b) => Self::Bool(*b),
            PropertyValue::Int(i) => Self::Int(*i),
            PropertyValue::Float(f) => Self::Float(*f),
            PropertyValue::Vec3(v) => Self::Vec3(*v),
            PropertyValue::String(s) => Self::String(s.clone()),
            PropertyValue::EntityRef(e) => Self::EntityRef(*e),
            PropertyValue::List(arr) => {
                Self::Array(arr.iter().map(Self::from_property_value).collect())
            }
            PropertyValue::Map(m) => Self::Map(
                m.iter()
                    .map(|(k, v)| (k.clone(), Self::from_property_value(v)))
                    .collect(),
            ),
            PropertyValue::Enum { selected, .. } => Self::String(selected.clone()),
            _ => Self::String(format!("{val:?}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintPin {
    pub name: String,
    pub direction: PinDirection,
    pub pin_type: PinType,
    pub default_value: Option<BlueprintValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlueprintNodeKind {
    EventBeginPlay,
    EventTick,
    EventInteract,
    EventCustom(String),
    Branch,
    Sequence,
    ForLoop,
    DoOnce,
    GetVariable(String),
    SetVariable(String),
    MathAdd,
    MathSub,
    MathMultiply,
    MathDivide,
    MathLerp,
    MathClamp,
    RandomFloat,
    Vec3Add,
    Vec3Distance,
    ArrayPush,
    ArrayLen,
    MapInsert,
    MapGet,
    CompareGreater,
    LogicAnd,
    DelayTimer,
    SpawnEntity,
    DestroyEntity,
    GetTransform,
    SetTransform,
    TeleportEntity,
    GetComponentField,
    SetComponentField,
    CheckAndSpendResource,
    ApplyDamage,
    PlaySoundEvent,
    SpawnParticleEffect,
    SendBlueprintMessage,
    EmitEvent,
    SubgraphCall(String),
    CustomRust(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintNode {
    pub id: String,
    pub title: String,
    pub kind: BlueprintNodeKind,
    pub position: [f32; 2],
    pub pins: Vec<BlueprintPin>,
    pub config: BTreeMap<String, BlueprintValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueprintWire {
    pub from_node: String,
    pub from_pin: String,
    pub to_node: String,
    pub to_pin: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintGraph {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub variables: BTreeMap<String, BlueprintValue>,
    pub nodes: Vec<BlueprintNode>,
    pub wires: Vec<BlueprintWire>,
}

impl BlueprintGraph {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            id: Uuid::now_v7().to_string(),
            name: name.into(),
            variables: BTreeMap::new(),
            nodes: Vec::new(),
            wires: Vec::new(),
        }
    }

    pub fn add_node(&mut self, node: BlueprintNode) {
        self.nodes.push(node);
    }

    pub fn connect(
        &mut self,
        from_node: impl Into<String>,
        from_pin: impl Into<String>,
        to_node: impl Into<String>,
        to_pin: impl Into<String>,
    ) -> EngineResult<()> {
        let f_n = from_node.into();
        let f_p = from_pin.into();
        let t_n = to_node.into();
        let t_p = to_pin.into();

        let src = self
            .nodes
            .iter()
            .find(|n| n.id == f_n)
            .ok_or_else(|| EngineError::not_found(format!("Source node {f_n} not found")))?;
        let dst = self
            .nodes
            .iter()
            .find(|n| n.id == t_n)
            .ok_or_else(|| EngineError::not_found(format!("Target node {t_n} not found")))?;

        let src_pin = src
            .pins
            .iter()
            .find(|p| p.name == f_p && p.direction == PinDirection::Output)
            .ok_or_else(|| EngineError::not_found(format!("Output pin {f_n}.{f_p} not found")))?;
        let dst_pin = dst
            .pins
            .iter()
            .find(|p| p.name == t_p && p.direction == PinDirection::Input)
            .ok_or_else(|| EngineError::not_found(format!("Input pin {t_n}.{t_p} not found")))?;

        if src_pin.pin_type != dst_pin.pin_type
            && src_pin.pin_type != PinType::Any
            && dst_pin.pin_type != PinType::Any
        {
            return Err(EngineError::validation(format!(
                "Pin type mismatch: {:?} -> {:?}",
                src_pin.pin_type, dst_pin.pin_type
            )));
        }

        self.wires.push(BlueprintWire {
            from_node: f_n,
            from_pin: f_p,
            to_node: t_n,
            to_pin: t_p,
        });
        Ok(())
    }

    #[must_use]
    pub fn find_node(&self, id: &str) -> Option<&BlueprintNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

pub type CustomBlueprintNodeFn = Arc<
    dyn Fn(
            Option<EntityUuid>,
            &BTreeMap<String, BlueprintValue>,
            &mut AurexWorld,
        ) -> EngineResult<BTreeMap<String, BlueprintValue>>
        + Send
        + Sync,
>;

/// Registry for user-authored Rust functions exposed as Blueprint nodes without editing the editor.
#[derive(Default, Clone)]
pub struct CustomNodeRegistry {
    handlers: BTreeMap<String, CustomBlueprintNodeFn>,
}

impl CustomNodeRegistry {
    pub fn register(&mut self, fn_id: impl Into<String>, handler: CustomBlueprintNodeFn) {
        self.handlers.insert(fn_id.into(), handler);
    }

    #[must_use]
    pub fn get(&self, fn_id: &str) -> Option<&CustomBlueprintNodeFn> {
        self.handlers.get(fn_id)
    }

    #[must_use]
    pub fn list_ids(&self) -> Vec<String> {
        self.handlers.keys().cloned().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintExecTrace {
    pub step_index: usize,
    pub node_id: String,
    pub node_title: String,
    pub outputs: BTreeMap<String, BlueprintValue>,
}

#[derive(Debug, Clone, Default)]
pub struct BlueprintDebugger {
    pub breakpoints: BTreeSet<String>,
    pub single_step: bool,
    pub paused_at_node: Option<String>,
    pub trace: Vec<BlueprintExecTrace>,
    pub watch_values: BTreeMap<String, BlueprintValue>,
}

/// Side-effect queued by `BlueprintVm` for runtime audio, rendering, or gameplay systems.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum BlueprintEffect {
    PlaySound {
        sound_id: String,
        position: [f32; 3],
        volume: f32,
    },
    SpawnParticles {
        effect_id: String,
        position: [f32; 3],
        count: u32,
    },
    ApplyDamage {
        target: Option<EntityUuid>,
        amount: f64,
        damage_type: String,
    },
    ResourceSpent {
        entity: Option<EntityUuid>,
        resource: String,
        amount: f64,
    },
}

/// Fuel-metered Universal Blueprint virtual machine.
pub struct BlueprintVm {
    pub custom_nodes: CustomNodeRegistry,
    pub debugger: BlueprintDebugger,
    pub max_steps_per_exec: usize,
    pub pending_effects: Vec<BlueprintEffect>,
    pub message_queue: Vec<(String, BTreeMap<String, BlueprintValue>)>,
    pub executed_once: BTreeSet<String>,
    pub rng_state: u64,
}

impl Default for BlueprintVm {
    fn default() -> Self {
        Self::new()
    }
}

impl BlueprintVm {
    #[must_use]
    pub fn new() -> Self {
        Self {
            custom_nodes: CustomNodeRegistry::default(),
            debugger: BlueprintDebugger::default(),
            max_steps_per_exec: 2048,
            pending_effects: Vec::new(),
            message_queue: Vec::new(),
            executed_once: BTreeSet::new(),
            rng_state: 0x9e37_79b9_7f4a_7c15,
        }
    }

    pub fn execute_event(
        &mut self,
        graph: &mut BlueprintGraph,
        event_kind: &BlueprintNodeKind,
        self_entity: Option<EntityUuid>,
        world: &mut AurexWorld,
    ) -> EngineResult<usize> {
        let start_ids: Vec<String> = graph
            .nodes
            .iter()
            .filter(|n| &n.kind == event_kind)
            .map(|n| n.id.clone())
            .collect();

        let mut total_steps = 0usize;
        let mut node_outputs: BTreeMap<String, BTreeMap<String, BlueprintValue>> = BTreeMap::new();

        for start in start_ids {
            self.execute_chain(
                graph,
                vec![start],
                self_entity,
                world,
                &mut total_steps,
                &mut node_outputs,
            )?;
        }
        Ok(total_steps)
    }

    fn execute_chain(
        &mut self,
        graph: &mut BlueprintGraph,
        initial_nodes: Vec<String>,
        self_entity: Option<EntityUuid>,
        world: &mut AurexWorld,
        total_steps: &mut usize,
        node_outputs: &mut BTreeMap<String, BTreeMap<String, BlueprintValue>>,
    ) -> EngineResult<()> {
        let mut queue: Vec<String> = initial_nodes.into_iter().rev().collect();
        while let Some(node_id) = queue.pop() {
            if *total_steps >= self.max_steps_per_exec {
                return Err(EngineError::validation(
                    "Blueprint execution exceeded fuel step budget",
                ));
            }
            if self.debugger.breakpoints.contains(&node_id) {
                self.debugger.paused_at_node = Some(node_id.clone());
                break;
            }

            let node = graph
                .find_node(&node_id)
                .ok_or_else(|| EngineError::not_found(format!("Node {node_id} missing")))?
                .clone();

            let inputs = self.resolve_inputs(graph, &node, node_outputs);

            if matches!(node.kind, BlueprintNodeKind::ForLoop) {
                let first_idx = inputs
                    .get("first_index")
                    .map_or(0, |v| v.as_f64().round() as i64);
                let last_idx = inputs
                    .get("last_index")
                    .map_or(-1, |v| v.as_f64().round() as i64);
                let loop_targets: Vec<String> = graph
                    .wires
                    .iter()
                    .filter(|w| w.from_node == node.id && w.from_pin == "loop_body")
                    .map(|w| w.to_node.clone())
                    .collect();

                *total_steps += 1;
                for idx in first_idx..=last_idx {
                    if *total_steps >= self.max_steps_per_exec {
                        return Err(EngineError::validation(
                            "Blueprint execution exceeded fuel step budget",
                        ));
                    }
                    let mut loop_out = BTreeMap::new();
                    loop_out.insert("index".into(), BlueprintValue::Int(idx));
                    node_outputs.insert(node.id.clone(), loop_out);
                    if !loop_targets.is_empty() {
                        self.execute_chain(
                            graph,
                            loop_targets.clone(),
                            self_entity,
                            world,
                            total_steps,
                            node_outputs,
                        )?;
                    }
                }
                let completed_targets: Vec<String> = graph
                    .wires
                    .iter()
                    .filter(|w| {
                        w.from_node == node.id
                            && (w.from_pin == "completed" || w.from_pin == "exec_out")
                    })
                    .map(|w| w.to_node.clone())
                    .collect();
                for t in completed_targets.into_iter().rev() {
                    queue.push(t);
                }
                continue;
            }

            let (outputs, next_exec_pins) =
                self.eval_node(graph, &node, &inputs, self_entity, world)?;

            for (k, v) in &outputs {
                self.debugger
                    .watch_values
                    .insert(format!("{}.{}", node.id, k), v.clone());
            }
            self.debugger.trace.push(BlueprintExecTrace {
                step_index: *total_steps,
                node_id: node.id.clone(),
                node_title: node.title.clone(),
                outputs: outputs.clone(),
            });
            if self.debugger.trace.len() > 1024 {
                self.debugger.trace.remove(0);
            }

            node_outputs.insert(node.id.clone(), outputs);
            *total_steps += 1;

            let mut targets = Vec::new();
            for exec_pin in next_exec_pins {
                for wire in &graph.wires {
                    if wire.from_node == node.id && wire.from_pin == exec_pin {
                        targets.push(wire.to_node.clone());
                    }
                }
            }
            for t in targets.into_iter().rev() {
                queue.push(t);
            }
        }
        Ok(())
    }

    fn resolve_inputs(
        &self,
        graph: &BlueprintGraph,
        node: &BlueprintNode,
        node_outputs: &BTreeMap<String, BTreeMap<String, BlueprintValue>>,
    ) -> BTreeMap<String, BlueprintValue> {
        let mut map = BTreeMap::new();
        for pin in &node.pins {
            if pin.direction == PinDirection::Input
                && pin.pin_type != PinType::Exec
                && let Some(def) = &pin.default_value
            {
                map.insert(pin.name.clone(), def.clone());
            }
        }
        for (k, v) in &node.config {
            map.insert(k.clone(), v.clone());
        }
        for wire in &graph.wires {
            if wire.to_node == node.id
                && let Some(src_out) = node_outputs.get(&wire.from_node)
                && let Some(val) = src_out.get(&wire.from_pin)
            {
                map.insert(wire.to_pin.clone(), val.clone());
            }
        }
        map
    }

    fn next_rand_unit_f64(&mut self) -> f64 {
        let mut x = self.rng_state.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        (x as f64) / (u64::MAX as f64)
    }

    fn eval_node(
        &mut self,
        graph: &mut BlueprintGraph,
        node: &BlueprintNode,
        inputs: &BTreeMap<String, BlueprintValue>,
        self_entity: Option<EntityUuid>,
        world: &mut AurexWorld,
    ) -> EngineResult<(BTreeMap<String, BlueprintValue>, Vec<String>)> {
        let mut out = BTreeMap::new();
        let mut exec_pins = vec!["exec_out".to_string()];

        match &node.kind {
            BlueprintNodeKind::EventBeginPlay
            | BlueprintNodeKind::EventTick
            | BlueprintNodeKind::EventInteract
            | BlueprintNodeKind::EventCustom(_) => {
                if let Some(ent) = self_entity {
                    out.insert("self".into(), BlueprintValue::EntityRef(Some(ent)));
                }
            }
            BlueprintNodeKind::Branch => {
                let cond = inputs
                    .get("condition")
                    .map(BlueprintValue::as_bool)
                    .unwrap_or(false);
                exec_pins = vec![if cond {
                    "true".to_string()
                } else {
                    "false".to_string()
                }];
            }
            BlueprintNodeKind::Sequence => {
                exec_pins = vec!["then_0".to_string(), "then_1".to_string()];
            }
            BlueprintNodeKind::DoOnce => {
                if inputs.get("reset").is_some_and(BlueprintValue::as_bool) {
                    self.executed_once.remove(&node.id);
                }
                if self.executed_once.insert(node.id.clone()) {
                    out.insert("executed".into(), BlueprintValue::Bool(true));
                } else {
                    out.insert("executed".into(), BlueprintValue::Bool(false));
                    exec_pins.clear();
                }
            }
            BlueprintNodeKind::GetVariable(name) => {
                if let Some(v) = graph.variables.get(name) {
                    out.insert("value".into(), v.clone());
                }
            }
            BlueprintNodeKind::SetVariable(name) => {
                if let Some(v) = inputs.get("value") {
                    graph.variables.insert(name.clone(), v.clone());
                    out.insert("value".into(), v.clone());
                }
            }
            BlueprintNodeKind::MathAdd => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(0.0);
                out.insert("result".into(), BlueprintValue::Float(a + b));
            }
            BlueprintNodeKind::MathSub => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(0.0);
                out.insert("result".into(), BlueprintValue::Float(a - b));
            }
            BlueprintNodeKind::MathMultiply => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(1.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(1.0);
                out.insert("result".into(), BlueprintValue::Float(a * b));
            }
            BlueprintNodeKind::MathDivide => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(1.0);
                let res = if b.abs() > 1e-9 { a / b } else { 0.0 };
                out.insert("result".into(), BlueprintValue::Float(res));
            }
            BlueprintNodeKind::MathLerp => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(1.0);
                let alpha = inputs
                    .get("alpha")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0);
                out.insert("result".into(), BlueprintValue::Float(a + (b - a) * alpha));
            }
            BlueprintNodeKind::MathClamp => {
                let v = inputs
                    .get("value")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(0.0);
                let min = inputs.get("min").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let max = inputs.get("max").map(BlueprintValue::as_f64).unwrap_or(1.0);
                let lo = min.min(max);
                let hi = min.max(max);
                out.insert("result".into(), BlueprintValue::Float(v.clamp(lo, hi)));
            }
            BlueprintNodeKind::RandomFloat => {
                let min = inputs.get("min").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let max = inputs.get("max").map(BlueprintValue::as_f64).unwrap_or(1.0);
                let lo = min.min(max);
                let hi = min.max(max);
                let r = lo + (hi - lo) * self.next_rand_unit_f64();
                out.insert("result".into(), BlueprintValue::Float(r));
            }
            BlueprintNodeKind::Vec3Add => {
                let a = match inputs.get("a") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let b = match inputs.get("b") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                out.insert(
                    "result".into(),
                    BlueprintValue::Vec3([a[0] + b[0], a[1] + b[1], a[2] + b[2]]),
                );
            }
            BlueprintNodeKind::Vec3Distance => {
                let a = match inputs.get("a") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let b = match inputs.get("b") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let dx = f64::from(a[0] - b[0]);
                let dy = f64::from(a[1] - b[1]);
                let dz = f64::from(a[2] - b[2]);
                out.insert(
                    "distance".into(),
                    BlueprintValue::Float((dx * dx + dy * dy + dz * dz).sqrt()),
                );
            }
            BlueprintNodeKind::ArrayPush => {
                let mut arr = match inputs.get("array") {
                    Some(BlueprintValue::Array(v)) => v.clone(),
                    _ => Vec::new(),
                };
                if let Some(item) = inputs.get("item") {
                    arr.push(item.clone());
                }
                out.insert("length".into(), BlueprintValue::Int(arr.len() as i64));
                out.insert("array".into(), BlueprintValue::Array(arr));
            }
            BlueprintNodeKind::ArrayLen => {
                let len = match inputs.get("array") {
                    Some(BlueprintValue::Array(v)) => v.len() as i64,
                    _ => 0,
                };
                out.insert("length".into(), BlueprintValue::Int(len));
            }
            BlueprintNodeKind::MapInsert => {
                let mut map = match inputs.get("map") {
                    Some(BlueprintValue::Map(m)) => m.clone(),
                    _ => BTreeMap::new(),
                };
                if let Some(BlueprintValue::String(key)) = inputs.get("key")
                    && let Some(val) = inputs.get("value")
                {
                    map.insert(key.clone(), val.clone());
                }
                out.insert("map".into(), BlueprintValue::Map(map));
            }
            BlueprintNodeKind::MapGet => {
                let map = match inputs.get("map") {
                    Some(BlueprintValue::Map(m)) => Some(m),
                    _ => None,
                };
                let key = match inputs.get("key") {
                    Some(BlueprintValue::String(k)) => k.as_str(),
                    _ => "",
                };
                if let Some(m) = map
                    && let Some(val) = m.get(key)
                {
                    out.insert("value".into(), val.clone());
                    out.insert("found".into(), BlueprintValue::Bool(true));
                } else {
                    out.insert("found".into(), BlueprintValue::Bool(false));
                }
            }
            BlueprintNodeKind::CompareGreater => {
                let a = inputs.get("a").map(BlueprintValue::as_f64).unwrap_or(0.0);
                let b = inputs.get("b").map(BlueprintValue::as_f64).unwrap_or(0.0);
                out.insert("result".into(), BlueprintValue::Bool(a > b));
            }
            BlueprintNodeKind::LogicAnd => {
                let a = inputs
                    .get("a")
                    .map(BlueprintValue::as_bool)
                    .unwrap_or(false);
                let b = inputs
                    .get("b")
                    .map(BlueprintValue::as_bool)
                    .unwrap_or(false);
                out.insert("result".into(), BlueprintValue::Bool(a && b));
            }
            BlueprintNodeKind::SpawnEntity => {
                let name = match inputs.get("name") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "SpawnedEntity".to_string(),
                };
                let pos = match inputs.get("position") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let spawned =
                    world.spawn_named(name, Transform3D::from_translation(pos[0], pos[1], pos[2]));
                out.insert("entity".into(), BlueprintValue::EntityRef(Some(spawned)));
            }
            BlueprintNodeKind::DestroyEntity => {
                if let Some(BlueprintValue::EntityRef(Some(target))) = inputs.get("entity") {
                    world.despawn(*target);
                }
            }
            BlueprintNodeKind::GetTransform => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                if let Some(uuid) = target
                    && let Some(ent) = world.identities.get_entity(uuid)
                    && let Some(tr) = world.world.get::<Transform3D>(ent)
                {
                    out.insert("position".into(), BlueprintValue::Vec3(tr.position));
                }
            }
            BlueprintNodeKind::SetTransform => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                if let Some(uuid) = target
                    && let Some(ent) = world.identities.get_entity(uuid)
                    && let Some(BlueprintValue::Vec3(pos)) = inputs.get("position")
                    && let Some(mut tr) = world.world.get_mut::<Transform3D>(ent)
                {
                    tr.position = *pos;
                }
            }
            BlueprintNodeKind::SetComponentField => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                let type_id = match inputs.get("type_id") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => String::new(),
                };
                let field = match inputs.get("field") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => String::new(),
                };
                if let Some(uuid) = target
                    && let Some(val) = inputs.get("value")
                    && !type_id.is_empty()
                    && !field.is_empty()
                {
                    world.set_property(uuid, &type_id, &field, val.to_property_value())?;
                }
            }
            BlueprintNodeKind::GetComponentField => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                let type_id = match inputs.get("type_id") {
                    Some(BlueprintValue::String(s)) => s.as_str(),
                    _ => "",
                };
                let field = match inputs.get("field") {
                    Some(BlueprintValue::String(s)) => s.as_str(),
                    _ => "",
                };
                if let Some(uuid) = target
                    && let Some(ent) = world.identities.get_entity(uuid)
                    && let Some(dyn_comps) = world.world.get::<aurex_ecs::DynamicComponents>(ent)
                    && let Some(comp) = dyn_comps.get(type_id)
                    && let Some(val) = comp.fields.get(field)
                {
                    out.insert("value".into(), BlueprintValue::from_property_value(val));
                }
            }
            BlueprintNodeKind::CustomRust(fn_id) => {
                let handler = self.custom_nodes.get(fn_id).ok_or_else(|| {
                    EngineError::not_found(format!("Custom Rust node '{fn_id}' not registered"))
                })?;
                out = handler(self_entity, inputs, world)?;
            }
            BlueprintNodeKind::TeleportEntity => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                let pos = match inputs.get("position") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                if let Some(uuid) = target
                    && let Some(ent) = world.identities.get_entity(uuid)
                    && let Some(mut tr) = world.world.get_mut::<Transform3D>(ent)
                {
                    tr.position = pos;
                }
                out.insert("position".into(), BlueprintValue::Vec3(pos));
            }
            BlueprintNodeKind::CheckAndSpendResource => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                let resource = match inputs.get("resource") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "mana".to_string(),
                };
                let amount = inputs
                    .get("amount")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(0.0)
                    .max(0.0);
                let cur = graph
                    .variables
                    .get(&resource)
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(0.0);
                if cur >= amount {
                    let rem = cur - amount;
                    graph
                        .variables
                        .insert(resource.clone(), BlueprintValue::Float(rem));
                    self.pending_effects.push(BlueprintEffect::ResourceSpent {
                        entity: target,
                        resource,
                        amount,
                    });
                    out.insert("remaining".into(), BlueprintValue::Float(rem));
                    out.insert("success".into(), BlueprintValue::Bool(true));
                    exec_pins = vec!["true".to_string(), "exec_out".to_string()];
                } else {
                    out.insert("remaining".into(), BlueprintValue::Float(cur));
                    out.insert("success".into(), BlueprintValue::Bool(false));
                    exec_pins = vec!["false".to_string()];
                }
            }
            BlueprintNodeKind::ApplyDamage => {
                let target = match inputs.get("entity") {
                    Some(BlueprintValue::EntityRef(Some(u))) => Some(*u),
                    _ => self_entity,
                };
                let amount = inputs
                    .get("amount")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(10.0);
                let damage_type = match inputs.get("damage_type") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "physical".to_string(),
                };
                self.pending_effects.push(BlueprintEffect::ApplyDamage {
                    target,
                    amount,
                    damage_type,
                });
            }
            BlueprintNodeKind::PlaySoundEvent => {
                let sound_id = match inputs.get("sound_id") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "ui_click".to_string(),
                };
                let position = match inputs.get("position") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let volume = inputs
                    .get("volume")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(1.0) as f32;
                self.pending_effects.push(BlueprintEffect::PlaySound {
                    sound_id,
                    position,
                    volume,
                });
            }
            BlueprintNodeKind::SpawnParticleEffect => {
                let effect_id = match inputs.get("effect_id") {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "spark_burst".to_string(),
                };
                let position = match inputs.get("position") {
                    Some(BlueprintValue::Vec3(v)) => *v,
                    _ => [0.0, 0.0, 0.0],
                };
                let count = inputs
                    .get("count")
                    .map(BlueprintValue::as_f64)
                    .unwrap_or(24.0)
                    .max(1.0) as u32;
                self.pending_effects.push(BlueprintEffect::SpawnParticles {
                    effect_id,
                    position,
                    count,
                });
            }
            BlueprintNodeKind::SendBlueprintMessage | BlueprintNodeKind::EmitEvent => {
                let channel = match inputs.get("channel").or_else(|| inputs.get("event")) {
                    Some(BlueprintValue::String(s)) => s.clone(),
                    _ => "blueprint.message".to_string(),
                };
                let payload = inputs.clone();
                self.message_queue.push((channel.clone(), payload));
                out.insert("channel".into(), BlueprintValue::String(channel));
            }
            BlueprintNodeKind::ForLoop
            | BlueprintNodeKind::DelayTimer
            | BlueprintNodeKind::SubgraphCall(_) => {}
        }

        Ok((out, exec_pins))
    }
}
