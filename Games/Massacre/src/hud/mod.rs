mod backpack;
mod icons;
mod pause;
pub use pause::PauseAction;

use crate::{inventory::SLOTS, items::Item, level::Player};
use backpack::{Action, Backpack};
use egui::{vec2, Align2, Color32, Context, FontId, LayerId, Painter, Rect};
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

const PAPER: Color32 = Color32::from_rgb(220, 220, 197);
const MUTED: Color32 = Color32::from_rgb(148, 166, 151);
const AMBER: Color32 = Color32::from_rgb(233, 165, 85);
const DARK: Color32 = Color32::from_rgb(17, 24, 23);
const LINE: Color32 = Color32::from_rgb(62, 78, 71);

pub fn slot_key(key: KeyCode) -> Option<usize> {
    use KeyCode::*;
    [Digit1, Digit2, Digit3, Digit4, Digit5]
        .iter()
        .position(|&k| k == key)
}

#[derive(Default)]
pub struct Hud {
    menu: Option<Backpack>,
    paused: bool,
    pause_action: Option<PauseAction>,
    pub fullscreen: bool,
    selected_slot: Option<usize>,
    notice: Option<(String, Instant)>,
}

impl Hud {
    pub fn is_open(&self) -> bool {
        self.paused || self.menu.is_some()
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn pause(&mut self) {
        self.menu = None;
        self.notice = None;
        self.paused = true;
    }

    pub fn pause_menu(&mut self, ctx: &Context) {
        self.pause_action = pause::draw(ctx, self.fullscreen).or(self.pause_action);
    }

    pub fn take_action(&mut self) -> Option<PauseAction> {
        if self.menu.as_ref().is_some_and(|m| m.close_requested) {
            return Some(PauseAction::Resume);
        }
        self.pause_action.take()
    }

    pub fn open(&mut self, captured: bool) {
        self.menu = Some(Backpack::new(captured));
        self.notice = None;
    }

    pub fn close(&mut self) -> bool {
        if self.paused {
            self.paused = false;
            self.pause_action = None;
            return true;
        }
        self.menu.take().is_some_and(|menu| menu.captured)
    }

    pub fn menu_key(&mut self, key: KeyCode) {
        if let Some(menu) = &mut self.menu {
            menu.key(key);
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + Duration::from_millis(1500)));
    }

    pub fn collect(&mut self, player: &mut Player, id: usize) -> Option<Item> {
        match player.collect(id) {
            Ok(item) => {
                self.notify(format!("В рюкзаке  +  {}", item.name()));
                Some(item)
            }
            Err(message) => {
                self.notify(message);
                None
            }
        }
    }

    pub fn use_item(&mut self, player: &mut Player, id: usize) {
        let item = player.inventory.entry(id).0;
        match player.use_item(id) {
            Err(message) => self.notify(message),
            Ok(()) if item == Item::EnergyDrink => {
                self.clear_empty_selection(player);
                self.notify("Выносливость восстановлена");
            }
            Ok(()) => self.notice = None,
        }
    }

    fn clear_empty_selection(&mut self, player: &Player) {
        self.selected_slot = self
            .selected_slot
            .filter(|&key| player.inventory.slot(key).is_some());
    }

    fn drop_item(&mut self, player: &mut Player, id: usize) {
        match player.drop_item(id) {
            Ok(item) => {
                self.clear_empty_selection(player);
                self.notify(format!("На полу  /  {}    Посмотри вниз", item.name()));
            }
            Err(message) => self.notify(message),
        }
    }

    pub fn select_slot(&mut self, player: &Player, key: usize) {
        self.selected_slot = player.inventory.slot(key).map(|_| key);
        self.notice = None;
        if self.selected_slot.is_none() {
            self.notify("Слот пуст   /   I   Рюкзак");
        }
    }

    pub fn held(&self, player: &Player) -> Option<Item> {
        let bag = &player.inventory;
        let id = match self.selected_slot {
            Some(slot) => bag.slot(slot)?,
            None => bag.flashlight()?,
        };
        Some(bag.entry(id).0)
    }

