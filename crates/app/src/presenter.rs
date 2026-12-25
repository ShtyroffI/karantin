//! Turns the state of the game into what is shown: the panel, the tip, the cards, lines, ranges,
//! painted houses, walls and marks on the ground.

mod card;
mod mend;
mod result;

use game::{LARGEST_COVERAGE, Prices, Refusal, Tool, walls_with_corner};
use glam::Vec2;
use render::{
    BarrierShape, GroundMark, GroundMarks, HEIGHT_STEPS, HousePaint, Line, LineColor, Reach,
};
use sim::barriers;
use sim::crowd::Census;
use sim::defences::{Defences, Edge};
use sim::survey::{Prospect, Survey};
use sim::troops::{TroopKind, height_bonus};

use crate::battle::{Battle, Stationed};
use crate::builder::WALL_REACH_POINTS;
use crate::hud::{
    self, BattleState, CardState, HudState, LegendState, LegendStep, PreparationState, ShopState,
    Tip,
};
use crate::pointer::Pointer;
use crate::session::{Notice, Session, Stage};
use crate::words;
use crate::world;

pub fn hud_state(session: &Session) -> HudState {
    match session.stage() {
        Stage::Preparation => HudState::Preparation(PreparationState {
            shop: shop(session),
            wave: words::wave(session.wave_number()),
            repair: mend::offer(session, session.plan().repair_price()),
            refill: mend::offer(session, session.plan().refill_price()),
            coverage: percent(session.coverage()),
            largest_coverage: percent(LARGEST_COVERAGE),
            safe: part(
                session.survey().safe_residents,
                session.plan().residents().len(),
            ),
            are_ranges_shown: session.are_ranges_shown(),
            are_heights_shown: session.are_heights_shown(),
            message: message(session),
        }),
        Stage::Battle(battle) => HudState::Battle(battle_state(session, battle)),
        Stage::Result(_, outcome) => HudState::Result(result::state(session, *outcome)),
    }
}

/// The small plate beside the cursor: the card of the troop there, or a line about what a click
/// would do.
pub fn tip(session: &Session, pointer: &Pointer) -> Option<Tip> {
    match pointer.house.and_then(|house| told_troop(session, house)) {
        // It is on the screen already.
        Some(troop) if session.pinned().is_some_and(|own| own.house == troop.house) => None,
        Some(troop) => Some(Tip::Card(card::card(session, troop))),
        None => text_tip(session, pointer).map(Tip::Text),
    }
}

/// The card that a click has left on the screen.
pub fn pinned_card(session: &Session) -> Option<CardState> {
    session.pinned().map(|troop| card::card(session, troop))
}

/// The scale of the colours of the houses, while they show heights.
pub fn legend(session: &Session) -> Option<LegendState> {
    let step = |&(metres, color): &(f32, [u8; 3])| LegendStep {
        color,
        metres: format!("{metres}"),
        bonus: format!("+{:.0}", height_bonus(metres)),
    };
    session.are_heights_shown().then(|| LegendState {
        tallest: format!("самый высокий {:.0} м", session.tallest_house()),
        steps: HEIGHT_STEPS.iter().map(step).collect(),
    })
}

fn text_tip(session: &Session, pointer: &Pointer) -> Option<String> {
    let builder = session.builder();
    match builder.tool() {
        None => mend::tip(session, pointer),
        Some(Tool::Troop(kind)) => {
            let house = pointer.house?;
            Some(match session.check_troop(kind, house) {
                Ok(price) => troop_tip(session, kind, house, price),
                Err(refusal) => words::refusal(refusal).to_string(),
            })
        }
        Some(Tool::Zone) => zone_tip(session, pointer),
        Some(Tool::Wall) => {
            let start = builder.wall_start()?;
            let end = pointer.ground;
            Some(match session.plan().check_wall(Edge { start, end }) {
                Ok(_) | Err(Refusal::NoMoney) => wall_tip(session, &[Edge { start, end }]),
                Err(refusal) => words::refusal(refusal).to_string(),
            })
        }
        Some(Tool::Gate) => Some(match gate_under(session, pointer) {
            Ok(_) if session.money() >= Prices::gate() => format!("Ворота, ${}", Prices::gate()),
            Ok(_) => words::refusal(Refusal::NoMoney).to_string(),
            Err(refusal) => words::refusal(refusal).to_string(),
        }),
    }
}

/// The price of the walls of the zone being drawn, or why the click would be refused.
fn zone_tip(session: &Session, pointer: &Pointer) -> Option<String> {
    let drawn = session.builder().corners();
    let first = *drawn.first()?;
    let next = next_corner(session, pointer);
    // Right after the first click there is no wall to tell about.
    if drawn.len() == 1 && next == first {
        return None;
    }
    Some(match session.plan().check_next_corner(drawn, next) {
        // The price of the wall says what is missing.
        Ok(()) | Err(Refusal::NoMoney) => wall_tip(session, &walls_with_corner(drawn, next)),
        Err(refusal) => words::refusal(refusal).to_string(),
    })
}

