use std::sync::Arc;

use super::*;
use crate::arena::Arena;
use crate::city::tests_support::{block, empty_city};
use crate::city::{Building, CityMap};
use crate::person::Goal;
use crate::random::Random;

const STEP: f32 = 0.05;
const HOME: usize = 0;
/// 100 m from the walls of `HOME`, but farther than that between the middles.
const NEAR: usize = 1;
const SECOND_NEAR: usize = 2;
/// 149 m and 151 m of free space west of `HOME`.
const AT_THE_EDGE: usize = 3;
const TOO_FAR: usize = 4;
/// As near to `NEAR` and `SECOND_NEAR` as `HOME` is.
const ACROSS: usize = 5;

/// Houses of 400 m², so a garrison has 8 fighters.
fn city() -> CityMap {
    let house = |west: f32, south: f32| Building {
        footprint: block(west, south, west + 20.0, south + 20.0),
        height: 15.0,
    };
    CityMap {
        buildings: vec![
            house(0.0, 0.0),
            house(120.0, 0.0),
            house(0.0, 120.0),
            house(-169.0, 0.0),
            house(-171.0, -40.0),
            house(120.0, 120.0),
        ],
        ..empty_city(1000.0)
    }
}

/// An army and its enemies, who come back to life before every step.
struct Battle {
    ground: Ground,
    army: Army,
    enemies: Vec<Person>,
    random: Random,
}

impl Battle {
    fn new(troops: &[(TroopKind, usize)]) -> Self {
        Self::in_city(city(), troops)
    }

    fn in_city(city: CityMap, troops: &[(TroopKind, usize)]) -> Self {
        let ground = Ground::new(Arc::new(city), Arena::everywhere());
        let mut battle = Self {
            ground,
            army: Army::default(),
            enemies: Vec::new(),
            random: Random::new(1),
        };
        for &(kind, house) in troops {
            battle.deploy(kind, house);
        }
        battle
    }

    fn deploy(&mut self, kind: TroopKind, house: usize) {
        let troop = Troop::new(&self.ground, kind, house).unwrap();
        assert!(self.army.deploy(troop));
    }

    fn attacked_by(mut self, count: usize, place: Vec2) -> Self {
        self.enemies = (0..count).map(|_| zombie(place)).collect();
        self
    }

    fn step(&mut self) -> Vec<BattleEvent> {
        for enemy in &mut self.enemies {
            enemy.health = Health::Zombie;
        }
        let skyline = self.ground.skyline();
        self.army
            .fight(STEP, &mut self.enemies, skyline, &mut self.random)
    }

    /// The number of shots in every step.
    fn fight(&mut self, seconds: f32) -> Vec<usize> {
        let steps = (seconds / STEP).round() as usize;
        let is_shot = |event: &BattleEvent| matches!(event, BattleEvent::Shot { .. });
        (0..steps)
            .map(|_| self.step().into_iter().filter(is_shot).count())
            .collect()
    }

    fn shots(&mut self, seconds: f32) -> usize {
        self.fight(seconds).iter().sum()
    }

    fn supply(&self, house: usize) -> Supply {
        let mut troops = self.army.troops().iter();
        troops.find(|troop| troop.house == house).unwrap().supply()
    }

    fn left(&self, house: usize) -> u32 {
        self.supply(house).left
    }

    /// As if the troop had already fired this many shots.
    fn spend(&mut self, house: usize, shots: u32) {
        let mut troops = self.army.troops.iter_mut();
        let troop = troops.find(|troop| troop.house == house).unwrap();
        troop.stock.lose(shots);
    }
}

fn zombie(place: Vec2) -> Person {
    Person {
        position: place.extend(0.0),
        health: Health::Zombie,
        turns_in: 0,
        fear: 0,
        flight: Vec2::ZERO,
        walking_speed: 0.0,
        running_speed: 0.0,
        lane: Vec2::ZERO,
        home: None,
        goal: Goal::None,
        stop: 0.0,
    }
}

/// So many stand before the house that a shooter never lacks a target.
fn besieged(kind: TroopKind) -> Battle {
    let place = match kind {
        TroopKind::Mortar => Vec2::new(10.0, -200.0),
        _ => Vec2::new(10.0, -30.0),
    };
    Battle::new(&[(kind, HOME)]).attacked_by(200, place)
}

/// The steps in which something was fired.
fn firing_steps(shots: &[usize]) -> Vec<usize> {
    (0..shots.len()).filter(|&step| shots[step] > 0).collect()
}

