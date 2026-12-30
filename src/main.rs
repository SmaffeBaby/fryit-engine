#[path = "../Engine/mod.rs"]
mod engine;
use engine::{Action, Project};
mod door;
mod door_animation;
mod hud;
mod importer;
mod inventory;
mod items;
mod level;
#[path = "../Games/Massacre/mod.rs"]
mod massacre;
mod render;

use door::{Door, Interaction, RoomItems, Scene};
use door_animation::View;
use kira::AudioManager;
use level::Player;
use render::{Renderer, Settings};
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

struct Game {
    project: Project,
    area: Option<usize>,
    stage: usize,
    window: Arc<Window>,
    renderer: Renderer,
    player: Player,
    hud: hud::Hud,
    settings: Settings,
    keys: HashSet<KeyCode>,
    captured: bool,
    scene_time: Duration,
    last: Instant,
    accumulator: f32,
    audio: Option<AudioManager>,
    doors: Vec<Door>,
    room_items: RoomItems,
    gate_sound: Option<kira::sound::static_sound::StaticSoundHandle>,
    transition: Option<(Door, f32)>,
    notice: Option<(String, Instant)>,
}

impl Game {
    fn new(
        events: &ActiveEventLoop,
        scene: Scene,
        project: Project,
    ) -> Result<Self, Box<dyn std::error::Error>> {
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
            area: scene.area,
            stage: project.first,
            project,
            window,
            renderer,
            player: scene.player,
            doors: scene.doors,
            room_items: RoomItems::default(),
            gate_sound: None,
            transition: None,
            notice: None,
            hud: hud::Hud::default(),
            settings: Settings::default(),
            keys: HashSet::new(),
            captured: false,
            scene_time: Duration::ZERO,
            last: Instant::now(),
            accumulator: 0.,
            audio,
        })
    }

    fn act(&mut self, action: Action) {
        if let Some(area) = self.area {
            self.project.advance(&mut self.stage, area, action);
        }
    }

    fn toggle_fullscreen(&self) {
        let mode = self
            .window
            .fullscreen()
            .is_none()
            .then_some(winit::window::Fullscreen::Borderless(None));
        self.window.set_fullscreen(mode);
    }

    fn capture(&mut self, capture: bool) {
        self.keys.clear();
        self.player.reset_lean();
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

    fn target(&self) -> Option<Interaction> {
        Interaction::target(&self.player, &self.doors)
    }

    fn use_door(&mut self, door: Door) {
        self.keys.clear();
        self.player.reset_lean();
        self.accumulator = 0.;
        self.transition = Some((door, 0.));
        if let Some(audio) = &mut self.audio {
            match audio.play(door_animation::sound()) {
                Ok(handle) => self.gate_sound = Some(handle),
                Err(e) => eprintln!("Door audio: {e}"),
            }
        }
    }

    fn update(&mut self, dt: f32) -> View {
        if let Some((door, elapsed)) = self.transition {
            let time = elapsed + dt;
            // Commit the destination only when the camera is fully in the dark.
            if elapsed < door_animation::CROSSING && time >= door_animation::CROSSING {
                match door.enter(&self.project, &mut self.player, &mut self.room_items) {
                    Ok(scene) => {
                        self.renderer.set_scene(&scene);
                        self.player = scene.player;
                        self.doors = scene.doors;
                        self.area = scene.area;
                        self.act(Action::Enter);
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", self.project.rooms[door.to].name);
                        self.notice = Some((
                            format!("Не удалось открыть {}", self.project.rooms[door.to].name),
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
            self.gate_sound = None;
        }
        self.accumulator += dt;
        self.walk(dt);
        View::Play(self.target())
    }

    fn walk(&mut self, dt: f32) {
        let held = |key| self.keys.contains(&key) as i32;
        let forward = self.player.forward();
        let direction = forward * (held(KeyCode::KeyW) - held(KeyCode::KeyS)) as f32
            + forward.cross(glam::Vec3::Y) * (held(KeyCode::KeyD) - held(KeyCode::KeyA)) as f32;
        let sprint =
            self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
        let lean = (held(KeyCode::KeyE) - held(KeyCode::KeyQ)) as f32;
        const DT: f32 = 1. / 60.;
        if self.hud.is_open() {
            self.accumulator = 0.;
        }
        while self.accumulator >= DT {
            self.player.step(direction, sprint, DT);
            self.accumulator -= DT;
        }
        self.player.update_lean(lean, dt);
    }

    fn redraw(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed = now - self.last;
        let dt = if self.hud.paused() {
            0.
        } else {
            self.scene_time += elapsed;
            elapsed.as_secs_f32().min(0.1)
        };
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
        self.hud.fullscreen = self.window.fullscreen().is_some();
        match self.renderer.draw(
            &self.window,
            &mut self.player,
            &mut self.hud,
            &mut self.settings,
            render::FrameState {
                project: &self.project,
                area: self.area,
                stage: self.stage,
                time: self.scene_time.as_secs_f32(),
                captured: self.captured,
                view,
            },
        ) {
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                let size = self.window.inner_size();
                self.renderer.resize(size.width, size.height);
            }
            Err(wgpu::SurfaceError::OutOfMemory) => events.exit(),
            Err(e) => eprintln!("{e}"),
            Ok(()) => {}
        }
        match self.hud.take_action() {
            Some(hud::PauseAction::Quit) => events.exit(),
            Some(hud::PauseAction::ToggleFullscreen) => self.toggle_fullscreen(),
            Some(hud::PauseAction::Resume) => {
                if self.hud.paused() {
                    if let Some(sound) = &mut self.gate_sound {
                        sound.resume(Default::default());
                    }
                }
                let restore = self.hud.close();
                self.capture(restore);
            }
            None => {}
        }
    }
}

struct App {
    scene: Option<(Scene, Project)>,
    game: Option<Game>,
    error: Option<Box<dyn std::error::Error>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Some((world, project)) = self.scene.take() {
            match Game::new(events, world, project) {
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
        if game.hud.is_open() {
            let _ = game.renderer.input.on_window_event(&game.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Focused(false) => {
                if !game.hud.paused() {
                    game.hud.close();
                }
                game.capture(false);
            }
            WindowEvent::Resized(size) => game.renderer.resize(size.width, size.height),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } if !game.hud.is_open() && game.transition.is_none() => {
                if game.captured {
                    game.hud.use_selected(&mut game.player);
                } else {
                    game.capture(true);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if !event.state.is_pressed() {
                    game.keys.remove(&key);
                } else if !event.repeat {
                    match key {
                        KeyCode::F11 => game.toggle_fullscreen(),
                        _ if game.hud.paused() => {}
                        KeyCode::Escape => {
                            game.hud.pause();
                            if let Some(sound) = &mut game.gate_sound {
                                sound.pause(Default::default());
                            }
                            game.capture(false);
                        }
                        _ if game.transition.is_some() => {}
                        KeyCode::KeyI if game.hud.is_open() => {
                            let restore = game.hud.close();
                            game.capture(restore);
                        }
                        _ if game.hud.is_open() => game.hud.menu_key(key),
                        KeyCode::KeyI => {
                            game.hud.open(game.captured);
                            game.capture(false);
                        }
                        KeyCode::ControlLeft if game.captured => game.player.toggle_crouch(),
                        KeyCode::ShiftLeft | KeyCode::ShiftRight if game.captured => {
                            game.player.stand_for_sprint();
                            game.keys.insert(key);
                        }
                        KeyCode::KeyT => {
                            if let Some(id) = game.player.inventory.flashlight() {
                                game.hud.use_item(&mut game.player, id);
                            }
                        }
                        KeyCode::KeyR if game.captured => game.act(Action::Interact),
                        KeyCode::KeyF if game.captured => match game.target() {
                            Some(Interaction::Door(door)) => game.use_door(door),
                            Some(Interaction::Pickup(id)) => {
                                if let Some(item) = game.hud.collect(&mut game.player, id) {
                                    game.act(match item {
                                        items::Item::EnergyDrink => Action::Drink,
                                        items::Item::Flashlight { .. } => Action::Lamp,
                                    });
                                }
                            }
                            None => {}
                        },
                        KeyCode::KeyG => game.hud.drop_selected(&mut game.player),
                        _ => {
                            if let Some(slot) = hud::slot_key(key) {
                                game.hud.select_slot(&game.player, slot);
                            } else if game.captured {
                                game.keys.insert(key);
                            }
                        }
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
    #[cfg(feature = "studio")]
    if path.as_deref() == Some(std::ffi::OsStr::new("--studio"))
        || (cfg!(target_os = "macos")
            && std::env::current_exe()?.ends_with("Fryit Studio.app/Contents/MacOS/Fryit Studio"))
    {
        return engine::launch();
    }
    let project = Project::load()?;
    let scene = Scene::load(&project, path.as_deref().map(std::path::Path::new))?;
    let mut app = App {
        scene: Some((scene, project)),
        game: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
