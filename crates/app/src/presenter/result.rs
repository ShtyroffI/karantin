//! The screen after a wave.

use game::Outcome;

use super::part;
use crate::hud::{HudButton, ResultState};
use crate::session::Session;

pub fn state(session: &Session, outcome: Outcome) -> ResultState {
    let mut lines = vec![format!(
        "Спасено {}% жителей: {} из {}",
        part(outcome.saved, outcome.residents),
        outcome.saved,
        outcome.residents
    )];
    let buttons = if let Some(reward) = session.reward() {
        lines.push(format!("За волну ${}", reward.for_wave));
        lines.push(format!("За выживших ${}", reward.for_survivors));
        vec![(HudButton::Next, "Дальше")]
    } else if outcome.is_victory {
        lines.push("Все волны отбиты!".to_string());
        lines.push(format!(
            "Спасено за все волны: {}",
            session.saved_in_all_waves()
        ));
        vec![(HudButton::NewGame, "Начать сначала")]
    } else {
        vec![
            (HudButton::Restart, "Переиграть волну"),
            (HudButton::NewGame, "Начать сначала"),
        ]
    };
    ResultState {
        is_victory: outcome.is_victory,
        lines,
        buttons,
    }
}
