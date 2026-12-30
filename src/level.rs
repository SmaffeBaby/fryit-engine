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
