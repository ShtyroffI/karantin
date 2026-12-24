//! Tells where people can walk.

use glam::Vec2;

use crate::city::{BRIDGE_HEIGHT, CityMap, Road, RoadKind, RoadLevel};
use crate::grid::{CELL, Grid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Closed,
    Ground,
    Bridge,
}

pub struct WalkMap {
    grid: Grid,
    cells: Vec<Cell>,
}

impl WalkMap {
    /// Everything is open except water, houses and walls. Passages lead through houses and walls,
    /// bridges lead over anything. The edge of the map is closed, so every open cell has
    /// four neighbours.
    pub fn new(city: &CityMap) -> Self {
        let grid = Grid::new(city.size);
        let mut cells = vec![Cell::Ground; grid.cell_count()];

        for wall in &city.walls {
            grid.for_cells_on_path(&wall.path, wall.width, |cell| cells[cell] = Cell::Closed);
        }
        for area in &city.water {
            grid.for_cells_in_area(area, |cell| cells[cell] = Cell::Closed);
        }
        for building in &city.buildings {
            grid.for_cells_in_area(&building.footprint, |cell| cells[cell] = Cell::Closed);
        }
        let mut open_roads = |level: RoadLevel, surface: Cell| {
            let is_walked = |road: &&Road| road.level == level && road.kind != RoadKind::Rail;
            for road in city.roads.iter().filter(is_walked) {
                grid.for_cells_on_path(&road.path, road.width, |cell| cells[cell] = surface);
            }
        };
        open_roads(RoadLevel::Passage, Cell::Ground);
        open_roads(RoadLevel::Bridge, Cell::Bridge);
        for (cell, surface) in cells.iter_mut().enumerate() {
            if grid.is_on_edge(cell) {
                *surface = Cell::Closed;
            }
        }

        let mut map = Self { grid, cells };
        map.close_all_but_the_largest_part();
        map
    }

    /// Islands and closed yards would be traps: nobody could get there or leave.
    fn close_all_but_the_largest_part(&mut self) {
        let mut is_seen = vec![false; self.cells.len()];
        let mut largest = Vec::new();
        for start in 0..self.cells.len() {
            if self.is_open(start) && !is_seen[start] {
                let part = self.connected_part(start, &mut is_seen);
                if part.len() > largest.len() {
                    largest = part;
                }
            }
        }
        let mut cells = vec![Cell::Closed; self.cells.len()];
        for cell in largest {
            cells[cell] = self.cells[cell];
        }
        self.cells = cells;
    }

