use crate::{
    inventory::Inventory,
    items::{Item, Pickup},
};
use glam::Vec3;
use hecs::World;
use rapier3d::{control::KinematicCharacterController, prelude::*};

pub struct Block {
    pub center: Vec3,
    pub half: Vec3,
    pub color: [f32; 3],
}

pub struct PointLight {
    pub position: Vec3,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: Option<f32>,
}

pub struct CollisionMesh {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

pub struct StaticMesh {
    pub emission: [f32; 3],
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub color: [f32; 3],
}

#[derive(Default)]
pub struct Spawn {
    pub feet: Vec3,
    pub yaw: f32,
}

const WALK_SPEED: f32 = 3.2;
const SPRINT_SPEED: f32 = 5.6;
const SPRINT_SECONDS: f32 = 5.;
const RECOVERY_SECONDS: f32 = 8.;

pub struct Player {
    pub inventory: Inventory,
    pub pickups: Vec<Pickup>,
    position: Isometry<f32>,
    shape: Capsule,
    controller: KinematicCharacterController,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    queries: QueryPipeline,
    stamina: f32,
    recovery_delay: f32,
    exhausted: bool,
    pub yaw: f32,
    pub pitch: f32,
}

impl Player {
    pub fn new(scene: &World) -> Result<Self, Box<dyn std::error::Error>> {
        let mut colliders = ColliderSet::new();
        for (_, block) in scene.query::<&Block>().iter() {
            let h = block.half;
            colliders.insert(
                ColliderBuilder::cuboid(h.x, h.y, h.z)
                    .translation(block.center.to_array().into())
                    .build(),
            );
        }
        let mut add_mesh = |positions: &[Vec3],
                            triangles: &[[u32; 3]]|
         -> Result<(), Box<dyn std::error::Error>> {
            let points = positions.iter().map(|p| p.to_array().into()).collect();
            colliders.insert(ColliderBuilder::trimesh(points, triangles.to_vec())?.build());
            Ok(())
        };
        let mut proxies = scene.query::<&CollisionMesh>();
        if proxies.iter().next().is_some() {
            for (_, mesh) in proxies.iter() {
                add_mesh(&mesh.positions, &mesh.triangles)?;
            }
        } else {
            for (_, mesh) in scene.query::<&StaticMesh>().iter() {
                add_mesh(&mesh.positions, &mesh.triangles)?;
            }
        }
        let (feet, yaw) = scene
            .query::<&Spawn>()
            .iter()
            .next()
            .map(|(_, s)| (s.feet, s.yaw))
            .ok_or("Level requires a spawn point")?;
        let mut queries = QueryPipeline::new();
        queries.update(&colliders);
        Ok(Self {
            inventory: Inventory::default(),
            pickups: scene.query::<&Pickup>().iter().map(|(_, p)| *p).collect(),
            position: Isometry::translation(feet.x, feet.y + 0.91, feet.z),
            shape: Capsule::new_y(0.6, 0.3),
            controller: KinematicCharacterController::default(),
            bodies: RigidBodySet::new(),
            colliders,
            queries,
            stamina: 1.,
            recovery_delay: 0.,
            exhausted: false,
            yaw,
            pitch: 0.,
        })
    }

    pub fn arrive(&mut self, feet: Vec3, inward: Vec3, previous: &Player) {
        self.position = Isometry::translation(feet.x, feet.y + 0.91, feet.z);
        self.yaw = inward.x.atan2(-inward.z);
        self.pitch = 0.;
        self.stamina = previous.stamina;
        self.recovery_delay = previous.recovery_delay;
        self.exhausted = previous.exhausted;
    }

    pub fn eye(&self) -> Vec3 {
        let p = self.position.translation.vector;
        Vec3::new(p.x, p.y + 0.65, p.z)
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0., -self.yaw.cos())
    }

    pub fn stamina(&self) -> f32 {
        self.stamina
    }

    pub fn exhausted(&self) -> bool {
        self.exhausted
    }

