//! The residents: they walk around the city, keep apart and gather when called.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::city::CityMap;
use crate::flow_field::WayFinder;
use crate::grid::CELL;
use crate::homes::Homes;
use crate::neighbours::Neighbours;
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

/// A call is heard within this walking distance, in metres.
const CALL_REACH: f32 = 400.0;
/// The farthest people need a minute and a half to come.
const STEPS_OF_CALL: u32 = 120 * STEPS_PER_SECOND;
/// Ground taken by one person in a gathered crowd, in square metres.
const GATHERED_SPACE: f32 = 1.6;
/// How far from open ground a call may be made, in metres.
const CALL_TOLERANCE: f32 = 60.0;

/// Tries to find a free doorstep for each person.
const DOORSTEP_TRIES: usize = 20;

pub struct Person {
    /// Metres from the map centre, `z` is the height of the ground under the feet.
    pub position: Vec3,
    pub previous_position: Vec3,
    /// Metres per step.
    pace: f32,
    /// The own lane beside the common way.
    lane: Vec2,
    /// The near place where this person started. Every second walk leads back to it.
    home: Option<usize>,
    goal: Goal,
    /// The goal is reached at this distance from its centre.
    arrival_distance: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Goal {
    /// Stands still, because there is nowhere to go.
    None,
    Near(usize),
    Far(usize),
    Call,
}

struct Call {
    place: Place,
    steps_left: u32,
}

pub struct Crowd {
    map: WalkMap,
    places: Places,
    people: Vec<Person>,
    neighbours: Neighbours,
    call: Option<Call>,
    random: Random,
}

impl Crowd {
    /// Settles up to `count` people. The same seed gives the same crowd.
    pub fn new(city: &CityMap, count: usize, seed: u64) -> Self {
        let map = WalkMap::new(city);
        let places = Places::new(city, &map);
        let mut crowd = Self {
            map,
            places,
            people: Vec::with_capacity(count),
            neighbours: Neighbours::new(PERSONAL_SPACE),
            call: None,
            random: Random::new(seed),
        };
        crowd.settle(&Homes::new(city), count);
        crowd
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    /// Moves everyone by one step.
    pub fn step(&mut self) {
        self.neighbours
            .update(self.people.iter().map(|person| person.position.truncate()));
        for index in 0..self.people.len() {
            self.move_person(index);
        }
        self.count_down_the_call();
    }

    /// Calls everyone nearby to a point for two minutes. Returns how many people heard the call.
    pub fn call(&mut self, point: Vec2) -> usize {
        let Some(cell) = self.map.nearest_open_cell(point, CALL_TOLERANCE) else {
            return 0;
        };
        self.end_call();
        let place = Place::new(&self.map, &mut WayFinder::new(&self.map), cell, CALL_REACH);
        let mut called = Vec::new();
        for (index, person) in self.people.iter().enumerate() {
            let here = self.map.open_cell_at(person.position.truncate());
            if here.is_some_and(|here| here == cell || place.way.direction(here).is_some()) {
                called.push(index);
            }
        }
        let crowd_radius = (called.len() as f32 * GATHERED_SPACE / PI).sqrt();
        for &index in &called {
            let person = &mut self.people[index];
            person.goal = Goal::Call;
            // The root spreads people evenly over the circle.
            person.arrival_distance = crowd_radius * self.random.fraction().sqrt();
        }
        self.call = Some(Call {
            place,
            steps_left: STEPS_OF_CALL,
        });
        called.len()
    }

    fn settle(&mut self, homes: &Homes, count: usize) {
        for _ in 0..count {
            let doorstep = (0..DOORSTEP_TRIES).find_map(|_| {
                let point = homes.random_doorstep(&mut self.random)?;
                Some((point, self.map.open_cell_at(point)?))
            });
            if let Some((point, cell)) = doorstep {
                let position = point.extend(self.map.height(cell));
                self.people.push(Person {
                    position,
                    previous_position: position,
                    pace: self.random.between(SLOWEST_WALK, FASTEST_WALK) * STEP_TIME,
                    lane: Vec2::from_angle(self.random.between(0.0, TAU))
                        * self.random.between(0.0, LANE_SPREAD),
                    home: nearest_place(&self.places.near, point, cell),
                    goal: Goal::None,
                    arrival_distance: 0.0,
                });
                self.choose_goal(self.people.len() - 1);
            }
        }
    }

    /// People walk to a random place, then home, then to another place.
    fn choose_goal(&mut self, index: usize) {
        let person = &mut self.people[index];
        let Some(here) = self.map.open_cell_at(person.position.truncate()) else {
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
        person.arrival_distance = PLACE_RADIUS * random.fraction().sqrt();
    }

    fn move_person(&mut self, index: usize) {
        let push = self.push(index);
        let walk = self.walk(index);
        let person = &mut self.people[index];
        person.previous_position = person.position;
        person.position = shifted(&self.map, person.position, walk + push);
    }

    /// The step towards the goal. Zero for those who have come to a call.
    fn walk(&mut self, index: usize) -> Vec2 {
        let person = &self.people[index];
        let direction = if self.has_arrived(person) {
            None
        } else {
            self.direction(person)
        };
        // Whoever has lost the way needs a new goal just like those who have arrived.
        if direction.is_none() && person.goal != Goal::Call {
            self.choose_goal(index);
        }
        direction.map_or(Vec2::ZERO, |direction| direction * self.people[index].pace)
    }

    fn has_arrived(&self, person: &Person) -> bool {
        self.goal_place(person).is_none_or(|place| {
            let distance = place.center.distance(person.position.truncate());
            distance <= person.arrival_distance
        })
    }

    fn goal_place(&self, person: &Person) -> Option<&Place> {
        match person.goal {
            Goal::None => None,
            Goal::Near(place) => self.places.near.get(place),
            Goal::Far(place) => self.places.far.get(place),
            Goal::Call => self.call.as_ref().map(|call| &call.place),
        }
    }

    /// Follows the way of the own lane, or the common way where the two differ much:
    /// between two opposite directions people would swing forever.
    fn direction(&self, person: &Person) -> Option<Vec2> {
        let way = &self.goal_place(person)?.way;
        let position = person.position.truncate();
        let direction_at = |point| way.direction(self.map.open_cell_at(point)?);
        let common = direction_at(position)?;
        let own = direction_at(position + person.lane)
            .filter(|own| own.dot(common) > SMALLEST_AGREEMENT)
            .filter(|own| self.map.open_cell_at(position + own * CELL).is_some());
        Some(own.unwrap_or(common))
    }

    /// Keeps people from standing on each other.
    fn push(&self, index: usize) -> Vec2 {
        let position = self.people[index].position.truncate();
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

    fn count_down_the_call(&mut self) {
        if let Some(call) = &mut self.call {
            call.steps_left -= 1;
            if call.steps_left == 0 {
                self.end_call();
            }
        }
    }

    fn end_call(&mut self) {
        self.call = None;
        for index in 0..self.people.len() {
            if self.people[index].goal == Goal::Call {
                self.choose_goal(index);
            }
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

    fn walk_for(crowd: &mut Crowd, seconds: u32) {
        for _ in 0..seconds * STEPS_PER_SECOND {
            crowd.step();
        }
    }

    fn ground(person: &Person) -> Vec2 {
        person.position.truncate()
    }

    #[test]
    fn the_river_is_crossed_only_by_the_bridge() {
        let mut crowd = Crowd::new(&city(), 300, 1);
        assert_eq!(crowd.people().len(), 300);
        let mut crossings = 0;
        for _ in 0..180 * STEPS_PER_SECOND {
            crowd.step();
            for person in crowd.people() {
                let point = ground(person);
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
    fn called_people_gather_and_leave_after_two_minutes() {
        let mut crowd = Crowd::new(&city(), 200, 1);
        let meeting = Vec2::new(-120.0, -200.0);
        let near = |crowd: &Crowd| {
            let is_near = |person: &&Person| ground(person).distance(meeting) < 15.0;
            crowd.people().iter().filter(is_near).count()
        };
        let called = crowd.call(meeting);
        assert!(called > 50);

        walk_for(&mut crowd, 110);
        assert!(near(&crowd) >= called * 9 / 10, "{}", near(&crowd));
        walk_for(&mut crowd, 50);
        assert!(near(&crowd) < called / 2, "{}", near(&crowd));
    }

    #[test]
    fn nobody_hears_a_call_from_the_middle_of_a_wide_river() {
        let mut city = city();
        city.water = vec![block(-100.0, -300.0, 100.0, 300.0)];
        city.roads.clear();
        let mut crowd = Crowd::new(&city, 50, 1);

        assert_eq!(crowd.call(Vec2::ZERO), 0);
    }

    #[test]
    fn people_at_one_point_part() {
        let mut crowd = Crowd::new(&city(), 20, 1);
        for person in &mut crowd.people {
            person.position = Vec3::new(-150.0, 0.0, 0.0);
        }
        crowd.call(Vec2::new(-150.0, 0.0));
        walk_for(&mut crowd, 10);

        for (index, person) in crowd.people().iter().enumerate() {
            for other in &crowd.people()[index + 1..] {
                assert!(ground(person).distance(ground(other)) > PERSONAL_SPACE / 2.0);
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_crowd() {
        let positions = |seed| {
            let mut crowd = Crowd::new(&city(), 50, seed);
            walk_for(&mut crowd, 5);
            crowd.people().iter().map(ground).collect::<Vec<Vec2>>()
        };

        assert_eq!(positions(1), positions(1));
        assert_ne!(positions(1), positions(2));
    }

    #[test]
    fn a_city_without_houses_and_places_is_empty_but_works() {
        let mut crowd = Crowd::new(&empty_city(100.0), 10, 1);
        crowd.step();

        assert!(crowd.people().is_empty());
        assert_eq!(crowd.call(Vec2::ZERO), 0);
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
        let mut crowd = Crowd::new(&quarter(), 1000, 1);
        walk_for(&mut crowd, 240);
        let before: Vec<Vec2> = crowd.people().iter().map(ground).collect();
        let mut has_moved = vec![false; before.len()];
        for _ in 0..60 {
            walk_for(&mut crowd, 1);
            for (index, person) in crowd.people().iter().enumerate() {
                has_moved[index] |= ground(person).distance(before[index]) > 10.0;
            }
        }

        let stuck = has_moved.iter().filter(|&&moved| !moved).count();
        assert!(stuck <= 3, "{stuck} of {} are stuck", before.len());
    }

    #[test]
    fn a_new_call_replaces_the_one_before() {
        let mut crowd = Crowd::new(&city(), 200, 1);
        crowd.call(Vec2::new(-120.0, -200.0));
        walk_for(&mut crowd, 20);
        let second = Vec2::new(-120.0, 150.0);
        let called = crowd.call(second);
        walk_for(&mut crowd, 90);

        let is_near = |person: &&Person| ground(person).distance(second) < 15.0;
        let gathered = crowd.people().iter().filter(is_near).count();
        assert!(
            called > 50 && gathered >= called * 9 / 10,
            "{gathered} of {called}"
        );
    }
}
