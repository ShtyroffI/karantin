//! How residents walk, run from zombies and hide in the safe zones.

use glam::Vec2;

use super::{Crowd, STEPS_PER_SECOND};
use crate::flow_field::FlowField;
use crate::grid::CELL;
use crate::person::{Goal, Health, Person};
use crate::places::Place;
use crate::random::Random;

/// People turn to the next place somewhere within this distance and not all at one point.
const PLACE_RADIUS: f32 = 60.0;
const ROOM_RADIUS: f32 = 35.0;
/// Even the narrowest goal is as wide as a cell, because the way ends at its edge.
const SMALLEST_STOP: f32 = CELL * 0.71;
/// Part of the walks that lead to another part of the city, often over a bridge.
const FAR_WALKS: f32 = 0.05;
/// Random places looked at before giving up. Most of them are too far away.
const PLACE_TRIES: usize = 40;
/// Cosine of the largest angle between the own lane and the common way, 60 degrees.
const SMALLEST_AGREEMENT: f32 = 0.5;
/// People keep running this long after the last zombie is out of sight.
const STEPS_OF_FEAR: u32 = 4 * STEPS_PER_SECOND;

impl Crowd {
    pub(super) fn resident_step(&mut self, index: usize) -> Vec2 {
        let position = self.people[index].ground();
        let Some(cell) = self.map.open_cell_at(position) else {
            return Vec2::ZERO;
        };
        self.notice_the_zone(index, cell);
        if self.hunt.is_dangerous(position, cell) {
            self.people[index].fear = STEPS_OF_FEAR;
        }
        if self.people[index].fear == 0 {
            return self.walk(index) * self.people[index].walking_speed;
        }
        let direction = self.way_to_safety(index, cell);
        let person = &mut self.people[index];
        person.fear -= 1;
        person.flight = direction;
        direction * person.running_speed
    }

    /// Those who are near a zone go there, and those who have come in choose a place inside.
    fn notice_the_zone(&mut self, index: usize, cell: usize) {
        let is_inside = self.surroundings.is_inside(cell);
        let person = &self.people[index];
        let goal = person.goal;
        let is_guest = is_inside && person.health == Health::Healthy;
        if is_guest && !matches!(goal, Goal::Room(_)) {
            self.choose_goal(index);
        } else if !is_inside && goal != Goal::Zone && self.surroundings.hears(cell) {
            self.people[index].goal = Goal::Zone;
        }
    }

    /// The way to the zone, if it does not lead to the zombies. Otherwise just away from them.
    /// Those who have lost sight of the zombies or are surrounded keep running as before.
    fn way_to_safety(&self, index: usize, cell: usize) -> Vec2 {
        let person = &self.people[index];
        let away = self
            .hunt
            .way_to_zombie(&self.map, cell)
            .map_or(person.flight, |to_zombie| -to_zombie);
        let to_zone = (person.goal == Goal::Zone)
            .then(|| self.direction(person))
            .flatten();
        to_zone
            .filter(|way| way.dot(away) >= 0.0)
            .or_else(|| self.hunt.way_out(&self.map, cell))
            .unwrap_or(person.flight)
    }

    /// People walk to a random place, then home, then to another place. Zombies have no home.
    /// Inside a zone residents walk only from one of its places to another.
    pub(super) fn choose_goal(&mut self, index: usize) {
        let person = &self.people[index];
        let Some(here) = self.map.open_cell_at(person.ground()) else {
            return;
        };
        let is_guest = person.health == Health::Healthy && self.surroundings.is_inside(here);
        let room = is_guest.then(|| self.random_room(here)).flatten();
        let goal = room
            .or_else(|| self.random_far_walk())
            .or_else(|| self.way_home(index, here))
            .or_else(|| self.random_near_walk(here))
            .unwrap_or(Goal::None);
        let person = &mut self.people[index];
        person.goal = goal;
        // The root spreads people evenly over a circle.
        person.stop = self.random.fraction().sqrt();
    }

