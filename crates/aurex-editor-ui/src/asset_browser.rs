#![forbid(unsafe_code)]

//! Professional Asset Browser shared between the Assets workspace and the Bottom Panel.
//! Includes folder tree, breadcrumb navigation, search/filters, Grid/List toggle,
//! thumbnail size slider, vector file-type previews, context menus, import dialog,
//! and selected asset details inspector.

use crate::icons::{Icon, paint_icon};
use crate::state::{EditorUiState, ViewDisplayMode};
use crate::theme::{radius, space, type_scale};
use crate::ui_kit::{
    SemanticTone, breadcrumb_bar, empty_state, icon_button, lerp_color, paint_frame_gradient,
    paint_recessed_well_overlay, paint_top_bevel, primary_button, search_field, secondary_button,
    semantic_badge, sidebar_nav_item, toolbar_divider,
};
use aurex_assets::AssetKind;
use aurex_commands::CommandRequest;
use aurex_session::EngineSession;
use egui::{
    Align, Align2, Color32, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};
use serde_json::json;

const FOLDERS: &[(&str, Icon)] = &[
    ("All Assets", Icon::FolderOpen),
    ("Meshes", Icon::Cube),
    ("Textures", Icon::Image),
    ("Materials", Icon::Palette),
    ("Audio", Icon::Volume),
    ("Animation", Icon::Film),
    ("Skeletons", Icon::User),
    ("Prefabs", Icon::Package),
];

fn icon_for_asset_kind(kind: AssetKind) -> Icon {
    match kind {
        AssetKind::Mesh => Icon::Cube,
        AssetKind::Texture => Icon::Image,
        AssetKind::Material => Icon::Palette,
        AssetKind::Audio => Icon::Volume,
        AssetKind::Animation => Icon::Film,
        AssetKind::Skeleton => Icon::User,
        AssetKind::Prefab => Icon::Package,
        AssetKind::Unknown => Icon::Folder,
    }
}

fn folder_matches_kind(folder: &str, kind: AssetKind) -> bool {
    match folder {
        "All Assets" => true,
        "Meshes" => kind == AssetKind::Mesh,
        "Textures" => kind == AssetKind::Texture,
        "Materials" => kind == AssetKind::Material,
        "Audio" => kind == AssetKind::Audio,
        "Animation" => kind == AssetKind::Animation,
        "Skeletons" => kind == AssetKind::Skeleton,
        "Prefabs" => kind == AssetKind::Prefab,
        _ => true,
    }
}

