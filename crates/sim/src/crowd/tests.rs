use super::*;
use crate::arena::Arena;
use crate::city::CityMap;
use crate::city::tests_support::{block, empty_city, road};
use crate::city::{Area, BRIDGE_HEIGHT, Building, RoadLevel};
use crate::defences::Wear;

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

fn crowd(city: &CityMap, count: usize, seed: u64) -> Crowd {
    let ground = Arc::new(Ground::new(Arc::new(city.clone()), Arena::everywhere()));
    let residents = ground.settle(count, seed);
    Crowd::new(ground, &residents, &Defences::default(), seed)
}

/// Without an outbreak.
fn calm_crowd(city: &CityMap, count: usize, seed: u64) -> Crowd {
    let mut crowd = crowd(city, count, seed);
    crowd.outbreak_in = None;
    crowd
}

fn walk_for(crowd: &mut Crowd, seconds: u32) {
    for _ in 0..seconds * STEPS_PER_SECOND {
        crowd.step();
    }
}

/// Puts healthy people and zombies to exact points, and nothing else is in the city.
fn scene(city: &CityMap, defences: &Defences, healthy: &[Vec2], zombies: &[Vec2]) -> Crowd {
    let ground = Arc::new(Ground::new(Arc::new(city.clone()), Arena::everywhere()));
    let points = healthy.iter().chain(zombies);
    let residents: Vec<Vec3> = points.map(|point| point.extend(0.0)).collect();
    let mut crowd = Crowd::new(ground, &residents, defences, 1);
    crowd.outbreak_in = None;
    for person in &mut crowd.people {
        person.running_speed = 0.6;
    }
    for person in &mut crowd.people[healthy.len()..] {
        person.health = Health::Zombie;
        person.home = None;
        person.goal = Goal::None;
    }
    crowd
}

/// Ways are found beside the steps and known only later. This is for tests of what people do
/// once they know them.
fn learn_the_ways(crowd: &mut Crowd) {
    // One call starts the search, the other takes its ways.
    crowd.look_around();
    crowd.look_around();
}

/// A zone on the western bank with one gate in its southern wall.
fn zone_with_gate() -> Defences {
    Defences {
        zones: vec![block(-160.0, 60.0, -60.0, 160.0)],
        gates: vec![Vec2::new(-110.0, 60.0)],
        ..Defences::default()
    }
}

fn is_in_zone(person: &Person) -> bool {
    let point = person.ground();
    (-160.0..-60.0).contains(&point.x) && (60.0..160.0).contains(&point.y)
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
fn people_at_one_point_part() {
    let mut crowd = calm_crowd(&city(), 20, 1);
    for person in &mut crowd.people {
        person.position = Vec3::new(-150.0, 0.0, 0.0);
    }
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
    let mut crowd = crowd(&empty_city(100.0), 10, 1);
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
        let outline = corners.map(|corner_of_house| corner + turn.rotate(corner_of_house.into()));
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
    let mut crowd = crowd(&quarter(), 1000, 1);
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
    assert_eq!(places.len(), FIRST_INFECTED.get() as usize);
    assert!(places.iter().all(|place| place.distance(places[0]) < 60.0));

    walk_for(&mut crowd, 4);
    assert_eq!(crowd.census().zombies, 0);
    walk_for(&mut crowd, 7);
    assert!(crowd.census().zombies >= FIRST_INFECTED.get() as usize);
}

#[test]
fn an_infection_grows_and_nobody_disappears() {
    let mut crowd = crowd(&quarter(), 1000, 1);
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
        &Defences::default(),
        &[Vec2::new(-150.0, 100.0)],
        &[Vec2::new(-150.0, 101.0)],
    );
    crowd.step();

    assert_eq!(crowd.census().bitten, 1);
}

