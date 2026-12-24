//! Shows the shortest way to one goal from everywhere at once.
//!
//! A wave runs from the goal over all open cells. The way back along the wave is the shortest way
//! to the goal. Thousands of people can then share the result: everyone only looks at their cell.

use std::f32::consts::TAU;

use glam::Vec2;

use crate::grid::Grid;
use crate::walk_map::{WalkMap, Walker};
use crate::wave::Wave;

pub struct FlowField {
    grid: Grid,
    /// Only the part of the grid with ways to the goal is stored: of every row from the first
    /// cell with a way to the last one, starting with this row.
    first_row: i32,
    rows: Vec<Row>,
    arrows: Vec<Arrow>,
}

#[derive(Clone, Copy)]
struct Row {
    first_column: i32,
    length: u32,
    /// Where the arrows of the row start.
    start: u32,
}

impl FlowField {
    /// Without ways yet, but with room for them at all these cells.
    fn around(grid: Grid, cells: impl Iterator<Item = usize> + Clone) -> Self {
        let rows_of = cells.clone().map(|cell| grid.position(cell).y);
        let first_row = rows_of.clone().min().unwrap_or(0);
        let row_count = rows_of.max().map_or(0, |last| last - first_row + 1);
        let mut spans = vec![(i32::MAX, i32::MIN); row_count as usize];
        for cell in cells {
            let position = grid.position(cell);
            let (first, last) = &mut spans[(position.y - first_row) as usize];
            (*first, *last) = ((*first).min(position.x), (*last).max(position.x));
        }
        let mut start = 0;
        let rows = spans.into_iter().map(|(first, last)| {
            // A row without cells stays empty.
            let length = last.saturating_sub(first).saturating_add(1).max(0) as u32;
            let row = Row {
                first_column: first,
                length,
                start,
            };
            start += length;
            row
        });
        Self {
            rows: rows.collect(),
            arrows: vec![Arrow::NONE; start as usize],
            grid,
            first_row,
        }
    }

    /// A unit vector. `None` at the goal and where no way to it is known.
    pub fn direction(&self, cell: usize) -> Option<Vec2> {
        self.arrows[self.index(cell)?].direction()
    }

    fn index(&self, cell: usize) -> Option<usize> {
        let position = self.grid.position(cell);
        let row = self.rows.get((position.y - self.first_row) as usize)?;
        let column = position.x.wrapping_sub(row.first_column) as u32;
        (column < row.length).then(|| (row.start + column) as usize)
    }
}

/// A direction in one byte, because every field has millions of them.
#[derive(Clone, Copy)]
struct Arrow(u8);

impl Arrow {
    const NONE: Self = Self(0);
    const DIRECTIONS: f32 = 255.0;

    fn new(direction: Vec2) -> Self {
        let turn = direction.to_angle().rem_euclid(TAU) / TAU;
        Self(1 + ((turn * Self::DIRECTIONS).round() % Self::DIRECTIONS) as u8)
    }

    fn direction(self) -> Option<Vec2> {
        let step = self.0.checked_sub(1)?;
        Some(Vec2::from_angle(f32::from(step) / Self::DIRECTIONS * TAU))
    }
}

/// Finds ways one after another.
pub struct WayFinder<'a> {
    map: &'a WalkMap,
    walker: Walker,
    wave: Wave,
}

impl<'a> WayFinder<'a> {
    pub fn new(map: &'a WalkMap, walker: Walker) -> Self {
        Self {
            map,
            walker,
            wave: Wave::new(map),
        }
    }

    /// Finds the ways to the nearest of the goals over the cells that `may_enter` allows.
    /// It takes a cell and its distance from a goal in metres.
    pub fn find_within(
        &mut self,
        goals: impl Iterator<Item = usize>,
        may_enter: impl Fn(usize, f32) -> bool,
    ) -> FlowField {
        let grid = *self.map.grid();
        self.wave
            .spread_within(self.map, self.walker, goals, may_enter);
        let mut field = FlowField::around(grid, self.wave.reached());
        for cell in self.wave.reached() {
            let direction = self.wave.direction(self.map, cell);
            if let (Some(index), Some(direction)) = (field.index(cell), direction) {
                field.arrows[index] = Arrow::new(direction);
            }
        }
        field
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;
    use crate::arena::Arena;
    use crate::city::CityMap;
    use crate::city::tests_support::{block, empty_city};
    use crate::grid::CELL;

    fn way(map: &WalkMap, goal: Vec2, reach: f32) -> FlowField {
        WayFinder::new(map, Walker::Healthy).find_within(
            iter::once(map.open_cell_at(goal).unwrap()),
            |_, distance| distance <= reach,
        )
    }

    fn walk(map: &WalkMap, field: &FlowField, start: Vec2) -> (Vec2, f32) {
        const STEP: f32 = 0.2;
        let (mut position, mut length) = (start, 0.0);
        while let Some(direction) = field.direction(map.open_cell_at(position).unwrap()) {
            position += direction * STEP;
            length += STEP;
            assert!(length < 1000.0, "walks in circles at {position}");
        }
        (position, length)
    }

    #[test]
    fn an_open_field_is_crossed_in_a_straight_line() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let goal = Vec2::new(71.0, 31.0);
        let field = way(&map, goal, 1000.0);

        for start in [(-80.0, -40.0), (-20.0, 90.0), (71.0, -90.0), (90.0, 0.0)] {
            let start = Vec2::from(start);
            let (end, length) = walk(&map, &field, start);
            assert!(end.distance(goal) < CELL * 1.5);
            assert!(
                length < start.distance(goal) * 1.03,
                "from {start}: {length}"
            );
        }
    }

    #[test]
    fn a_wall_of_water_is_walked_around() {
        let map = WalkMap::new(
            &CityMap {
                water: vec![block(-10.0, -100.0, 10.0, 60.0)],
                ..empty_city(200.0)
            },
            Arena::everywhere(),
        );
        let field = way(&map, Vec2::new(51.0, 1.0), 1000.0);
        let (_, length) = walk(&map, &field, Vec2::new(-50.0, 0.0));

        let shortest = 2.0 * Vec2::new(40.0, 60.0).length() + 20.0;
        assert!(
            (shortest * 0.98..shortest * 1.05).contains(&length),
            "{length}"
        );
    }

    #[test]
    fn nobody_is_called_from_beyond_the_reach() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let field = way(&map, Vec2::ZERO, 50.0);
        let direction = |x| field.direction(map.open_cell_at(Vec2::new(x, 0.0)).unwrap());

        assert!(direction(45.0).is_some());
        assert!(direction(55.0).is_none());
    }

    #[test]
    fn a_search_is_not_disturbed_by_the_one_before() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let cell = |x: f32| map.open_cell_at(Vec2::new(x, 0.0)).unwrap();
        let mut finder = WayFinder::new(&map, Walker::Healthy);
        finder.find_within(iter::once(cell(-50.0)), |_, _| true);
        let second = finder.find_within(iter::once(cell(50.0)), |_, _| true);

        for x in [-90.0, 0.0, 90.0] {
            let expected = way(&map, Vec2::new(50.0, 0.0), 1000.0).direction(cell(x));
            assert_eq!(second.direction(cell(x)), expected);
        }
    }
}
