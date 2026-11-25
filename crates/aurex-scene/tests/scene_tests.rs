#![forbid(unsafe_code)]

use aurex_core::{
    ChunkCoord, ComponentTypeId, EngineError, EngineResult, EntityUuid, StructuralPartId,
};
use aurex_ecs::{AurexWorld, ComponentInstance, EntityMeta, PropertyValue, Transform3D};
use aurex_scene::{
    DEFAULT_UNDO_HISTORY_LIMIT, PieSession, PrefabDefinition, PrefabInstanceRef, SerializedEntity,
    StructuralPartRecord, UndoRedoStack, WorldDocument, apply_serialized_entity_to_ecs,
};
use std::collections::BTreeMap;
use tempfile::TempDir;

#[test]
fn world_document_save_load_and_ecs_roundtrip() -> EngineResult<()> {
    let empty = WorldDocument::new_empty("BlankLevel");
    assert!(empty.is_empty_template);
    assert!(empty.entities.is_empty());
    assert_eq!(empty.layers.len(), 1);
    assert_eq!(empty.layers[0].name, "Default");

    let mut ecs_world = AurexWorld::new();
    let tower_id =
        ecs_world.spawn_named("Watchtower", Transform3D::from_translation(10.0, 0.0, 20.0));
    ecs_world.add_component(tower_id, "aurex.mesh_renderer")?;
    ecs_world.set_property(
        tower_id,
        "aurex.mesh_renderer",
        "metallic",
        PropertyValue::Float(0.75),
    )?;
    let crate_id = ecs_world.spawn_named("Crate", Transform3D::from_translation(130.0, 0.0, -10.0));

    let doc = WorldDocument::from_aurex_world(&ecs_world, "Outpost", 42_001);
    assert!(!doc.is_empty_template);
    assert_eq!(doc.entities.len(), 2);
    assert_eq!(doc.seed, 42_001);

    let chunk_0_0 = doc.entities_in_chunk(ChunkCoord::new(0, 0), 64.0);
    assert_eq!(chunk_0_0.len(), 1);
    assert_eq!(chunk_0_0[0].uuid, tower_id);

    let chunk_2_neg1 = doc.entities_in_chunk(ChunkCoord::new(2, -1), 64.0);
    assert_eq!(chunk_2_neg1.len(), 1);
    assert_eq!(chunk_2_neg1[0].uuid, crate_id);

    let temp_dir = TempDir::new()?;
    let file_path = temp_dir
        .path()
        .join("worlds")
        .join("outpost.aurex_world.json");
    doc.save_to_file(&file_path)?;

    let loaded = WorldDocument::load_from_file(&file_path)?;
    assert_eq!(loaded, doc);

    let mut restored_world = AurexWorld::new();
    let stale_id = restored_world.spawn_named("StaleEntity", Transform3D::default());
    assert!(restored_world.identities.get_entity(stale_id).is_some());

    loaded.apply_to_aurex_world(&mut restored_world)?;
    assert_eq!(restored_world.entity_count(), 2);
    assert!(restored_world.identities.get_entity(stale_id).is_none());
    assert!(restored_world.identities.get_entity(tower_id).is_some());
    assert!(restored_world.identities.get_entity(crate_id).is_some());

    let restored_roundtrip = WorldDocument::from_aurex_world(&restored_world, "Outpost", 42_001);
    let restored_tower = restored_roundtrip
        .entities
        .iter()
        .find(|e| e.uuid == tower_id)
        .ok_or_else(|| EngineError::not_found("Restored tower missing"))?;
    let renderer = restored_tower
        .components
        .get("aurex.mesh_renderer")
        .ok_or_else(|| EngineError::not_found("Mesh renderer component missing"))?;
    assert_eq!(
        renderer.fields.get("metallic"),
        Some(&PropertyValue::Float(0.75))
    );

    Ok(())
}

