//! Shows the shortest way to one goal from everywhere at once.
//!
//! A wave runs from the goal over all open cells. The way back along the wave is the shortest way
//! to the goal. Thousands of people can then share the result: everyone only looks at their cell.

use std::f32::consts::TAU;

use glam::{IVec2, Vec2};

use crate::grid::{CELL, Grid};
use crate::walk_map::WalkMap;

pub struct FlowField {
    grid: Grid,
    /// Only the part of the map with ways to the goal is stored: a rectangle that starts here.
    corner: IVec2,
    size: IVec2,
    arrows: Vec<Arrow>,
}

impl FlowField {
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

/// Finds ways one after another. Keeps its memory between them, because clearing millions of cells
/// for every goal would take longer than the search.
pub struct WayFinder<'a> {
    map: &'a WalkMap,
    /// Lengths of the shortest ways to the goal, in cells. Infinite where no way is known.
    distances: Vec<f32>,
}

impl<'a> WayFinder<'a> {
    pub fn new(map: &'a WalkMap) -> Self {
        Self {
            map,
            distances: vec![f32::INFINITY; map.grid().cell_count()],
        }
    }

    /// Cells farther than `reach` metres of walking stay without a direction.
    pub fn find(&mut self, goal: usize, reach: f32) -> FlowField {
        let grid = *self.map.grid();
        let reached = self.spread_wave(goal, reach / CELL);
        let (low, high) = bounds(&grid, &reached);
        let size = high - low + 1;
        let mut field = FlowField {
            grid,
            corner: low,
            size,
            arrows: vec![Arrow::NONE; (size.x * size.y) as usize],
        };
        for &cell in reached.iter().filter(|&&cell| cell != goal) {
            if let Some(index) = field.index(cell) {
                field.arrows[index] = arrow(self.map, &self.distances, cell);
            }
        }
        for cell in reached {
            self.distances[cell] = f32::INFINITY;
        }
        field
    }

    /// Fills in the distances and returns the cells that have one. The goal comes first.
    fn spread_wave(&mut self, goal: usize, reach: f32) -> Vec<usize> {
        self.distances[goal] = 0.0;
        let mut reached = vec![goal];
        // One step adds at most one cell of distance, so two rings of the wave are enough.
        let mut ring = vec![goal];
        let mut next_ring = Vec::new();
        let mut ring_end = 1.0;
        while !ring.is_empty() {
            while let Some(cell) = ring.pop() {
                for neighbour in self.map.open_neighbours(cell) {
                    let distance = distance_from_neighbours(self.map, &self.distances, neighbour);
                    let known = self.distances[neighbour];
                    if distance < known && distance <= reach {
                        if known.is_infinite() {
                            reached.push(neighbour);
                        }
                        self.distances[neighbour] = distance;
                        let is_in_this_ring = distance < ring_end;
                        if is_in_this_ring {
                            &mut ring
                        } else {
                            &mut next_ring
                        }
                        .push(neighbour);
                    }
                }
            }
            std::mem::swap(&mut ring, &mut next_ring);
            ring_end += 1.0;
        }
        reached
    }
}

/// Solves the equation of a straight wave front, so that ways may run at any angle and not only
/// along the rows of cells.
fn distance_from_neighbours(map: &WalkMap, distances: &[f32], cell: usize) -> f32 {
    let [east, north, west, south] = neighbour_distances(map, distances, cell);
    let (x, y) = (east.min(west), north.min(south));
    let difference = x - y;
    if difference.abs() < 1.0 {
        (x + y + (2.0 - difference * difference).sqrt()) / 2.0
    } else {
        x.min(y) + 1.0
    }
}

fn arrow(map: &WalkMap, distances: &[f32], cell: usize) -> Arrow {
    let here = distances[cell];
    let [east, north, west, south] = neighbour_distances(map, distances, cell);
    // Only neighbours closer to the goal count, so an arrow never points into a house.
    let gain = |distance: f32| (here - distance).max(0.0);
    let along = |positive: f32, negative: f32| {
        if positive < negative {
            gain(positive)
        } else {
            -gain(negative)
        }
    };
    Arrow::new(Vec2::new(along(east, west), along(north, south)))
}

fn neighbour_distances(map: &WalkMap, distances: &[f32], cell: usize) -> [f32; 4] {
    let neighbours = map.grid().neighbours(cell);
    neighbours.map(|neighbour| neighbour.map_or(f32::INFINITY, |next| distances[next]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::CityMap;
    use crate::city::tests_support::{block, empty_city};

    fn way(map: &WalkMap, goal: Vec2, reach: f32) -> FlowField {
        WayFinder::new(map).find(map.open_cell_at(goal).unwrap(), reach)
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
        let map = WalkMap::new(&empty_city(200.0));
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
        let map = WalkMap::new(&CityMap {
            water: vec![block(-10.0, -100.0, 10.0, 60.0)],
            ..empty_city(200.0)
        });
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
        let map = WalkMap::new(&empty_city(200.0));
        let field = way(&map, Vec2::ZERO, 50.0);
        let direction = |x| field.direction(map.open_cell_at(Vec2::new(x, 0.0)).unwrap());

        assert!(direction(45.0).is_some());
        assert!(direction(55.0).is_none());
    }

    #[test]
    fn a_search_is_not_disturbed_by_the_one_before() {
        let map = WalkMap::new(&empty_city(200.0));
        let cell = |x: f32| map.open_cell_at(Vec2::new(x, 0.0)).unwrap();
        let mut finder = WayFinder::new(&map);
        finder.find(cell(-50.0), 1000.0);
        let second = finder.find(cell(50.0), 1000.0);

        for x in [-90.0, 0.0, 90.0] {
            let expected = way(&map, Vec2::new(50.0, 0.0), 1000.0).direction(cell(x));
            assert_eq!(second.direction(cell(x)), expected);
        }
    }
}
