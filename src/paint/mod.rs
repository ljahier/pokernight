// The materials of the salon, painted once with tiny-skia and handed to iced
// as images: parquet, leather, felt, brass, cards and chips. Everything is
// drawn in design pixels on a 1440 x 960 stage and rasterised at `SCALE`.

mod card;
mod chip;
mod icon;
mod leather;
mod raster;
mod room;
mod suit;
mod token;

use std::collections::HashMap;

use iced::widget::image::Handle;
use tiny_skia::{
    BlendMode,
    Color,
    FillRule,
    FilterQuality,
    GradientStop,
    LinearGradient,
    Mask,
    Paint,
    Path,
    PathBuilder,
    Pattern,
    Pixmap,
    PixmapPaint,
    Point,
    RadialGradient,
    Rect,
    Shader,
    SpreadMode,
    Transform,
};

pub use self::card::{
    CardArt,
    CardLook,
    CardSize,
    tilt_of,
};
pub use self::chip::{
    ChipArt,
    ChipColor,
};
pub use self::icon::{
    icon,
    icon_at,
};
pub use self::token::{
    AvatarArt,
    Glow,
    Persona,
};
use crate::cards::Card;

// Pixels per design pixel: sharp on high-density screens.
const SCALE_PIXELS: u32 = 2;
pub const SCALE: f32 = 2.0;

