// The pokernight palette, fonts and widget styles.

use iced::font::Weight;
use iced::gradient::Linear;
use iced::widget::{
    button,
    container,
    slider,
    text_input,
};
use iced::{
    Background,
    Border,
    Color,
    Font,
    Gradient,
    Radians,
    Shadow,
    Theme,
    Vector,
};

pub const FONTS: [&[u8]; 6] = [
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../../assets/fonts/Inter-ExtraBold.ttf"),
    include_bytes!("../../assets/fonts/PlayfairDisplay-Bold.ttf"),
];

pub const INTER: Font = Font::with_name("Inter");
pub const MEDIUM: Font = weight(Weight::Medium);
pub const SEMIBOLD: Font = weight(Weight::Semibold);
pub const BOLD: Font = weight(Weight::Bold);
pub const DISPLAY: Font = Font {
    weight: Weight::Bold,
    ..Font::with_name("Playfair Display")
};

const fn weight(weight: Weight) -> Font {
    Font {
        weight,
        ..INTER
    }
}

pub const IVORY: Color = rgb(0xf3ede4);
pub const IVORY_SOFT: Color = alpha(IVORY, 0.82);
pub const PARCHMENT: Color = Color::from_rgba(243.0 / 255.0, 226.0 / 255.0, 190.0 / 255.0, 0.85);
pub const BRASS: Color = rgb(0xd9ae58);
pub const BRASS_LIGHT: Color = rgb(0xf8e2a6);
pub const STACK: Color = rgb(0xecc46e);
pub const MINT: Color = rgb(0x8fd1b4);
pub const WHITE: Color = rgb(0xf7f1e6);
pub const ALERT: Color = rgb(0xf0b6a8);
pub const DIM: Color = Color::from_rgba(18.0 / 255.0, 12.0 / 255.0, 8.0 / 255.0, 0.76);
pub const GOLD_TIMER: Color = rgb(0xe3c27a);
// The timer in its last seconds.
pub const TIMER_LOW: Color = rgb(0xd65a48);

pub const fn rgb(value: u32) -> Color {
    let [_, red, green, blue] = value.to_be_bytes();
    Color::from_rgb8(red, green, blue)
}

pub const fn alpha(
    color: Color,
    alpha: f32,
) -> Color {
    Color {
        a: alpha,
        ..color
    }
}

// A top-to-bottom gradient, as CSS `linear-gradient(180deg, ...)`.
fn vertical(stops: &[(f32, Color)]) -> Background {
    let gradient = stops.iter().fold(
        Linear::new(Radians(std::f32::consts::PI)),
        |gradient, (offset, color)| gradient.add_stop(*offset, *color),
    );
    Background::Gradient(Gradient::Linear(gradient))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Gold,
    Felt,
    Red,
    Dark,
}

// One highlight on the top edge and one soft drop shadow, nothing else.
pub fn action(tone: Tone) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (background, text_color) = match tone {
            Tone::Gold => (
                vertical(&[
                    (0.0, rgb(0xf8e2a6)),
                    (0.48, rgb(0xd9ae58)),
                    (1.0, rgb(0x8a6630)),
                ]),
                rgb(0x21170a),
            ),
            Tone::Felt => (
                vertical(&[(0.0, rgb(0x2f8a5f)), (1.0, rgb(0x124a31))]),
                Color::WHITE,
            ),
            Tone::Red => (
                vertical(&[(0.0, rgb(0x8a3a30)), (1.0, rgb(0x5e211b))]),
                rgb(0xf9ebe6),
            ),
            Tone::Dark => (
                vertical(&[(0.0, rgb(0x3e332c)), (1.0, rgb(0x241d18))]),
                IVORY,
            ),
        };
        let lift = match status {
            button::Status::Hovered => 0.06,
            button::Status::Pressed => -0.04,
            button::Status::Active | button::Status::Disabled => 0.0,
        };
        button::Style {
            background: Some(lighten(background, lift)),
            text_color,
            border: Border {
                color: alpha(Color::BLACK, 0.8),
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: Shadow {
                color: alpha(Color::BLACK, 0.4),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 18.0,
            },
            snap: true,
        }
    }
}

