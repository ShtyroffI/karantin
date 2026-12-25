//! What the defences are worth: the price of each thing less the price of its repair or refill.
//! Repairs are rounded up and never cost more than the thing, so that rounding never pays.

use glam::Vec2;
use sim::barriers::Barrier;
use sim::defences::{Defences, Edge, GATE_LENGTH, WornPiece, edges};
use sim::ground::Ground;

use crate::prices::{Prices, troop_price, wall_price};

pub(crate) fn worth(ground: &Ground, defences: &Defences) -> u32 {
    total([
        walls_worth(ground, defences),
        gates_worth(defences),
        troops_worth(ground, defences),
    ])
}

/// The player may set prices so high that together they do not fit.
fn total(prices: impl IntoIterator<Item = u32>) -> u32 {
    prices.into_iter().fold(0, u32::saturating_add)
}

/// Metres of a wall that the piece has lost.
pub(crate) fn lost_metres(ground: &Ground, worn: &WornPiece) -> f32 {
    (1.0 - worn.strength) * ground.wall_length(worn.edge)
}

fn walls_worth(ground: &Ground, defences: &Defences) -> u32 {
    let all: Vec<Edge> = defences.edges().collect();
    let mut lost = vec![0.0; all.len()];
    // Each worn piece takes from one wall, the first it lies on. Walls over each other have
    // pieces of their own, so their repairs add up.
    for worn in of_kind(defences, Barrier::Wall) {
        if let Some(wall) = all.iter().position(|&edge| worn.lies_on(edge)) {
            lost[wall] += lost_metres(ground, worn) * Prices::metre_of_wall() as f32;
        }
    }
    let mut repairs = lost.into_iter().map(whole_dollars);
    let zones = total(defences.zones.iter().map(|zone| {
        let repair = total(repairs.by_ref().take(zone.outline().len()));
        wall_price(ground, edges(zone.outline())).saturating_sub(repair)
    }));
    let walls = defences.walls.iter().zip(repairs);
    let walls = walls.map(|(&wall, repair)| wall_price(ground, [wall]).saturating_sub(repair));
    total(walls.chain([zones]))
}

/// Tells whether the piece is a part of this gate.
pub(crate) fn is_of_gate(worn: &WornPiece, gate: Vec2) -> bool {
    worn.kind == Barrier::Gate && worn.middle().distance(gate) <= GATE_LENGTH / 2.0
}

/// A gate at a corner or an end of a wall is cut short, so each part has its share of the price.
fn gates_worth(defences: &Defences) -> u32 {
    let mut lost = vec![0.0; defences.gates.len()];
    for worn in of_kind(defences, Barrier::Gate) {
        let gate = defences
            .gates
            .iter()
            .position(|&gate| is_of_gate(worn, gate));
        if let Some(gate) = gate {
            let share = worn.edge.length() / GATE_LENGTH;
            lost[gate] += (1.0 - worn.strength) * share * Prices::gate() as f32;
        }
    }
    let worths = lost.into_iter().map(whole_dollars);
    total(worths.map(|repair| Prices::gate().saturating_sub(repair)))
}

/// A refill of everything costs half the price of the troop, a part of it costs less.
fn troops_worth(ground: &Ground, defences: &Defences) -> u32 {
    let worth = |&(kind, house)| {
        let price = troop_price(ground, kind, house).unwrap_or(0);
        let Some(building) = ground.house(house) else {
            return price;
        };
        let full = kind
            .full_supply(kind.fighters(building.footprint.surface()))
            .full;
        let supplies = &defences.wear.troops;
        let left = supplies.iter().find(|(of, _)| *of == house);
        let missing = left.map_or(0, |&(_, left)| full.saturating_sub(left));
        let refill = u64::from(price) * u64::from(missing);
        // Never more than half the price, so it fits again.
        price - refill.div_ceil(2 * u64::from(full.max(1))) as u32
    };
    total(defences.troops.iter().map(worth))
}

fn of_kind(defences: &Defences, kind: Barrier) -> impl Iterator<Item = &WornPiece> {
    let walls = defences.wear.walls.iter();
    walls.filter(move |worn| worn.kind == kind)
}

/// Rounded up, but not because of a float that misses a whole number by a hair.
fn whole_dollars(price: f32) -> u32 {
    (price - 1e-3).ceil().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_that_does_not_fit_is_the_largest_price() {
        assert_eq!(total([u32::MAX, 5]), u32::MAX);
    }
}
