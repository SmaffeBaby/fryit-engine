use super::{
    models::{supply, Model},
    Player, Quat, Vec3, Vertex,
};
use crate::items::Item;
use glam::Mat3;

#[derive(Default)]
pub(super) struct Avatar {
    vertices: Vec<Vertex>,
    previous: Option<(Vec3, f32)>,
    lag: Vec3,
    buffer: Option<wgpu::Buffer>,
    body_end: u32,
}

impl Avatar {
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        player: &Player,
        held: Option<Item>,
        time: f32,
    ) {
        self.vertices.clear();
        body(&mut self.vertices, player);
        self.body_end = self.vertices.len() as u32;
        let aim = player.aim();
        if let Some((last, then)) = self.previous {
            let dt = time - then;
            self.lag = if (0.0..0.2).contains(&dt) && last.dot(aim) > 0.8 {
                ((self.lag + last - aim) * (-13. * dt).exp()).clamp_length_max(0.13)
            } else {
                Vec3::ZERO
            };
        }
        self.previous = Some((aim, time));
        hands(&mut self.vertices, player, held, time, self.lag);
        let bytes = bytemuck::cast_slice(&self.vertices);
        if self
            .buffer
            .as_ref()
            .is_none_or(|b| b.size() < bytes.len() as u64)
        {
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("First person"),
                size: (bytes.len() as u64).next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.buffer.as_ref().unwrap(), 0, bytes);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.buffer else { return };
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..self.body_end, 0..1);
        // Keep the hands in front of nearby walls without changing their perspective.
        pass.set_viewport(0., 0., super::WIDTH as f32, super::HEIGHT as f32, 0., 0.04);
        pass.draw(self.body_end..self.vertices.len() as u32, 0..1);
    }
}

fn body(vertices: &mut Vec<Vertex>, p: &Player) {
    let feet = p.feet();
    let eye = p.eye();
    let crouch = p.crouch_amount();
    let yaw = Quat::from_rotation_y(-p.yaw);
    let wave = p.stride.sin() * p.gait;
    let bob = (2. * p.stride).cos() * p.gait * 0.018;
    let walk = p.travel.length();
    let hips = feet
        + yaw
            * Vec3::new(
                0.018 * wave,
                0.88 - crouch * 0.48 + bob - 0.048 * walk,
                0.139 + crouch * 0.035 - 0.118 * walk,
            );
    let mut m = Model {
        vertices,
        origin: hips,
        rotation: yaw,
    };
    m.draw("Belt");
    let shoulder = eye - Vec3::Y * 0.22 - p.forward() * 0.286;
    m.origin = hips + Vec3::Y * 0.062;
    let spine = shoulder - m.origin;
    m.rotation = yaw * Quat::from_rotation_arc(Vec3::Y, yaw.inverse() * spine.normalize());
    m.scaled(
        "Jacket",
        Vec3::new(1., (spine.length() / 0.46).max(0.74), 1.),
    );

    for (side, thigh, shin, boot) in [
        (-1., "Thigh.L", "Shin.L", "Boot.L"),
        (1., "Thigh.R", "Shin.R", "Boot.R"),
    ] {
        let hip = hips + yaw * Vec3::X * (side * 0.103);
        // During stance the foot moves back by the distance travelled. The return
        // arc raises the toe and brings the foot forward for the next heel strike.
        let phase = (p.stride / std::f32::consts::TAU + if side < 0. { 0.5 } else { 0. }).fract();
        let swing = (phase * 2. - 1.).max(0.) * std::f32::consts::PI;
        let offset = if phase < 0.5 {
            1. - 4. * phase
        } else {
            -swing.cos()
        };
        let lift = swing.sin() * p.gait;
        let ankle = feet
            + yaw * Vec3::new(side * 0.135, 0.104 + 0.13 * lift, -0.08 * (1. - walk))
            + p.travel * (offset * (0.38 - 0.16 * crouch));
        let axis = ankle - hip;
        let bend = yaw * Vec3::new(side * (0.08 + 0.13 * crouch), 0., -1.);
        let pole = bend.reject_from(axis).normalize_or_zero();
        let reach = (0.405_f32.powi(2) - axis.length_squared() * 0.25)
            .max(0.)
            .sqrt();
        let knee = hip.lerp(ankle, 0.5) + pole * reach;
        m.limb(thigh, hip, knee, 0.40, yaw);
        m.limb(shin, knee, ankle, 0.39, yaw);
        m.origin = ankle;
        m.rotation =
            yaw * Quat::from_rotation_y(-0.115 * side) * Quat::from_rotation_x(-0.24 * lift);
        m.draw(boot);
    }
}