#[test]
fn nested_prefab_instantiation_with_overrides_and_structural_parts() -> EngineResult<()> {
    let mut doc = WorldDocument::new_empty("PrefabTest");

    let door_template_uuid = EntityUuid::from_seed_and_index(7, 1);
    let mut door_entity = SerializedEntity::new(
        door_template_uuid,
        "OakDoor",
        Transform3D::from_translation(0.0, 0.0, 2.5),
    );
    let mut door_fields = BTreeMap::new();
    door_fields.insert(
        "material".to_string(),
        PropertyValue::String("oak".to_string()),
    );
    door_fields.insert("locked".to_string(), PropertyValue::Bool(false));
    door_entity.components.insert(
        "game.door".to_string(),
        ComponentInstance {
            type_id: ComponentTypeId::new("game.door"),
            enabled: true,
            fields: door_fields,
        },
    );
    door_entity.structural_parts.push(StructuralPartRecord::new(
        StructuralPartId::from_building_and_slot(door_template_uuid, 0, "door_panel"),
        "door_panel",
        "door",
        150.0,
    ));

    let door_prefab = PrefabDefinition {
        id: "prefab.door".to_string(),
        name: "Door".to_string(),
        root_entities: vec![door_entity],
        nested_prefabs: Vec::new(),
        destructible: true,
        tags: vec!["structural".to_string()],
    };

    let house_template_uuid = EntityUuid::from_seed_and_index(7, 2);
    let mut house_entity = SerializedEntity::new(
        house_template_uuid,
        "CabinFrame",
        Transform3D::from_translation(0.0, 0.0, 0.0),
    );
    house_entity.structural_parts = vec![
        StructuralPartRecord::new(
            StructuralPartId::from_building_and_slot(house_template_uuid, 0, "north_wall"),
            "north_wall",
            "wall",
            400.0,
        ),
        StructuralPartRecord::new(
            StructuralPartId::from_building_and_slot(house_template_uuid, 1, "roof"),
            "roof",
            "roof",
            300.0,
        ),
    ];

    let mut nested_door_overrides = BTreeMap::new();
    let mut door_prop_overrides = BTreeMap::new();
    door_prop_overrides.insert("locked".to_string(), PropertyValue::Bool(true));
    nested_door_overrides.insert("game.door".to_string(), door_prop_overrides);

    let house_prefab = PrefabDefinition {
        id: "prefab.cabin".to_string(),
        name: "Cabin".to_string(),
        root_entities: vec![house_entity],
        nested_prefabs: vec![PrefabInstanceRef {
            prefab_id: "prefab.door".to_string(),
            variant: Some("reinforced".to_string()),
            overrides: nested_door_overrides,
        }],
        destructible: true,
        tags: vec!["building".to_string()],
    };

    doc.prefabs.insert(door_prefab.id.clone(), door_prefab);
    doc.prefabs.insert(house_prefab.id.clone(), house_prefab);

    let spawned_a = doc.instantiate_prefab("prefab.cabin", [100.0, 0.0, 50.0])?;
    let spawned_b = doc.instantiate_prefab("prefab.cabin", [200.0, 0.0, 50.0])?;

    assert_eq!(spawned_a.len(), 2);
    assert_eq!(spawned_b.len(), 2);
    assert_eq!(doc.entities.len(), 4);

    let cabin_a = doc
        .entities
        .iter()
        .find(|e| e.uuid == spawned_a[0])
        .ok_or_else(|| EngineError::not_found("Cabin A missing"))?;
    let door_a = doc
        .entities
        .iter()
        .find(|e| e.uuid == spawned_a[1])
        .ok_or_else(|| EngineError::not_found("Door A missing"))?;
    let cabin_b = doc
        .entities
        .iter()
        .find(|e| e.uuid == spawned_b[0])
        .ok_or_else(|| EngineError::not_found("Cabin B missing"))?;

    assert_eq!(cabin_a.transform.position, [100.0, 0.0, 50.0]);
    assert_eq!(door_a.transform.position, [100.0, 0.0, 52.5]);
    assert_eq!(door_a.parent, Some(cabin_a.uuid));
    assert_eq!(cabin_a.children, vec![door_a.uuid]);

    let door_comp = door_a
        .components
        .get("game.door")
        .ok_or_else(|| EngineError::not_found("Door component missing"))?;
    assert_eq!(
        door_comp.fields.get("locked"),
        Some(&PropertyValue::Bool(true))
    );
    assert_eq!(
        door_comp.fields.get("material"),
        Some(&PropertyValue::String("oak".to_string()))
    );

    // Verify StructuralPartIds are uniquely assigned per instance.
    assert_eq!(cabin_a.structural_parts.len(), 2);
    assert_eq!(cabin_b.structural_parts.len(), 2);
    assert_ne!(
        cabin_a.structural_parts[0].part_id,
        cabin_b.structural_parts[0].part_id
    );
    assert_ne!(
        cabin_a.structural_parts[0].part_id,
        cabin_a.structural_parts[1].part_id
    );

    // Cyclic prefab definitions must return a validation error cleanly.
    let cyclic = PrefabDefinition {
        id: "prefab.cyclic".to_string(),
        name: "Cyclic".to_string(),
        root_entities: Vec::new(),
        nested_prefabs: vec![PrefabInstanceRef::new("prefab.cyclic")],
        destructible: false,
        tags: Vec::new(),
    };
    doc.prefabs.insert(cyclic.id.clone(), cyclic);
    assert!(
        doc.instantiate_prefab("prefab.cyclic", [0.0, 0.0, 0.0])
            .is_err()
    );

    Ok(())
}

