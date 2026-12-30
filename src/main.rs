mod door;
mod door_animation;
mod importer;
mod level;
#[path = "../Games/Massacre/mod.rs"]
mod massacre;
mod render;

use door::{Door, Scene};
use door_animation::View;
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
    audio: Option<AudioManager>,
    doors: Vec<Door>,
    transition: Option<(Door, f32)>,
    notice: Option<(String, Instant)>,
}

impl Game {
    fn new(events: &ActiveEventLoop, scene: Scene) -> Result<Self, Box<dyn std::error::Error>> {
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Fryit Engine / Massacre")
                    .with_inner_size(LogicalSize::new(960, 720)),
            )?,
        );
        let renderer = pollster::block_on(Renderer::new(window.clone(), &scene))?;
        let audio = massacre::ventilation();
        if audio.is_none() {
            eprintln!("Audio unavailable");
        }
        Ok(Self {
            window,
            renderer,
            player: scene.player,
            doors: scene.doors,
            transition: None,
            notice: None,
            settings: Settings::default(),
            keys: HashSet::new(),
            captured: false,
            start: Instant::now(),
            last: Instant::now(),
            accumulator: 0.,
            audio,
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

    fn nearby(&self) -> Option<Door> {
        self.doors
            .iter()
            .copied()
            .find(|door| door.in_reach(&self.player))
    }

    fn use_door(&mut self) {
        if let Some(door) = self.nearby() {
            self.keys.clear();
            self.accumulator = 0.;
            self.transition = Some((door, 0.));
            if let Some(audio) = &mut self.audio {
                if let Err(e) = audio.play(door_animation::sound()) {
                    eprintln!("Door audio: {e}");
                }
            }
        }
    }

    fn update(&mut self, dt: f32) -> View {
        if let Some((door, elapsed)) = self.transition {
            let time = elapsed + dt;
            // Commit the destination only when the camera is fully in the dark.
            if elapsed < door_animation::CROSSING && time >= door_animation::CROSSING {
                match door.enter(&self.player) {
                    Ok(scene) => {
                        self.renderer.set_scene(&scene);
                        self.player = scene.player;
                        self.doors = scene.doors;
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", door.to.name());
                        self.notice = Some((
                            format!("Не удалось открыть {}", door.to.name()),
                            Instant::now(),
                        ));
                    }
                }
                self.last = Instant::now();
            }
            if time < door_animation::END {
                self.transition = Some((door, time));
                return door_animation::view(door, time);
            }
            self.transition = None;
        }
        self.accumulator += dt;
        self.walk();
        View::Play(self.nearby())
    }

    fn walk(&mut self) {
        let held = |key| self.keys.contains(&key) as i32;
        let forward = self.player.forward();
        let direction = forward * (held(KeyCode::KeyW) - held(KeyCode::KeyS)) as f32
            + forward.cross(glam::Vec3::Y) * (held(KeyCode::KeyD) - held(KeyCode::KeyA)) as f32;
        let sprint =
            self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        const DT: f32 = 1. / 60.;
        while self.accumulator >= DT {
            self.player.step(direction, sprint, DT);
            self.accumulator -= DT;
        }
    }

    fn redraw(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        let view = self.update(dt);
        if let Some((message, since)) = &self.notice {
            if since.elapsed().as_secs_f32() < 4. {
                self.window.set_title(message);
            } else {
                self.window.set_title("Fryit Engine / Massacre");
                self.notice = None;
            }
        }
        match self.renderer.draw(
            &self.window,
            &self.player,
            &mut self.settings,
            self.start.elapsed().as_secs_f32(),
            self.captured,
            view,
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
    scene: Option<Scene>,
    game: Option<Game>,
    error: Option<Box<dyn std::error::Error>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Some(world) = self.scene.take() {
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
            if game.captured && game.transition.is_none() {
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
                        _ if game.transition.is_some() => {}
                        KeyCode::KeyE if game.captured => game.use_door(),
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
    let scene = Scene::load(path.as_deref().map(std::path::Path::new))?;
    let mut app = App {
        scene: Some(scene),
        game: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
