//! Everyone in the city: residents walk around, run from zombies and hide in the safe zones,
//! zombies hunt them, soldiers shoot at zombies.

mod aftermath;
mod residents;
#[cfg(test)]
mod tests;
mod zombies;

use std::f32::consts::TAU;
use std::sync::Arc;

pub use aftermath::Aftermath;

use glam::{Vec2, Vec3};

use crate::barriers::{Barriers, Piece};
use crate::defences::{Defences, Edge};
use crate::ground::Ground;
use crate::hunt::Hunt;
use crate::neighbours::Neighbours;
use crate::person::{Goal, Health, Person};
use crate::places::{Place, Places};
use crate::random::Random;
use crate::refuge::Surroundings;
use crate::troops::{Army, BattleEvent, Troop, TroopKind};
use crate::walk_map::{WalkMap, Walker};

/// How often the world moves.
pub const STEPS_PER_SECOND: u32 = 20;

/// Time in the city runs this much faster than on the clock: real walking looks frozen from above.
const TIME_SPEED: f32 = 4.0;
/// Seconds of city time in one step. Only walking uses it.
const STEP_TIME: f32 = TIME_SPEED / STEPS_PER_SECOND as f32;
/// Seconds on the clock in one step. Weapons and walls use it.
const CLOCK_STEP: f32 = 1.0 / STEPS_PER_SECOND as f32;
/// Metres per second of city time.
const SLOWEST_WALK: f32 = 1.1;
const FASTEST_WALK: f32 = 1.8;
const SLOWEST_RUN: f32 = 2.4;
const FASTEST_RUN: f32 = 3.6;

/// People closer than this push each other away, in metres.
const PERSONAL_SPACE: f32 = 1.3;
/// Part of the overlap removed in one step. All of it at once would make a crowd tremble.
const PUSH: f32 = 0.35;
/// Smaller pushes are ignored, so that a standing crowd calms down.
const SMALLEST_PUSH: f32 = 0.04;
/// People on the same way keep up to this distance to its middle, in metres.
/// Otherwise all of them would walk in one line.
const LANE_SPREAD: f32 = 8.0;

const STEPS_BEFORE_OUTBREAK: u32 = 10 * STEPS_PER_SECOND;
const FIRST_INFECTED: usize = 5;
/// The outbreak never starts closer than this to a safe zone, in metres.
const OUTBREAK_DISTANCE: f32 = 150.0;
/// Seconds between a bite and its result.
const FASTEST_TURN: f32 = 5.0;
const SLOWEST_TURN: f32 = 10.0;
/// Finding ways takes the most time, so it runs beside the steps and does not start at every one.
/// Should it take longer than these steps, the crowd waits for it.
const STEPS_BETWEEN_SEARCHES: u32 = 5;
/// People whose place was taken by a wall step aside up to this far, in metres.
const STEP_ASIDE: f32 = 30.0;

/// How many people are in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    pub healthy: usize,
    pub bitten: usize,
    pub zombies: usize,
    pub dead: usize,
}

pub struct Crowd {
    ground: Arc<Ground>,
    /// With the walls of the player. Shared with the search for ways while it runs.
    map: Arc<WalkMap>,
    barriers: Barriers,
    surroundings: Surroundings,
    army: Army,
    /// Walls of the safe zones, where the outbreak must not start.
    zone_edges: Vec<Edge>,
    places: Places,
    rooms: Vec<Place>,
    people: Vec<Person>,
    neighbours: Neighbours,
    healthy: Neighbours,
    hunt: Hunt,
    /// What has happened since somebody asked last time.
    events: Vec<BattleEvent>,
    /// Steps until the first people fall ill. `None` when it has happened.
    outbreak_in: Option<u32>,
    /// In how many places they do.
    outbreaks: usize,
    steps: u32,
    random: Random,
}

impl Crowd {
    /// Builds the defences and puts residents to their places. The same seed gives the same
    /// outbreak.
    pub fn new(ground: Arc<Ground>, residents: &[Vec3], defences: &Defences, seed: u64) -> Self {
        let mut map = ground.map().clone();
        let barriers = Barriers::new(&mut map, defences);
        let surroundings = Surroundings::new(&map, defences);
        let mut crowd = Self {
            places: ground.places(&map),
            rooms: surroundings.rooms(&map),
            // After the searches for places, so that it can take over the memory they used.
            hunt: Hunt::new(&map, ground.city().size),
            map: Arc::new(map),
            barriers,
            surroundings,
            army: Army::default(),
            zone_edges: defences.zone_edges().collect(),
            people: Vec::new(),
            neighbours: Neighbours::new(PERSONAL_SPACE),
            healthy: Neighbours::new(zombies::ATTACK_REACH),
            events: Vec::new(),
            outbreak_in: Some(STEPS_BEFORE_OUTBREAK),
            outbreaks: 1,
            steps: 0,
            random: Random::new(seed),
            ground,
        };
        for &(kind, house) in &defences.troops {
            crowd.deploy(kind, house);
        }
        crowd.army.keep_supplies(&defences.wear.troops);
        for &place in residents {
            crowd.add_resident(place);
        }
        crowd
    }

