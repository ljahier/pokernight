// Round things: the players' avatars in their brass ring, the dealer button
// and the blind buttons.

use tiny_skia::{
    Color,
    FillRule,
    Pixmap,
    PixmapPaint,
    Stroke,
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
    inset_shadow,
    paint,
    radial,
    raster,
    rgba,
    solid,
    sprite,
    text,
};

// Who sits at a seat: the player, or one of the bots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Persona {
    Hero,
    Ada,
    Basile,
    Chloe,
    Dorian,
    Elsa,
}

impl Persona {
    pub const BOTS: [Self; 5] = [
        Self::Ada,
        Self::Basile,
        Self::Chloe,
        Self::Dorian,
        Self::Elsa,
    ];

    fn tint(self) -> (Color, Color) {
        let (light, dark) = match self {
            Self::Hero => (0xe0bc72, 0x6e4c1e),
            Self::Ada => (0x7a9cc4, 0x24405f),
            Self::Basile => (0xc48a7a, 0x5e2a20),
            Self::Chloe => (0x7ac4a2, 0x1f5a40),
            Self::Dorian => (0xa68ac4, 0x40245e),
            Self::Elsa => (0xc4a67a, 0x5e4220),
        };
        (hex(light), hex(dark))
    }

    // The letter on the persona's avatar, unless a name gives another.
    pub fn initial(self) -> char {
        match self {
            Self::Hero => 'V',
            Self::Ada => 'A',
            Self::Basile => 'B',
            Self::Chloe => 'C',
            Self::Dorian => 'D',
            Self::Elsa => 'E',
        }
    }
}

// The halo around a ring: the player's seat glows a little, a winner more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glow {
    None,
    Hero,
    Winner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AvatarArt {
    // Gives the colours.
    pub persona: Persona,
    pub initial: char,
    pub glow: Glow,
}

// Ring and avatar together are 104 px wide: a 98 px avatar in a 3 px ring.
pub const AVATAR_RING: f32 = 104.0;
const AVATAR_MARGIN: u16 = 40;

pub fn avatar(
    fonts: &Fonts,
    key: AvatarArt,
) -> Result<Sprite, Error> {
    let margin = f32::from(AVATAR_MARGIN);
    let mut pixmap = canvas(184, 184)?;
    let transform = super::at(margin);
    let center = AVATAR_RING / 2.0;
    let (Some(ring), Some(face)) = (
        ellipse(center, center, center, center),
        ellipse(center, center, 49.0, 49.0),
    ) else {
        return Ok(sprite(&pixmap, margin));
    };
    let glow = match key.glow {
        Glow::None => None,
        Glow::Hero => Some((18, 0.22)),
        Glow::Winner => Some((26, 0.45)),
    };
    if let Some((blur, alpha)) = glow {
        let halo = Shadow {
            dx: 0.0,
            dy: 0.0,
            blur,
            color: rgba(248, 226, 166, alpha),
        };
        drop_shadow(&mut pixmap, &ring, transform, &halo);
    }
    drop_shadow(
        &mut pixmap,
        &ring,
        transform,
        &Shadow {
            dx: 0.0,
            dy: 12.0,
            blur: 26,
            color: rgba(0, 0, 0, 0.6),
        },
    );
    brass(
        &mut pixmap,
        &ring,
        transform,
        30.0,
        &[
            (0.0, hex(0x6e4c1e)),
            (0.15, hex(0xf8e2a6)),
            (0.3, hex(0xd9ae58)),
            (0.5, hex(0x6e4c1e)),
            (0.68, hex(0xf8e2a6)),
            (0.82, hex(0xd9ae58)),
            (1.0, hex(0x6e4c1e)),
        ],
    );
    pixmap.stroke_path(
        &ring,
        &solid(hex(0x0d0907)),
        &Stroke {
            width: 1.0,
            ..Stroke::default()
        },
        transform,
        None,
    );
    let (light, dark) = key.persona.tint();
    // circle at 35% 28%, to the farthest corner.
    let shade = paint(radial(
        (3.0 + 98.0 * 0.35, 3.0 + 98.0 * 0.28),
        (95.0, 95.0),
        &[(0.0, light), (0.78, dark), (1.0, dark)],
    ));
    pixmap.fill_path(&face, &shade, FillRule::Winding, transform, None);
    for shadow in [
        Shadow {
            dx: 0.0,
            dy: -8.0,
            blur: 14,
            color: rgba(0, 0, 0, 0.45),
        },
        Shadow {
            dx: 0.0,
            dy: 5.0,
            blur: 10,
            color: rgba(255, 255, 255, 0.2),
        },
    ] {
        inset_shadow(&mut pixmap, &face, transform, &shadow);
    }
    pixmap.stroke_path(
        &face,
        &solid(hex(0x0d0907)),
        &Stroke {
            width: 2.0,
            ..Stroke::default()
        },
        transform,
        None,
    );
    if let Some(letter) = text(
        &fonts.display,
        &key.initial.to_string(),
        41.0,
        0.0,
        (center, center),
    ) {
        drop_shadow(
            &mut pixmap,
            &letter,
            transform,
            &Shadow {
                dx: 0.0,
                dy: 2.0,
                blur: 4,
                color: rgba(0, 0, 0, 0.5),
            },
        );
        pixmap.fill_path(
            &letter,
            &solid(hex(0xfff8ea)),
            FillRule::Winding,
            transform,
            None,
        );
    }
    Ok(sprite(&pixmap, margin))
}

