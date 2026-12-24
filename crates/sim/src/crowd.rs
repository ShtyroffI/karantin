//! Everyone in the city: residents walk around, run from zombies and gather when called,
//! zombies hunt them.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::city::CityMap;
use crate::flow_field::{FlowField, WayFinder};
use crate::grid::CELL;
use crate::homes::Homes;
use crate::hunt::Hunt;
use crate::neighbours::Neighbours;
use crate::person::{Goal, Health, Person};
use crate::places::{Place, Places};
use crate::random::Random;
use crate::walk_map::WalkMap;

/// How often the world moves.
pub const STEPS_PER_SECOND: u32 = 20;

/// Time in the city runs this much faster than on the clock: real walking looks frozen from above.
const TIME_SPEED: f32 = 4.0;
const STEP_TIME: f32 = TIME_SPEED / STEPS_PER_SECOND as f32;
/// Metres per second of city time.
const SLOWEST_WALK: f32 = 1.1;
const FASTEST_WALK: f32 = 1.8;
const SLOWEST_RUN: f32 = 2.4;
const FASTEST_RUN: f32 = 3.6;
/// Zombies run like an average person and never get tired.
const ZOMBIE_RUN: f32 = 3.0;

/// People closer than this push each other away, in metres.
const PERSONAL_SPACE: f32 = 1.3;
/// Part of the overlap removed in one step. All of it at once would make a crowd tremble.
const PUSH: f32 = 0.35;
/// Smaller pushes are ignored, so that a standing crowd calms down.
const SMALLEST_PUSH: f32 = 0.04;

/// People turn to the next place somewhere within this distance and not all at one point.
const PLACE_RADIUS: f32 = 60.0;
/// Part of the walks that lead to another part of the city, often over a bridge.
const FAR_WALKS: f32 = 0.05;
/// People on the same way keep up to this distance to its middle, in metres.
/// Otherwise all of them would walk in one line.
const LANE_SPREAD: f32 = 8.0;
/// Cosine of the largest angle between the own lane and the common way, 60 degrees.
const SMALLEST_AGREEMENT: f32 = 0.5;
/// Random places looked at before giving up. Most of them are too far away.
const PLACE_TRIES: usize = 40;

/// People within this walking distance go to a call, in metres.
const CALL_REACH: f32 = 400.0;
/// Those who ran away up to this far come back to it.
const RETURN_REACH: f32 = 800.0;
/// Ground taken by one person in a gathered crowd, in square metres.
const GATHERED_SPACE: f32 = 1.6;
/// How far from open ground a call may be made, in metres.
const CALL_TOLERANCE: f32 = 60.0;

const STEPS_BEFORE_OUTBREAK: u32 = 10 * STEPS_PER_SECOND;
const FIRST_INFECTED: usize = 5;
/// Zombies reach this far, in metres. More than `PERSONAL_SPACE`, or a push would save people.
const BITE_REACH: f32 = 1.6;
/// Closer than this zombies run straight at people, in metres.
const ATTACK_REACH: f32 = 8.0;
/// Seconds between a bite and its result.
const FASTEST_TURN: f32 = 5.0;
const SLOWEST_TURN: f32 = 10.0;
/// People keep running this long after the last zombie is out of sight.
const STEPS_OF_FEAR: u32 = 4 * STEPS_PER_SECOND;
/// Finding ways takes the most time, so it is not done at every step.
const STEPS_BETWEEN_SEARCHES: u32 = 8;

/// Even the narrowest goal is as wide as a cell, because the way ends at its edge.
const SMALLEST_STOP: f32 = CELL * 0.71;

/// Tries to find a free doorstep for each person.
const DOORSTEP_TRIES: usize = 20;

/// How many people are in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    pub healthy: usize,
    pub bitten: usize,
    pub zombies: usize,
}

struct Call {
    place: Place,
    /// Known where the call is heard.
    hearing: FlowField,
    /// Enough for everyone who has come.
    radius: f32,
}

pub struct Crowd {
    map: WalkMap,
    places: Places,
    people: Vec<Person>,
    neighbours: Neighbours,
    healthy: Neighbours,
    hunt: Hunt,
    call: Option<Call>,
    /// Steps until the first people fall ill. `None` when it has happened.
    outbreak_in: Option<u32>,
    steps: u32,
    random: Random,
}

