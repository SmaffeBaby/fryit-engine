use super::{icons, slot_key, AMBER, DARK, LINE, MUTED, PAPER};
use crate::{
    inventory::{Inventory, Placement, COLS, ROWS, SLOTS},
    items::Item,
};
use egui::{pos2, vec2, Align2, Color32, Context, FontId, LayerId, Painter, Pos2, Rect};
use winit::keyboard::KeyCode;

const CELL: f32 = 56.;
const TILE: Color32 = Color32::from_rgb(34, 45, 41);
const RED: Color32 = Color32::from_rgb(213, 106, 76);

pub(super) enum Action {
    Use(usize),
    Drop(usize),
}

struct Drag {
    id: usize,
    rotated: bool,
    grab: [usize; 2],
}

pub struct Backpack {
    pub captured: bool,
    pub close_requested: bool,
    selected: usize,
    drag: Option<Drag>,
    assign: Option<usize>,
    rotate: bool,
}

impl Backpack {
    pub fn new(captured: bool) -> Self {
        Self {
            captured,
            close_requested: false,
            selected: 0,
            drag: None,
            assign: None,
            rotate: false,
        }
    }

    pub fn key(&mut self, key: KeyCode) {
        if key == KeyCode::KeyR {
            self.rotate = true;
        } else if let Some(slot) = slot_key(key) {
            self.assign = Some(slot);
        }
    }

    pub fn draw(&mut self, ctx: &Context, bag: &mut Inventory) -> Option<Action> {
        let count = bag.entries().count();
        self.selected = self.selected.min(count.saturating_sub(1));
        let screen = ctx.screen_rect();
        let scale = (screen.size() / vec2(800., 540.)).min_elem().min(1.6);
        let canvas = Canvas {
            paint: ctx.layer_painter(LayerId::background()),
            origin: screen.center() - vec2(400., 270.) * scale,
            scale,
        };
        let c = &canvas;
        let (pointer, pressed, released, right, down) = ctx.input(|i| {
            let p = &i.pointer;
            (
                p.interact_pos(),
                p.primary_pressed(),
                p.primary_released(),
                p.secondary_pressed(),
                p.primary_down(),
            )
        });
        let mouse = pointer
            .map(|p| ((p - c.origin) / scale).to_pos2())
            .unwrap_or(Pos2::ZERO);
        let grid = rect(40., 96., COLS as f32 * CELL, ROWS as f32 * CELL);
        let cell = |p: Pos2| {
            let offset = (p - grid.min) / CELL;
            [offset.x.floor() as usize, offset.y.floor() as usize]
        };
        let hovered = grid.contains(mouse).then(|| bag.at(cell(mouse))).flatten();
        let slots: [_; SLOTS] = std::array::from_fn(|i| rect(40. + 91. * i as f32, 416., 84., 52.));
        let slot = slots.iter().position(|r| r.contains(mouse));
        let button = rect(534., 416., 108., 52.);
        let discard = rect(650., 416., 110., 52.);
        let close = rect(685., 36., 75., 36.);
        let mut action = None;
        if pressed {
            if close.contains(mouse) {
                self.close_requested = true;
            } else if count == 0 {
                // An empty backpack still supports closing with the mouse.
                self.drag = None;
            } else if let Some(id) = hovered {
                self.selected = id;
                let (_, place) = bag.entry(id);
                let [x, y] = cell(mouse);
                self.drag = Some(Drag {
                    id,
                    rotated: place.rotated,
                    grab: [x - place.origin[0], y - place.origin[1]],
                });
            } else if let Some(key) = slot {
                bag.bind(self.selected, key);
            } else if button.contains(mouse) {
                action = Some(Action::Use(self.selected));
            } else if discard.contains(mouse) {
                action = Some(Action::Drop(self.selected));
            }
        }
        if right {
            self.drag = None;
            action = hovered
                .or_else(|| slot.and_then(|key| bag.slot(key)))
                .map(Action::Use);
        }
        if let Some(key) = self.assign.take().filter(|_| count > 0) {
            self.selected = self
                .drag
                .as_ref()
                .map(|d| d.id)
                .or(hovered)
                .unwrap_or(self.selected);
            bag.bind(self.selected, key);
        }
        if std::mem::take(&mut self.rotate) && count > 0 {
            if let Some(drag) = &mut self.drag {
                drag.rotated = !drag.rotated;
                drag.grab.swap(0, 1);
            } else {
                self.selected = hovered.unwrap_or(self.selected);
                let (_, mut place) = bag.entry(self.selected);
                place.rotated = !place.rotated;
                bag.relocate(self.selected, place);
            }
        }

        // The original placement stays reserved until a valid drop is committed.
        let preview = self.drag.as_ref().map(|drag| {
            let [x, y] = cell(mouse);
            let [dx, dy] = drag.grab;
            let place = Placement {
                origin: [x.saturating_sub(dx), y.saturating_sub(dy)],
                rotated: drag.rotated,
            };
            let item = bag.entry(drag.id).0;
            let valid =
                grid.contains(mouse) && x >= dx && y >= dy && bag.fits(drag.id, item, place);
            if released {
                if let Some(key) = slot {
                    bag.bind(drag.id, key);
                } else if valid {
                    bag.relocate(drag.id, place);
                }
            }
            let start = grid.min + vec2(x as f32 - dx as f32, y as f32 - dy as f32) * CELL;
            (start, item, drag.rotated, valid)
        });
        if released || !down {
            self.drag = None;
        }

        c.paint
            .rect_filled(screen, 0., Color32::from_black_alpha(172));
        c.fill(rect(16., 16., 768., 508.), DARK);
        for x in [24., 772.] {
            for y in [24., 512.] {
                c.fill(rect(x, y, 4., 4.), LINE);
            }
        }
        c.fill(rect(40., 40., 5., 30.), AMBER);
        c.text(57., 36., 27., PAPER, "РЮКЗАК");
        let used: usize = bag
            .entries()
            .map(|(_, (item, p))| item.size(p.rotated).iter().product::<usize>())
            .sum();
        c.text(
            358.,
            48.,
            13.,
            MUTED,
            format!("{:02} / {}  ЯЧЕЕК", used, COLS * ROWS),
        );
        c.text(534., 48., 13., MUTED, "СНАРЯЖЕНИЕ");
        c.fill(close, if close.contains(mouse) { LINE } else { TILE });
        c.text(698., 45., 14., AMBER, "[I]  ×");
        c.fill(rect(40., 80., 720., 1.), LINE);
        self.draw_grid(c, bag, grid, hovered);
        self.draw_slots(c, bag, slots, slot);
        if count == 0 {
            c.text(534., 110., 18., MUTED, "Рюкзак пуст");
            c.text(
                534.,
                154.,
                14.,
                PAPER,
                "Наведи взгляд на предмет\nи нажми F в игре.",
            );
        } else {
            self.draw_details(c, bag, button, mouse);
            c.fill(discard, if discard.contains(mouse) { RED } else { TILE });
            c.text(
                659.,
                432.,
                14.,
                if discard.contains(mouse) { DARK } else { RED },
                "Выбросить",
            );
        }
        c.text(
            40.,
            489.,
            13.,
            MUTED,
            "ЛКМ  Переместить    R  Повернуть    1–5  Назначить    ПКМ  Использовать    I  Закрыть",
        );
        if let Some((start, item, rotated, valid)) = preview.filter(|_| down && slot.is_none()) {
            c.tile(start, item, rotated, if valid { AMBER } else { RED });
        }
        if action.is_some() {
            self.drag = None;
        }
        action
    }