    fn connected_part(&self, start: usize, is_seen: &mut [bool]) -> Vec<usize> {
        is_seen[start] = true;
        let mut part = vec![start];
        let mut next = 0;
        while next < part.len() {
            for neighbour in self.open_neighbours(part[next]) {
                if !is_seen[neighbour] {
                    is_seen[neighbour] = true;
                    part.push(neighbour);
                }
            }
            next += 1;
        }
        part
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn is_open(&self, cell: usize) -> bool {
        self.cells[cell] != Cell::Closed
    }

    /// The cell at this point if people can stand there.
    pub fn open_cell_at(&self, point: Vec2) -> Option<usize> {
        self.grid.cell_at(point).filter(|&cell| self.is_open(cell))
    }

    /// Tells whether one can walk straight from one point to the other.
    pub fn is_way_open(&self, from: Vec2, to: Vec2) -> bool {
        let checks = (from.distance(to) / (CELL / 2.0)).ceil().max(1.0) as u32;
        (0..=checks).all(|check| {
            let point = from.lerp(to, check as f32 / checks as f32);
            self.open_cell_at(point).is_some()
        })
    }

    /// Useful when the point itself is inside a house.
    pub fn nearest_open_cell(&self, point: Vec2, reach: f32) -> Option<usize> {
        // Most searches end in a small circle, and a large one has thousands of cells.
        let mut circle = CELL * 2.0;
        while circle < reach {
            if let Some(cell) = self.nearest_open_cell_in(point, circle) {
                return Some(cell);
            }
            circle *= 2.0;
        }
        self.nearest_open_cell_in(point, reach)
    }

    fn nearest_open_cell_in(&self, point: Vec2, circle: f32) -> Option<usize> {
        let distance = |cell: usize| self.grid.center(cell).distance(point);
        self.grid
            .cells_around(point, circle)
            .filter(|&cell| self.is_open(cell) && distance(cell) <= circle)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
    }

    /// Height of the surface under the feet.
    pub fn height(&self, cell: usize) -> f32 {
        match self.cells[cell] {
            Cell::Bridge => BRIDGE_HEIGHT,
            Cell::Ground | Cell::Closed => 0.0,
        }
    }

    pub fn open_neighbours(&self, cell: usize) -> impl Iterator<Item = usize> {
        let neighbours = self.grid.neighbours(cell).into_iter().flatten();
        neighbours.filter(|&next| self.is_open(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::Wall;
    use crate::city::tests_support::{block, empty_city, road};

    /// A river from south to north divides the map, a fortress stands in the west.
    fn city() -> CityMap {
        CityMap {
            water: vec![block(10.0, -50.0, 30.0, 50.0)],
            walls: vec![Wall {
                path: [
                    (-30.0, -10.0),
                    (-10.0, -10.0),
                    (-10.0, 10.0),
                    (-30.0, 10.0),
                    (-30.0, -10.0),
                ]
                .map(Vec2::from)
                .to_vec(),
                width: 3.0,
                height: 8.0,
            }],
            ..empty_city(100.0)
        }
    }

    fn is_open(map: &WalkMap, x: f32, y: f32) -> bool {
        map.open_cell_at(Vec2::new(x, y)).is_some()
    }

    #[test]
    fn water_walls_and_unreachable_places_are_closed() {
        let map = WalkMap::new(&city());

        assert!(is_open(&map, -40.0, 0.0));
        assert!(!is_open(&map, 20.0, 0.0), "water");
        assert!(!is_open(&map, -10.0, 0.0), "wall");
        assert!(!is_open(&map, -20.0, 0.0), "fortress without a gate");
        assert!(!is_open(&map, 40.0, 0.0), "bank without a bridge");
    }

    #[test]
    fn a_bridge_opens_the_other_bank() {
        let mut city = city();
        let path = [(5.0, 0.0), (35.0, 0.0)];
        city.roads = vec![road(&path, RoadLevel::Bridge)];
        let map = WalkMap::new(&city);

        assert!(is_open(&map, 40.0, 0.0));
        assert!(!is_open(&map, 20.0, 20.0));
        let middle = map.open_cell_at(Vec2::new(20.0, 0.0)).unwrap();
        assert_eq!(map.height(middle), BRIDGE_HEIGHT);
    }

    #[test]
    fn only_a_passage_makes_a_gate() {
        let path = [(-40.0, 0.0), (-20.0, 0.0)];
        let mut city = city();

        city.roads = vec![road(&path, RoadLevel::Ground)];
        assert!(!is_open(&WalkMap::new(&city), -20.0, 0.0));
        city.roads = vec![road(&path, RoadLevel::Passage)];
        assert!(is_open(&WalkMap::new(&city), -20.0, 0.0));
    }

    #[test]
    fn a_straight_way_does_not_lead_through_walls() {
        let map = WalkMap::new(&city());
        let from = Vec2::new(-20.0, -20.0);

        assert!(map.is_way_open(from, Vec2::new(0.0, -20.0)));
        assert!(!map.is_way_open(from, Vec2::new(-20.0, 20.0)));
        assert!(map.is_way_open(from, from));
    }

    #[test]
    fn the_nearest_open_cell_is_beside_the_water() {
        let map = WalkMap::new(&city());
        let cell = map.nearest_open_cell(Vec2::new(12.0, 0.0), 10.0).unwrap();

        assert!((8.0..10.0).contains(&map.grid().center(cell).x));
        assert_eq!(map.nearest_open_cell(Vec2::new(20.0, 0.0), 5.0), None);
    }
}
