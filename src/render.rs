use crate::{
    door::{Door, Scene},
    door_animation::{self, View},
    items::{Item, Pickup},
    level::{Block, Player, PointLight, StaticMesh},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use std::sync::Arc;
use wgpu::{util::DeviceExt, *};
use winit::window::Window;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;

fn draw_stamina(ctx: &egui::Context, scene: egui::Rect, player: &Player) {
    use egui::{vec2, Color32, LayerId, Rect};

    let stamina = player.stamina();
    let fade = ctx.animate_bool_with_time(egui::Id::new("stamina"), stamina < 1., 0.3);
    if fade == 0. {
        return;
    }

    let mut hud = ctx.layer_painter(LayerId::background());
    hud.set_opacity(fade);
    let pixel = (scene.width() / WIDTH as f32).clamp(1., 3.);
    let origin = scene.left_bottom() + vec2(8., -10.) * pixel;
    let (ink, track) = if player.exhausted() {
        (
            Color32::from_rgb(186, 98, 68),
            Color32::from_rgba_unmultiplied(100, 46, 32, 180),
        )
    } else {
        (
            Color32::from_rgb(139, 158, 143),
            Color32::from_black_alpha(120),
        )
    };
    const SEGMENTS: usize = 12;
    for i in 0..SEGMENTS {
        let start = origin + vec2(i as f32 * 4., 0.) * pixel;
        let slot = Rect::from_min_size(start, vec2(3., 2.) * pixel);
        hud.rect_filled(slot, 0., track);
        let fill = (stamina * SEGMENTS as f32 - i as f32).clamp(0., 1.);
        if fill > 0. {
            let width = (fill * 3.).ceil() * pixel;
            let bar = Rect::from_min_size(start, vec2(width, slot.height()));
            hud.rect_filled(bar, 0., ink);
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    color: [f32; 3],
    normal: [f32; 3],
    emission: [f32; 3],
}

fn box_vertices(vertices: &mut Vec<Vertex>, block: &Block, rotation: Quat) {
    let emission = if block.color.iter().any(|&v| v > 1.) {
        block.color
    } else {
        [0.; 3]
    };
    for (axis, u, v) in [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        for normal in [axis, -axis] {
            for corner in [-u - v, u - v, u + v, -u - v, u + v, -u + v] {
                let position = block.center + rotation * (block.half * (normal + corner));
                vertices.push(Vertex {
                    position: position.to_array(),
                    color: block.color,
                    emission,
                    normal: (rotation * normal).to_array(),
                });
            }
        }
    }
}

fn gate(vertices: &mut Vec<Vertex>, door: Door, shot: Option<door_animation::Shot>) {
    door_animation::model(door, shot, |center, half, rotation, color| {
        box_vertices(
            vertices,
            &Block {
                center,
                half,
                color,
            },
            rotation,
        );
    });
}

fn mesh(world: &hecs::World, doors: &[Door]) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    for (_, block) in world.query::<&Block>().iter() {
        box_vertices(&mut vertices, block, Quat::IDENTITY);
    }
    for &door in doors {
        gate(&mut vertices, door, None);
    }
    for (_, part) in world.query::<&StaticMesh>().iter() {
        for &face in &part.triangles {
            let [a, b, c] = face.map(|i| part.positions[i as usize]);
            let flat = (b - a).cross(c - a).normalize_or_zero();
            for index in face {
                let i = index as usize;
                let normal = part.normals.get(i).copied().unwrap_or(flat);
                vertices.push(Vertex {
                    position: part.positions[i].to_array(),
                    color: part.color,
                    emission: part.emission,
                    normal: normal.to_array(),
                });
            }
        }
    }
    vertices
}

fn pickup_mesh(pickups: &[Pickup]) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    for pickup in pickups {
        let mut part = |offset, half, color| {
            box_vertices(
                &mut vertices,
                &Block {
                    center: pickup.position + offset,
                    half,
                    color,
                },
                Quat::IDENTITY,
            );
        };
        match pickup.item {
            Item::EnergyDrink => {
                for (height, half_height, width, color) in [
                    (0.12, 0.12, 0.064, [0.85, 0.24, 0.055]),
                    (0.13, 0.032, 0.066, [1.2, 1.1, 0.65]),
                    (0.245, 0.009, 0.062, [0.65, 0.65, 0.6]),
                ] {
                    part(
                        Vec3::Y * height,
                        Vec3::new(width, half_height, width),
                        color,
                    );
                }
            }
            Item::Flashlight { on } => {
                part(
                    Vec3::new(-0.035, 0.06, 0.),
                    Vec3::new(0.10, 0.038, 0.038),
                    [0.24, 0.32, 0.27],
                );
                part(
                    Vec3::new(0.03, 0.1, 0.),
                    Vec3::new(0.025, 0.008, 0.02),
                    [0.9, 0.28, 0.07],
                );
                part(
                    Vec3::new(0.095, 0.06, 0.),
                    Vec3::new(0.038, 0.06, 0.06),
                    [0.4, 0.46, 0.4],
                );
                let lens = if on {
                    [2., 1.65, 1.1]
                } else {
                    [0.6, 0.65, 0.6]
                };
                part(
                    Vec3::new(0.137, 0.06, 0.),
                    Vec3::new(0.004, 0.05, 0.05),
                    lens,
                );
            }
        }
    }
    vertices
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Camera {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 3],
    fog: f32,
    forward: [f32; 3],
    lamp: f32,
    snap: f32,
    time: f32,
    demo: f32,
    light_count: u32,
    lights: [[[f32; 4]; 2]; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Tape {
    time: f32,
    vhs: f32,
    grain: f32,
    padding: f32,
}

pub struct Settings {
    pub editor: bool,
    fog: f32,
    snap: f32,
    vhs: f32,
    grain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            editor: false,
            fog: 0.04,
            snap: 0.,
            vhs: 0.68,
            grain: 0.48,
        }
    }
}

struct Level {
    vertices: Buffer,
    count: u32,
    demo: bool,
    lights: Vec<[[f32; 4]; 2]>,
}

impl Level {
    fn new(device: &Device, scene: &Scene) -> Self {
        let world = &scene.world;
        let data = mesh(world, &scene.doors);
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Level"),
            contents: bytemuck::cast_slice(&data),
            usage: BufferUsages::VERTEX,
        });
        let lights = world
            .query::<&PointLight>()
            .iter()
            .take(16)
            .map(|(_, light)| {
                let position = light.position.extend(light.range.unwrap_or(0.));
                let radiance = Vec3::from(light.color) * light.intensity;
                [position.to_array(), radiance.extend(0.).to_array()]
            })
            .collect();

        Self {
            vertices,
            count: data.len() as u32,
            lights,
            demo: world.query::<&StaticMesh>().iter().next().is_none(),
        }
    }
}

