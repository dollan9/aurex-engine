#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use aurex_core::{ChunkCoord, DeterministicRng, EntityUuid, FactionId, ProjectId};
use aurex_ecs::EventBus;
use aurex_gameplay::{
    BuildingBlueprint, ClientAction, CombatResolver, CombatTarget, CraftingRecipe, CraftingStation,
    CropPlot, CropStage, DamageType, DialogueChoice, DialogueGraph, DialogueNode, EconomyMarket,
    GameplayModuleId, GameplayModuleRegistry, IngredientSpec, Interactable, InterestArea,
    InventoryComponent, ItemStack, LootEntry, LootTable, MarketCommodity, NetRole, NetworkSession,
    PowerGrid, PowerNode, ProgressionState, QuestEntry, QuestLog, QuestObjective, QuestStatus,
    ReputationLedger, ReputationStanding, RuntimeUiCanvas, RuntimeUiWidget, RuntimeUiWidgetKind,
    SkillNodeSpec, SkillTree, StatusEffect, StatusEffectSet, SurvivalStats, UiAnchor,
    UiDataBinding, UiRect, VehicleState, WeaponSpec, apply_structural_damage,
    emit_destruction_event, place_building,
};

#[test]
fn toggle_gameplay_modules_per_project() -> Result<(), Box<dyn Error>> {
    assert_eq!(GameplayModuleId::all().len(), 19);

    let proj_a = ProjectId::new();
    let proj_b = ProjectId::new();

    let mut registry = GameplayModuleRegistry::new();
    registry.enable_all(proj_a);
    registry.register_project(
        proj_b,
        [GameplayModuleId::Inventory, GameplayModuleId::Dialogue],
    );

    assert!(registry.is_enabled(proj_a, GameplayModuleId::Electricity));
    assert!(!registry.is_enabled(proj_b, GameplayModuleId::Electricity));
    assert!(registry.is_enabled(proj_b, GameplayModuleId::Dialogue));

    registry.disable(proj_a, GameplayModuleId::Electricity);
    assert!(!registry.is_enabled(proj_a, GameplayModuleId::Electricity));
    assert!(
        registry
            .require_enabled(proj_a, GameplayModuleId::Electricity)
            .is_err()
    );
    registry.require_enabled(proj_a, GameplayModuleId::Crafting)?;
    assert_eq!(registry.enabled_modules(proj_a).len(), 18);

    Ok(())
}