    /// The outbreak starts in this many places instead of one.
    pub fn with_outbreaks(mut self, places: usize) -> Self {
        self.outbreaks = places;
        self
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn troops(&self) -> &[Troop] {
        self.army.troops()
    }

    /// Walls and gates of the player, broken ones too.
    pub fn barriers(&self) -> &[Piece] {
        self.barriers.pieces()
    }

    /// Everything that has happened since the last call.
    pub fn take_events(&mut self) -> Vec<BattleEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn census(&self) -> Census {
        let mut census = Census::default();
        for person in &self.people {
            *match person.health {
                Health::Healthy => &mut census.healthy,
                Health::Bitten => &mut census.bitten,
                Health::Zombie => &mut census.zombies,
                Health::Dead => &mut census.dead,
            } += 1;
        }
        census
    }

    /// Tells whether the outbreak has ended: nobody is infected, or nobody is left to infect.
    pub fn is_over(&self) -> bool {
        let census = self.census();
        self.outbreak_in.is_none() && (census.bitten + census.zombies == 0 || census.healthy == 0)
    }

    /// Puts soldiers into a house. `false` when the house is too small or taken.
    pub fn deploy(&mut self, kind: TroopKind, house: usize) -> bool {
        Troop::new(&self.ground, kind, house).is_some_and(|troop| self.army.deploy(troop))
    }

    /// Moves everyone by one step.
    pub fn step(&mut self) {
        self.spread_infection();
        self.look_around();
        for index in 0..self.people.len() {
            if self.people[index].health != Health::Dead {
                self.move_person(index);
            }
        }
        self.fight();
        self.steps = self.steps.wrapping_add(1);
    }

    fn add_resident(&mut self, place: Vec3) {
        let Some(cell) = self
            .map
            .nearest_open_cell(place.truncate(), STEP_ASIDE)
            .filter(|_| {
                self.map
                    .cell_for(Walker::Healthy, place.truncate())
                    .is_none()
            })
            .or_else(|| self.map.open_cell_at(place.truncate()))
        else {
            return;
        };
        let has_to_step_aside = self.map.grid().cell_at(place.truncate()) != Some(cell);
        let point = if has_to_step_aside {
            self.map.grid().center(cell)
        } else {
            place.truncate()
        };
        let random = &mut self.random;
        self.people.push(Person {
            position: point.extend(self.map.height(cell)),
            health: Health::Healthy,
            turns_in: 0,
            fear: 0,
            flight: Vec2::ZERO,
            walking_speed: random.between(SLOWEST_WALK, FASTEST_WALK) * STEP_TIME,
            running_speed: random.between(SLOWEST_RUN, FASTEST_RUN) * STEP_TIME,
            lane: Vec2::from_angle(random.between(0.0, TAU)) * random.between(0.0, LANE_SPREAD),
            home: nearest_place(&self.places.near, point, cell),
            goal: Goal::None,
            stop: 0.0,
        });
        self.choose_goal(self.people.len() - 1);
    }

    fn spread_infection(&mut self) {
        for person in &mut self.people {
            person.sicken();
        }
        if let Some(steps) = self.outbreak_in {
            self.outbreak_in = steps.checked_sub(1);
            if self.outbreak_in.is_none() {
                for _ in 0..self.outbreaks {
                    self.start_outbreak();
                }
            }
        }
    }

    /// Infects a random person far from the zones and the nearest others. Nobody in a gate is
    /// chosen: a zombie there could not get out.
    fn start_outbreak(&mut self) {
        let Some(center) = self.outbreak_place() else {
            return;
        };
        let distance = |index: usize| self.people[index].ground().distance_squared(center);
        let mut nearest: Vec<usize> = (0..self.people.len())
            .filter(|&index| self.may_fall_ill(&self.people[index]))
            .collect();
        nearest.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)));
        for &index in nearest.iter().take(FIRST_INFECTED) {
            self.bite(index);
        }
    }

    /// If everyone is close to a zone, the farthest person falls ill.
    fn outbreak_place(&mut self) -> Option<Vec2> {
        let distances: Vec<(Vec2, f32)> = self
            .people
            .iter()
            .filter(|person| self.may_fall_ill(person))
            .map(|person| (person.ground(), self.distance_from_zones(person.ground())))
            .collect();
        let far: Vec<Vec2> = distances
            .iter()
            .filter(|(_, distance)| *distance >= OUTBREAK_DISTANCE)
            .map(|&(place, _)| place)
            .collect();
        let farthest = distances.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        far.get(self.random.index(far.len()))
            .copied()
            .or(farthest.map(|&(place, _)| place))
    }

    fn may_fall_ill(&self, person: &Person) -> bool {
        let cell = self.map.cell_for(Walker::Infected, person.ground());
        person.health == Health::Healthy && cell.is_some()
    }

    /// Metres to the nearest zone, zero inside. Infinite in a city without zones.
    fn distance_from_zones(&self, place: Vec2) -> f32 {
        let is_inside = self
            .map
            .grid()
            .cell_at(place)
            .is_some_and(|cell| self.surroundings.is_inside(cell));
        if is_inside {
            return 0.0;
        }
        let distances = self.zone_edges.iter().map(|edge| edge.distance(place));
        distances.fold(f32::INFINITY, f32::min)
    }

    fn bite(&mut self, index: usize) {
        let seconds = self.random.between(FASTEST_TURN, SLOWEST_TURN);
        self.people[index].bite((seconds * STEPS_PER_SECOND as f32) as u32);
    }

    fn look_around(&mut self) {
        let people = self.people.iter().enumerate();
        self.neighbours.update(
            people
                .clone()
                .filter(|(_, person)| person.health != Health::Dead)
                .map(|(index, person)| (index, person.ground())),
        );
        self.healthy.update(
            people
                .filter(|(_, person)| person.health == Health::Healthy)
                .map(|(index, person)| (index, person.ground())),
        );
        let grid = self.map.grid();
        let doorsteps = self.army.troops().iter().flat_map(Troop::doorstep);
        let soldiers = doorsteps.map(|&cell| grid.center(cell));
        self.hunt
            .look_around(&self.map, &self.people, soldiers.clone());
        if self.steps.is_multiple_of(STEPS_BETWEEN_SEARCHES) {
            self.hunt.find_ways(&self.map, &self.people, soldiers);
        }
    }

    fn move_person(&mut self, index: usize) {
        let push = self.push(index);
        let own_step = match self.people[index].health {
            Health::Zombie => self.hunting_step(index),
            Health::Healthy | Health::Bitten | Health::Dead => self.resident_step(index),
        };
        let person = &mut self.people[index];
        let walker = person.walker();
        person.position = shifted(&self.map, walker, person.position, own_step + push);
    }

    /// Soldiers shoot, and the houses that zombies have taken fall silent.
    fn fight(&mut self) {
        let events = self.army.fight(
            CLOCK_STEP,
            &mut self.people,
            self.ground.skyline(),
            &mut self.random,
        );
        self.events.extend(events);
        self.army.bury();
    }

    /// Keeps people from standing on each other.
    fn push(&self, index: usize) -> Vec2 {
        let position = self.people[index].ground();
        let mut push = Vec2::ZERO;
        self.neighbours
            .for_each_near(position, |other, other_position| {
                if other != index {
                    let away = position - other_position;
                    let overlap = PERSONAL_SPACE - away.length();
                    push += away.try_normalize().unwrap_or(own_direction(index)) * overlap;
                }
            });
        let push = (push * PUSH).clamp_length_max(PERSONAL_SPACE / 2.0);
        if push.length() < SMALLEST_PUSH {
            Vec2::ZERO
        } else {
            push
        }
    }
}

fn nearest_place(places: &[Place], point: Vec2, cell: usize) -> Option<usize> {
    let distance = |place: usize| places[place].center.distance_squared(point);
    (0..places.len())
        .filter(|&place| places[place].way.direction(cell).is_some())
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
}

/// Moves along each axis separately: whoever meets a wall slides along it and never enters it.
fn shifted(map: &WalkMap, walker: Walker, position: Vec3, shift: Vec2) -> Vec3 {
    let mut end = position;
    for step in [Vec2::new(shift.x, 0.0), Vec2::new(0.0, shift.y)] {
        let next = end.truncate() + step;
        if let Some(cell) = map.cell_for(walker, next) {
            end = next.extend(map.height(cell));
        }
    }
    end
}

/// Two people at one point need different directions to part.
fn own_direction(index: usize) -> Vec2 {
    Vec2::from_angle(index as f32)
}
