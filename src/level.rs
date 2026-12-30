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

pub struct Player {
    position: Isometry<f32>,
    shape: Capsule,
    controller: KinematicCharacterController,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    queries: QueryPipeline,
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
            yaw,
            pitch: 0.,
        })
    }

    pub fn eye(&self) -> Vec3 {
        let p = self.position.translation.vector;
        Vec3::new(p.x, p.y + 0.65, p.z)
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0., -self.yaw.cos())
    }

    pub fn step(&mut self, direction: Vec3, dt: f32) {
        let delta = direction.normalize_or_zero() * 3.2 * dt - Vec3::Y * dt;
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
    }
}

#[test]
fn player_stops_at_crate_and_stays_on_floor() {
    let mut player = Player::new(&crate::massacre::corridor()).unwrap();
    for _ in 0..24 {
        player.step(Vec3::X, 1. / 60.);
    }
    for _ in 0..180 {
        player.step(Vec3::NEG_Z, 1. / 60.);
    }
    let eye = player.eye();
    assert!((1.5..1.6).contains(&eye.y));
    assert!((-0.2..0.).contains(&eye.z), "{eye:?}");
}