    pub fn nearby(&self) -> Option<usize> {
        let reach_origin = self.eye() - Vec3::Y * 0.65;
        self.pickups
            .iter()
            .enumerate()
            .filter_map(|(id, pickup)| {
                let target = pickup.position + Vec3::Y * 0.06;
                let distance = target.distance(reach_origin);
                (distance <= 1.65 && self.clear_path(self.eye(), target)).then_some((id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    pub fn collect(&mut self) -> Result<Item, &'static str> {
        let id = self.nearby().ok_or("Рядом нет предметов")?;
        let item = self.pickups[id].item;
        if !self.inventory.insert(item) {
            return Err("В рюкзаке нет места");
        }
        self.pickups.swap_remove(id);
        Ok(item)
    }

    fn clear_path(&self, from: Vec3, to: Vec3) -> bool {
        let ray = Ray::new(from.to_array().into(), (to - from).to_array().into());
        self.queries
            .cast_ray(
                &self.bodies,
                &self.colliders,
                &ray,
                1.,
                true,
                QueryFilter::default(),
            )
            .is_none()
    }

    fn drop_position(&self) -> Option<Vec3> {
        let chest = self.eye() - Vec3::Y * 0.65;
        let forward = self.forward();
        let side = forward.cross(Vec3::Y);
        // Search from straight ahead to either side, staying within pickup range.
        for distance in [1.05, 0.72, 0.42] {
            for offset in [0., 0.34, -0.34, 0.68, -0.68] {
                let start = chest + forward * distance + side * offset;
                let ray = Ray::new(start.to_array().into(), (-Vec3::Y).to_array().into());
                let Some((_, hit)) = self.queries.cast_ray_and_get_normal(
                    &self.bodies,
                    &self.colliders,
                    &ray,
                    1.12,
                    true,
                    QueryFilter::default(),
                ) else {
                    continue;
                };
                if hit.normal.y < 0.95 || hit.time_of_impact < 0.68 {
                    continue;
                }
                let position = start - Vec3::Y * hit.time_of_impact;
                if !self.clear_path(self.eye(), position + Vec3::Y * 0.06)
                    || self
                        .pickups
                        .iter()
                        .any(|p| p.position.distance(position) < 0.32)
                {
                    continue;
                }
                // Leave clearance for both the horizontal flashlight and the upright can.
                let center = position + Vec3::Y * 0.14;
                if self
                    .queries
                    .intersection_with_shape(
                        &self.bodies,
                        &self.colliders,
                        &Isometry::translation(center.x, center.y, center.z),
                        &Cuboid::new(vector![0.15, 0.13, 0.08]),
                        QueryFilter::default(),
                    )
                    .is_none()
                {
                    return Some(position);
                }
            }
        }
        None
    }

    pub fn drop_item(&mut self, id: usize) -> Result<Item, &'static str> {
        let position = self.drop_position().ok_or("На полу нет свободного места")?;
        let item = self.inventory.remove(id);
        self.pickups.push(Pickup { position, item });
        Ok(item)
    }

    pub fn use_item(&mut self, id: usize) -> Result<(), &'static str> {
        if self.inventory.activate(id, self.stamina)? == Item::EnergyDrink {
            self.stamina = 1.;
            self.exhausted = false;
            self.recovery_delay = 0.;
        }
        Ok(())
    }

    pub fn step(&mut self, direction: Vec3, sprint: bool, dt: f32) {
        let sprinting = sprint && !self.exhausted && direction != Vec3::ZERO;
        let speed = if sprinting { SPRINT_SPEED } else { WALK_SPEED };
        let delta = direction.normalize_or_zero() * speed * dt - Vec3::Y * dt;
        let movement = self.controller.move_shape(
            dt,
            &self.bodies,
            &self.colliders,
            &self.queries,
            &self.shape,
            &self.position,
            delta.to_array().into(),
            QueryFilter::default(),
            |_| {},
        );
        self.position.translation.vector += movement.translation;
        let moved = movement.translation.x.hypot(movement.translation.z);
        if sprinting && moved > 0.01 * dt {
            self.stamina -= dt / SPRINT_SECONDS;
            // Round away residual charge smaller than half a physics step.
            if self.stamina < 0.5 * dt / SPRINT_SECONDS {
                self.stamina = 0.;
                self.exhausted = true;
            }
            self.recovery_delay = 1.;
        } else if self.recovery_delay > 0. {
            self.recovery_delay = (self.recovery_delay - dt).max(0.);
        } else {
            self.stamina = (self.stamina + dt / RECOVERY_SECONDS).min(1.);
            if self.stamina >= 0.25 {
                self.exhausted = false;
            }
        }
    }
}

#[test]
fn drop_and_recover_flashlight_without_losing_state_or_bindings() {
    let scene = crate::massacre::corridor();
    let mut player = Player::new(&scene).unwrap();
    player.inventory.insert(Item::EnergyDrink);
    player.use_item(0).unwrap();
    let lamp = Item::Flashlight { on: false };
    assert_eq!(player.drop_item(0), Ok(lamp));
    assert!(player.inventory.flashlight().is_none());
    assert_eq!(player.inventory.slot(0), None);
    assert_eq!(player.inventory.slot(1), Some(0));
    let pickup = player.pickups[player.nearby().unwrap()];
    assert!(pickup.position.y.abs() < 0.001);
    assert_eq!(player.collect(), Ok(lamp));
    assert_eq!(player.inventory.slot(0), Some(1));
    assert!(!player.inventory.light_on());
    assert!(player.collect().is_err());
    player.use_item(1).unwrap();
    assert!(player.inventory.light_on());
}

#[test]
fn no_floor_keeps_the_item_and_its_slot() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    let mut player = Player::new(&scene).unwrap();
    assert!(player.drop_item(0).is_err());
    assert_eq!(player.inventory.slot(0), Some(0));
    assert!(player.inventory.light_on());
    assert!(player.pickups.is_empty());
}

#[test]
fn collect_and_drink_after_sprinting() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    scene.spawn((Pickup::drink(Vec3::ZERO),));
    let mut player = Player::new(&scene).unwrap();
    assert_eq!(player.collect(), Ok(Item::EnergyDrink));
    assert!(player.nearby().is_none());
    assert!(player.collect().is_err());
    let id = player.inventory.slot(1).unwrap();
    assert!(player.use_item(id).is_err());
    for _ in 0..300 {
        player.step(Vec3::NEG_Z, true, 1. / 60.);
    }
    assert!(player.exhausted());
    player.use_item(id).unwrap();
    assert!(!player.exhausted());
    assert_eq!(player.stamina(), 1.);
    assert_eq!(player.inventory.slot(1), None);
}

