//! The card of a troop: what it has left and what it can do.

use sim::troops::{Supply, TroopKind};

use super::{fighters_in, height_of, mend};
use crate::battle::Stationed;
use crate::hud::{CardBar, CardRow, CardState};
use crate::session::Session;
use crate::words;

const SECONDS_IN_A_MINUTE: f32 = 60.0;

pub fn card(session: &Session, troop: Stationed) -> CardState {
    let Stationed { kind, house, .. } = troop;
    let fighters = fighters_in(session, kind, house);
    let supply = troop.supply.unwrap_or_else(|| kind.full_supply(fighters));
    let height = height_of(session, house);

    let mut rows = Vec::new();
    rows.extend(magazine(kind, supply));
    rows.push(stock(kind, supply));
    rows.push(row("Дальность", words::range(kind, height)));
    if kind != TroopKind::Depot {
        rows.push(row("Меткость", percent(kind.accuracy().get())));
        rows.push(row("Стрельба", rate(kind, fighters)));
    }
    rows.push(row("Прочность дома", percent(troop.strength)));
    // The house has been bought, so it has a price.
    if let Ok(price) = game::troop_price(session.ground(), kind, house) {
        rows.push(row("Стоимость", format!("${price}")));
    }
    CardState {
        kind,
        title: words::troop_title(kind, fighters),
        bar: bar(supply),
        rows,
        refill: mend::offer(session, session.refill_price(house)),
    }
}

/// The magazine, or the whole supply of a troop without one.
fn bar(supply: Supply) -> CardBar {
    let part = |of: f32, whole: u32| of / whole.max(1) as f32;
    let Some(magazine) = supply.magazine else {
        return CardBar {
            part: part(supply.left as f32, supply.full),
            is_reloading: false,
        };
    };
    let filled = match magazine.reload {
        // The last magazine may be not full.
        Some(passed) => passed * magazine.size.min(supply.left) as f32,
        None => magazine.shots as f32,
    };
    CardBar {
        part: part(filled, magazine.size),
        is_reloading: supply.is_reloading(),
    }
}

fn magazine(kind: TroopKind, supply: Supply) -> Option<CardRow> {
    let magazine = supply.magazine?;
    let name = if kind == TroopKind::Turret {
        "Лента"
    } else {
        "Магазин"
    };
    Some(row(
        name,
        if supply.is_reloading() {
            "перезарядка".to_string()
        } else {
            format!("{} из {}", magazine.shots, magazine.size)
        },
    ))
}

fn stock(kind: TroopKind, Supply { left, full, .. }: Supply) -> CardRow {
    let name = match kind {
        TroopKind::Mortar => "Мины",
        TroopKind::Depot => "Ящики",
        TroopKind::Garrison | TroopKind::Sniper | TroopKind::Turret => "Патроны",
    };
    CardRow {
        is_bad: left == 0,
        ..row(name, format!("{left} из {full}"))
    }
}

/// As the makers of weapons count it: shots of one barrel in a minute.
fn rate(kind: TroopKind, fighters: u32) -> String {
    let shots = (kind.shots_per_second().get() * SECONDS_IN_A_MINUTE).round();
    if kind == TroopKind::Garrison {
        format!("{fighters} × {shots} в минуту")
    } else {
        format!("{shots} в минуту")
    }
}

fn row(name: &'static str, value: String) -> CardRow {
    CardRow {
        name,
        value,
        is_bad: false,
    }
}

/// Rounded up, so that a house that still stands never shows zero.
fn percent(part: f32) -> String {
    format!("{:.0}%", (part * 100.0 - 1e-3).ceil().max(0.0))
}
