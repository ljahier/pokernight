// The desktop app: a setup screen and the table, drawn on a 1440 x 960 stage
// scaled to the window. For now the table plays fixed sample scenes so the
// look and the flow can be reviewed before the engine is wired in.

mod scene;
mod setup;
mod stage;
mod style;
mod table;
mod ui;
mod wording;

use std::cell::Cell;
use std::time::{
    Duration,
    Instant,
};

use iced::{
    Element,
    Size,
    Subscription,
    Task,
    keyboard,
    time,
    window,
};

use self::scene::{
    DockKind,
    EndReason,
    Scene,
    Settings,
};
use crate::paint::{
    self,
    Art,
    AvatarArt,
    CardLook,
    CardSize,
    Glow,
    Persona,
};

pub const STAGE_WIDTH: f32 = 1440.0;
pub const STAGE_HEIGHT: f32 = 960.0;
// The window opens on the whole stage at four fifths of its size, 1152 x 768
// points, and the stage follows the window when it is resized.
const WINDOW: Size = Size::new(STAGE_WIDTH, STAGE_HEIGHT);
const SCALE: f32 = 0.8;
const MIN_SCALE: f32 = 0.4;
const WAITING: Duration = Duration::from_millis(2_500);
const AUTO_DEAL: Duration = Duration::from_secs(6);

