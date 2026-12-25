//! A wave that runs over the open cells and measures the way back to where it started.

use std::mem;

use glam::Vec2;

use crate::cell_set::CellSet;
use crate::distance::{Distance, Distances};
use crate::grid::CELL;
use crate::walk_map::{WalkMap, Walker};

/// Above 1 people slip past the danger instead of waiting for it in a dead end. At 1.2 every
/// sixth of them still froze between zombies, at 4 too many ran right into them.
const ESCAPE_WEIGHT: f32 = 2.0;

/// Improvements smaller than this part of a cell are not worth another visit to its neighbours.
const SMALLEST_GAIN: f32 = 0.1;

/// Keeps its memory between runs, because clearing millions of cells would take longer than a run.
pub struct Wave {
    /// Lengths of the shortest ways to a start.
    distances: Distances,
    reached: CellSet,
    /// Cells from which the wave runs on, sorted by the whole part of their distance.
    rings: Vec<Vec<u32>>,
    /// Emptied rings, to be filled again.
    spare_rings: Vec<Vec<u32>>,
    /// The ring that the wave has come to.
    ring: usize,
}

impl Wave {
    pub fn new(map: &WalkMap) -> Self {
        Self {
            distances: Distances::new(map.grid().cell_count()),
            reached: CellSet::new(map.grid().cell_count()),
            rings: Vec::new(),
            spare_rings: Vec::new(),
            ring: 0,
        }
    }

    /// Runs from all the starts at once, up to `reach` metres of walking.
    pub fn spread(
        &mut self,
        map: &WalkMap,
        walker: Walker,
        starts: impl Iterator<Item = usize>,
        reach: f32,
    ) {
        self.spread_within(map, walker, starts, |_, distance| distance <= reach);
    }

    /// Runs from all the starts at once over the cells that `may_enter` allows.
    /// It takes a cell and its distance from a start in metres.
    pub fn spread_within(
        &mut self,
        map: &WalkMap,
        walker: Walker,
        starts: impl Iterator<Item = usize>,
        may_enter: impl Fn(usize, f32) -> bool,
    ) {
        self.clear();
        for start in starts {
            self.shorten(start, 0.0);
        }
        self.run(map, walker, |cell, distance| {
            may_enter(cell, distance * CELL)
        });
    }

    /// Turns the ways to a danger into the ways out of it. They lead away from the danger
    /// and out of dead ends, up to where the wave of the danger ends. The danger must be a
    /// wave of a short reach.
    pub fn spread_away_from(&mut self, map: &WalkMap, danger: &Wave) {
        self.clear();
        let distance = |cell| danger.distances.get(cell).short_cells();
        let farthest = danger.reached().map(distance).fold(0.0, f32::max);
        for cell in danger.reached() {
            let start = (farthest - distance(cell)) * ESCAPE_WEIGHT;
            self.shorten(cell, start);
        }
        self.run(map, Walker::Healthy, |cell, _| {
            !danger.distances.get(cell).is_none()
        });
    }

    pub fn clear(&mut self) {
        let distances = &mut self.distances;
        self.reached
            .drain(|cell| distances.set(cell, Distance::NONE));
        // An unfinished wave leaves cells behind.
        self.rings.clear();
        self.ring = 0;
    }

    /// Prepares a wave without limits that `continue_far` runs bit by bit.
    pub fn start_far(&mut self, starts: impl Iterator<Item = usize>) {
        self.clear();
        for start in starts {
            self.shorten(start, 0.0);
        }
    }

    /// Runs over about `most_cells` cells more. Tells whether the wave has ended.
    pub fn continue_far(&mut self, map: &WalkMap, walker: Walker, most_cells: usize) -> bool {
        self.run_on(map, walker, most_cells, &|_, _| true)
    }

    /// Tells whether the way from this cell to a start is known already.
    pub fn has_come_to(&self, cell: usize) -> bool {
        !self.distances.get(cell).is_none()
    }

    pub fn reached(&self) -> impl Iterator<Item = usize> + Clone {
        self.reached.iter()
    }

    /// Metres of walking to the nearest start. `None` where the wave has not come.
    /// Only for waves that reach less than 1000 m.
    pub fn distance(&self, cell: usize) -> Option<f32> {
        let distance = self.distances.get(cell);
        (!distance.is_none()).then(|| distance.short_cells() * CELL)
    }

    /// A unit vector along the way to the nearest start. `None` at a start and where the wave
    /// has not come.
    pub fn direction(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        let here = self.distances.get(cell);
        if here.is_none() {
            return None;
        }
        let steps = map.grid().steps_to_neighbours();
        let [east, north, west, south] = steps.map(|step| {
            self.distances
                .get(cell.wrapping_add_signed(step))
                .cells_beyond(here)
        });
        // Only neighbours closer to the start count, so the way never leads into a house.
        let gain = |beyond: f32| (-beyond).max(0.0);
        let along = |positive: f32, negative: f32| {
            if positive < negative {
                gain(positive)
            } else {
                -gain(negative)
            }
        };
        Vec2::new(along(east, west), along(north, south)).try_normalize()
    }

