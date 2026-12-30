use crate::{
    items::{Item, Pickup},
    level::{Block, Player, StaticMesh},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use wgpu::{util::DeviceExt, *};
use winit::window::Window;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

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
}

fn add_block(vertices: &mut Vec<Vertex>, block: &Block) {
    for (axis, u, v) in [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        for normal in [axis, -axis] {
            for corner in [-u - v, u - v, u + v, -u - v, u + v, -u + v] {
                let position = block.center + block.half * (normal + corner);
                vertices.push(Vertex {
                    position: position.to_array(),
                    color: block.color,
                    normal: normal.to_array(),
                });
            }
        }
    }
}

fn mesh(world: &hecs::World) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    for (_, block) in world.query::<&Block>().iter() {
        add_block(&mut vertices, block);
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
            add_block(
                &mut vertices,
                &Block {
                    center: pickup.position + offset,
                    half,
                    color,
                },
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
    padding: f32,
}

pub struct Settings {
    pub editor: bool,
    fog: f32,
    snap: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            editor: false,
            fog: 0.095,
            snap: 1.,
        }
    }
}

pub struct Renderer {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    vertices: Buffer,
    count: u32,
    pickups: Vec<Pickup>,
    pickup_buffer: Option<(Buffer, u32)>,
    demo: bool,
    camera: Buffer,
    bindings: BindGroup,
    color: TextureView,
    depth: TextureView,
    ui: egui_wgpu::Renderer,
    image: egui::TextureId,
    pub input: egui_winit::State,
}

impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        world: &hecs::World,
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
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3],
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
        let data = mesh(world);
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Level"),
            contents: bytemuck::cast_slice(&data),
            usage: BufferUsages::VERTEX,
        });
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
        let mut ui = egui_wgpu::Renderer::new(&device, config.format, None, 1, false);
        let image = ui.register_native_texture(&device, &color, FilterMode::Nearest);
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
            vertices,
            count: data.len() as u32,
            pickups: Vec::new(),
            pickup_buffer: None,
            demo: world.query::<&Block>().iter().next().is_some(),
            camera,
            bindings,
            color,
            depth,
            ui,
            image,
            input,
        })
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
        time: f32,
        captured: bool,
    ) -> Result<(), SurfaceError> {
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
                            egui::Slider::new(&mut settings.snap, 0.0..=1.0).text("Vertex snap"),
                        );
                        ui.label("F1   Return to game");
                    });
            } else if hud.paused() {
                hud.pause_menu(ctx);
            } else if hud.is_open() {
                hud.backpack(ctx, player);
            } else if !captured {
                hud.controls(ctx);
            } else {
                draw_stamina(ctx, scene, player);
                hud.gameplay(ctx, scene, player);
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
        let eye = player.eye();
        let forward = player.forward() * player.pitch.cos() + Vec3::Y * player.pitch.sin();
        let proj = Mat4::perspective_rh(1.25, WIDTH as f32 / HEIGHT as f32, 0.05, 60.);
        let camera = Camera {
            view_proj: (proj * Mat4::look_to_rh(eye, forward, Vec3::Y)).to_cols_array_2d(),
            eye: eye.to_array(),
            fog: settings.fog,
            forward: forward.to_array(),
            lamp: player.inventory.light_on() as u8 as f32,
            snap: settings.snap,
            time,
            demo: self.demo as u8 as f32,
            padding: 0.,
        };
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
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
            if let Some((buffer, count)) = &self.pickup_buffer {
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..*count, 0..1);
            }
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