#[test]
fn a_zombie_goes_around_a_house_to_its_victim() {
    let (victim, zombie) = (Vec2::new(-260.0, 0.0), Vec2::new(-200.0, 0.0));
    let mut crowd = scene(&city(), &Defences::default(), &[victim], &[zombie]);
    crowd.people[0].running_speed = 0.0;
    crowd.people[0].walking_speed = 0.0;
    walk_for(&mut crowd, 15);

    assert_eq!(crowd.census().healthy, 0);
}

#[test]
fn people_run_away_at_once_and_calm_down_later() {
    let (victim, zombie) = (Vec2::new(-150.0, 0.0), Vec2::new(-150.0, 40.0));
    let mut crowd = scene(&city(), &Defences::default(), &[victim], &[zombie]);
    let speed = crowd.people[0].running_speed;
    learn_the_ways(&mut crowd);
    crowd.step();
    let run = victim - crowd.people[0].ground();
    assert!(run.y > speed * 0.7, "{run}");

    crowd.people[1].position = Vec3::new(280.0, 0.0, 0.0);
    walk_for(&mut crowd, 6);
    assert_eq!(crowd.people[0].fear, 0);
}

#[test]
fn a_bitten_person_still_runs_away() {
    let person = Vec2::new(-150.0, 0.0);
    let mut crowd = scene(
        &city(),
        &Defences::default(),
        &[person, person],
        &[Vec2::new(-150.0, 40.0)],
    );
    crowd.people[1].position = Vec3::new(-150.0, 10.0, 0.0);
    crowd.bite(0);
    learn_the_ways(&mut crowd);
    for _ in 0..10 {
        crowd.step();
    }

    assert_eq!(crowd.people[0].health, Health::Bitten);
    assert!(crowd.people[0].ground().y < -3.0);
}

#[test]
fn an_outbreak_in_a_tiny_crowd_infects_everyone() {
    let mut crowd = crowd(&city(), 3, 1);
    walk_for(&mut crowd, 22);

    assert_eq!(crowd.census().zombies, 3);
}

#[test]
fn nobody_falls_ill_in_a_gate() {
    let in_gate = Vec2::new(-110.0, 60.0);
    let outside = Vec2::new(-110.0, -200.0);
    let mut crowd = scene(&city(), &zone_with_gate(), &[in_gate, outside], &[]);

    crowd.start_outbreak();

    let health: Vec<Health> = crowd.people().iter().map(|person| person.health).collect();
    assert_eq!(health, [Health::Healthy, Health::Bitten]);
}

#[test]
fn those_near_a_zone_enter_by_the_gate_and_stay() {
    let healthy: Vec<Vec2> = (0..40)
        .map(|number| Vec2::new(-180.0 + number as f32 * 3.0, -40.0))
        .collect();
    let mut crowd = scene(&city(), &zone_with_gate(), &healthy, &[]);
    walk_for(&mut crowd, 90);
    assert!(crowd.people().iter().all(is_in_zone));

    walk_for(&mut crowd, 30);
    assert!(crowd.people().iter().all(is_in_zone));
}

#[test]
fn a_bitten_person_is_not_let_in() {
    let mut crowd = scene(&city(), &zone_with_gate(), &[Vec2::new(-110.0, 20.0)], &[]);
    crowd.bite(0);
    for _ in 0..12 * STEPS_PER_SECOND {
        crowd.step();
        assert!(!is_in_zone(&crowd.people()[0]));
    }
    assert_eq!(crowd.census().zombies, 1);
}

#[test]
fn nobody_passes_a_whole_wall_and_nobody_inside_is_afraid() {
    let healthy = [Vec2::new(-110.0, 100.0), Vec2::new(-90.0, 90.0)];
    let zombies = [Vec2::new(-110.0, 50.0), Vec2::new(-90.0, 50.0)];
    let mut crowd = scene(&city(), &zone_with_gate(), &healthy, &zombies);
    walk_for(&mut crowd, 20);

    assert_eq!(crowd.census().healthy, 2);
    assert_eq!(crowd.people()[0].fear, 0);
    let is_damaged = |piece: &Piece| (0.0..1.0).contains(&piece.strength());
    assert!(crowd.barriers().iter().any(is_damaged));
}

