//! Tells which house stands where and what it hides.

use std::sync::Arc;

use glam::{Vec2, Vec3};

use crate::arena::Arena;
use crate::city::{Area, CityMap};
use crate::grid::{CELL, Grid};
use crate::outlying::OutlyingHouses;

const NOTHING: u16 = 0;
/// The walls of the fortress. Everything between this and `NOTHING` is a house.
const FORTRESS: u16 = u16::MAX;
/// Lines are checked this often, in metres. Less than a cell, so that no house is missed.
const CHECK_STEP: f32 = 1.5;

#[derive(Clone)]
pub struct Skyline {
    /// Around the arena and every house that belongs to it: no sight line leaves it.
    grid: Grid,
    /// What stands on each cell: the number of the house plus one.
    owners: Vec<u16>,
    heights: Vec<f32>,
    /// The rest of the city, where the player may still point at a house.
    outlying: OutlyingHouses,
    fortress_height: f32,
    highest: f32,
}

impl Skyline {
    pub fn new(city: &Arc<CityMap>, arena: Arena) -> Self {
        let grid = grid_of_sight(city, arena);
        let mut owners = vec![NOTHING; grid.cell_count()];
        for wall in &city.walls {
            grid.for_cells_on_path(&wall.path, wall.width, |cell| owners[cell] = FORTRESS);
        }
        // More houses than numbers would only make the last ones transparent.
        for (owner, building) in (1..FORTRESS).zip(&city.buildings) {
            grid.for_cells_in_area(&building.footprint, |cell| owners[cell] = owner);
        }
        let heights: Vec<f32> = city.buildings.iter().map(|house| house.height).collect();
        Self {
            outlying: OutlyingHouses::new(city, &grid),
            grid,
            owners,
            fortress_height: highest(city.walls.iter().map(|wall| wall.height)),
            highest: highest(heights.iter().copied()),
            heights,
        }
    }

    /// Tells whether nothing stands between two points. The house number `own` does not count.
    pub fn is_clear(&self, from: Vec3, to: Vec3, own: usize) -> bool {
        let checks = (from.distance(to) / CHECK_STEP).ceil().max(1.0) as u32;
        (1..checks).all(|check| {
            let point = from.lerp(to, check as f32 / checks as f32);
            match self.owner(point.truncate()) {
                NOTHING => true,
                FORTRESS => self.fortress_height < point.z,
                owner => {
                    let house = usize::from(owner) - 1;
                    house == own || self.heights[house] < point.z
                }
            }
        })
    }

    /// The first house that a line meets on its way down from the sky.
    pub fn first_house(&self, start: Vec3, direction: Vec3) -> Option<usize> {
        let direction = direction.try_normalize().filter(|line| line.z < 0.0)?;
        let above_houses = ((start.z - self.highest) / -direction.z).max(0.0);
        let to_ground = start.z / -direction.z;
        let checks = ((to_ground - above_houses).max(0.0) / CHECK_STEP).ceil() as u32;
        (0..=checks).find_map(|check| {
            let way = (above_houses + check as f32 * CHECK_STEP).min(to_ground);
            let point = start + direction * way;
            self.house_at(point.truncate())
                .filter(|&house| self.heights[house] >= point.z)
        })
    }

    /// The house on this place of the map.
    pub fn house_at(&self, point: Vec2) -> Option<usize> {
        if self.grid.cell_at(point).is_none() {
            return self.outlying.house_at(point);
        }
        match self.owner(point) {
            NOTHING | FORTRESS => None,
            owner => Some(usize::from(owner) - 1),
        }
    }

    fn owner(&self, point: Vec2) -> u16 {
        self.grid
            .cell_at(point)
            .map_or(NOTHING, |cell| self.owners[cell])
    }
}

/// The square around the arena, widened where houses of the arena stick out of it.
fn grid_of_sight(city: &CityMap, arena: Arena) -> Grid {
    let houses = city.buildings.iter().map(|house| &house.footprint);
    let of_arena = houses.filter(|footprint| arena.contains(footprint.middle()));
    let (low, high) = of_arena
        .map(Area::bounds)
        .fold(arena.bounds(), |(low, high), (house_low, house_high)| {
            (low.min(house_low), high.max(house_high))
        });
    Grid::covering(city.size, low - CELL, high + CELL)
}

fn highest(heights: impl Iterator<Item = f32>) -> f32 {
    heights.fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::Building;
    use crate::city::tests_support::{block, empty_city};

    /// A low house in the west and a tall one in the east.
    fn skyline() -> Skyline {
        skyline_of(Arena::everywhere())
    }

    fn skyline_of(arena: Arena) -> Skyline {
        let house = |west: f32, height| Building {
            footprint: block(west, -10.0, west + 20.0, 10.0),
            height,
        };
        let city = CityMap {
            buildings: vec![house(-30.0, 5.0), house(10.0, 30.0)],
            ..empty_city(200.0)
        };
        Skyline::new(&Arc::new(city), arena)
    }

    #[test]
    fn houses_outside_the_arena_are_still_found() {
        // The tall house sticks out of this arena, the low one is far from it.
        let skyline = skyline_of(Arena {
            center: Vec2::new(15.0, 0.0),
            radius: 6.0,
        });

        assert_eq!(skyline.house_at(Vec2::new(-20.0, 0.0)), Some(0));
        assert_eq!(skyline.house_at(Vec2::new(29.0, 9.0)), Some(1));
        assert_eq!(skyline.house_at(Vec2::new(-60.0, 0.0)), None);
        assert_eq!(skyline.house_at(Vec2::new(500.0, 0.0)), None);
        let above_low_house = Vec3::new(-20.0, 0.0, 100.0);
        assert_eq!(
            skyline.first_house(above_low_house, Vec3::new(0.01, 0.0, -1.0)),
            Some(0)
        );
        let (from, to) = (Vec3::new(29.0, 0.0, 2.0), Vec3::new(31.0, 0.0, 1.0));
        assert!(skyline.is_clear(from, to, 0));
    }

    #[test]
    fn a_house_hides_what_is_behind_it_but_not_from_a_roof() {
        let skyline = skyline();
        let behind = Vec3::new(-40.0, 0.0, 1.0);

        assert!(!skyline.is_clear(Vec3::new(0.0, 0.0, 2.0), behind, 1));
        assert!(skyline.is_clear(Vec3::new(10.0, 0.0, 32.0), behind, 1));
        assert!(skyline.is_clear(Vec3::new(0.0, 20.0, 2.0), Vec3::new(-40.0, 20.0, 1.0), 1));
    }

    #[test]
    fn a_house_does_not_stop_its_own_soldiers() {
        let skyline = skyline();
        let (from, to) = (Vec3::new(-10.0, 0.0, 2.0), Vec3::new(-40.0, 0.0, 1.0));

        assert!(skyline.is_clear(from, to, 0));
        assert!(!skyline.is_clear(from, to, 1));
    }

    #[test]
    fn a_slanted_look_meets_the_tall_house_first() {
        let skyline = skyline();
        let start = Vec3::new(100.0, 0.0, 100.0);

        // This line ends on the ground behind the tall house.
        assert_eq!(
            skyline.first_house(start, Vec3::new(-1.0, 0.0, -1.0)),
            Some(1)
        );
        assert_eq!(skyline.first_house(start, Vec3::NEG_Z), None);
        assert_eq!(skyline.first_house(start, Vec3::Z), None);
        assert_eq!(skyline.house_at(Vec2::new(-20.0, 0.0)), Some(0));
    }
}