impl Crowd {
    /// Settles up to `count` people. The same seed gives the same crowd and the same outbreak.
    pub fn new(city: &CityMap, count: usize, seed: u64) -> Self {
        let map = WalkMap::new(city);
        let places = Places::new(city, &map);
        let mut crowd = Self {
            hunt: Hunt::new(&map, city.size),
            map,
            places,
            people: Vec::new(),
            neighbours: Neighbours::new(PERSONAL_SPACE),
            healthy: Neighbours::new(ATTACK_REACH),
            call: None,
            outbreak_in: Some(STEPS_BEFORE_OUTBREAK),
            steps: 0,
            random: Random::new(seed),
        };
        crowd.settle(&Homes::new(city), count);
        crowd
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn census(&self) -> Census {
        let mut census = Census::default();
        for person in &self.people {
            *match person.health {
                Health::Healthy => &mut census.healthy,
                Health::Bitten => &mut census.bitten,
                Health::Zombie => &mut census.zombies,
            } += 1;
        }
        census
    }

    /// Moves everyone by one step.
    pub fn step(&mut self) {
        self.spread_infection();
        self.look_around();
        self.make_room_at_the_call();
        for index in 0..self.people.len() {
            self.move_person(index);
        }
        self.steps = self.steps.wrapping_add(1);
    }

    /// Calls everyone nearby to a point, until there is another call. Nothing happens
    /// when nobody can stand there.
    pub fn call(&mut self, point: Vec2) {
        let Some(cell) = self.map.nearest_open_cell(point, CALL_TOLERANCE) else {
            return;
        };
        let mut finder = WayFinder::new(&self.map);
        self.call = Some(Call {
            place: Place::new(&self.map, &mut finder, cell, RETURN_REACH),
            hearing: finder.find(cell, CALL_REACH),
            radius: 0.0,
        });
        for index in 0..self.people.len() {
            if self.people[index].goal == Goal::Call {
                self.choose_goal(index);
            }
        }
    }

    fn settle(&mut self, homes: &Homes, count: usize) {
        for _ in 0..count {
            let doorstep = (0..DOORSTEP_TRIES).find_map(|_| {
                let point = homes.random_doorstep(&mut self.random)?;
                Some((point, self.map.open_cell_at(point)?))
            });
            if let Some((point, cell)) = doorstep {
                let random = &mut self.random;
                self.people.push(Person {
                    position: point.extend(self.map.height(cell)),
                    health: Health::Healthy,
                    turns_in: 0,
                    fear: 0,
                    flight: Vec2::ZERO,
                    walking_speed: random.between(SLOWEST_WALK, FASTEST_WALK) * STEP_TIME,
                    running_speed: random.between(SLOWEST_RUN, FASTEST_RUN) * STEP_TIME,
                    lane: Vec2::from_angle(random.between(0.0, TAU))
                        * random.between(0.0, LANE_SPREAD),
                    home: nearest_place(&self.places.near, point, cell),
                    goal: Goal::None,
                    stop: 0.0,
                });
                self.choose_goal(self.people.len() - 1);
            }
        }
    }

    fn spread_infection(&mut self) {
        for person in &mut self.people {
            person.sicken();
        }
        if let Some(steps) = self.outbreak_in {
            self.outbreak_in = steps.checked_sub(1);
            if self.outbreak_in.is_none() {
                self.start_outbreak();
            }
        }
    }

    /// Infects a random person and the nearest others.
    fn start_outbreak(&mut self) {
        let first = self.random.index(self.people.len());
        let Some(center) = self.people.get(first).map(Person::ground) else {
            return;
        };
        let distance = |index: usize| self.people[index].ground().distance_squared(center);
        let mut nearest: Vec<usize> = (0..self.people.len()).collect();
        nearest.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)));
        for &index in nearest.iter().take(FIRST_INFECTED) {
            self.bite(index);
        }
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
                .map(|(index, person)| (index, person.ground())),
        );
        self.healthy.update(
            people
                .filter(|(_, person)| person.health == Health::Healthy)
                .map(|(index, person)| (index, person.ground())),
        );
        self.hunt.look_around(&self.people);
        if self.steps.is_multiple_of(STEPS_BETWEEN_SEARCHES) {
            self.hunt.find_ways(&self.map, &self.people);
        }
    }

    fn make_room_at_the_call(&mut self) {
        if let Some(call) = &mut self.call {
            let is_called = |person: &&Person| person.goal == Goal::Call;
            let called = self.people.iter().filter(is_called).count();
            call.radius = (called as f32 * GATHERED_SPACE / PI).sqrt();
        }
    }

    fn move_person(&mut self, index: usize) {
        let push = self.push(index);
        let own_step = match self.people[index].health {
            Health::Zombie => self.hunting_step(index),
            Health::Healthy | Health::Bitten => self.resident_step(index),
        };
        let person = &mut self.people[index];
        person.position = shifted(&self.map, person.position, own_step + push);
    }

    /// Runs to the people in sight and bites them. Without them wanders like a resident.
    fn hunting_step(&mut self, index: usize) -> Vec2 {
        const RUN: f32 = ZOMBIE_RUN * STEP_TIME;
        let position = self.people[index].ground();
        if self.hunt.sees_people(position) {
            if let Some(victim) = self.nearest_healthy(position) {
                let to_victim = self.people[victim].ground() - position;
                if to_victim.length() <= BITE_REACH {
                    self.bite(victim);
                }
                return to_victim.clamp_length_max(RUN);
            }
            let way = |cell| self.hunt.way_to_people(&self.map, cell);
            if let Some(direction) = self.map.open_cell_at(position).and_then(way) {
                return direction * RUN;
            }
        }
        self.walk(index) * self.people[index].walking_speed
    }

    /// Only those to whom a zombie can run straight.
    fn nearest_healthy(&self, position: Vec2) -> Option<usize> {
        let mut nearest = None;
        let mut smallest_distance = f32::INFINITY;
        self.healthy.for_each_near(position, |index, _| {
            let person = &self.people[index];
            let distance = person.ground().distance(position);
            // Another zombie may have been faster in this step.
            if person.health == Health::Healthy
                && distance < smallest_distance
                && self.map.is_way_open(position, person.ground())
            {
                nearest = Some(index);
                smallest_distance = distance;
            }
        });
        nearest
    }

    fn resident_step(&mut self, index: usize) -> Vec2 {
        let position = self.people[index].ground();
        let Some(cell) = self.map.open_cell_at(position) else {
            return Vec2::ZERO;
        };
        self.listen_to_the_call(index, cell);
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

    fn listen_to_the_call(&mut self, index: usize, cell: usize) {
        let is_heard = |call: &Call| call.hearing.direction(cell).is_some();
        let person = &mut self.people[index];
        if person.goal != Goal::Call && self.call.as_ref().is_some_and(is_heard) {
            person.goal = Goal::Call;
            person.stop = random_stop(&mut self.random);
        }
    }

    /// The way to the call, if it does not lead to the zombies. Otherwise just away from them.
    /// Those who have lost sight of the zombies or are surrounded keep running as before.
    fn way_to_safety(&self, index: usize, cell: usize) -> Vec2 {
        let person = &self.people[index];
        let away = self
            .hunt
            .way_to_zombie(&self.map, cell)
            .map_or(person.flight, |to_zombie| -to_zombie);
        let to_call = (person.goal == Goal::Call && !self.has_arrived(person))
            .then(|| self.direction(person))
            .flatten();
        to_call
            .filter(|way| way.dot(away) >= 0.0)
            .or_else(|| self.hunt.way_out(&self.map, cell))
            .unwrap_or(person.flight)
    }

    /// People walk to a random place, then home, then to another place. Zombies have no home.
    fn choose_goal(&mut self, index: usize) {
        let person = &mut self.people[index];
        let Some(here) = self.map.open_cell_at(person.ground()) else {
            return;
        };
        let (near, far) = (&self.places.near, &self.places.far);
        let random = &mut self.random;
        let is_reachable = |place: &usize| near[*place].way.direction(here).is_some();

        let way_home = person.home.filter(|&home| person.goal != Goal::Near(home));
        let far_walk = (!far.is_empty() && random.fraction() < FAR_WALKS)
            .then(|| Goal::Far(random.index(far.len())));
        person.goal = far_walk
            .or_else(|| way_home.filter(is_reachable).map(Goal::Near))
            .or_else(|| {
                let mut places = (0..PLACE_TRIES.min(near.len())).map(|_| random.index(near.len()));
                places.find(is_reachable).map(Goal::Near)
            })
            .unwrap_or(Goal::None);
        person.stop = random_stop(random);
    }

    /// The direction to the goal. Zero for those who have come to a call.
    fn walk(&mut self, index: usize) -> Vec2 {
        let person = &self.people[index];
        let has_arrived = self.has_arrived(person);
        let direction = self.direction(person).filter(|_| !has_arrived);
        // Whoever has lost the way needs a new goal just like those who have arrived.
        let stays = person.goal == Goal::Call && (has_arrived || direction.is_some());
        if direction.is_none() && !stays {
            self.choose_goal(index);
        }
        direction.unwrap_or(Vec2::ZERO)
    }

    fn has_arrived(&self, person: &Person) -> bool {
        self.goal_place(person).is_none_or(|(place, radius)| {
            place.center.distance(person.ground()) <= (radius * person.stop).max(SMALLEST_STOP)
        })
    }

    /// The place and its radius.
    fn goal_place(&self, person: &Person) -> Option<(&Place, f32)> {
        let with_radius = |place| (place, PLACE_RADIUS);
        match person.goal {
            Goal::None => None,
            Goal::Near(place) => self.places.near.get(place).map(with_radius),
            Goal::Far(place) => self.places.far.get(place).map(with_radius),
            Goal::Call => self.call.as_ref().map(|call| (&call.place, call.radius)),
        }
    }

    /// Follows the way of the own lane, or the common way where the two differ much:
    /// between two opposite directions people would swing forever.
    fn direction(&self, person: &Person) -> Option<Vec2> {
        let way = &self.goal_place(person)?.0.way;
        let position = person.ground();
        let direction_at = |point| way.direction(self.map.open_cell_at(point)?);
        let common = direction_at(position)?;
        let own = direction_at(position + person.lane)
            .filter(|own| own.dot(common) > SMALLEST_AGREEMENT)
            .filter(|own| self.map.open_cell_at(position + own * CELL).is_some());
        Some(own.unwrap_or(common))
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

/// The root spreads people evenly over a circle.
fn random_stop(random: &mut Random) -> f32 {
    random.fraction().sqrt()
}

fn nearest_place(places: &[Place], point: Vec2, cell: usize) -> Option<usize> {
    let distance = |place: usize| places[place].center.distance_squared(point);
    (0..places.len())
        .filter(|&place| places[place].way.direction(cell).is_some())
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
}

/// Moves along each axis separately: whoever meets a wall slides along it and never enters it.
fn shifted(map: &WalkMap, position: Vec3, shift: Vec2) -> Vec3 {
    let mut end = position;
    for step in [Vec2::new(shift.x, 0.0), Vec2::new(0.0, shift.y)] {
        let next = end.truncate() + step;
        if let Some(cell) = map.open_cell_at(next) {
            end = next.extend(map.height(cell));
        }
    }
    end
}

/// Two people at one point need different directions to part.
fn own_direction(index: usize) -> Vec2 {
    Vec2::from_angle(index as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::tests_support::{block, empty_city, road};
    use crate::city::{Area, BRIDGE_HEIGHT, Building, RoadLevel};

    const RIVER: std::ops::Range<f32> = -30.0..30.0;

    /// Two banks with a house and a park on each, joined by one bridge.
    fn city() -> CityMap {
        let house = |west: f32| Building {
            footprint: block(west, -20.0, west + 40.0, 20.0),
            height: 15.0,
        };
        CityMap {
            buildings: vec![house(-250.0), house(210.0)],
            greenery: vec![
                block(-290.0, 200.0, -200.0, 290.0),
                block(200.0, 200.0, 290.0, 290.0),
            ],
            water: vec![block(RIVER.start, -300.0, RIVER.end, 300.0)],
            roads: vec![road(&[(-40.0, 0.0), (40.0, 0.0)], RoadLevel::Bridge)],
            ..empty_city(600.0)
        }
    }

    /// Without an outbreak.
    fn calm_crowd(city: &CityMap, count: usize, seed: u64) -> Crowd {
        let mut crowd = Crowd::new(city, count, seed);
        crowd.outbreak_in = None;
        crowd
    }

    fn walk_for(crowd: &mut Crowd, seconds: u32) {
        for _ in 0..seconds * STEPS_PER_SECOND {
            crowd.step();
        }
    }

    fn called(crowd: &Crowd) -> usize {
        let is_called = |person: &&Person| person.goal == Goal::Call;
        crowd.people().iter().filter(is_called).count()
    }

    fn count_near(crowd: &Crowd, point: Vec2, distance: f32) -> usize {
        let is_near = |person: &&Person| person.ground().distance(point) < distance;
        crowd.people().iter().filter(is_near).count()
    }

    /// Puts healthy people and zombies to exact points instead of the crowd.
    fn scene(city: &CityMap, healthy: &[Vec2], zombies: &[Vec2]) -> Crowd {
        let mut crowd = calm_crowd(city, healthy.len() + zombies.len(), 1);
        for (person, point) in crowd.people.iter_mut().zip(healthy.iter().chain(zombies)) {
            person.position = point.extend(0.0);
            person.running_speed = ZOMBIE_RUN * STEP_TIME;
        }
        for person in &mut crowd.people[healthy.len()..] {
            person.health = Health::Zombie;
            person.home = None;
        }
        crowd
    }

    #[test]
    fn the_river_is_crossed_only_by_the_bridge() {
        let mut crowd = calm_crowd(&city(), 300, 1);
        assert_eq!(crowd.people().len(), 300);
        let mut crossings = 0;
        for _ in 0..180 * STEPS_PER_SECOND {
            crowd.step();
            for person in crowd.people() {
                let point = person.ground();
                assert!(crowd.map.open_cell_at(point).is_some(), "{point}");
                if RIVER.contains(&point.x) {
                    assert!(point.y.abs() < 5.0, "{point} is in the water");
                    assert_eq!(person.position.z, BRIDGE_HEIGHT);
                    crossings += 1;
                }
            }
        }
        assert!(crossings > 0);
    }

    #[test]
    fn called_people_gather_and_stay_until_another_call() {
        let mut crowd = calm_crowd(&city(), 200, 1);
        let first = Vec2::new(-120.0, -200.0);
        crowd.call(first);
        walk_for(&mut crowd, 150);
        assert!(called(&crowd) > 50);
        assert!(count_near(&crowd, first, 15.0) >= called(&crowd) * 9 / 10);

        let second = Vec2::new(-120.0, 150.0);
        crowd.call(second);
        walk_for(&mut crowd, 120);
        assert_eq!(count_near(&crowd, first, 15.0), 0);
        assert!(count_near(&crowd, second, 15.0) >= called(&crowd) * 9 / 10);
    }

    #[test]
    fn nobody_hears_a_call_from_the_middle_of_a_wide_river() {
        let mut city = city();
        city.water = vec![block(-100.0, -300.0, 100.0, 300.0)];
        city.roads.clear();
        let mut crowd = calm_crowd(&city, 50, 1);
        crowd.call(Vec2::ZERO);
        crowd.step();

        assert_eq!(called(&crowd), 0);
    }

    #[test]
    fn people_at_one_point_part() {
        let mut crowd = calm_crowd(&city(), 20, 1);
        for person in &mut crowd.people {
            person.position = Vec3::new(-150.0, 0.0, 0.0);
        }
        crowd.call(Vec2::new(-150.0, 0.0));
        walk_for(&mut crowd, 10);

        for (index, person) in crowd.people().iter().enumerate() {
            for other in &crowd.people()[index + 1..] {
                assert!(person.ground().distance(other.ground()) > PERSONAL_SPACE / 2.0);
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_crowd() {
        let positions = |seed| {
            let mut crowd = calm_crowd(&city(), 50, seed);
            walk_for(&mut crowd, 5);
            crowd
                .people()
                .iter()
                .map(Person::ground)
                .collect::<Vec<Vec2>>()
        };

        assert_eq!(positions(1), positions(1));
        assert_ne!(positions(1), positions(2));
    }

    #[test]
    fn a_city_without_houses_and_places_is_empty_but_works() {
        let mut crowd = Crowd::new(&empty_city(100.0), 10, 1);
        crowd.call(Vec2::ZERO);
        walk_for(&mut crowd, 11);

        assert!(crowd.people().is_empty());
    }

    /// Rows of thin houses at an angle, like in a real quarter.
    fn quarter() -> CityMap {
        let house = |column: i32, row: i32| {
            let corner = Vec2::new(column as f32 * 55.0, row as f32 * 38.0);
            let turn = Vec2::from_angle(0.45 + column as f32 * 0.2);
            let corners = [
                (0.0, 0.0),
                (42.0, 0.0),
                (42.0, 11.0),
                (12.0, 11.0),
                (12.0, 26.0),
                (0.0, 26.0),
            ];
            let outline =
                corners.map(|corner_of_house| corner + turn.rotate(corner_of_house.into()));
            Building {
                footprint: Area::new(outline.to_vec(), vec![]).unwrap(),
                height: 15.0,
            }
        };
        CityMap {
            buildings: (-5..5)
                .flat_map(|column| (-7..7).map(move |row| house(column, row)))
                .collect(),
            ..empty_city(700.0)
        }
    }

    #[test]
    fn nobody_gets_stuck_between_houses() {
        let mut crowd = calm_crowd(&quarter(), 1000, 1);
        walk_for(&mut crowd, 240);
        let before: Vec<Vec2> = crowd.people().iter().map(Person::ground).collect();
        let mut has_moved = vec![false; before.len()];
        for _ in 0..60 {
            walk_for(&mut crowd, 1);
            for (index, person) in crowd.people().iter().enumerate() {
                has_moved[index] |= person.ground().distance(before[index]) > 10.0;
            }
        }

        let stuck = has_moved.iter().filter(|&&moved| !moved).count();
        assert!(stuck <= 3, "{stuck} of {} are stuck", before.len());
    }

    #[test]
    fn the_outbreak_starts_with_five_neighbours_after_ten_seconds() {
        let mut crowd = Crowd::new(&quarter(), 1000, 1);
        for _ in 0..STEPS_BEFORE_OUTBREAK {
            crowd.step();
        }
        assert_eq!(crowd.census().healthy, 1000);

        crowd.step();
        let bitten = crowd
            .people()
            .iter()
            .filter(|person| person.health == Health::Bitten);
        let places: Vec<Vec2> = bitten.map(Person::ground).collect();
        assert_eq!(places.len(), FIRST_INFECTED);
        assert!(places.iter().all(|place| place.distance(places[0]) < 60.0));

        walk_for(&mut crowd, 4);
        assert_eq!(crowd.census().zombies, 0);
        walk_for(&mut crowd, 7);
        assert!(crowd.census().zombies >= FIRST_INFECTED);
    }

    #[test]
    fn an_infection_grows_and_nobody_disappears() {
        let mut crowd = Crowd::new(&quarter(), 1000, 1);
        walk_for(&mut crowd, 120);

        let census = crowd.census();
        assert_eq!(census.healthy + census.bitten + census.zombies, 1000);
        assert!(census.zombies > 100, "{census:?}");
        for person in crowd.people() {
            assert!(crowd.map.open_cell_at(person.ground()).is_some());
        }
    }

    #[test]
    fn a_zombie_bites_whoever_it_reaches() {
        let mut crowd = scene(
            &city(),
            &[Vec2::new(-150.0, 100.0)],
            &[Vec2::new(-150.0, 101.0)],
        );
        crowd.step();

        assert_eq!(crowd.census().bitten, 1);
    }

    #[test]
    fn a_zombie_goes_around_a_house_to_its_victim() {
        let (victim, zombie) = (Vec2::new(-260.0, 0.0), Vec2::new(-200.0, 0.0));
        let mut crowd = scene(&city(), &[victim], &[zombie]);
        crowd.people[0].running_speed = 0.0;
        crowd.people[0].walking_speed = 0.0;
        walk_for(&mut crowd, 15);

        assert_eq!(crowd.census().healthy, 0);
    }

    #[test]
    fn people_run_away_at_once_and_calm_down_later() {
        let (victim, zombie) = (Vec2::new(-150.0, 0.0), Vec2::new(-150.0, 40.0));
        let mut crowd = scene(&city(), &[victim], &[zombie]);
        let speed = crowd.people[0].running_speed;
        crowd.step();
        let run = victim - crowd.people[0].ground();
        assert!(run.y > speed * 0.7, "{run}");

        crowd.people[1].position = Vec3::new(280.0, 0.0, 0.0);
        walk_for(&mut crowd, 6);
        assert_eq!(crowd.people[0].fear, 0);
    }

    #[test]
    fn a_zombie_on_the_way_to_the_call_is_avoided() {
        let call = Vec2::new(-150.0, -150.0);
        let person = Vec2::new(-150.0, 0.0);
        let run_with_zombie_at = |zombie: Vec2| {
            let mut crowd = scene(&city(), &[person], &[zombie]);
            crowd.call(call);
            crowd.step();
            crowd.people[0].ground() - person
        };

        assert!(run_with_zombie_at(Vec2::new(-150.0, 40.0)).y < -0.3);
        assert!(run_with_zombie_at(Vec2::new(-150.0, -40.0)).y > 0.3);
    }

    #[test]
    fn people_return_to_the_call_after_a_fright() {
        let call = Vec2::new(-150.0, -150.0);
        let mut crowd = scene(&city(), &[call], &[Vec2::new(-150.0, -110.0)]);
        crowd.call(call);
        walk_for(&mut crowd, 5);
        assert!(crowd.people[0].ground().distance(call) > 20.0);

        crowd.people[1].position = Vec3::new(280.0, 280.0, 0.0);
        crowd.people[1].walking_speed = 0.0;
        crowd.people[0].health = Health::Healthy;
        walk_for(&mut crowd, 60);
        assert!(crowd.people[0].ground().distance(call) < 5.0);
    }

    #[test]
    fn a_frightened_person_does_not_turn_back_to_the_zombie() {
        let city = CityMap {
            greenery: vec![block(-10.0, -290.0, 10.0, -270.0)],
            buildings: city().buildings,
            ..empty_city(600.0)
        };
        let mut crowd = scene(&city, &[Vec2::new(0.0, 50.0)], &[Vec2::ZERO]);
        crowd.people[1].walking_speed = 0.0;
        crowd.call(Vec2::new(0.0, -150.0));
        let mut turns = 0;
        let mut previous = crowd.people[0].ground().y;
        let mut was_leaving = true;
        for _ in 0..20 * STEPS_PER_SECOND {
            crowd.step();
            crowd.people[1].position = Vec3::ZERO;
            let now = crowd.people[0].ground().y;
            let is_leaving = now >= previous;
            turns += u32::from(is_leaving != was_leaving);
            (previous, was_leaving) = (now, is_leaving);
        }

        assert!(turns <= 6, "{turns} turns");
    }

    #[test]
    fn a_bitten_person_still_runs_away() {
        let person = Vec2::new(-150.0, 0.0);
        let mut crowd = scene(&city(), &[person, person], &[Vec2::new(-150.0, 40.0)]);
        crowd.people[1].position = Vec3::new(-150.0, 10.0, 0.0);
        crowd.bite(0);
        for _ in 0..10 {
            crowd.step();
        }

        assert_eq!(crowd.people[0].health, Health::Bitten);
        assert!(crowd.people[0].ground().y < -3.0);
    }

    #[test]
    fn whoever_comes_near_the_call_later_goes_there_too() {
        let call = Vec2::new(-150.0, -150.0);
        let mut crowd = scene(&city(), &[Vec2::new(280.0, 280.0)], &[]);
        crowd.call(call);
        crowd.step();
        assert_eq!(called(&crowd), 0);

        crowd.people[0].position = Vec3::new(-150.0, 0.0, 0.0);
        walk_for(&mut crowd, 60);
        assert!(crowd.people[0].ground().distance(call) < 5.0);
    }

    #[test]
    fn an_outbreak_in_a_tiny_crowd_infects_everyone() {
        let mut crowd = Crowd::new(&city(), 3, 1);
        walk_for(&mut crowd, 22);

        assert_eq!(crowd.census().zombies, 3);
    }
}