const INTER_EXTRA_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-ExtraBold.ttf");
const PLAYFAIR_BOLD: &[u8] = include_bytes!("../../assets/fonts/PlayfairDisplay-Bold.ttf");
const PARQUET: &[u8] = include_bytes!("../../assets/textures/parquet.jpg");
const LEATHER: &[u8] = include_bytes!("../../assets/textures/leather.jpg");
const FELT: &[u8] = include_bytes!("../../assets/textures/felt.jpg");

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the embedded font {name} cannot be parsed")]
    Font { name: &'static str },
    #[error("the embedded texture {name} cannot be decoded")]
    Texture { name: &'static str },
    #[error("a {width} x {height} drawing cannot be allocated")]
    Canvas { width: u16, height: u16 },
}

// A painted image and the design size it is shown at. `margin` is the room
// left around the object for its shadow: place the sprite `margin` up and
// left of the object's own corner.
#[derive(Debug, Clone)]
pub struct Sprite {
    pub handle: Handle,
    pub width: f32,
    pub height: f32,
    pub margin: f32,
}

struct Fonts {
    rank: ttf_parser::Face<'static>,
    display: ttf_parser::Face<'static>,
}

impl Fonts {
    fn load() -> Result<Self, Error> {
        Ok(Self {
            rank: ttf_parser::Face::parse(INTER_EXTRA_BOLD, 0).map_err(|_| Error::Font {
                name: "Inter ExtraBold",
            })?,
            display: ttf_parser::Face::parse(PLAYFAIR_BOLD, 0).map_err(|_| Error::Font {
                name: "Playfair Display Bold",
            })?,
        })
    }
}

// The photos, already filtered as the design uses them.
struct Textures {
    parquet: Pixmap,
    // Old brown leather, darkened: brightness(0.62) saturate(0.9).
    leather_dark: Pixmap,
    // Velour in grey, laid over the felt colour: grayscale, contrast(1.4),
    // brightness(1.2).
    felt_weave: Pixmap,
}

impl Textures {
    fn load() -> Result<Self, Error> {
        let texture = |bytes, name| {
            raster::decode_jpeg(bytes).ok_or(Error::Texture {
                name,
            })
        };
        let mut leather_dark = texture(LEATHER, "leather")?;
        raster::filter(&mut leather_dark, |channels| {
            saturate(channels, 0.9).map(|channel| channel * 0.62)
        });
        let mut felt_weave = texture(FELT, "felt")?;
        raster::filter(&mut felt_weave, |channels| {
            saturate(channels, 0.0).map(|channel| ((channel - 0.5) * 1.4 + 0.5) * 1.2)
        });
        Ok(Self {
            parquet: texture(PARQUET, "parquet")?,
            leather_dark,
            felt_weave,
        })
    }
}

// Every image the screens use. Cards, chips and avatars are cached by key;
// `prepare` paints the ones a screen is about to show.
pub struct Art {
    fonts: Fonts,
    pub floor: Sprite,
    pub table: Sprite,
    pub table_plain: Sprite,
    pub title: Sprite,
    pub dock: Sprite,
    pub setup_panel: Sprite,
    pub plate: Sprite,
    pub plate_lit: Sprite,
    pub dealer: Sprite,
    pub blind: Sprite,
    pub backs: [Sprite; 2],
    // An upright back, turned into any card as it is dealt or shown.
    pub back: Sprite,
    pub slot: Sprite,
    cards: HashMap<CardArt, Sprite>,
    chips: HashMap<ChipArt, Sprite>,
    avatars: HashMap<AvatarArt, Sprite>,
}

impl Art {
    pub fn build() -> Result<Self, Error> {
        let fonts = Fonts::load()?;
        let textures = Textures::load()?;
        Ok(Self {
            floor: room::floor(&textures)?,
            table: room::table(&textures, &fonts, true)?,
            table_plain: room::table(&textures, &fonts, false)?,
            title: room::title(&fonts)?,
            dock: leather::panel(&textures, 1060, 150)?,
            setup_panel: leather::panel(&textures, 1060, 262)?,
            plate: leather::plate(&textures, false)?,
            plate_lit: leather::plate(&textures, true)?,
            dealer: token::dealer()?,
            blind: token::blind()?,
            backs: [card::back(6.0)?, card::back(16.0)?],
            back: card::back(0.0)?,
            slot: card::slot()?,
            fonts,
            cards: HashMap::new(),
            chips: HashMap::new(),
            avatars: HashMap::new(),
        })
    }

    // Paints what is missing among `cards`, `chips` and `avatars`.
    pub fn prepare(
        &mut self,
        cards: impl IntoIterator<Item = CardArt>,
        chips: impl IntoIterator<Item = ChipArt>,
        avatars: impl IntoIterator<Item = AvatarArt>,
    ) -> Result<(), Error> {
        for key in cards {
            if !self.cards.contains_key(&key) {
                let sprite = card::face(&self.fonts, key)?;
                self.cards.insert(key, sprite);
            }
        }
        for key in chips {
            if !self.chips.contains_key(&key) {
                let sprite = chip::stack(&self.fonts, key)?;
                self.chips.insert(key, sprite);
            }
        }
        for key in avatars {
            if !self.avatars.contains_key(&key) {
                let sprite = token::avatar(&self.fonts, key)?;
                self.avatars.insert(key, sprite);
            }
        }
        Ok(())
    }

    pub fn card(
        &self,
        key: CardArt,
    ) -> Option<&Sprite> {
        self.cards.get(&key)
    }

    pub fn chip(
        &self,
        key: ChipArt,
    ) -> Option<&Sprite> {
        self.chips.get(&key)
    }

    pub fn avatar(
        &self,
        key: AvatarArt,
    ) -> Option<&Sprite> {
        self.avatars.get(&key)
    }
}

// Where `transform` sends the design point (x, y), in canvas pixels.
fn map(
    transform: Transform,
    x: f32,
    y: f32,
) -> (f32, f32) {
    let mut point = Point::from_xy(x, y);
    transform.map_point(&mut point);
    (point.x, point.y)
}

// CSS saturate(): 0 is grey, 1 the colour unchanged.
fn saturate(
    [red, green, blue]: [f32; 3],
    amount: f32,
) -> [f32; 3] {
    let gray = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    [red, green, blue].map(|channel| gray + (channel - gray) * amount)
}

// A transparent drawing of `width` x `height` design pixels.
fn canvas(
    width: u16,
    height: u16,
) -> Result<Pixmap, Error> {
    let pixels = |size: u16| u32::from(size).saturating_mul(SCALE_PIXELS);
    Pixmap::new(pixels(width), pixels(height)).ok_or(Error::Canvas {
        width,
        height,
    })
}

fn sprite(
    pixmap: &Pixmap,
    margin: f32,
) -> Sprite {
    let size = |pixels: u32| f32::from(u16::try_from(pixels).unwrap_or(u16::MAX)) / SCALE;
    Sprite {
        handle: raster::handle(pixmap),
        width: size(pixmap.width()),
        height: size(pixmap.height()),
        margin,
    }
}

// Design pixels to the canvas, shifted by `offset` (usually the margin).
fn at(offset: f32) -> Transform {
    Transform::from_scale(SCALE, SCALE).pre_translate(offset, offset)
}

fn rgba(
    red: u8,
    green: u8,
    blue: u8,
    alpha: f32,
) -> Color {
    let mut color = Color::from_rgba8(red, green, blue, 255);
    color.set_alpha(alpha);
    color
}

fn hex(value: u32) -> Color {
    let [_, red, green, blue] = value.to_be_bytes();
    Color::from_rgba8(red, green, blue, 255)
}

fn paint(shader: Shader<'_>) -> Paint<'_> {
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

fn solid(color: Color) -> Paint<'static> { paint(Shader::SolidColor(color)) }

fn stops(stops: &[(f32, Color)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|(position, color)| GradientStop::new(*position, *color))
        .collect()
}

fn linear(
    from: (f32, f32),
    to: (f32, f32),
    colors: &[(f32, Color)],
) -> Shader<'static> {
    LinearGradient::new(
        Point::from_xy(from.0, from.1),
        Point::from_xy(to.0, to.1),
        stops(colors),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(Color::TRANSPARENT))
}

// A CSS `radial-gradient(ellipse rx ry at cx cy, ...)`.
fn radial(
    center: (f32, f32),
    radii: (f32, f32),
    colors: &[(f32, Color)],
) -> Shader<'static> {
    let (x, y) = center;
    let (rx, ry) = radii;
    let squash = Transform::from_translate(x, y)
        .pre_scale(1.0, ry / rx.max(f32::EPSILON))
        .pre_translate(-x, -y);
    RadialGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y),
        rx.max(0.1),
        stops(colors),
        SpreadMode::Pad,
        squash,
    )
    .unwrap_or(Shader::SolidColor(Color::TRANSPARENT))
}

