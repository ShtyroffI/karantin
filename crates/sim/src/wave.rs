//! A wave that runs over the open cells and measures the way back to where it started.

use glam::Vec2;

use crate::grid::CELL;
use crate::walk_map::WalkMap;

/// Above 1 people slip past the danger instead of waiting for it in a dead end. At 1.2 every
/// sixth of them still froze between zombies, at 4 too many ran right into them.
const ESCAPE_WEIGHT: f32 = 2.0;

/// Improvements smaller than this part of a cell are not worth another visit to its neighbours.
const SMALLEST_GAIN: f32 = 0.1;

/// Keeps its memory between runs, because clearing millions of cells would take longer than a run.
pub struct Wave {
    /// Lengths of the shortest ways to a start, in cells. Infinite where the wave has not come.
    distances: Vec<f32>,
    reached: Vec<usize>,
    /// Cells from which the wave runs on, sorted by the whole part of their distance.
    rings: Vec<Vec<usize>>,
}

impl Wave {
    pub fn new(map: &WalkMap) -> Self {
        Self {
            distances: vec![f32::INFINITY; map.grid().cell_count()],
            reached: Vec::new(),
            rings: Vec::new(),
        }
    }

    /// Runs from all the starts at once, up to `reach` metres of walking.
    pub fn spread(&mut self, map: &WalkMap, starts: impl Iterator<Item = usize>, reach: f32) {
        self.clear();
        for start in starts {
            self.shorten(start, 0.0);
        }
        self.run(map, |_, distance| distance <= reach / CELL);
    }

    /// Turns the ways to a danger into the ways out of it. They lead away from the danger
    /// and out of dead ends, up to where the wave of the danger ends.
    pub fn spread_away_from(&mut self, map: &WalkMap, danger: &Wave) {
        self.clear();
        let farthest = danger
            .reached
            .iter()
            .map(|&cell| danger.distances[cell])
            .fold(0.0, f32::max);
        for &cell in &danger.reached {
            let start = (farthest - danger.distances[cell]) * ESCAPE_WEIGHT;
            self.shorten(cell, start);
        }
        self.run(map, |cell, _| danger.distances[cell].is_finite());
    }

    pub fn clear(&mut self) {
        for cell in self.reached.drain(..) {
            self.distances[cell] = f32::INFINITY;
        }
    }

    pub fn reached(&self) -> &[usize] {
        &self.reached
    }

    /// Metres of walking to the nearest start. `None` where the wave has not come.
    pub fn distance(&self, cell: usize) -> Option<f32> {
        let distance = self.distances[cell];
        distance.is_finite().then_some(distance * CELL)
    }

    /// A unit vector along the way to the nearest start. `None` at a start and where the wave
    /// has not come.
    pub fn direction(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        let here = self.distances[cell];
        if here.is_infinite() {
            return None;
        }
        let steps = map.grid().steps_to_neighbours();
        let [east, north, west, south] = self.neighbour_distances(cell, steps);
        // Only neighbours closer to the start count, so the way never leads into a house.
        let gain = |distance: f32| (here - distance).max(0.0);
        let along = |positive: f32, negative: f32| {
            if positive < negative {
                gain(positive)
            } else {
                -gain(negative)
            }
        };
        Vec2::new(along(east, west), along(north, south)).try_normalize()
    }

    fn run(&mut self, map: &WalkMap, may_enter: impl Fn(usize, f32) -> bool) {
        let steps = map.grid().steps_to_neighbours();
        let mut ring = 0;
        while ring < self.rings.len() {
            // The oldest cells go first: they are the nearest, and fewer cells change twice.
            let mut next = 0;
            while let Some(&cell) = self.rings[ring].get(next) {
                next += 1;
                let is_done_already = self.distances[cell] < ring as f32;
                if is_done_already {
                    continue;
                }
                for step in steps {
                    let neighbour = cell.wrapping_add_signed(step);
                    // Most neighbours are behind the wave, and this is a quick way to see it.
                    if self.distances[neighbour] <= self.distances[cell] || !map.is_open(neighbour)
                    {
                        continue;
                    }
                    let distance = self.distance_from_neighbours(neighbour, steps);
                    if distance + SMALLEST_GAIN < self.distances[neighbour]
                        && may_enter(neighbour, distance)
                    {
                        self.shorten(neighbour, distance);
                    }
                }
            }
            self.rings[ring].clear();
            ring += 1;
        }
    }

