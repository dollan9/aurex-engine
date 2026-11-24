#![forbid(unsafe_code)]

use aurex_acceptance::{build_minimal_glb_with_skin, cmd};
use aurex_core::EntityUuid;
use aurex_project::ProjectManager;
use aurex_session::EngineSession;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn acceptance_c_npc_creation_brain_attachment_and_decisions()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let mut session = EngineSession::new(ProjectManager::new(dir.path().join("registry.json")));

    assert!(
        session
            .execute(cmd(
                "project.create",
                json!({
                    "name": "NpcTestProj",
                    "location": dir.path(),
                    "template": "living_world",
                    "starter_content": false
                }),
            ))
            .ok
    );

    let char_glb = dir.path().join("scout.glb");
    fs::write(&char_glb, build_minimal_glb_with_skin())?;
    let import_resp = session.execute(cmd(
        "asset.import",
        json!({ "source_path": char_glb, "tags": ["character", "rigged"] }),
    ));
    assert!(import_resp.ok, "{:?}", import_resp.error);
    let asset_id = import_resp
        .data
        .get("asset_id")
        .and_then(|v| v.as_str())
        .ok_or("missing asset_id")?
        .to_string();

    let entity_resp = session.execute(cmd(
        "entity.create",
        json!({ "name": "Scout Mira", "position": [0.0, 0.0, 0.0], "asset_id": asset_id }),
    ));
    assert!(entity_resp.ok, "{:?}", entity_resp.error);
    let entity_uuid = entity_resp
        .data
        .get("entity_uuid")
        .and_then(|v| v.as_str())
        .ok_or("missing entity_uuid")?
        .to_string();

    let npc_resp = session.execute(cmd(
        "npc.create",
        json!({
            "name": "Scout Mira",
            "species": "human",
            "entity_uuid": entity_uuid,
            "randomize": false
        }),
    ));
    assert!(npc_resp.ok, "{:?}", npc_resp.error);
    let npc_id = npc_resp
        .data
        .get("npc_id")
        .and_then(|v| v.as_str())
        .ok_or("missing npc_id")?
        .to_string();

    let brain_resp = session.execute(cmd("brain.create_graph", json!({ "name": "ScoutBrain" })));
    assert!(brain_resp.ok, "{:?}", brain_resp.error);
    let brain_path = brain_resp
        .data
        .get("graph_path")
        .and_then(|v| v.as_str())
        .ok_or("missing brain graph_path")?
        .to_string();

    for kind in ["Vision", "Needs", "Wander"] {
        let add_node = session.execute(cmd(
            "brain.add_node",
            json!({ "graph_path": brain_path, "node_kind": kind }),
        ));
        assert!(add_node.ok, "{:?}", add_node.error);
    }

    let cfg_resp = session.execute(cmd(
        "npc.configure",
        json!({
            "npc_id": npc_id,
            "fields": {
                "aggression": 0.25,
                "empathy": 0.78,
                "courage": 0.65,
                "occupation": "Pathfinder",
                "brain_graph_id": "ScoutBrain"
            }
        }),
    ));
    assert!(cfg_resp.ok, "{:?}", cfg_resp.error);

    let adv_resp = session.execute(cmd("simulation.advance", json!({ "seconds": 30.0 })));
    assert!(adv_resp.ok, "{:?}", adv_resp.error);

    let inspect_resp = session.execute(cmd("npc.inspect", json!({ "npc_id": npc_id })));
    assert!(inspect_resp.ok, "{:?}", inspect_resp.error);

    let parsed_id = EntityUuid::parse(&npc_id)?;
    let npc_record = session
        .simulation
        .living_world
        .npcs
        .get(&parsed_id)
        .ok_or("NPC missing from simulation")?;
    assert_eq!(npc_record.occupation, "Pathfinder");
    assert_eq!(npc_record.brain_graph_id, "ScoutBrain");
    let trace = npc_record
        .last_decision
        .as_ref()
        .ok_or("NPC should have evaluated an offline BrainGraph DecisionTrace")?;
    assert!(!trace.chosen_action.is_empty());
    assert!(!trace.utility_scores.is_empty());

    Ok(())
}
