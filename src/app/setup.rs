// The setup screen: the table and its bots, the title printed into the felt,
// and the game's settings in a leather panel.

use iced::widget::{
    Space,
    column,
    container,
    row,
};
use iced::{
    Element,
    Length,
};

use super::scene::{
    Place,
    Settings,
    bot_places,
};
use super::stage::Layers;
use super::style::Tone;
use super::table::seat_plate;
use super::ui::{
    self,
    Size,
};
use super::{
    Choice,
    Message,
    wording,
};
use crate::paint::{
    Art,
    AvatarArt,
    Glow,
    Persona,
};

const PANEL_X: f32 = 190.0;
const PANEL_Y: f32 = 672.0;
const PANEL_WIDTH: f32 = 1060.0;
const PANEL_HEIGHT: f32 = 262.0;

pub fn view(
    art: &Art,
    settings: Settings,
) -> Element<'static, Message> {
    let mut layers = Layers::new().sprite_corner(&art.table_plain, (0.0, 0.0));
    for (persona, place) in Persona::BOTS.iter().zip(bot_places(settings.bot_count)) {
        let avatar = AvatarArt {
            persona: *persona,
            glow: Glow::None,
        };
        layers = seat_plate(
            layers,
            art,
            avatar,
            Place(*place),
            settings.stack(),
            false,
            1.0,
        );
    }
    layers
        .sprite(&art.title, (720.0, 300.0), 1.0)
        .centered(
            (720.0, 410.0),
            600.0,
            30.0,
            ui::styled(
                wording::SETUP_SUBTITLE,
                18.0,
                super::style::MEDIUM,
                iced::Color::from_rgba(0.0, 0.0, 0.0, 0.36),
            ),
        )
        .sprite_corner(&art.setup_panel, (PANEL_X, PANEL_Y))
        .at(PANEL_X, PANEL_Y, form(settings))
        .into_element()
}

fn form(settings: Settings) -> Element<'static, Message> {
    let bots = (1..=5_usize)
        .map(|count| (count, count.to_string()))
        .collect::<Vec<_>>();
    let blinds = [2_u32, 10, 50, 100]
        .map(|big| (big, wording::blinds(big / 2, big)))
        .to_vec();
    let stacks = [50_u32, 100, 200]
        .map(|count| (count, wording::big_blinds(count)))
        .to_vec();
    let hands = [Some(10_u32), Some(25), Some(50), Some(100), None]
        .map(|limit| (limit, wording::hand_count(limit)))
        .to_vec();
    let timers = [Some(15_u32), Some(30), Some(60), None]
        .map(|limit| (limit, wording::seconds(limit)))
        .to_vec();
    let left = column![
        ui::setting(
            wording::OPPONENTS,
            ui::choices(&bots, settings.bot_count, |count| Message::Choose(
                Choice::Bots(count)
            ))
        ),
        ui::setting(
            wording::BLINDS,
            ui::choices(&blinds, settings.big_blind, |big| Message::Choose(
                Choice::BigBlind(big)
            ))
        ),
        ui::setting(
            wording::STACK,
            ui::choices(&stacks, settings.stack_big_blinds, |count| Message::Choose(
                Choice::Stack(count)
            ))
        ),
    ]
    .spacing(14)
    .width(Length::Fill);
    let start = ui::action(
        Tone::Gold,
        Size::Medium,
        wording::START,
        None,
        Message::Start,
    )
    .width(260);
    let right = column![
        ui::setting(
            wording::HANDS,
            ui::choices(&hands, settings.hand_limit, |limit| Message::Choose(
                Choice::Hands(limit)
            ))
        ),
        ui::setting(
            wording::TIMER,
            ui::choices(&timers, settings.turn_seconds, |limit| Message::Choose(
                Choice::Timer(limit)
            ))
        ),
        row![Space::new().width(Length::Fill), start],
    ]
    .spacing(14)
    .width(Length::Fill);
    container(row![left, right].spacing(36))
        .width(PANEL_WIDTH)
        .height(PANEL_HEIGHT)
        .padding([22.0, 34.0])
        .into()
}
