// Ivory cards with a double gilt frame and corner fleurons; court cards carry
// their rank in a gilt oval, aces a large suit in a beaded ring.

use tiny_skia::{
    FillRule,
    Path,
    PathBuilder,
    Pixmap,
    Stroke,
    StrokeDash,
    Transform,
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
    raster,
    rgba,
    rounded,
    solid,
    sprite,
    suit,
    text,
};
use crate::cards::{
    Card,
    Rank,
};

// The drawing is 76 x 106 units, the board size.
const WIDTH: f32 = 76.0;
const HEIGHT: f32 = 106.0;
const CARD_WIDTH: u16 = 76;
const CARD_HEIGHT: u16 = 106;
const MARGIN: u16 = 40;
// The player's own cards are larger, so they need more room for the shadow.
const HERO_MARGIN: u16 = 56;
const HERO_SCALE: f32 = 1.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardSize {
    Board,
    Hand,
    // The player's own two cards, larger than the board.
    Hero,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardLook {
    Plain,
    // One of the winning five at a showdown.
    Best,
    // A card that is not part of the winning five.
    Dimmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardArt {
    pub card: Card,
    pub size: CardSize,
    // Degrees clockwise.
    pub tilt: i8,
    pub look: CardLook,
}

// Hand cards fan out: the first leans left, the second right.
pub fn tilt_of(
    size: CardSize,
    index: usize,
) -> i8 {
    match (size, index) {
        (CardSize::Board, _) => 0,
        (CardSize::Hand, 0) => -6,
        (CardSize::Hand, _) => 6,
        (CardSize::Hero, 0) => -4,
        (CardSize::Hero, _) => 4,
    }
}

fn gold() -> [(f32, tiny_skia::Color); 4] {
    [
        (0.0, hex(0xf4dc98)),
        (0.4, hex(0xb8893a)),
        (0.65, hex(0xf1d58e)),
        (1.0, hex(0x8a6526)),
    ]
}

fn line(width: f32) -> Stroke {
    Stroke {
        width,
        ..Stroke::default()
    }
}

pub fn face(
    fonts: &Fonts,
    key: CardArt,
) -> Result<Sprite, Error> {
    let (width_scale, height_scale, margin_units) = match key.size {
        CardSize::Board => (1.0, 1.0, MARGIN),
        CardSize::Hand => (72.0 / WIDTH, 100.0 / HEIGHT, MARGIN),
        CardSize::Hero => (HERO_SCALE, HERO_SCALE, HERO_MARGIN),
    };
    let margin = f32::from(margin_units);
    let mut pixmap = canvas(
        CARD_WIDTH.saturating_add(margin_units.saturating_mul(2)),
        CARD_HEIGHT.saturating_add(margin_units.saturating_mul(2)),
    )?;
    // Design pixels: centred in the canvas, sized, then tilted around the
    // centre.
    let center = (margin + WIDTH / 2.0, margin + HEIGHT / 2.0);
    let transform = Transform::from_scale(super::SCALE, super::SCALE)
        .pre_translate(center.0, center.1)
        .pre_rotate(f32::from(key.tilt))
        .pre_scale(width_scale, height_scale)
        .pre_translate(-WIDTH / 2.0, -HEIGHT / 2.0);
    let Some(outline) = rounded(0.0, 0.0, WIDTH, HEIGHT, 7.0) else {
        return Ok(sprite(&pixmap, margin));
    };

    if key.look == CardLook::Best {
        let glow = Shadow {
            dx: 0.0,
            dy: 0.0,
            blur: 22,
            color: rgba(248, 226, 166, 0.55),
        };
        drop_shadow(&mut pixmap, &outline, transform, &glow);
        if let Some(ring) = rounded(-2.0, -2.0, WIDTH + 4.0, HEIGHT + 4.0, 9.0) {
            pixmap.fill_path(
                &ring,
                &solid(hex(0xe3c27a)),
                FillRule::Winding,
                transform,
                None,
            );
        }
    }
    for shadow in [
        Shadow {
            dx: 0.0,
            dy: 14.0,
            blur: 24,
            color: rgba(0, 0, 0, 0.4),
        },
        Shadow {
            dx: 0.0,
            dy: 1.0,
            blur: 1,
            color: rgba(0, 0, 0, 0.35),
        },
    ] {
        drop_shadow(&mut pixmap, &outline, transform, &shadow);
    }
    draw_face(&mut pixmap, fonts, key.card, transform);
    if key.look == CardLook::Dimmed {
        raster::filter(&mut pixmap, dim);
    }
    Ok(sprite(&pixmap, margin))
}

// brightness(0.78) saturate(0.8)
fn dim([red, green, blue]: [f32; 3]) -> [f32; 3] {
    let gray = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    [red, green, blue].map(|channel| (gray + (channel - gray) * 0.8) * 0.78)
}

// A card lying on the table, with its shadow: `transform` takes the card's
// own units, 76 x 106, to the canvas.
pub(super) fn lay(
    pixmap: &mut Pixmap,
    fonts: &Fonts,
    card: Card,
    transform: Transform,
) {
    let Some(outline) = rounded(0.0, 0.0, WIDTH, HEIGHT, 7.0) else {
        return;
    };
    for shadow in [
        Shadow {
            dx: 0.0,
            dy: 6.0,
            blur: 10,
            color: rgba(0, 0, 0, 0.5),
        },
        Shadow {
            dx: 0.0,
            dy: 1.0,
            blur: 1,
            color: rgba(0, 0, 0, 0.35),
        },
    ] {
        drop_shadow(pixmap, &outline, transform, &shadow);
    }
    draw_face(pixmap, fonts, card, transform);
}

fn draw_face(
    pixmap: &mut Pixmap,
    fonts: &Fonts,
    card: Card,
    transform: Transform,
) {
    let gold = gold();
    let gilt = || paint(linear((0.0, 0.0), (WIDTH, HEIGHT), &gold));
    let paper = paint(radial(
        (WIDTH * 0.4, HEIGHT * 0.3),
        (WIDTH * 0.9 * 1.2, HEIGHT * 0.9),
        &[
            (0.0, hex(0xfffdf7)),
            (0.7, hex(0xf6efdf)),
            (1.0, hex(0xe9dfc8)),
        ],
    ));
    let sheet = rounded(0.5, 0.5, 75.0, 105.0, 6.5);
    if let Some(sheet) = &sheet {
        pixmap.fill_path(sheet, &paper, FillRule::Winding, transform, None);
    }
    let frames = [
        (sheet, 1.0),
        (rounded(4.0, 4.0, 68.0, 98.0, 3.5), 0.8),
        (rounded(5.6, 5.6, 64.8, 94.8, 2.6), 0.3),
    ];
    for (frame, width) in frames
        .iter()
        .filter_map(|(frame, width)| Some((frame.as_ref()?, *width)))
    {
        pixmap.stroke_path(frame, &gilt(), &line(width), transform, None);
    }
    for (x, y, degrees) in [
        (7.0, 7.0, 0.0),
        (69.0, 7.0, 90.0),
        (69.0, 99.0, 180.0),
        (7.0, 99.0, 270.0),
    ] {
        if let Some(fleuron) = triangle() {
            let at = transform.pre_translate(x, y).pre_rotate(degrees);
            pixmap.fill_path(&fleuron, &gilt(), FillRule::Winding, at, None);
        }
    }

    let ink = solid(if suit::is_red(card.suit) {
        hex(0xa3171f)
    } else {
        hex(0x1a1613)
    });
    let rank = rank_label(card.rank);
    let mut fill = |shape: Option<Path>, at: Transform| {
        if let Some(shape) = shape {
            pixmap.fill_path(&shape, &ink, FillRule::Winding, at, None);
        }
    };
    match card.rank {
        Rank::Jack | Rank::Queen | Rank::King => {
            fill(text(&fonts.rank, rank, 24.0, 0.0, (38.0, 46.0)), transform);
            fill(suit::path(card.suit, 11.0, (38.0, 69.0)), transform);
        }
        Rank::Ace => fill(suit::path(card.suit, 27.0, (38.0, 54.0)), transform),
        _ => fill(suit::path(card.suit, 30.0, (38.0, 54.0)), transform),
    }
    let flipped = transform
        .pre_translate(38.0, 53.0)
        .pre_rotate(180.0)
        .pre_translate(-38.0, -53.0);
    for at in [transform, flipped] {
        fill(text(&fonts.rank, rank, 15.0, -0.5, (13.0, 17.0)), at);
        fill(suit::path(card.suit, 10.0, (13.0, 31.0)), at);
    }

    let ornament = match card.rank {
        Rank::Jack | Rank::Queen | Rank::King => vec![
            (ellipse(38.0, 53.0, 17.0, 25.0), 0.9, None),
            (ellipse(38.0, 53.0, 15.2, 23.2), 0.3, None),
        ],
        Rank::Ace => vec![
            (ellipse(38.0, 53.0, 20.0, 20.0), 0.8, None),
            (
                ellipse(38.0, 53.0, 17.6, 17.6),
                1.1,
                StrokeDash::new(vec![0.1, 2.3], 0.0),
            ),
        ],
        _ => Vec::new(),
    };
    for (shape, width, dash) in ornament {
        if let Some(shape) = shape {
            let stroke = Stroke {
                width,
                line_cap: tiny_skia::LineCap::Round,
                dash,
                ..Stroke::default()
            };
            pixmap.stroke_path(&shape, &gilt(), &stroke, transform, None);
        }
    }
}

fn triangle() -> Option<Path> {
    let mut shape = PathBuilder::new();
    shape.move_to(0.0, 0.0);
    shape.line_to(3.2, 0.6);
    shape.line_to(0.6, 3.2);
    shape.close();
    shape.finish()
}

fn rank_label(rank: Rank) -> &'static str {
    match rank {
        Rank::Two => "2",
        Rank::Three => "3",
        Rank::Four => "4",
        Rank::Five => "5",
        Rank::Six => "6",
        Rank::Seven => "7",
        Rank::Eight => "8",
        Rank::Nine => "9",
        Rank::Ten => "10",
        Rank::Jack => "J",
        Rank::Queen => "Q",
        Rank::King => "K",
        Rank::Ace => "A",
    }
}

// Oxblood back with a gilt frame, a fine lattice and a central medallion,
// 46 x 64, tilted by `tilt` degrees.
pub fn back(tilt: f32) -> Result<Sprite, Error> {
    let margin = 20.0;
    let mut pixmap = canvas(86, 104)?;
    let transform = Transform::from_scale(super::SCALE, super::SCALE)
        .pre_translate(margin + 23.0, margin + 32.0)
        .pre_rotate(tilt)
        .pre_translate(-23.0, -32.0);
    let gold = [
        (0.0, hex(0xf4dc98)),
        (0.45, hex(0xb8893a)),
        (1.0, hex(0x8a6526)),
    ];
    let gilt = || paint(linear((0.0, 0.0), (46.0, 64.0), &gold));
    let (Some(sheet), Some(field), Some(frame)) = (
        rounded(0.5, 0.5, 45.0, 63.0, 4.5),
        rounded(3.0, 3.0, 40.0, 58.0, 2.5),
        rounded(4.6, 4.6, 36.8, 54.8, 1.8),
    ) else {
        return Ok(sprite(&pixmap, margin));
    };
    drop_shadow(
        &mut pixmap,
        &sheet,
        transform,
        &Shadow {
            dx: 0.0,
            dy: 6.0,
            blur: 12,
            color: rgba(0, 0, 0, 0.5),
        },
    );
    pixmap.fill_path(
        &sheet,
        &solid(hex(0xf6efdf)),
        FillRule::Winding,
        transform,
        None,
    );
    pixmap.stroke_path(&sheet, &gilt(), &line(0.8), transform, None);
    let red = paint(linear(
        (3.0, 3.0),
        (43.0, 61.0),
        &[(0.0, hex(0x8e1d22)), (1.0, hex(0x5a0f13))],
    ));
    pixmap.fill_path(&field, &red, FillRule::Winding, transform, None);
    let mut lattice = PathBuilder::new();
    for step in 0..30_u8 {
        let offset = f32::from(step) * 5.0 - 60.0;
        lattice.move_to(offset, 0.0);
        lattice.line_to(offset + 64.0, 64.0);
        lattice.move_to(offset + 64.0, 0.0);
        lattice.line_to(offset, 64.0);
    }
    if let Some(lattice) = lattice.finish() {
        super::masked(&mut pixmap, &field, transform, |layer| {
            layer.stroke_path(
                &lattice,
                &solid(rgba(232, 200, 121, 0.28)),
                &line(0.5),
                transform,
                None,
            );
        });
    }
    pixmap.stroke_path(&frame, &gilt(), &line(0.6), transform, None);
    if let (Some(medallion), Some(inner)) = (
        ellipse(23.0, 32.0, 8.0, 11.0),
        ellipse(23.0, 32.0, 6.4, 9.4),
    ) {
        pixmap.fill_path(
            &medallion,
            &solid(hex(0x5a0f13)),
            FillRule::Winding,
            transform,
            None,
        );
        pixmap.stroke_path(&medallion, &gilt(), &line(0.8), transform, None);
        pixmap.stroke_path(&inner, &gilt(), &line(0.3), transform, None);
    }
    let mut lozenge = PathBuilder::new();
    lozenge.move_to(23.0, 25.5);
    lozenge.line_to(26.5, 32.0);
    lozenge.line_to(23.0, 38.5);
    lozenge.line_to(19.5, 32.0);
    lozenge.close();
    if let Some(lozenge) = lozenge.finish() {
        pixmap.fill_path(&lozenge, &gilt(), FillRule::Winding, transform, None);
    }
    Ok(sprite(&pixmap, margin))
}

// An empty place on the board, pressed into the felt.
pub fn slot() -> Result<Sprite, Error> {
    let margin = 4.0;
    let mut pixmap = canvas(84, 114)?;
    let transform = super::at(margin);
    if let Some(shape) = rounded(0.0, 0.0, WIDTH, HEIGHT, 8.0) {
        pixmap.fill_path(
            &shape,
            &solid(rgba(0, 0, 0, 0.12)),
            FillRule::Winding,
            transform,
            None,
        );
        super::inset_shadow(
            &mut pixmap,
            &shape,
            transform,
            &Shadow {
                dx: 0.0,
                dy: 3.0,
                blur: 7,
                color: rgba(0, 0, 0, 0.35),
            },
        );
        pixmap.stroke_path(
            &shape,
            &solid(rgba(0, 0, 0, 0.2)),
            &line(1.0),
            transform,
            None,
        );
        if let Some(edge) = rounded(0.0, 1.0, WIDTH, HEIGHT, 8.0) {
            pixmap.stroke_path(
                &edge,
                &solid(rgba(255, 255, 255, 0.06)),
                &line(0.6),
                transform,
                None,
            );
        }
    }
    Ok(sprite(&pixmap, margin))
}