fn longest_pause(steps: &[usize]) -> f32 {
    let pauses = steps.windows(2).map(|pair| pair[1] - pair[0]);
    pauses.max().unwrap() as f32 * STEP
}

fn shots_before_the_first_pause(shots: &[usize]) -> usize {
    let firing = firing_steps(shots);
    let is_pause = |pair: &&[usize]| (pair[1] - pair[0]) as f32 * STEP >= 1.0;
    let last = firing.windows(2).find(is_pause).map(|pair| pair[0]);
    let end = last.map_or(shots.len(), |step| step + 1);
    shots[..end].iter().sum()
}

/// Fires a magazine, is silent while reloading, and fires again.
fn check_magazine(kind: TroopKind, fighters: usize, shots: usize, reload: f32) {
    let size = fighters * shots;
    let seconds_to_empty = shots as f32 / kind.shots_per_second().get() + 2.0 * STEP;
    let mut battle = besieged(kind);
    let first = battle.fight(seconds_to_empty);
    assert_eq!(first.iter().sum::<usize>(), size);
    assert!(longest_pause(&firing_steps(&first)) < 1.0);
    assert!(battle.supply(HOME).is_reloading());

    assert_eq!(battle.shots(reload - 0.2), 0, "silent while reloading");
    assert!(battle.shots(1.0) > 0);
    assert!(!battle.supply(HOME).is_reloading());
}

#[test]
fn the_state_of_the_magazine_follows_the_shots_and_the_reload() {
    let mut battle = besieged(TroopKind::Turret);
    let magazine = |battle: &Battle| battle.supply(HOME).magazine.unwrap();
    assert_eq!(battle.shots(6.0), 60);
    assert_eq!(magazine(&battle).shots, 40);
    assert_eq!(
        (magazine(&battle).size, magazine(&battle).reload),
        (100, None)
    );

    // The belt is empty after ten seconds, and a new one takes five.
    battle.fight(4.0 + 2.0 * STEP);
    let start = magazine(&battle).reload.unwrap();
    battle.fight(2.5);
    let later = magazine(&battle).reload.unwrap();
    assert!((later - start - 0.5).abs() < 0.02, "{start} {later}");
    battle.fight(2.6);
    assert_eq!(magazine(&battle).reload, None);

    assert_eq!(besieged(TroopKind::Sniper).supply(HOME).magazine, None);
}

#[test]
fn a_garrison_reloads_after_thirty_shots_of_each_fighter() {
    check_magazine(TroopKind::Garrison, 8, 30, 6.0);
}

#[test]
fn a_turret_changes_its_belt_after_a_hundred_shots() {
    check_magazine(TroopKind::Turret, 1, 100, 5.0);
}

#[test]
fn a_sniper_and_a_mortar_shoot_without_pauses() {
    let pause = |kind: TroopKind| 1.0 / kind.shots_per_second().get() + 2.0 * STEP;
    let sniper = besieged(TroopKind::Sniper).fight(30.0);
    assert!(longest_pause(&firing_steps(&sniper)) < pause(TroopKind::Sniper));

    let mut mortar = besieged(TroopKind::Mortar);
    let left: Vec<u32> = (0..1000)
        .map(|_| {
            mortar.step();
            assert!(!mortar.supply(HOME).is_reloading());
            mortar.left(HOME)
        })
        .collect();
    let shells: Vec<usize> = (1..left.len())
        .filter(|&step| left[step] < left[step - 1])
        .collect();
    assert!(shells.len() >= 6);
    assert!(longest_pause(&shells) < pause(TroopKind::Mortar));
}

#[test]
fn nobody_in_sight_costs_nothing() {
    for kind in TroopKind::ALL {
        let mut battle = Battle::new(&[(kind, HOME)]);
        assert_eq!(battle.shots(60.0), 0);
        let supply = battle.supply(HOME);
        assert_eq!(supply.left, supply.full, "{kind:?}");
        assert!(!supply.is_reloading());
    }
}

#[test]
fn a_long_lull_fills_the_magazine_and_a_short_one_does_not() {
    let shots_after_a_lull = |seconds: f32| {
        let mut battle = besieged(TroopKind::Turret);
        assert_eq!(battle.shots(6.0), 60);
        let enemies = std::mem::take(&mut battle.enemies);
        battle.fight(seconds);
        battle.enemies = enemies;
        // Long enough to empty a whole belt and to start the next one.
        shots_before_the_first_pause(&battle.fight(18.0))
    };

    assert_eq!(shots_after_a_lull(6.0), 100, "a new belt");
    let rest = shots_after_a_lull(3.0);
    assert!(
        (39..=41).contains(&rest),
        "the rest of the old belt: {rest}"
    );
}

