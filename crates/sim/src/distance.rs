//! A distance in cells that takes two bytes, because waves keep one for every cell.

/// Steps of one cell.
const STEPS: f32 = 128.0;

/// Only the last 512 cells of a distance are kept. The whole of it follows from any distance
/// less than 256 cells away, and a wave never compares cells that differ more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Distance(u16);

impl Distance {
    /// Zero, so that the memory of cells that no wave has ever come to is not even touched.
    pub const NONE: Self = Self(0);

    pub fn new(cells: f32) -> Self {
        Self((steps(cells) as u16).max(1))
    }

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    /// Tells whether this distance is not longer than the other one. No distance is the longest.
    pub fn is_within(self, other: Self) -> bool {
        !self.is_none() && (other.is_none() || self.steps_beyond(other) <= 0)
    }

    /// The whole distance, given one that is near it. Infinite where there is none.
    pub fn cells_near(self, near: f32) -> f32 {
        if self.is_none() {
            return f32::INFINITY;
        }
        let near = steps(near);
        let beyond = self.0.wrapping_sub(near as u16) as i16;
        (near as i32 + i32::from(beyond) - 1) as f32 / STEPS
    }

    /// How much longer this distance is than the other one, in cells.
    pub fn cells_beyond(self, other: Self) -> f32 {
        if self.is_none() {
            return f32::INFINITY;
        }
        f32::from(self.steps_beyond(other)) / STEPS
    }

    /// Only for distances below 512 cells.
    pub fn short_cells(self) -> f32 {
        match self.0.checked_sub(1) {
            Some(steps) => f32::from(steps) / STEPS,
            None => f32::INFINITY,
        }
    }

    fn steps_beyond(self, other: Self) -> i16 {
        self.0.wrapping_sub(other.0) as i16
    }
}

/// The distances of all cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Distances(Vec<u16>);

impl Distances {
    /// Plain zeros, which the system hands out without writing them.
    pub fn new(cell_count: usize) -> Self {
        Self(vec![Distance::NONE.0; cell_count])
    }

    pub fn get(&self, cell: usize) -> Distance {
        Distance(self.0[cell])
    }

    pub fn set(&mut self, cell: usize, distance: Distance) {
        self.0[cell] = distance.0;
    }
}

/// One more than the number of steps, because zero means no distance.
fn steps(cells: f32) -> u32 {
    (cells * STEPS).round() as u32 + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_distance_follows_from_a_near_one() {
        for cells in [0.0, 1.5, 511.0, 512.0, 7500.25] {
            let distance = Distance::new(cells);
            for near in [cells - 200.0, cells, cells + 200.0] {
                let found = distance.cells_near(near.max(0.0));
                assert!((found - cells).abs() < 0.02, "{cells} near {near}: {found}");
            }
        }
    }

    #[test]
    fn distances_are_compared_over_the_end_of_the_numbers() {
        let (short, long) = (Distance::new(510.0), Distance::new(514.0));

        assert!(short.is_within(long));
        assert!(!long.is_within(short));
        assert!(long.is_within(Distance::NONE));
        assert!(!Distance::NONE.is_within(long));
        assert!((long.cells_beyond(short) - 4.0).abs() < 0.02);
        assert_eq!(Distance::NONE.short_cells(), f32::INFINITY);
    }
}
