use crate::{
    importer,
    items::Pickup,
    level::{Block, Player},
    massacre,
};
use glam::Vec3;
use std::{collections::HashMap, error::Error, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Area {
    ServiceCorridor,
    Basement,
    Corridor,
}

impl Area {
    pub fn name(self) -> &'static str {
        match self {
            Self::ServiceCorridor => "ServiceCorridor",
            Self::Basement => "Basement",
            Self::Corridor => "Corridor",
        }
    }

    pub fn doors(self) -> [Door; 2] {
        use Area::*;
        let (x, y, near, far, previous, next) = match self {
            ServiceCorridor => (0., 0., 5.86, -17.86, Corridor, Basement),
            Basement => (0., 0., 3.135, -11.52, ServiceCorridor, Corridor),
            Corridor => (2., 1., 5.75, -9.69, Basement, ServiceCorridor),
        };
        [
            Door {
                from: self,
                to: previous,
                feet: Vec3::new(x, y, near),
                inward: Vec3::NEG_Z,
            },
            Door {
                from: self,
                to: next,
                feet: Vec3::new(x, y, far),
                inward: Vec3::Z,
            },
        ]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub from: Area,
    pub to: Area,
    pub feet: Vec3,
    pub inward: Vec3,
}

// An empty saved list means all supplies in that room were taken.
pub type RoomItems = HashMap<Area, Vec<Pickup>>;

#[derive(Clone, Copy)]
pub enum Interaction {
    Pickup(usize),
    Door(Door),
}

impl Interaction {
    pub fn target(player: &Player, doors: &[Door]) -> Option<Self> {
        if let Some(id) = player.nearby() {
            return Some(Self::Pickup(id));
        }
        doors
            .iter()
            .copied()
            .find(|door| door.in_reach(player))
            .map(Self::Door)
    }
}

impl Door {
    pub fn in_reach(self, player: &Player) -> bool {
        let offset = player.eye() - self.feet;
        let depth = offset.dot(self.inward);
        let aim = player.aim();
        let facing = -aim.dot(self.inward);
        if !(0. ..=2.).contains(&depth) || facing < 0.53 || offset.x.abs() > 1.15 {
            return false;
        }
        let distance = depth / facing;
        let hit = offset + aim * distance;
        // Stop just short of the door's own solid backing.
        let front = player.eye() + aim * ((depth - 0.14).max(0.) / facing);
        hit.x.abs() < 0.86 && (0. ..=2.3).contains(&hit.y) && player.clear_path(player.eye(), front)
    }

    pub fn enter(
        self,
        player: &mut Player,
        items: &mut RoomItems,
    ) -> Result<Scene, Box<dyn Error>> {
        let mut scene = Scene::load(Some(Path::new(self.to.name())))?;
        let exit = scene
            .doors
            .iter()
            .find(|other| other.to == self.from)
            .ok_or("Missing return door")?;
        scene
            .player
            .arrive(exit.feet + exit.inward * 1.4, exit.inward, player);
        // Change ownership only after the level and the return door are valid.
        scene.player.inventory = std::mem::take(&mut player.inventory);
        items.insert(self.from, std::mem::take(&mut player.pickups));
        if let Some(saved) = items.remove(&self.to) {
            scene.player.pickups = saved;
        }
        Ok(scene)
    }
}

pub struct Scene {
    pub world: hecs::World,
    pub player: Player,
    pub doors: Vec<Door>,
}

impl Scene {
    pub fn load(path: Option<&Path>) -> Result<Self, Box<dyn Error>> {
        let (mut world, area) = match path {
            None => (massacre::corridor(), Some(Area::ServiceCorridor)),
            Some(path) if path == Path::new("ServiceCorridor") => {
                (massacre::corridor(), Some(Area::ServiceCorridor))
            }
            Some(path) => {
                let path = massacre::scene_path(path);
                let world =
                    importer::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                // Only attach fixed entrances to the shipped levels.
                let absolute = path.canonicalize()?;
                let area = [Area::Basement, Area::Corridor].into_iter().find(|a| {
                    let known = massacre::scene_path(Path::new(a.name()));
                    known.canonicalize().is_ok_and(|p| p == absolute)
                });
                (world, area)
            }
        };
        let doors = area.map(|area| area.doors().to_vec()).unwrap_or_default();
        for door in &doors {
            // Solid backing behind the detailed leaves, including scenes with collision proxies.
            world.spawn((Block {
                center: door.feet + Vec3::Y * 1.1 - door.inward * 0.02,
                half: Vec3::new(0.91, 1.1, 0.06),
                color: [0.038, 0.035, 0.033],
            },));
        }
        let player = Player::new(&world)?;
        Ok(Self {
            world,
            player,
            doors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_blocks_door_interaction() {
        let door = Area::ServiceCorridor.doors()[1];
        let mut world = hecs::World::new();
        world.spawn((crate::level::Spawn {
            feet: door.feet + door.inward * 1.5,
            yaw: 0.,
        },));
        world.spawn((Block {
            center: door.feet + Vec3::Y + door.inward * 0.8,
            half: Vec3::new(1., 1., 0.1),
            color: [0.; 3],
        },));
        let player = Player::new(&world).unwrap();
        assert!(Interaction::target(&player, &[door]).is_none());
    }

    #[test]
    fn looking_at_a_door_or_a_dropped_item_selects_the_matching_action() {
        use crate::items::Item;
        let mut scene = Scene::load(None).unwrap();
        let player = &mut scene.player;
        player.yaw = std::f32::consts::PI;
        player.drop_item(0).unwrap();
        while player.inventory.insert(Item::EnergyDrink) {}
        assert!(matches!(
            Interaction::target(player, &scene.doors),
            Some(Interaction::Door(_))
        ));
        let id = player.look_at_closest_pickup();
        assert!(
            matches!(Interaction::target(player, &scene.doors), Some(Interaction::Pickup(index)) if index == id)
        );
        assert!(player.collect(id).is_err());
        player.pitch = 0.;
        assert!(matches!(
            Interaction::target(player, &scene.doors),
            Some(Interaction::Door(_))
        ));
    }

    #[test]
    fn backpack_travels_but_dropped_items_stay_in_their_room() {
        use crate::items::Item;

        let mut rooms = RoomItems::default();
        let mut start = Scene::load(None).unwrap().player;
        let forward = start.forward();
        for _ in 0..90 {
            start.step(forward, false, 1. / 60.);
        }
        let count = start.pickups.len();
        let id = start.look_at_closest_pickup();
        assert_eq!(start.collect(id), Ok(Item::EnergyDrink));
        let can = start.inventory.slot(1).unwrap();
        start.inventory.bind(can, 4);
        start
            .use_item(start.inventory.flashlight().unwrap())
            .unwrap();
        let door = Area::ServiceCorridor.doors()[1];
        let mut basement = door.enter(&mut start, &mut rooms).unwrap().player;
        assert_eq!(basement.inventory.slot(4), Some(can));
        assert!(!basement.inventory.light_on());
        let lamp = basement.inventory.flashlight().unwrap();
        basement.drop_item(lamp).unwrap();
        let id = basement.look_at_closest_pickup();
        let dropped = basement.pickups[id];
        let exit = Area::Basement.doors()[0];
        let mut back = exit.enter(&mut basement, &mut rooms).unwrap().player;
        assert_eq!(back.pickups.len(), count - 1);
        assert!(back.inventory.flashlight().is_none());
        assert_eq!(back.inventory.slot(4), Some(0));
        let mut again = door.enter(&mut back, &mut rooms).unwrap().player;
        assert!(again.pickups.contains(&dropped));
        let id = again.look_at_closest_pickup();
        assert_eq!(again.collect(id), Ok(Item::Flashlight { on: false }));
        assert!(!again.inventory.light_on());
    }

    #[test]
    fn walk_to_every_exit_and_back() {
        for area in [Area::ServiceCorridor, Area::Basement, Area::Corridor] {
            for door in area.doors() {
                let mut source = Scene::load(Some(Path::new(area.name()))).unwrap();
                let player = &mut source.player;
                let mut rooms = RoomItems::default();
                let exit = door.to.doors().into_iter().find(|d| d.to == area).unwrap();
                let mut next = door.enter(player, &mut rooms).unwrap();
                assert!(next.player.forward().abs_diff_eq(exit.inward, 0.001));
                assert!(!exit.in_reach(&next.player));
                next.player.yaw += std::f32::consts::PI;
                assert!(exit.in_reach(&next.player));
                for _ in 0..35 {
                    next.player.step(-exit.inward, false, 1. / 60.);
                }
                assert!(
                    exit.in_reach(&next.player),
                    "{exit:?} {:?}",
                    next.player.eye()
                );
                let back = exit.enter(&mut next.player, &mut rooms).unwrap();
                assert!(back.player.forward().abs_diff_eq(door.inward, 0.001));
                assert!(back
                    .player
                    .eye()
                    .abs_diff_eq(door.feet + door.inward * 1.4 + Vec3::Y * 1.56, 0.01));
            }
        }
    }
}
