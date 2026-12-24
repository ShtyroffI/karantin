//! Turns the state of the game into what is shown: the panel, the tip, lines, painted houses,
//! walls and marks on the ground.

use std::f32::consts::TAU;

use game::{LARGEST_COVERAGE, Prices, Refusal, Tool};
use glam::Vec2;
use render::{BarrierLook, BarrierShape, GroundMark, GroundMarks, HousePaint, Line, LineColor};
use sim::crowd::Census;
use sim::defences::{Defences, Edge, GATE_LENGTH, ON_WALL};
use sim::survey::{Prospect, Survey};
use sim::troops::TroopKind;

use crate::battle::Battle;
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
            let house = pointer.house?;
            let kind = session.troop_in(house)?;
            let price = game::troop_price(session.ground(), kind, house).ok()?;
            Some(troop_tip(session, kind, house, price))
        }
        Some(Tool::Troop(kind)) => {
            let house = pointer.house?;
            Some(match session.check_troop(kind, house) {
                Ok(price) => troop_tip(session, kind, house, price),
                Err(refusal) => words::refusal(refusal).to_string(),
            })
        }
        Some(Tool::Zone) => {
            if builder.corners().is_empty() {
                return None;
            }
            Some(
                match session
                    .plan()
                    .check_corner(builder.corners(), pointer.ground)
                {
                    Ok(()) => wall_tip(session, &zone_walls(builder.corners(), pointer.ground)),
                    Err(refusal) => words::refusal(refusal).to_string(),
                },
            )
        }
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

/// Ranges of the troops and what is being drawn.
pub fn lines(session: &Session, pointer: Option<&Pointer>) -> Vec<Line> {
    let mut lines = Vec::new();
    if session.are_ranges_shown() {
        for (kind, house) in session.troops() {
            lines.extend(ranges(session, kind, house));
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
        let kind = match builder.tool() {
            Some(Tool::Troop(kind)) => Some(kind),
            Some(_) => None,
            None => session.troop_in(house),
        };
        if let Some(kind) = kind {
            lines.extend(ranges(session, kind, house));
        }
    }
    lines.extend(edge_to_cursor(session, pointer.ground));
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
        .filter(|&(_, house)| is_free(house))
        .map(|(kind, house)| (house, HousePaint::Troop(kind)))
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

fn troop_tip(session: &Session, kind: TroopKind, house: usize, price: u32) -> String {
    let name = words::troop_name(kind);
    let surface = session
        .ground()
        .house(house)
        .map_or(0.0, |building| building.footprint.surface());
    if kind == TroopKind::Garrison {
        let fighters = words::fighters(kind.fighters(surface));
        format!("{name}, {fighters}, ${price}")
    } else {
        format!("{name}, ${price}")
    }
}

/// The walls of the zone with the cursor as its next corner, closed back to the first one.
fn zone_walls(corners: &[Vec2], cursor: Vec2) -> Vec<Edge> {
    let mut points = corners.to_vec();
    points.push(cursor);
    // Two corners only have one wall between them.
    if corners.len() > 1 {
        points.extend(corners.first());
    }
    points
        .windows(2)
        .map(|pair| Edge {
            start: pair[0],
            end: pair[1],
        })
        .collect()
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
fn edge_to_cursor(session: &Session, cursor: Vec2) -> Option<Line> {
    let builder = session.builder();
    let (start, is_allowed) = if let Some(&last) = builder.corners().last() {
        let is_crossing = session.plan().check_corner(builder.corners(), cursor);
        let price = wall_price(session, &zone_walls(builder.corners(), cursor));
        (last, is_crossing.is_ok() && price <= session.money())
    } else {
        let start = builder.wall_start()?;
        let wall = Edge { start, end: cursor };
        (start, session.plan().check_wall(wall).is_ok())
    };
    Some(Line {
        points: vec![start, cursor],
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
    let range = kind.range();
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