#[test]
fn enough_zombies_break_in() {
    let zombies: Vec<Vec2> = (0..60)
        .map(|number| {
            Vec2::new(
                -140.0 + (number % 30) as f32 * 2.0,
                20.0 - (number / 30) as f32,
            )
        })
        .collect();
    let mut crowd = scene(
        &city(),
        &zone_with_gate(),
        &[Vec2::new(-110.0, 80.0)],
        &zombies,
    );
    walk_for(&mut crowd, 60);

    assert_eq!(crowd.census().healthy, 0);
}

#[test]
fn a_zombie_on_the_way_to_the_gate_is_avoided() {
    let person = Vec2::new(-110.0, 0.0);
    let run_with_zombie_at = |zombie: Vec2| {
        let mut crowd = scene(&city(), &zone_with_gate(), &[person], &[zombie]);
        learn_the_ways(&mut crowd);
        crowd.step();
        crowd.people[0].ground() - person
    };

    assert!(run_with_zombie_at(Vec2::new(-110.0, -40.0)).y > 0.3);
    assert!(run_with_zombie_at(Vec2::new(-110.0, 40.0)).y < -0.3);
}

#[test]
fn an_outbreak_keeps_away_from_the_zones() {
    let ground = Arc::new(Ground::new(Arc::new(quarter()), Arena::everywhere()));
    let zone = block(-60.0, -60.0, 60.0, 60.0);
    let defences = Defences {
        zones: vec![zone.clone()],
        ..Defences::default()
    };
    for seed in 0..5 {
        let residents = ground.settle(300, seed);
        let mut crowd = Crowd::new(ground.clone(), &residents, &defences, seed);
        for _ in 0..=STEPS_BEFORE_OUTBREAK {
            crowd.step();
        }
        let is_bitten = |person: &&Person| person.health == Health::Bitten;
        // The chosen one is this far, the neighbours may stand nearer.
        let mut bitten = crowd.people().iter().filter(is_bitten);
        let is_far =
            |person: &Person| crowd.distance_from_zones(person.ground()) > OUTBREAK_DISTANCE * 0.95;
        assert!(bitten.any(is_far), "seed {seed}");
    }
}

#[test]
fn a_garrison_kills_those_who_come_and_does_not_shoot_through_houses() {
    let house = |west: f32| Building {
        footprint: block(west, -10.0, west + 20.0, 10.0),
        height: 15.0,
    };
    let city = CityMap {
        buildings: vec![house(-100.0), house(-70.0)],
        ..empty_city(400.0)
    };
    let garrison = Defences {
        troops: vec![(TroopKind::Garrison, 0)],
        ..Defences::default()
    };
    let shots_at = |zombie: Vec2| {
        let mut crowd = scene(&city, &garrison, &[], &[zombie]);
        crowd.people[0].walking_speed = 0.0;
        for _ in 0..STEPS_PER_SECOND * 5 {
            crowd.fight();
        }
        (crowd.take_events().len(), crowd.census().dead)
    };

    assert_eq!(
        shots_at(Vec2::new(-40.0, 0.0)),
        (0, 0),
        "behind the other house"
    );
    let (shots, dead) = shots_at(Vec2::new(-90.0, 50.0));
    assert!(shots > 0);
    assert_eq!(dead, 1);
}

