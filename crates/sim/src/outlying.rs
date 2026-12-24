//! Finds the houses that are too far from the arena to be drawn on cells.

use std::sync::Arc;

use glam::{IVec2, Vec2};

use crate::city::CityMap;
use crate::grid::{CELL, Grid};

/// Side of a square of the list, in metres.
const SQUARE: f32 = 64.0;

#[derive(Clone)]
pub struct OutlyingHouses {
    city: Arc<CityMap>,
    /// Cells of the whole map, so that a house is found at the same places as on a grid.
    cells: Grid,
    size: IVec2,
    /// The numbers of the houses that reach into each square.
    squares: Vec<Vec<u32>>,
}

impl OutlyingHouses {
    /// Takes the houses that do not lie wholly on the grid.
    pub fn new(city: &Arc<CityMap>, grid: &Grid) -> Self {
        let size = (city.size / SQUARE).ceil().max(Vec2::ONE).as_ivec2();
        let mut houses = Self {
            city: Arc::clone(city),
            cells: Grid::new(city.size),
            size,
            squares: vec![Vec::new(); (size.x * size.y) as usize],
        };
        for (number, building) in city.buildings.iter().enumerate() {
            let (low, high) = building.footprint.bounds();
            if !grid.covers(low, high) {
                houses.add(number as u32, low, high);
            }
        }
        houses
    }

    /// The house on the cell of this point. Of two houses on one cell the later one wins.
    pub fn house_at(&self, point: Vec2) -> Option<usize> {
        let cell = self.cells.cell_at(point)?;
        let center = self.cells.center(cell);
        let square = self.square(center);
        let houses = &self.squares[(square.y * self.size.x + square.x) as usize];
        let is_here = |&&house: &&u32| {
            let footprint = &self.city.buildings[house as usize].footprint;
            footprint.contains(center)
        };
        houses
            .iter()
            .rev()
            .find(is_here)
            .map(|&house| house as usize)
    }

    fn add(&mut self, house: u32, low: Vec2, high: Vec2) {
        // A centre of a cell of the house may lie up to a cell beyond its corners.
        let (low, high) = (self.square(low - CELL), self.square(high + CELL));
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                self.squares[(y * self.size.x + x) as usize].push(house);
            }
        }
    }

    fn square(&self, point: Vec2) -> IVec2 {
        let square = ((point + self.city.size / 2.0) / SQUARE).floor().as_ivec2();
        square.clamp(IVec2::ZERO, self.size - 1)
    }
}
