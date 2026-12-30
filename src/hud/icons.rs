use crate::items::Item;
use egui::{vec2, Color32, Painter, Rect};

// Draw in a small integer grid so the silhouettes survive at hotbar scale.
pub fn icon(painter: &Painter, area: Rect, item: Item, rotated: bool) {
    let vertical = matches!(item, Item::EnergyDrink) ^ rotated;
    let size = if vertical {
        vec2(10., 24.)
    } else {
        vec2(24., 10.)
    };
    let scale = (area.size() / size).min_elem();
    let origin = area.center() - size * scale * 0.5;
    let part = |x: f32, y: f32, w: f32, h: f32, rgb: [u8; 3]| {
        let (p, s) = if vertical {
            (vec2(y, 24. - x - w), vec2(h, w))
        } else {
            (vec2(x, y), vec2(w, h))
        };
        let [r, g, b] = rgb;
        painter.rect_filled(
            Rect::from_min_size(origin + p * scale, s * scale),
            0.,
            Color32::from_rgb(r, g, b),
        );
    };
    let dark = [37, 45, 40];
    let metal = [142, 150, 128];
    let edge = [210, 211, 177];
    let rust = [197, 100, 54];
    match item {
        Item::Flashlight { on } => {
            part(0., 2., 17., 6., dark);
            part(1., 2., 15., 4., metal);
            part(2., 2., 13., 1., edge);
            for x in [3., 5., 7., 9., 11.] {
                part(x, 3., 1., 4., [66, 75, 66]);
            }
            part(11., 1., 4., 1., rust);
            part(15., 1., 3., 8., dark);
            part(16., 1., 2., 5., metal);
            part(18., 0., 5., 10., [75, 85, 75]);
            part(18., 1., 4., 3., metal);
            part(19., 1., 3., 1., edge);
            part(22., 0., 1., 10., dark);
            part(23., 1., 1., 8., if on { [255, 213, 122] } else { metal });
        }
        Item::EnergyDrink => {
            part(2., 1., 20., 8., [119, 51, 32]);
            part(2., 2., 20., 6., rust);
            part(1., 1., 2., 8., metal);
            part(21., 1., 2., 8., metal);
            part(3., 6., 18., 1., [238, 151, 81]);
            part(6., 1., 2., 8., dark);
            for i in 0..4 {
                let i = i as f32;
                part(10. + i, 3. + i, 3., 1., edge);
                part(13. + i, 3. + i, 3., 1., edge);
            }
        }
    }
}
