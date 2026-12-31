// The setup screen: the table and its bots, the title printed into the felt,
// the choice between the bots and friends, and the game's settings in a
// leather panel.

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
use super::table::{
    Plate,
    seat_plate,
};
use super::ui::{
    self,
    Size,
};
use super::{
    Choice,
    Form,
    Message,
    Mode,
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
    form: &Form,
) -> Element<'static, Message> {
    let mut layers = Layers::new().sprite_corner(&art.table_plain, (0.0, 0.0));
    let bots: &[usize] = if form.mode == Mode::Solo {
        bot_places(settings.bot_count)
    } else {
        &[]
    };
    for (persona, place) in Persona::BOTS.iter().zip(bots) {
        let avatar = AvatarArt {
            persona: *persona,
            initial: persona.initial(),
            glow: Glow::None,
        };
        let plate = Plate {
            avatar,
            name: wording::persona(*persona).to_owned(),
            stack: settings.stack(),
            lit: false,
        };
        layers = seat_plate(layers, art, plate, Place(*place), 1.0);
    }
    layers
        .sprite(&art.title, (720.0, 300.0), 1.0)
        .centered(
            (720.0, 410.0),
            600.0,
            30.0,
            ui::styled(
                if form.mode == Mode::Solo {
                    wording::SETUP_SUBTITLE
                } else {
                    wording::FRIENDS_SUBTITLE
                },
                18.0,
                super::style::MEDIUM,
                iced::Color::from_rgba(0.0, 0.0, 0.0, 0.36),
            ),
        )
        .centered((720.0, 615.0), 640.0, 42.0, modes(form.mode))
        .sprite_corner(&art.setup_panel, (PANEL_X, PANEL_Y))
        .at(
            PANEL_X,
            PANEL_Y,
            match form.mode {
                Mode::Solo => solo(settings),
                Mode::Host => host(settings, form),
                Mode::Join => join(form),
            },
        )
        .into_element()
}

fn modes(mode: Mode) -> Element<'static, Message> {
    let options = [
        (Mode::Solo, wording::MODE_SOLO.to_owned()),
        (Mode::Host, wording::MODE_HOST.to_owned()),
        (Mode::Join, wording::MODE_JOIN.to_owned()),
    ];
    ui::choices(&options, mode, Message::Mode)
}

fn panel(
    left: Element<'static, Message>,
    right: Element<'static, Message>,
) -> Element<'static, Message> {
    container(row![left, right].spacing(36))
        .width(PANEL_WIDTH)
        .height(PANEL_HEIGHT)
        .padding([20.0, 32.0])
        .into()
}

fn name_field(form: &Form) -> Element<'static, Message> {
    ui::setting(
        wording::YOUR_NAME,
        ui::field(wording::NAME_PLACEHOLDER, &form.name, Message::Name),
    )
}

// The button that opens or joins a table, with what happened last beside it.
fn submit(
    form: &Form,
    caption: &'static str,
) -> Element<'static, Message> {
    let notice = form
        .notice
        .clone()
        .map(|notice| ui::muted(notice).size(14).width(Length::Fill));
    let button = ui::action(Tone::Gold, Size::Medium, caption, None, Message::Open).width(260);
    row![]
        .push(notice.map_or_else(|| Space::new().width(Length::Fill).into(), Element::from))
        .push(button)
        .spacing(16)
        .align_y(iced::Alignment::Center)
        .into()
}

fn blinds_and_stack(settings: Settings) -> [Element<'static, Message>; 2] {
    let blinds = [2_u32, 10, 50, 100]
        .map(|big| (big, wording::blinds(big / 2, big)))
        .to_vec();
    let stacks = [50_u32, 100, 200]
        .map(|count| (count, wording::big_blinds(count)))
        .to_vec();
    [
        ui::setting(
            wording::BLINDS,
            ui::choices(&blinds, settings.big_blind, |big| {
                Message::Choose(Choice::BigBlind(big))
            }),
        ),
        ui::setting(
            wording::STACK,
            ui::choices(&stacks, settings.stack_big_blinds, |count| {
                Message::Choose(Choice::Stack(count))
            }),
        ),
    ]
}

fn hands_and_timer(settings: Settings) -> [Element<'static, Message>; 2] {
    let hands = [Some(10_u32), Some(25), Some(50), Some(100), None]
        .map(|limit| (limit, wording::hand_count(limit)))
        .to_vec();
    let timers = [Some(15_u32), Some(30), Some(60), None]
        .map(|limit| (limit, wording::seconds(limit)))
        .to_vec();
    [
        ui::setting(
            wording::HANDS,
            ui::choices(&hands, settings.hand_limit, |limit| {
                Message::Choose(Choice::Hands(limit))
            }),
        ),
        ui::setting(
            wording::TIMER,
            ui::choices(&timers, settings.turn_seconds, |limit| {
                Message::Choose(Choice::Timer(limit))
            }),
        ),
    ]
}

fn host(
    settings: Settings,
    form: &Form,
) -> Element<'static, Message> {
    let [blinds, stack] = blinds_and_stack(settings);
    let [hands, timer] = hands_and_timer(settings);
    let left = column![name_field(form), blinds, stack]
        .spacing(12)
        .width(Length::Fill);
    let right = column![hands, timer, submit(form, wording::OPEN_TABLE)]
        .spacing(12)
        .width(Length::Fill);
    panel(left.into(), right.into())
}

fn join(form: &Form) -> Element<'static, Message> {
    let left = column![
        name_field(form),
        ui::setting(
            wording::TABLE_CODE,
            ui::field(wording::CODE_PLACEHOLDER, &form.code, Message::Code),
        ),
    ]
    .spacing(12)
    .width(Length::Fill);
    let right = column![
        Space::new().height(Length::Fill),
        submit(form, wording::JOIN)
    ]
    .spacing(12)
    .width(Length::Fill)
    .height(Length::Fill);
    panel(left.into(), right.into())
}

fn solo(settings: Settings) -> Element<'static, Message> {
    let bots = (1..=5_usize)
        .map(|count| (count, count.to_string()))
        .collect::<Vec<_>>();
    let [blinds, stack] = blinds_and_stack(settings);
    let [hands, timer] = hands_and_timer(settings);
    let left = column![
        ui::setting(
            wording::OPPONENTS,
            ui::choices(&bots, settings.bot_count, |count| Message::Choose(
                Choice::Bots(count)
            ))
        ),
        blinds,
        stack,
    ]
    .spacing(12)
    .width(Length::Fill);
    let start = ui::action(
        Tone::Gold,
        Size::Medium,
        wording::START,
        None,
        Message::Start,
    )
    .width(260);
    let right = column![hands, timer, row![Space::new().width(Length::Fill), start]]
        .spacing(12)
        .width(Length::Fill);
    panel(left.into(), right.into())
}