#[test]
fn bullets_spare_people_and_explosions_do_not() {
    let near = Vec2::new(-150.0, 101.0);
    let far = Vec2::new(-150.0, 160.0);
    let zombies = vec![Vec2::new(-150.0, 100.0); 12];
    let dead_after = |kind: TroopKind| {
        let defences = Defences {
            troops: vec![(kind, 1)],
            ..Defences::default()
        };
        let mut crowd = scene(&city(), &defences, &[near, far], &zombies);
        for _ in 0..STEPS_PER_SECOND * 30 {
            crowd.fight();
        }
        (crowd.people[0].health, crowd.people[1].health)
    };

    assert_eq!(
        dead_after(TroopKind::Mortar),
        (Health::Dead, Health::Healthy)
    );
    let mut near_sniper = city();
    near_sniper.buildings[1].footprint = block(20.0 + 40.0, 80.0, 100.0, 120.0);
    let defences = Defences {
        troops: vec![(TroopKind::Sniper, 1)],
        ..Defences::default()
    };
    let mut crowd = scene(&near_sniper, &defences, &[near], &zombies);
    for _ in 0..STEPS_PER_SECOND * 30 {
        crowd.fight();
    }
    let census = crowd.census();
    assert_eq!((census.healthy, census.zombies), (1, 0));
}

#[test]
fn zombies_storm_a_house_with_soldiers_and_free_it() {
    let zombies: Vec<Vec2> = (0..60)
        .map(|number| {
            Vec2::new(
                -190.0 + (number % 6) as f32,
                (number / 6) as f32 * 3.0 - 15.0,
            )
        })
        .collect();
    let defences = Defences {
        troops: vec![(TroopKind::Mortar, 0)],
        ..Defences::default()
    };
    let mut crowd = scene(&city(), &defences, &[], &zombies);
    assert!(!crowd.deploy(TroopKind::Sniper, 0), "the house is taken");
    walk_for(&mut crowd, 20);

    assert!(crowd.troops().is_empty());
    assert!(crowd.deploy(TroopKind::Sniper, 0));
    assert!(!crowd.deploy(TroopKind::Sniper, 99), "no such house");
}

#[test]
fn an_outbreak_ends_when_nobody_is_ill_or_nobody_is_left() {
    let mut crowd = scene(
        &city(),
        &Defences::default(),
        &[Vec2::new(-150.0, 0.0)],
        &[],
    );
    assert!(crowd.is_over());
    crowd.outbreak_in = Some(1);
    assert!(!crowd.is_over());
    crowd.outbreak_in = None;
    crowd.bite(0);
    assert!(crowd.is_over());
}

#[test]
fn zombies_know_the_way_to_the_last_survivors() {
    let survivor = Vec2::new(-110.0, 110.0);
    let zombies: Vec<Vec2> = (0..60)
        .map(|number| Vec2::new(260.0, -290.0 + number as f32 * 2.0))
        .collect();
    let mut crowd = scene(&city(), &zone_with_gate(), &[survivor], &zombies);
    walk_for(&mut crowd, 120);

    assert_eq!(
        crowd.census().healthy,
        0,
        "over the bridge and through the wall"
    );
}

#[test]
fn a_horde_soon_turns_after_a_far_survivor_who_has_moved() {
    // Millions of cells, and the whole of them would take a search five seconds.
    let city = empty_city(3600.0);
    let zombies = [Vec2::ZERO, Vec2::new(0.0, 5.0)];
    let mut crowd = scene(
        &city,
        &Defences::default(),
        &[Vec2::new(150.0, 0.0)],
        &zombies,
    );
    walk_for(&mut crowd, 1);
    assert!(crowd.people[1].ground().x > 1.0);

    crowd.people[0].position.x = -150.0;
    walk_for(&mut crowd, 1);
    let before = crowd.people[1].ground().x;
    walk_for(&mut crowd, 1);

    assert!(crowd.people[1].ground().x < before);
}

#[test]
fn every_zombie_marches_to_far_survivors_at_its_own_speed() {
    let zombies = [Vec2::ZERO, Vec2::new(0.0, 20.0)];
    let far = [Vec2::new(250.0, 10.0)];
    let mut crowd = scene(&empty_city(600.0), &Defences::default(), &far, &zombies);
    crowd.people[2].running_speed /= 2.0;
    walk_for(&mut crowd, 4);

    let [fast, slow] = [1, 2].map(|index| crowd.people[index].ground().x);
    assert!(slow > 5.0 && fast > 1.5 * slow, "{fast} {slow}");
}

