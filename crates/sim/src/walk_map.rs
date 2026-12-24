//! Tells where people can walk.

use std::collections::VecDeque;

use glam::Vec2;

use crate::arena::Arena;
use crate::city::{BRIDGE_HEIGHT, CityMap, Road, RoadKind, RoadLevel};
use crate::grid::{CELL, Grid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Surface {
    Closed,
    Ground,
    Bridge,
}

/// What the player has built across the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    Wall,
    /// Lets only the healthy through.
    Gate,
}

/// Everything about a cell in one byte: waves look at millions of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell(u8);

impl Cell {
    const CLOSED: u8 = 1;
    const BRIDGE: u8 = 2;
    const WALL: u8 = 4;
    const GATE: u8 = 8;
    const BARRIERS: u8 = Self::WALL | Self::GATE;
    /// Used only while the map is being made.
    const SEEN: u8 = 16;
    const KEPT: u8 = 32;

    fn new(surface: Surface) -> Self {
        Self(match surface {
            Surface::Closed => Self::CLOSED,
            Surface::Ground => 0,
            Surface::Bridge => Self::BRIDGE,
        })
    }

    fn has(self, sign: u8) -> bool {
        self.0 & sign != 0
    }

    fn with_barrier(self, barrier: Option<Barrier>) -> Self {
        let sign = match barrier {
            None => 0,
            Some(Barrier::Wall) => Self::WALL,
            Some(Barrier::Gate) => Self::GATE,
        };
        Self(self.0 & !Self::BARRIERS | sign)
    }
}

/// Whose way it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walker {
    Healthy,
    /// Gates are closed for the bitten and for zombies.
    Infected,
    /// Zombies who see prey behind a wall and are ready to break it.
    Breaker,
}

/// Breaking a wall is as long as walking this many cells. Zombies go around shorter walls.
const BARRIER_TOLL: f32 = 8.0;

#[derive(Clone)]
pub struct WalkMap {
    grid: Grid,
    cells: Vec<Cell>,
}

impl WalkMap {
    /// Everything is open except water, houses and walls. Passages lead through houses and walls,
    /// bridges lead over anything. The edge of the map is closed, so every open cell has
    /// four neighbours. Everything outside the arena is closed too.
    pub fn new(city: &CityMap, arena: Arena) -> Self {
        let (low, high) = arena.bounds();
        // One cell more, so that the closed edge of the grid takes nothing from the arena.
        let grid = Grid::covering(city.size, low - CELL, high + CELL);
        let mut surfaces = vec![Surface::Ground; grid.cell_count()];

        for wall in &city.walls {
            grid.for_cells_on_path(&wall.path, wall.width, |cell| {
                surfaces[cell] = Surface::Closed
            });
        }
        for area in &city.water {
            grid.for_cells_in_area(area, |cell| surfaces[cell] = Surface::Closed);
        }
        for building in &city.buildings {
            grid.for_cells_in_area(&building.footprint, |cell| surfaces[cell] = Surface::Closed);
        }
        let mut open_roads = |level: RoadLevel, surface: Surface| {
            let is_walked = |road: &&Road| road.level == level && road.kind != RoadKind::Rail;
            for road in city.roads.iter().filter(is_walked) {
                grid.for_cells_on_path(&road.path, road.width, |cell| surfaces[cell] = surface);
            }
        };
        open_roads(RoadLevel::Passage, Surface::Ground);
        open_roads(RoadLevel::Bridge, Surface::Bridge);
        for (cell, surface) in surfaces.iter_mut().enumerate() {
            if grid.is_on_edge(cell) || !arena.contains(grid.center(cell)) {
                *surface = Surface::Closed;
            }
        }

        let mut map = Self {
            grid,
            cells: surfaces.into_iter().map(Cell::new).collect(),
        };
        map.close_all_but_the_largest_part();
        map
    }

    /// Islands and closed yards would be traps: nobody could get there or leave.
    ///
    /// Marks the cells themselves, because lists of millions of cells would take much memory.
    fn close_all_but_the_largest_part(&mut self) {
        let mut queue = VecDeque::new();
        let (mut largest_start, mut largest_size) = (None, 0);
        for start in 0..self.cells.len() {
            let size = self.mark_part(start, Cell::SEEN, &mut queue);
            if size > largest_size {
                (largest_start, largest_size) = (Some(start), size);
            }
        }
        if let Some(start) = largest_start {
            self.mark_part(start, Cell::KEPT, &mut queue);
        }
        for cell in &mut self.cells {
            *cell = if cell.has(Cell::KEPT) {
                Cell(cell.0 & !(Cell::SEEN | Cell::KEPT))
            } else {
                Cell::new(Surface::Closed)
            };
        }
    }

