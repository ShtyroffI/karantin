use sim::defences::Edge;
use sim::ground::Ground;
use sim::knob::Knob;
use sim::troops::{SMALLEST_HOUSE, TroopKind};

use crate::refusal::Refusal;

pub static METRE_OF_WALL: Knob = Knob::new(1.0);
pub static GATE: Knob = Knob::new(20.0);
static FIGHTER: Knob = Knob::new(15.0);
static MORTAR: Knob = Knob::new(200.0);
static SNIPER: Knob = Knob::new(60.0);
static TURRET: Knob = Knob::new(150.0);
static DEPOT: Knob = Knob::new(150.0);

/// The price of a garrison is for one fighter, of any other troop for all of it.
pub fn of_fighter(kind: TroopKind) -> &'static Knob {
    match kind {
        TroopKind::Garrison => &FIGHTER,
        TroopKind::Mortar => &MORTAR,
        TroopKind::Sniper => &SNIPER,
        TroopKind::Turret => &TURRET,
        TroopKind::Depot => &DEPOT,
    }
}

/// What the player pays, in whole dollars.
pub struct Prices;

impl Prices {
    pub fn metre_of_wall() -> u32 {
        METRE_OF_WALL.whole()
    }

    pub fn gate() -> u32 {
        GATE.whole()
    }

    /// The lowest and the highest price of this troop.
    pub fn of_troop(kind: TroopKind) -> (u32, u32) {
        let price = |surface| kind.fighters(surface) * of_fighter(kind).whole();
        (price(0.0), price(f32::MAX))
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
    Ok(kind.fighters(footprint.surface()) * of_fighter(kind).whole())
}

/// The price of walls along these edges. Houses and water on the way are free.
pub fn wall_price(ground: &Ground, edges: impl IntoIterator<Item = Edge>) -> u32 {
    let metres: f32 = edges.into_iter().map(|edge| ground.wall_length(edge)).sum();
    // The player may set any price of a metre, and walls may be kilometres long.
    (metres.round() as u32).saturating_mul(Prices::metre_of_wall())
}