#[test]
fn the_same_seed_gives_the_same_crowd_with_zombies() {
    let lived = || {
        let mut crowd = crowd(&city(), 300, 7);
        walk_for(&mut crowd, 30);
        let people: Vec<(Vec3, Health)> = crowd
            .people()
            .iter()
            .map(|person| (person.position, person.health))
            .collect();
        (crowd.census(), people)
    };

    let (census, people) = lived();

    assert!(census.zombies > 0, "{census:?}");
    assert_eq!((census, people), lived());
}

#[test]
fn any_number_of_threads_gives_the_same_battle() {
    let defences = Defences {
        zones: vec![block(-60.0, -60.0, 60.0, 60.0)],
        gates: vec![Vec2::new(0.0, -60.0)],
        troops: vec![(TroopKind::Garrison, 63), (TroopKind::Turret, 77)],
        ..Defences::default()
    };
    let lived = |threads: usize| {
        let ground = Arc::new(Ground::new(Arc::new(quarter()), Arena::everywhere()));
        let residents = ground.settle(1000, 1);
        let mut crowd = Crowd::new(ground, &residents, &defences, 1).with_outbreaks(4);
        crowd.threads = threads;
        walk_for(&mut crowd, 90);
        let people: Vec<_> = crowd
            .people
            .iter()
            .map(|p| {
                let feelings = (p.health, p.turns_in, p.fear, p.flight);
                (p.position, feelings, p.goal, p.stop)
            })
            .collect();
        let walls: Vec<f32> = crowd.barriers().iter().map(Piece::strength).collect();
        let troops: Vec<_> = crowd
            .troops()
            .iter()
            .map(|troop| (troop.house, troop.strength(), troop.supply().left))
            .collect();
        (people, walls, troops, crowd.take_events().len())
    };

    let alone = lived(1);

    assert!(alone.1.iter().any(|&wall| wall < 1.0), "no wall was hit");
    assert!(alone.3 > 0, "nobody fired");
    for threads in [3, 4] {
        assert!(lived(threads) == alone, "{threads} threads");
    }
}

#[test]
fn a_victim_who_steps_out_of_reach_first_is_not_bitten() {
    let mut crowd = scene(
        &city(),
        &Defences::default(),
        &[Vec2::new(-150.0, 100.0)],
        &[Vec2::new(-150.0, 101.5)],
    );
    crowd.people[0].fear = 2;
    crowd.people[0].flight = Vec2::NEG_Y;
    crowd.step();

    assert_eq!(crowd.census().bitten, 0);
}

#[test]
fn a_victim_of_two_zombies_is_bitten_once() {
    let victim = Vec2::new(-150.0, 100.0);
    let first = Vec2::new(-150.0, 101.0);
    let turns_in = |second: Vec2| {
        let mut crowd = scene(&city(), &Defences::default(), &[victim], &[first, second]);
        crowd.step();
        crowd.people[0].turns_in
    };

    // A second bite would draw another time until the turn.
    assert_eq!(
        turns_in(Vec2::new(-150.0, 99.0)),
        turns_in(Vec2::new(-250.0, 100.0))
    );
}

#[test]
fn the_ways_change_after_a_wall_has_fallen() {
    let inside = Vec2::new(-150.0, 110.0);
    let outside = Vec2::new(-180.0, 110.0);
    let closed = Defences {
        gates: vec![],
        ..zone_with_gate()
    };
    let mut crowd = scene(&city(), &closed, &[inside], &[outside]);
    let cell = crowd.map.open_cell_at(inside).unwrap();
    let wall = crowd.map.grid().cell_at(Vec2::new(-160.0, 110.0)).unwrap();
    let is_in_danger = |crowd: &mut Crowd| {
        (0..3 * STEPS_BETWEEN_SEARCHES).any(|_| {
            crowd.step();
            crowd.hunt.is_dangerous(crowd.people[0].ground(), cell)
        })
    };
    assert!(!is_in_danger(&mut crowd));

    let piece = crowd.barriers.piece_at(wall).unwrap();
    crowd.barriers.hit(&mut crowd.map, piece, f32::INFINITY);

    assert!(is_in_danger(&mut crowd));
}

