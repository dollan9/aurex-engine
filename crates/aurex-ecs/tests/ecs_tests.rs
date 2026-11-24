#![forbid(unsafe_code)]

use aurex_core::ComponentTypeId;
use aurex_ecs::{
    AurexWorld, ComponentDescriptor, FieldDescriptor, PropertyKind, PropertyValue, Transform3D,
};

#[test]
fn ecs_register_custom_component_and_reflect_properties() {
    let mut world = AurexWorld::new();
    let custom_desc = ComponentDescriptor {
        type_id: ComponentTypeId::new("game.portal_emitter"),
        display_name: "Portal Emitter".to_string(),
        category: "Custom".to_string(),
        description: "Test custom mechanic created without touching engine core.".to_string(),
        fields: vec![
            FieldDescriptor {
                name: "channel".to_string(),
                display_name: "Channel".to_string(),
                kind: PropertyKind::Int,
                default_value: PropertyValue::Int(1),
                tooltip: "Portal link frequency.".to_string(),
                min: Some(0.0),
                max: Some(999.0),
                read_only: false,
            },
            FieldDescriptor {
                name: "active".to_string(),
                display_name: "Active".to_string(),
                kind: PropertyKind::Bool,
                default_value: PropertyValue::Bool(true),
                tooltip: "Portal active state.".to_string(),
                min: None,
                max: None,
                read_only: false,
            },
        ],
        is_user_defined: true,
    };

    assert!(world.registry.register(custom_desc).is_ok());

    let id = world.spawn_named("TestPortal", Transform3D::from_translation(1.0, 2.0, 3.0));
    assert!(world.add_component(id, "game.portal_emitter").is_ok());
    assert!(
        world
            .set_property(id, "game.portal_emitter", "channel", PropertyValue::Int(42))
            .is_ok()
    );
    // Wrong type must fail validation cleanly without panicking.
    assert!(
        world
            .set_property(
                id,
                "game.portal_emitter",
                "channel",
                PropertyValue::Bool(false)
            )
            .is_err()
    );
}
