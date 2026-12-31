// Small building blocks shared by the screens: texts and buttons in the
// pokernight styles.

use iced::widget::text::Wrapping;
use iced::widget::{
    Button,
    Text,
    button,
    column,
    container,
    row,
    text,
    text_input,
};
use iced::{
    Alignment,
    Element,
    Font,
    Length,
};

use super::Message;
use super::style::{
    self,
    Tone,
};

pub fn label(content: &str) -> Text<'static> {
    text(content.to_uppercase())
        .size(12)
        .font(style::BOLD)
        .color(style::PARCHMENT)
}

pub fn title(
    content: impl text::IntoFragment<'static>,
    size: f32,
) -> Text<'static> {
    text(content)
        .size(size)
        .font(style::DISPLAY)
        .color(style::BRASS)
}

pub fn muted(content: impl text::IntoFragment<'static>) -> Text<'static> {
    text(content).size(16).color(style::IVORY_SOFT)
}

pub fn styled(
    content: impl text::IntoFragment<'static>,
    size: f32,
    font: Font,
    color: iced::Color,
) -> Text<'static> {
    text(content).size(size).font(font).color(color)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

// A button with one line, or a label above a smaller amount.
pub fn action(
    tone: Tone,
    size: Size,
    caption: &'static str,
    detail: Option<String>,
    message: Message,
) -> Button<'static, Message> {
    let (height, font_size, padding) = match size {
        Size::Small => (38.0, 14.0, 16.0),
        Size::Medium => (56.0, 16.0, 26.0),
        Size::Large => (66.0, 17.0, 14.0),
    };
    // Without a colour of their own, the texts take the button's.
    let caption = text(caption)
        .size(font_size)
        .font(style::BOLD)
        .wrapping(Wrapping::None);
    let content: Element<'static, Message> = match detail {
        Some(detail) => column![caption, text(detail).size(14).font(style::BOLD)]
            .align_x(Alignment::Center)
            .spacing(2)
            .into(),
        None => caption.into(),
    };
    button(container(content).center(Length::Fill))
        .height(height)
        .padding([0.0, padding])
        .style(style::action(tone))
        .on_press(message)
}

// A row of choices in a well, the chosen one in gold.
pub fn choices<T: Copy + PartialEq + 'static>(
    options: &[(T, String)],
    chosen: T,
    message: impl Fn(T) -> Message + 'static,
) -> Element<'static, Message> {
    let segments = options.iter().map(|(value, caption)| {
        button(container(text(caption.clone()).size(15).font(style::SEMIBOLD)).center(Length::Fill))
            .width(Length::Fill)
            .height(34)
            .padding(0)
            .style(style::segment(*value == chosen))
            .on_press(message(*value))
            .into()
    });
    container(row(segments).spacing(4))
        .padding(4)
        .style(style::well)
        .width(Length::Fill)
        .into()
}

// A one-line text field: what was typed, sent with `message` at each change.
pub fn field(
    placeholder: &str,
    value: &str,
    message: impl Fn(String) -> Message + 'static,
) -> Element<'static, Message> {
    text_input(placeholder, value)
        .on_input(message)
        .size(15)
        .padding([10.0, 14.0])
        .style(style::field)
        .into()
}

// A labelled setting: its name above its choices.
pub fn setting(
    name: &str,
    choices: Element<'static, Message>,
) -> Element<'static, Message> {
    column![label(name), choices].spacing(6).into()
}
