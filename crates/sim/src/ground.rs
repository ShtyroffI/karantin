//! The city where a game takes place, before anybody has built or walked there.

use std::sync::Arc;

use glam::{Vec2, Vec3};

use crate::arena::Arena;
use crate::city::{Building, CityMap};
use crate::defences::Edge;
use crate::homes::Homes;
use crate::places::Places;
use crate::random::Random;
use crate::skyline::Skyline;
use crate::survey::count_arena_cells;
use crate::walk_map::WalkMap;

/// Tries to find a free doorstep for each person.
const DOORSTEP_TRIES: usize = 20;

/// Never changes, so many games and threads may share it.
pub struct Ground {
    city: Arc<CityMap>,
    arena: Arena,
    map: WalkMap,
    skyline: Skyline,
    /// Counted once: coverage is a part of them.
    arena_cell_count: u32,
}

impl Ground {
    pub fn new(city: Arc<CityMap>, arena: Arena) -> Self {
        let map = WalkMap::new(&city, arena);
        Self {
            arena_cell_count: count_arena_cells(arena, map.grid()),
            map,
            skyline: Skyline::new(&city, arena),
            city,
            arena,
        }
    }

    pub fn arena(&self) -> Arena {
        self.arena
    }

    pub(crate) fn arena_cell_count(&self) -> u32 {
        self.arena_cell_count
    }

    pub fn city(&self) -> &CityMap {
        &self.city
    }

    pub(crate) fn map(&self) -> &WalkMap {
        &self.map
    }

    pub fn skyline(&self) -> &Skyline {
        &self.skyline
    }

    pub fn house(&self, number: usize) -> Option<&Building> {
        self.city.buildings.get(number)
    }

    /// Metres of an edge that need a wall: houses and water stop everybody by themselves.
    pub fn wall_length(&self, edge: Edge) -> f32 {
        self.map.open_length(edge.start, edge.end)
    }

    /// Tells whether people can stand here.
    pub fn is_open(&self, point: Vec2) -> bool {
        self.map.open_cell_at(point).is_some()
    }

    /// Chooses where up to `count` people start. The same seed gives the same places.
    pub fn settle(&self, count: usize, seed: u64) -> Vec<Vec3> {
        let homes = Homes::new(&self.city, self.arena);
        let mut random = Random::new(seed);
        let mut doorstep = || {
            (0..DOORSTEP_TRIES).find_map(|_| {
                let point = homes.random_doorstep(&mut random)?;
                let cell = self.map.open_cell_at(point)?;
                Some(point.extend(self.map.height(cell)))
            })
        };
        (0..count).filter_map(|_| doorstep()).collect()
    }

    /// The places residents walk to. `map` has the walls of the player.
    pub(crate) fn places(&self, map: &WalkMap) -> Places {
        Places::new(&self.city, self.arena, map)
    }
}
