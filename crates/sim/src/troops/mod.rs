//! Soldiers that shoot at zombies from houses, and the depots that bring them ammunition.

mod army;
mod numbers;
mod shooting;
mod supply;
#[cfg(test)]
mod tests;

use std::ops::RangeInclusive;

use glam::{Vec2, Vec3};

use crate::defences::edges;
use crate::ground::Ground;
use crate::person::{Health, Person};
use crate::walk_map::WalkMap;

pub(crate) use army::Army;
pub use numbers::height_bonus;
pub use shooting::BLAST_RADIUS;
use supply::{Countdown, Stock};
pub use supply::{Loaded, Supply};

/// Houses smaller than this are too small for soldiers, in square metres.
pub const SMALLEST_HOUSE: f32 = 50.0;
const HOUSE_PER_FIGHTER: f32 = 50.0;
const FIGHTERS: RangeInclusive<u32> = 2..=20;

/// Height of a window above the ground, in metres.
const WINDOW: f32 = 3.0;
/// How far under the roof the windows of the top floor are, in metres.
const TOP_FLOOR_BELOW_ROOF: f32 = 2.0;
/// How high above the roof a sniper holds the rifle, in metres.
const ABOVE_ROOF: f32 = 1.5;
/// Zombies closer than this to a house storm it, in metres.
const DOORSTEP: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TroopKind {
    Garrison,
    Mortar,
    Sniper,
    Turret,
    /// Does not shoot. Brings ammunition to the troops around.
    Depot,
}

impl TroopKind {
    pub const ALL: [Self; 5] = [
        Self::Garrison,
        Self::Mortar,
        Self::Sniper,
        Self::Turret,
        Self::Depot,
    ];

    /// Only a garrison is larger in a larger house. `surface` in square metres.
    pub fn fighters(self, surface: f32) -> u32 {
        match self {
            Self::Garrison => {
                let fighters = (surface / HOUSE_PER_FIGHTER) as u32;
                fighters.clamp(*FIGHTERS.start(), *FIGHTERS.end())
            }
            Self::Mortar | Self::Sniper | Self::Turret | Self::Depot => 1,
        }
    }

    /// What a troop of this many fighters has when it comes: shots, or crates of a depot.
    pub fn full_supply(self, fighters: u32) -> Supply {
        Stock::new(self, fighters).supply()
    }

    /// The same when only so much is left from before.
    pub fn worn_supply(self, fighters: u32, left: u32) -> Supply {
        let mut stock = Stock::new(self, fighters);
        stock.keep(left);
        stock.supply()
    }

    /// How long one zombie needs to storm the house, in seconds.
    fn strength(self, fighters: u32) -> f32 {
        let numbers = self.numbers();
        numbers.storm_seconds + numbers.storm_seconds_per_fighter * fighters as f32
    }
}

/// Something to see and to hear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BattleEvent {
    Shot {
        from: Vec3,
        to: Vec3,
    },
    /// A shell has fallen here.
    Blast {
        center: Vec2,
    },
}

pub struct Troop {
    pub kind: TroopKind,
    /// The number of the house.
    pub house: usize,
    pub fighters: u32,
    house_height: f32,
    /// Seconds of storm left for one zombie.
    strength: f32,
    /// Shots that are ready. Parts of a shot add up.
    ready_shots: f32,
    stock: Stock,
    /// Until a depot may send the next crate.
    next_crate: Countdown,
    walls: Vec<Vec2>,
    middle: Vec2,
    /// From the middle to the farthest corner, in metres.
    reach: f32,
    muzzle_height: f32,
    doorstep: Vec<usize>,
}

impl Troop {
    /// `None` when there is no such house or it is too small.
    pub(crate) fn new(ground: &Ground, kind: TroopKind, house: usize) -> Option<Self> {
        let building = ground.house(house)?;
        let footprint = &building.footprint;
        let fighters = kind.fighters(footprint.surface());
        let middle = footprint.middle();
        let distances = footprint
            .outline()
            .iter()
            .map(|corner| corner.distance(middle));
        (footprint.surface() >= SMALLEST_HOUSE).then(|| Self {
            kind,
            house,
            fighters,
            house_height: building.height,
            strength: kind.strength(fighters),
            ready_shots: 0.0,
            stock: Stock::new(kind, fighters),
            next_crate: Countdown::default(),
            walls: footprint.outline().to_vec(),
            middle,
            reach: distances.fold(0.0, f32::max),
            muzzle_height: muzzle_height(kind, building.height),
            doorstep: doorstep(ground.map(), footprint.outline()),
        })
    }

