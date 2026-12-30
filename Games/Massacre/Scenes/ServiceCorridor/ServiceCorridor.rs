use crate::level::{Block, Spawn};
use glam::Vec3;
use hecs::World;

pub fn corridor() -> World {
    let mut scene = World::new();
    scene.spawn((Spawn {
        feet: Vec3::Z * 4.,
        yaw: 0.,
    },));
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
    for (x, z) in [(1.35, -1.), (-1.32, -8.)] {
        scene.spawn((crate::items::Pickup::drink(Vec3::new(x, 1.1, z)),));
    }
    scene
}