#[test]
fn inventory_crafting_skill_tree_economy_and_electricity() -> Result<(), Box<dyn Error>> {
    // Inventory & transfer
    let mut inv_a = InventoryComponent::new(4, 20.0);
    let mut inv_b = InventoryComponent::new(4, 15.0);
    inv_a.add_item(ItemStack::new("iron_ingot", 10, 1.0))?;
    inv_a.add_item(ItemStack::new("wood_plank", 5, 0.5))?;
    assert!((inv_a.current_weight() - 12.5).abs() < 0.001);

    // Weight limit enforcement
    assert!(
        inv_a
            .add_item(ItemStack::new("heavy_ore", 10, 2.0))
            .is_err()
    );

    inv_a.transfer(&mut inv_b, "iron_ingot", 4)?;
    assert_eq!(inv_a.count_item("iron_ingot"), 6);
    assert_eq!(inv_b.count_item("iron_ingot"), 4);

    // Crafting
    let mut workbench = CraftingStation::new("bench_1", "workbench");
    workbench.register_recipe(CraftingRecipe {
        id: "craft_pickaxe".into(),
        name: "Iron Pickaxe".into(),
        station_tag: "workbench".into(),
        inputs: vec![
            IngredientSpec {
                item_id: "iron_ingot".into(),
                quantity: 3,
            },
            IngredientSpec {
                item_id: "wood_plank".into(),
                quantity: 2,
            },
        ],
        output: ItemStack::new("iron_pickaxe", 1, 2.5).with_max_stack(1),
        craft_time_secs: 2.0,
    });
    assert!(workbench.can_craft("craft_pickaxe", &inv_a)?);
    let crafted = workbench.craft("craft_pickaxe", &mut inv_a)?;
    assert_eq!(crafted.item_id, "iron_pickaxe");
    assert_eq!(inv_a.count_item("iron_ingot"), 3);
    assert_eq!(inv_a.count_item("wood_plank"), 3);
    assert_eq!(inv_a.count_item("iron_pickaxe"), 1);

    // Progression & SkillTree
    let mut prog = ProgressionState::new(100, 1.5);
    let gained = prog.grant_xp(260);
    assert_eq!(gained, 2);
    assert_eq!(prog.level, 3);
    assert_eq!(prog.skill_points, 2);

    let mut tree = SkillTree::new("utility");
    tree.add_node(SkillNodeSpec {
        id: "gathering".into(),
        name: "Efficient Gathering".into(),
        cost: 1,
        max_rank: 2,
        prerequisites: vec![],
        modifiers: BTreeMap::from([("harvest_bonus".into(), 0.15)]),
    });
    tree.add_node(SkillNodeSpec {
        id: "metallurgy".into(),
        name: "Advanced Metallurgy".into(),
        cost: 1,
        max_rank: 1,
        prerequisites: vec!["gathering".into()],
        modifiers: BTreeMap::from([("craft_speed".into(), 0.25)]),
    });

    // Prerequisite check prevents unlocking metallurgy first
    assert!(tree.unlock_skill("metallurgy", &mut prog).is_err());
    assert_eq!(tree.unlock_skill("gathering", &mut prog)?, 1);
    assert_eq!(tree.unlock_skill("metallurgy", &mut prog)?, 1);
    assert_eq!(prog.skill_points, 0);
    assert!((tree.total_modifier("craft_speed") - 0.25).abs() < 0.001);

    // Economy dynamic supply/demand pricing
    let mut market = EconomyMarket::new("central_exchange", 0.05);
    market.register_commodity(MarketCommodity {
        item_id: "copper_wire".into(),
        base_price: 20.0,
        stock: 50,
        target_stock: 50,
        elasticity: 0.8,
        min_price: 5.0,
        max_price: 80.0,
    });
    let initial_price = market.current_price("copper_wire")?;
    assert!((initial_price - 20.0).abs() < 0.01);

    let buy_cost = market.buy("copper_wire", 20)?;
    assert!(buy_cost > 0.0);
    let scarce_price = market.current_price("copper_wire")?;
    assert!(scarce_price > initial_price);

    let sell_payout = market.sell("copper_wire", 40)?;
    assert!(sell_payout > 0.0);
    let surplus_price = market.current_price("copper_wire")?;
    assert!(surplus_price < initial_price);

    // Electricity PowerGrid connectivity
    let gen_id = EntityUuid::from_seed_and_index(1, 1);
    let relay_id = EntityUuid::from_seed_and_index(1, 2);
    let lamp_id = EntityUuid::from_seed_and_index(1, 3);
    let heater_id = EntityUuid::from_seed_and_index(1, 4);

    let mut grid = PowerGrid::new();
    grid.add_node(PowerNode::generator(gen_id, 100.0));
    grid.add_node(PowerNode::relay(relay_id));
    grid.add_node(PowerNode::consumer(lamp_id, 60.0));
    grid.add_node(PowerNode::consumer(heater_id, 80.0));

    grid.connect(gen_id, relay_id)?;
    grid.connect(relay_id, lamp_id)?;
    let report_ok = grid.evaluate();
    assert_eq!(report_ok.powered_consumers, 1);
    assert_eq!(report_ok.unpowered_consumers, 1);
    assert!(grid.nodes.get(&lamp_id).is_some_and(|n| n.powered));
    assert!(grid.nodes.get(&heater_id).is_some_and(|n| !n.powered));

    // Connecting heater overloads the 100W generator (60 + 80 = 140W > 100W)
    grid.connect(relay_id, heater_id)?;
    let report_overload = grid.evaluate();
    assert_eq!(report_overload.powered_consumers, 0);
    assert_eq!(report_overload.unpowered_consumers, 2);

    // Disconnecting heater restores power to lamp
    grid.disconnect(relay_id, heater_id)?;
    let report_restored = grid.evaluate();
    assert_eq!(report_restored.powered_consumers, 1);
    assert!(grid.nodes.get(&lamp_id).is_some_and(|n| n.powered));

    Ok(())
}

