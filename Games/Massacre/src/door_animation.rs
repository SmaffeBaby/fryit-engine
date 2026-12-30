//! A self-contained, first-person shot of the same gate used by the level.
use crate::door::{Door, Interaction};
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

pub const CROSSING: f32 = 3.65;
pub const END: f32 = CROSSING + 0.45;

fn ease(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub door: Door,
    pub eye: Vec3,
    pub forward: Vec3,
    swing: f32,
    turn: f32,
}

#[derive(Clone, Copy)]
pub enum View {
    Play(Option<Interaction>),
    Fade(f32),
    Film(Shot, f32),
}

pub fn view(door: Door, t: f32) -> View {
    if t < 0.24 {
        return View::Fade(ease(t, 0., 0.24));
    }
    if t >= CROSSING {
        return View::Fade(1. - ease(t, CROSSING, END));
    }
    let approach = ease(t, 0.44, 1.35);
    let walk = ease(t, 1.93, 3.64);
    let step = walk * TAU * 2.;
    let eye = Vec3::new(
        0.035 * step.sin(),
        1.42 + 0.12 * walk - 0.032 * step.sin().abs(),
        2.32 - 0.72 * approach - 2.12 * walk,
    );
    let forward = Vec3::new(0., -(0.116 + 0.07 * approach) * (1. - walk), -1.).normalize();
    let shot = Shot {
        door,
        eye,
        forward,
        turn: ease(t, 0.82, 1.27) * 1.62,
        swing: ease(t, 1.25, 2.65) * 1.61,
    };
    View::Film(shot, 1. - ease(t, 0.24, 0.58) + ease(t, 3.30, CROSSING))
}

const IRON: [f32; 3] = [0.15, 0.17, 0.18];
const BLACK: [f32; 3] = [0.036, 0.042, 0.042];
const EDGE: [f32; 3] = [0.45, 0.45, 0.38];
const BRASS: [f32; 3] = [0.92, 0.59, 0.21];
const RED: [f32; 3] = [0.72, 0.14, 0.06];

