//! The safe zones as residents see them: who hears of them, the ways in and the places inside.

use crate::city::Area;
use crate::defences::{Defences, edges};
use crate::flow_field::{FlowField, WayFinder};
use crate::grid::CELL;
use crate::places::{Destination, Place, find_places};
use crate::walk_map::{WalkMap, Walker};

/// Those who are closer than this to a zone go there, in metres in a straight line.
const HEARING: f32 = 200.0;
/// Those who ran away up to this far come back, in metres of walking.
const RETURN_REACH: f32 = 800.0;
/// Places inside a zone stand apart, so that residents spread over all of it. In metres.
const GAP_BETWEEN_ROOMS: f32 = 70.0;
/// Only every such cell is tried as a place.
const ROOM_STEP: usize = 7;
/// Parts of the zones smaller than this, in square metres, get no place unless all others are
/// smaller still: every place costs a search for ways.
const SMALLEST_PART: f32 = 200.0;

/// Which part of the map belongs to the zones and which is near them.
pub struct Surroundings {
    is_inside: Vec<bool>,
    is_near: Vec<bool>,
    way_in: FlowField,
}

impl Surroundings {
    /// Expects the walls and gates to stand on the map already.
    pub fn new(map: &WalkMap, defences: &Defences) -> Self {
        let is_inside = cells_inside(map, &defences.zones);
        Self {
            is_near: cells_near(map, &defences.zones),
            way_in: way_in(map, &is_inside),
            is_inside,
        }
    }

    pub fn is_inside(&self, cell: usize) -> bool {
        self.is_inside[cell]
    }

    /// Tells whether residents on this cell go to a zone without being asked twice.
    pub fn hears(&self, cell: usize) -> bool {
        self.is_near[cell] && self.way_in.direction(cell).is_some()
    }

    /// Leads to the nearest zone. No directions inside a zone and where no way leads to one.
    pub fn way_in(&self) -> &FlowField {
        &self.way_in
    }

    /// Must be called when a wall has fallen: a hole is a way in too.
    pub fn find_way_in(&mut self, map: &WalkMap) {
        self.way_in = way_in(map, &self.is_inside);
    }

    /// Places all over the zones, with ways that never leave them.
    pub fn rooms(&self, map: &WalkMap) -> Vec<Place> {
        let parts = self.parts(map);
        let largest = parts.iter().map(Vec::len).max().unwrap_or(0);
        let smallest = largest.min((SMALLEST_PART / (CELL * CELL)) as usize);
        let rooms: Vec<Destination> = parts
            .iter()
            .filter(|part| part.len() >= smallest)
            .flat_map(|part| spread_out(map, part))
            .map(|cell| Destination {
                cell,
                reach: f32::INFINITY,
            })
            .collect();
        find_places(map, &rooms, |cell| self.is_inside(cell))
    }

    /// Cells of the zones split into those between which one can walk without leaving them.
    fn parts(&self, map: &WalkMap) -> Vec<Vec<usize>> {
        let is_free = |cell| self.is_inside(cell) && map.is_open_for(Walker::Infected, cell);
        let mut is_taken = vec![false; self.is_inside.len()];
        let mut parts = Vec::new();
        for first in self.cells() {
            if is_taken[first] || !is_free(first) {
                continue;
            }
            is_taken[first] = true;
            let mut part = vec![first];
            let mut reached = 0;
            while let Some(&cell) = part.get(reached) {
                reached += 1;
                for next in map.open_neighbours(cell) {
                    if is_free(next) && !is_taken[next] {
                        is_taken[next] = true;
                        part.push(next);
                    }
                }
            }
            part.sort_unstable();
            parts.push(part);
        }
        parts
    }

    fn cells(&self) -> impl Iterator<Item = usize> {
        (0..self.is_inside.len()).filter(|&cell| self.is_inside[cell])
    }
}

/// Cells of one part that stand apart from each other.
fn spread_out(map: &WalkMap, part: &[usize]) -> Vec<usize> {
    let center = |cell: usize| map.grid().center(cell);
    let mut chosen: Vec<usize> = Vec::new();
    for &cell in part.iter().step_by(ROOM_STEP) {
        let is_apart = |&other: &usize| center(other).distance(center(cell)) >= GAP_BETWEEN_ROOMS;
        if chosen.iter().all(is_apart) {
            chosen.push(cell);
        }
    }
    chosen
}

