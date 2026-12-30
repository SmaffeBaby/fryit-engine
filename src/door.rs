use crate::{
    importer,
    items::Pickup,
    level::{Block, Player},
    massacre,
};
use glam::Vec3;
use std::{collections::HashMap, error::Error, path::Path};

use crate::engine::Project;

#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub from: usize,
    pub basement: bool,
    pub to: usize,
    pub feet: Vec3,
    pub inward: Vec3,
}

// An empty saved list means all supplies in that room were taken.
pub type RoomItems = HashMap<usize, Vec<Pickup>>;

impl Door {
    pub fn in_reach(self, player: &Player) -> bool {
        let offset = player.eye() - self.feet;
        let depth = offset.dot(self.inward);
        let aim = player.forward() * player.pitch.cos() + Vec3::Y * player.pitch.sin();
        let facing = -aim.dot(self.inward);
        if !(0. ..=2.).contains(&depth) || facing < 0.53 || offset.x.abs() > 1.15 {
            return false;
        }
        let hit = offset + aim * (depth / facing);
        hit.x.abs() < 0.86 && (0. ..=2.3).contains(&hit.y)
    }

    pub fn enter(
        self,
        project: &Project,
        player: &mut Player,
        items: &mut RoomItems,
    ) -> Result<Scene, Box<dyn Error>> {
        let mut scene = Scene::room(project, self.to)?;
        let (feet, inward) = scene
            .doors
            .iter()
            .find(|other| other.to == self.from)
            .map(|exit| (exit.feet + exit.inward * 1.4, exit.inward))
            .unwrap_or_else(|| (project.rooms[self.to].spawn.into(), scene.player.forward()));
        scene.player.arrive(feet, inward, player);
        scene.player.inventory = std::mem::take(&mut player.inventory);
        items.insert(self.from, std::mem::take(&mut player.pickups));
        if let Some(saved) = items.remove(&self.to) {
            scene.player.pickups = saved;
        }
        Ok(scene)
    }
}

pub struct Scene {
    pub area: Option<usize>,
    pub world: hecs::World,
    pub player: Player,
    pub doors: Vec<Door>,
}

