#![forbid(unsafe_code)]

use aurex_world::{AtmosphereSystem, DungeonGenerator, Spline3D, SplineSystem, WeatherKind};

#[test]
fn spline3d_dungeon_generator_and_atmosphere_work() {
    let mut splines = SplineSystem::default();
    let rail = Spline3D::new(
        "camera_rail",
        vec![
            [0.0, 0.0, 0.0],
            [10.0, 2.0, 0.0],
            [20.0, 2.0, 10.0],
            [30.0, 0.0, 10.0],
        ],
        false,
    );
    assert!(rail.arc_length(32) > 25.0);
    let mid = rail.sample_position(0.5);
    assert!(mid[0] > 5.0 && mid[0] < 25.0);
    let tan = rail.sample_tangent(0.5);
    let tan_len = (tan[0] * tan[0] + tan[1] * tan[1] + tan[2] * tan[2]).sqrt();
    assert!((tan_len - 1.0).abs() < 0.02);
    splines.insert(rail);
    assert!(splines.get("camera_rail").is_some());

    let layout_a = DungeonGenerator::generate(42, 6, [64, 64]);
    let layout_b = DungeonGenerator::generate(42, 6, [64, 64]);
    assert_eq!(layout_a, layout_b);
    assert_eq!(layout_a.rooms.len(), 6);
    assert_eq!(layout_a.corridors.len(), 5);
    assert!(!layout_a.doors.is_empty());

    let mut atmo = AtmosphereSystem::default();
    let noon_intensity = atmo.ambient_intensity();
    atmo.advance(600.0); // +12h -> midnight
    let midnight_intensity = atmo.ambient_intensity();
    assert!(noon_intensity > midnight_intensity);
    atmo.weather = WeatherKind::Storm;
    assert!(atmo.ambient_intensity() <= midnight_intensity);
}
