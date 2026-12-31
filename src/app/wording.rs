// Every French text of the app. The interface is French by decision of the
// project owner; this file is the only one allowed accented letters.

use super::scene::{
    Badge,
    EndReason,
};
use crate::cards::Rank;
use crate::evaluator::{
    HandCategory,
    HandRank,
};
use crate::game::SEAT_COUNT_MAX;
use crate::net::{
    Closing,
    Refusal,
};
use crate::paint::Persona;
use crate::room::Rules;

pub const TITLE: &str = "Poker";
pub const ART_FAILED: &str = "Les images du jeu n'ont pas pu être préparées.";
pub const SETUP_SUBTITLE: &str = "Texas Hold'em contre l'ordinateur";
pub const OPPONENTS: &str = "Adversaires";
pub const BLINDS: &str = "Blindes";
pub const STACK: &str = "Tapis de départ";
pub const HANDS: &str = "Mains";
pub const TIMER: &str = "Minuteur";
pub const UNLIMITED: &str = "Illimité";
pub const START: &str = "Lancer la partie";
pub const MENU: &str = "Menu";
pub const LEAVE: &str = "Quitter la partie";
pub const RESUME: &str = "Reprendre";
pub const PAUSED: &str = "Partie en pause";
pub const PAUSED_DETAIL: &str = "Le minuteur et les bots sont arrêtés. Échap pour reprendre.";
pub const YOUR_TURN: &str = "Votre tour";
pub const POT: &str = "Pot";
pub const FOLD: &str = "Se coucher";
// Folding when checking is free asks for a second press.
pub const FOLD_CONFIRM: &str = "Vraiment ?";
pub const CHECK: &str = "Parole";
pub const CALL: &str = "Suivre";
pub const BET: &str = "Miser";
pub const RAISE_TO: &str = "Relancer à";
pub const ALL_IN: &str = "Tapis";
pub const PRESET_MIN: &str = "Min";
pub const PRESET_HALF_POT: &str = "½ pot";
pub const PRESET_POT: &str = "Pot";
pub const NEXT_HAND: &str = "Main suivante";
pub const DEAL_NOW: &str = "Distribuer";
pub const REBUY: &str = "Se recaver";
pub const REPLAY: &str = "Rejouer";
pub const WAITING_DETAIL: &str = "En attente de son action.";
pub const GAME_OVER: &str = "Partie terminée";
pub const SPLIT_POT: &str = "Pot partagé";
pub const DEALING: &str = "Distribution";
pub const SHOWDOWN: &str = "Abattage";
// Playing with friends.
pub const FRIENDS_SUBTITLE: &str = "Texas Hold'em entre amis";
pub const MODE_SOLO: &str = "Contre l'ordinateur";
pub const MODE_HOST: &str = "Héberger une table";
pub const MODE_JOIN: &str = "Rejoindre une table";
pub const YOUR_NAME: &str = "Votre nom";
pub const NAME_PLACEHOLDER: &str = "Votre prénom";
pub const TABLE_CODE: &str = "Code de la table";
pub const CODE_PLACEHOLDER: &str = "Collez le code reçu";
pub const OPEN_TABLE: &str = "Ouvrir la table";
pub const JOIN: &str = "Rejoindre";
pub const OPENING: &str = "Ouverture de la table…";
pub const CONNECTING: &str = "Connexion à la table…";
pub const INVALID_NAME: &str = "Choisissez un nom de 1 à 16 caractères.";
pub const MISSING_CODE: &str = "Collez le code que l'hôte vous a envoyé.";
pub const SHARE_CODE: &str = "Code à envoyer à vos amis";
pub const COPY_CODE: &str = "Copier le code";
pub const PLAYERS: &str = "Joueurs";
pub const WAITING_PLAYERS: &str = "En attente d'au moins un autre joueur.";
pub const WAITING_HOST: &str = "L'hôte lance la partie quand tout le monde est là.";
pub const ONLINE_DETAIL: &str = "La partie continue sans vous attendre. Échap pour revenir.";

pub fn closing(closing: Closing) -> &'static str {
    match closing {
        Closing::OpenFailed => "La table n'a pas pu être ouverte. Vérifiez votre connexion.",
        Closing::InvalidCode => "Ce code ne correspond à aucune table.",
        Closing::Unreachable => "L'hôte est injoignable. Vérifiez le code et votre connexion.",
        Closing::HostLeft => "La table est fermée : la connexion avec l'hôte est perdue.",
    }
}

