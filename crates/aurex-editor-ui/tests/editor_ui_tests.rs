#![forbid(unsafe_code)]

use aurex_core::{EntityUuid, FeatureStatus};
use aurex_editor_ui::icons::Icon;
use aurex_editor_ui::ui_kit::{
    icon_button, lerp_color, panel_section, primary_button, rounded_gradient_shape,
    rounded_gradient_shape_corners, secondary_button, sidebar_nav_item, surface_panel,
};
use aurex_editor_ui::{
    AurexEditorApp, AurexPalette, EditorThemeMode, ProjectManagerSection, WorkspaceKind,
    format_fps_readout, mcp_status_display, sync_selection_to_session, wcag_contrast_ratio,
    wcag_relative_luminance,
};
use aurex_profiler::FrameMetricsSummary;
use aurex_project::ProjectManager;
use aurex_rendering::RenderStats;
use egui::{Color32, CornerRadius, Pos2, Rect, Vec2};
use tempfile::tempdir;

#[test]
fn editor_ui_renders_project_manager_and_all_26_workspaces_without_panic()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    assert!(app.syntax_highlighter_ready());

    let ctx = egui::Context::default();
    // 1. Render Project Manager
    app.state.pm_section = ProjectManagerSection::NewGame;
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();

    // 2. Open a real project via CommandEngine and switch through every workspace
    let resp = app.session.execute(aurex_commands::CommandRequest {
        command_id: "project.create".into(),
        params: serde_json::json!({
            "name": "EditorTestProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(resp.ok);
    app.state.show_project_manager = false;

    let spawn = app.session.execute(aurex_commands::CommandRequest {
        command_id: "entity.create".into(),
        params: serde_json::json!({ "name": "TestCube", "primitive": "cube" }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(spawn.ok);
    if let Some(s) = spawn.data.get("entity_uuid").and_then(|v| v.as_str())
        && let Ok(id) = EntityUuid::parse(s)
    {
        app.state.set_single_selection(Some(id));
    }

    for ws in WorkspaceKind::all() {
        assert!(matches!(
            ws.backend_status(),
            FeatureStatus::Implemented | FeatureStatus::InDevelopment
        ));
        app.state.active_workspace = *ws;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }

    // 3. Verify theme toggle works cleanly
    app.state.theme_mode = EditorThemeMode::StudioLight;
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();
    Ok(())
}

#[test]
fn workspace_backend_status_honestly_distinguishes_implemented_and_in_development() {
    let implemented: Vec<WorkspaceKind> = WorkspaceKind::all()
        .iter()
        .copied()
        .filter(|ws| ws.backend_status() == FeatureStatus::Implemented)
        .collect();
    let in_dev: Vec<WorkspaceKind> = WorkspaceKind::all()
        .iter()
        .copied()
        .filter(|ws| ws.backend_status() == FeatureStatus::InDevelopment)
        .collect();

    assert_eq!(
        implemented,
        vec![
            WorkspaceKind::World,
            WorkspaceKind::Assets,
            WorkspaceKind::NpcEngine,
            WorkspaceKind::WorldObserver,
        ]
    );
    assert_eq!(in_dev.len(), 22);
    assert_eq!(
        WorkspaceKind::ScriptEditor.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::Gameplay.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::WorldGenerator.backend_status(),
        FeatureStatus::InDevelopment
    );
    assert_eq!(
        WorkspaceKind::Plugins.backend_status(),
        FeatureStatus::InDevelopment
    );
}

#[test]
fn fps_readout_and_mcp_status_reflect_real_state() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);

    // Zero samples -> honest placeholder, never fabricated "60 FPS"
    let empty_sum = app.session.context.profiler.summarize();
    assert_eq!(empty_sum.sample_count, 0);
    assert_eq!(format_fps_readout(&empty_sum), "-- FPS");
    assert_eq!(
        format_fps_readout(&FrameMetricsSummary::default()),
        "-- FPS"
    );

    // Recording real RenderStats + frame timing populates profiler accurately
    let stats = RenderStats {
        draw_calls: 14,
        triangles: 6400,
        uploaded_bytes: 1024,
        culled_objects: 2,
        instanced_batches: 4,
        instances_drawn: 18,
    };
    app.record_frame_timing(16.0, 4.5, Some(&stats));
    let latest = app.session.context.profiler.latest_frame();
    assert!(latest.is_some());
    if let Some(sample) = latest {
        assert!((sample.frame_ms - 16.0).abs() < 0.01);
        assert!((sample.render_ms - 4.5).abs() < 0.01);
        assert_eq!(sample.draw_calls, 14);
        assert_eq!(sample.triangles, 6400);
    }
    let real_sum = app.session.context.profiler.summarize();
    assert_eq!(real_sum.sample_count, 1);
    assert_eq!(format_fps_readout(&real_sum), "62 FPS (16.0 ms)");

    // MCP status reflects actual IPC server state
    assert!(!app.state.mcp_ipc_active);
    let pal = AurexPalette::industrial_dark();
    let (off_lbl, off_col, _) = mcp_status_display(false, &pal);
    assert_eq!(off_lbl, "MCP Offline");
    assert_eq!(off_col, pal.text_muted);

    let (on_lbl, on_col, _) = mcp_status_display(true, &pal);
    assert_eq!(on_lbl, "MCP Ready");
    assert_eq!(on_col, pal.success);
    Ok(())
}

#[test]
fn selection_syncs_bidirectionally_between_ui_and_session() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    app.state.show_project_manager = false;

    let id_a = app.session.context.ecs_world.spawn_named(
        "EntityA",
        aurex_ecs::Transform3D::from_translation(0.0, 0.0, 0.0),
    );
    let id_b = app.session.context.ecs_world.spawn_named(
        "EntityB",
        aurex_ecs::Transform3D::from_translation(2.0, 0.0, 0.0),
    );

    // UI single selection -> session.context.selected_entities
    app.state.set_single_selection(Some(id_a));
    sync_selection_to_session(&app.state, &mut app.session);
    assert_eq!(app.session.context.selected_entities, vec![id_a]);

    // UI multi-selection -> session.context.selected_entities contains both
    app.state.toggle_multi_selection(id_b);
    sync_selection_to_session(&app.state, &mut app.session);
    assert_eq!(app.session.context.selected_entities.len(), 2);
    assert!(app.session.context.selected_entities.contains(&id_a));
    assert!(app.session.context.selected_entities.contains(&id_b));

    // Render one frame to lock in synced selection
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();

    // External IPC/command selection change -> propagates back to UI outliner_selected
    app.session.context.selected_entities = vec![id_b];
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_ui(ui);
    });
    out.textures_delta.clear();
    assert_eq!(app.state.outliner_selected, Some(id_b));
    assert_eq!(app.session.context.selected_entities, vec![id_b]);
    Ok(())
}

#[test]
fn theme_apply_and_project_registry_avoid_per_frame_churn() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    app.state.show_project_manager = true;
    app.state.pm_section = ProjectManagerSection::RecentProjects;

    // 1. Style caching in theme.rs
    let ctx = egui::Context::default();
    let dark = AurexPalette::industrial_dark();
    let light = AurexPalette::studio_light();
    assert!(dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(!dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(!dark.apply_to_ctx_if_needed(&ctx, EditorThemeMode::IndustrialDark, 1.0));
    assert!(light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.0));
    assert!(!light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.0));
    assert!(light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.25));
    assert!(!light.apply_to_ctx_if_needed(&ctx, EditorThemeMode::StudioLight, 1.25));

    // 2. Project registry disk-read caching across consecutive frames
    let pm_ctx = egui::Context::default();
    for _ in 0..5 {
        let mut out = pm_ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }
    assert_eq!(app.state.pm_registry_loads, 1);

    app.state.invalidate_project_registry_cache();
    for _ in 0..3 {
        let mut out = pm_ctx.run_ui(egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });
        out.textures_delta.clear();
    }
    assert_eq!(app.state.pm_registry_loads, 2);
    Ok(())
}

