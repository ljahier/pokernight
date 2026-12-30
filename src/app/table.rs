// The table screen: seats around the felt, the board, the pot and the bets,
// and the leather dock at the bottom for the current moment of the hand.

use std::time::Duration;

use iced::widget::canvas::{
    self,
    Frame,
    Geometry,
    Path,
    Stroke,
};
use iced::widget::{
    Space,
    column,
    container,
    row,
    slider,
};
use iced::{
    Alignment,
    Element,
    Length,
    Radians,
    Rectangle,
    Renderer,
    Theme,
    mouse,
};

use super::scene::{
    Badge,
    DockKind,
    MarkerKind,
    Place,
    Scene,
    SeatView,
    Settings,
    TableView,
};
use super::stage::Layers;
use super::style::{
    self,
    Tone,
};
use super::ui::{
    self,
    Size,
};
use super::{
    Message,
    Play,
    wording,
};
use crate::cards::Card;
use crate::paint::{
    Art,
    AvatarArt,
    CardArt,
    CardLook,
    CardSize,
    ChipArt,
    ChipColor,
    Glow,
};

pub struct State {
    pub settings: Settings,
    pub scene: Scene,
    pub hand_number: u32,
    pub table: TableView,
    pub raise_to: u32,
    pub paused: bool,
    // Share of the player's thinking time left, when it is limited.
    pub turn_share: Option<f32>,
    pub deal_in: Duration,
}

// Places around the felt, clockwise from the bottom (the validated design).
const PLACES: [(f32, f32); 6] = [
    (720.0, 640.0),
    (310.0, 500.0),
    (310.0, 180.0),
    (720.0, 76.0),
    (1130.0, 180.0),
    (1130.0, 500.0),
];
const BET_SPOTS: [(f32, f32); 6] = [
    (590.0, 545.0),
    (480.0, 440.0),
    (470.0, 290.0),
    (560.0, 222.0),
    (970.0, 290.0),
    (960.0, 440.0),
];
const MARKER_SPOTS: [(f32, f32); 6] = [
    (615.0, 617.0),
    (453.0, 529.0),
    (515.0, 222.0),
    (880.0, 222.0),
    (925.0, 222.0),
    (1019.0, 489.0),
];
const CENTER: (f32, f32) = (720.0, 368.0);
const DOCK_X: f32 = 190.0;
const DOCK_Y: f32 = 786.0;
const DOCK_WIDTH: f32 = 1060.0;
const DOCK_HEIGHT: f32 = 150.0;
const BET_CHIP: ChipArt = ChipArt {
    color: ChipColor::Red,
    layers: 3,
    small: false,
    value: Some(5),
};
const POT_CHIPS: [ChipColor; 3] = [ChipColor::Black, ChipColor::Red, ChipColor::Green];

fn spot(
    spots: &[(f32, f32); 6],
    place: Place,
) -> (f32, f32) {
    spots.get(place.0).copied().unwrap_or(CENTER)
}

// The chip stacks the table shows, for painting them in advance.
pub fn chip_keys() -> Vec<ChipArt> {
    std::iter::once(BET_CHIP)
        .chain(POT_CHIPS.map(pot_chip))
        .collect()
}

fn pot_chip(color: ChipColor) -> ChipArt {
    ChipArt {
        color,
        layers: 2,
        small: true,
        value: None,
    }
}

pub fn view(
    art: &Art,
    state: &State,
) -> Element<'static, Message> {
    let table = &state.table;
    let mut layers = Layers::new()
        .sprite_corner(&art.table, (0.0, 0.0))
        .at(32.0, 26.0, top_bar(state))
        .at(1440.0 - 32.0 - 236.0, 26.0, top_buttons(state.paused))
        .centered((720.0, 50.0), 520.0, 44.0, scene_switcher(state.scene));

    layers = pot(layers, art, table);
    layers = board(layers, art, table);
    for (place, amount) in &table.bets {
        layers = bet(layers, art, *place, *amount);
    }
    layers = markers(layers, art, table);
    for seat in &table.seats {
        layers = seat_view(layers, art, seat, table.best.as_deref(), state.turn_share);
    }
    layers = layers
        .sprite_corner(&art.dock, (DOCK_X, DOCK_Y))
        .at(DOCK_X, DOCK_Y, dock(state));
    if state.paused {
        layers = pause(layers);
    }
    layers.into_element()
}