/// Renders the professional Asset Browser (`compact = true` inside Bottom Panel, `false` in full Assets workspace).
#[allow(clippy::too_many_lines)]
pub fn render_asset_browser(
    ui: &mut Ui,
    session: &mut EngineSession,
    state: &mut EditorUiState,
    compact: bool,
) {
    let pal = state.palette();

    // Top Navigation / Search / View Controls Bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let active_folder = state.asset_browser.active_folder.clone();
        let segs: Vec<&str> = if active_folder == "All Assets" {
            vec!["Content", "All Assets"]
        } else {
            vec!["Content", active_folder.as_str()]
        };
        if let Some(0) = breadcrumb_bar(ui, &pal, &segs) {
            state.asset_browser.active_folder = "All Assets".to_string();
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let import_clicked = if compact {
                icon_button(ui, &pal, Icon::Upload, false, "Import Asset").clicked()
            } else {
                primary_button(ui, &pal, Some(Icon::Upload), "Import").clicked()
            };
            if import_clicked {
                if let Some(file) = rfd::FileDialog::new().pick_file() {
                    let resp = session.execute(CommandRequest {
                        command_id: "asset.import".into(),
                        params: json!({ "source_path": file.display().to_string() }),
                        dry_run: false,
                        agent_id: None,
                        transaction_id: None,
                    });
                    state.status_banner = if resp.ok {
                        format!("Imported {}", file.display())
                    } else {
                        "Asset import failed".to_string()
                    };
                } else {
                    state.asset_browser.import_modal_open = true;
                }
            }

            if !compact && state.asset_browser.view_mode == ViewDisplayMode::Grid {
                ui.add(
                    egui::Slider::new(&mut state.asset_browser.thumb_size, 72.0..=140.0)
                        .show_value(false),
                )
                .on_hover_text("Thumbnail size");
            }

            if icon_button(
                ui,
                &pal,
                Icon::List,
                state.asset_browser.view_mode == ViewDisplayMode::List,
                "List View",
            )
            .clicked()
            {
                state.asset_browser.view_mode = ViewDisplayMode::List;
            }
            if icon_button(
                ui,
                &pal,
                Icon::Grid,
                state.asset_browser.view_mode == ViewDisplayMode::Grid,
                "Grid View",
            )
            .clicked()
            {
                state.asset_browser.view_mode = ViewDisplayMode::Grid;
            }
            toolbar_divider(ui, &pal);
            search_field(
                ui,
                &pal,
                &mut state.asset_browser.search_query,
                "Search assets...",
                if compact { 145.0 } else { 220.0 },
            );
        });
    });

    // Optional inline path import bar when modal toggled
    if state.asset_browser.import_modal_open {
        ui.add_space(6.0);
        Frame::new()
            .fill(pal.surface_elevated)
            .corner_radius(radius::MD)
            .stroke(Stroke::new(1.0, pal.border))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Import Path:")
                            .font(type_scale::secondary())
                            .color(pal.text_secondary),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.import_asset_path)
                            .hint_text("Path to .glb, .gltf, .obj, .png, .wav, .rs...")
                            .desired_width(320.0),
                    );
                    if primary_button(ui, &pal, Some(Icon::Check), "Import File").clicked()
                        && !state.import_asset_path.trim().is_empty()
                    {
                        let resp = session.execute(CommandRequest {
                            command_id: "asset.import".into(),
                            params: json!({ "source_path": state.import_asset_path.trim() }),
                            dry_run: false,
                            agent_id: None,
                            transaction_id: None,
                        });
                        state.status_banner = if resp.ok {
                            format!("Imported {}", state.import_asset_path)
                        } else {
                            "Asset import failed".to_string()
                        };
                        state.asset_browser.import_modal_open = false;
                    }
                    if secondary_button(ui, &pal, None, "Close").clicked() {
                        state.asset_browser.import_modal_open = false;
                    }
                });
            });
    }

    ui.add_space(space::SM);

    let all_assets: Vec<_> = session
        .context
        .asset_db
        .list_all()
        .into_iter()
        .cloned()
        .collect();
    let q = state.asset_browser.search_query.trim().to_ascii_lowercase();
    let filtered: Vec<_> = all_assets
        .iter()
        .filter(|a| {
            folder_matches_kind(&state.asset_browser.active_folder, a.kind)
                && (q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect();

    let total_w = ui.available_width().max(420.0);
    let tree_w = if total_w > 540.0 { 164.0 } else { 0.0 };
    let detail_w = if !compact && total_w > 780.0 {
        220.0
    } else {
        0.0
    };
    let grid_w = (total_w - tree_w - detail_w - 16.0).max(200.0);
    let pane_h = if compact {
        ui.available_height().max(96.0)
    } else {
        ui.available_height().clamp(300.0, 480.0)
    };

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;

        // 1. Left Folder Tree (explicit vertical layout inside horizontal_top)
        if tree_w > 0.0 {
            let mut tree_grad = None;
            let tree_resp = Frame::new()
                .fill(pal.sidebar)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    tree_grad = Some(ui.painter().add(egui::Shape::Noop));
                    ui.vertical(|ui| {
                        ui.set_width(tree_w - 14.0);
                        ui.set_min_height(pane_h - 14.0);
                        ScrollArea::vertical()
                            .id_salt(if compact { "ab_tree_c" } else { "ab_tree_f" })
                            .max_height(pane_h - 14.0)
                            .show(ui, |ui| {
                                for (name, ic) in FOLDERS {
                                    let count = all_assets
                                        .iter()
                                        .filter(|a| folder_matches_kind(name, a.kind))
                                        .count();
                                    let badge = count.to_string();
                                    let active = state.asset_browser.active_folder == *name;
                                    if sidebar_nav_item(ui, &pal, *ic, name, Some(&badge), active)
                                        .clicked()
                                    {
                                        state.asset_browser.active_folder = (*name).to_string();
                                    }
                                }
                            });
                    });
                });
            if let Some(slot) = tree_grad {
                paint_frame_gradient(
                    ui.painter(),
                    slot,
                    tree_resp.response.rect.shrink(1.0),
                    5.0,
                    lerp_color(pal.surface_elevated, pal.sidebar, 0.65),
                    lerp_color(pal.sidebar, Color32::BLACK, 0.16),
                );
            }
            paint_top_bevel(ui.painter(), tree_resp.response.rect, 4.0, 20);
        }

        // 2. Center Asset Grid / List (explicit vertical layout inside horizontal_top)
        let grid_resp = Frame::new()
            .fill(pal.input_bg)
            .corner_radius(radius::MD)
            .stroke(Stroke::new(1.0, pal.border))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(grid_w - 18.0);
                    ui.set_min_height(pane_h - 18.0);
                    ScrollArea::vertical()
                        .id_salt(if compact { "ab_grid_c" } else { "ab_grid_f" })
                        .max_height(pane_h - 18.0)
                        .show(ui, |ui| {
                            if filtered.is_empty() {
                                if compact {
                                    ui.add_space(16.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("No assets in this folder")
                                                .font(type_scale::panel_title())
                                                .color(pal.text_secondary),
                                        );
                                        ui.label(
                                            RichText::new("Click the Upload icon above to import GLB/GLTF, PNG, WAV, or scripts.")
                                                .font(type_scale::secondary())
                                                .color(pal.text_muted),
                                        );
                                    });
                                } else if empty_state(
                                    ui,
                                    &pal,
                                    Icon::Package,
                                    "No assets in this folder",
                                    "Import GLTF/GLB meshes, PNG textures, WAV audio, or Rust scripts to populate your library.",
                                    Some("Import Asset"),
                                ) {
                                    state.asset_browser.import_modal_open = true;
                                }
                                return;
                            }

                        match state.asset_browser.view_mode {
                            ViewDisplayMode::Grid => {
                                let thumb = if compact {
                                    84.0
                                } else {
                                    state.asset_browser.thumb_size
                                };
                                let card_w = thumb + 28.0;
                                let cols = ((grid_w - 24.0) / (card_w + 8.0)).floor().max(1.0) as usize;
                                for chunk in filtered.chunks(cols) {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        for a in chunk {
                                            let selected = state.asset_browser.selected_asset == Some(a.id);
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(card_w, thumb + 42.0),
                                                Sense::click(),
                                            );
                                            let p = ui.painter();
                                            let bg = if selected {
                                                pal.selected_bg
                                            } else if resp.hovered() {
                                                pal.hover_bg
                                            } else {
                                                pal.panel
                                            };
                                            p.rect_filled(rect, radius::MD, bg);
                                            p.rect_stroke(
                                                rect,
                                                radius::MD,
                                                Stroke::new(
                                                    1.0,
                                                    if selected { pal.accent } else { pal.border },
                                                ),
                                                egui::StrokeKind::Inside,
                                            );
                                            // Thumbnail preview box
                                            let prev_rect = Rect::from_min_size(
                                                Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
                                                Vec2::new(rect.width() - 16.0, thumb - 12.0),
                                            );
                                            p.rect_filled(prev_rect, radius::SM, pal.sidebar);
                                            paint_icon(
                                                p,
                                                prev_rect.center(),
                                                26.0,
                                                icon_for_asset_kind(a.kind),
                                                if selected { pal.accent } else { pal.text_secondary },
                                            );
                                            p.text(
                                                Pos2::new(rect.left() + 8.0, prev_rect.bottom() + 12.0),
                                                Align2::LEFT_CENTER,
                                                &a.name,
                                                type_scale::secondary_medium(),
                                                pal.text_primary,
                                            );
                                            p.text(
                                                Pos2::new(rect.left() + 8.0, prev_rect.bottom() + 28.0),
                                                Align2::LEFT_CENTER,
                                                format!("{:?} | {} KB", a.kind, (a.byte_size / 1024).max(1)),
                                                type_scale::technical(),
                                                pal.text_muted,
                                            );
                                            if resp.clicked() {
                                                state.asset_browser.selected_asset = Some(a.id);
                                            }
                                            resp.context_menu(|ui| {
                                                if ui.button("Spawn in Scene").clicked() {
                                                    let _ = session.execute(CommandRequest {
                                                        command_id: "entity.create".into(),
                                                        params: json!({
                                                            "name": a.name,
                                                            "asset_id": a.id.to_string(),
                                                            "position": [0.0, 0.5, 0.0]
                                                        }),
                                                        dry_run: false,
                                                        agent_id: None,
                                                        transaction_id: None,
                                                    });
                                                    ui.close();
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                            }
                            ViewDisplayMode::List => {
                                for a in &filtered {
                                    let selected = state.asset_browser.selected_asset == Some(a.id);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 28.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    let bg = if selected {
                                        pal.selected_bg
                                    } else if resp.hovered() {
                                        pal.hover_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    p.rect_filled(rect, radius::SM, bg);
                                    paint_icon(
                                        p,
                                        Pos2::new(rect.left() + 14.0, rect.center().y),
                                        14.0,
                                        icon_for_asset_kind(a.kind),
                                        if selected { pal.accent } else { pal.text_secondary },
                                    );
                                    p.text(
                                        Pos2::new(rect.left() + 30.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &a.name,
                                        type_scale::body(),
                                        pal.text_primary,
                                    );
                                    p.text(
                                        Pos2::new(rect.right() - 10.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        format!("{:?}   {} B", a.kind, a.byte_size),
                                        type_scale::technical(),
                                        pal.text_muted,
                                    );
                                    if resp.clicked() {
                                        state.asset_browser.selected_asset = Some(a.id);
                                    }
                                }
                            }
                            }
                        });
                });
            });
        paint_recessed_well_overlay(ui.painter(), grid_resp.response.rect);

        // 3. Right Asset Details Panel
        if detail_w > 0.0 {
            Frame::new()
                .fill(pal.sidebar)
                .corner_radius(radius::MD)
                .stroke(Stroke::new(1.0, pal.border))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(detail_w - 22.0);
                    ui.set_min_height(pane_h - 22.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Asset Details")
                                .font(type_scale::panel_title())
                                .color(pal.text_primary),
                        );
                        ui.add_space(space::SM);
                        if let Some(sel_id) = state.asset_browser.selected_asset
                            && let Some(asset) = all_assets.iter().find(|a| a.id == sel_id)
                        {
                            ui.label(
                                RichText::new(&asset.name)
                                    .font(type_scale::body_medium())
                                    .color(pal.text_primary),
                            );
                            ui.add_space(4.0);
                            semantic_badge(
                                ui,
                                &pal,
                                &format!("{:?}", asset.kind),
                                SemanticTone::Neutral,
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("Size: {} bytes", asset.byte_size))
                                    .font(type_scale::technical())
                                    .color(pal.text_secondary),
                            );
                            ui.label(
                                RichText::new(format!("ID: {}", asset.id))
                                    .font(type_scale::technical())
                                    .color(pal.text_muted),
                            );
                            ui.add_space(12.0);
                            if primary_button(ui, &pal, Some(Icon::Plus), "Spawn in Scene")
                                .clicked()
                            {
                                let _ = session.execute(CommandRequest {
                                    command_id: "entity.create".into(),
                                    params: json!({
                                        "name": asset.name,
                                        "asset_id": asset.id.to_string(),
                                        "position": [0.0, 0.5, 0.0]
                                    }),
                                    dry_run: false,
                                    agent_id: None,
                                    transaction_id: None,
                                });
                                state.status_banner = format!("Spawned '{}'", asset.name);
                            }
                        } else {
                            ui.label(
                                RichText::new("Select an asset to inspect metadata and dependencies.")
                                    .font(type_scale::secondary())
                                    .color(pal.text_muted),
                            );
                        }
                    });
                });
        }
    });
}