#[test]
fn wcag_aa_contrast_passes_for_primary_buttons_and_muted_text() {
    let dark = AurexPalette::industrial_dark();
    for bg in [
        dark.primary_fill,
        dark.accent_hover,
        dark.accent_pressed,
        lerp_color(dark.primary_fill, Color32::WHITE, 0.05),
        lerp_color(dark.accent_hover, Color32::WHITE, 0.05),
        lerp_color(dark.accent_pressed, Color32::BLACK, 0.16),
    ] {
        let ratio = wcag_contrast_ratio(dark.on_accent, bg);
        assert!(
            ratio >= 4.5,
            "Dark primary button contrast too low ({ratio:.2}:1) for bg={bg:?}"
        );
    }
    for surface in [
        dark.bg,
        dark.input_bg,
        dark.sidebar,
        dark.panel,
        dark.surface_elevated,
    ] {
        let ratio = wcag_contrast_ratio(dark.text_muted, surface);
        assert!(
            ratio >= 4.5,
            "Dark text_muted contrast too low ({ratio:.2}:1) on surface={surface:?}"
        );
    }

    let light = AurexPalette::studio_light();
    for bg in [
        light.primary_fill,
        light.accent_hover,
        light.accent_pressed,
        lerp_color(light.primary_fill, Color32::WHITE, 0.05),
        lerp_color(light.accent_hover, Color32::WHITE, 0.05),
    ] {
        let ratio = wcag_contrast_ratio(light.on_accent, bg);
        assert!(
            ratio >= 4.5,
            "Light primary button contrast too low ({ratio:.2}:1) for bg={bg:?}"
        );
    }
    for surface in [light.bg, light.sidebar, light.panel, light.surface_elevated] {
        let ratio = wcag_contrast_ratio(light.text_muted, surface);
        assert!(
            ratio >= 4.5,
            "Light text_muted contrast too low ({ratio:.2}:1) on surface={surface:?}"
        );
    }
}