/// Cells of the zones where people can stand.
pub fn cells_inside(map: &WalkMap, zones: &[Area]) -> Vec<bool> {
    let mut is_inside = vec![false; map.grid().cell_count()];
    for zone in zones {
        map.grid().for_cells_in_area(zone, |cell| {
            is_inside[cell] = map.is_open(cell) && map.barrier(cell).is_none();
        });
    }
    is_inside
}

fn cells_near(map: &WalkMap, zones: &[Area]) -> Vec<bool> {
    let mut is_near = vec![false; map.grid().cell_count()];
    for edge in zones.iter().flat_map(|zone| edges(zone.outline())) {
        let path = [edge.start, edge.end];
        map.grid()
            .for_cells_on_path(&path, HEARING * 2.0, |cell| is_near[cell] = true);
    }
    is_near
}

fn way_in(map: &WalkMap, is_inside: &[bool]) -> FlowField {
    let is_at_the_edge =
        |&cell: &usize| is_inside[cell] && map.open_neighbours(cell).any(|next| !is_inside[next]);
    // Starting only from the edge keeps the wave short.
    let goals = (0..is_inside.len()).filter(is_at_the_edge);
    WayFinder::new(map, Walker::Healthy).find_within(goals, |cell, distance| {
        !is_inside[cell] && distance <= RETURN_REACH + CELL
    })
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;
    use crate::arena::Arena;
    use crate::barriers::Barriers;
    use crate::city::tests_support::{block, empty_city};

    fn surroundings(gates: Vec<Vec2>) -> (WalkMap, Barriers, Surroundings) {
        let mut map = WalkMap::new(&empty_city(1000.0), Arena::everywhere());
        let defences = Defences {
            zones: vec![block(-100.0, -100.0, 100.0, 100.0)],
            gates,
            ..Defences::default()
        };
        let barriers = Barriers::new(&mut map, &defences);
        let surroundings = Surroundings::new(&map, &defences);
        (map, barriers, surroundings)
    }

    fn cell(map: &WalkMap, x: f32, y: f32) -> usize {
        map.open_cell_at(Vec2::new(x, y)).unwrap()
    }

    #[test]
    fn only_those_nearby_hear_of_a_zone_and_all_ways_lead_to_the_gate() {
        let (map, _, zone) = surroundings(vec![Vec2::new(100.0, 0.0)]);
        let west = cell(&map, -150.0, 0.0);

        assert!(zone.is_inside(cell(&map, 0.0, 0.0)));
        assert!(!zone.is_inside(west));
        assert!(zone.hears(west));
        assert!(!zone.hears(cell(&map, -350.0, 0.0)));
        assert!(!zone.hears(cell(&map, 0.0, 0.0)));
        assert!(
            zone.way_in().direction(west).unwrap().y.abs() > 0.7,
            "around the wall"
        );
        assert!(zone.way_in().direction(cell(&map, 150.0, 0.0)).unwrap().x < -0.9);
    }

    #[test]
    fn a_zone_without_gates_is_closed_until_its_wall_falls() {
        let (map, mut barriers, mut zone) = surroundings(vec![]);
        let mut map = std::sync::Arc::new(map);
        let west = cell(&map, -150.0, 0.0);
        assert!(!zone.hears(west));

        let wall = map.grid().cell_at(Vec2::new(-100.0, 0.0)).unwrap();
        let piece = barriers.piece_at(wall).unwrap();
        barriers.hit(&mut map, piece, f32::INFINITY);
        zone.find_way_in(&map);
        assert!(zone.way_in().direction(west).unwrap().x > 0.9);
    }

    #[test]
    fn rooms_fill_the_zone_and_their_ways_stay_inside() {
        let (map, _, zone) = surroundings(vec![Vec2::new(100.0, 0.0)]);
        let rooms = zone.rooms(&map);

        assert!((4..=12).contains(&rooms.len()), "{}", rooms.len());
        for room in &rooms {
            assert!(zone.is_inside(map.open_cell_at(room.center).unwrap()));
            assert_eq!(room.way.direction(cell(&map, 150.0, 0.0)), None);
        }
    }

    #[test]
    fn zones_close_to_each_other_get_a_room_each() {
        let mut map = WalkMap::new(&empty_city(1000.0), Arena::everywhere());
        let defences = Defences {
            zones: vec![
                block(-30.0, -10.0, -10.0, 10.0),
                block(0.0, -10.0, 20.0, 10.0),
            ],
            ..Defences::default()
        };
        Barriers::new(&mut map, &defences);

        let rooms = Surroundings::new(&map, &defences).rooms(&map);

        let is_west: Vec<bool> = rooms.iter().map(|room| room.center.x < -5.0).collect();
        assert_eq!(is_west, [true, false]);
    }
}
