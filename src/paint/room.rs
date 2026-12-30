// The salon: herringbone parquet lit by a warm lamp, and the oval table with
// its brown leather rail, brass ring and green velour felt.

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
    Sprite,
    Textures,
    canvas,
    deboss,
    drop_shadow,
    ellipse,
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
    sprite,
    suit,
    text,
};
use crate::cards::Suit;

// The table's rail on the 1440 x 960 stage.
const RAIL_X: f32 = 220.0;
const RAIL_Y: f32 = 60.0;
const RAIL_WIDTH: f32 = 1000.0;
const RAIL_HEIGHT: f32 = 600.0;

// The room behind the stage: darkened herringbone parquet, the lamp's glow
// and the vignette. The screen stretches it to cover the window.
// Painted at one pixel per stage unit, half the other sprites' density: it is
// only a dim background, and at full density it would be the largest image.
pub fn floor(textures: &Textures) -> Result<Sprite, Error> {
    let (width, height) = (1440.0, 960.0);
    let mut pixmap = tiny_skia::Pixmap::new(1440, 960).ok_or(Error::Canvas {
        width: 1440,
        height: 960,
    })?;
    let floor = |pixmap: &tiny_skia::Pixmap| Sprite {
        handle: super::raster::handle(pixmap),
        width,
        height,
        margin: 0.0,
    };
    let Some(rect) = tiny_skia::Rect::from_xywh(0.0, 0.0, width, height) else {
        return Ok(floor(&pixmap));
    };
    let glow = radial(
        (width * 0.5, height * 0.42),
        (width * 0.55, height * 0.6),
        &[
            (0.0, rgba(255, 196, 120, 0.14)),
            (0.7, rgba(255, 196, 120, 0.0)),
        ],
    );
    let vignette = radial(
        (width * 0.5, height * 0.45),
        (width * 0.85, height * 0.85),
        &[
            (0.0, rgba(8, 4, 2, 0.0)),
            (0.45, rgba(8, 4, 2, 0.0)),
            (1.0, rgba(8, 4, 2, 0.7)),
        ],
    );
    let layers = [
        paint(pattern(&textures.parquet, 560.0, 1.0)),
        solid(rgba(22, 12, 6, 0.62)),
        paint(vignette),
        paint(glow),
    ];
    for layer in &layers {
        pixmap.fill_rect(rect, layer, tiny_skia::Transform::identity(), None);
    }
    Ok(floor(&pixmap))
}