    fn selected_item(&mut self, player: &Player) -> Option<usize> {
        let Some(id) = self
            .selected_slot
            .and_then(|slot| player.inventory.slot(slot))
        else {
            self.notify("Выбери предмет   /   1–5");
            return None;
        };
        Some(id)
    }

    pub fn use_selected(&mut self, player: &mut Player) {
        if let Some(id) = self.selected_item(player) {
            self.use_item(player, id);
        }
    }

    pub fn drop_selected(&mut self, player: &mut Player) {
        if let Some(id) = self.selected_item(player) {
            self.drop_item(player, id);
        }
    }

    pub fn controls(&self, ctx: &Context) {
        let painter = ctx.layer_painter(LayerId::background());
        let center = ctx.screen_rect().center_bottom();
        banner(
            &painter,
            center - vec2(0., 58.),
            "WASD  Ходьба    Shift  Бег    Ctrl  Присед    Q/E  Выглянуть",
        );
        banner(
            &painter,
            center - vec2(0., 28.),
            "F  Подобрать / открыть    1–5  Выбрать    ЛКМ  Использовать    G  Выбросить    T  Фонарь",
        );
        banner(
            &painter,
            center - vec2(0., 88.),
            "ЛКМ  Захват мыши    I  Рюкзак    Esc  Пауза    F11  Полный экран    R  Действие",
        );
    }

    fn message(&self) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, until)| *until > Instant::now())
            .map(|(text, _)| text.as_str())
    }

    pub fn backpack(&mut self, ctx: &Context, player: &mut Player) {
        let menu = self.menu.as_mut().unwrap();
        match menu.draw(ctx, &mut player.inventory) {
            Some(Action::Use(id)) => self.use_item(player, id),
            Some(Action::Drop(id)) => self.drop_item(player, id),
            None => {}
        }
        if let Some(text) = self.message() {
            let painter = ctx.layer_painter(LayerId::background());
            banner(
                &painter,
                ctx.screen_rect().center_top() + vec2(0., 18.),
                text,
            );
        }
    }

    pub fn gameplay(
        &self,
        ctx: &Context,
        scene: Rect,
        player: &Player,
        target: Option<crate::door::Interaction>,
        project: &crate::engine::Project,
    ) {
        let hud = ctx.layer_painter(LayerId::background());
        let size = (scene.width() / 20.).clamp(24., 44.);
        let center = scene.center_bottom() - vec2(0., size * 0.9);
        for key in 0..SLOTS {
            let slot = Rect::from_center_size(
                center + vec2((key as f32 - (SLOTS - 1) as f32 / 2.) * (size + 3.), 0.),
                vec2(size, size * 0.86),
            );
            let selected = self.selected_slot == Some(key);
            if selected {
                hud.rect_filled(slot.expand(1.5), 0., AMBER);
            }
            hud.rect_filled(
                slot,
                0.,
                if selected {
                    DARK
                } else {
                    Color32::from_black_alpha(125)
                },
            );
            hud.text(
                slot.min + vec2(3., 1.),
                Align2::LEFT_TOP,
                key + 1,
                FontId::monospace(10.),
                if selected { AMBER } else { MUTED },
            );
            if let Some(id) = player.inventory.slot(key) {
                let item = player.inventory.entry(id).0;
                icons::icon(
                    &hud,
                    slot.shrink2(vec2(5., 4.)).translate(vec2(2., 2.)),
                    item,
                    false,
                );
                if matches!(item, Item::Flashlight { on: true }) {
                    hud.rect_filled(
                        Rect::from_min_size(slot.left_bottom() - vec2(0., 2.), vec2(size, 2.)),
                        0.,
                        AMBER,
                    );
                }
            }
        }
        hud.text(
            scene.right_bottom() - vec2(22., 22.),
            Align2::RIGHT_BOTTOM,
            if self.selected_slot.is_some() && scene.width() >= 540. {
                "[ЛКМ] Использовать\n[G] Выбросить\n[I] Рюкзак"
            } else {
                "[I]  Рюкзак"
            },
            FontId::monospace(12.),
            MUTED,
        );
        if player.crouched() {
            hud.text(
                scene.left_bottom() + vec2(22., -43.),
                Align2::LEFT_BOTTOM,
                "ПРИСЕД",
                FontId::monospace(12.),
                MUTED,
            );
        }
        hud.rect_filled(
            Rect::from_center_size(scene.center(), vec2(2., 2.)),
            0.,
            PAPER,
        );
        if let Some(message) = self.message() {
            banner(&hud, center - vec2(0., size), message);
        }
        if let Some(target) = target {
            use crate::door::Interaction;
            let hint = match target {
                Interaction::Pickup(id) => {
                    format!("[F]  Подобрать   {}", player.pickups[id].item.name())
                }
                Interaction::Door(door) => {
                    format!("[F]  Открыть  ·  {}", project.rooms[door.to].name)
                }
            };
            banner(&hud, scene.center() + vec2(0., 47.), &hint);
        }
    }
}

