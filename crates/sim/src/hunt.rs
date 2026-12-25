//! Shows zombies the way to people, and people the way out.

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::{mem, panic};

use glam::Vec2;

use crate::person::{Health, Person};
use crate::sight::Sight;
use crate::walk_map::{WalkMap, Walker};
use crate::wave::Wave;

/// How far people and zombies notice each other in a straight line, even behind a house.
const SIGHT: f32 = 60.0;
/// Those who see each other but have to walk farther than this, for example around a bay,
/// are no danger to each other. In metres.
const HUNT_REACH: f32 = 100.0;

/// Zombies always know the way to the nearest survivor, however far. That way may cross the
/// whole map, so it is found over many steps, this many cells in each. In the largest arena that
/// takes under three seconds. A walking survivor is still in sight of the old place by then, and
/// a horde that has come there does not have to wait.
const SCENT_CELLS_PER_STEP: usize = 32_000;

pub struct Hunt {
    sees_zombie: Sight,
    sees_people: Sight,
    /// The ways that everybody follows now.
    known: Box<Ways>,
    /// Missing only while `find_ways` runs.
    next: Option<Next>,
    scent: Scent,
}

/// The ways for those who see each other.
struct Ways {
    /// Runs from the zombies.
    danger: Wave,
    escape: Wave,
    /// Runs from the healthy people.
    prey: Wave,
}

/// The search for the ways that will be known next, or the memory for it.
enum Next {
    Idle(Box<Ways>),
    Running(JoinHandle<Box<Ways>>),
}

/// The ways to all healthy people at once.
struct Scent {
    /// Old ways stay good while the new ones are being found.
    known: Wave,
    growing: Wave,
}

impl Hunt {
    pub fn new(map: &WalkMap, map_size: Vec2) -> Self {
        Self {
            sees_zombie: Sight::new(map_size, SIGHT),
            sees_people: Sight::new(map_size, SIGHT),
            known: Box::new(Ways::new(map)),
            next: Some(Next::Idle(Box::new(Ways::new(map)))),
            scent: Scent {
                known: Wave::new(map),
                growing: Wave::new(map),
            },
        }
    }

    /// Notices where everyone is and takes the search for far survivors a step further, in a
    /// thread of its own. All of it is quick enough to be done at every step.
    /// Zombies hunt soldiers just like residents: `soldiers` are the places beside their houses.
    pub fn look_around(
        &mut self,
        map: &WalkMap,
        people: &[Person],
        soldiers: impl Iterator<Item = Vec2>,
    ) {
        let has_zombies = places_of(Health::Zombie, people).next().is_some();
        thread::scope(|scope| {
            if has_zombies {
                scope.spawn(|| self.scent.follow(map, people));
            }
            scope.spawn(|| self.sees_zombie.update(places_of(Health::Zombie, people)));
            self.sees_people
                .update(places_of(Health::Healthy, people).chain(soldiers));
        });
    }

    /// Makes the ways of the last search known and starts a new one from where everyone is now.
    /// The search is slow, so it runs beside the steps. Its ways are taken at the next call, not
    /// when they are ready: the same city must always behave the same.
    pub fn find_ways(
        &mut self,
        map: &Arc<WalkMap>,
        people: &[Person],
        soldiers: impl Iterator<Item = Vec2>,
    ) {
        let mut ways = match self.next.take().expect("put back below") {
            Next::Idle(ways) => ways,
            Next::Running(search) => {
                let found = search
                    .join()
                    .unwrap_or_else(|panic| panic::resume_unwind(panic));
                mem::replace(&mut self.known, found)
            }
        };
        // Only those who see somebody matter, so waves stay small in a calm city
        // as well as in a lost one.
        let hunters: Vec<usize> = places_of(Health::Zombie, people)
            .filter(|&point| self.sees_people.covers(point))
            .filter_map(|point| map.open_cell_at(point))
            .collect();
        let hunted: Vec<usize> = places_of(Health::Healthy, people)
            .chain(soldiers)
            .filter(|&point| self.sees_zombie.covers(point))
            .filter_map(|point| map.open_cell_at(point))
            .collect();
        let map = Arc::clone(map);
        self.next = Some(Next::Running(thread::spawn(move || {
            ways.find(&map, &hunters, &hunted);
            ways
        })));
    }

    pub fn sees_people(&self, position: Vec2) -> bool {
        self.sees_people.covers(position)
    }

    /// Tells whether somebody at `position`, which lies in `cell`, sees a zombie that can come.
    pub fn is_dangerous(&self, position: Vec2, cell: usize) -> bool {
        self.sees_zombie.covers(position) && self.known.danger.distance(cell).is_some()
    }

    pub fn way_to_zombie(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.known.danger.direction(map, cell)
    }

    /// `None` when there is nowhere to run.
    pub fn way_out(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.known.escape.direction(map, cell)
    }

    pub fn way_to_people(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.known.prey.direction(map, cell)
    }

    /// The way to the nearest survivor of the whole city.
    pub fn way_to_survivors(&self, map: &WalkMap, cell: usize) -> Option<Vec2> {
        self.scent.known.direction(map, cell)
    }
}

impl Ways {
    fn new(map: &WalkMap) -> Self {
        Self {
            danger: Wave::new(map),
            escape: Wave::new(map),
            prey: Wave::new(map),
        }
    }

    /// Forgets the old ways and finds those from the cells of the zombies and of their prey.
    fn find(&mut self, map: &WalkMap, hunters: &[usize], hunted: &[usize]) {
        thread::scope(|scope| {
            scope.spawn(|| {
                let cells = hunters.iter().copied();
                self.danger.spread(map, Walker::Infected, cells, HUNT_REACH);
                self.escape.spread_away_from(map, &self.danger);
            });
            let cells = hunted.iter().copied();
            self.prey.spread(map, Walker::Breaker, cells, HUNT_REACH);
        });
    }
}

impl Scent {
    /// Brings the ways to far survivors a little closer to the truth. They are ready soon after
    /// all the infected have one: a search over the whole map takes so long that a horde would
    /// gather where its prey was before, wait there and rush on.
    fn follow(&mut self, map: &WalkMap, people: &[Person]) {
        // Asked before the wave goes on, so that it also covers the cells around the last of them.
        let is_enough = people
            .iter()
            .filter(|person| matches!(person.health, Health::Zombie | Health::Bitten))
            .filter_map(|person| map.open_cell_at(person.ground()))
            .all(|cell| self.growing.has_come_to(cell));
        let is_done = self
            .growing
            .continue_far(map, Walker::Breaker, SCENT_CELLS_PER_STEP);
        if is_done || is_enough {
            std::mem::swap(&mut self.known, &mut self.growing);
            let survivors = places_of(Health::Healthy, people);
            let cells = survivors.filter_map(|point| map.open_cell_at(point));
            self.growing.start_far(cells);
        }
    }
}

fn places_of(health: Health, people: &[Person]) -> impl Iterator<Item = Vec2> {
    let with_health = people.iter().filter(move |person| person.health == health);
    with_health.map(Person::ground)
}