// The table over the top 760 px of the stage. `watermark` prints HOLD'EM and
// the empty board places into the felt, as at a game.
pub fn table(
    textures: &Textures,
    fonts: &Fonts,
    watermark: bool,
) -> Result<Sprite, Error> {
    let mut pixmap = canvas(1440, 760)?;
    let base = super::at(0.0);
    let rail_at = base.pre_translate(RAIL_X, RAIL_Y);
    let stadium = |inset: f32| {
        rounded(
            inset,
            inset,
            RAIL_WIDTH - inset * 2.0,
            RAIL_HEIGHT - inset * 2.0,
            300.0 - inset,
        )
    };
    let (Some(rail), Some(floor_shadow)) = (stadium(0.0), ellipse(720.0, 660.0, 460.0, 60.0))
    else {
        return Ok(sprite(&pixmap, 0.0));
    };

    drop_shadow(
        &mut pixmap,
        &floor_shadow,
        base,
        &Shadow {
            dx: 0.0,
            dy: 0.0,
            blur: 80,
            color: rgba(0, 0, 0, 0.85),
        },
    );

    // Leather rail, darkened, lit from above.
    pixmap.fill_path(
        &rail,
        &solid(hex(0x2f2017)),
        FillRule::Winding,
        rail_at,
        None,
    );
    let grain = paint(pattern(&textures.leather_dark, 520.0, 1.0));
    pixmap.fill_path(&rail, &grain, FillRule::Winding, rail_at, None);
    for light in [
        radial(
            (500.0, 12.0),
            (700.0, 228.0),
            &[
                (0.0, rgba(255, 232, 205, 0.22)),
                (0.62, rgba(255, 232, 205, 0.0)),
            ],
        ),
        radial(
            (500.0, 600.0),
            (800.0, 240.0),
            &[(0.0, rgba(0, 0, 0, 0.45)), (0.65, rgba(0, 0, 0, 0.0))],
        ),
    ] {
        pixmap.fill_path(&rail, &paint(light), FillRule::Winding, rail_at, None);
    }
    pixmap.stroke_path(
        &rail,
        &solid(rgba(0, 0, 0, 0.9)),
        &hairline(1.0),
        rail_at,
        None,
    );
    if let Some(padding) = stadium(5.0) {
        for shadow in [
            Shadow {
                dx: 0.0,
                dy: 14.0,
                blur: 20,
                color: rgba(255, 232, 205, 0.2),
            },
            Shadow {
                dx: 0.0,
                dy: -12.0,
                blur: 18,
                color: rgba(0, 0, 0, 0.55),
            },
        ] {
            inset_shadow(&mut pixmap, &padding, rail_at, &shadow);
        }
    }
    if let Some(stitch) = stadium(16.0) {
        let stroke = Stroke {
            width: 1.5,
            dash: StrokeDash::new(vec![5.0, 4.0], 0.0),
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &stitch,
            &solid(rgba(243, 226, 190, 0.42)),
            &stroke,
            rail_at,
            None,
        );
    }

    // Brass ring around the felt.
    let (Some(ring), Some(felt)) = (stadium(42.0), stadium(47.0)) else {
        return Ok(sprite(&pixmap, 0.0));
    };
    drop_shadow(
        &mut pixmap,
        &ring,
        rail_at,
        &Shadow {
            dx: 0.0,
            dy: 0.0,
            blur: 18,
            color: rgba(0, 0, 0, 0.55),
        },
    );
    let center = super::map(rail_at, 500.0, 300.0);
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
        masked(&mut pixmap, &ring, rail_at, |layer| {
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

    // Felt: the cloth colour, a soft light, the velour grain, then the
    // shadow the rail casts on it.
    let felt_at = rail_at.pre_translate(47.0, 47.0);
    let (felt_width, felt_height) = (906.0, 506.0);
    let cloth = paint(radial(
        (felt_width * 0.5, felt_height * 0.45),
        (felt_width * 0.75, felt_height * 0.7),
        &[
            (0.0, hex(0x34935f)),
            (0.58, hex(0x226c47)),
            (1.0, hex(0x11422b)),
        ],
    ));
    pixmap.fill_path(&felt, &cloth, FillRule::Winding, rail_at, None);
    let sheen = paint(radial(
        (felt_width * 0.5, felt_height * 0.36),
        (felt_width * 0.5, felt_height * 0.44),
        &[
            (0.0, rgba(255, 255, 255, 0.16)),
            (0.74, rgba(255, 255, 255, 0.0)),
        ],
    ));
    pixmap.fill_path(
        &felt,
        &sheen,
        FillRule::Winding,
        felt_at.pre_translate(-47.0, -47.0),
        None,
    );
    for (tile, opacity) in [(420.0, 0.35), (150.0, 0.25)] {
        let mut weave = paint(pattern(&textures.felt_weave, tile, opacity));
        weave.blend_mode = BlendMode::Overlay;
        pixmap.fill_path(&felt, &weave, FillRule::Winding, rail_at, None);
    }
    for shadow in [
        Shadow {
            dx: 0.0,
            dy: 22.0,
            blur: 40,
            color: rgba(0, 0, 0, 0.7),
        },
        Shadow {
            dx: 0.0,
            dy: -10.0,
            blur: 24,
            color: rgba(0, 0, 0, 0.5),
        },
        Shadow {
            dx: 0.0,
            dy: 0.0,
            blur: 120,
            color: rgba(0, 0, 0, 0.5),
        },
    ] {
        inset_shadow(&mut pixmap, &felt, rail_at, &shadow);
    }
    if let Some(line) = rounded(90.0, 58.0, felt_width - 180.0, felt_height - 116.0, 200.0) {
        pixmap.stroke_path(
            &line,
            &solid(rgba(217, 174, 88, 0.14)),
            &hairline(1.0),
            felt_at,
            None,
        );
    }

    if watermark {
        if let Some(name) = text(&fonts.display, "HOLD'EM", 48.0, 18.0, (720.0 + 9.0, 470.0)) {
            deboss(&mut pixmap, &name, base, 0.3);
        }
        print_suits(&mut pixmap, 26.0, 22.0, (720.0, 522.0));
    }
    Ok(sprite(&pixmap, 0.0))
}

// The setup screen's title, printed into the felt.
pub fn title(fonts: &Fonts) -> Result<Sprite, Error> {
    let mut pixmap = canvas(600, 190)?;
    let base = super::at(0.0);
    print_suits(&mut pixmap, 24.0, 18.0, (300.0, 24.0));
    if let Some(name) = text(&fonts.display, "Poker", 68.0, 0.0, (300.0, 92.0)) {
        deboss(&mut pixmap, &name, base, 0.3);
    }
    Ok(sprite(&pixmap, 0.0))
}

fn print_suits(
    pixmap: &mut tiny_skia::Pixmap,
    size: f32,
    gap: f32,
    center: (f32, f32),
) {
    let step = size + gap;
    let first = center.0 - step * 1.5;
    for (offset, suit) in [Suit::Spades, Suit::Hearts, Suit::Clubs, Suit::Diamonds]
        .into_iter()
        .enumerate()
    {
        let x = first + step * f32::from(u8::try_from(offset).unwrap_or(0));
        if let Some(shape) = suit::path(suit, size * 0.8, (x, center.1)) {
            deboss(pixmap, &shape, super::at(0.0), 0.3);
        }
    }
}

fn hairline(width: f32) -> Stroke {
    Stroke {
        width,
        ..Stroke::default()
    }
}