#[test]
fn every_kind_starts_with_its_own_supply() {
    let full = |kind| {
        let supply = Battle::new(&[(kind, HOME)]).supply(HOME);
        assert_eq!(supply.left, supply.full);
        supply.full
    };

    assert_eq!(TroopKind::ALL.map(full), [8 * 3 * 30, 12, 40, 4 * 100, 40]);
}

#[test]
fn every_shot_is_paid_and_an_empty_troop_is_silent_but_holds() {
    for (kind, full) in [(TroopKind::Garrison, 720), (TroopKind::Sniper, 40)] {
        let mut battle = besieged(kind);
        assert_eq!(battle.shots(130.0), full, "hits and misses of {kind:?}");
        assert_eq!(battle.left(HOME), 0);
        assert!(!battle.supply(HOME).is_reloading());
        assert_eq!(battle.shots(30.0), 0);
        assert!(!battle.army.bury());
        assert_eq!(battle.army.troops()[0].strength(), 1.0);
    }
}

#[test]
fn a_depot_brings_a_crate_every_four_seconds() {
    let mut battle = Battle::new(&[(TroopKind::Sniper, HOME), (TroopKind::Depot, NEAR)]);
    battle.spend(HOME, 40);

    battle.step();
    assert_eq!((battle.left(HOME), battle.left(NEAR)), (10, 39));
    battle.fight(3.9);
    assert_eq!(battle.left(HOME), 10);
    battle.fight(0.2);
    assert_eq!((battle.left(HOME), battle.left(NEAR)), (20, 38));
}

#[test]
fn a_crate_holds_a_magazine_for_five_or_a_quarter_of_the_supply() {
    let brought = |kind| {
        let mut battle = Battle::new(&[(kind, HOME), (TroopKind::Depot, NEAR)]);
        let full = battle.supply(HOME).full;
        battle.spend(HOME, full);
        battle.step();
        battle.left(HOME)
    };

    assert_eq!(brought(TroopKind::Garrison), 5 * 30);
    assert_eq!(brought(TroopKind::Turret), 100);
    assert_eq!(brought(TroopKind::Sniper), 10);
    assert_eq!(brought(TroopKind::Mortar), 3);
}

#[test]
fn the_neediest_troop_is_served_first() {
    let mut battle = Battle::new(&[
        (TroopKind::Sniper, HOME),
        (TroopKind::Turret, SECOND_NEAR),
        (TroopKind::Depot, NEAR),
    ]);
    battle.spend(HOME, 20);
    battle.spend(SECOND_NEAR, 300);
    battle.step();

    assert_eq!((battle.left(HOME), battle.left(SECOND_NEAR)), (20, 200));
}

#[test]
fn a_crate_waits_until_somebody_lacks_a_whole_one() {
    let mut battle = Battle::new(&[(TroopKind::Sniper, HOME), (TroopKind::Depot, NEAR)]);
    battle.spend(HOME, 9);
    battle.fight(20.0);
    assert_eq!((battle.left(HOME), battle.left(NEAR)), (31, 40));

    battle.spend(HOME, 1);
    battle.step();
    assert_eq!((battle.left(HOME), battle.left(NEAR)), (40, 39));
}

#[test]
fn two_depots_share_the_work_and_waste_no_crate() {
    let mut battle = Battle::new(&[
        (TroopKind::Sniper, HOME),
        (TroopKind::Sniper, ACROSS),
        (TroopKind::Depot, NEAR),
        (TroopKind::Depot, SECOND_NEAR),
    ]);
    battle.spend(HOME, 15);
    battle.spend(ACROSS, 10);
    let left = |battle: &Battle| [HOME, ACROSS, NEAR, SECOND_NEAR].map(|house| battle.left(house));

    // The neediest lacks only one crate, so the second depot goes to the next troop.
    battle.step();
    assert_eq!(left(&battle), [35, 40, 39, 39]);

    battle.fight(10.0);
    assert_eq!(left(&battle), [35, 40, 39, 39]);
}

