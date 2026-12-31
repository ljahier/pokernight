// The lobby of a table with friends: the players already seated around the
// felt, the code to send to the others, and the host's button to deal.

use iced::widget::text::Wrapping;
use iced::widget::{
    Space,
    column,
    container,
    row,
};
use iced::{
    Alignment,
    Element,
    Length,
};

use super::scene::lobby_looks;
use super::stage::Layers;
use super::style::{
    self,
    Tone,
};
use super::table::{
    Plate,
    seat_plate,
};
use super::ui::{
    self,
    Size,
};
use super::{
    Message,
    wording,
};
use crate::game::SEAT_COUNT_MIN;
use crate::net::Lobby;
use crate::paint::{
    Art,
    AvatarArt,
    Glow,
};

const PANEL_X: f32 = 190.0;
const PANEL_Y: f32 = 672.0;
const PANEL_WIDTH: f32 = 1060.0;
const PANEL_HEIGHT: f32 = 262.0;

// `code` is the code to share, which only the host has.
pub fn view(
    art: &Art,
    lobby: &Lobby,
    code: Option<&str>,
) -> Element<'static, Message> {
    let mut layers = Layers::new().sprite_corner(&art.table_plain, (0.0, 0.0));
    let stack = u32::try_from(lobby.rules.stack().amount()).unwrap_or(u32::MAX);
    for look in lobby_looks(lobby) {
        let hero = look.place.is_hero();
        let avatar = AvatarArt {
            persona: look.persona,
            initial: look.initial,
            glow: if hero { Glow::Hero } else { Glow::None },
        };
        let plate = Plate {
            avatar,
            name: look.name,
            stack,
            lit: hero,
        };
        layers = seat_plate(layers, art, plate, look.place, 1.0);
    }
    layers
        .sprite(&art.title, (720.0, 300.0), 1.0)
        .centered(
            (720.0, 410.0),
            600.0,
            30.0,
            ui::styled(
                wording::FRIENDS_SUBTITLE,
                18.0,
                style::MEDIUM,
                iced::Color::from_rgba(0.0, 0.0, 0.0, 0.36),
            ),
        )
        .sprite_corner(&art.setup_panel, (PANEL_X, PANEL_Y))
        .at(PANEL_X, PANEL_Y, panel(lobby, code))
        .into_element()
}

fn panel(
    lobby: &Lobby,
    code: Option<&str>,
) -> Element<'static, Message> {
    let left: Element<'static, Message> = match code {
        Some(code) => column![
            ui::label(wording::SHARE_CODE),
            container(
                ui::styled(code.to_owned(), 13.0, style::MEDIUM, style::IVORY)
                    .wrapping(Wrapping::Glyph)
            )
            .padding([10.0, 14.0])
            .width(Length::Fill)
            .style(style::well),
            ui::action(
                Tone::Dark,
                Size::Small,
                wording::COPY_CODE,
                None,
                Message::CopyCode
            ),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into(),
        None => column![
            ui::label(wording::TABLE_CODE),
            ui::muted(wording::WAITING_HOST),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into(),
    };
    let can_start = code.is_some() && lobby.players.len() >= SEAT_COUNT_MIN;
    let leave = ui::action(
        Tone::Dark,
        Size::Medium,
        wording::LEAVE,
        None,
        Message::Leave,
    )
    .width(200);
    let mut actions = row![].spacing(16).align_y(Alignment::Center);
    if code.is_some() && !can_start {
        actions = actions.push(
            ui::muted(wording::WAITING_PLAYERS)
                .size(14)
                .width(Length::Fill),
        );
    } else {
        actions = actions.push(Space::new().width(Length::Fill));
    }
    actions = actions.push(leave);
    if can_start {
        actions = actions.push(
            ui::action(
                Tone::Gold,
                Size::Medium,
                wording::START,
                None,
                Message::Launch,
            )
            .width(220),
        );
    }
    let right = column![
        row![
            ui::label(wording::PLAYERS),
            Space::new().width(Length::Fill),
            ui::styled(
                wording::player_count(lobby.players.len()),
                15.0,
                style::SEMIBOLD,
                style::BRASS_LIGHT
            ),
        ],
        ui::muted(wording::rules(lobby.rules)).size(14),
        Space::new().height(Length::Fill),
        actions,
    ]
    .spacing(8)
    .width(Length::Fill)
    .height(Length::Fill);
    container(row![left, right].spacing(36))
        .width(PANEL_WIDTH)
        .height(PANEL_HEIGHT)
        .padding([20.0, 32.0])
        .into()
}