// Fills `shape` with a CSS conic brass gradient centred on the shape.
fn brass(
    pixmap: &mut Pixmap,
    shape: &tiny_skia::Path,
    transform: Transform,
    from_degrees: f32,
    stops: &[(f32, Color)],
) {
    let bounds = shape.bounds();
    let center = super::map(
        transform,
        (bounds.left() + bounds.right()) / 2.0,
        (bounds.top() + bounds.bottom()) / 2.0,
    );
    let Some(gradient) =
        raster::conic(pixmap.width(), pixmap.height(), center, from_degrees, stops)
    else {
        return;
    };
    super::masked(pixmap, shape, transform, |layer| {
        layer.draw_pixmap(
            0,
            0,
            gradient.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    });
}

// The 40 px ivory dealer button, its "D" set by the screen.
pub fn dealer() -> Result<Sprite, Error> {
    disc(
        20.0,
        &[
            (0.0, hex(0xffffff)),
            (0.55, hex(0xefe4cc)),
            (1.0, hex(0xcdbb94)),
        ],
        [hex(0xd9ae58), hex(0x6e4c1e)],
        (8.0, 14),
    )
}

// The 44 px dark blind button, its label set by the screen.
pub fn blind() -> Result<Sprite, Error> {
    disc(
        22.0,
        &[
            (0.0, hex(0x3a2c22)),
            (0.7, hex(0x17100b)),
            (1.0, hex(0x17100b)),
        ],
        [hex(0x6e4c1e), hex(0x0d0907)],
        (6.0, 12),
    )
}

fn disc(
    radius: f32,
    shades: &[(f32, Color)],
    rings: [Color; 2],
    (drop, blur): (f32, u16),
) -> Result<Sprite, Error> {
    let margin = 20.0;
    let mut pixmap = canvas(88, 88)?;
    let transform = super::at(margin);
    let [inner, outer] = rings;
    // Centred in the 48 px box inside the margin, whatever the radius.
    let center = 24.0;
    let (Some(body), Some(first), Some(second)) = (
        ellipse(center, center, radius, radius),
        ellipse(center, center, radius + 2.0, radius + 2.0),
        ellipse(center, center, radius + 3.0, radius + 3.0),
    ) else {
        return Ok(sprite(&pixmap, margin));
    };
    drop_shadow(
        &mut pixmap,
        &second,
        transform,
        &Shadow {
            dx: 0.0,
            dy: drop,
            blur,
            color: rgba(0, 0, 0, 0.5),
        },
    );
    pixmap.fill_path(&second, &solid(outer), FillRule::Winding, transform, None);
    pixmap.fill_path(&first, &solid(inner), FillRule::Winding, transform, None);
    let shade = paint(radial(
        (
            center - radius + radius * 2.0 * 0.38,
            center - radius + radius * 2.0 * 0.3,
        ),
        (radius * 1.7, radius * 1.7),
        shades,
    ));
    pixmap.fill_path(&body, &shade, FillRule::Winding, transform, None);
    Ok(sprite(&pixmap, margin))
}
