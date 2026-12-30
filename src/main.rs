mod level;
mod render;

use kira::{sound::static_sound::StaticSoundData, AudioManager, Frame};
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

fn ventilation() -> Option<AudioManager> {
    let mut manager = AudioManager::new(Default::default()).ok()?;
    let mut seed = 1u32;
    let mut air = 0.;
    let frames = (0..48000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            air = air * 0.97 + (seed as f32 / u32::MAX as f32 - 0.5) * 0.009;
            Frame::from_mono(air)
        })
        .collect();
    let sound = StaticSoundData {
        sample_rate: 24000,
        frames,
        settings: Default::default(),
        slice: None,
    };
    manager.play(sound.loop_region(..)).ok()?;
    Some(manager)
}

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
    fn new(events: &ActiveEventLoop) -> Result<Self, Box<dyn std::error::Error>> {
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Fryit Engine / Service Corridor")
                    .with_inner_size(LogicalSize::new(960, 720)),
            )?,
        );
        let world = level::corridor();
        let renderer = pollster::block_on(Renderer::new(window.clone(), &world))?;
        let audio = ventilation();
        if audio.is_none() {
            eprintln!("Audio unavailable");
        }
        Ok(Self {
            window,
            renderer,
            player: Player::new(&world),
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
        const DT: f32 = 1. / 60.;
        while self.accumulator >= DT {
            self.player.step(direction, DT);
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

#[derive(Default)]
struct App(Option<Game>);

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.0
            .get_or_insert_with(|| Game::new(events).expect("Cannot start Fryit"));
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(game), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.0, event) {
            if game.captured {
                game.player.yaw += x as f32 * 0.0025;
                game.player.pitch = (game.player.pitch - y as f32 * 0.0025).clamp(-1.5, 1.5);
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(game) = self.0.as_mut() else { return };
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
        if let Some(game) = &self.0 {
            game.window.request_redraw();
        }
    }
}

fn main() -> Result<(), winit::error::EventLoopError> {
    EventLoop::new()?.run_app(&mut App::default())
}