fn top_bar(state: &State) -> Element<'static, Message> {
    let settings = state.settings;
    column![
        ui::title(wording::TITLE, 30.0),
        ui::styled(
            wording::table_subtitle(
                settings.small_blind(),
                settings.big_blind,
                state.hand_number,
                settings.hand_limit
            ),
            15.0,
            style::MEDIUM,
            style::IVORY,
        ),
    ]
    .spacing(2)
    .into()
}

fn top_buttons(paused: bool) -> Element<'static, Message> {
    let pause = if paused {
        ui::action(
            Tone::Dark,
            Size::Small,
            wording::RESUME,
            None,
            Message::Resume,
        )
    } else {
        ui::action(
            Tone::Dark,
            Size::Small,
            wording::PAUSE,
            None,
            Message::Pause,
        )
    };
    row![
        pause.width(114),
        ui::action(
            Tone::Dark,
            Size::Small,
            wording::LEAVE,
            None,
            Message::Leave
        )
        .width(114)
    ]
    .spacing(8)
    .into()
}

// Review aid: jumps straight to any moment of a hand.
fn scene_switcher(current: Scene) -> Element<'static, Message> {
    let scenes = [
        (Scene::Turn, wording::SCENE_TURN.to_owned()),
        (Scene::Waiting, wording::SCENE_WAITING.to_owned()),
        (Scene::Showdown, wording::SCENE_SHOWDOWN.to_owned()),
        (
            Scene::Over(super::scene::EndReason::Busted),
            wording::SCENE_OVER.to_owned(),
        ),
    ];
    let chosen = scenes
        .iter()
        .map(|(scene, _)| *scene)
        .find(|scene| std::mem::discriminant(scene) == std::mem::discriminant(&current))
        .unwrap_or(current);
    row![
        ui::label(wording::PREVIEW),
        ui::choices(&scenes, chosen, Message::Show)
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn pot(
    layers: Layers,
    art: &Art,
    table: &TableView,
) -> Layers {
    let width = 300.0;
    let center = (720.0, 256.0);
    let left = center.0 - width / 2.0;
    let content = row![
        Space::new().width(118),
        ui::label(&table.pot_label),
        ui::styled(
            wording::chips(table.pot),
            28.0,
            style::SEMIBOLD,
            style::WHITE
        ),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let mut layers = layers.at(
        left,
        center.1 - 27.0,
        container(content)
            .width(width)
            .height(54)
            .align_y(Alignment::Center)
            .style(style::pill(27.0)),
    );
    for (index, color) in (0_u8..).zip(POT_CHIPS) {
        if let Some(chip) = art.chip(pot_chip(color)) {
            let x = left + 14.0 + f32::from(index) * 34.0;
            layers = layers.sprite_corner(
                chip,
                (x, center.1 + 12.0 - (chip.height - 2.0 * chip.margin)),
            );
        }
    }
    layers
}

fn board(
    mut layers: Layers,
    art: &Art,
    table: &TableView,
) -> Layers {
    let x_at = |index: u8| 510.0 + 38.0 + f32::from(index) * 86.0;
    for index in 0..5_u8 {
        layers = layers.sprite(&art.slot, (x_at(index), CENTER.1), 1.0);
    }
    for (index, card) in (0_u8..).zip(&table.board) {
        let look = look(table.best.as_deref(), *card);
        let lift = if look == CardLook::Best { 8.0 } else { 0.0 };
        let key = CardArt {
            card: *card,
            size: CardSize::Board,
            tilt: 0,
            look,
        };
        if let Some(sprite) = art.card(key) {
            layers = layers.sprite(sprite, (x_at(index), CENTER.1 - lift), 1.0);
        }
    }
    layers
}

fn look(
    best: Option<&[Card]>,
    card: Card,
) -> CardLook {
    match best {
        None => CardLook::Plain,
        Some(best) if best.contains(&card) => CardLook::Best,
        Some(_) => CardLook::Dimmed,
    }
}

fn bet(
    layers: Layers,
    art: &Art,
    place: Place,
    amount: u32,
) -> Layers {
    let (x, y) = spot(&BET_SPOTS, place);
    let label = wording::chips(amount);
    let pill_width = 26.0 + 9.5 * f32::from(u8::try_from(label.len()).unwrap_or(u8::MAX));
    let left = x - (42.0 + 10.0 + pill_width) / 2.0;
    let mut layers = layers.at(
        left + 52.0,
        y - 14.0,
        container(ui::styled(label, 16.0, style::SEMIBOLD, style::WHITE))
            .width(pill_width)
            .height(28)
            .center(Length::Fill)
            .style(style::pill(14.0)),
    );
    if let Some(chip) = art.chip(BET_CHIP) {
        let height = chip.height - 2.0 * chip.margin;
        layers = layers.sprite_corner(chip, (left, y + 17.0 - height));
    }
    layers
}

fn markers(
    mut layers: Layers,
    art: &Art,
    table: &TableView,
) -> Layers {
    let mut placed: Vec<Place> = Vec::new();
    for (kind, place, amount) in &table.markers {
        let (x, y) = spot(&MARKER_SPOTS, *place);
        // A second button on the same seat moves towards the middle.
        let already = placed.iter().filter(|other| *other == place).count();
        let step = if x < CENTER.0 { 50.0 } else { -50.0 };
        let x = x + step * f32::from(u8::try_from(already).unwrap_or(0));
        placed.push(*place);
        layers = match kind {
            MarkerKind::Dealer => layers.sprite(&art.dealer, (x, y), 1.0).centered(
                (x, y),
                40.0,
                40.0,
                ui::styled("D", 20.0, style::DISPLAY, style::rgb(0x3a2a16)),
            ),
            MarkerKind::SmallBlind | MarkerKind::BigBlind => {
                let name = if *kind == MarkerKind::SmallBlind {
                    "SB"
                } else {
                    "BB"
                };
                let amount = amount.map(wording::chips).unwrap_or_default();
                layers.sprite(&art.blind, (x, y), 1.0).centered(
                    (x, y),
                    44.0,
                    44.0,
                    column![
                        ui::styled(name, 12.0, style::BOLD, style::BRASS_LIGHT),
                        ui::styled(amount, 12.0, style::SEMIBOLD, style::IVORY),
                    ]
                    .align_x(Alignment::Center),
                )
            }
        };
    }
    layers
}

// The avatar in its ring and the name plate under it, as on the setup
// screen and at the table.
pub fn seat_plate(
    layers: Layers,
    art: &Art,
    avatar: AvatarArt,
    place: Place,
    stack: u32,
    lit: bool,
    opacity: f32,
) -> Layers {
    let (x, y) = spot(&PLACES, place);
    let mut layers = layers;
    if let Some(sprite) = art.avatar(avatar) {
        layers = layers.sprite(sprite, (x, y + 1.0), opacity);
    }
    let plate = if lit { &art.plate_lit } else { &art.plate };
    let name = wording::persona(avatar.persona);
    let text_alpha = opacity;
    layers.sprite(plate, (x, y + 82.0), opacity).centered(
        (x, y + 82.0),
        200.0,
        68.0,
        column![
            ui::styled(
                name,
                14.0,
                style::MEDIUM,
                style::alpha(style::IVORY_SOFT, 0.82 * text_alpha)
            ),
            ui::styled(
                wording::chips(stack),
                22.0,
                style::SEMIBOLD,
                style::alpha(style::STACK, text_alpha)
            ),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
}

fn seat_view(
    mut layers: Layers,
    art: &Art,
    seat: &SeatView,
    best: Option<&[Card]>,
    turn_share: Option<f32>,
) -> Layers {
    let (x, y) = spot(&PLACES, seat.place);
    let (left, top) = (x - 120.0, y - 48.0);
    let hero = seat.place.0 == 0;
    let opacity = if seat.folded { 0.6 } else { 1.0 };

    match seat.cards {
        Some(cards) => {
            let offsets = if hero { [178.0, 222.0] } else { [140.0, 176.0] };
            let upper = !hero && y < 300.0;
            let card_top = if upper { -6.0 } else { -36.0 };
            for (index, (card, offset)) in cards.iter().zip(offsets).enumerate() {
                let key = CardArt {
                    card: *card,
                    size: CardSize::Hand,
                    tilt: crate::paint::tilt_of(CardSize::Hand, index),
                    look: look(best, *card),
                };
                if let Some(sprite) = art.card(key) {
                    layers = layers.sprite(
                        sprite,
                        (left + offset + 36.0, top + card_top + 50.0),
                        opacity,
                    );
                }
            }
            if let Some(name) = seat.hand_name {
                let (label_x, label_y) = if hero {
                    (236.0, 70.0)
                } else if upper {
                    (120.0, 172.0)
                } else {
                    (194.0, -62.0)
                };
                layers = layers.centered(
                    (left + label_x, top + label_y + 13.0),
                    180.0,
                    28.0,
                    container(ui::styled(name, 14.0, style::SEMIBOLD, style::BRASS_LIGHT))
                        .padding([4.0, 12.0])
                        .style(style::pill(6.0)),
                );
            }
        }
        None if !seat.folded => {
            for (back, (offset_x, offset_y)) in art.backs.iter().zip([(136.0, 4.0), (156.0, 10.0)])
            {
                layers = layers.sprite(back, (left + offset_x + 23.0, top + offset_y + 32.0), 1.0);
            }
        }
        None => {}
    }

    let glow = if seat.winner {
        Glow::Winner
    } else if hero {
        Glow::Hero
    } else {
        Glow::None
    };
    let avatar = AvatarArt {
        persona: seat.persona,
        glow,
    };
    layers = seat_plate(
        layers,
        art,
        avatar,
        seat.place,
        seat.stack,
        hero || seat.winner,
        opacity,
    );
    if seat.acting {
        let share = if hero { turn_share } else { None };
        layers = layers.centered((x, y + 1.0), 108.0, 108.0, ring(share));
    }
    if let Some(badge) = seat.badge {
        layers = layers.centered(
            (x, top + 76.0 + 12.0),
            160.0,
            26.0,
            container(ui::styled(
                wording::badge(badge).to_uppercase(),
                12.0,
                style::BOLD,
                badge_color(badge),
            ))
            .padding([4.0, 12.0])
            .style(style::badge),
        );
    }
    layers
}

fn badge_color(badge: Badge) -> iced::Color {
    match badge {
        Badge::Bet | Badge::Raise | Badge::Wins => style::BRASS_LIGHT,
        Badge::AllIn => style::ALERT,
        Badge::Call | Badge::Check => style::MINT,
        Badge::Fold => style::alpha(style::IVORY, 0.8),
        Badge::Shows => style::IVORY,
        Badge::Out => style::alpha(style::IVORY, 0.6),
    }
}

// The acting seat's ring: the time left in gold when the turn is timed, a
// full gold ring otherwise.
fn ring(share: Option<f32>) -> Element<'static, Message> {
    canvas::Canvas::new(Ring {
        share: share.unwrap_or(1.0),
    })
    .width(108)
    .height(108)
    .into()
}

struct Ring {
    share: f32,
}

impl canvas::Program<Message> for Ring {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        let radius = 52.5;
        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_width(3.5)
                .with_color(style::alpha(iced::Color::WHITE, 0.14)),
        );
        let start = -std::f32::consts::FRAC_PI_2;
        let arc = Path::new(|path| {
            path.arc(canvas::path::Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + std::f32::consts::TAU * self.share.clamp(0.0, 1.0)),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_width(3.5)
                .with_color(style::GOLD_TIMER),
        );
        vec![frame.into_geometry()]
    }
}

fn dock(state: &State) -> Element<'static, Message> {
    let table = &state.table;
    let content: Element<'static, Message> = match table.dock.kind {
        DockKind::Turn {
            to_call,
            current_bet,
            min_raise_to,
            max_raise_to,
        } => turn_dock(state, to_call, current_bet, min_raise_to, max_raise_to),
        DockKind::Waiting => headline(&table.dock.headline, &table.dock.summary),
        DockKind::Showdown {
            can_rebuy,
        } => {
            let seconds = state
                .deal_in
                .as_secs()
                .saturating_add(u64::from(state.deal_in.subsec_millis() > 0));
            let countdown = container(
                column![
                    ui::label(wording::NEXT_HAND),
                    ui::styled(
                        wording::next_hand_in(seconds),
                        20.0,
                        style::BOLD,
                        style::BRASS_LIGHT
                    ),
                ]
                .spacing(2),
            )
            .padding([10.0, 18.0])
            .style(style::well);
            let mut actions = row![
                headline(&table.dock.headline, &table.dock.summary),
                countdown
            ]
            .spacing(24)
            .align_y(Alignment::Center);
            if can_rebuy {
                actions = actions.push(ui::action(
                    Tone::Dark,
                    Size::Large,
                    wording::REBUY,
                    None,
                    Message::Rebuy,
                ));
            }
            actions
                .push(
                    ui::action(
                        Tone::Gold,
                        Size::Large,
                        wording::DEAL_NOW,
                        None,
                        Message::DealNow,
                    )
                    .width(170),
                )
                .into()
        }
        DockKind::Over {
            can_rebuy,
        } => {
            let mut actions = row![headline(&table.dock.headline, &table.dock.summary)]
                .spacing(24)
                .align_y(Alignment::Center);
            if can_rebuy {
                actions = actions.push(
                    ui::action(
                        Tone::Dark,
                        Size::Large,
                        wording::REBUY,
                        None,
                        Message::Rebuy,
                    )
                    .width(170),
                );
            }
            actions
                .push(
                    ui::action(
                        Tone::Gold,
                        Size::Large,
                        wording::REPLAY,
                        None,
                        Message::Replay,
                    )
                    .width(200),
                )
                .into()
        }
    };
    container(content)
        .width(DOCK_WIDTH)
        .height(DOCK_HEIGHT)
        .padding([0.0, 28.0])
        .align_y(Alignment::Center)
        .into()
}