#[test]
fn selected_slot_drops_only_its_item_and_does_not_consume_it() {
    let mut hud = Hud::default();
    let mut player = Player::new(&crate::massacre::corridor()).unwrap();
    player.inventory.insert(Item::EnergyDrink);
    hud.select_slot(&player, slot_key(KeyCode::Digit1).unwrap());
    assert!(player.inventory.light_on());
    hud.drop_selected(&mut player);
    assert!(player.inventory.flashlight().is_none());
    assert_eq!(player.inventory.slot(1), Some(0));
    assert!(hud.selected_slot.is_none());
    let id = player.look_at_closest_pickup();
    hud.collect(&mut player, id);
    assert!(player.inventory.light_on());

    hud.select_slot(&player, slot_key(KeyCode::Digit2).unwrap());
    hud.select_slot(&player, slot_key(KeyCode::Digit5).unwrap());
    hud.drop_selected(&mut player);
    assert!(player.nearby().is_none());
    hud.select_slot(&player, slot_key(KeyCode::Digit2).unwrap());
    hud.drop_selected(&mut player);
    let id = player.look_at_closest_pickup();
    assert_eq!(player.collect(id), Ok(Item::EnergyDrink));
}

#[test]
fn pause_buttons_fire_once_on_release() {
    use egui::{pos2, Event, Modifiers, PointerButton, RawInput};
    let ctx = Context::default();
    let mut hud = Hud::default();
    hud.open(true);
    hud.pause();
    for (y, action) in [
        (204., Some(PauseAction::ToggleFullscreen)),
        (264., None),
        (324., Some(PauseAction::Quit)),
        (144., Some(PauseAction::Resume)),
    ] {
        let pos = pos2(213., y);
        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(426., 400.))),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| hud.pause_menu(ctx));
            assert!(hud.paused());
            assert_eq!(hud.take_action(), if pressed { None } else { action });
            assert_eq!(hud.take_action(), None);
        }
    }
    assert!(hud.close());
    assert!(!hud.is_open());
}

#[test]
fn drop_last_item_close_empty_backpack_and_collect_again() {
    use egui::{pos2, Event, Modifiers, PointerButton, RawInput};
    let ctx = Context::default();
    let mut hud = Hud::default();
    let mut player = Player::new(&crate::massacre::corridor()).unwrap();
    hud.open(true);
    let mut click = |pos, player: &mut Player| {
        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 540.))),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| hud.backpack(ctx, player));
        }
    };
    click(pos2(710., 443.), &mut player);
    assert_eq!(player.inventory.entries().count(), 0);
    assert!(!player.inventory.light_on());
    click(pos2(720., 54.), &mut player);
    assert_eq!(hud.take_action(), Some(PauseAction::Resume));
    assert!(hud.close());
    let id = player.look_at_closest_pickup();
    hud.collect(&mut player, id);
    assert!(player.inventory.light_on());
    assert!(player.nearby().is_none());
}

fn banner(hud: &Painter, center: egui::Pos2, text: &str) {
    let galley = hud.layout_no_wrap(text.into(), FontId::monospace(14.), PAPER);
    let rect = Rect::from_center_size(center, galley.size());
    hud.rect_filled(rect.expand2(vec2(12., 6.)), 0., DARK);
    hud.galley(rect.min, galley, PAPER);
}