#[test]
fn every_place_of_the_outbreak_infects_five_far_from_the_zones() {
    let ground = Arc::new(Ground::new(Arc::new(quarter()), Arena::everywhere()));
    let defences = Defences {
        zones: vec![block(-60.0, -60.0, 60.0, 60.0)],
        ..Defences::default()
    };
    let residents = ground.settle(1000, 1);
    let mut crowd = Crowd::new(ground, &residents, &defences, 1).with_outbreaks(4);
    for _ in 0..=STEPS_BEFORE_OUTBREAK {
        crowd.step();
    }

    let bitten: Vec<&Person> = crowd
        .people()
        .iter()
        .filter(|person| person.health == Health::Bitten)
        .collect();
    assert_eq!(bitten.len(), 4 * FIRST_INFECTED.get() as usize);
    // From one place they would all be neighbours.
    let first = bitten[0].ground();
    let spread = bitten.iter().map(|person| person.ground().distance(first));
    assert!(spread.fold(0.0, f32::max) > OUTBREAK_DISTANCE);
    for person in bitten {
        assert!(crowd.distance_from_zones(person.ground()) > OUTBREAK_DISTANCE * 0.8);
    }
}

#[test]
fn places_of_the_outbreak_keep_apart() {
    const RADIUS: f32 = 280.0;
    let arena = Arena {
        center: Vec2::ZERO,
        radius: RADIUS,
    };
    let ground = Arc::new(Ground::new(Arc::new(quarter()), arena));
    let residents = ground.settle(1000, 1);
    for seed in 0..40 {
        let mut crowd = Crowd::new(ground.clone(), &residents, &Defences::default(), seed);
        crowd.start_outbreak();
        let is_bitten = |person: &&Person| person.health == Health::Bitten;
        let people = crowd.people().iter();
        let first: Vec<Vec2> = people.filter(is_bitten).map(Person::ground).collect();
        crowd.start_outbreak();

        let mut second = crowd.people().iter().filter(is_bitten).map(Person::ground);
        // The neighbours who fall ill too stand a little nearer than the chosen one.
        let is_apart = second.any(|place| {
            let mut distances = first.iter().map(|other| other.distance(place));
            distances.all(|distance| distance >= RADIUS * OUTBREAKS_APART)
        });
        assert!(is_apart, "seed {seed}");
    }
}

#[test]
fn troops_start_with_what_was_left_and_the_aftermath_tells_it_again() {
    let ground = Arc::new(Ground::new(Arc::new(city()), Arena::everywhere()));
    let wear = Wear {
        walls: vec![],
        troops: vec![(0, 7)],
    };
    let defences = Defences {
        troops: vec![(TroopKind::Turret, 0), (TroopKind::Depot, 1)],
        wear: wear.clone(),
        ..Defences::default()
    };
    let residents = ground.settle(10, 1);
    let mut crowd = Crowd::new(ground, &residents, &defences, 1);
    let supply = |troop: &Troop| (troop.supply().left, troop.supply().full);
    assert_eq!(supply(&crowd.troops()[0]).0, 7);
    let (left, full) = supply(&crowd.troops()[1]);
    assert_eq!(left, full);
    assert_eq!(crowd.aftermath(), None);

    crowd.outbreak_in = None;
    let aftermath = crowd.aftermath().unwrap();

    assert_eq!(aftermath.wear, wear);
    assert_eq!(aftermath.troops, defences.troops);
    let places: Vec<Vec3> = crowd
        .people()
        .iter()
        .map(|person| person.position)
        .collect();
    assert_eq!(aftermath.survivors, places);
}
