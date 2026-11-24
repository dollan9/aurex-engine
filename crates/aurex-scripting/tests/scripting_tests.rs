#![forbid(unsafe_code)]

use aurex_core::{ComponentTypeId, EngineResult};
use aurex_ecs::{
    AurexWorld, ComponentDescriptor, ComponentRegistry, FieldDescriptor, PropertyKind,
    PropertyValue, Transform3D,
};
use aurex_scripting::{
    BlueprintGraph, BlueprintNode, BlueprintNodeKind, BlueprintPin, BlueprintValue, BlueprintVm,
    ModDependency, ModManager, ModManifest, PinDirection, PinType, PluginRegistry, ScriptManager,
};
use aurex_sdk::{EnginePlugin, PluginManifest};
use std::collections::BTreeMap;
use std::sync::Arc;
use tempfile::tempdir;

struct CustomPortalPlugin;

impl EnginePlugin for CustomPortalPlugin {
    fn manifest(&self) -> PluginManifest {
        PluginManifest {
            id: "test.portal_plugin".into(),
            name: "Portal Mechanics".into(),
            version: "1.0.0".into(),
            author: "Aurex Test".into(),
            description: "Adds custom portal component.".into(),
        }
    }

    fn register_components(&self, registry: &mut ComponentRegistry) -> EngineResult<()> {
        registry.register(ComponentDescriptor {
            type_id: ComponentTypeId::new("game.portal"),
            display_name: "Portal".into(),
            category: "Custom".into(),
            description: "Teleportation link.".into(),
            fields: vec![FieldDescriptor {
                name: "energy".into(),
                display_name: "Energy".into(),
                kind: PropertyKind::Float,
                default_value: PropertyValue::Float(0.0),
                tooltip: "Stored portal energy.".into(),
                min: Some(0.0),
                max: None,
                read_only: false,
            }],
            is_user_defined: true,
        })
    }
}

#[test]
fn custom_rust_plugin_and_blueprint_node_execute_without_modifying_core() {
    let mut world = AurexWorld::new();
    let mut plugins = PluginRegistry::new();
    assert!(
        plugins
            .register_plugin(Box::new(CustomPortalPlugin), &mut world.registry)
            .is_ok()
    );

    let portal_entity = world.spawn_named("PortalGate", Transform3D::default());
    assert!(world.add_component(portal_entity, "game.portal").is_ok());

    let mut vm = BlueprintVm::new();
    vm.custom_nodes.register(
        "charge_portal",
        Arc::new(|_self_id, inputs, _world| {
            let base = inputs
                .get("amount")
                .map(BlueprintValue::as_f64)
                .unwrap_or(10.0);
            let mut out = BTreeMap::new();
            out.insert("charged".into(), BlueprintValue::Float(base * 2.5));
            Ok(out)
        }),
    );

    let mut graph = BlueprintGraph::new("ChargePortalGraph");
    graph.add_node(BlueprintNode {
        id: "n_start".into(),
        title: "BeginPlay".into(),
        kind: BlueprintNodeKind::EventBeginPlay,
        position: [0.0, 0.0],
        pins: vec![BlueprintPin {
            name: "exec_out".into(),
            direction: PinDirection::Output,
            pin_type: PinType::Exec,
            default_value: None,
        }],
        config: BTreeMap::new(),
    });
    let mut custom_cfg = BTreeMap::new();
    custom_cfg.insert("amount".into(), BlueprintValue::Float(40.0));
    graph.add_node(BlueprintNode {
        id: "n_charge".into(),
        title: "Charge Portal (Rust)".into(),
        kind: BlueprintNodeKind::CustomRust("charge_portal".into()),
        position: [220.0, 0.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "charged".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Float,
                default_value: None,
            },
        ],
        config: custom_cfg,
    });
    let mut set_cfg = BTreeMap::new();
    set_cfg.insert(
        "type_id".into(),
        BlueprintValue::String("game.portal".into()),
    );
    set_cfg.insert("field".into(), BlueprintValue::String("energy".into()));
    graph.add_node(BlueprintNode {
        id: "n_set".into(),
        title: "Set Portal Energy".into(),
        kind: BlueprintNodeKind::SetComponentField,
        position: [460.0, 0.0],
        pins: vec![
            BlueprintPin {
                name: "exec_in".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "exec_out".into(),
                direction: PinDirection::Output,
                pin_type: PinType::Exec,
                default_value: None,
            },
            BlueprintPin {
                name: "value".into(),
                direction: PinDirection::Input,
                pin_type: PinType::Any,
                default_value: None,
            },
        ],
        config: set_cfg,
    });

    assert!(
        graph
            .connect("n_start", "exec_out", "n_charge", "exec_in")
            .is_ok()
    );
    assert!(
        graph
            .connect("n_charge", "exec_out", "n_set", "exec_in")
            .is_ok()
    );
    assert!(
        graph
            .connect("n_charge", "charged", "n_set", "value")
            .is_ok()
    );

    let steps = vm.execute_event(
        &mut graph,
        &BlueprintNodeKind::EventBeginPlay,
        Some(portal_entity),
        &mut world,
    );
    assert!(steps.is_ok());
    assert_eq!(steps.ok(), Some(3));

    let ent = world.identities.get_entity(portal_entity);
    assert!(ent.is_some());
    if let Some(e) = ent
        && let Some(dc) = world.world.get::<aurex_ecs::DynamicComponents>(e)
        && let Some(comp) = dc.get("game.portal")
    {
        assert_eq!(
            comp.fields.get("energy"),
            Some(&PropertyValue::Float(100.0))
        );
    }
}

#[test]
fn mod_manager_topological_load_order_and_script_symbol_indexing() {
    let mut mods = ModManager::default();
    assert!(
        mods.register_mod(ModManifest {
            id: "base_pack".into(),
            name: "Base Pack".into(),
            version: "1.0.0".into(),
            author: "User".into(),
            enabled: true,
            dependencies: vec![],
            asset_overrides: vec!["textures/stone.png".into()],
            sandbox_fuel_limit: 10_000,
        })
        .is_ok()
    );
    assert!(
        mods.register_mod(ModManifest {
            id: "expansion_pack".into(),
            name: "Expansion Pack".into(),
            version: "1.1.0".into(),
            author: "User".into(),
            enabled: true,
            dependencies: vec![ModDependency {
                mod_id: "base_pack".into(),
                min_version: "1.0.0".into()
            }],
            asset_overrides: vec!["textures/stone.png".into()],
            sandbox_fuel_limit: 10_000,
        })
        .is_ok()
    );

    let plan = mods.compute_load_plan();
    assert!(plan.is_ok());
    if let Ok(p) = plan {
        assert_eq!(p.load_order, vec!["base_pack", "expansion_pack"]);
        assert_eq!(p.asset_override_warnings.len(), 1);
    }

    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };
    let created = ScriptManager::create_script_file(
        dir.path(),
        "custom_mech",
        "#![forbid(unsafe_code)]\npub struct PortalState { pub charge: f32 }\npub fn tick_portal() {}\n",
    );
    assert!(created.is_ok());
    let syms = ScriptManager::index_symbols(dir.path());
    assert_eq!(syms.len(), 2);
}