    /// Gives the sign to all open cells connected to the start that lack it. Returns their number.
    fn mark_part(&mut self, start: usize, sign: u8, queue: &mut VecDeque<u32>) -> usize {
        let mut size = 0;
        self.mark(start, sign, queue);
        while let Some(cell) = queue.pop_front() {
            size += 1;
            for next in self.grid.neighbours(cell as usize).into_iter().flatten() {
                self.mark(next, sign, queue);
            }
        }
        size
    }

    fn mark(&mut self, cell: usize, sign: u8, queue: &mut VecDeque<u32>) {
        if self.is_open(cell) && !self.cells[cell].has(sign) {
            self.cells[cell].0 |= sign;
            queue.push_back(cell as u32);
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Tells whether people can stand here. Barriers do not count.
    pub fn is_open(&self, cell: usize) -> bool {
        !self.cells[cell].has(Cell::CLOSED)
    }

    pub fn is_open_for(&self, walker: Walker, cell: usize) -> bool {
        self.toll(walker, cell) == Some(0.0)
    }

    /// Cells of walking that entering this cell costs on top of the way itself.
    /// `None` when this walker never enters it.
    pub fn toll(&self, walker: Walker, cell: usize) -> Option<f32> {
        let cell = self.cells[cell];
        if !cell.has(Cell::CLOSED | Cell::BARRIERS) {
            return Some(0.0);
        }
        match walker {
            _ if cell.has(Cell::CLOSED) => None,
            Walker::Healthy => cell.has(Cell::GATE).then_some(0.0),
            Walker::Infected => None,
            Walker::Breaker => Some(BARRIER_TOLL),
        }
    }

    pub fn barrier(&self, cell: usize) -> Option<Barrier> {
        let cell = self.cells[cell];
        if cell.has(Cell::WALL) {
            Some(Barrier::Wall)
        } else {
            cell.has(Cell::GATE).then_some(Barrier::Gate)
        }
    }

    pub fn set_barrier(&mut self, cell: usize, barrier: Option<Barrier>) {
        self.cells[cell] = self.cells[cell].with_barrier(barrier);
    }

    /// The cell at this point if people can stand there. Barriers do not count.
    pub fn open_cell_at(&self, point: Vec2) -> Option<usize> {
        self.grid.cell_at(point).filter(|&cell| self.is_open(cell))
    }

    /// The cell at this point if this walker can stand there.
    pub fn cell_for(&self, walker: Walker, point: Vec2) -> Option<usize> {
        let cell = self.grid.cell_at(point)?;
        self.is_open_for(walker, cell).then_some(cell)
    }

    /// Metres of the straight line where people could walk now. Houses and water are left out.
    pub fn open_length(&self, start: Vec2, end: Vec2) -> f32 {
        let length = start.distance(end);
        let checks = (length / (CELL / 2.0)).ceil().max(1.0) as u32;
        let is_open = |check: &u32| {
            let part = (*check as f32 + 0.5) / checks as f32;
            self.open_cell_at(start.lerp(end, part)).is_some()
        };
        length * (0..checks).filter(is_open).count() as f32 / checks as f32
    }

    /// Tells whether this walker can go straight from one point to the other.
    pub fn is_way_open(&self, walker: Walker, from: Vec2, to: Vec2) -> bool {
        let checks = (from.distance(to) / (CELL / 2.0)).ceil().max(1.0) as u32;
        (0..=checks).all(|check| {
            let point = from.lerp(to, check as f32 / checks as f32);
            self.cell_for(walker, point).is_some()
        })
    }

    /// Where a healthy person can stand. Useful when the point itself is inside a house or a wall.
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
            .filter(|&cell| self.is_open_for(Walker::Healthy, cell) && distance(cell) <= circle)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
    }

    /// Height of the surface under the feet.
    pub fn height(&self, cell: usize) -> f32 {
        if self.cells[cell].has(Cell::BRIDGE) {
            BRIDGE_HEIGHT
        } else {
            0.0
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
        let map = WalkMap::new(&city(), Arena::everywhere());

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
        let map = WalkMap::new(&city, Arena::everywhere());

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
        assert!(!is_open(
            &WalkMap::new(&city, Arena::everywhere()),
            -20.0,
            0.0
        ));
        city.roads = vec![road(&path, RoadLevel::Passage)];
        assert!(is_open(
            &WalkMap::new(&city, Arena::everywhere()),
            -20.0,
            0.0
        ));
    }

    #[test]
    fn a_straight_way_does_not_lead_through_walls() {
        let map = WalkMap::new(&city(), Arena::everywhere());
        let from = Vec2::new(-20.0, -20.0);

        assert!(map.is_way_open(Walker::Healthy, from, Vec2::new(0.0, -20.0)));
        assert!(!map.is_way_open(Walker::Healthy, from, Vec2::new(-20.0, 20.0)));
        assert!(map.is_way_open(Walker::Healthy, from, from));
    }

    #[test]
    fn the_nearest_open_cell_is_beside_the_water() {
        let map = WalkMap::new(&city(), Arena::everywhere());
        let cell = map.nearest_open_cell(Vec2::new(12.0, 0.0), 10.0).unwrap();

        assert!((8.0..10.0).contains(&map.grid().center(cell).x));
        assert_eq!(map.nearest_open_cell(Vec2::new(20.0, 0.0), 5.0), None);
    }

    #[test]
    fn a_gate_lets_only_the_healthy_through() {
        let mut map = WalkMap::new(&empty_city(100.0), Arena::everywhere());
        let cell = map.open_cell_at(Vec2::ONE).unwrap();
        let tolls = |map: &WalkMap| {
            [Walker::Healthy, Walker::Infected, Walker::Breaker].map(|who| map.toll(who, cell))
        };

        map.set_barrier(cell, Some(Barrier::Gate));
        assert_eq!(tolls(&map), [Some(0.0), None, Some(BARRIER_TOLL)]);
        map.set_barrier(cell, Some(Barrier::Wall));
        assert_eq!(tolls(&map), [None, None, Some(BARRIER_TOLL)]);
        map.set_barrier(cell, None);
        assert_eq!(tolls(&map), [Some(0.0); 3]);
    }

    #[test]
    fn nobody_leaves_the_arena() {
        let arena = Arena {
            center: Vec2::new(-20.0, 0.0),
            radius: 20.0,
        };
        let map = WalkMap::new(&empty_city(100.0), arena);

        assert!(is_open(&map, -20.0, 18.0));
        assert!(!is_open(&map, 5.0, 0.0));
    }

    #[test]
    fn the_grid_of_an_arena_far_from_the_centre_covers_only_the_arena() {
        let arena = Arena {
            center: Vec2::new(300.0, -200.0),
            radius: 50.0,
        };
        let map = WalkMap::new(&empty_city(1000.0), arena);

        assert!(map.grid().size().max_element() <= 53);
        for (x, y) in [
            (251.0, -200.0),
            (349.0, -200.0),
            (300.0, -151.0),
            (300.0, -249.0),
        ] {
            assert!(is_open(&map, x, y), "{x} {y}");
        }
        assert!(!is_open(&map, 0.0, 0.0));
        assert_eq!(map.grid().cell_at(Vec2::ZERO), None);
    }

    #[test]
    fn an_arena_that_sticks_out_of_the_map_ends_at_the_edge_of_the_map() {
        let arena = Arena {
            center: Vec2::new(50.0, 50.0),
            radius: 30.0,
        };
        let map = WalkMap::new(&empty_city(100.0), arena);

        assert!(map.grid().size().max_element() <= 17);
        assert!(is_open(&map, 45.0, 45.0));
        assert!(!is_open(&map, 49.0, 45.0), "the edge of the map is closed");
        assert_eq!(map.grid().cell_at(Vec2::new(51.0, 45.0)), None);
    }

    #[test]
    fn water_is_not_a_part_of_the_open_length() {
        let mut city = city();
        city.walls.clear();
        city.water = vec![block(-10.0, -50.0, 10.0, 0.0)];
        let map = WalkMap::new(&city, Arena::everywhere());
        let length = map.open_length(Vec2::new(-20.0, -20.0), Vec2::new(20.0, -20.0));

        assert!((length - 20.0).abs() <= 2.0, "{length}");
    }
}
