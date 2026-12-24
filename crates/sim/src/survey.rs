//! Tells the player before the outbreak what the defences will change.

use glam::{IVec2, Vec2, Vec3};

use crate::arena::Arena;
use crate::barriers::Barriers;
use crate::city::Area;
use crate::defences::Defences;
use crate::grid::{CELL, Grid};
use crate::ground::Ground;
use crate::refuge::Surroundings;

/// What the defences mean for the residents of one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prospect {
    /// They are too far from every zone or have no way in.
    Outside,
    /// They will go to a zone.
    WillCome,
    Safe,
}

pub struct Survey {
    /// The part of the map that is surveyed starts here.
    pub south_west: Vec2,
    /// Side of a cell in metres.
    pub cell: f32,
    pub columns: usize,
    pub rows: usize,
    /// Rows from south to north, cells from west to east.
    pub prospects: Vec<Prospect>,
    /// How many residents already stand inside a zone.
    pub safe_residents: usize,
}

impl Ground {
    /// This takes a moment, so it is done after a change and not for every frame.
    pub fn survey(&self, defences: &Defences, residents: &[Vec3]) -> Survey {
        let mut map = self.map().clone();
        Barriers::new(&mut map, defences);
        let surroundings = Surroundings::new(&map, defences);
        let grid = *map.grid();
        let prospect = |cell: usize| {
            if surroundings.is_inside(cell) {
                Prospect::Safe
            } else if surroundings.hears(cell) {
                Prospect::WillCome
            } else {
                Prospect::Outside
            }
        };

        let (low, high) = self.arena_cells(&grid);
        let size = high - low + 1;
        let cells = (low.y..=high.y)
            .flat_map(|row| (low.x..=high.x).map(move |column| IVec2::new(column, row)));
        let is_safe = |place: &&Vec3| {
            let cell = grid.cell_at(place.truncate());
            cell.is_some_and(|cell| surroundings.is_inside(cell))
        };
        Survey {
            south_west: grid.center_of(low) - CELL / 2.0,
            cell: CELL,
            columns: size.x as usize,
            rows: size.y as usize,
            prospects: cells
                .map(|position| prospect(grid.index_inside(position)))
                .collect(),
            safe_residents: residents.iter().filter(is_safe).count(),
        }
    }

    /// Part of the arena covered by the zones, from 0 to 1. Places covered twice count once.
    ///
    /// Only the cells of the zones are looked at, so it may be asked in every frame.
    pub fn coverage(&self, zones: &[Area]) -> f32 {
        let grid = self.map().grid();
        let mut is_marked = vec![false; grid.cell_count()];
        let mut covered = 0_u32;
        for zone in zones {
            grid.for_cells_in_area(zone, |cell| {
                if !is_marked[cell] {
                    is_marked[cell] = true;
                    covered += u32::from(self.arena().contains(grid.center(cell)));
                }
            });
        }
        covered as f32 / self.arena_cell_count().max(1) as f32
    }

    /// The first and the last column and row of the square around the arena.
    fn arena_cells(&self, grid: &Grid) -> (IVec2, IVec2) {
        square_around(self.arena(), grid)
    }
}

fn square_around(arena: Arena, grid: &Grid) -> (IVec2, IVec2) {
    let first = grid.column_and_row(arena.center - arena.radius);
    let last = grid.column_and_row(arena.center + arena.radius);
    let end = grid.size() - 1;
    (first.clamp(IVec2::ZERO, end), last.clamp(IVec2::ZERO, end))
}

/// How many cells have their centre in the arena.
pub(crate) fn count_arena_cells(arena: Arena, grid: &Grid) -> u32 {
    let (low, high) = square_around(arena, grid);
    let in_row = |row| {
        let is_inside = |&column: &i32| arena.contains(grid.center_of(IVec2::new(column, row)));
        (low.x..=high.x).filter(is_inside).count() as u32
    };
    (low.y..=high.y).map(in_row).sum()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::city::tests_support::{block, empty_city};

    fn ground() -> Ground {
        let arena = Arena {
            center: Vec2::new(100.0, 0.0),
            radius: 300.0,
        };
        Ground::new(Arc::new(empty_city(1000.0)), arena)
    }

    #[test]
    fn residents_are_safe_inside_and_come_from_nearby() {
        let defences = Defences {
            zones: vec![block(150.0, -50.0, 250.0, 50.0)],
            gates: vec![Vec2::new(150.0, 0.0)],
            ..Defences::default()
        };
        let residents = [Vec3::new(200.0, 0.0, 0.0), Vec3::new(100.0, 0.0, 0.0)];
        let survey = ground().survey(&defences, &residents);
        let at = |x: f32, y: f32| {
            let cell = (Vec2::new(x, y) - survey.south_west) / survey.cell;
            survey.prospects[cell.y as usize * survey.columns + cell.x as usize]
        };

        assert_eq!(survey.prospects.len(), survey.columns * survey.rows);
        assert_eq!(survey.safe_residents, 1);
        assert_eq!(at(200.0, 0.0), Prospect::Safe);
        assert_eq!(at(100.0, 0.0), Prospect::WillCome);
        assert_eq!(at(-100.0, 0.0), Prospect::Outside);
    }

    #[test]
    fn coverage_counts_only_the_arena_and_every_place_once() {
        let ground = ground();
        let arena_surface = std::f32::consts::PI * 300.0 * 300.0;
        let zone = block(0.0, 0.0, 100.0, 100.0);
        let part = 10_000.0 / arena_surface;

        assert!((ground.coverage(std::slice::from_ref(&zone)) - part).abs() < 0.002);
        assert!((ground.coverage(&[zone.clone(), zone]) - part).abs() < 0.002);
        let everything = block(-500.0, -500.0, 500.0, 500.0);
        assert_eq!(ground.coverage(&[everything]), 1.0);
        assert_eq!(ground.coverage(&[]), 0.0);
    }

    /// The plain way: every cell of the square around the arena is looked at.
    fn counted_cell_by_cell(ground: &Ground, zones: &[Area]) -> f32 {
        let grid = ground.map().grid();
        let mut is_covered = vec![false; grid.cell_count()];
        for zone in zones {
            grid.for_cells_in_area(zone, |cell| is_covered[cell] = true);
        }
        let (mut covered, mut all) = (0_u32, 0_u32);
        for (cell, is_covered) in is_covered.into_iter().enumerate() {
            if ground.arena().contains(grid.center(cell)) {
                all += 1;
                covered += u32::from(is_covered);
            }
        }
        covered as f32 / all.max(1) as f32
    }

    #[test]
    fn coverage_is_the_same_as_counted_cell_by_cell() {
        let ground = ground();
        let overlapping = [
            block(0.0, -50.0, 120.0, 70.0),
            block(60.0, 0.0, 200.0, 130.0),
            block(60.0, 0.0, 200.0, 130.0),
        ];
        // Over the edge of the arena, over the edge of the map and wholly outside the arena.
        let sticking_out = [
            block(300.0, -100.0, 480.0, 100.0),
            block(-700.0, -700.0, -100.0, 37.0),
            block(420.0, 420.0, 480.0, 480.0),
        ];

        for zones in [&overlapping[..], &sticking_out[..]] {
            let expected = counted_cell_by_cell(&ground, zones);
            assert!(expected > 0.0);
            assert_eq!(ground.coverage(zones), expected);
        }
    }
}
