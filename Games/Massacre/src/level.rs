use crate::{
    inventory::Inventory,
    items::{Item, Pickup},
};
use glam::Vec3;
use hecs::World;
use rapier3d::{control::KinematicCharacterController, parry::query::ShapeCastOptions, prelude::*};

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
const CROUCH_SPEED: f32 = 1.55;
const STANDING_SEGMENT: f32 = 0.6;
const STANDING_HEIGHT: f32 = 2. * (STANDING_SEGMENT + RADIUS);
const CROUCH_HEIGHT: f32 = 1.1;
const STANCE_SECONDS: f32 = 0.23;
const RADIUS: f32 = 0.3;
const LEAN_DISTANCE: f32 = 0.45;
const SPRINT_SPEED: f32 = 5.6;
const SPRINT_SECONDS: f32 = 5.;
const RECOVERY_SECONDS: f32 = 8.;

pub struct Player {
    pub inventory: Inventory,
    pub pickups: Vec<Pickup>,
    position: Isometry<f32>,
    shape: Capsule,
    crouched: bool,
    standing_fraction: f32,
    lean: f32,
    pub stride: f32,
    pub gait: f32,
    pub travel: Vec3,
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
            shape: Capsule::new_y(STANDING_SEGMENT, RADIUS),
            crouched: false,
            standing_fraction: 1.,
            lean: 0.,
            stride: 0.,
            gait: 0.,
            travel: Vec3::ZERO,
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
        if previous.crouched {
            self.crouched = true;
            self.set_stance(0.);
        }
    }

    fn center(&self) -> Vec3 {
        let p = self.position.translation.vector;
        Vec3::new(p.x, p.y, p.z)
    }

    pub fn crouch_amount(&self) -> f32 {
        (STANDING_HEIGHT - Self::stance_height(self.standing_fraction))
            / (STANDING_HEIGHT - CROUCH_HEIGHT)
    }

    pub fn feet(&self) -> Vec3 {
        self.center() - Vec3::Y * (Self::stance_height(self.standing_fraction) * 0.5 + 0.01)
    }

    pub fn eye(&self) -> Vec3 {
        self.center()
            + Vec3::Y * (Self::stance_height(self.standing_fraction) * 0.5 - 0.25)
            + self.forward().cross(Vec3::Y) * self.lean
    }

    pub fn aim(&self) -> Vec3 {
        self.forward() * self.pitch.cos() + Vec3::Y * self.pitch.sin()
    }

    #[cfg(test)]
    pub fn look_at_closest_pickup(&mut self) -> usize {
        let eye = self.eye();
        let target = self
            .pickups
            .iter()
            .map(|p| p.target())
            .min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)))
            .unwrap();
        let delta = target - eye;
        self.yaw = delta.x.atan2(-delta.z);
        self.pitch = delta.y.atan2(delta.x.hypot(delta.z)).clamp(-1.5, 1.5);
        self.nearby().expect("item must be reachable when aimed at")
    }

    pub fn camera_up(&self) -> Vec3 {
        let tilt = self.lean / LEAN_DISTANCE * 0.12;
        glam::Quat::from_axis_angle(self.aim(), tilt) * Vec3::Y
    }

    pub fn crouched(&self) -> bool {
        self.crouched
    }

    fn stance_height(t: f32) -> f32 {
        let eased = t * t * (3. - 2. * t);
        CROUCH_HEIGHT + (STANDING_HEIGHT - CROUCH_HEIGHT) * eased
    }

    fn body_at(&self, height: f32) -> (Isometry<f32>, Capsule) {
        let mut position = self.position;
        position.translation.y += (height - Self::stance_height(self.standing_fraction)) * 0.5;
        (position, Capsule::new_y(height * 0.5 - RADIUS, RADIUS))
    }

    fn set_stance(&mut self, fraction: f32) {
        (self.position, self.shape) = self.body_at(Self::stance_height(fraction));
        self.standing_fraction = fraction;
    }

    fn can_stand(&self) -> bool {
        let (position, shape) = self.body_at(STANDING_HEIGHT);
        self.queries
            .intersection_with_shape(
                &self.bodies,
                &self.colliders,
                &position,
                &shape,
                QueryFilter::default(),
            )
            .is_none()
    }

    pub fn toggle_crouch(&mut self) {
        self.crouched = !self.crouched;
    }

    pub fn stand_for_sprint(&mut self) {
        if self.crouched && self.can_stand() {
            self.crouched = false;
        }
    }

    pub fn reset_lean(&mut self) {
        self.lean = 0.;
    }

    pub fn update_lean(&mut self, direction: f32, dt: f32) {
        let goal = direction * LEAN_DISTANCE;
        let offset = self.lean + (goal - self.lean).clamp(-3. * dt, 3. * dt);
        self.lean = 0.;
        if offset.abs() < 0.001 {
            return;
        }
        // Sweep the near plane's clearance from the upright viewpoint every frame.
        let start = self.eye();
        let side = self.forward().cross(Vec3::Y) * offset.signum();
        let hit = self.queries.cast_shape(
            &self.bodies,
            &self.colliders,
            &Isometry::translation(start.x, start.y, start.z),
            &side.to_array().into(),
            &Ball::new(0.13),
            ShapeCastOptions::with_max_time_of_impact(offset.abs()),
            QueryFilter::default(),
        );
        self.lean = hit.map_or(offset, |(_, hit)| offset.signum() * hit.time_of_impact);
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
        let reach_origin = self.center();
        let eye = self.eye();
        let aim = self.aim();
        self.pickups
            .iter()
            .enumerate()
            .filter_map(|(id, pickup)| {
                let target = pickup.target();
                let distance = target.distance(reach_origin);
                let alignment = (target - eye).normalize_or_zero().dot(aim);
                (distance <= 1.65 && alignment >= 0.98 && self.clear_path(eye, target))
                    .then_some((id, alignment, distance))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)))
            .map(|(id, _, _)| id)
    }

    pub fn collect(&mut self, id: usize) -> Result<Item, &'static str> {
        let item = self.pickups.get(id).ok_or("Рядом нет предметов")?.item;
        if !self.inventory.insert(item) {
            return Err("В рюкзаке нет места");
        }
        self.pickups.swap_remove(id);
        Ok(item)
    }

    pub(crate) fn clear_path(&self, from: Vec3, to: Vec3) -> bool {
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
        let chest = self.center();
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
                if hit.normal.y < 0.95
                    || hit.time_of_impact < Self::stance_height(self.standing_fraction) * 0.5 - 0.22
                {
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
        let target = if self.crouched { 0. } else { 1. };
        if self.standing_fraction != target {
            let rate = dt / STANCE_SECONDS;
            let change = (target - self.standing_fraction).clamp(-rate, rate);
            // Check the entire standing volume, including while walking out of cover.
            if change > 0. && !self.can_stand() {
                self.crouched = true;
            } else {
                self.set_stance(self.standing_fraction + change);
            }
        }
        let sprinting = sprint && !self.crouched && !self.exhausted && direction != Vec3::ZERO;
        let speed = if self.crouched {
            CROUCH_SPEED
        } else if sprinting {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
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
        // Rapier can correct the capsule by micrometres against a wall.
        // Normalizing that correction would keep the legs walking in place.
        let walking = moved > 0.02 * dt;
        let (pace, direction) = if walking {
            let pace = (moved / (WALK_SPEED * dt).max(f32::EPSILON)).min(1.35);
            let direction = Vec3::new(movement.translation.x, 0., movement.translation.z) / moved;
            (pace, direction)
        } else {
            (0., Vec3::ZERO)
        };
        self.gait += (pace - self.gait) * (12. * dt).min(1.);
        self.travel = self.travel.lerp(direction, 1. - (-16. * dt).exp());
        if walking {
            let cycle = 1.52 - 0.64 * self.crouch_amount();
            self.stride =
                (self.stride + moved * std::f32::consts::TAU / cycle) % std::f32::consts::TAU;
        }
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
fn shift_stands_and_sprints_on_the_first_step_without_a_second_ctrl() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    scene.spawn((Block {
        center: Vec3::new(0., -0.1, 0.),
        half: Vec3::new(5., 0.1, 5.),
        color: [0.; 3],
    },));
    let mut player = Player::new(&scene).unwrap();
    let dt = 1. / 60.;
    player.toggle_crouch();
    for _ in 0..15 {
        player.step(Vec3::NEG_Z, false, dt);
    }
    let low = player.eye();
    player.stand_for_sprint();
    assert_eq!(low, player.eye());
    player.step(Vec3::NEG_Z, true, dt);
    assert!(!player.crouched());
    assert!((player.eye().z - low.z + SPRINT_SPEED * dt).abs() < 0.001);
    assert!(player.stamina() < 1.);
    let first_rise = player.eye().y - low.y;
    assert!((0. ..0.02).contains(&first_rise));
    let mut previous = player.eye().y;
    let mut largest_rise = first_rise;
    for _ in 0..15 {
        player.step(Vec3::ZERO, false, dt);
        let rise = player.eye().y - previous;
        assert!((0. ..0.08).contains(&rise));
        largest_rise = largest_rise.max(rise);
        previous = player.eye().y;
    }
    assert!(largest_rise > first_rise);
    assert_eq!(player.standing_fraction, 1.);
    assert!(
        (player.eye().y - low.y - (STANDING_HEIGHT - CROUCH_HEIGHT)).abs() < 0.01,
        "low={low:?}, standing={:?}",
        player.eye()
    );
    assert!(!player.crouched());
}

#[test]
fn crouch_walks_under_cover_and_needs_space_to_stand() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    for (center, half) in [
        (Vec3::new(0., -0.1, 0.), Vec3::new(6., 0.1, 6.)),
        (Vec3::new(0., 1.3, -2.), Vec3::new(1., 0.1, 1.)),
    ] {
        scene.spawn((Block {
            center,
            half,
            color: [0.; 3],
        },));
    }
    let mut player = Player::new(&scene).unwrap();
    let dt = 1. / 60.;
    player.stamina = 0.5;
    player.toggle_crouch();
    for _ in 0..72 {
        player.step(Vec3::NEG_Z, false, dt);
    }
    let low = player.eye();
    assert!((0.82..0.90).contains(&low.y), "{low:?}");
    assert!((low.z + CROUCH_SPEED * 1.2).abs() < 0.05, "{low:?}");
    assert!(player.stamina() > 0.5);
    player.stand_for_sprint();
    assert!(player.crouched());
    assert!((player.eye().y - low.y).abs() < 0.01);
    player.toggle_crouch();
    player.step(Vec3::ZERO, false, dt);
    assert!(player.crouched());
    assert!((player.eye().y - low.y).abs() < 0.01);
    for _ in 0..80 {
        player.step(Vec3::NEG_Z, false, dt);
    }
    player.toggle_crouch();
    for _ in 0..20 {
        player.step(Vec3::ZERO, false, dt);
    }
    assert!(!player.crouched());
    assert!((1.5..1.6).contains(&player.eye().y));
}

#[test]
fn lean_respects_walls_and_returns_to_center_in_both_stances() {
    let mut scene = World::new();
    scene.spawn((Spawn::default(),));
    scene.spawn((Block {
        center: Vec3::new(0.45, 1., 0.),
        half: Vec3::new(0.1, 1., 1.),
        color: [0.; 3],
    },));
    let mut player = Player::new(&scene).unwrap();
    for _ in 0..2 {
        let center = player.eye();
        player.update_lean(1., 0.2);
        assert!((0.15..0.23).contains(&player.eye().x));
        player.update_lean(-1., 0.3);
        assert!((player.eye().x + LEAN_DISTANCE).abs() < 0.001);
        assert!(player.camera_up().x < 0.);
        player.update_lean(0., 0.2);
        assert!(player.eye().abs_diff_eq(center, 0.001));
        assert_eq!(player.camera_up(), Vec3::Y);
        player.toggle_crouch();
        for _ in 0..12 {
            player.step(Vec3::ZERO, false, 1. / 60.);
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
    let id = player.look_at_closest_pickup();
    let pickup = player.pickups[id];
    assert!(pickup.position.y.abs() < 0.001);
    assert_eq!(player.collect(id), Ok(lamp));
    assert_eq!(player.inventory.slot(0), Some(1));
    assert!(!player.inventory.light_on());
    assert!(player.nearby().is_none());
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
    let id = player.look_at_closest_pickup();
    assert_eq!(player.collect(id), Ok(Item::EnergyDrink));
    assert!(player.nearby().is_none());
    assert!(player.collect(id).is_err());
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
    assert!(player.gait < 0.001);
    assert!(player.travel.length() < 0.001);
    assert_eq!(player.stamina(), 1.);
}