/// The troop in this house that the card tells about. With a tool in the preparation the tip is
/// about buying, not about who stands there.
fn told_troop(session: &Session, house: usize) -> Option<Stationed> {
    let is_preparation = matches!(session.stage(), Stage::Preparation);
    let is_buying = is_preparation && session.builder().tool().is_some();
    session.troop_in(house).filter(|_| !is_buying)
}

/// How far all troops reach, while that is shown.
pub fn ranges(session: &Session) -> Vec<Reach> {
    if !session.are_ranges_shown() {
        return Vec::new();
    }
    let troops = session.troops().into_iter();
    troops
        .map(|troop| reach(session, troop.kind, troop.house))
        .collect()
}

/// How far the troop under the cursor reaches, or the one that a click would put there.
pub fn hovered_range(session: &Session, pointer: Option<&Pointer>) -> Option<Reach> {
    let house = pointer?.house?;
    let told = told_troop(session, house).map(|troop| troop.kind);
    let kind = match session.builder().tool() {
        Some(Tool::Troop(kind)) => told.unwrap_or(kind),
        Some(_) => return None,
        None => told?,
    };
    Some(reach(session, kind, house))
}

/// What is being drawn, and the outlines of the houses that have to stand out.
pub fn lines(session: &Session, pointer: Option<&Pointer>) -> Vec<Line> {
    let mut lines = Vec::new();
    lines.extend(session.pinned().and_then(|troop| roof(session, troop)));
    if session.are_heights_shown() {
        // The blue of a turret is lost among the blue of the heights.
        let troops = session.troops().into_iter();
        lines.extend(troops.filter_map(|troop| roof(session, troop)));
    }
    let builder = session.builder();
    if builder.corners().len() > 1 {
        lines.push(Line {
            points: builder.corners().to_vec(),
            is_closed: false,
            color: LineColor::Zone,
            height: 0.0,
        });
    }
    lines.extend(pointer.and_then(|pointer| edge_to_cursor(session, pointer)));
    lines
}

/// The outline of the roof over this troop.
fn roof(session: &Session, troop: Stationed) -> Option<Line> {
    let building = session.ground().house(troop.house)?;
    Some(Line {
        points: building.footprint.outline().to_vec(),
        is_closed: true,
        color: LineColor::Roof,
        height: building.height,
    })
}

/// Houses with troops, and the house under a troop tool.
pub fn paints(session: &Session, pointer: Option<&Pointer>) -> Vec<(usize, HousePaint)> {
    let hovered = match (session.builder().tool(), pointer.and_then(|at| at.house)) {
        (Some(Tool::Troop(kind)), Some(house)) => {
            let paint = match session.check_troop(kind, house) {
                Ok(_) => HousePaint::Allowed,
                Err(_) => HousePaint::Forbidden,
            };
            Some((house, paint))
        }
        _ => None,
    };
    let is_free = |house| hovered.is_none_or(|(under, _)| under != house);
    let troops = session.troops().into_iter();
    troops
        .filter(|troop| is_free(troop.house))
        .map(|troop| (troop.house, HousePaint::Troop(troop.kind)))
        .chain(hovered)
        .collect()
}

/// Walls and gates, with the gate that a click would put.
pub fn barriers(session: &Session, pointer: Option<&Pointer>) -> Vec<BarrierShape> {
    match session.stage() {
        Stage::Preparation => {
            let defences = session.plan().defences();
            let is_placing = session.builder().tool() == Some(Tool::Gate);
            let place = pointer
                .filter(|_| is_placing)
                .and_then(|pointer| gate_under(session, pointer).ok());
            let Some(place) = place else {
                return planned_barriers(defences);
            };
            let mut with_gate = defences.clone();
            with_gate.gates.push(place);
            planned_barriers(&with_gate)
        }
        Stage::Battle(battle) | Stage::Result(battle, _) => {
            let heard = &battle.report.barriers;
            // Until the city tells about its walls, they are shown as they were planned.
            if heard.is_empty() {
                planned_barriers(session.plan().defences())
            } else {
                heard.clone()
            }
        }
    }
}

/// Walls and gates cut and worn as the battle will find them.
fn planned_barriers(defences: &Defences) -> Vec<BarrierShape> {
    barriers::planned(defences)
        .iter()
        .map(world::shape)
        .collect()
}

/// Where residents are safe and, before the battle, where they will come from.
pub fn ground_marks(survey: &Survey, shows_catchment: bool) -> GroundMarks {
    let mark = |prospect: &Prospect| match prospect {
        Prospect::Safe => GroundMark::Zone,
        Prospect::WillCome if shows_catchment => GroundMark::Catchment,
        Prospect::WillCome | Prospect::Outside => GroundMark::None,
    };
    GroundMarks {
        south_west: survey.south_west,
        cell: survey.cell,
        columns: survey.columns,
        rows: survey.rows,
        marks: survey.prospects.iter().map(mark).collect(),
    }
}