fn hands(vertices: &mut Vec<Vertex>, p: &Player, held: Option<Item>, time: f32, lag: Vec3) {
    let left_lamp = held == Some(Item::EnergyDrink) && p.inventory.light_on();
    let yaw = Quat::from_rotation_y(-p.yaw);
    for (side, upper) in [(-1., "Upper.L"), (1., "Upper.R")] {
        if (side > 0. && held.is_some()) || (side < 0. && left_lamp) {
            continue;
        }
        let swing = side * p.stride.cos() * p.gait;
        let shoulder = p.eye() + yaw * Vec3::new(side * 0.222, -0.22, 0.252);
        let elbow = shoulder + yaw * Vec3::new(side * 0.062, -0.31, -0.056 + swing * 0.11);
        let wrist = elbow + yaw * Vec3::new(side * 0.032, -0.27, -0.16 + swing * 0.094);
        let mut m = Model {
            vertices,
            origin: shoulder,
            rotation: yaw,
        };
        m.limb(upper, shoulder, elbow, 0.35, yaw);
        m.limb("Sleeve", elbow, wrist, 0.32, yaw);
        m.origin = wrist;
        m.scaled("Relaxed", Vec3::new(side, 1., 1.));
    }
    let Some(item) = held else { return };
    let aim = (p.aim() + lag * 0.38).normalize();
    let right = aim.cross(p.camera_up()).normalize();
    let up = right.cross(aim);
    let view = Quat::from_mat3(&Mat3::from_cols(right, up, -aim));
    let sway = 0.012 * p.gait * p.stride.sin();
    let bob = 0.007 * p.gait * (2. * p.stride).cos() + 0.003 * (time * 2.).sin();
    let sprint = ((p.gait - 1.) / 0.35).clamp(0., 1.);
    let mut hold = |side: f32, item: Item| {
        let lamp = matches!(item, Item::Flashlight { .. });
        let grip = p.eye()
            + view
                * Vec3::new(
                    (0.213 + 0.04 * sprint) * side + sway,
                    -0.162 + bob - 0.049 * sprint,
                    if lamp { -0.46 } else { -0.405 },
                );
        let wrist = grip + view * Vec3::new(side * 0.048, -0.056, 0.061);
        let elbow = grip + view * Vec3::new(side * 0.124, -0.215, 0.266);
        let mut m = Model {
            vertices,
            origin: grip,
            rotation: view,
        };
        m.scaled(
            if lamp { "TorchGrip" } else { "CanGrip" },
            Vec3::new(side, 1., 1.),
        );
        m.limb("Sleeve", elbow, wrist, 0.32, view);
        let rotation = if lamp {
            view * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 + side * 0.24)
                * Quat::from_rotation_z(0.12 - 0.24 * sprint + bob)
        } else {
            view * Quat::from_rotation_x(0.19) * Quat::from_rotation_z(-0.11)
        };
        let base = grip - rotation * Vec3::Y * if lamp { 0.069 } else { 0.082 };
        supply(vertices, item, base, rotation);
    };
    hold(1., item);
    if left_lamp {
        hold(-1., Item::Flashlight { on: true });
    }
}

#[test]
fn blender_parts_render_in_motion_and_crouch() {
    let mut player = Player::new(&crate::massacre::corridor()).unwrap();
    let mut vertices = Vec::new();
    for frame in 0..45 {
        if frame == 15 {
            player.toggle_crouch();
        }
        player.step(Vec3::NEG_Z, frame < 15, 1. / 60.);
        player.pitch = -1.5;
        vertices.clear();
        body(&mut vertices, &player);
        assert!(vertices
            .iter()
            .any(|v| v.position[1] < player.feet().y + 0.02));
        let item = if frame < 15 {
            Item::Flashlight { on: true }
        } else {
            Item::EnergyDrink
        };
        hands(
            &mut vertices,
            &player,
            Some(item),
            frame as f32 / 60.,
            Vec3::ZERO,
        );
        assert!(vertices
            .iter()
            .all(|v| Vec3::from(v.position).is_finite() && Vec3::from(v.normal).is_normalized()));
    }
}
