// Enamel chips with gilt edges and a bead border, stacked and seen at an
// angle. A chip is 40 units wide, its top an ellipse of 20 x 8.5 units, each
// chip 4 units thick.

use tiny_skia::{
    FillRule,
    PathBuilder,
    Stroke,
};

use super::{
    Error,
    Fonts,
    Shadow,
    Sprite,
    canvas,
    drop_shadow,
    ellipse,
    hex,
    linear,
    paint,
    radial,
    rgba,
    solid,
    sprite,
    text,
};

const RX: f32 = 20.0;
const RY: f32 = 8.5;
const THICKNESS: f32 = 4.0;
const TOP: f32 = RY + 1.0;
const MARGIN: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChipColor {
    Red,
    Black,
    Green,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChipArt {
    pub color: ChipColor,
    pub layers: u8,
    // Small chips are 30 px wide and carry no value.
    pub small: bool,
    pub value: Option<u16>,
}

pub fn stack(
    fonts: &Fonts,
    key: ChipArt,
) -> Result<Sprite, Error> {
    let width = if key.small { 30.0 } else { 42.0 };
    let unit = width / 40.0;
    let layers = f32::from(key.layers);
    let height = (RY * 2.0 + THICKNESS * layers + 2.0) * unit;
    let margin = f32::from(MARGIN);
    let mut pixmap = canvas(56, 56)?;
    // Bottom-aligned in the canvas so every stack sits on the same line.
    let origin_y = 56.0 - margin - height;
    let transform = super::at(0.0)
        .pre_translate(margin, origin_y)
        .pre_scale(unit, unit);
    let color = match key.color {
        ChipColor::Red => hex(0xb3262a),
        ChipColor::Black => hex(0x232020),
        ChipColor::Green => hex(0x17804b),
    };
    let gold = [
        (0.0, hex(0xfbe9b4)),
        (0.35, hex(0xc99a45)),
        (0.6, hex(0xf4dc98)),
        (1.0, hex(0x7d5a20)),
    ];
    let gilt = || paint(linear((0.0, 0.0), (40.0, 40.0), &gold));
    let hairline = Stroke {
        width: 0.7,
        ..Stroke::default()
    };

    let mut silhouette = PathBuilder::new();
    if let Some(oval) =
        tiny_skia::Rect::from_xywh(0.0, TOP - RY, 40.0, RY * 2.0 + THICKNESS * layers)
    {
        silhouette.push_oval(oval);
    }
    if let Some(silhouette) = silhouette.finish() {
        drop_shadow(
            &mut pixmap,
            &silhouette,
            transform,
            &Shadow {
                dx: 0.0,
                dy: 3.0,
                blur: 6,
                color: rgba(0, 0, 0, 0.55),
            },
        );
    }

    // Sides from the bottom chip up, each covering the one below.
    for layer in (0..key.layers).rev() {
        let upper = TOP + f32::from(layer) * THICKNESS;
        let lower = upper + THICKNESS;
        let mut side = PathBuilder::new();
        side.move_to(0.0, upper);
        side.line_to(0.0, lower);
        half_ellipse(&mut side, lower);
        side.line_to(40.0, upper);
        side.close();
        let Some(side) = side.finish() else {
            continue;
        };
        pixmap.fill_path(&side, &solid(color), FillRule::Winding, transform, None);
        let edge = paint(linear(
            (0.0, upper),
            (0.0, lower + RY),
            &[(0.0, rgba(255, 255, 255, 0.2)), (1.0, rgba(0, 0, 0, 0.45))],
        ));
        pixmap.fill_path(&side, &edge, FillRule::Winding, transform, None);
        for y in [upper + 0.6, lower - 0.6] {
            let mut rim = PathBuilder::new();
            rim.move_to(0.0, y);
            half_ellipse(&mut rim, y);
            if let Some(rim) = rim.finish() {
                pixmap.stroke_path(&rim, &gilt(), &hairline, transform, None);
            }
        }
    }

    if let (Some(rim), Some(face)) = (
        ellipse(20.0, TOP, RX, RY),
        ellipse(20.0, TOP, RX - 1.7, RY - 0.8),
    ) {
        pixmap.fill_path(&rim, &gilt(), FillRule::Winding, transform, None);
        pixmap.fill_path(&face, &solid(color), FillRule::Winding, transform, None);
    }
    let mut beads = PathBuilder::new();
    for bead in 0..30_u8 {
        let angle = f32::from(bead) / 30.0 * std::f32::consts::TAU;
        beads.push_circle(
            20.0 + angle.cos() * 16.8,
            TOP + angle.sin() * RY * 0.84,
            0.5,
        );
    }
    if let Some(beads) = beads.finish() {
        pixmap.fill_path(
            &beads,
            &solid(hex(0xf4dc98)),
            FillRule::Winding,
            transform,
            None,
        );
    }
    if let Some(ring) = ellipse(20.0, TOP, 13.6, RY * 0.62) {
        let stroke = Stroke {
            width: 0.6,
            ..Stroke::default()
        };
        pixmap.stroke_path(&ring, &gilt(), &stroke, transform, None);
    }
    if let Some(value) = key.value.filter(|_| !key.small) {
        let label = value.to_string();
        let size = if label.len() > 2 { 9.0 } else { 12.0 };
        // Printed on the tilted face: squashed vertically.
        let face = transform.pre_translate(20.0, TOP).pre_scale(1.0, RY / RX);
        if let Some(print) = text(&fonts.display, &label, size, 0.0, (0.0, 0.0)) {
            pixmap.fill_path(&print, &solid(hex(0xf4dc98)), FillRule::Winding, face, None);
        }
    }
    if let Some(top) = ellipse(20.0, TOP, RX, RY) {
        let light = paint(radial(
            (20.0 - RX + 0.7 * RX, TOP - RY + 0.56 * RY),
            (RX * 1.6, RY * 1.6),
            &[
                (0.0, rgba(255, 255, 255, 0.34)),
                (0.5, rgba(255, 255, 255, 0.0)),
                (1.0, rgba(0, 0, 0, 0.36)),
            ],
        ));
        pixmap.fill_path(&top, &light, FillRule::Winding, transform, None);
    }
    Ok(sprite(&pixmap, margin))
}

// The front half of the chip's rim from left to right at height `y`.
fn half_ellipse(
    path: &mut PathBuilder,
    y: f32,
) {
    let k = 0.552_284_8;
    path.cubic_to(0.0, y + RY * k, RX - RX * k, y + RY, RX, y + RY);
    path.cubic_to(RX + RX * k, y + RY, 40.0, y + RY * k, 40.0, y);
}