#[test]
fn undo_redo_stack_is_bounded_and_preserves_snapshots() -> EngineResult<()> {
    let mut stack = UndoRedoStack::new();
    assert_eq!(stack.max_history(), DEFAULT_UNDO_HISTORY_LIMIT);

    let mut current = WorldDocument::new_empty("EditorScene");

    for step in 0..105u64 {
        stack.push_snapshot(format!("Edit {step}"), current.clone());
        current.seed = step + 1;
    }

    assert_eq!(stack.undo_len(), DEFAULT_UNDO_HISTORY_LIMIT);
    assert!(!stack.can_redo());

    let (label, restored) = stack
        .undo(&current)
        .ok_or_else(|| EngineError::not_found("Expected undo action"))?;
    assert_eq!(label, "Edit 104");
    assert_eq!(restored.seed, 104);
    assert!(stack.can_redo());

    let (redo_label, redone) = stack
        .redo(&restored)
        .ok_or_else(|| EngineError::not_found("Expected redo action"))?;
    assert_eq!(redo_label, "Edit 104");
    assert_eq!(redone.seed, 105);

    stack.clear();
    assert!(!stack.can_undo());
    assert!(!stack.can_redo());
    assert!(stack.undo(&redone).is_none());

    Ok(())
}

#[test]
fn pie_session_isolates_runtime_mutations_from_editor_scene() -> EngineResult<()> {
    let mut editor_doc = WorldDocument::new_empty("EditorWorld");
    let hero_uuid = EntityUuid::new();
    let mut hero = SerializedEntity::new(
        hero_uuid,
        "Hero",
        Transform3D::from_translation(1.0, 2.0, 3.0),
    );
    hero.layer = "Gameplay".to_string();
    editor_doc.entities.push(hero);

    let mut pie = PieSession::start(&editor_doc)?;
    assert_eq!(pie.runtime_world.entity_count(), 1);

    // Mutate runtime ECS world aggressively during Play-In-Editor.
    let spawned_projectile = pie.runtime_world.spawn_named(
        "RuntimeProjectile",
        Transform3D::from_translation(99.0, 5.0, -12.0),
    );
    assert!(
        pie.runtime_world
            .identities
            .get_entity(spawned_projectile)
            .is_some()
    );

    if let Some(hero_entity) = pie.runtime_world.identities.get_entity(hero_uuid) {
        if let Some(mut transform) = pie.runtime_world.world.get_mut::<Transform3D>(hero_entity) {
            transform.position = [500.0, 50.0, 500.0];
        }
        if let Some(mut meta) = pie.runtime_world.world.get_mut::<EntityMeta>(hero_entity) {
            meta.name = "MutatedHero".to_string();
        }
    }
    assert_eq!(pie.runtime_world.entity_count(), 2);

    // Stop PIE and verify the returned editor scene is completely untouched.
    let recovered_editor = pie.stop();
    assert_eq!(recovered_editor, editor_doc);
    assert_eq!(recovered_editor.entities.len(), 1);
    assert_eq!(recovered_editor.entities[0].name, "Hero");
    assert_eq!(
        recovered_editor.entities[0].transform.position,
        [1.0, 2.0, 3.0]
    );

    Ok(())
}