#[test]
fn a_depot_serves_only_houses_within_its_range() {
    let brought = |house| {
        let mut battle = Battle::new(&[(TroopKind::Sniper, house), (TroopKind::Depot, HOME)]);
        battle.spend(house, 40);
        battle.step();
        battle.left(house)
    };

    assert_eq!(brought(AT_THE_EDGE), 10);
    assert_eq!(brought(TOO_FAR), 0);
}

#[test]
fn a_depot_does_not_supply_another_depot() {
    let mut battle = Battle::new(&[(TroopKind::Depot, HOME), (TroopKind::Depot, NEAR)]);
    battle.spend(HOME, 40);
    battle.fight(10.0);

    assert_eq!((battle.left(HOME), battle.left(NEAR)), (0, 40));
}

#[test]
fn an_empty_depot_brings_nothing_but_keeps_its_house() {
    let mut battle = Battle::new(&[(TroopKind::Turret, HOME), (TroopKind::Depot, NEAR)]);
    battle.spend(NEAR, 39);
    battle.spend(HOME, 400);
    battle.fight(20.0);

    assert_eq!((battle.left(HOME), battle.left(NEAR)), (100, 0));
    assert!(!battle.army.bury());
    let sniper = Troop::new(&battle.ground, TroopKind::Sniper, NEAR).unwrap();
    assert!(!battle.army.deploy(sniper));
}

#[test]
fn a_stormed_depot_is_lost_with_its_crates() {
    let mut battle = Battle::new(&[(TroopKind::Sniper, HOME), (TroopKind::Depot, NEAR)]);
    battle.army.hit(1, 80.0);
    assert!(battle.army.bury());
    battle.spend(HOME, 40);
    battle.fight(10.0);

    assert_eq!(battle.army.troops().len(), 1);
    assert_eq!(battle.left(HOME), 0);
}

#[test]
fn a_depot_bought_in_battle_revives_an_empty_troop() {
    let mut battle = besieged(TroopKind::Turret);
    battle.shots(60.0);
    assert_eq!(battle.left(HOME), 0);

    battle.deploy(TroopKind::Depot, NEAR);
    battle.step();
    assert_eq!(battle.left(HOME), 100);
    assert!(
        battle.supply(HOME).is_reloading(),
        "the belt is put in first"
    );
    assert!(battle.shots(6.0) > 0);
}

#[test]
fn a_higher_house_lets_soldiers_shoot_farther_up_to_a_limit() {
    for kind in [TroopKind::Garrison, TroopKind::Turret, TroopKind::Sniper] {
        let from_low_house = kind.farthest().get();
        let gain = |high: f32| *kind.range(high).end() - from_low_house;
        assert_eq!(
            [3.0, 6.0, 10.0, 29.0, 100.0].map(gain),
            [0.0, 0.0, 8.0, 46.0, 60.0]
        );
    }
}

#[test]
fn a_mortar_and_a_depot_do_not_depend_on_the_height() {
    for height in [6.0, 10.0, 29.0, 100.0] {
        assert_eq!(TroopKind::Mortar.range(height), 100.0..=500.0);
        assert_eq!(TroopKind::Depot.range(height), 0.0..=150.0);
    }
}

/// Shots at zombies of a garrison in a house of this height, with a low house east of it.
fn shots_of_a_garrison(height: f32, zombies_at: Vec2) -> usize {
    let house = |west: f32, height| Building {
        footprint: block(west, 0.0, west + 20.0, 20.0),
        height,
    };
    let city = CityMap {
        buildings: vec![house(0.0, height), house(30.0, 5.0)],
        ..empty_city(1000.0)
    };
    Battle::in_city(city, &[(TroopKind::Garrison, HOME)])
        .attacked_by(10, zombies_at)
        .shots(5.0)
}

#[test]
fn a_high_garrison_shoots_over_a_low_house_and_a_low_one_cannot() {
    let behind_the_low_house = Vec2::new(60.0, 10.0);

    assert!(shots_of_a_garrison(29.0, behind_the_low_house) > 0);
    assert_eq!(shots_of_a_garrison(5.0, behind_the_low_house), 0);
}

#[test]
fn only_a_high_garrison_reaches_beyond_eighty_metres() {
    let far_to_the_west = Vec2::new(-120.0, 10.0);

    assert!(shots_of_a_garrison(29.0, far_to_the_west) > 0);
    assert_eq!(shots_of_a_garrison(6.0, far_to_the_west), 0);
}

#[test]
fn a_zombie_at_the_foot_of_a_high_house_is_hit() {
    assert!(shots_of_a_garrison(100.0, Vec2::new(-1.0, 10.0)) > 0);
}
