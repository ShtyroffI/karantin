//! Divides the map, or a rectangle of it, into small square cells.

use glam::{IVec2, Vec2};

use crate::city::Area;

/// Side of a cell in metres.
pub const CELL: f32 = 2.0;

/// A path covers at least this much on both sides, so that neighbouring cells of a narrow path
/// always share a side. This is half the diagonal of a cell, rounded up.
const NARROWEST_HALF_WIDTH: f32 = CELL * 0.71;

/// Cells go in rows from west to east, rows go from south to north.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    columns: i32,
    rows: i32,
    /// The corner of the whole map. Points are measured from it in every part of the map, so
    /// that rounding never puts them on another cell there.
    map_south_west: Vec2,
    /// The column and row of the whole map where this grid starts.
    first: IVec2,
}

impl Grid {
    /// Cells over the whole map.
    pub fn new(map_size: Vec2) -> Self {
        let cells = (map_size / CELL).ceil().max(Vec2::ONE);
        Self {
            columns: cells.x as i32,
            rows: cells.y as i32,
            map_south_west: -cells * CELL / 2.0,
            first: IVec2::ZERO,
        }
    }

    /// The cells of the whole map's grid that cover this rectangle. The part of the rectangle
    /// beyond the map is cut off.
    pub fn covering(map_size: Vec2, low: Vec2, high: Vec2) -> Self {
        let whole = Self::new(map_size);
        let end = whole.size() - 1;
        let first = whole.column_and_row(low.max(whole.map_south_west));
        let last = whole.column_and_row(high.min(-whole.map_south_west));
        let (first, last) = (first.clamp(IVec2::ZERO, end), last.clamp(IVec2::ZERO, end));
        Self {
            columns: last.x - first.x + 1,
            rows: last.y - first.y + 1,
            first,
            ..whole
        }
    }

    /// Tells whether the whole rectangle lies on cells of this grid.
    pub fn covers(&self, low: Vec2, high: Vec2) -> bool {
        let south_west = self.center_of(IVec2::ZERO) - CELL / 2.0;
        let north_east = south_west + self.size().as_vec2() * CELL;
        low.cmpge(south_west).all() && high.cmple(north_east).all()
    }

    /// Columns and rows.
    pub fn size(&self) -> IVec2 {
        IVec2::new(self.columns, self.rows)
    }