impl Scene {
    pub fn load(project: &Project, path: Option<&Path>) -> Result<Self, Box<dyn Error>> {
        let Some(path) = path else {
            return Self::room(project, project.start);
        };
        let file = massacre::scene_path(path);
        let absolute = file.canonicalize().ok();
        if let Some(area) = project.rooms.iter().position(|room| {
            path == Path::new(&room.name)
                || path == Path::new(&room.scene)
                || absolute.as_ref().is_some_and(|p| {
                    massacre::scene_path(Path::new(&room.scene))
                        .canonicalize()
                        .as_ref()
                        .ok()
                        == Some(p)
                })
        }) {
            return Self::room(project, area);
        }
        let world = importer::load(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(Self {
            area: None,
            player: Player::new(&world)?,
            world,
            doors: vec![],
        })
    }

    pub fn room(project: &Project, area: usize) -> Result<Self, Box<dyn Error>> {
        let room = &project.rooms[area];
        let mut world = if room.scene == "ServiceCorridor" {
            massacre::corridor()
        } else {
            importer::load(&massacre::scene_path(Path::new(&room.scene)))?
        };
        let doors = project.doors(area);
        for door in &doors {
            // Solid backing behind the detailed leaves, including scenes with collision proxies.
            world.spawn((Block {
                center: door.feet + Vec3::Y * 1.1 - door.inward * 0.02,
                half: Vec3::new(0.91, 1.1, 0.06),
                color: [0.038, 0.035, 0.033],
            },));
        }
        {
            let mut spawns = world.query::<&mut crate::level::Spawn>();
            let (_, spawn) = spawns.iter().next().ok_or("Missing spawn")?;
            spawn.feet = room.spawn.into();
            spawn.yaw = room.yaw.to_radians();
        }
        let mut player = Player::new(&world)?;
        player.inventory = crate::inventory::Inventory::starting(project.flashlight);
        player.pickups = room
            .objects
            .iter()
            .map(|o| Pickup {
                item: o.item,
                position: o.position.into(),
            })
            .collect();
        Ok(Self {
            area: Some(area),
            world,
            player,
            doors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Project {
        use crate::engine::project::{Exit, Object, Room};
        let mut rooms = vec![];
        for (i, (name, x, y, near, far)) in [
            ("ServiceCorridor", 0., 0., 5.86, -17.86),
            ("Basement", 0., 0., 3.135, -11.52),
            ("Corridor", 2., 1., 5.75, -9.69),
        ]
        .into_iter()
        .enumerate()
        {
            rooms.push(Room {
                name: name.into(),
                scene: name.into(),
                floor: 0,
                spawn: [x, y, near - 1.86],
                yaw: 0.,
                doors: [
                    Exit {
                        feet: [x, y, near],
                        target: Some((i + 2) % 3),
                    },
                    Exit {
                        feet: [x, y, far],
                        target: Some((i + 1) % 3),
                    },
                ],
                objects: vec![],
            });
        }
        rooms[0].objects.push(Object {
            item: crate::items::Item::EnergyDrink,
            position: [1.35, 1.1, -1.],
        });
        Project {
            revision: 0,
            rooms,
            start: 0,
            flashlight: Some(true),
            story: vec![],
            first: 0,
        }
    }

    #[test]
    fn backpack_travels_but_dropped_items_stay_in_their_room() {
        use crate::items::Item;

        let mut rooms = RoomItems::default();
        let project = fixture();
        let mut start = Scene::room(&project, 0).unwrap().player;
        let forward = start.forward();
        for _ in 0..90 {
            start.step(forward, false, 1. / 60.);
        }
        let count = start.pickups.len();
        assert_eq!(start.collect(), Ok(Item::EnergyDrink));
        let can = start.inventory.slot(1).unwrap();
        start.inventory.bind(can, 4);
        start
            .use_item(start.inventory.flashlight().unwrap())
            .unwrap();
        let door = project.doors(0)[1];
        let mut basement = door.enter(&project, &mut start, &mut rooms).unwrap().player;
        assert_eq!(basement.inventory.slot(4), Some(can));
        assert!(!basement.inventory.light_on());
        let lamp = basement.inventory.flashlight().unwrap();
        basement.drop_item(lamp).unwrap();
        let dropped = basement.pickups[basement.nearby().unwrap()];
        let exit = project.doors(1)[0];
        let mut back = exit
            .enter(&project, &mut basement, &mut rooms)
            .unwrap()
            .player;
        assert_eq!(back.pickups.len(), count - 1);
        assert!(back.inventory.flashlight().is_none());
        assert_eq!(back.inventory.slot(4), Some(0));
        let mut again = door.enter(&project, &mut back, &mut rooms).unwrap().player;
        assert!(again.pickups.contains(&dropped));
        assert_eq!(again.collect(), Ok(Item::Flashlight { on: false }));
        assert!(!again.inventory.light_on());
    }

    #[test]
    fn one_way_door_uses_the_configured_spawn() {
        let mut project = fixture();
        project.rooms[1].doors[0].target = None;
        project.rooms[1].spawn = [0., 0., 1.];
        project.rooms[1].yaw = 90.;
        let mut start = Scene::room(&project, 0).unwrap();
        let mut items = RoomItems::default();
        let next = start.doors[1]
            .enter(&project, &mut start.player, &mut items)
            .unwrap();
        assert_eq!(next.doors.len(), 1);
        assert!(next.player.eye().abs_diff_eq(Vec3::new(0., 1.56, 1.), 0.01));
        assert!(next.player.forward().abs_diff_eq(Vec3::X, 0.001));
    }

    #[test]
    fn walk_to_every_exit_and_back() {
        let project = fixture();
        for area in 0..project.rooms.len() {
            for door in project.doors(area) {
                let mut source = Scene::room(&project, area).unwrap();
                let player = &mut source.player;
                let mut rooms = RoomItems::default();
                let exit = project
                    .doors(door.to)
                    .into_iter()
                    .find(|d| d.to == area)
                    .unwrap();
                let mut next = door.enter(&project, player, &mut rooms).unwrap();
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
                let back = exit.enter(&project, &mut next.player, &mut rooms).unwrap();
                assert!(back.player.forward().abs_diff_eq(door.inward, 0.001));
                assert!(back
                    .player
                    .eye()
                    .abs_diff_eq(door.feet + door.inward * 1.4 + Vec3::Y * 1.56, 0.01));
            }
        }
    }
}
