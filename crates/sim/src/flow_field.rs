//! Shows the shortest way to one goal from everywhere at once.
//!
//! A wave runs from the goal over all open cells. The way back along the wave is the shortest way
//! to the goal. Thousands of people can then share the result: everyone only looks at their cell.

use std::f32::consts::TAU;

use glam::{IVec2, Vec2};

use crate::grid::Grid;
use crate::walk_map::{WalkMap, Walker};
use crate::wave::Wave;

pub struct FlowField {
    grid: Grid,
    /// Only the part of the map with ways to the goal is stored: a rectangle that starts here.
    corner: IVec2,
    size: IVec2,
    arrows: Vec<Arrow>,
}

impl FlowField {
    fn nowhere(grid: Grid) -> Self {
        Self {
            grid,
            corner: IVec2::ZERO,
            size: IVec2::ZERO,
            arrows: Vec::new(),
        }
    }

    /// A unit vector. `None` at the goal and where no way to it is known.
    pub fn direction(&self, cell: usize) -> Option<Vec2> {
        self.arrows[self.index(cell)?].direction()
    }

    fn index(&self, cell: usize) -> Option<usize> {
        let position = self.grid.position(cell) - self.corner;
        let is_inside = position.cmpge(IVec2::ZERO).all() && position.cmplt(self.size).all();
        is_inside.then(|| (position.y * self.size.x + position.x) as usize)
    }
}

/// The lowest and the highest column and row of the cells.
fn bounds(grid: &Grid, cells: &[usize]) -> (IVec2, IVec2) {
    let positions = cells.iter().map(|&cell| grid.position(cell));
    positions.fold((IVec2::MAX, IVec2::MIN), |(low, high), position| {
        (low.min(position), high.max(position))
    })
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
        if self.wave.reached().is_empty() {
            return FlowField::nowhere(grid);
        }
        let (low, high) = bounds(&grid, self.wave.reached());
        let size = high - low + 1;
        let mut field = FlowField {
            grid,
            corner: low,
            size,
            arrows: vec![Arrow::NONE; (size.x * size.y) as usize],
        };
        for &cell in self.wave.reached() {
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
