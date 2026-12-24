//! Repairing walls and gates and refilling troops between the waves.

use glam::Vec2;
use sim::defences::{Defences, Edge};

use crate::plan::Plan;
use crate::refusal::Refusal;
use crate::worth::lost_metres;

/// A wall with damage on it: the whole edge from corner to corner, with its gates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornWall {
    pub edge: Edge,
    /// Part of the wall that is left, from 0 to 1.
    pub strength: f32,
    /// Of its repair.
    pub price: u32,
}

impl Plan {
    /// The price of repairing all walls and gates.
    pub fn repair_price(&self) -> u32 {
        self.price_of(&self.repaired())
    }

    /// The price of refilling all troops.
    pub fn refill_price(&self) -> u32 {
        self.price_of(&self.refilled())
    }

    pub fn repair_all(&mut self) -> Result<(), Refusal> {
        self.change(self.repaired())
    }

    pub fn refill_all(&mut self) -> Result<(), Refusal> {
        self.change(self.refilled())
    }

    /// The nearest wall within `reach` metres of a point that needs repair.
    pub fn worn_wall(&self, point: Vec2, reach: f32) -> Option<WornWall> {
        let near = self
            .defences()
            .edges()
            .filter(|edge| edge.distance(point) <= reach);
        near.filter_map(|edge| {
            let price = self.price_of(&self.repaired_wall(edge));
            let worn = self.defences().wear.walls.iter();
            let on_it = worn.filter(|worn| worn.lies_on(edge));
            let lost: f32 = on_it.map(|worn| lost_metres(self.ground(), worn)).sum();
            let length = self.ground().wall_length(edge).max(1.0);
            (price > 0).then(|| WornWall {
                edge,
                strength: (1.0 - lost / length).clamp(0.0, 1.0),
                price,
            })
        })
        .min_by(|a, b| a.edge.distance(point).total_cmp(&b.edge.distance(point)))
    }

    pub fn repair_wall(&mut self, edge: Edge) -> Result<(), Refusal> {
        self.change(self.repaired_wall(edge))
    }

    /// The price of refilling the troop in this house, 0 when it lacks nothing.
    pub fn house_refill_price(&self, house: usize) -> u32 {
        self.price_of(&self.refilled_house(house))
    }

    pub fn refill_house(&mut self, house: usize) -> Result<(), Refusal> {
        self.change(self.refilled_house(house))
    }

    fn repaired(&self) -> Defences {
        let mut defences = self.defences().clone();
        defences.wear.walls.clear();
        defences
    }

    fn refilled(&self) -> Defences {
        let mut defences = self.defences().clone();
        defences.wear.troops.clear();
        defences
    }

    fn repaired_wall(&self, edge: Edge) -> Defences {
        let mut defences = self.defences().clone();
        defences.wear.walls.retain(|worn| !worn.lies_on(edge));
        defences
    }

    fn refilled_house(&self, house: usize) -> Defences {
        let mut defences = self.defences().clone();
        defences.wear.troops.retain(|&(of, _)| of != house);
        defences
    }
}
