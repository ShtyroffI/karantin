use sim::defences::{Defences, Edge, edges};
use sim::ground::Ground;
use sim::troops::{SMALLEST_HOUSE, TroopKind};

use crate::refusal::Refusal;

/// Money for the whole game.
pub const BUDGET: u32 = 3000;

/// What the player pays.
pub struct Prices;

impl Prices {
    pub const METRE_OF_WALL: u32 = 1;
    pub const GATE: u32 = 20;
    pub const FIGHTER: u32 = 15;

    /// The lowest and the highest price of this troop.
    pub fn of_troop(kind: TroopKind) -> (u32, u32) {
        let price = |surface| kind.fighters(surface) * Self::of_fighter(kind);
        (price(0.0), price(f32::MAX))
    }

    fn of_fighter(kind: TroopKind) -> u32 {
        match kind {
            TroopKind::Garrison => Self::FIGHTER,
            TroopKind::Mortar => 200,
            TroopKind::Sniper => 60,
            TroopKind::Turret => 150,
            TroopKind::Depot => 150,
        }
    }
}

/// The price of a troop in this house, if soldiers may live there.
pub fn troop_price(ground: &Ground, kind: TroopKind, house: usize) -> Result<u32, Refusal> {
    let footprint = &ground.house(house).ok_or(Refusal::NoHouse)?.footprint;
    if !ground.arena().contains(footprint.middle()) {
        return Err(Refusal::OutsideArena);
    }
    if footprint.surface() < SMALLEST_HOUSE {
        return Err(Refusal::HouseTooSmall);
    }
    Ok(kind.fighters(footprint.surface()) * Prices::of_fighter(kind))
}

/// The price of everything together.
pub(crate) fn total(ground: &Ground, defences: &Defences) -> u32 {
    let zones = defences.zones.iter();
    let walls = zones
        .map(|zone| wall_price(ground, edges(zone.outline())))
        .chain(
            defences
                .walls
                .iter()
                .map(|&wall| wall_price(ground, [wall])),
        );
    let troops = defences.troops.iter();
    let troops = troops.map(|&(kind, house)| troop_price(ground, kind, house).unwrap_or(0));
    walls.sum::<u32>() + defences.gates.len() as u32 * Prices::GATE + troops.sum::<u32>()
}

/// The price of walls along these edges. Houses and water on the way are free.
pub fn wall_price(ground: &Ground, edges: impl IntoIterator<Item = Edge>) -> u32 {
    let metres: f32 = edges.into_iter().map(|edge| ground.wall_length(edge)).sum();
    metres.round() as u32 * Prices::METRE_OF_WALL
}