fn battle_state(session: &Session, battle: &Battle) -> BattleState {
    let Census {
        healthy,
        bitten,
        zombies,
        dead,
    } = battle.report.census;
    BattleState {
        wave: words::wave(session.wave_number()),
        remaining: part(healthy, healthy + bitten + zombies + dead),
        zombies,
        speed: session.clock.speed(),
        out_of_ammunition: session
            .troops()
            .iter()
            .filter(|troop| troop.is_out_of_ammunition())
            .count(),
        shop: battle.is_shop_open.then(|| shop(session)),
        message: message(session),
    }
}

fn shop(session: &Session) -> ShopState {
    let money = session.money();
    let price = |text: String, lowest: u32| hud::Price {
        text,
        is_affordable: money >= lowest,
    };
    let troops = TroopKind::ALL.map(|kind| {
        let (lowest, highest) = Prices::of_troop(kind);
        let text = if lowest == highest {
            format!("${lowest}")
        } else {
            format!("${lowest}-${highest}")
        };
        (Tool::Troop(kind), price(text, lowest))
    });
    let metre = Prices::metre_of_wall();
    let gate = Prices::gate();
    let buildings = [
        (Tool::Zone, price(format!("${metre}/м"), metre)),
        (Tool::Wall, price(format!("${metre}/м"), metre)),
        (Tool::Gate, price(format!("${gate}"), gate)),
    ];
    ShopState {
        money,
        chosen: session.builder().tool(),
        prices: hud::Prices(troops.into_iter().chain(buildings).collect()),
    }
}

fn message(session: &Session) -> Option<String> {
    session.notice().map(|notice| match notice {
        Notice::Refused(refusal) => words::refusal(refusal).to_string(),
        Notice::NoGates => {
            "Есть зона без ворот: туда никто не сможет войти. Нажмите ещё раз, чтобы начать"
                .to_string()
        }
    })
}

fn percent(part: f32) -> u32 {
    (part * 100.0).round() as u32
}

/// Percent of people, rounded down: one hundred means everyone.
fn part(count: usize, all: usize) -> u32 {
    (count * 100 / all.max(1)) as u32
}

/// A troop that can be put here and its price.
fn troop_tip(session: &Session, kind: TroopKind, house: usize, price: u32) -> String {
    let name = words::troop_title(kind, fighters_in(session, kind, house));
    let range = words::range(kind, height_of(session, house));
    let verb = if kind == TroopKind::Depot {
        "возит"
    } else {
        "бьёт"
    };
    format!("{name}, ${price}, {verb} на {range}")
}

fn height_of(session: &Session, house: usize) -> f32 {
    let building = session.ground().house(house);
    building.map_or(0.0, |building| building.height)
}

fn fighters_in(session: &Session, kind: TroopKind, house: usize) -> u32 {
    let surface = session
        .ground()
        .house(house)
        .map_or(0.0, |building| building.footprint.surface());
    kind.fighters(surface)
}

/// Where the next click would put a corner of the zone: near the first one it closes the zone.
fn next_corner(session: &Session, pointer: &Pointer) -> Vec2 {
    let builder = session.builder();
    match builder.corners().first() {
        Some(&first) if builder.closes_at(pointer) => first,
        _ => pointer.ground,
    }
}

fn wall_price(session: &Session, edges: &[Edge]) -> u32 {
    game::wall_price(session.ground(), edges.iter().copied())
}

fn wall_tip(session: &Session, edges: &[Edge]) -> String {
    let price = wall_price(session, edges);
    with_shortage(session, format!("Стена: ${price}"), price)
}

/// Adds that the money left is not enough for this price, if it is not.
fn with_shortage(session: &Session, tip: String, price: u32) -> String {
    if price > session.money() {
        format!("{tip}, не хватает денег")
    } else {
        tip
    }
}

/// From the last corner of the zone or the start of the wall to the cursor.
fn edge_to_cursor(session: &Session, pointer: &Pointer) -> Option<Line> {
    let builder = session.builder();
    let (start, end, is_allowed) = if let Some(&last) = builder.corners().last() {
        let next = next_corner(session, pointer);
        let answer = session.plan().check_next_corner(builder.corners(), next);
        (last, next, answer.is_ok())
    } else {
        let start = builder.wall_start()?;
        let end = pointer.ground;
        let is_allowed = session.plan().check_wall(Edge { start, end }).is_ok();
        (start, end, is_allowed)
    };
    // A line to where it starts would show only its colour.
    if start == end {
        return None;
    }
    Some(Line {
        points: vec![start, end],
        is_closed: false,
        color: if is_allowed {
            LineColor::Zone
        } else {
            LineColor::Forbidden
        },
        height: 0.0,
    })
}

fn reach(session: &Session, kind: TroopKind, house: usize) -> Reach {
    Reach {
        kind,
        house,
        range: kind.range(height_of(session, house)),
    }
}

fn gate_under(session: &Session, pointer: &Pointer) -> Result<Vec2, Refusal> {
    session
        .plan()
        .gate_place(pointer.ground, pointer.reach(WALL_REACH_POINTS))
}

#[cfg(test)]
mod tests;