#[test]
fn remaining_gameplay_modules_smoke_coverage() -> Result<(), Box<dyn Error>> {
    // Combat & Weapons
    let mut rifle = WeaponSpec {
        id: "carbine".into(),
        name: "Utility Carbine".into(),
        base_damage: 40.0,
        damage_type: DamageType::Physical,
        range: 100.0,
        fire_rate_rps: 5.0,
        magazine_size: 10,
        ammo_in_mag: 2,
        armor_penetration: 0.2,
    };
    let mut target = CombatTarget {
        entity: EntityUuid::new(),
        health: 50.0,
        max_health: 100.0,
        armor: 25.0,
        resistances: BTreeMap::new(),
        alive: true,
    };
    let dmg = CombatResolver::fire_weapon(&mut rifle, &mut target, 25.0, 1.0)?;
    assert!(dmg.mitigated_damage > 0.0);
    assert_eq!(rifle.ammo_in_mag, 1);

    // Building & Destruction
    let mut builder_inv = InventoryComponent::new(4, 100.0);
    builder_inv.add_item(ItemStack::new("timber", 10, 1.0))?;
    let bp = BuildingBlueprint {
        id: "watch_post".into(),
        name: "Watch Post".into(),
        category: "Structure".into(),
        size: [4.0, 3.0, 4.0],
        max_health: 120.0,
        cost: vec![IngredientSpec {
            item_id: "timber".into(),
            quantity: 5,
        }],
        snaps_to_grid: true,
        grid_size: 2.0,
        part_tags: vec!["wall_n".into(), "roof".into()],
    };
    let mut placed = place_building(&bp, [3.2, 0.0, 5.4], 0.0, &mut builder_inv)?;
    assert!((placed.position[0] - 4.0).abs() < 0.01);
    let first_part = placed.parts.keys().next().copied();
    let dest = apply_structural_damage(&mut placed, first_part, 150.0, [4.0, 1.0, 6.0])?;
    assert!(dest.destroyed_completely);
    let mut bus = EventBus::new(16);
    emit_destruction_event(&mut bus, &dest, 1);
    assert_eq!(bus.pending_count(), 1);

    // Vehicles & Interaction
    let driver = EntityUuid::new();
    let mut vehicle = VehicleState {
        id: EntityUuid::new(),
        model_id: "rover".into(),
        speed_mps: 0.0,
        max_speed_mps: 20.0,
        fuel: 10.0,
        max_fuel: 50.0,
        fuel_burn_per_sec: 1.0,
        health: 100.0,
        max_health: 100.0,
        driver: None,
        passengers: vec![],
        seat_capacity: 2,
    };
    vehicle.mount(driver)?;
    let dist = vehicle.step(1.0, 2.0)?;
    assert!(dist > 0.0);
    assert!((vehicle.fuel - 8.0).abs() < 0.01);
    vehicle.dismount(driver)?;

    let mut door_switch = Interactable {
        id: EntityUuid::new(),
        prompt_key: "ui.toggle_gate".into(),
        range: 3.0,
        cooldown_secs: 1.5,
        cooldown_remaining: 0.0,
        single_use: false,
        used: false,
        action_tag: "gate.toggle".into(),
    };
    assert_eq!(door_switch.interact(1.5)?, "gate.toggle");
    assert!(door_switch.interact(1.5).is_err());
    door_switch.tick_cooldown(2.0);
    assert_eq!(door_switch.interact(1.5)?, "gate.toggle");

    // Quests & Dialogue
    let mut quests = QuestLog::default();
    quests.accept_quest(QuestEntry {
        id: "q_supply".into(),
        title: "Gather Timber".into(),
        status: QuestStatus::Active,
        objectives: vec![QuestObjective {
            id: "obj_wood".into(),
            description: "Collect logs".into(),
            required_count: 5,
            current_count: 0,
        }],
        reward_xp: 50,
        reward_items: vec![],
    })?;
    assert!(quests.advance_objective("q_supply", "obj_wood", 5)?);
    assert_eq!(
        quests.quests.get("q_supply").map(|q| q.status),
        Some(QuestStatus::Completed)
    );

    let dialogue = DialogueGraph {
        id: "intro".into(),
        start_node: "n1".into(),
        nodes: BTreeMap::from([(
            "n1".into(),
            DialogueNode {
                id: "n1".into(),
                speaker_key: "npc.quartermaster".into(),
                line_key: "dlg.welcome".into(),
                choices: vec![DialogueChoice {
                    text_key: "dlg.accept".into(),
                    next_node: None,
                    required_flag: Some("met_leader".into()),
                }],
                set_flag: Some("met_leader".into()),
            },
        )]),
    };
    let mut flags = BTreeSet::new();
    assert_eq!(dialogue.advance("n1", 0, &mut flags)?, None);
    assert!(flags.contains("met_leader"));

    // Survival, StatusEffects, Loot, Farming, Reputation
    let mut stats = SurvivalStats::default();
    stats.tick(10.0, true, 5.0);
    assert!(stats.hunger < 100.0);
    assert!(stats.stamina < 100.0);
    stats.consume(5.0, 5.0);

    let mut effects = StatusEffectSet::default();
    effects.apply(StatusEffect {
        id: "regen".into(),
        name: "Regeneration".into(),
        remaining_secs: 5.0,
        stacks: 2,
        max_stacks: 3,
        stat_deltas: BTreeMap::from([("hp_per_sec".into(), 2.5)]),
    });
    assert!((effects.total_modifier("hp_per_sec") - 5.0).abs() < 0.001);
    assert_eq!(effects.tick(6.0), vec!["regen".to_string()]);

    let table = LootTable {
        id: "crate_common".into(),
        entries: vec![LootEntry {
            item_id: "bolts".into(),
            weight: 10,
            min_qty: 2,
            max_qty: 4,
            unit_weight: 0.1,
        }],
        rolls_min: 2,
        rolls_max: 2,
    };
    let mut rng = DeterministicRng::from_seed(42);
    let loot = table.roll(&mut rng)?;
    assert_eq!(loot.len(), 2);

    let mut plot = CropPlot::new(EntityUuid::new());
    plot.plant("wheat", "grain", 3, 10.0)?;
    plot.water(0.5);
    plot.tick(12.0);
    assert_eq!(plot.stage, CropStage::Mature);
    let harvested = plot.harvest()?;
    assert_eq!(harvested.quantity, 3);

    let mut rep = ReputationLedger::default();
    let faction = FactionId::new();
    rep.adjust(driver, faction, 550);
    assert_eq!(rep.standing(driver, faction), ReputationStanding::Allied);

    Ok(())
}