fn lighten(
    background: Background,
    amount: f32,
) -> Background {
    let shift = |color: Color| Color {
        r: (color.r + amount).clamp(0.0, 1.0),
        g: (color.g + amount).clamp(0.0, 1.0),
        b: (color.b + amount).clamp(0.0, 1.0),
        a: color.a,
    };
    match background {
        Background::Color(color) => Background::Color(shift(color)),
        Background::Gradient(Gradient::Linear(mut linear)) => {
            for stop in linear.stops.iter_mut().flatten() {
                stop.color = shift(stop.color);
            }
            Background::Gradient(Gradient::Linear(linear))
        }
    }
}

// A segment of a choice in a well: gold when chosen.
pub fn segment(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let background = if on {
            Some(vertical(&[
                (0.0, rgb(0xf8e2a6)),
                (0.48, rgb(0xd9ae58)),
                (1.0, rgb(0x8a6630)),
            ]))
        } else if hovered {
            Some(Background::Color(alpha(Color::WHITE, 0.05)))
        } else {
            None
        };
        button::Style {
            background,
            text_color: if on { rgb(0x21170a) } else { IVORY_SOFT },
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            shadow: if on {
                Shadow {
                    color: alpha(Color::BLACK, 0.4),
                    offset: Vector::new(0.0, 3.0),
                    blur_radius: 6.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    }
}

// A recess in the leather.
pub fn well(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(alpha(Color::BLACK, 0.45))),
        border: Border {
            color: alpha(Color::BLACK, 0.6),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

// A text field recessed in the leather, its edge lit while typing.
pub fn field(
    _theme: &Theme,
    status: text_input::Status,
) -> text_input::Style {
    let edge = match status {
        text_input::Status::Focused {
            ..
        } => alpha(BRASS, 0.8),
        text_input::Status::Hovered => alpha(BRASS, 0.4),
        text_input::Status::Active | text_input::Status::Disabled => alpha(Color::BLACK, 0.6),
    };
    text_input::Style {
        background: Background::Color(alpha(Color::BLACK, 0.45)),
        border: Border {
            color: edge,
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: IVORY_SOFT,
        placeholder: alpha(IVORY, 0.4),
        value: IVORY,
        selection: alpha(BRASS, 0.45),
    }
}

// The dark pills on the felt: bets, the pot, hand names.
pub fn pill(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(vertical(&[
            (
                0.0,
                Color::from_rgba(20.0 / 255.0, 14.0 / 255.0, 10.0 / 255.0, 0.85),
            ),
            (
                1.0,
                Color::from_rgba(8.0 / 255.0, 5.0 / 255.0, 3.0 / 255.0, 0.85),
            ),
        ])),
        border: Border {
            color: alpha(BRASS, 0.32),
            width: 1.0,
            radius: radius.into(),
        },
        shadow: Shadow {
            color: alpha(Color::BLACK, 0.4),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        },
        ..container::Style::default()
    }
}

// The action badge over a seat.
pub fn badge(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(vertical(&[(0.0, rgb(0x2c211b)), (1.0, rgb(0x15100c))])),
        border: Border {
            color: alpha(BRASS, 0.35),
            width: 1.0,
            radius: 6.0.into(),
        },
        shadow: Shadow {
            color: alpha(Color::BLACK, 0.5),
            offset: Vector::new(0.0, 3.0),
            blur_radius: 8.0,
        },
        ..container::Style::default()
    }
}

pub fn dim(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(DIM)),
        ..container::Style::default()
    }
}

pub fn timer_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(vertical(&[(0.0, rgb(0xe3c27a)), (1.0, rgb(0x9a7434))])),
        border: Border {
            radius: 3.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn timer_bar_low(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(vertical(&[(0.0, rgb(0xe8735f)), (1.0, rgb(0x9e3326))])),
        border: Border {
            radius: 3.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn raise_slider(
    _theme: &Theme,
    _status: slider::Status,
) -> slider::Style {
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                vertical(&[(0.0, rgb(0xf8e2a6)), (1.0, rgb(0x6e4c1e))]),
                Background::Color(alpha(Color::BLACK, 0.5)),
            ),
            width: 8.0,
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: 12.0,
            },
            background: Background::Color(rgb(0xefe4cc)),
            border_width: 2.0,
            border_color: rgb(0x6e4c1e),
        },
    }
}
