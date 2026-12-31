// The application icon: a corner of the table, leather rail, brass ring and
// felt, with a pair of aces on it.

use tiny_skia::{
    BlendMode,
    FillRule,
    PixmapPaint,
    Stroke,
    StrokeDash,
    Transform,
};

use super::{
    Error,
    Fonts,
    Shadow,
    Textures,
    canvas,
    card,
    drop_shadow,
    hex,
    inset_shadow,
    masked,
    paint,
    pattern,
    radial,
    raster,
    rgba,
    rounded,
    solid,
};
use crate::cards::{
    Card,
    Rank,
    Suit,
};

// The icon is drawn on 128 units, rasterised at twice that.
const SIZE: f32 = 128.0;
const SIZE_UNITS: u16 = 128;

// The window's icon as straight RGBA bytes, with its width and height in
// pixels: 256 x 256.
pub fn icon() -> Result<(Vec<u8>, u32, u32), Error> { icon_at(1, 0) }

// The icon drawn `zoom` times larger, with `padding` units of transparent
// margin on each side: an application bundle wants it at 1024 pixels, with
// room around the tile.
pub fn icon_at(
    zoom: u16,
    padding: u16,
) -> Result<(Vec<u8>, u32, u32), Error> {
    let fonts = Fonts::load()?;
    let textures = Textures::load()?;
    let side = SIZE_UNITS
        .saturating_mul(zoom)
        .saturating_add(padding.saturating_mul(2));
    let mut pixmap = canvas(side, side)?;
    let scale = f32::from(zoom);
    let base = super::at(f32::from(padding)).pre_scale(scale, scale);
    // Shadows are laid in canvas units, so they grow with the drawing.
    let shadow = |dy: f32, blur: u16, color| Shadow {
        dx: 0.0,
        dy: dy * scale,
        blur: blur.saturating_mul(zoom),
        color,
    };
    let tile = |inset: f32, radius: f32| {
        rounded(inset, inset, SIZE - inset * 2.0, SIZE - inset * 2.0, radius)
    };
    let (Some(rail), Some(ring), Some(felt)) =
        (tile(6.0, 27.0), tile(15.0, 19.0), tile(18.0, 16.0))
    else {
        return Ok(rgba_of(&pixmap));
    };

    // Leather rail, lit from above.
    drop_shadow(
        &mut pixmap,
        &rail,
        base,
        &shadow(2.0, 4, rgba(0, 0, 0, 0.5)),
    );
    pixmap.fill_path(&rail, &solid(hex(0x2f2017)), FillRule::Winding, base, None);
    let grain = paint(pattern(&textures.leather_dark, 140.0, 1.0));
    pixmap.fill_path(&rail, &grain, FillRule::Winding, base, None);
    let light = paint(radial(
        (64.0, 0.0),
        (110.0, 70.0),
        &[
            (0.0, rgba(255, 232, 205, 0.24)),
            (1.0, rgba(255, 232, 205, 0.0)),
        ],
    ));
    pixmap.fill_path(&rail, &light, FillRule::Winding, base, None);
    if let Some(stitch) = tile(10.0, 23.0) {
        let stroke = Stroke {
            width: 0.8,
            dash: StrokeDash::new(vec![2.5, 2.0], 0.0),
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &stitch,
            &solid(rgba(243, 226, 190, 0.42)),
            &stroke,
            base,
            None,
        );
    }

    // Brass ring.
    let center = super::map(base, 64.0, 64.0);
    if let Some(brass) = raster::conic(
        pixmap.width(),
        pixmap.height(),
        center,
        20.0,
        &[
            (0.0, hex(0x6e4c1e)),
            (0.12, hex(0xf8e2a6)),
            (0.22, hex(0xd9ae58)),
            (0.36, hex(0x6e4c1e)),
            (0.52, hex(0xf8e2a6)),
            (0.64, hex(0xd9ae58)),
            (0.78, hex(0x6e4c1e)),
            (0.9, hex(0xf8e2a6)),
            (1.0, hex(0x6e4c1e)),
        ],
    ) {
        masked(&mut pixmap, &ring, base, |layer| {
            layer.draw_pixmap(
                0,
                0,
                brass.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        });
    }

    // Felt.
    let cloth = paint(radial(
        (64.0, 56.0),
        (62.0, 62.0),
        &[
            (0.0, hex(0x34935f)),
            (0.6, hex(0x226c47)),
            (1.0, hex(0x11422b)),
        ],
    ));
    pixmap.fill_path(&felt, &cloth, FillRule::Winding, base, None);
    let mut weave = paint(pattern(&textures.felt_weave, 90.0, 0.3));
    weave.blend_mode = BlendMode::Overlay;
    pixmap.fill_path(&felt, &weave, FillRule::Winding, base, None);
    inset_shadow(
        &mut pixmap,
        &felt,
        base,
        &shadow(4.0, 8, rgba(0, 0, 0, 0.6)),
    );

    // A pair of aces, fanned.
    let scale = 0.56;
    for (suit, tilt, dx) in [(Suit::Spades, -11.0, -12.0), (Suit::Hearts, 11.0, 12.0)] {
        let transform = base
            .pre_translate(64.0 + dx, 68.0)
            .pre_rotate(tilt)
            .pre_scale(scale, scale)
            .pre_translate(-38.0, -53.0);
        card::lay(
            &mut pixmap,
            &fonts,
            Card {
                rank: Rank::Ace,
                suit,
            },
            transform,
        );
    }
    Ok(rgba_of(&pixmap))
}

fn rgba_of(pixmap: &tiny_skia::Pixmap) -> (Vec<u8>, u32, u32) {
    (raster::straight(pixmap), pixmap.width(), pixmap.height())
}