#[test]
fn runtime_ui_canvas_layout_bindings_and_localization() -> Result<(), Box<dyn Error>> {
    let mut canvas = RuntimeUiCanvas::new("hud", "en");
    canvas.set_translation("en", "hud.health_label", "Health: {player_hp}");
    canvas.set_translation("sv", "hud.health_label", "Halsa: {player_hp}");

    let mut root_panel = RuntimeUiWidget::new("root_panel", RuntimeUiWidgetKind::Panel);
    root_panel.anchor = UiAnchor::stretch();
    root_panel.offset = UiRect {
        x: 10.0,
        y: 10.0,
        width: 0.0,
        height: 0.0,
    };
    canvas.add_widget(None, root_panel)?;

    let mut hp_text = RuntimeUiWidget::new("hp_text", RuntimeUiWidgetKind::Text);
    hp_text.anchor = UiAnchor::top_right();
    hp_text.offset = UiRect {
        x: -160.0,
        y: 20.0,
        width: 140.0,
        height: 32.0,
    };
    hp_text.text_key = Some("hud.health_label".into());
    hp_text.bindings.push(UiDataBinding {
        property: "text".into(),
        source_key: "player_hp".into(),
        format: None,
    });
    canvas.add_widget(Some("root_panel"), hp_text)?;

    let mut minimap = RuntimeUiWidget::new("minimap", RuntimeUiWidgetKind::Minimap);
    minimap.anchor = UiAnchor::bottom_center();
    canvas.add_widget(Some("root_panel"), minimap)?;

    canvas.compute_layout(1280.0, 720.0);
    let panel_rect = canvas
        .widgets
        .get("root_panel")
        .ok_or("root_panel missing")?
        .computed_rect;
    assert!((panel_rect.width - 1260.0).abs() < 0.01);
    assert!((panel_rect.height - 700.0).abs() < 0.01);

    let hp_rect = canvas
        .widgets
        .get("hp_text")
        .ok_or("hp_text missing")?
        .computed_rect;
    assert!((hp_rect.x - 1110.0).abs() < 0.01);

    canvas.set_binding_value("player_hp", "85 / 100");
    assert_eq!(canvas.resolve_widget_text("hp_text")?, "Health: 85 / 100");

    canvas.set_locale("sv");
    assert_eq!(canvas.resolve_widget_text("hp_text")?, "Halsa: 85 / 100");

    Ok(())
}