    fn run(&mut self, map: &WalkMap, walker: Walker, may_enter: impl Fn(usize, f32) -> bool) {
        while !self.run_on(map, walker, usize::MAX, &may_enter) {}
    }

    /// Runs over about `most_cells` cells more. Tells whether the wave has ended.
    fn run_on(
        &mut self,
        map: &WalkMap,
        walker: Walker,
        most_cells: usize,
        may_enter: &impl Fn(usize, f32) -> bool,
    ) -> bool {
        let mut visited = 0;
        while self.ring < self.rings.len() && visited < most_cells {
            visited += self.rings[self.ring].len();
            self.leave_ring(map, walker, may_enter);
            self.ring += 1;
        }
        let has_ended = self.ring == self.rings.len();
        if has_ended {
            self.spare_rings.clear();
        }
        has_ended
    }

    /// Goes from all cells of the current ring to their neighbours.
    fn leave_ring(
        &mut self,
        map: &WalkMap,
        walker: Walker,
        may_enter: &impl Fn(usize, f32) -> bool,
    ) {
        let steps = map.grid().steps_to_neighbours();
        let ring = self.ring;
        let near = ring as f32;
        // The oldest cells go first: they are the nearest, and fewer cells change twice.
        let mut next = 0;
        while let Some(&cell) = self.rings[ring].get(next) {
            next += 1;
            let cell = cell as usize;
            let is_done_already = self.distances.get(cell).cells_near(near) < near;
            if is_done_already {
                continue;
            }
            for step in steps {
                let neighbour = cell.wrapping_add_signed(step);
                // Most neighbours are behind the wave, and this is a quick way to see it.
                if self
                    .distances
                    .get(neighbour)
                    .is_within(self.distances.get(cell))
                {
                    continue;
                }
                let Some(toll) = map.toll(walker, neighbour) else {
                    continue;
                };
                let distance = self.distance_from_neighbours(neighbour, steps) + toll;
                if distance + SMALLEST_GAIN < self.distances.get(neighbour).cells_near(near)
                    && may_enter(neighbour, distance)
                {
                    self.shorten(neighbour, distance);
                }
            }
        }
        let mut done = mem::take(&mut self.rings[ring]);
        done.clear();
        self.spare_rings.push(done);
    }

    fn shorten(&mut self, cell: usize, distance: f32) {
        self.reached.insert(cell);
        self.distances.set(cell, Distance::new(distance));
        let ring = distance as usize;
        if ring >= self.rings.len() {
            self.rings.resize_with(ring + 1, Vec::new);
        }
        if self.rings[ring].capacity() == 0 {
            self.rings[ring] = self.spare_rings.pop().unwrap_or_default();
        }
        self.rings[ring].push(cell as u32);
    }

    /// Solves the equation of a straight wave front, so that ways may run at any angle and not
    /// only along the rows of cells. The result is never less than the distances it comes from.
    /// The wave reaches only open cells, and those are never on the edge of the grid.
    fn distance_from_neighbours(&self, cell: usize, steps: [isize; 4]) -> f32 {
        let near = self.ring as f32;
        let [east, north, west, south] = steps.map(|step| {
            self.distances
                .get(cell.wrapping_add_signed(step))
                .cells_near(near)
        });
        let (x, y) = (east.min(west), north.min(south));
        let difference = x - y;
        if difference.abs() < 1.0 {
            (x + y + (2.0 - difference * difference).sqrt()) / 2.0
        } else {
            x.min(y) + 1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::city::CityMap;
    use crate::city::tests_support::{block, empty_city};

    fn cell(map: &WalkMap, x: f32, y: f32) -> usize {
        map.open_cell_at(Vec2::new(x, y)).unwrap()
    }

    /// Follows the wave until it ends. Returns the last point.
    fn walk(map: &WalkMap, wave: &Wave, start: Vec2) -> Vec2 {
        let mut position = start;
        for _ in 0..5000 {
            let Some(direction) = wave.direction(map, map.open_cell_at(position).unwrap()) else {
                break;
            };
            position += direction * 0.2;
        }
        position
    }

    #[test]
    fn everyone_is_led_to_the_nearest_start() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let mut wave = Wave::new(&map);
        let starts = [cell(&map, -51.0, 1.0), cell(&map, 51.0, 1.0)];
        wave.spread(&map, Walker::Healthy, starts.into_iter(), 1000.0);

        let distance = wave.distance(cell(&map, 81.0, 1.0)).unwrap();
        assert!((distance - 30.0).abs() < 1.0, "{distance}");
        assert!(walk(&map, &wave, Vec2::new(-20.0, 60.0)).distance(Vec2::new(-51.0, 1.0)) < 3.0);
        assert!(walk(&map, &wave, Vec2::new(20.0, 60.0)).distance(Vec2::new(51.0, 1.0)) < 3.0);
    }

    #[test]
    fn a_new_wave_forgets_the_one_before() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let mut wave = Wave::new(&map);
        wave.spread(
            &map,
            Walker::Healthy,
            [cell(&map, -80.0, 0.0)].into_iter(),
            30.0,
        );
        wave.spread(
            &map,
            Walker::Healthy,
            [cell(&map, 80.0, 0.0)].into_iter(),
            30.0,
        );

        assert_eq!(wave.distance(cell(&map, -80.0, 0.0)), None);
        assert!(wave.distance(cell(&map, 70.0, 0.0)).is_some());
    }