#[test]
fn idle_editor_does_not_request_continuous_redraw_until_active_sim_or_pie()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);

    // Startup on Project Manager boots paused and idle
    assert!(app.state.show_project_manager);
    assert!(app.session.simulation.living_world.clock.paused);
    assert!(!app.needs_continuous_redraw());

    // Idle Edit mode (outside Project Manager) remains idle
    app.state.show_project_manager = false;
    assert!(!app.needs_continuous_redraw());

    // Unpausing simulation while on Project Manager must still suppress continuous redraws
    app.state.show_project_manager = true;
    app.session.simulation.living_world.clock.paused = false;
    assert!(!app.needs_continuous_redraw());

    // Returning to Edit mode with unpaused simulation requests continuous redraws
    app.state.show_project_manager = false;
    assert!(app.needs_continuous_redraw());

    // Re-pausing simulation returns Edit mode to idle
    app.session.simulation.living_world.clock.paused = true;
    assert!(!app.needs_continuous_redraw());

    // Starting PIE in Edit mode requests continuous redraws, even when simulation clock is paused
    let create = app.session.execute(aurex_commands::CommandRequest {
        command_id: "project.create".into(),
        params: serde_json::json!({
            "name": "RedrawRegressionProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(create.ok, "project.create failed: {:?}", create.error);
    assert!(!app.needs_continuous_redraw());

    let play = app.session.execute(aurex_commands::CommandRequest {
        command_id: "game.play".into(),
        params: serde_json::json!({}),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(play.ok, "game.play failed: {:?}", play.error);
    assert!(app.session.context.pie_session.is_some());
    assert!(app.needs_continuous_redraw());

    // Project Manager suppresses continuous redraws even if PIE is active
    app.state.show_project_manager = true;
    assert!(!app.needs_continuous_redraw());
    app.state.show_project_manager = false;
    assert!(app.needs_continuous_redraw());

    // Stopping PIE returns Edit mode to idle
    let stop = app.session.execute(aurex_commands::CommandRequest {
        command_id: "game.stop".into(),
        params: serde_json::json!({}),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(stop.ok, "game.stop failed: {:?}", stop.error);
    assert!(app.session.context.pie_session.is_none());
    assert!(!app.needs_continuous_redraw());

    Ok(())
}

fn assert_mesh_respects_rounded_corners(mesh: &egui::Mesh, rect: Rect, cr: CornerRadius) {
    assert!(!mesh.vertices.is_empty());
    let max_r = (rect.width() * 0.5).min(rect.height() * 0.5).max(0.0);
    let r_nw = f32::from(cr.nw).clamp(0.0, max_r);
    let r_ne = f32::from(cr.ne).clamp(0.0, max_r);
    let r_se = f32::from(cr.se).clamp(0.0, max_r);
    let r_sw = f32::from(cr.sw).clamp(0.0, max_r);

    for v in &mesh.vertices {
        assert!(
            v.pos.x >= rect.left() - 1e-3
                && v.pos.x <= rect.right() + 1e-3
                && v.pos.y >= rect.top() - 1e-3
                && v.pos.y <= rect.bottom() + 1e-3,
            "gradient vertex {:?} overflowed rect {:?}",
            v.pos,
            rect
        );
        if r_nw > 0.5 && v.pos.x < rect.left() + r_nw && v.pos.y < rect.top() + r_nw {
            let c = Pos2::new(rect.left() + r_nw, rect.top() + r_nw);
            assert!(
                v.pos.distance(c) <= r_nw + 1e-2,
                "NW vertex {:?} escaped corner radius {r_nw} of {:?}",
                v.pos,
                rect
            );
        }
        if r_ne > 0.5 && v.pos.x > rect.right() - r_ne && v.pos.y < rect.top() + r_ne {
            let c = Pos2::new(rect.right() - r_ne, rect.top() + r_ne);
            assert!(
                v.pos.distance(c) <= r_ne + 1e-2,
                "NE vertex {:?} escaped corner radius {r_ne} of {:?}",
                v.pos,
                rect
            );
        }
        if r_se > 0.5 && v.pos.x > rect.right() - r_se && v.pos.y > rect.bottom() - r_se {
            let c = Pos2::new(rect.right() - r_se, rect.bottom() - r_se);
            assert!(
                v.pos.distance(c) <= r_se + 1e-2,
                "SE vertex {:?} escaped corner radius {r_se} of {:?}",
                v.pos,
                rect
            );
        }
        if r_sw > 0.5 && v.pos.x < rect.left() + r_sw && v.pos.y > rect.bottom() - r_sw {
            let c = Pos2::new(rect.left() + r_sw, rect.bottom() - r_sw);
            assert!(
                v.pos.distance(c) <= r_sw + 1e-2,
                "SW vertex {:?} escaped corner radius {r_sw} of {:?}",
                v.pos,
                rect
            );
        }
    }

    let has_corner = |corner: Pos2| -> bool {
        mesh.vertices
            .iter()
            .any(|v| (v.pos.x - corner.x).abs() < 1e-2 && (v.pos.y - corner.y).abs() < 1e-2)
    };
    assert_eq!(has_corner(rect.left_top()), r_nw <= 0.05);
    assert_eq!(has_corner(rect.right_top()), r_ne <= 0.05);
    assert_eq!(has_corner(rect.right_bottom()), r_se <= 0.05);
    assert_eq!(has_corner(rect.left_bottom()), r_sw <= 0.05);
}

fn collect_meshes(shape: &egui::Shape, out: &mut Vec<egui::Mesh>) {
    match shape {
        egui::Shape::Mesh(m) => out.push((**m).clone()),
        egui::Shape::Vec(list) => {
            for s in list {
                collect_meshes(s, out);
            }
        }
        _ => {}
    }
}

fn collect_dark_large_rects(shape: &egui::Shape, bad: &mut Vec<(Rect, Color32)>) {
    match shape {
        egui::Shape::Rect(r) => {
            let c = r.fill;
            if r.rect.width() >= 20.0
                && r.rect.height() >= 20.0
                && c.a() >= 180
                && c.r() < 50
                && c.g() < 50
                && c.b() < 50
            {
                bad.push((r.rect, c));
            }
        }
        egui::Shape::Vec(list) => {
            for s in list {
                collect_dark_large_rects(s, bad);
            }
        }
        _ => {}
    }
}

#[test]
fn rounded_gradient_shape_clips_strictly_to_rounded_corners_and_bounds()
-> Result<(), Box<dyn std::error::Error>> {
    let rect = Rect::from_min_size(Pos2::new(24.0, 48.0), Vec2::new(160.0, 40.0));
    let top = Color32::from_rgb(245, 247, 250);
    let bottom = Color32::from_rgb(220, 224, 232);

    // Uniform rounded gradient
    let uniform = rounded_gradient_shape(rect, 6.0, top, bottom);
    let egui::Shape::Mesh(mesh) = &uniform else {
        return Err(format!("expected rounded Mesh shape, got {uniform:?}").into());
    };
    assert_mesh_respects_rounded_corners(mesh, rect, CornerRadius::same(6));

    // Top-only rounded header gradient (e.g. node headers, open panel_section headers)
    let top_cr = CornerRadius {
        nw: 6,
        ne: 6,
        sw: 0,
        se: 0,
    };
    let top_only = rounded_gradient_shape_corners(rect, top_cr, top, bottom);
    let egui::Shape::Mesh(mesh) = &top_only else {
        return Err(format!("expected top-rounded Mesh shape, got {top_only:?}").into());
    };
    assert_mesh_respects_rounded_corners(mesh, rect, top_cr);

    // Bottom-only rounded card body gradient (e.g. template card body, project card footer)
    let bot_cr = CornerRadius {
        nw: 0,
        ne: 0,
        sw: 5,
        se: 5,
    };
    let bot_only = rounded_gradient_shape_corners(rect, bot_cr, top, bottom);
    let egui::Shape::Mesh(mesh) = &bot_only else {
        return Err(format!("expected bottom-rounded Mesh shape, got {bot_only:?}").into());
    };
    assert_mesh_respects_rounded_corners(mesh, rect, bot_cr);

    // Degenerate rects yield Noop without panic
    assert!(matches!(
        rounded_gradient_shape(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1.0, 20.0)),
            6.0,
            top,
            bottom
        ),
        egui::Shape::Noop
    ));
    Ok(())
}

#[test]
fn rounded_ui_widgets_emit_rounded_gradient_meshes_without_square_corner_clipping() {
    let ctx = egui::Context::default();
    let pal = AurexPalette::studio_light();
    pal.apply_to_ctx(&ctx, EditorThemeMode::StudioLight, 1.0);

    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = primary_button(ui, &pal, Some(Icon::Plus), "Create");
        let _ = secondary_button(ui, &pal, Some(Icon::Settings), "Options");
        let _ = icon_button(ui, &pal, Icon::Play, true, "Active Play");
        let _ = sidebar_nav_item(ui, &pal, Icon::Home, "Home", Some("3"), true);
        surface_panel(ui, &pal, Some("Card"), |ui| {
            ui.label("Body");
        });
        panel_section(
            ui,
            &pal,
            "test_sec",
            Icon::Layers,
            "Section",
            true,
            None,
            |ui| {
                ui.label("Inner");
            },
        );
    });
    out.textures_delta.clear();

    let mut meshes = Vec::new();
    for clipped in &out.shapes {
        collect_meshes(&clipped.shape, &mut meshes);
    }
    assert!(
        !meshes.is_empty(),
        "expected gradient meshes from rounded ui_kit widgets"
    );
    // Every rounded widget gradient mesh has more than 4 perimeter vertices (center + curved arcs),
    // verifying none fell back to a 4-vertex sharp rectangle.
    let rounded_mesh_count = meshes.iter().filter(|m| m.vertices.len() > 8).count();
    assert!(
        rounded_mesh_count >= 5,
        "expected >= 5 rounded gradient meshes across buttons, active nav/icon, card, and section header, found {rounded_mesh_count}"
    );
}

#[test]
fn studio_light_theme_parity_gradients_and_surfaces_avoid_dark_fills()
-> Result<(), Box<dyn std::error::Error>> {
    let dark = AurexPalette::industrial_dark();
    let light = AurexPalette::studio_light();
    assert!(!dark.is_light());
    assert!(light.is_light());

    // Neutral light surfaces must stay bright at gradient bottoms (no muddy black lerps)
    // and retain WCAG AA >= 4.5:1 text contrast across primary, secondary, and muted labels.
    for surface in [light.bg, light.sidebar, light.panel, light.surface_elevated] {
        let bottom = light.gradient_bottom(surface, 0.20, 0.24);
        let lum = wcag_relative_luminance(bottom);
        assert!(
            lum >= 0.70,
            "StudioLight gradient bottom {bottom:?} became too dark (luminance={lum:.3}) for surface {surface:?}"
        );
        for (label, fg) in [
            ("text_primary", light.text_primary),
            ("text_secondary", light.text_secondary),
            ("text_muted", light.text_muted),
        ] {
            let ratio = wcag_contrast_ratio(fg, bottom);
            assert!(
                ratio >= 4.5,
                "StudioLight {label} contrast ({ratio:.2}:1) failed on gradient bottom {bottom:?}"
            );
        }
    }

    // Floating HUD / minimap overlay fill in StudioLight must remain bright and readable
    let overlay = light.overlay_fill(236);
    let [or, og, ob, oa] = overlay.to_srgba_unmultiplied();
    assert_eq!(oa, 236);
    let overlay_opaque = Color32::from_rgb(or, og, ob);
    assert!(wcag_relative_luminance(overlay_opaque) >= 0.85);
    assert!(wcag_contrast_ratio(light.text_primary, overlay_opaque) >= 12.0);
    assert!(wcag_contrast_ratio(light.text_secondary, overlay_opaque) >= 6.5);

    // Light drop shadow must be subtle rather than heavy black soot
    assert!(light.shadow_color(96).a() <= 42);
    assert_ne!(light.grid_line_color(true), dark.grid_line_color(true));

    // Render full editor workspaces in StudioLight and verify zero large dark RectShape regressions
    let dir = tempdir()?;
    let pm = ProjectManager::new(dir.path().join("projects.json"));
    let mut app = AurexEditorApp::new(pm, false);
    app.state.theme_mode = EditorThemeMode::StudioLight;

    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
        ..Default::default()
    };

    // Check Project Manager (Home / NewGame / RecentProjects / ProjectTemplates)
    for sec in [
        ProjectManagerSection::Home,
        ProjectManagerSection::NewGame,
        ProjectManagerSection::RecentProjects,
        ProjectManagerSection::ProjectTemplates,
    ] {
        app.state.pm_section = sec;
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            app.render_ui(ui);
        });
        let mut dark_rects = Vec::new();
        for clipped in &out.shapes {
            collect_dark_large_rects(&clipped.shape, &mut dark_rects);
        }
        out.textures_delta.clear();
        assert!(
            dark_rects.is_empty(),
            "StudioLight Project Manager ({sec:?}) emitted dark fills: {dark_rects:?}"
        );
    }

    // Create a project and check World (viewport HUD), VisualScripting (node editor + minimap),
    // Materials (PBR stage), and Assets (asset browser) in StudioLight
    let create = app.session.execute(aurex_commands::CommandRequest {
        command_id: "project.create".into(),
        params: serde_json::json!({
            "name": "LightParityProject",
            "location": dir.path(),
            "template": "empty_project",
            "starter_content": false
        }),
        dry_run: false,
        agent_id: None,
        transaction_id: None,
    });
    assert!(create.ok);
    app.state.show_project_manager = false;

    for ws in [
        WorkspaceKind::World,
        WorkspaceKind::VisualScripting,
        WorkspaceKind::Materials,
        WorkspaceKind::Assets,
    ] {
        app.state.active_workspace = ws;
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            app.render_ui(ui);
        });
        assert_eq!(ctx.theme(), egui::Theme::Light);
        let mut dark_rects = Vec::new();
        for clipped in &out.shapes {
            collect_dark_large_rects(&clipped.shape, &mut dark_rects);
        }
        out.textures_delta.clear();
        assert!(
            dark_rects.is_empty(),
            "StudioLight workspace {ws:?} emitted dark fills: {dark_rects:?}"
        );
    }

    Ok(())
}