#[test]
fn network_session_interest_filtering_and_authority() -> Result<(), Box<dyn Error>> {
    let mut server = NetworkSession::new(NetRole::DedicatedServer);
    let mut client_session = NetworkSession::new(NetRole::Client);

    let player_entity = EntityUuid::new();
    let other_entity = EntityUuid::new();

    // Client 1 watches chunk (0, 0) radius 1; Client 2 watches chunk (10, 10) radius 1.
    server.register_client(1, InterestArea::new(ChunkCoord::new(0, 0), 1))?;
    server.register_client(2, InterestArea::new(ChunkCoord::new(10, 10), 1))?;
    server.grant_ownership(1, player_entity)?;

    // Client cannot publish authoritative updates directly.
    assert!(
        client_session
            .publish_authoritative_update(
                player_entity,
                ChunkCoord::new(0, 0),
                "aurex.transform",
                serde_json::json!({"x": 1.0})
            )
            .is_err()
    );

    // Client queues an action for player_entity and an unauthorized action for other_entity.
    client_session.submit_client_action(ClientAction {
        client_id: 1,
        entity_id: player_entity,
        chunk: ChunkCoord::new(1, 0),
        component_type: "aurex.transform".into(),
        payload: serde_json::json!({"x": 66.0, "y": 0.0, "z": 12.0}),
    })?;
    client_session.submit_client_action(ClientAction {
        client_id: 1,
        entity_id: other_entity,
        chunk: ChunkCoord::new(1, 0),
        component_type: "aurex.transform".into(),
        payload: serde_json::json!({"x": 99.0}),
    })?;

    let results = client_session.pump_loopback_to_server(&mut server);
    assert_eq!(results.len(), 2);
    // First action accepted and delivered only to Client 1 (within radius 1 of (0,0)).
    assert_eq!(results.first().and_then(|r| r.as_ref().ok()), Some(&1));
    // Second action rejected by server-authoritative ownership check.
    assert!(results.get(1).is_some_and(Result::is_err));

    let c1_packets = server.drain_client_inbox(1)?;
    let c2_packets = server.drain_client_inbox(2)?;
    assert_eq!(c1_packets.len(), 1);
    assert_eq!(c2_packets.len(), 0);
    assert_eq!(c1_packets.first().map(|p| p.entity_id), Some(player_entity));

    // Update inside Client 2's interest area delivers only to Client 2.
    let delivered = server.publish_authoritative_update(
        other_entity,
        ChunkCoord::new(10, 11),
        "aurex.health",
        serde_json::json!({"hp": 75}),
    )?;
    assert_eq!(delivered, 1);
    assert_eq!(server.drain_client_inbox(1)?.len(), 0);
    assert_eq!(server.drain_client_inbox(2)?.len(), 1);

    Ok(())
}