    fn draw_grid(&self, c: &Canvas, bag: &Inventory, grid: Rect, hovered: Option<usize>) {
        for y in 0..ROWS {
            for x in 0..COLS {
                let start = grid.min + vec2(x as f32, y as f32) * CELL;
                let r = Rect::from_min_size(start, vec2(CELL, CELL));
                c.fill(r.shrink(1.), TILE);
                c.fill(r.shrink(2.), Color32::from_rgb(25, 34, 32));
                c.fill(Rect::from_center_size(r.center(), vec2(2., 2.)), LINE);
            }
        }
        for (id, (item, place)) in bag.entries() {
            if self.drag.as_ref().is_some_and(|d| d.id == id) {
                continue;
            }
            let [x, y] = place.origin;
            let start = grid.min + vec2(x as f32, y as f32) * CELL;
            let edge = if self.selected == id {
                AMBER
            } else if hovered == Some(id) {
                PAPER
            } else {
                LINE
            };
            c.tile(start, item, place.rotated, edge);
            if let Some(key) = bag.shortcut(id) {
                c.text(
                    start.x + 6.,
                    start.y + 4.,
                    11.,
                    PAPER,
                    format!("{}", key + 1),
                );
            }
        }
    }

    fn draw_slots(
        &self,
        c: &Canvas,
        bag: &Inventory,
        slots: [Rect; SLOTS],
        hovered: Option<usize>,
    ) {
        c.text(40., 390., 12., MUTED, "БЫСТРЫЙ ДОСТУП");
        for (i, &r) in slots.iter().enumerate() {
            let active = bag.slot(i) == Some(self.selected);
            c.fill(r, if hovered == Some(i) { LINE } else { TILE });
            c.text(
                r.min.x + 6.,
                r.min.y + 5.,
                13.,
                if active { AMBER } else { MUTED },
                (i + 1).to_string(),
            );
            if let Some(id) = bag.slot(i) {
                c.icon(
                    r.shrink2(vec2(14., 6.)).translate(vec2(6., 0.)),
                    bag.entry(id).0,
                    false,
                );
            }
            if active {
                c.fill(rect(r.left(), r.bottom() - 2., r.width(), 2.), AMBER);
            }
        }
    }

