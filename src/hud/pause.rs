use super::{AMBER, DARK, LINE, MUTED, PAPER};
use egui::{vec2, Align2, Color32, Context, CursorIcon, FontId, LayerId, Rect};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PauseAction {
    Resume,
    ToggleFullscreen,
    Quit,
}

pub(super) fn draw(ctx: &Context, fullscreen: bool) -> Option<PauseAction> {
    let screen = ctx.screen_rect();
    let scale = (screen.size() / vec2(426., 400.)).min_elem().min(1.3);
    let panel = Rect::from_center_size(screen.center(), vec2(386., 352.) * scale);
    let paint = ctx.layer_painter(LayerId::background());
    paint.rect_filled(screen, 0., Color32::from_black_alpha(155));
    paint.rect_filled(panel, 0., DARK);
    let origin = panel.min + vec2(26., 26.) * scale;
    let strip = |y, w, h| Rect::from_min_size(origin + vec2(0., y) * scale, vec2(w, h) * scale);
    paint.rect_filled(strip(0., 5., 30.), 0., AMBER);
    paint.text(
        origin + vec2(16., 15.) * scale,
        Align2::LEFT_CENTER,
        "ПАУЗА",
        FontId::monospace(26. * scale),
        PAPER,
    );
    paint.rect_filled(strip(48., 334., 1.), 0., LINE);

    let mut clicked = None;
    let mode = if fullscreen {
        "В оконный режим"
    } else {
        "На весь экран"
    };
    let rows = [
        ("Продолжить", Some(PauseAction::Resume)),
        (mode, Some(PauseAction::ToggleFullscreen)),
        ("Вернуться в меню", None),
        ("Выйти из игры", Some(PauseAction::Quit)),
    ];
    for (index, (label, action)) in rows.into_iter().enumerate() {
        let row = strip(68. + index as f32 * 60., 334., 52.);
        let hovered = action.is_some()
            && ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| row.contains(p)));
        if hovered {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
            if ctx.input(|i| i.pointer.primary_clicked()) {
                clicked = action;
            }
        }
        let (fill, ink) = match (hovered, index) {
            (true, _) => (PAPER, DARK),
            (_, 0) => (AMBER, DARK),
            (_, 1 | 3) => (Color32::from_rgb(28, 37, 34), PAPER),
            _ => (Color32::from_rgb(28, 37, 34), MUTED),
        };
        paint.rect_filled(row, 0., fill);
        paint.text(
            row.left_center() + vec2(18., 0.) * scale,
            Align2::LEFT_CENTER,
            label,
            FontId::monospace(18. * scale),
            ink,
        );
    }
    clicked
}
