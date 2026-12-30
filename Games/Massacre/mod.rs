use std::path::{Path, PathBuf};

#[path = "Scenes/ServiceCorridor/ServiceCorridor.rs"]
mod service_corridor;
#[path = "Audio/Ventilation/Ventilation.rs"]
mod ventilation;

pub use service_corridor::corridor;
pub use ventilation::ventilation;

pub fn scene_path(name: &Path) -> PathBuf {
    if name.extension().is_some() || name.components().count() != 1 {
        return name.to_owned();
    }
    let base = Path::new("Games/Massacre/Scenes").join(name).join(name);
    let binary = base.with_extension("glb");
    if binary.is_file() {
        binary
    } else {
        base.with_extension("gltf")
    }
}

#[test]
fn supplies_are_reachable_in_both_corridors() {
    let imported =
        crate::importer::load(Path::new("Games/Massacre/Scenes/Corridor/Corridor.gltf")).unwrap();
    for scene in [corridor(), imported] {
        let mut player = crate::level::Player::new(&scene).unwrap();
        assert!(player.nearby().is_none());
        let forward = player.forward();
        for _ in 0..90 {
            player.step(forward, false, 1. / 60.);
        }
        let id = player.look_at_closest_pickup();
        assert_eq!(player.collect(id), Ok(crate::items::Item::EnergyDrink));
        assert!(player.nearby().is_none());
        let can = player.inventory.slot(1).unwrap();
        assert_eq!(player.drop_item(can), Ok(crate::items::Item::EnergyDrink));
        assert_eq!(player.inventory.slot(1), None);
        let id = player.look_at_closest_pickup();
        assert_eq!(player.collect(id), Ok(crate::items::Item::EnergyDrink));
        assert!(player.nearby().is_none());
    }
}

#[test]
fn walk_imported_hall_from_nested_spawn_to_end_wall() {
    use glam::Vec3;
    let world =
        crate::importer::load(Path::new("Games/Massacre/Scenes/Corridor/Corridor.gltf")).unwrap();
    let mut player = crate::level::Player::new(&world).unwrap();
    assert!(player.eye().abs_diff_eq(Vec3::new(2., 2.56, 4.), 0.001));
    let forward = player.forward();
    for _ in 0..320 {
        player.step(forward, false, 1. / 60.);
    }
    let eye = player.eye();
    assert!((2.5..2.6).contains(&eye.y), "{eye:?}");
    assert!((eye.z - (-9.8 + 0.3)).abs() < 0.15, "{eye:?}");
}

#[test]
fn basement_has_colored_materials_lights_and_a_walkable_pump_room() {
    use crate::level::{CollisionMesh, Player, PointLight, StaticMesh};
    use glam::Vec3;
    let world = crate::importer::load(&scene_path(Path::new("Basement"))).unwrap();
    assert!(world.query::<&CollisionMesh>().iter().next().is_some());
    assert!(world.query::<&PointLight>().iter().next().is_some());
    for (_, part) in world.query::<&StaticMesh>().iter() {
        assert_ne!(part.color, [1.; 3], "Missing Basement material");
    }
    let mut player = Player::new(&world).unwrap();
    for (direction, steps, x, z) in [
        (Vec3::NEG_Z, 103, 0., -2.68),
        (Vec3::X, 56, 3., -2.68),
        (Vec3::NEG_Z, 81, 3., -7.),
        (Vec3::NEG_X, 56, 0., -7.),
        (Vec3::NEG_Z, 120, 0., -11.2),
    ] {
        for _ in 0..steps {
            player.step(direction, false, 1. / 60.);
        }
        let eye = player.eye();
        assert!(eye.abs_diff_eq(Vec3::new(x, 1.56, z), 0.15), "{eye:?}");
    }
}
