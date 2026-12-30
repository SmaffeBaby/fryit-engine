use glam::Vec3;
use hecs::World;
use rapier3d::{control::KinematicCharacterController, prelude::*};

pub struct Block {
    pub center: Vec3,
    pub half: Vec3,
    pub color: [f32; 3],
}

pub fn corridor() -> World {
    let mut scene = World::new();
    let mut block = |center: [f32; 3], size: [f32; 3], color| {
        scene.spawn((Block {
            center: center.into(),
            half: Vec3::from(size) * 0.5,
            color,
        },));
    };
    let plaster = [0.51, 0.50, 0.42];
    let enamel = [0.16, 0.29, 0.26];
    let iron = [0.12, 0.13, 0.12];
    let rust = [0.39, 0.18, 0.09];
    block([0., -0.1, -6.], [5., 0.2, 24.], [0.39, 0.42, 0.38]);
    block([0., 3.1, -6.], [5., 0.2, 24.], plaster);
    for side in [-1., 1.] {
        block([side * 2.35, 1.5, -6.], [0.3, 3., 24.], plaster);
        block([side * 2.2, 0.6, -6.], [0.08, 1.2, 24.], enamel);
        block([side * 2.15, 1.2, -6.], [0.06, 0.07, 24.], iron);
        block([side * 1.76, 2.77, -6.], [0.14, 0.14, 24.], rust);
        for z in [3., -2., -7., -12., -17.] {
            block([side * 2.09, 1.5, z], [0.28, 3., 0.26], iron);
            block([side * 1.76, 2.77, z], [0.19, 0.19, 0.1], iron);
        }
    }
    for z in [6., -18.] {
        block([0., 1.5, z], [5., 3., 0.2], plaster);
    }
    for z in [1., -5., -11.] {
        block([0., 2.94, z], [1.6, 0.12, 0.4], iron);
        block([0., 2.86, z], [1.4, 0.04, 0.26], [1.8, 2., 1.65]);
    }
    for x in [-0.46, 0.46] {
        block([x, 1.14, -17.8], [0.9, 2.28, 0.14], enamel);
        block([x, 1.62, -17.7], [0.5, 0.56, 0.07], iron);
    }
    block([0., 2.55, -17.68], [0.8, 0.2, 0.22], [5., 0.07, 0.03]);
    for (x, z) in [(1.35, -1.), (1.35, -2.14), (-1.32, -8.)] {
        block([x, 0.55, z], [1.1, 1.1, 1.1], [0.49, 0.33, 0.2]);
        for offset in [-0.42, 0.42] {
            block([x + offset, 0.55, z], [0.08, 1.12, 1.12], iron);
        }
    }
    scene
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
    pub fn new(scene: &World) -> Self {
        let mut colliders = ColliderSet::new();
        for (_, block) in scene.query::<&Block>().iter() {
            let h = block.half;
            colliders.insert(
                ColliderBuilder::cuboid(h.x, h.y, h.z)
                    .translation(block.center.to_array().into())
                    .build(),
            );
        }
        let mut queries = QueryPipeline::new();
        queries.update(&colliders);
        Self {
            position: Isometry::translation(0., 0.91, 4.),
            shape: Capsule::new_y(0.6, 0.3),
            controller: KinematicCharacterController::default(),
            bodies: RigidBodySet::new(),
            colliders,
            queries,
            yaw: 0.,
            pitch: 0.,
        }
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
    let mut player = Player::new(&corridor());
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