    /// From 1 for a fresh troop to 0 for a lost one.
    pub fn strength(&self) -> f32 {
        (self.strength / self.kind.strength(self.fighters)).max(0.0)
    }

    pub fn supply(&self) -> Supply {
        self.stock.supply()
    }

    /// From the walls of the house, in metres.
    fn range(&self) -> RangeInclusive<f32> {
        self.kind.range(self.house_height)
    }

    /// Cells from which zombies storm the house.
    pub(crate) fn doorstep(&self) -> &[usize] {
        &self.doorstep
    }

    /// One zombie storms the house for some seconds.
    pub(crate) fn hit(&mut self, seconds: f32) {
        self.strength -= seconds;
    }

    /// The nearest point of the outer walls.
    fn nearest_wall(&self, point: Vec2) -> Vec2 {
        edges(&self.walls)
            .map(|edge| edge.at(edge.nearest(point)))
            .min_by(|a, b| {
                let distance = |wall: &Vec2| wall.distance_squared(point);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap_or(self.middle)
    }

    /// Metres between the outer walls of two houses.
    fn distance_to(&self, other: &Self) -> f32 {
        let gaps = |from: &Self, to: &Self| {
            let gap = |&corner: &Vec2| to.nearest_wall(corner).distance(corner);
            from.walls.iter().map(gap).fold(f32::INFINITY, f32::min)
        };
        gaps(self, other).min(gaps(other, self))
    }

    /// Takes the shots that have become ready in this many seconds.
    fn take_shots(&mut self, seconds: f32) -> u32 {
        let rate = self.kind.shots_per_second().get() * self.fighters as f32;
        self.ready_shots += rate * seconds;
        let shots = self.ready_shots.floor();
        self.ready_shots -= shots;
        shots as u32
    }

    /// Nobody to shoot at: keeps a shot for the moment when somebody comes.
    fn wait(&mut self, seconds: f32) {
        self.ready_shots = 1.0;
        self.stock.rest(seconds);
    }

    /// Those of the zombies who are within range and still walk, the nearest first, with their
    /// distances.
    fn zombies_in_range(&self, zombies: &[(usize, Vec2)], people: &[Person]) -> Vec<(usize, f32)> {
        let range = self.range();
        let farthest = range.end() + self.reach;
        let mut zombies: Vec<(usize, f32)> = zombies
            .iter()
            .filter(|(_, place)| place.distance_squared(self.middle) <= farthest * farthest)
            .filter(|&&(index, _)| people[index].health == Health::Zombie)
            .map(|&(index, place)| (index, self.nearest_wall(place).distance(place)))
            .filter(|(_, distance)| range.contains(distance))
            .collect();
        zombies.sort_by(|a, b| a.1.total_cmp(&b.1));
        zombies
    }
}

/// Soldiers look from the top floor, so that they shoot over lower houses.
fn muzzle_height(kind: TroopKind, house_height: f32) -> f32 {
    match kind {
        TroopKind::Sniper => house_height + ABOVE_ROOF,
        TroopKind::Garrison | TroopKind::Turret => {
            (house_height - TOP_FLOOR_BELOW_ROOF).max(WINDOW)
        }
        // They have no line of sight.
        TroopKind::Mortar | TroopKind::Depot => WINDOW,
    }
}

/// Open cells beside the outer walls.
fn doorstep(map: &WalkMap, walls: &[Vec2]) -> Vec<usize> {
    let mut cells = Vec::new();
    for edge in edges(walls) {
        let path = [edge.start, edge.end];
        map.grid()
            .for_cells_on_path(&path, DOORSTEP * 2.0, |cell| cells.push(cell));
    }
    cells.sort_unstable();
    cells.dedup();
    cells.retain(|&cell| map.is_open(cell));
    cells
}