pub fn refusal(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Full => "La table est complète.",
        Refusal::Started => "La partie a déjà commencé sans vous.",
        Refusal::NameTaken => "Ce nom est déjà pris à cette table.",
        Refusal::InvalidName => INVALID_NAME,
    }
}

// "2 / 6"
pub fn player_count(count: usize) -> String { format!("{count} / {SEAT_COUNT_MAX}") }

// "Blindes 5 / 10, tapis de 100 blindes, 50 mains, 30 s par action"
pub fn rules(rules: Rules) -> String {
    let hands = rules.hand_limit.map_or_else(
        || "mains illimitées".to_owned(),
        |count| format!("{count} mains"),
    );
    let timer = rules.turn_seconds.map_or_else(
        || "sans minuteur".to_owned(),
        |seconds| format!("{seconds} s par action"),
    );
    format!(
        "Blindes {}, tapis de {}, {hands}, {timer}",
        blinds(rules.big_blind / 2, rules.big_blind),
        big_blinds(rules.stack_big_blinds)
    )
}

pub fn persona(persona: Persona) -> &'static str {
    match persona {
        Persona::Hero => "Vous",
        Persona::Ada => "Ada",
        Persona::Basile => "Basile",
        Persona::Chloe => "Chloe",
        Persona::Dorian => "Dorian",
        Persona::Elsa => "Elsa",
    }
}

pub fn chips(amount: u32) -> String {
    let digits = amount.to_string();
    let first = digits.len() % 3;
    digits
        .char_indices()
        .flat_map(|(index, digit)| {
            let gap = index != 0 && index % 3 == first;
            gap.then_some(' ').into_iter().chain(std::iter::once(digit))
        })
        .collect()
}

pub fn blinds(
    small: u32,
    big: u32,
) -> String {
    format!("{} / {}", chips(small), chips(big))
}

pub fn big_blinds(count: u32) -> String { format!("{count} blindes") }

pub fn hand_count(limit: Option<u32>) -> String {
    limit.map_or_else(|| UNLIMITED.to_owned(), |count| count.to_string())
}

pub fn seconds(limit: Option<u32>) -> String {
    limit.map_or_else(|| UNLIMITED.to_owned(), |seconds| format!("{seconds} s"))
}

// "Hold'em, blindes 5 / 10, main 3 sur 50"
pub fn table_subtitle(
    small: u32,
    big: u32,
    hand: u32,
    limit: Option<u32>,
) -> String {
    let progress = limit.map_or_else(
        || format!("main {hand}"),
        |limit| format!("main {hand} sur {limit}"),
    );
    format!("Hold'em, blindes {}, {progress}", blinds(small, big))
}

pub fn to_call(
    amount: u32,
    pot: u32,
) -> String {
    if amount == 0 {
        format!("Pot {}", chips(pot))
    } else {
        format!("À suivre {}, pot {}", chips(amount), chips(pot))
    }
}

pub fn thinking(name: &str) -> String { format!("{name} réfléchit") }

pub fn next_hand_in(seconds: u64) -> String { format!("dans {seconds} s") }

pub fn badge(badge: Badge) -> &'static str {
    match badge {
        Badge::Bet => "Mise",
        Badge::Raise => "Relance",
        Badge::AllIn => "Tapis",
        Badge::Call => "Suit",
        Badge::Check => "Parole",
        Badge::Fold => "Couché",
        Badge::Wins => "Gagne",
        Badge::Shows => "Montre",
        Badge::Out => "Éliminé",
    }
}

// "Relance 60": a badge and the amount of its move.
pub fn badge_with(
    badge: Badge,
    amount: Option<u32>,
) -> String {
    match amount {
        Some(amount) => format!("{} {}", self::badge(badge), chips(amount)),
        None => self::badge(badge).to_owned(),
    }
}

// "Ada relance à 60", "Vous suivez 20", "Basile se couche." `hero` says the
// player is the one who moved.
pub fn action_line(
    name: &str,
    hero: bool,
    played: Badge,
    amount: Option<u32>,
) -> String {
    let amount = amount.map(chips).unwrap_or_default();
    let verb = match (played, hero) {
        (Badge::Fold, true) => "vous couchez".to_owned(),
        (Badge::Fold, false) => "se couche".to_owned(),
        (Badge::Check, true) => "passez".to_owned(),
        (Badge::Check, false) => "passe".to_owned(),
        (Badge::Call, true) => format!("suivez {amount}"),
        (Badge::Call, false) => format!("suit {amount}"),
        (Badge::Bet, true) => format!("misez {amount}"),
        (Badge::Bet, false) => format!("mise {amount}"),
        (Badge::Raise, true) => format!("relancez à {amount}"),
        (Badge::Raise, false) => format!("relance à {amount}"),
        (Badge::AllIn, true) => format!("faites tapis à {amount}"),
        (Badge::AllIn, false) => format!("fait tapis à {amount}"),
        (Badge::Wins | Badge::Shows | Badge::Out, _) => badge(played).to_lowercase(),
    };
    format!("{name} {}.", verb.trim_end())
}

