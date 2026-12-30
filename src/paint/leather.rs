// Padded brown leather (smooth grain, never tufted): the docks and dialogs,
// and the dark name plates under the avatars.

use tiny_skia::{
    FillRule,
    Stroke,
    StrokeDash,
};

use super::{
    Error,
    Shadow,
    Sprite,
    Textures,
    canvas,
    drop_shadow,
    hex,
    inset_shadow,
    linear,
    paint,
    pattern,
    radial,
    rgba,
    rounded,
    solid,
    sprite,
};

const MARGIN: u16 = 60;

// A leather panel of `width` x `height` with a stitched border.
pub fn panel(
    textures: &Textures,
    width: u16,
    height: u16,
) -> Result<Sprite, Error> {
    let margin = f32::from(MARGIN);
    let mut pixmap = canvas(
        width.saturating_add(MARGIN * 2),
        height.saturating_add(MARGIN * 2),
    )?;
    let transform = super::at(margin);
    let (width, height) = (f32::from(width), f32::from(height));
    let Some(shape) = rounded(0.0, 0.0, width, height, 22.0) else {
        return Ok(sprite(&pixmap, margin));
    };
    drop_shadow(
        &mut pixmap,
        &shape,
        transform,
        &Shadow {
            dx: 0.0,
            dy: 24.0,
            blur: 50,
            color: rgba(0, 0, 0, 0.7),
        },
    );
    let base = paint(linear(
        (0.0, 0.0),
        (0.0, height),
        &[(0.0, hex(0x3e2a1f)), (1.0, hex(0x1a110c))],
    ));
    pixmap.fill_path(&shape, &base, FillRule::Winding, transform, None);
    let grain = paint(pattern(&textures.leather_dark, 420.0, 0.6));
    pixmap.fill_path(&shape, &grain, FillRule::Winding, transform, None);
    let light = paint(radial(
        (width / 2.0, 0.0),
        (width * 0.8, height * 0.7),
        &[
            (0.0, rgba(255, 232, 205, 0.16)),
            (0.65, rgba(255, 232, 205, 0.0)),
        ],
    ));
    pixmap.fill_path(&shape, &light, FillRule::Winding, transform, None);
    for shadow in [
        Shadow {
            dx: 0.0,
            dy: 2.0,
            blur: 1,
            color: rgba(255, 236, 214, 0.3),
        },
        Shadow {
            dx: 0.0,
            dy: -8.0,
            blur: 14,
            color: rgba(0, 0, 0, 0.55),
        },
    ] {
        inset_shadow(&mut pixmap, &shape, transform, &shadow);
    }
    pixmap.stroke_path(
        &shape,
        &solid(rgba(0, 0, 0, 0.9)),
        &Stroke {
            width: 1.0,
            ..Stroke::default()
        },
        transform,
        None,
    );
    if let Some(stitch) = rounded(8.0, 8.0, width - 16.0, height - 16.0, 15.0) {
        let stroke = Stroke {
            width: 1.5,
            dash: StrokeDash::new(vec![5.0, 4.0], 0.0),
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &stitch,
            &solid(rgba(243, 226, 190, 0.42)),
            &stroke,
            transform,
            None,
        );
    }
    Ok(sprite(&pixmap, margin))
}

// The 200 x 68 name plate; `lit` gives it the brighter brass edge of the
// player's own seat and the winner's.
pub fn plate(
    textures: &Textures,
    lit: bool,
) -> Result<Sprite, Error> {
    let margin = 30.0;
    let mut pixmap = canvas(260, 128)?;
    let transform = super::at(margin);
    let Some(shape) = rounded(0.0, 0.0, 200.0, 68.0, 14.0) else {
        return Ok(sprite(&pixmap, margin));
    };
    drop_shadow(
        &mut pixmap,
        &shape,
        transform,
        &Shadow {
            dx: 0.0,
            dy: 12.0,
            blur: 24,
            color: rgba(0, 0, 0, 0.5),
        },
    );
    let base = paint(linear(
        (0.0, 0.0),
        (0.0, 68.0),
        &[(0.0, hex(0x2a1e18)), (1.0, hex(0x140d0a))],
    ));
    pixmap.fill_path(&shape, &base, FillRule::Winding, transform, None);
    let grain = paint(pattern(&textures.leather_dark, 420.0, 0.25));
    pixmap.fill_path(&shape, &grain, FillRule::Winding, transform, None);
    let light = paint(radial(
        (100.0, 0.0),
        (160.0, 41.0),
        &[
            (0.0, rgba(255, 255, 255, 0.07)),
            (0.7, rgba(255, 255, 255, 0.0)),
        ],
    ));
    pixmap.fill_path(&shape, &light, FillRule::Winding, transform, None);
    let hairline = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    if let Some(outer) = rounded(-1.0, -1.0, 202.0, 70.0, 15.0) {
        pixmap.stroke_path(
            &outer,
            &solid(rgba(0, 0, 0, 0.6)),
            &hairline,
            transform,
            None,
        );
    }
    let edge = if lit { 0.6 } else { 0.16 };
    if let Some(border) = rounded(0.5, 0.5, 199.0, 67.0, 13.5) {
        pixmap.stroke_path(
            &border,
            &solid(rgba(217, 174, 88, edge)),
            &hairline,
            transform,
            None,
        );
    }
    Ok(sprite(&pixmap, margin))
}