    fn random_room(&mut self, here: usize) -> Option<Goal> {
        let chosen = random_reachable(&self.rooms, here, &mut self.random);
        chosen.map(Goal::Room)
    }

    fn random_near_walk(&mut self, here: usize) -> Option<Goal> {
        let near = &self.places.near;
        // In a large city few of the places are near, and blind tries may miss all of them.
        let chosen = random_reachable(near, here, &mut self.random)
            .or_else(|| one_of_reachable(near, here, &mut self.random));
        chosen.map(Goal::Near)
    }

    fn random_far_walk(&mut self) -> Option<Goal> {
        let count = self.places.far.len();
        (count > 0 && self.random.fraction() < FAR_WALKS)
            .then(|| Goal::Far(self.random.index(count)))
    }

    fn way_home(&self, index: usize, here: usize) -> Option<Goal> {
        let person = &self.people[index];
        let is_reachable = |&home: &usize| self.places.near[home].way.direction(here).is_some();
        person
            .home
            .filter(|&home| person.goal != Goal::Near(home))
            .filter(is_reachable)
            .map(Goal::Near)
    }

    /// The direction to the goal.
    pub(super) fn walk(&mut self, index: usize) -> Vec2 {
        let person = &self.people[index];
        let direction = self.direction(person).filter(|_| !self.has_arrived(person));
        // Whoever has lost the way needs a new goal just like those who have arrived.
        if direction.is_none() {
            self.choose_goal(index);
        }
        direction.unwrap_or(Vec2::ZERO)
    }

    fn has_arrived(&self, person: &Person) -> bool {
        let is_at = |place: &Place, radius: f32| {
            let stop = (radius * person.stop).max(SMALLEST_STOP);
            place.center.distance(person.ground()) <= stop
        };
        match person.goal {
            Goal::None => true,
            Goal::Near(place) => is_at(&self.places.near[place], PLACE_RADIUS),
            Goal::Far(place) => is_at(&self.places.far[place], PLACE_RADIUS),
            Goal::Room(room) => is_at(&self.rooms[room], ROOM_RADIUS),
            // Those who come in choose a room at once.
            Goal::Zone => false,
        }
    }

    /// The ways to the goal.
    fn way(&self, goal: Goal) -> Option<&FlowField> {
        match goal {
            Goal::None => None,
            Goal::Near(place) => Some(&self.places.near[place].way),
            Goal::Far(place) => Some(&self.places.far[place].way),
            Goal::Room(room) => Some(&self.rooms[room].way),
            Goal::Zone => Some(self.surroundings.way_in()),
        }
    }

    /// Follows the way of the own lane, or the common way where the two differ much:
    /// between two opposite directions people would swing forever.
    fn direction(&self, person: &Person) -> Option<Vec2> {
        let way = self.way(person.goal)?;
        let position = person.ground();
        let direction_at = |point| way.direction(self.map.open_cell_at(point)?);
        let common = direction_at(position)?;
        let own = direction_at(position + person.lane)
            .filter(|own| own.dot(common) > SMALLEST_AGREEMENT)
            .filter(|own| {
                self.map
                    .cell_for(person.walker(), position + own * CELL)
                    .is_some()
            });
        Some(own.unwrap_or(common))
    }
}

/// Looks at every place.
fn one_of_reachable(places: &[Place], here: usize, random: &mut Random) -> Option<usize> {
    let reachable: Vec<usize> = (0..places.len())
        .filter(|&place| places[place].way.direction(here).is_some())
        .collect();
    reachable.get(random.index(reachable.len())).copied()
}

fn random_reachable(places: &[Place], here: usize, random: &mut Random) -> Option<usize> {
    (0..PLACE_TRIES.min(places.len()))
        .map(|_| random.index(places.len()))
        .find(|&place| places[place].way.direction(here).is_some())
}
