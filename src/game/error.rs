use crate::chips::Chips;
use crate::game::{
    SEAT_COUNT_MAX,
    SEAT_COUNT_MIN,
    SeatId,
};
use crate::{
    cards,
    evaluator,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a table seats {SEAT_COUNT_MIN} to {SEAT_COUNT_MAX} players, got {seat_count}")]
    InvalidSeatCount { seat_count: usize },
    #[error("seat {seat} starts without chips")]
    EmptyStack { seat: SeatId },
    #[error(
        "blinds must be positive with the small blind at most the big blind, got {small}/{big}"
    )]
    InvalidBlinds { small: Chips, big: Chips },
    #[error("the total chip count does not fit in 64 bits")]
    ChipOverflow,
    #[error("a hand is already in progress")]
    HandInProgress,
    #[error("no hand is in progress")]
    NoHandInProgress,
    #[error("at least {SEAT_COUNT_MIN} players need chips to start a hand")]
    NotEnoughPlayers,
    #[error("seat {seat} does not exist")]
    SeatNotFound { seat: SeatId },
    #[error("it is seat {expected}'s turn, not seat {actual}'s")]
    NotYourTurn { expected: SeatId, actual: SeatId },
    #[error("cannot check while facing {call_amount} to call")]
    CannotCheck { call_amount: Chips },
    #[error("there is nothing to call")]
    NothingToCall,
    #[error("raising is not allowed now")]
    RaiseNotAllowed,
    #[error("cannot raise to {to}, the allowed range is {min_to} to {max_to}")]
    InvalidRaise {
        to: Chips,
        min_to: Chips,
        max_to: Chips,
    },
    #[error("deck failure")]
    Deck(#[source] cards::Error),
    #[error("hand evaluation failure")]
    Evaluation(#[source] evaluator::Error),
}

impl From<cards::Error> for Error {
    fn from(error: cards::Error) -> Self { Self::Deck(error) }
}

impl From<evaluator::Error> for Error {
    fn from(error: evaluator::Error) -> Self { Self::Evaluation(error) }
}
