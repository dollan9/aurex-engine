#![forbid(unsafe_code)]

use aurex_acceptance::{build_minimal_glb_with_skin, cmd};
use aurex_animation::Skeleton;
use aurex_core::EntityUuid;
use aurex_ecs::{DynamicComponents, PropertyValue};
use aurex_input::{InputAction, InputBindingMap, InputState};
use aurex_project::ProjectManager;
use aurex_scripting::BlueprintNodeKind;
use aurex_session::EngineSession;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn acceptance_a_general_engine_workflow_without_living_world()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let reg_path = dir.path().join("registry.json");
    let mut session = EngineSession::new(ProjectManager::new(&reg_path));

    // 1. Create an authentic Empty Project (zero prebuilt entities).
    let create_resp = session.execute(cmd(
        "project.create",
        json!({
            "name": "CleanTestGame",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
    ));
    assert!(create_resp.ok, "{:?}", create_resp.error);
    let project_root = std::path::PathBuf::from(
        create_resp
            .data
            .get("project_root")
            .and_then(|v| v.as_str())
            .ok_or("missing project_root")?,
    );
    assert_eq!(session.context.ecs_world.entity_count(), 0);
    assert!(!session.is_gameplay_module_enabled(aurex_gameplay::GameplayModuleId::Survival));

    // 2. Import a real .glb mesh asset into the project.
    let staging = dir.path().join("prop.glb");
    fs::write(&staging, build_minimal_glb_with_skin())?;
    let import_resp = session.execute(cmd(
        "asset.import",
        json!({
            "source_path": staging,
            "tags": ["prop", "acceptance"]
        }),
    ));
    assert!(import_resp.ok, "{:?}", import_resp.error);
    let asset_id = import_resp
        .data
        .get("asset_id")
        .and_then(|v| v.as_str())
        .ok_or("missing asset_id")?
        .to_string();

    let list_resp = session.execute(cmd("asset.list", json!({})));
    assert!(list_resp.ok);
    assert_eq!(
        list_resp
            .data
            .get("assets")
            .and_then(|v| v.as_array())
            .map(Vec::len),
        Some(1)
    );

    // 3. Place entity referencing imported mesh, then move/rotate/scale it.
    let spawn_resp = session.execute(cmd(
        "entity.create",
        json!({
            "name": "OrbitalBeacon",
            "position": [0.0, 0.0, 0.0],
            "asset_id": asset_id
        }),
    ));
    assert!(spawn_resp.ok, "{:?}", spawn_resp.error);
    let uuid_str = spawn_resp
        .data
        .get("entity_uuid")
        .and_then(|v| v.as_str())
        .ok_or("missing entity_uuid")?
        .to_string();
    let entity_uuid = EntityUuid::parse(&uuid_str)?;

    let tf_resp = session.execute(cmd(
        "entity.transform",
        json!({
            "entity_uuid": uuid_str,
            "position": [3.5, 1.25, -4.0],
            "rotation_deg": [0.0, 45.0, 0.0],
            "scale": [1.5, 1.5, 1.5]
        }),
    ));
    assert!(tf_resp.ok, "{:?}", tf_resp.error);

    // 4. Register a custom component, attach it, set property, create script & Blueprint.
    let comp_reg = session.execute(cmd(
        "component.register",
        json!({
            "type_id": "custom.rotator",
            "display_name": "Rotator",
            "category": "Gameplay",
            "fields": [{ "name": "spin_rate", "display_name": "Spin Rate", "kind": "float" }]
        }),
    ));
    assert!(comp_reg.ok, "{:?}", comp_reg.error);

    let comp_attach = session.execute(cmd(
        "entity.add_component",
        json!({ "entity_uuid": uuid_str, "type_id": "custom.rotator" }),
    ));
    assert!(comp_attach.ok, "{:?}", comp_attach.error);

    let comp_set = session.execute(cmd(
        "entity.set_property",
        json!({
            "entity_uuid": uuid_str,
            "type_id": "custom.rotator",
            "field": "spin_rate",
            "value": serde_json::to_value(PropertyValue::Float(90.0))?
        }),
    ));
    assert!(comp_set.ok, "{:?}", comp_set.error);

    let script_resp = session.execute(cmd(
        "script.create",
        json!({
            "name": "rotator_logic",
            "code": "#![forbid(unsafe_code)]\npub fn spin_step(angle: f32, dt: f32) -> f32 { angle + 90.0 * dt }\n"
        }),
    ));
    assert!(script_resp.ok, "{:?}", script_resp.error);
    assert!(project_root.join("scripts/src/rotator_logic.rs").exists());

    let compile_resp = session.execute(cmd("script.compile", json!({})));
    assert!(compile_resp.ok, "{:?}", compile_resp.error);
    assert_eq!(
        compile_resp.data.get("success").and_then(|v| v.as_bool()),
        Some(true)
    );

    let bp_create = session.execute(cmd("blueprint.create", json!({ "name": "BeaconFlow" })));
    assert!(bp_create.ok, "{:?}", bp_create.error);
    let graph_path = bp_create
        .data
        .get("graph_path")
        .and_then(|v| v.as_str())
        .ok_or("missing graph_path")?
        .to_string();

    let n_start = session.execute(cmd(
        "blueprint.add_node",
        json!({
            "graph_path": graph_path,
            "node_id": "start",
            "node_kind": "EventBeginPlay",
            "position": [0.0, 0.0]
        }),
    ));
    assert!(n_start.ok, "{:?}", n_start.error);

    let n_move = session.execute(cmd(
        "blueprint.add_node",
        json!({
            "graph_path": graph_path,
            "node_id": "move_node",
            "node_kind": "SetTransform",
            "position": [240.0, 0.0],
            "config": { "x": 8.0, "y": 2.0, "z": -1.0 }
        }),
    ));
    assert!(n_move.ok, "{:?}", n_move.error);

    let bp_wire = session.execute(cmd(
        "blueprint.connect_nodes",
        json!({
            "graph_path": graph_path,
            "from_node": "start",
            "from_pin": "exec_out",
            "to_node": "move_node",
            "to_pin": "exec_in"
        }),
    ));
    assert!(bp_wire.ok, "{:?}", bp_wire.error);

    if let Some(mut graph) = session.simulation.blueprints.get(&graph_path).cloned() {
        let steps = session.simulation.blueprint_vm.execute_event(
            &mut graph,
            &BlueprintNodeKind::EventBeginPlay,
            Some(entity_uuid),
            &mut session.context.ecs_world,
        )?;
        assert!(steps >= 2);
    }

    // Exercise animation skeleton & input action bindings alongside PIE.
    let skel = Skeleton::humanoid_default();
    assert!(skel.find_bone("root").is_some());
    let bindings = InputBindingMap::default();
    let mut input = InputState::default();
    input.pressed_keys.insert("W".to_string());
    assert!(input.is_action_active(&bindings, InputAction::MoveForward));

    // Reset transform to authored value before PIE check.
    let _ = session.execute(cmd(
        "entity.transform",
        json!({
            "entity_uuid": uuid_str,
            "position": [3.5, 1.25, -4.0]
        }),
    ));

    // 5. Play in Editor, mutate during play, Stop PIE, verify original transform restored.
    assert!(session.execute(cmd("game.play", json!({}))).ok);
    assert!(
        session
            .execute(cmd(
                "entity.transform",
                json!({ "entity_uuid": uuid_str, "position": [99.0, 99.0, 99.0] }),
            ))
            .ok
    );
    assert!(session.execute(cmd("game.stop", json!({}))).ok);

    let inspect_after_pie =
        session.execute(cmd("entity.inspect", json!({ "entity_uuid": uuid_str })));
    assert!(inspect_after_pie.ok);
    let restored_pos = inspect_after_pie
        .data
        .pointer("/entity/transform/position")
        .and_then(|v| v.as_array())
        .ok_or("missing transform position")?;
    assert_eq!(restored_pos[0].as_f64(), Some(3.5));

    // 6. Save world, reopen in a fresh EngineSession, verify persistence.
    let save_resp = session.execute(cmd("world.save", json!({})));
    assert!(save_resp.ok, "{:?}", save_resp.error);

    let mut reopened = EngineSession::new(ProjectManager::new(&reg_path));
    assert!(
        reopened
            .execute(cmd("project.open", json!({ "path": project_root })))
            .ok
    );
    assert_eq!(reopened.context.ecs_world.entity_count(), 1);
    assert_eq!(reopened.context.asset_db.list_all().len(), 1);
    let ent = reopened
        .context
        .ecs_world
        .identities
        .get_entity(entity_uuid)
        .ok_or("reopened entity missing")?;
    let stored_prop = reopened
        .context
        .ecs_world
        .world
        .get::<DynamicComponents>(ent)
        .and_then(|dc| dc.get("custom.rotator"))
        .and_then(|c| c.fields.get("spin_rate"))
        .cloned();
    assert_eq!(stored_prop, Some(PropertyValue::Float(90.0)));

    // 7. Export standalone build bundle and verify generated files.
    let build_out = dir.path().join("exported_game");
    let build_resp = reopened.execute(cmd(
        "game.build",
        json!({
            "platform": "linux_x64",
            "profile": "release",
            "output_dir": build_out
        }),
    ));
    assert!(build_resp.ok, "{:?}", build_resp.error);
    assert!(build_out.join("aurex.project.toml").exists());
    assert!(build_out.join("worlds/main.aurex_world.json").exists());
    assert!(build_out.join("assets/index.pak.zst").exists());
    assert!(build_out.join("worlds/initial.aurex_save.db").exists());
    assert!(build_out.join("build_report.json").exists());

    Ok(())
}