// A tiled texture whose tile is `tile` design pixels wide.
fn pattern(
    texture: &Pixmap,
    tile: f32,
    opacity: f32,
) -> Shader<'_> {
    let ratio = tile / f32::from(u16::try_from(texture.width()).unwrap_or(1));
    Pattern::new(
        texture.as_ref(),
        SpreadMode::Repeat,
        FilterQuality::Bilinear,
        opacity,
        Transform::from_scale(ratio, ratio),
    )
}

fn rounded(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<Path> {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    // Control distance of a quarter circle drawn with one cubic.
    let k = radius * 0.552_284_8;
    let (right, bottom) = (x + width, y + height);
    let mut path = PathBuilder::new();
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(
        right - radius + k,
        y,
        right,
        y + radius - k,
        right,
        y + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - radius + k,
        right - radius + k,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(x + radius, bottom);
    path.cubic_to(
        x + radius - k,
        bottom,
        x,
        bottom - radius + k,
        x,
        bottom - radius,
    );
    path.line_to(x, y + radius);
    path.cubic_to(x, y + radius - k, x + radius - k, y, x + radius, y);
    path.close();
    path.finish()
}

fn ellipse(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)?)
}

// A CSS box shadow: offset, blur radius in design pixels, colour.
struct Shadow {
    dx: f32,
    dy: f32,
    blur: u16,
    color: Color,
}

// `transform` moved by the shadow's offset and brought to the soft layer's
// one pixel per design pixel.
fn soft(
    transform: Transform,
    shadow: &Shadow,
) -> Transform {
    Transform::from_row(
        transform.sx / SCALE,
        transform.ky / SCALE,
        transform.kx / SCALE,
        transform.sy / SCALE,
        transform.tx / SCALE + shadow.dx,
        transform.ty / SCALE + shadow.dy,
    )
}

// Shadows are blurred at one pixel per design pixel, then scaled up: they are
// soft anyway and this keeps the blur cheap.
fn soft_layer(target: &Pixmap) -> Option<Pixmap> {
    Pixmap::new(target.width().div_ceil(2), target.height().div_ceil(2))
}

fn composite(
    target: &mut Pixmap,
    layer: &Pixmap,
    mask: Option<&Mask>,
) {
    target.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::from_scale(SCALE, SCALE),
        mask,
    );
}

// A box shadow cast by `shape` (drawn with `transform`, in design pixels).
fn drop_shadow(
    target: &mut Pixmap,
    shape: &Path,
    transform: Transform,
    shadow: &Shadow,
) {
    let Some(mut layer) = soft_layer(target) else {
        return;
    };
    let shifted = soft(transform, shadow);
    layer.fill_path(
        shape,
        &solid(shadow.color),
        FillRule::Winding,
        shifted,
        None,
    );
    raster::blur(&mut layer, shadow.blur / 2);
    composite(target, &layer, None);
}