#[test]
fn incremental_undo_diff_entity_create_modify_delete_and_max_history() -> EngineResult<()> {
    let mut stack = UndoRedoStack::with_max_history(3);
    assert_eq!(stack.max_history(), 3);

    let mut doc = WorldDocument::new_empty("Scene");
    let mut ecs = AurexWorld::new();
    doc.apply_to_aurex_world(&mut ecs)?;

    // 1. Create Entity A
    let doc_before_create = doc.clone();
    let uuid_a = EntityUuid::new();
    let ent_a = SerializedEntity::new(
        uuid_a,
        "EntityA",
        Transform3D::from_translation(1.0, 2.0, 3.0),
    );
    doc.entities.push(ent_a.clone());
    apply_serialized_entity_to_ecs(&mut ecs, &ent_a)?;

    assert!(stack.record_diff("Create A", &doc_before_create, &doc));
    assert_eq!(stack.undo_len(), 1);
    assert_eq!(stack.total_stored_entity_deltas(), 1);
    assert_eq!(ecs.entity_count(), 1);

    // 2. Modify Entity A
    let doc_before_modify = doc.clone();
    doc.entities[0].name = "EntityA_Modified".to_string();
    doc.entities[0].transform.position = [10.0, 20.0, 30.0];
    apply_serialized_entity_to_ecs(&mut ecs, &doc.entities[0])?;

    assert!(stack.record_diff("Modify A", &doc_before_modify, &doc));
    assert_eq!(stack.undo_len(), 2);
    assert_eq!(stack.total_stored_entity_deltas(), 2);

    // 3. Create Entity B
    let doc_before_b = doc.clone();
    let uuid_b = EntityUuid::new();
    let ent_b = SerializedEntity::new(
        uuid_b,
        "EntityB",
        Transform3D::from_translation(4.0, 5.0, 6.0),
    );
    doc.entities.push(ent_b.clone());
    apply_serialized_entity_to_ecs(&mut ecs, &ent_b)?;

    assert!(stack.record_diff("Create B", &doc_before_b, &doc));
    assert_eq!(stack.undo_len(), 3);
    assert_eq!(ecs.entity_count(), 2);

    // 4. Delete Entity A (should trigger eviction of "Create A" because max_history is 3)
    let doc_before_delete = doc.clone();
    doc.entities.retain(|e| e.uuid != uuid_a);
    ecs.despawn(uuid_a);

    assert!(stack.record_diff("Delete A", &doc_before_delete, &doc));
    assert_eq!(stack.undo_len(), 3); // Capped at max_history=3
    assert_eq!(ecs.entity_count(), 1);

    // Undo Delete A -> should restore Entity A
    let label = stack
        .undo_in_place(&mut doc, &mut ecs)?
        .ok_or_else(|| EngineError::not_found("Undo Delete A"))?;
    assert_eq!(label, "Delete A");
    assert_eq!(ecs.entity_count(), 2);
    assert_eq!(doc.entities.len(), 2);
    let restored_a = doc
        .entities
        .iter()
        .find(|e| e.uuid == uuid_a)
        .ok_or_else(|| EngineError::not_found("A restored"))?;
    assert_eq!(restored_a.name, "EntityA_Modified");

    // Redo Delete A -> should despawn Entity A again
    let redo_label = stack
        .redo_in_place(&mut doc, &mut ecs)?
        .ok_or_else(|| EngineError::not_found("Redo Delete A"))?;
    assert_eq!(redo_label, "Delete A");
    assert_eq!(ecs.entity_count(), 1);
    assert!(ecs.identities.get_entity(uuid_a).is_none());

    // Undo Delete A, then Undo Create B
    stack.undo_in_place(&mut doc, &mut ecs)?;
    assert_eq!(ecs.entity_count(), 2);
    let label_b = stack
        .undo_in_place(&mut doc, &mut ecs)?
        .ok_or_else(|| EngineError::not_found("Undo Create B"))?;
    assert_eq!(label_b, "Create B");
    assert_eq!(ecs.entity_count(), 1);
    assert!(ecs.identities.get_entity(uuid_b).is_none());

    // Undo Modify A -> should restore original EntityA name and position
    let label_mod = stack
        .undo_in_place(&mut doc, &mut ecs)?
        .ok_or_else(|| EngineError::not_found("Undo Modify A"))?;
    assert_eq!(label_mod, "Modify A");
    let initial_a = doc
        .entities
        .iter()
        .find(|e| e.uuid == uuid_a)
        .ok_or_else(|| EngineError::not_found("Initial A"))?;
    assert_eq!(initial_a.name, "EntityA");
    assert_eq!(initial_a.transform.position, [1.0, 2.0, 3.0]);

    // Stack should now have 0 undos because "Create A" was evicted
    assert!(!stack.can_undo());
    assert_eq!(stack.undo_len(), 0);

    Ok(())
}