// Model coordinates: the camera looks along -Z. Both leaves open away from it.
pub fn model(door: Door, shot: Option<Shot>, mut emit: impl FnMut(Vec3, Vec3, Quat, [f32; 3])) {
    let (origin, base, swing, turn) = match shot {
        Some(s) => (Vec3::ZERO, Quat::IDENTITY, s.swing, s.turn),
        None => (
            door.feet,
            Quat::from_rotation_y(if door.inward.z > 0. { 0. } else { PI }),
            0.,
            0.,
        ),
    };
    let paint = if door.basement {
        [0.16, 0.34, 0.32]
    } else {
        [0.48, 0.22, 0.105]
    };
    let mut part =
        |p: Vec3, size: Vec3, rot: Quat, c| emit(origin + base * p, size * 0.5, base * rot, c);
    let mut fixed =
        |x, y, z, w, h, d, c| part(Vec3::new(x, y, z), Vec3::new(w, h, d), Quat::IDENTITY, c);
    fixed(0., 2.245, 0., 1.93, 0.15, 0.18, IRON);
    fixed(0., 2.31, 0.10, 1.96, 0.025, 0.04, EDGE);
    fixed(0., 0.02, 0., 1.86, 0.04, 0.21, IRON);
    fixed(0., 2.43, 0., 0.38, 0.135, 0.15, BLACK);
    let beacon = if turn < 1.5 {
        [1.55, 0.23, 0.045]
    } else {
        [0.18, 1.25, 0.71]
    };
    fixed(0., 2.43, 0.082, 0.27, 0.056, 0.03, beacon);
    for s in [-1., 1.] {
        fixed(s * 0.87, 1.1, 0., 0.14, 2.2, 0.18, IRON);
        fixed(s * 0.935, 1.1, 0.095, 0.024, 2.2, 0.04, EDGE);
        for i in 0..10 {
            fixed(
                s * 0.87,
                0.14 + i as f32 * 0.211,
                0.095,
                0.1,
                0.09,
                0.014,
                BRASS,
            );
        }
    }
    for s in [-1., 1.] {
        let pivot = Vec3::new(s * 0.8, 0., 0.);
        let rot = Quat::from_rotation_y(-s * swing);
        let mut leaf = |x, y, z, w, h, d, c| {
            part(
                pivot + rot * Vec3::new(s * (x - 0.8), y, z),
                Vec3::new(w, h, d),
                rot,
                c,
            )
        };
        leaf(0.4, 1.10, 0., 0.792, 2.12, 0.09, paint);
        for x in [0.034, 0.764] {
            leaf(x, 1.1, 0.054, 0.056, 2.12, 0.025, IRON);
        }
        for y in [0.18, 0.91, 1.93, 2.11] {
            leaf(0.4, y, 0.068, 0.787, 0.081, 0.035, IRON);
            leaf(0.4, y + 0.037, 0.088, 0.782, 0.008, 0.009, EDGE);
            for x in [0.095, 0.705] {
                leaf(x, y, 0.096, 0.032, 0.032, 0.023, EDGE);
            }
        }
        for y in [0.32, 1.1, 1.82] {
            leaf(0.79, y, 0.09, 0.061, 0.14, 0.053, BRASS);
        }
        leaf(0.4, 1.57, 0.052, 0.51, 0.39, 0.03, IRON);
        leaf(0.4, 1.57, 0.071, 0.45, 0.33, 0.011, BLACK);
        for j in 0..5 {
            leaf(
                0.4,
                1.44 + 0.065 * j as f32,
                0.086,
                0.428,
                0.025,
                0.032,
                EDGE,
            );
        }
        for x in [0.15, 0.65] {
            leaf(x, 0.55, 0.05, 0.025, 0.56, 0.023, IRON);
        }
        for y in [0.27, 0.83] {
            leaf(0.4, y, 0.05, 0.52, 0.021, 0.026, IRON);
        }
        leaf(0.4, 1.23, 0.054, 0.29, 0.075, 0.02, BRASS);
        for i in 0..4 {
            leaf(
                0.315 + i as f32 * 0.055,
                1.23,
                0.067,
                0.025,
                0.047,
                0.009,
                BLACK,
            );
        }
        if s > 0. {
            let hub = pivot + rot * Vec3::new(-0.625, 1.03, 0.18);
            leaf(0.175, 1.03, 0.105, 0.11, 0.11, 0.15, IRON);
            leaf(0.175, 1.03, 0.208, 0.072, 0.072, 0.034, BRASS);
            let wheel = rot * Quat::from_rotation_z(turn);
            for i in 0..24 {
                let r = wheel * Quat::from_rotation_z(i as f32 * TAU / 24.);
                part(
                    hub + r * Vec3::X * 0.224,
                    Vec3::new(0.038, 0.065, 0.04),
                    r,
                    RED,
                );
                if i % 6 == 0 {
                    part(
                        hub + r * Vec3::X * 0.112,
                        Vec3::new(0.215, 0.023, 0.023),
                        r,
                        RED,
                    );
                }
            }
            part(
                hub + wheel * Vec3::new(0.22, 0., 0.061),
                Vec3::new(0.042, 0.042, 0.109),
                wheel,
                EDGE,
            );
        }
    }
}

// Short mechanical transients, hinge friction and two footfalls, timed to the shot.
pub fn sound() -> kira::sound::static_sound::StaticSoundData {
    use kira::{sound::static_sound::StaticSoundData, Frame};
    let mut seed = 53u32;
    let mut rumble = 0.;
    let frames = (0..(CROSSING * 24000.) as usize)
        .map(|i| {
            let t = i as f32 / 24000.;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let hiss = seed as f32 / u32::MAX as f32 - 0.5;
            rumble = 0.93 * rumble + 0.07 * hiss;
            let mut sample = 0.;
            for (start, volume, hz) in [
                (0.8, 0.28, 380.),
                (1.23, 0.4, 112.),
                (2.35, 0.21, 69.),
                (2.82, 0.26, 62.),
                (3.28, 0.17, 65.),
            ] {
                let age = t - start;
                if age >= 0. {
                    sample += volume
                        * ((TAU * age * hz).sin() * 0.5 + rumble * 3. + hiss * 0.25)
                        * (-age * 18.).exp();
                }
            }
            let friction = ease(t, 1.26, 1.6) * (1. - ease(t, 2.1, 2.66));
            sample += friction * (rumble * 0.33 + 0.043 * (t * 840. + 6. * (t * 19.).sin()).sin());
            Frame::from_mono(sample)
        })
        .collect();
    StaticSoundData {
        sample_rate: 24000,
        frames,
        settings: Default::default(),
        slice: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_crosses_only_after_the_leaves_clear_the_opening() {
        let door = Door {
            from: 1,
            to: 2,
            feet: Vec3::ZERO,
            inward: Vec3::Z,
            basement: true,
        };
        let mut crossed = false;
        for i in 15..219 {
            let View::Film(shot, _) = view(door, i as f32 / 60.) else {
                panic!()
            };
            if shot.eye.z < 0. {
                assert!(shot.swing > 1.5);
                crossed = true;
            }
        }
        assert!(crossed);
    }
}