// An inset box shadow inside `shape`.
fn inset_shadow(
    target: &mut Pixmap,
    shape: &Path,
    transform: Transform,
    shadow: &Shadow,
) {
    let Some(mut layer) = soft_layer(target) else {
        return;
    };
    layer.fill(shadow.color);
    let shifted = soft(transform, shadow);
    let mut hole = solid(Color::BLACK);
    hole.blend_mode = BlendMode::Clear;
    layer.fill_path(shape, &hole, FillRule::Winding, shifted, None);
    raster::blur(&mut layer, shadow.blur / 2);
    let Some(mut mask) = Mask::new(target.width(), target.height()) else {
        return;
    };
    mask.fill_path(shape, FillRule::Winding, true, transform);
    composite(target, &layer, Some(&mask));
}

// A whole-canvas layer drawn through `shape` only.
fn masked(
    target: &mut Pixmap,
    shape: &Path,
    transform: Transform,
    draw: impl FnOnce(&mut Pixmap),
) {
    let (Some(mut layer), Some(mut mask)) = (
        Pixmap::new(target.width(), target.height()),
        Mask::new(target.width(), target.height()),
    ) else {
        return;
    };
    draw(&mut layer);
    mask.fill_path(shape, FillRule::Winding, true, transform);
    target.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&mask),
    );
}

// Turns glyph outlines into a tiny-skia path.
struct Outline {
    path: PathBuilder,
    x: f32,
    scale: f32,
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(
        &mut self,
        x: f32,
        y: f32,
    ) {
        self.path.move_to(self.x + x * self.scale, -y * self.scale);
    }

    fn line_to(
        &mut self,
        x: f32,
        y: f32,
    ) {
        self.path.line_to(self.x + x * self.scale, -y * self.scale);
    }

    fn quad_to(
        &mut self,
        x1: f32,
        y1: f32,
        x: f32,
        y: f32,
    ) {
        self.path.quad_to(
            self.x + x1 * self.scale,
            -y1 * self.scale,
            self.x + x * self.scale,
            -y * self.scale,
        );
    }

    fn curve_to(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
    ) {
        self.path.cubic_to(
            self.x + x1 * self.scale,
            -y1 * self.scale,
            self.x + x2 * self.scale,
            -y2 * self.scale,
            self.x + x * self.scale,
            -y * self.scale,
        );
    }

    fn close(&mut self) { self.path.close(); }
}

// `text` set in `face` at `size` px with `tracking` px between letters, its
// visual bounds centred on `center`.
fn text(
    face: &ttf_parser::Face<'_>,
    text: &str,
    size: f32,
    tracking: f32,
    center: (f32, f32),
) -> Option<Path> {
    let scale = size / f32::from(face.units_per_em());
    let mut outline = Outline {
        path: PathBuilder::new(),
        x: 0.0,
        scale,
    };
    for character in text.chars() {
        let glyph = face.glyph_index(character)?;
        face.outline_glyph(glyph, &mut outline);
        let advance = f32::from(face.glyph_hor_advance(glyph).unwrap_or(0));
        outline.x += advance * scale + tracking;
    }
    let path = outline.path.finish()?;
    let bounds = path.bounds();
    let dx = center.0 - (bounds.left() + bounds.right()) / 2.0;
    let dy = center.1 - (bounds.top() + bounds.bottom()) / 2.0;
    path.transform(Transform::from_translate(dx, dy))
}

// Text pressed into the felt: a darker shade of the cloth, shadowed on its
// upper edge and lit on its lower edge.
fn deboss(
    target: &mut Pixmap,
    shape: &Path,
    transform: Transform,
    ink_alpha: f32,
) {
    let lit = transform.pre_translate(0.0, 1.0);
    target.fill_path(
        shape,
        &solid(rgba(255, 255, 255, 0.13)),
        FillRule::Winding,
        lit,
        None,
    );
    let shade = transform.pre_translate(0.0, -1.0);
    target.fill_path(
        shape,
        &solid(rgba(0, 0, 0, 0.3)),
        FillRule::Winding,
        shade,
        None,
    );
    target.fill_path(
        shape,
        &solid(rgba(0, 0, 0, ink_alpha)),
        FillRule::Winding,
        transform,
        None,
    );
}

// The cards a hand or a board shows, as keys for `Art::prepare`.
pub fn card_keys(
    cards: &[Card],
    size: CardSize,
    looks: &[CardLook],
) -> Vec<CardArt> {
    cards
        .iter()
        .enumerate()
        .flat_map(|(index, card)| {
            looks.iter().map(move |look| CardArt {
                card: *card,
                size,
                tilt: tilt_of(size, index),
                look: *look,
            })
        })
        .collect()
}