pub fn end_reason(
    reason: EndReason,
    hands: u32,
) -> String {
    match reason {
        EndReason::Busted => "Vous n'avez plus de jetons. Recavez-vous pour continuer.".to_owned(),
        EndReason::WonAll => "Vous avez remporté tous les jetons de la table.".to_owned(),
        EndReason::HandLimit => format!("Les {hands} mains sont jouées."),
    }
}

// "+1 240 jetons" or "-300 jetons", after deducting the rebuys.
pub fn net_result(
    net: i128,
    rebought: u32,
) -> String {
    let amount = u32::try_from(net.unsigned_abs()).unwrap_or(u32::MAX);
    let sign = if net < 0 { "-" } else { "+" };
    let result = format!("Bilan : {sign}{} jetons", chips(amount));
    if rebought == 0 {
        result
    } else {
        format!("{result}, recaves de {} déduites.", chips(rebought))
    }
}

fn rank_name(rank: Rank) -> &'static str {
    match rank {
        Rank::Two => "deux",
        Rank::Three => "trois",
        Rank::Four => "quatre",
        Rank::Five => "cinq",
        Rank::Six => "six",
        Rank::Seven => "sept",
        Rank::Eight => "huit",
        Rank::Nine => "neuf",
        Rank::Ten => "dix",
        Rank::Jack => "valet",
        Rank::Queen => "dame",
        Rank::King => "roi",
        Rank::Ace => "as",
    }
}

fn rank_plural(rank: Rank) -> &'static str {
    match rank {
        Rank::Jack => "valets",
        Rank::Queen => "dames",
        Rank::King => "rois",
        _ => rank_name(rank),
    }
}

// "de rois", "d'as"
fn of_rank(rank: Rank) -> String {
    if rank == Rank::Ace {
        "d'as".to_owned()
    } else {
        format!("de {}", rank_plural(rank))
    }
}

pub fn pocket_pair(rank: Rank) -> String { format!("Paire {}", of_rank(rank)) }

// "Brelan de rois", "Deux paires, rois et sept", "Quinte flush royale"
pub fn hand(hand: &HandRank) -> String {
    let mut ranks = hand.tiebreakers().iter().copied();
    let top = ranks.next().unwrap_or(Rank::Ace);
    let second = ranks.next().unwrap_or(Rank::Two);
    match hand.category() {
        HandCategory::HighCard => format!("Hauteur {}", rank_name(top)),
        HandCategory::Pair => format!("Paire {}", of_rank(top)),
        HandCategory::TwoPair => format!(
            "Deux paires, {} et {}",
            rank_plural(top),
            rank_plural(second)
        ),
        HandCategory::ThreeOfAKind => format!("Brelan {}", of_rank(top)),
        HandCategory::Straight => format!("Quinte hauteur {}", rank_name(top)),
        HandCategory::Flush => format!("Couleur hauteur {}", rank_name(top)),
        HandCategory::FullHouse => format!(
            "Full aux {} par les {}",
            rank_plural(top),
            rank_plural(second)
        ),
        HandCategory::FourOfAKind => format!("Carré {}", of_rank(top)),
        HandCategory::StraightFlush if top == Rank::Ace => "Quinte flush royale".to_owned(),
        HandCategory::StraightFlush => format!("Quinte flush hauteur {}", rank_name(top)),
    }
}

// "Vous gagnez 240", "Ada gagne 240" or a split pot, from each winner's
// name, whether they are the player, and what they won.
pub fn winners(winners: &[(String, bool, u32)]) -> String {
    match winners {
        [(_, true, amount)] => format!("Vous gagnez {}", chips(*amount)),
        [(name, false, amount)] => format!("{name} gagne {}", chips(*amount)),
        _ => SPLIT_POT.to_owned(),
    }
}

pub fn won_with(hand: Option<&HandRank>) -> String {
    hand.map_or_else(
        || "Tous les autres se sont couchés.".to_owned(),
        |hand| format!("Avec {}.", self::hand(hand).to_lowercase()),
    )
}