fn headline(
    headline: &str,
    summary: &str,
) -> Element<'static, Message> {
    column![
        ui::title(headline.to_owned(), 26.0),
        ui::muted(summary.to_owned())
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}

fn turn_dock(
    state: &State,
    to_call: u32,
    current_bet: u32,
    min_raise_to: u32,
    max_raise_to: u32,
) -> Element<'static, Message> {
    let pot = state.table.pot;
    let raise_to = state.raise_to;
    // "Raise to" amount for a share of the pot once the call is in.
    let pot_raise = |share_tenths: u32| {
        let pot_after_call = pot.saturating_add(to_call);
        current_bet
            .saturating_add(pot_after_call.saturating_mul(share_tenths) / 10)
            .clamp(min_raise_to, max_raise_to)
    };
    let presets = [
        (min_raise_to, wording::PRESET_MIN.to_owned()),
        (pot_raise(5), wording::PRESET_HALF_POT.to_owned()),
        (pot_raise(10), wording::PRESET_POT.to_owned()),
        (max_raise_to, wording::ALL_IN.to_owned()),
    ];
    let mut info = column![
        ui::styled(wording::YOUR_TURN, 24.0, style::DISPLAY, style::BRASS_LIGHT),
        ui::styled(
            wording::to_call(to_call, pot),
            15.0,
            style::INTER,
            style::IVORY_SOFT
        ),
    ]
    .spacing(6)
    .width(190);
    if let Some(share) = state.turn_share {
        let bar = container(Space::new().width(Length::FillPortion(1)))
            .width(Length::Fixed(186.0 * share.clamp(0.0, 1.0)))
            .height(6)
            .style(style::timer_bar);
        info = info.push(container(bar).width(186).height(6).style(style::well));
    }
    let raise = column![
        row![
            container(ui::choices(&presets, raise_to, Message::RaiseTo)).width(340),
            Space::new().width(Length::Fill),
            container(ui::styled(
                wording::chips(raise_to),
                18.0,
                style::BOLD,
                style::STACK
            ))
            .width(90)
            .height(36)
            .padding([0.0, 12.0])
            .align_x(Alignment::End)
            .align_y(Alignment::Center)
            .style(style::well),
        ]
        .align_y(Alignment::Center),
        slider(
            min_raise_to..=max_raise_to.max(min_raise_to),
            raise_to,
            Message::RaiseTo
        )
        .step(state.settings.big_blind.max(1))
        .style(style::raise_slider),
    ]
    .spacing(14)
    .width(Length::Fill);
    let (call_caption, call_detail) = if to_call == 0 {
        (wording::CHECK, None)
    } else {
        (wording::CALL, Some(wording::chips(to_call)))
    };
    let raise_caption = if raise_to >= max_raise_to {
        wording::ALL_IN
    } else if current_bet == 0 {
        wording::BET
    } else {
        wording::RAISE_TO
    };
    row![
        info,
        raise,
        row![
            ui::action(
                Tone::Red,
                Size::Large,
                wording::FOLD,
                None,
                Message::Act(Play::Fold)
            )
            .width(118),
            ui::action(
                Tone::Felt,
                Size::Large,
                call_caption,
                call_detail,
                Message::Act(Play::CheckOrCall)
            )
            .width(112),
            ui::action(
                Tone::Gold,
                Size::Large,
                raise_caption,
                Some(wording::chips(raise_to)),
                Message::Act(Play::Raise)
            )
            .width(132),
        ]
        .spacing(12),
    ]
    .spacing(24)
    .align_y(Alignment::Center)
    .into()
}

fn pause(layers: Layers) -> Layers {
    layers
        .at(
            0.0,
            0.0,
            container(Space::new())
                .width(1440)
                .height(960)
                .style(style::dim),
        )
        .centered(
            (720.0, 430.0),
            700.0,
            260.0,
            column![
                ui::title(wording::PAUSED, 64.0),
                ui::muted(wording::PAUSED_DETAIL),
                Space::new().height(12),
                ui::action(
                    Tone::Gold,
                    Size::Medium,
                    wording::RESUME,
                    None,
                    Message::Resume
                )
                .width(220),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
}
