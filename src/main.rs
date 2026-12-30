mod importer;
mod level;
#[path = "../Games/Massacre/mod.rs"]
mod massacre;
mod render;

use kira::AudioManager;
use level::Player;
use render::{Renderer, Settings};
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

struct Game {
    window: Arc<Window>,
    renderer: Renderer,
    player: Player,
    settings: Settings,
    keys: HashSet<KeyCode>,
    captured: bool,
    start: Instant,
    last: Instant,
    accumulator: f32,
    _audio: Option<AudioManager>,
}

impl Game {
    fn new(
        events: &ActiveEventLoop,
        world: hecs::World,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let player = Player::new(&world)?;
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Fryit Engine / Massacre")
                    .with_inner_size(LogicalSize::new(960, 720)),
            )?,
        );
        let renderer = pollster::block_on(Renderer::new(window.clone(), &world))?;
        let audio = massacre::ventilation();
        if audio.is_none() {
            eprintln!("Audio unavailable");
        }
        Ok(Self {
            window,
            renderer,
            player,
            settings: Settings::default(),
            keys: HashSet::new(),
            captured: false,
            start: Instant::now(),
            last: Instant::now(),
            accumulator: 0.,
            _audio: audio,
        })
    }

    fn capture(&mut self, capture: bool) {
        self.keys.clear();
        self.captured = capture
            && self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
                .is_ok();
        if !self.captured {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!self.captured);
    }

    fn redraw(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        self.accumulator += (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let held = |key| self.keys.contains(&key) as i32;
        let forward = self.player.forward();
        let direction = forward * (held(KeyCode::KeyW) - held(KeyCode::KeyS)) as f32
            + forward.cross(glam::Vec3::Y) * (held(KeyCode::KeyD) - held(KeyCode::KeyA)) as f32;
        let sprint = self.keys.contains(&KeyCode::ShiftLeft)
            || self.keys.contains(&KeyCode::ShiftRight);
        const DT: f32 = 1. / 60.;
        while self.accumulator >= DT {
            self.player.step(direction, sprint, DT);
            self.accumulator -= DT;
        }
        match self.renderer.draw(
            &self.window,
            &self.player,
            &mut self.settings,
            self.start.elapsed().as_secs_f32(),
            self.captured,
        ) {
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                let size = self.window.inner_size();
                self.renderer.resize(size.width, size.height);
            }
            Err(wgpu::SurfaceError::OutOfMemory) => events.exit(),
            Err(e) => eprintln!("{e}"),
            Ok(()) => {}
        }
    }
}

struct App {
    world: Option<hecs::World>,
    game: Option<Game>,
    error: Option<Box<dyn std::error::Error>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Some(world) = self.world.take() {
            match Game::new(events, world) {
                Ok(game) => self.game = Some(game),
                Err(error) => {
                    self.error = Some(error);
                    events.exit();
                }
            }
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(game), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.game, event) {
            if game.captured {
                game.player.yaw += x as f32 * 0.0025;
                game.player.pitch = (game.player.pitch - y as f32 * 0.0025).clamp(-1.5, 1.5);
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        if game.settings.editor {
            let _ = game.renderer.input.on_window_event(&game.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Focused(false) => game.capture(false),
            WindowEvent::Resized(size) => game.renderer.resize(size.width, size.height),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } if !game.settings.editor => game.capture(true),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if !event.state.is_pressed() {
                    game.keys.remove(&key);
                } else if !event.repeat {
                    match key {
                        KeyCode::Escape => game.capture(false),
                        KeyCode::F1 => {
                            game.settings.editor = !game.settings.editor;
                            game.capture(!game.settings.editor);
                        }
                        KeyCode::KeyF => game.settings.flashlight ^= true,
                        _ if game.captured => {
                            game.keys.insert(key);
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => game.redraw(events),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(game) = &self.game {
            game.window.request_redraw();
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("Usage: cargo run -- [name | scene.glb | scene.gltf]".into());
    }
    let world = match path {
        Some(path) => {
            let path = massacre::scene_path(std::path::Path::new(&path));
            importer::load(&path).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => massacre::corridor(),
    };
    let mut app = App {
        world: Some(world),
        game: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
