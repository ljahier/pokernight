// The room around the stage and the helpers that place things on it.

use iced::widget::{
    Stack,
    container,
    image,
    pin,
};
use iced::{
    ContentFit,
    Element,
    Length,
    Rectangle,
};
use num_traits::ToPrimitive;

use super::{
    Message,
    STAGE_HEIGHT,
    STAGE_WIDTH,
};
use crate::paint::{
    Art,
    SCALE,
    Sprite,
};

// One continuous herringbone parquet for the whole window, lit by the lamp,
// with the stage centred on it.
pub fn room(
    art: &Art,
    stage: Element<'static, Message>,
) -> Element<'static, Message> {
    let floor = image(art.floor.handle.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::Cover);
    let stage = container(
        container(stage)
            .width(STAGE_WIDTH)
            .height(STAGE_HEIGHT)
            .clip(true),
    )
    .center(Length::Fill);
    Stack::new()
        .push(floor)
        .push(stage)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

// A stage of fixed layers placed at design coordinates.
pub struct Layers {
    stack: Stack<'static, Message>,
}

impl Layers {
    pub fn new() -> Self {
        Self {
            stack: Stack::new().width(STAGE_WIDTH).height(STAGE_HEIGHT),
        }
    }

    // `content` with its top-left corner at (x, y).
    pub fn at(
        mut self,
        x: f32,
        y: f32,
        content: impl Into<Element<'static, Message>>,
    ) -> Self {
        self.stack = self.stack.push(pin(content).x(x).y(y));
        self
    }

    // `sprite` with the object it shows centred on (x, y).
    pub fn sprite(
        self,
        sprite: &Sprite,
        center: (f32, f32),
        opacity: f32,
    ) -> Self {
        self.image(
            sprite,
            (
                center.0 - sprite.width / 2.0,
                center.1 - sprite.height / 2.0,
            ),
            opacity,
        )
    }

    // `sprite` with the object's own top-left corner at (x, y).
    pub fn sprite_corner(
        self,
        sprite: &Sprite,
        corner: (f32, f32),
    ) -> Self {
        self.image(
            sprite,
            (corner.0 - sprite.margin, corner.1 - sprite.margin),
            1.0,
        )
    }

    // `sprite` with its top-left pixel at `origin`. A placed widget cannot
    // reach past the stage's right and bottom edges, which would squeeze the
    // image, so the part beyond them, a shadow at most, is cropped off.
    fn image(
        self,
        sprite: &Sprite,
        origin: (f32, f32),
        opacity: f32,
    ) -> Self {
        let width = (STAGE_WIDTH - origin.0).clamp(0.0, sprite.width);
        let height = (STAGE_HEIGHT - origin.1).clamp(0.0, sprite.height);
        let pixels = |length: f32| (length * SCALE).floor().to_u32().unwrap_or(0);
        self.at(
            origin.0,
            origin.1,
            image(sprite.handle.clone())
                .width(width)
                .height(height)
                .crop(Rectangle {
                    x: 0,
                    y: 0,
                    width: pixels(width),
                    height: pixels(height),
                })
                .opacity(opacity),
        )
    }

    // `content` in a `width` x `height` box centred on (x, y).
    pub fn centered(
        self,
        center: (f32, f32),
        width: f32,
        height: f32,
        content: impl Into<Element<'static, Message>>,
    ) -> Self {
        self.at(
            center.0 - width / 2.0,
            center.1 - height / 2.0,
            container(content)
                .center_x(Length::Fixed(width))
                .center_y(Length::Fixed(height)),
        )
    }

    pub fn into_element(self) -> Element<'static, Message> { self.stack.into() }
}