#[test]
fn sprint_exhausts_then_recovers_while_walking() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    let mut player = Player::new(&scene).unwrap();
    let dt = 1. / 60.;
    for _ in 0..60 {
        player.step(Vec3::ZERO, true, dt);
    }
    assert_eq!(player.stamina(), 1.);
    let start = player.eye();
    for _ in 0..300 {
        player.step(Vec3::NEG_Z, true, dt);
    }
    assert!((start.z - player.eye().z - 5. * SPRINT_SPEED).abs() < 0.01);
    assert!(player.exhausted());
    let tired = player.eye();
    for _ in 0..120 {
        player.step(Vec3::NEG_Z, true, dt);
    }
    assert!((tired.z - player.eye().z - 2. * WALK_SPEED).abs() < 0.01);
    assert!(player.exhausted() && player.stamina() > 0.);
    for _ in 0..70 {
        player.step(Vec3::ZERO, false, dt);
    }
    assert!(!player.exhausted());
    let recovered = player.stamina();
    player.step(Vec3::X, true, dt);
    assert!(player.stamina() < recovered);
    for _ in 0..550 {
        player.step(Vec3::ZERO, false, dt);
    }
    assert_eq!(player.stamina(), 1.);
}

#[test]
fn player_stops_at_crate_and_stays_on_floor() {
    let mut player = Player::new(&crate::massacre::corridor()).unwrap();
    for _ in 0..24 {
        player.step(Vec3::X, false, 1. / 60.);
    }
    for _ in 0..180 {
        player.step(Vec3::NEG_Z, false, 1. / 60.);
    }
    let eye = player.eye();
    assert!((1.5..1.6).contains(&eye.y));
    assert!((-0.2..0.).contains(&eye.z), "{eye:?}");
    for _ in 0..60 {
        player.step(Vec3::NEG_Z, true, 1. / 60.);
    }
    assert_eq!(player.stamina(), 1.);
}
