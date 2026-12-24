//! Chooses the places people walk to: parks and large buildings all over the map.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use glam::Vec2;

use crate::city::{Area, CityMap};
use crate::flow_field::{FlowField, WayFinder};
use crate::walk_map::WalkMap;

/// Places of one kind stand apart, so that every part of the city gets its own. In metres.
const GAP_BETWEEN_NEAR: f32 = 170.0;
const GAP_BETWEEN_FAR: f32 = 900.0;
/// Walking distance from which people come to a near place, in metres.
const NEAR_REACH: f32 = 600.0;
/// Every thread needs memory for the whole map, so there are not too many of them.
const SEARCH_THREADS: usize = 4;
/// How far the entrance may be from the middle of a building.
const ENTRANCE_REACH: f32 = 150.0;

/// A place shared by many people, with the way to it from everywhere.
pub struct Place {
    pub center: Vec2,
    pub way: FlowField,
}

impl Place {
    pub fn new(map: &WalkMap, finder: &mut WayFinder, cell: usize, reach: f32) -> Self {
        Self {
            center: map.grid().center(cell),
            way: finder.find(cell, reach),
        }
    }
}

pub struct Places {
    /// Hundreds of places for short walks, known only in their neighbourhood.
    pub near: Vec<Place>,
    /// A few places known in the whole city.
    pub far: Vec<Place>,
}

impl Places {
    pub fn new(city: &CityMap, map: &WalkMap) -> Self {
        let choose = |gap, reach| {
            let cells = popular_cells(city, map, gap).into_iter();
            cells.map(move |cell| Destination { cell, reach })
        };
        // Far places take the longest, so they go first and do not keep the others waiting.
        let mut destinations: Vec<Destination> = choose(GAP_BETWEEN_FAR, f32::INFINITY).collect();
        let far_count = destinations.len();
        destinations.extend(choose(GAP_BETWEEN_NEAR, NEAR_REACH));

        let mut far = find_places(map, &destinations);
        let near = far.split_off(far_count);
        Self { near, far }
    }
}

struct Destination {
    cell: usize,
    reach: f32,
}

/// This takes a moment, so several processor cores share the work. The order stays the same.
fn find_places(map: &WalkMap, destinations: &[Destination]) -> Vec<Place> {
    let next_index = AtomicUsize::new(0);
    let work = || {
        let mut finder = WayFinder::new(map);
        let mut found = Vec::new();
        loop {
            let index = next_index.fetch_add(1, Ordering::Relaxed);
            let Some(destination) = destinations.get(index) else {
                return found;
            };
            found.push((
                index,
                Place::new(map, &mut finder, destination.cell, destination.reach),
            ));
        }
    };
    let mut places: Vec<(usize, Place)> = thread::scope(|scope| {
        let threads: Vec<_> = (0..SEARCH_THREADS).map(|_| scope.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|thread| thread.join().expect("path finding does not panic"))
            .collect()
    });
    places.sort_by_key(|&(index, _)| index);
    places.into_iter().map(|(_, place)| place).collect()
}

fn popular_cells(city: &CityMap, map: &WalkMap, smallest_gap: f32) -> Vec<usize> {
    let buildings = city.buildings.iter().map(|building| &building.footprint);
    let mut areas: Vec<&Area> = buildings.chain(&city.greenery).collect();
    areas.sort_by(|a, b| b.surface().total_cmp(&a.surface()));

    let mut chosen: Vec<usize> = Vec::new();
    for area in areas {
        let Some(cell) = map.nearest_open_cell(middle(area), ENTRANCE_REACH) else {
            continue;
        };
        let center = |cell: usize| map.grid().center(cell);
        let is_apart = |&other: &usize| center(other).distance(center(cell)) >= smallest_gap;
        if chosen.iter().all(is_apart) {
            chosen.push(cell);
        }
    }
    chosen
}

fn middle(area: &Area) -> Vec2 {
    let outline = area.outline();
    outline.iter().sum::<Vec2>() / outline.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::Building;
    use crate::city::tests_support::{block, empty_city};

    #[test]
    fn places_are_large_apart_and_reachable() {
        let building = |footprint| Building {
            footprint,
            height: 10.0,
        };
        let city = CityMap {
            buildings: vec![
                building(block(-600.0, 0.0, -500.0, 100.0)),
                building(block(-480.0, 0.0, -460.0, 20.0)),
            ],
            greenery: vec![block(300.0, 0.0, 500.0, 200.0)],
            ..empty_city(1400.0)
        };
        let map = WalkMap::new(&city);
        let places = Places::new(&city, &map).near;

        assert_eq!(
            places.len(),
            2,
            "the small house is too close to the large one"
        );
        assert!(places[0].center.distance(Vec2::new(400.0, 100.0)) < 3.0);
        assert!(places[1].center.distance(Vec2::new(-550.0, 50.0)) < 55.0);
        for place in &places {
            assert!(map.open_cell_at(place.center).is_some());
            let beside = map.open_cell_at(place.center - Vec2::X * 100.0).unwrap();
            assert!(place.way.direction(beside).is_some());
        }
    }

    #[test]
    fn an_empty_city_has_no_places() {
        let city = empty_city(100.0);
        let places = Places::new(&city, &WalkMap::new(&city));

        assert!(places.near.is_empty() && places.far.is_empty());
    }
}