    fn draw_details(&self, c: &Canvas, bag: &Inventory, button: Rect, mouse: Pos2) {
        let (item, place) = bag.entry(self.selected);
        let [w, h] = item.size(place.rotated);
        c.fill(rect(534., 96., 226., 142.), TILE);
        for x in [542., 744.] {
            for y in [104., 228.] {
                c.fill(rect(x, y, 8., 2.), MUTED);
            }
        }
        c.icon(rect(554., 114., 186., 106.), item, false);
        c.text(534., 254., 21., PAPER, item.name());
        c.text(
            534.,
            289.,
            13.,
            AMBER,
            format!("{} × {}   /   {} яч.", w, h, w * h),
        );
        let (info, action) = match item {
            Item::Flashlight { on: true } => ("Свет включён", "Выключить"),
            Item::Flashlight { on: false } => ("Свет выключен", "Включить"),
            Item::EnergyDrink => ("Восполняет запас\nвыносливости целиком", "Выпить"),
        };
        c.text(534., 322., 14., MUTED, info);
        c.fill(button, if button.contains(mouse) { PAPER } else { AMBER });
        c.text(544., 432., 14., DARK, action);
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

#[test]
fn drag_rotates_around_grabbed_cell_and_can_bind_to_hotbar() {
    use egui::{Event, Modifiers, PointerButton, RawInput};
    let ctx = Context::default();
    let mut menu = Backpack::new(true);
    let mut bag = Inventory::default();
    let mut frame = |menu: &mut Backpack, pos: Pos2, pressed: bool| {
        let input = RawInput {
            screen_rect: Some(rect(0., 0., 800., 540.)),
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
        let output = ctx.run(input, |ctx| {
            menu.draw(ctx, &mut bag);
        });
        assert!(!ctx
            .tessellate(output.shapes, output.pixels_per_point)
            .is_empty());
    };
    frame(&mut menu, pos2(124., 124.), true);
    menu.key(KeyCode::KeyR);
    frame(&mut menu, pos2(292., 236.), false);
    frame(&mut menu, pos2(292., 236.), true);
    frame(&mut menu, pos2(448., 442.), false);
    assert_eq!(
        bag.entry(0).1,
        Placement {
            origin: [4, 1],
            rotated: true
        }
    );
    assert_eq!(bag.slot(4), Some(0));
    assert_eq!(bag.slot(0), None);
}

// Layout in logical coordinates, with the same scale for hit testing and painting.
struct Canvas {
    paint: Painter,
    origin: Pos2,
    scale: f32,
}

impl Canvas {
    fn screen(&self, r: Rect) -> Rect {
        Rect::from_min_size(
            self.origin + r.min.to_vec2() * self.scale,
            r.size() * self.scale,
        )
    }

    fn fill(&self, r: Rect, color: Color32) {
        self.paint.rect_filled(self.screen(r), 0., color);
    }

    fn text(&self, x: f32, y: f32, size: f32, color: Color32, text: impl ToString) {
        self.paint.text(
            self.origin + vec2(x, y) * self.scale,
            Align2::LEFT_TOP,
            text.to_string(),
            FontId::monospace(size * self.scale),
            color,
        );
    }

    fn icon(&self, r: Rect, item: Item, rotated: bool) {
        icons::icon(&self.paint, self.screen(r), item, rotated);
    }

    fn tile(&self, start: Pos2, item: Item, rotated: bool, edge: Color32) {
        let [w, h] = item.size(rotated);
        let bounds = Rect::from_min_size(start, vec2(w as f32, h as f32) * CELL);
        self.fill(bounds.shrink(1.), edge);
        self.fill(bounds.shrink(3.), Color32::from_rgb(46, 61, 54));
        for i in 1..w.max(h) {
            let offset = i as f32 * CELL;
            let tick = if w > h {
                rect(start.x + offset, bounds.bottom() - 8., 2., 5.)
            } else {
                rect(bounds.right() - 8., start.y + offset, 5., 2.)
            };
            self.fill(tick, edge);
        }
        self.icon(bounds.shrink(11.), item, rotated);
    }
}
