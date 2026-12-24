//! Shows zombies the way to people, and people the way out.

use std::thread;

use glam::Vec2;

use crate::person::{Health, Person};
use crate::sight::Sight;
use crate::walk_map::WalkMap;
use crate::wave::Wave;

/// How far people and zombies notice each other in a straight line, even behind a house.
const SIGHT: f32 = 60.0;
/// Those who see each other but have to walk farther than this, for example around a bay,
/// are no danger to each other. In metres.
const HUNT_REACH: f32 = 100.0;

pub struct Hunt {
    sees_zombie: Sight,
    sees_people: Sight,
    /// Runs from the zombies.
    danger: Wave,
    escape: Wave,
    /// Runs from the healthy people.
    prey: Wave,
}

impl Hunt {
    pub fn new(map: &WalkMap, map_size: Vec2) -> Self {
        Self {
            sees_zombie: Sight::new(map_size, SIGHT),
            sees_people: Sight::new(map_size, SIGHT),
            danger: Wave::new(map),
            escape: Wave::new(map),
            prey: Wave::new(map),
        }
    }

    /// Notices where everyone is. This is quick, so it is done at every step.
    pub fn look_around(&mut self, people: &[Person]) {
        self.sees_zombie.update(places_of(Health::Zombie, people));
        self.sees_people.update(places_of(Health::Healthy, people));
    }

    /// Finds the ways for everyone in sight of each other. This is slow, and old ways stay good
    /// for a moment, so it need not follow every look.
    pub fn find_ways(&mut self, map: &WalkMap, people: &[Person]) {
        if places_of(Health::Zombie, people).next().is_none() {
            return;
        }

        // Only those who see somebody matter, so waves stay small in a calm city
        // as well as in a lost one.
        let hunters =
            places_of(Health::Zombie, people).filter(|&point| self.sees_people.covers(point));
        let hunted =
            places_of(Health::Healthy, people).filter(|&point| self.sees_zombie.covers(point));
        thread::scope(|scope| {
            scope.spawn(|| {
                let cells = hunters.filter_map(|point| map.open_cell_at(point));
                self.danger.spread(map, cells, HUNT_REACH);
                self.escape.spread_away_from(map, &self.danger);
            });
            let cells = hunted.filter_map(|point| map.open_cell_at(point));
            self.prey.spread(map, cells, HUNT_REACH);
        });
    }

    pub fn sees_people(&self, position: Vec2) -> bool {
        self.sees_people.covers(position)
    }

    /// Tells whether somebody at `position`, which lies in `cell`, sees a zombie that can come.
    pub fn is_dangerous(&self, position: Vec2, cell: usize) -> bool {
        self.sees_zombie.covers(position) && self.danger.distance(cell).is_some()
    }

    pub fn way_to_zombie(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.danger.direction(map, cell)
    }

    /// `None` when there is nowhere to run.
    pub fn way_out(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.escape.direction(map, cell)
    }

    pub fn way_to_people(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.prey.direction(map, cell)
    }
}

fn places_of(health: Health, people: &[Person]) -> impl Iterator<Item = Vec2> {
    let with_health = people.iter().filter(move |person| person.health == health);
    with_health.map(Person::ground)
}
