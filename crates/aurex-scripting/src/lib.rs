#![forbid(unsafe_code)]

//! Rust script project compilation & diagnostics, Universal Blueprint Graph & fuel-metered VM
//! with Debugger, Native Plugin Registry, and Sandboxed Mod Manager.

pub mod blueprint;
pub mod compiler;
pub mod mods;
pub mod plugins;

pub use blueprint::{
    BlueprintDebugger, BlueprintEffect, BlueprintExecTrace, BlueprintGraph, BlueprintNode,
    BlueprintNodeKind, BlueprintPin, BlueprintValue, BlueprintVm, BlueprintWire,
    CustomBlueprintNodeFn, CustomNodeRegistry, PinDirection, PinType,
};
pub use compiler::{DiagnosticSeverity, ScriptDiagnostic, ScriptManager, SymbolLocation};
pub use mods::{ModDependency, ModLoadPlan, ModManager, ModManifest};
pub use plugins::PluginRegistry;