    fn shorten(&mut self, cell: usize, distance: f32) {
        if self.distances[cell].is_infinite() {
            self.reached.push(cell);
        }
        self.distances[cell] = distance;
        let ring = distance as usize;
        if ring >= self.rings.len() {
            self.rings.resize_with(ring + 1, Vec::new);
        }
        self.rings[ring].push(cell);
    }

    /// Solves the equation of a straight wave front, so that ways may run at any angle and not
    /// only along the rows of cells. The result is never less than the distances it comes from.
    fn distance_from_neighbours(&self, cell: usize, steps: [isize; 4]) -> f32 {
        let [east, north, west, south] = self.neighbour_distances(cell, steps);
        let (x, y) = (east.min(west), north.min(south));
        let difference = x - y;
        if difference.abs() < 1.0 {
            (x + y + (2.0 - difference * difference).sqrt()) / 2.0
        } else {
            x.min(y) + 1.0
        }
    }

    /// The wave reaches only open cells, and those are never on the edge of the map.
    fn neighbour_distances(&self, cell: usize, steps: [isize; 4]) -> [f32; 4] {
        steps.map(|step| self.distances[cell.wrapping_add_signed(step)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let map = WalkMap::new(&empty_city(200.0));
        let mut wave = Wave::new(&map);
        let starts = [cell(&map, -51.0, 1.0), cell(&map, 51.0, 1.0)];
        wave.spread(&map, starts.into_iter(), 1000.0);

        let distance = wave.distance(cell(&map, 81.0, 1.0)).unwrap();
        assert!((distance - 30.0).abs() < 1.0, "{distance}");
        assert!(walk(&map, &wave, Vec2::new(-20.0, 60.0)).distance(Vec2::new(-51.0, 1.0)) < 3.0);
        assert!(walk(&map, &wave, Vec2::new(20.0, 60.0)).distance(Vec2::new(51.0, 1.0)) < 3.0);
    }

    #[test]
    fn a_new_wave_forgets_the_one_before() {
        let map = WalkMap::new(&empty_city(200.0));
        let mut wave = Wave::new(&map);
        wave.spread(&map, [cell(&map, -80.0, 0.0)].into_iter(), 30.0);
        wave.spread(&map, [cell(&map, 80.0, 0.0)].into_iter(), 30.0);

        assert_eq!(wave.distance(cell(&map, -80.0, 0.0)), None);
        assert!(wave.distance(cell(&map, 70.0, 0.0)).is_some());
    }

    #[test]
    fn a_way_out_leads_away_and_ends_far_from_the_danger() {
        let map = WalkMap::new(&empty_city(400.0));
        let (mut danger, mut escape) = (Wave::new(&map), Wave::new(&map));
        danger.spread(&map, [cell(&map, 0.0, 0.0)].into_iter(), 100.0);
        escape.spread_away_from(&map, &danger);

        let end = walk(&map, &escape, Vec2::new(10.0, 5.0));
        assert!(end.length() > 90.0, "{end}");
    }

    #[test]
    fn a_way_out_leaves_a_dead_end_while_there_is_time() {
        // A yard open to the west, and the danger comes from the north-west.
        let map = WalkMap::new(&CityMap {
            water: vec![
                block(0.0, 10.0, 40.0, 14.0),
                block(0.0, -14.0, 40.0, -10.0),
                block(36.0, -14.0, 40.0, 14.0),
            ],
            ..empty_city(400.0)
        });
        let (mut danger, mut escape) = (Wave::new(&map), Wave::new(&map));
        danger.spread(&map, [cell(&map, -60.0, 60.0)].into_iter(), 150.0);
        escape.spread_away_from(&map, &danger);

        let end = walk(&map, &escape, Vec2::new(10.0, 0.0));
        assert!(end.distance(Vec2::new(-60.0, 60.0)) > 100.0, "{end}");
    }
}