pub fn run() -> iced::Result {
    style::FONTS
        .into_iter()
        .fold(
            iced::application(App::boot, App::update, App::view),
            iced::Application::font,
        )
        .title(wording::TITLE)
        .window(window::Settings {
            size: WINDOW,
            resizable: true,
            ..window::Settings::default()
        })
        .default_font(style::INTER)
        .subscription(App::subscription)
        .scale_factor(App::scale_factor)
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Setup,
    Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Bots(usize),
    BigBlind(u32),
    Stack(u32),
    Hands(Option<u32>),
    Timer(Option<u32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Fold,
    CheckOrCall,
    Raise,
}

#[derive(Debug, Clone, Copy)]
pub enum Message {
    Resized(Size),
    Escape,
    Tick(Instant),
    Choose(Choice),
    Start,
    Leave,
    Pause,
    Resume,
    Show(Scene),
    Act(Play),
    RaiseTo(u32),
    DealNow,
    Rebuy,
    Replay,
}

pub struct App {
    art: Option<Art>,
    // How many screen points one stage unit takes.
    scale: f32,
    // The scale iced last read from `scale_factor` and converts window sizes
    // with; it lags behind `scale` while resize events queue up.
    applied_scale: Cell<f32>,
    screen: Screen,
    settings: Settings,
    scene: Scene,
    hand_number: u32,
    rebought: u32,
    raise_to: u32,
    paused: bool,
    // Time spent in the current scene, paused time excluded.
    elapsed: Duration,
    last_tick: Option<Instant>,
}

impl App {
    fn boot() -> Self {
        let art = Art::build()
            .inspect_err(
                |error| tracing::error!(message = "Painting the materials failed.", %error),
            )
            .ok();
        Self::new(art)
    }

    fn new(art: Option<Art>) -> Self {
        let mut app = Self {
            art,
            scale: SCALE,
            applied_scale: Cell::new(SCALE),
            screen: Screen::Setup,
            settings: Settings::default(),
            scene: Scene::Turn,
            hand_number: 1,
            rebought: 0,
            raise_to: 0,
            paused: false,
            elapsed: Duration::ZERO,
            last_tick: None,
        };
        app.prepare_art();
        app
    }

    fn scale_factor(&self) -> f32 {
        self.applied_scale.set(self.scale);
        self.scale
    }

    // iced reports the new size in stage units at the scale it applies; back
    // in screen points it gives the scale that fits the stage into the window.
    fn resize(
        &mut self,
        size: Size,
    ) {
        let applied = self.applied_scale.get();
        let width = size.width * applied;
        let height = size.height * applied;
        self.scale = (width / STAGE_WIDTH)
            .min(height / STAGE_HEIGHT)
            .max(MIN_SCALE);
    }

    fn subscription(&self) -> Subscription<Message> {
        let clock_runs = self.screen == Screen::Table
            && !self.paused
            && match self.scene {
                Scene::Turn => self.settings.turn_seconds.is_some(),
                Scene::Waiting | Scene::Showdown => true,
                Scene::Over(_) => false,
            };
        let resize = Subscription::batch([
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            keyboard::listen().filter_map(|event| match event {
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                } => Some(Message::Escape),
                _ => None,
            }),
        ]);
        if clock_runs {
            Subscription::batch([
                resize,
                time::every(Duration::from_millis(100)).map(Message::Tick),
            ])
        } else {
            resize
        }
    }

    fn update(
        &mut self,
        message: Message,
    ) -> Task<Message> {
        match message {
            Message::Resized(size) => self.resize(size),
            Message::Tick(now) => self.tick(now),
            Message::Choose(choice) => {
                self.choose(choice);
                self.prepare_art();
            }
            Message::Start | Message::Replay => {
                self.screen = Screen::Table;
                self.hand_number = 1;
                self.rebought = 0;
                self.paused = false;
                self.show(Scene::Turn);
            }
            Message::Leave => {
                self.screen = Screen::Setup;
                self.paused = false;
            }
            Message::Escape if self.screen == Screen::Table => {
                return self.update(if self.paused {
                    Message::Resume
                } else {
                    Message::Pause
                });
            }
            Message::Escape => {}
            Message::Pause => self.paused = true,
            Message::Resume => {
                self.paused = false;
                self.last_tick = None;
            }
            Message::Show(scene) => self.show(scene),
            Message::Act(_) => self.show(Scene::Waiting),
            Message::RaiseTo(amount) => self.raise_to = amount,
            Message::DealNow => self.next_hand(),
            Message::Rebuy => {
                self.rebought = self.rebought.saturating_add(self.settings.stack());
                if matches!(self.scene, Scene::Over(_)) {
                    self.next_hand();
                }
            }
        }
        Task::none()
    }

    fn choose(
        &mut self,
        choice: Choice,
    ) {
        let settings = &mut self.settings;
        match choice {
            Choice::Bots(count) => settings.bot_count = count,
            Choice::BigBlind(big_blind) => settings.big_blind = big_blind,
            Choice::Stack(big_blinds) => settings.stack_big_blinds = big_blinds,
            Choice::Hands(limit) => settings.hand_limit = limit,
            Choice::Timer(seconds) => settings.turn_seconds = seconds,
        }
    }

    fn tick(
        &mut self,
        now: Instant,
    ) {
        let step = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        self.last_tick = Some(now);
        self.elapsed = self.elapsed.saturating_add(step);
        match self.scene {
            Scene::Turn if self.turn_left().is_some_and(|left| left.is_zero()) => {
                self.show(Scene::Waiting)
            }
            Scene::Waiting if self.elapsed >= WAITING => self.show(Scene::Showdown),
            Scene::Showdown if self.elapsed >= AUTO_DEAL => self.next_hand(),
            _ => {}
        }
    }

    fn turn_left(&self) -> Option<Duration> {
        let limit = Duration::from_secs(u64::from(self.settings.turn_seconds?));
        Some(limit.saturating_sub(self.elapsed))
    }

    fn next_hand(&mut self) {
        let limit_reached = self
            .settings
            .hand_limit
            .is_some_and(|limit| self.hand_number >= limit);
        if limit_reached {
            self.show(Scene::Over(EndReason::HandLimit));
        } else {
            self.hand_number = self.hand_number.saturating_add(1);
            self.show(Scene::Turn);
        }
    }

    fn show(
        &mut self,
        scene: Scene,
    ) {
        self.scene = scene;
        self.elapsed = Duration::ZERO;
        self.last_tick = None;
        if let DockKind::Turn {
            current_bet,
            min_raise_to,
            max_raise_to,
            ..
        } = self.view_model().dock.kind
        {
            // Start from half the pot, as the presets do.
            self.raise_to = current_bet
                .saturating_mul(3)
                .clamp(min_raise_to, max_raise_to.max(min_raise_to));
        }
        self.prepare_art();
    }

    fn view_model(&self) -> scene::TableView {
        scene::sample(self.scene, self.settings, self.rebought)
    }

    // Paints the cards, chips and avatars the samples use.
    fn prepare_art(&mut self) {
        let Some(art) = self.art.as_mut() else {
            return;
        };
        let (hands, board) = scene::sample_cards();
        let looks = [CardLook::Plain, CardLook::Best, CardLook::Dimmed];
        let cards = paint::card_keys(&hands, CardSize::Hand, &looks)
            .into_iter()
            .chain(paint::card_keys(&board, CardSize::Board, &looks));
        let chips = table::chip_keys();
        let avatars = std::iter::once(Persona::Hero)
            .chain(Persona::BOTS)
            .flat_map(|persona| {
                [Glow::None, Glow::Hero, Glow::Winner].map(|glow| AvatarArt {
                    persona,
                    glow,
                })
            });
        if let Err(error) = art.prepare(cards, chips, avatars) {
            tracing::warn!(message = "Painting failed.", %error);
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(art) = self.art.as_ref() else {
            return iced::widget::text(wording::ART_FAILED).into();
        };
        let content = match self.screen {
            Screen::Setup => setup::view(art, self.settings),
            Screen::Table => table::view(
                art,
                &table::State {
                    settings: self.settings,
                    scene: self.scene,
                    hand_number: self.hand_number,
                    table: self.view_model(),
                    raise_to: self.raise_to,
                    paused: self.paused,
                    turn_share: self.turn_left().zip(self.settings.turn_seconds).map(
                        |(left, total)| {
                            left.as_secs_f32()
                                / f32::from(u16::try_from(total).unwrap_or(u16::MAX)).max(1.0)
                        },
                    ),
                    deal_in: AUTO_DEAL.saturating_sub(self.elapsed),
                },
            ),
        };
        stage::room(art, content)
    }
}