    #[test]
    fn a_way_out_leads_away_and_ends_far_from_the_danger() {
        let map = WalkMap::new(&empty_city(400.0), Arena::everywhere());
        let (mut danger, mut escape) = (Wave::new(&map), Wave::new(&map));
        danger.spread(
            &map,
            Walker::Healthy,
            [cell(&map, 0.0, 0.0)].into_iter(),
            100.0,
        );
        escape.spread_away_from(&map, &danger);

        let end = walk(&map, &escape, Vec2::new(10.0, 5.0));
        assert!(end.length() > 90.0, "{end}");
    }

    #[test]
    fn a_way_out_leaves_a_dead_end_while_there_is_time() {
        // A yard open to the west, and the danger comes from the north-west.
        let map = WalkMap::new(
            &CityMap {
                water: vec![
                    block(0.0, 10.0, 40.0, 14.0),
                    block(0.0, -14.0, 40.0, -10.0),
                    block(36.0, -14.0, 40.0, 14.0),
                ],
                ..empty_city(400.0)
            },
            Arena::everywhere(),
        );
        let (mut danger, mut escape) = (Wave::new(&map), Wave::new(&map));
        danger.spread(
            &map,
            Walker::Healthy,
            [cell(&map, -60.0, 60.0)].into_iter(),
            150.0,
        );
        escape.spread_away_from(&map, &danger);

        let end = walk(&map, &escape, Vec2::new(10.0, 0.0));
        assert!(end.distance(Vec2::new(-60.0, 60.0)) > 100.0, "{end}");
    }

    #[test]
    fn a_wave_that_runs_bit_by_bit_gives_the_same_ways() {
        let map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let (mut whole, mut parts) = (Wave::new(&map), Wave::new(&map));
        let start = cell(&map, 31.0, -17.0);
        whole.spread(&map, Walker::Healthy, [start].into_iter(), f32::INFINITY);
        parts.start_far([start].into_iter());
        let mut pauses = 0;
        while !parts.continue_far(&map, Walker::Healthy, 500) {
            pauses += 1;
        }

        assert!(pauses > 10, "{pauses}");
        assert_eq!(whole.distances, parts.distances);
    }

    #[test]
    fn a_wave_stopped_early_leads_all_whom_it_has_come_to() {
        let map = WalkMap::new(&empty_city(400.0), Arena::everywhere());
        let mut wave = Wave::new(&map);
        let start = Vec2::new(-101.0, 1.0);
        let waiting = cell(&map, 1.0, 41.0);
        wave.start_far([map.open_cell_at(start).unwrap()].into_iter());
        while !wave.has_come_to(waiting) {
            assert!(!wave.continue_far(&map, Walker::Healthy, 100));
        }

        assert!(!wave.has_come_to(cell(&map, 151.0, 1.0)));
        assert!(walk(&map, &wave, Vec2::new(1.0, 41.0)).distance(start) < 3.0);
    }

    #[test]
    fn a_way_longer_than_the_stored_numbers_is_still_followed() {
        let map = WalkMap::new(&empty_city(2400.0), Arena::everywhere());
        let mut wave = Wave::new(&map);
        wave.start_far([cell(&map, -1100.0, 1.0)].into_iter());
        while !wave.continue_far(&map, Walker::Healthy, 10_000) {}

        for x in [-600.0, -75.0, 400.0, 1100.0] {
            let direction = wave.direction(&map, cell(&map, x, 1.0)).unwrap();
            assert!(direction.x < -0.99, "{x}: {direction}");
        }
        wave.spread(
            &map,
            Walker::Healthy,
            [cell(&map, 0.0, 0.0)].into_iter(),
            20.0,
        );
        assert_eq!(wave.distance(cell(&map, 400.0, 1.0)), None);
    }

    #[test]
    fn a_breaker_goes_through_a_long_wall_and_around_a_short_one() {
        use crate::walk_map::Barrier;
        let first_step = |half_length: f32| {
            let mut map = WalkMap::new(&empty_city(400.0), Arena::everywhere());
            let wall = [Vec2::new(0.0, -half_length), Vec2::new(0.0, half_length)];
            let grid = *map.grid();
            grid.for_cells_on_path(&wall, 2.0, |cell| {
                map.set_barrier(cell, Some(Barrier::Wall));
            });
            let mut wave = Wave::new(&map);
            let prey = cell(&map, 15.0, 0.0);
            wave.spread(&map, Walker::Breaker, [prey].into_iter(), 300.0);
            wave.direction(&map, cell(&map, -7.0, 1.0)).unwrap()
        };

        assert!(first_step(100.0).x > 0.9);
        assert!(first_step(8.0).x < 0.9);
    }
}