    pub fn cell_count(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    /// `None` outside the grid.
    pub fn cell_at(&self, point: Vec2) -> Option<usize> {
        self.index(self.column_and_row(point))
    }

    pub fn center(&self, cell: usize) -> Vec2 {
        self.center_of(self.position(cell))
    }

    /// The cells to the east, north, west and south. `None` outside the grid.
    pub fn neighbours(&self, cell: usize) -> [Option<usize>; 4] {
        let position = self.position(cell);
        [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y].map(|step| self.index(position + step))
    }

    /// Steps from a cell to the cells to the east, north, west and south. Much faster than
    /// `neighbours`, but wrong for cells on the edge of the grid.
    pub fn steps_to_neighbours(&self) -> [isize; 4] {
        let row = self.columns as isize;
        [1, row, -1, -row]
    }

    pub fn is_on_edge(&self, cell: usize) -> bool {
        self.neighbours(cell).contains(&None)
    }

    /// The cells of a square around the point, those outside the grid left out.
    pub fn cells_around(&self, point: Vec2, reach: f32) -> impl Iterator<Item = usize> {
        let low = self.column_and_row(point - reach).max(IVec2::ZERO);
        let high = self.column_and_row(point + reach);
        let high = high.min(IVec2::new(self.columns, self.rows) - 1);
        (low.y..=high.y).flat_map(move |row| {
            (low.x..=high.x).map(move |column| self.index_inside(IVec2::new(column, row)))
        })
    }

    /// Calls `visit` for every cell with its centre inside the area.
    pub fn for_cells_in_area(&self, area: &Area, mut visit: impl FnMut(usize)) {
        let heights = area.outline().iter().map(|point| point.y);
        let lowest = heights.clone().fold(f32::INFINITY, f32::min);
        let highest = heights.fold(f32::NEG_INFINITY, f32::max);
        let first = self.column_and_row(Vec2::new(0.0, lowest)).y.max(0);
        let last = self.column_and_row(Vec2::new(0.0, highest)).y;

        for row in first..=last.min(self.rows - 1) {
            let height = self.center_of(IVec2::new(0, row)).y;
            for &[west, east] in crossings(area, height).as_chunks().0 {
                self.for_cells_in_row(row, west, east, &mut visit);
            }
        }
    }

    /// Calls `visit` for every cell with its centre on the path. A cell may be visited many times.
    pub fn for_cells_on_path(&self, path: &[Vec2], width: f32, mut visit: impl FnMut(usize)) {
        let half_width = (width / 2.0).max(NARROWEST_HALF_WIDTH);
        for segment in path.windows(2) {
            let (start, end) = (segment[0], segment[1]);
            let low = self.column_and_row(start.min(end) - half_width);
            let high = self.column_and_row(start.max(end) + half_width);
            for row in low.y.max(0)..=high.y.min(self.rows - 1) {
                for column in low.x.max(0)..=high.x.min(self.columns - 1) {
                    let position = IVec2::new(column, row);
                    let center = self.center_of(position);
                    if distance_to_segment(center, start, end) <= half_width {
                        visit(self.index_inside(position));
                    }
                }
            }
        }
    }

    fn for_cells_in_row(&self, row: i32, west: f32, east: f32, visit: &mut impl FnMut(usize)) {
        let column_after =
            |x: f32| ((x - self.map_south_west.x) / CELL - 0.5).ceil() as i32 - self.first.x;
        for column in column_after(west).max(0)..column_after(east).min(self.columns) {
            visit(self.index_inside(IVec2::new(column, row)));
        }
    }

    pub fn column_and_row(&self, point: Vec2) -> IVec2 {
        ((point - self.map_south_west) / CELL).floor().as_ivec2() - self.first
    }

    pub fn center_of(&self, position: IVec2) -> Vec2 {
        self.map_south_west + ((position + self.first).as_vec2() + 0.5) * CELL
    }

    /// Column and row of a cell.
    pub fn position(&self, cell: usize) -> IVec2 {
        let cell = cell as i32;
        IVec2::new(cell % self.columns, cell / self.columns)
    }

    fn index(&self, position: IVec2) -> Option<usize> {
        let is_inside = position.x >= 0
            && position.y >= 0
            && position.x < self.columns
            && position.y < self.rows;
        is_inside.then(|| self.index_inside(position))
    }

    pub fn index_inside(&self, position: IVec2) -> usize {
        (position.y * self.columns + position.x) as usize
    }
}

/// Where the borders of the area cross a horizontal line, from west to east.
fn crossings(area: &Area, height: f32) -> Vec<f32> {
    let mut crossings: Vec<f32> = area
        .rings()
        .flat_map(|ring| (0..ring.len()).map(|index| (ring[index], ring[(index + 1) % ring.len()])))
        .filter(|(start, end)| (start.y > height) != (end.y > height))
        .map(|(start, end)| start.x + (height - start.y) / (end.y - start.y) * (end.x - start.x))
        .collect();
    crossings.sort_by(f32::total_cmp);
    crossings
}

fn distance_to_segment(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let along = end - start;
    let part = (point - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
    point.distance(start + along * part.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn grid() -> Grid {
        Grid::new(Vec2::new(40.0, 20.0))
    }

    fn square(from: f32, to: f32) -> Vec<Vec2> {
        let corners = [(from, from), (to, from), (to, to), (from, to)];
        corners.map(Vec2::from).to_vec()
    }

    #[test]
    fn a_cell_contains_its_center() {
        let grid = grid();

        assert_eq!(grid.cell_count(), 200);
        for cell in 0..grid.cell_count() {
            assert_eq!(grid.cell_at(grid.center(cell)), Some(cell));
        }
    }

    #[test]
    fn there_are_no_cells_outside_the_map() {
        let grid = grid();

        assert_eq!(grid.cell_at(Vec2::new(20.1, 0.0)), None);
        assert_eq!(grid.cell_at(Vec2::new(0.0, -10.1)), None);
        let corner = grid.cell_at(Vec2::new(-19.0, -9.0)).unwrap();
        assert_eq!(grid.neighbours(corner).iter().flatten().count(), 2);
    }

    #[test]
    fn an_area_covers_its_cells_but_not_its_holes() {
        let area = Area::new(square(-8.0, 8.0), vec![square(-4.0, 4.0)]).unwrap();
        let mut cells = Vec::new();
        grid().for_cells_in_area(&area, |cell| cells.push(cell));

        assert_eq!(cells.len(), 64 - 16);
        assert!(!cells.contains(&grid().cell_at(Vec2::ONE).unwrap()));
    }

    #[test]
    fn an_area_larger_than_the_map_covers_the_whole_map() {
        let area = Area::new(square(-500.0, 500.0), vec![]).unwrap();
        let mut count = 0;
        grid().for_cells_in_area(&area, |_| count += 1);

        assert_eq!(count, 200);
    }

    /// Columns 30 to 39 and rows 5 to 9 of a map of 100 by 40 metres.
    fn part() -> Grid {
        Grid::covering(
            Vec2::new(100.0, 40.0),
            Vec2::new(10.5, -10.0),
            Vec2::new(29.5, -0.5),
        )
    }

    #[test]
    fn a_part_of_the_map_has_the_cells_of_the_whole_map() {
        let (whole, part) = (Grid::new(Vec2::new(100.0, 40.0)), part());

        assert_eq!(part.size(), IVec2::new(10, 5));
        for cell in 0..part.cell_count() {
            let center = part.center(cell);
            assert_eq!(part.cell_at(center), Some(cell));
            assert_eq!(whole.center(whole.cell_at(center).unwrap()), center);
        }
    }

    #[test]
    fn a_part_of_the_map_ends_at_its_own_edges() {
        let part = part();

        assert_eq!(part.cell_at(Vec2::ZERO), None);
        assert_eq!(part.cell_at(Vec2::new(30.1, -5.0)), None);
        assert_eq!(part.cell_at(Vec2::new(15.0, 0.1)), None);
        assert!(part.is_on_edge(part.cell_at(Vec2::new(10.5, -5.0)).unwrap()));
        assert!(!part.is_on_edge(part.cell_at(Vec2::new(15.0, -5.0)).unwrap()));
        assert_eq!(part.cells_around(Vec2::ZERO, 12.0).count(), 10);
        let mut count = 0;
        let everything = Area::new(square(-500.0, 500.0), vec![]).unwrap();
        part.for_cells_in_area(&everything, |_| count += 1);
        assert_eq!(count, part.cell_count());
    }

    #[test]
    fn a_rectangle_that_sticks_out_of_the_map_is_cut() {
        let map = Vec2::new(40.0, 20.0);
        let corner = Grid::covering(map, Vec2::splat(5.0), Vec2::splat(500.0));
        let everything = Grid::covering(map, Vec2::NEG_INFINITY, Vec2::INFINITY);

        assert_eq!(corner.size(), IVec2::new(8, 3));
        assert_eq!(
            corner.cell_at(Vec2::new(19.0, 9.0)),
            Some(corner.cell_count() - 1)
        );
        assert_eq!(everything, Grid::new(map));
    }

    #[test]
    fn a_narrow_path_has_no_gaps() {
        let grid = grid();
        let path = [Vec2::new(-17.3, -8.1), Vec2::new(16.2, 7.4)];
        let mut cells = HashSet::new();
        grid.for_cells_on_path(&path, 0.5, |cell| {
            cells.insert(cell);
        });

        let start = grid.cell_at(path[0]).unwrap();
        let mut reached = HashSet::from([start]);
        let mut queue = vec![start];
        while let Some(cell) = queue.pop() {
            for next in grid.neighbours(cell).into_iter().flatten() {
                if cells.contains(&next) && reached.insert(next) {
                    queue.push(next);
                }
            }
        }
        assert!(reached.contains(&grid.cell_at(path[1]).unwrap()));
    }
}