pub struct FrameState {
    pub time: f32,
    pub captured: bool,
    pub view: View,
}

pub struct Renderer {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    level: Level,
    gate_data: Vec<Vertex>,
    gate_buffer: Option<Buffer>,
    pickups: Vec<Pickup>,
    pickup_buffer: Option<(Buffer, u32)>,
    camera: Buffer,
    bindings: BindGroup,
    tape: Buffer,
    tape_pipeline: RenderPipeline,
    tape_bindings: BindGroup,
    processed: TextureView,
    color: TextureView,
    depth: TextureView,
    ui: egui_wgpu::Renderer,
    image: egui::TextureId,
    pub input: egui_winit::State,
}

impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        scene: &Scene,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .ok_or("No graphics adapter")?;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default(), None)
            .await?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("Unsupported surface")?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
        {
            config.format = format;
        }
        surface.configure(&device, &config);
        let shader = device.create_shader_module(include_wgsl!("scene.wgsl"));
        let target = |format, usage| {
            device
                .create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d {
                        width: WIDTH,
                        height: HEIGHT,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let format = TextureFormat::Rgba8Unorm;
        let color = target(format, TextureUsages::TEXTURE_BINDING);
        let depth = target(TextureFormat::Depth32Float, TextureUsages::empty());
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Corridor"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x3],
                }],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            cache: None,
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
        });
        let level = Level::new(&device, scene);
        let camera = device.create_buffer(&BufferDescriptor {
            label: Some("Camera"),
            size: size_of::<Camera>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let processed = target(format, TextureUsages::TEXTURE_BINDING);
        let tape_shader = device.create_shader_module(include_wgsl!("tape.wgsl"));
        let tape_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("VHS"),
            layout: None,
            vertex: VertexState {
                module: &tape_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &tape_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            cache: None,
            depth_stencil: None,
        });
        let tape = device.create_buffer(&BufferDescriptor {
            label: Some("Tape controls"),
            size: size_of::<Tape>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let tape_bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Tape input"),
            layout: &tape_pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&color),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: tape.as_entire_binding(),
                },
            ],
        });
        let mut ui = egui_wgpu::Renderer::new(&device, config.format, None, 1, false);
        let image = ui.register_native_texture(&device, &processed, FilterMode::Linear);
        let input = egui_winit::State::new(
            egui::Context::default(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        Ok(Self {
            surface,
            config,
            device,
            queue,
            pipeline,
            level,
            gate_data: Vec::new(),
            gate_buffer: None,
            pickups: Vec::new(),
            pickup_buffer: None,
            camera,
            bindings,
            tape,
            tape_pipeline,
            tape_bindings,
            processed,
            color,
            depth,
            ui,
            image,
            input,
        })
    }

    pub fn set_scene(&mut self, scene: &Scene) {
        self.level = Level::new(&self.device, scene);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn draw(
        &mut self,
        window: &Window,
        player: &mut Player,
        hud: &mut crate::hud::Hud,
        settings: &mut Settings,
        state: FrameState,
    ) -> Result<(), SurfaceError> {
        let FrameState {
            time,
            captured,
            view: door_view,
        } = state;
        let frame = self.surface.get_current_texture()?;
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let ctx = self.input.egui_ctx().clone();
        let output = ctx.run(self.input.take_egui_input(window), |ctx| {
            let screen = ctx.screen_rect();
            let size = egui::vec2(WIDTH as f32, HEIGHT as f32);
            let scale = (screen.size() / size).min_elem();
            let scene = egui::Rect::from_center_size(screen.center(), size * scale);
            ctx.layer_painter(egui::LayerId::background()).image(
                self.image,
                scene,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
            if let View::Fade(black) | View::Film(_, black) = door_view {
                ctx.layer_painter(egui::LayerId::background()).rect_filled(
                    screen,
                    0.,
                    egui::Color32::from_black_alpha((black * 255.) as u8),
                );
            }
            if hud.paused() {
                hud.pause_menu(ctx);
            } else if let View::Play(target) = door_view {
                if settings.editor {
                    egui::Window::new("Fryit / Scene")
                        .resizable(false)
                        .show(ctx, |ui| {
                            ui.label(format!("Camera  {:.2?}", player.eye().to_array()));
                            if let Some(id) = player.inventory.flashlight() {
                                let mut on = player.inventory.light_on();
                                if ui.checkbox(&mut on, "Flashlight").changed() {
                                    let _ = player.use_item(id);
                                }
                            }
                            ui.add(egui::Slider::new(&mut settings.fog, 0.0..=0.3).text("Fog"));
                            ui.add(
                                egui::Slider::new(&mut settings.snap, 0.0..=1.0)
                                    .text("Vertex snap"),
                            );
                            ui.add(egui::Slider::new(&mut settings.vhs, 0.0..=1.0).text("VHS"));
                            ui.add(
                                egui::Slider::new(&mut settings.grain, 0.0..=1.0)
                                    .text("Film grain"),
                            );
                            ui.label("F1   Return to game");
                        });
                } else if hud.is_open() {
                    hud.backpack(ctx, player);
                } else if !captured {
                    hud.controls(ctx);
                } else {
                    draw_stamina(ctx, scene, player);
                    hud.gameplay(ctx, scene, player, target);
                }
            }
        });
        self.input
            .handle_platform_output(window, output.platform_output);
        // Only the small item buffer changes when dropping or collecting something.
        if self.pickups != player.pickups {
            self.pickups.clone_from(&player.pickups);
            let data = pickup_mesh(&self.pickups);
            self.pickup_buffer = (!data.is_empty()).then(|| {
                let buffer = self.device.create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("Pickups"),
                    contents: bytemuck::cast_slice(&data),
                    usage: BufferUsages::VERTEX,
                });
                (buffer, data.len() as u32)
            });
        }
        let film = matches!(door_view, View::Film(..));
        let (eye, forward, buffer, count) = if let View::Film(shot, _) = door_view {
            self.gate_data.clear();
            gate(&mut self.gate_data, shot.door, Some(shot));
            let bytes = bytemuck::cast_slice(&self.gate_data);
            // Gate topology is constant throughout the shot.
            let buffer = self.gate_buffer.get_or_insert_with(|| {
                self.device.create_buffer(&BufferDescriptor {
                    label: Some("Moving gate"),
                    size: bytes.len() as u64,
                    usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
            self.queue.write_buffer(buffer, 0, bytes);
            (
                shot.eye,
                shot.forward,
                &*buffer,
                self.gate_data.len() as u32,
            )
        } else {
            (
                player.eye(),
                player.aim(),
                &self.level.vertices,
                self.level.count,
            )
        };
        let proj = Mat4::perspective_rh(1.25, WIDTH as f32 / HEIGHT as f32, 0.05, 60.);
        let mut camera = Camera {
            view_proj: (proj
                * Mat4::look_to_rh(
                    eye,
                    forward,
                    if film { Vec3::Y } else { player.camera_up() },
                ))
            .to_cols_array_2d(),
            eye: eye.to_array(),
            fog: settings.fog,
            forward: forward.to_array(),
            lamp: player.inventory.light_on() as u8 as f32,
            snap: settings.snap,
            time,
            demo: self.level.demo as u8 as f32,
            light_count: self.level.lights.len() as u32,
            lights: [[[0.; 4]; 2]; 16],
        };
        camera.lights[..self.level.lights.len()].copy_from_slice(&self.level.lights);
        if film {
            camera.fog = 0.;
            camera.demo = 0.;
            camera.snap = 0.;
            camera.lamp = 0.46;
            camera.light_count = 3;
            camera.lights[0] = [[-1.3, 2.4, 1.2, 0.], [6100., 4200., 2450., 0.]];
            camera.lights[1] = [[1.6, 1.6, -0.75, 0.], [850., 2500., 3100., 0.]];
            camera.lights[2] = [[0., 2.46, 0.39, 0.], [1900., 160., 38., 0.]];
        }
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(attachment(&self.color))],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..count, 0..1);
            if !film {
                if let Some((buffer, count)) = &self.pickup_buffer {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        }
        let controls = Tape {
            time,
            vhs: settings.vhs,
            grain: settings.grain,
            padding: 0.,
        };
        self.queue
            .write_buffer(&self.tape, 0, bytemuck::bytes_of(&controls));
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Tape playback"),
                color_attachments: &[Some(attachment(&self.processed))],
                ..Default::default()
            });
            pass.set_pipeline(&self.tape_pipeline);
            pass.set_bind_group(0, &self.tape_bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: output.pixels_per_point,
        };
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.ui
                .update_texture(&self.device, &self.queue, *id, delta);
        }
        let commands =
            self.ui
                .update_buffers(&self.device, &self.queue, &mut encoder, &jobs, &screen);
        {
            let pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(attachment(&view))],
                ..Default::default()
            });
            self.ui.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        self.queue
            .submit(commands.into_iter().chain([encoder.finish()]));
        frame.present();
        for id in &output.textures_delta.free {
            self.ui.free_texture(id);
        }
        Ok(())
    }
}

fn attachment(view: &TextureView) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Clear(Color::BLACK),
            store: StoreOp::Store,
        },
    }
}
