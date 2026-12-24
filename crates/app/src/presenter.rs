//! Turns the state of the game into what is shown: the panel, the tip, lines, painted houses,
//! walls and marks on the ground.

use std::f32::consts::TAU;

use game::{LARGEST_COVERAGE, Prices, Refusal, Tool, walls_with_corner};
use glam::Vec2;
use render::{BarrierLook, BarrierShape, GroundMark, GroundMarks, HousePaint, Line, LineColor};
use sim::crowd::Census;
use sim::defences::{Defences, Edge, GATE_LENGTH, ON_WALL};
use sim::survey::{Prospect, Survey};
use sim::troops::TroopKind;

use crate::battle::{Battle, Stationed};
use crate::builder::WALL_REACH_POINTS;
use crate::hud::{self, BattleState, HudState, PreparationState, ResultState, ShopState};
use crate::pointer::Pointer;
use crate::session::{Notice, Session, Stage};
use crate::words;

/// Directions in which the outline of a range is drawn.
const RANGE_POINTS: usize = 64;

pub fn hud_state(session: &Session) -> HudState {
    match session.stage() {
        Stage::Preparation => HudState::Preparation(PreparationState {
            shop: shop(session),
            coverage: percent(session.coverage()),
            largest_coverage: percent(LARGEST_COVERAGE),
            safe: part(
                session.survey().safe_residents,
                session.plan().residents().len(),
            ),
            are_ranges_shown: session.are_ranges_shown(),
            message: message(session),
        }),
        Stage::Battle(battle) => HudState::Battle(battle_state(session, battle)),
        Stage::Result(_, outcome) => HudState::Result(ResultState {
            is_victory: outcome.is_victory,
            saved: part(outcome.saved, outcome.residents),
            saved_people: outcome.saved,
            all_people: outcome.residents,
        }),
    }
}

/// The small plate beside the cursor.
pub fn tip(session: &Session, pointer: &Pointer) -> Option<String> {
    let builder = session.builder();
    match builder.tool() {
        None => {
            let troop = told_troop(session, pointer.house?)?;
            Some(state_tip(session, troop))
        }
        Some(Tool::Troop(kind)) => {
            let house = pointer.house?;
            if let Some(troop) = told_troop(session, house) {
                return Some(state_tip(session, troop));
            }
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
            Ok(_) if session.money() >= Prices::GATE => format!("Ворота, ${}", Prices::GATE),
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

/// The troop in this house that the tip tells about. With a tool in the preparation the tip is
/// about buying, not about who stands there.
fn told_troop(session: &Session, house: usize) -> Option<Stationed> {
    let is_preparation = matches!(session.stage(), Stage::Preparation);
    let is_buying = is_preparation && session.builder().tool().is_some();
    session.troop_in(house).filter(|_| !is_buying)
}

/// Ranges of the troops and what is being drawn.
pub fn lines(session: &Session, pointer: Option<&Pointer>) -> Vec<Line> {
    let mut lines = Vec::new();
    if session.are_ranges_shown() {
        for troop in session.troops() {
            lines.extend(ranges(session, troop.kind, troop.house));
        }
    }
    let builder = session.builder();
    if builder.corners().len() > 1 {
        lines.push(Line {
            points: builder.corners().to_vec(),
            is_closed: false,
            color: LineColor::Zone,
        });
    }
    let Some(pointer) = pointer else {
        return lines;
    };
    if let Some(house) = pointer.house {
        let told = told_troop(session, house).map(|troop| troop.kind);
        let kind = match builder.tool() {
            Some(Tool::Troop(kind)) => Some(told.unwrap_or(kind)),
            Some(_) => None,
            None => told,
        };
        if let Some(kind) = kind {
            lines.extend(ranges(session, kind, house));
        }
    }
    lines.extend(edge_to_cursor(session, pointer));
    lines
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
            let mut shapes = planned_barriers(defences);
            let is_placing = session.builder().tool() == Some(Tool::Gate);
            if let Some(pointer) = pointer.filter(|_| is_placing)
                && let Ok(place) = gate_under(session, pointer)
            {
                shapes.extend(gate_shapes(defences, place));
            }
            shapes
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

/// Whole walls and the gates over them, as they are before the battle.
fn planned_barriers(defences: &Defences) -> Vec<BarrierShape> {
    let walls = defences.edges().map(|edge| BarrierShape {
        start: edge.start,
        end: edge.end,
        kind: BarrierLook::Wall,
        strength: 1.0,
    });
    let gates = defences.gates.iter();
    walls
        .chain(gates.flat_map(|&gate| gate_shapes(defences, gate)))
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
    let metre = Prices::METRE_OF_WALL;
    let gate = Prices::GATE;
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
    let name = words::troop_name(kind);
    let tip = if kind == TroopKind::Garrison {
        let fighters = words::fighters(fighters_in(session, kind, house));
        format!("{name}, {fighters}, ${price}")
    } else {
        format!("{name}, ${price}")
    };
    words::with_range(tip, kind, height_of(session, house))
}

/// A troop that stands in a house.
fn state_tip(session: &Session, troop: Stationed) -> String {
    let fighters = fighters_in(session, troop.kind, troop.house);
    let supply = troop
        .supply
        .unwrap_or_else(|| troop.kind.full_supply(fighters));
    let state = words::troop_state(troop.kind, fighters, supply);
    words::with_range(state, troop.kind, height_of(session, troop.house))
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
    if price > session.money() {
        format!("Стена: ${price}, не хватает денег")
    } else {
        format!("Стена: ${price}")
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
    })
}

/// One outline, or two for a troop that cannot shoot close by.
fn ranges(session: &Session, kind: TroopKind, house: usize) -> Vec<Line> {
    let Some(building) = session.ground().house(house) else {
        return Vec::new();
    };
    let range = kind.range(building.height);
    [*range.start(), *range.end()]
        .into_iter()
        .filter(|&distance| distance > 0.0)
        .map(|distance| Line {
            points: around(building.footprint.outline(), distance),
            is_closed: true,
            color: LineColor::Range,
        })
        .collect()
}

/// Points at this distance from a house: range is measured from its walls.
fn around(corners: &[Vec2], distance: f32) -> Vec<Vec2> {
    let point = |index: usize| {
        let direction = Vec2::from_angle(index as f32 / RANGE_POINTS as f32 * TAU);
        let along = |corner: &&Vec2| corner.dot(direction);
        let farthest = corners.iter().max_by(|a, b| along(a).total_cmp(&along(b)));
        farthest.copied().unwrap_or_default() + direction * distance
    };
    (0..RANGE_POINTS).map(point).collect()
}

fn gate_under(session: &Session, pointer: &Pointer) -> Result<Vec2, Refusal> {
    session
        .plan()
        .gate_place(pointer.ground, pointer.reach(WALL_REACH_POINTS))
}

/// A gate covers a piece of every wall it stands on.
fn gate_shapes(defences: &Defences, gate: Vec2) -> impl Iterator<Item = BarrierShape> {
    let walls = defences
        .edges()
        .filter(move |edge| edge.distance(gate) < ON_WALL);
    walls.map(move |edge| {
        let middle = edge.nearest(gate);
        BarrierShape {
            start: edge.at((middle - GATE_LENGTH / 2.0).max(0.0)),
            end: edge.at((middle + GATE_LENGTH / 2.0).min(edge.length())),
            kind: BarrierLook::Gate,
            strength: 1.0,
        }
    })
}

#[cfg(test)]
mod tests;
