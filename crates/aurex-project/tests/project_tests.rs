#![forbid(unsafe_code)]

use aurex_project::{CreateProjectRequest, ModuleSelection, ProjectManager, ProjectTemplateKind};
use tempfile::tempdir;

#[test]
fn empty_project_creates_clean_disk_layout_and_reopens() {
    let dir = tempdir();
    assert!(dir.is_ok());
    let dir = match dir {
        Ok(d) => d,
        Err(e) => unreachable!("{e}"),
    };

    let registry_path = dir.path().join("projects.json");
    let mgr = ProjectManager::new(&registry_path);
    let req = CreateProjectRequest::empty("Clean Sandbox", dir.path());
    let created = mgr.create_project(req);
    assert!(created.is_ok());
    let (proj_root, manifest) = match created {
        Ok(val) => val,
        Err(e) => unreachable!("{e}"),
    };

    assert_eq!(manifest.template, ProjectTemplateKind::EmptyProject);
    assert!(proj_root.join("aurex.project.toml").exists());
    assert!(proj_root.join("worlds/main.aurex_world.json").exists());

    let world_text = std::fs::read_to_string(proj_root.join("worlds/main.aurex_world.json"));
    assert!(world_text.is_ok());
    let world_json: serde_json::Value = match world_text.map(|s| serde_json::from_str(&s)) {
        Ok(Ok(v)) => v,
        other => unreachable!("bad world json: {other:?}"),
    };
    assert_eq!(world_json["entities"].as_array().map(Vec::len), Some(0));
    assert_eq!(
        world_json["is_empty_template"],
        serde_json::Value::Bool(true)
    );

    let reopened = mgr.open_project(&proj_root);
    assert!(reopened.is_ok());
    let reg = mgr.load_registry();
    assert!(reg.is_ok());
    assert_eq!(reg.map(|r| r.recent.len()).unwrap_or(0), 1);

    // Duplicate & rename check
    let dup = mgr.duplicate_project(&proj_root, dir.path(), "Clean Sandbox Copy");
    assert!(dup.is_ok());
    let (dup_root, _) = match dup {
        Ok(v) => v,
        Err(e) => unreachable!("{e}"),
    };
    let renamed = mgr.rename_project(&dup_root, "Renamed Project");
    assert!(renamed.is_ok());
    assert_eq!(
        renamed.map(|m| m.name).unwrap_or_default(),
        "Renamed Project"
    );

    // Ensure ModuleSelection default keeps optional Living World disabled
    let def_mod = ModuleSelection::default();
    assert!(!def_mod.living_world);
    assert!(!def_mod.npc_engine);
}
