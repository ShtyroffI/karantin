//! Repair, refill, selling after a battle and the money of the next wave.

use sim::barriers::Barrier;
use sim::defences::{Wear, WornPiece};

use super::*;

/// A zone of 200 m with a gate in the west, a garrison, a turret and a depot, whole and full.
fn built() -> Plan {
    let mut plan = plan();
    plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
    plan.add_gate(Vec2::new(-100.0, 0.0)).unwrap();
    plan.add_troop(TroopKind::Garrison, LARGE).unwrap();
    plan
}

fn worn(from: (f32, f32), to: (f32, f32), kind: Barrier, strength: f32) -> WornPiece {
    WornPiece {
        edge: Edge {
            start: from.into(),
            end: to.into(),
        },
        kind,
        strength,
    }
}

/// Pieces of the southern and the eastern wall and the gate, and the shots of the garrison.
fn wear(strength: f32, shots: u32) -> Wear {
    Wear {
        walls: vec![
            worn((-100.0, -100.0), (-94.0, -100.0), Barrier::Wall, strength),
            worn((-94.0, -100.0), (-88.0, -100.0), Barrier::Wall, strength),
            worn((100.0, -100.0), (100.0, -94.0), Barrier::Wall, strength),
            worn((-100.0, 4.0), (-100.0, -4.0), Barrier::Gate, strength),
        ],
        troops: vec![(LARGE, shots)],
    }
}

/// The same defences after a battle, with this money left.
fn after_battle(plan: &Plan, wear: Wear, money: u32) -> Plan {
    let defences = Defences {
        wear,
        ..plan.defences().clone()
    };
    Plan::with_money(plan.ground.clone(), plan.residents.clone(), defences, money)
}

/// The garrison of the large house has 8 fighters: $120 and 720 shots.
const SHOTS: u32 = 720;

#[test]
fn the_player_keeps_the_money_left_and_the_reward_into_the_next_wave() {
    let mut plan = after_battle(&built(), wear(0.5, 0), 700);

    assert_eq!(plan.money(), 700);
    // Half of 12 m of the southern wall and of 6 m of the eastern one, half of the gate.
    assert_eq!(plan.repair_price(), 6 + 3 + 10);
    assert_eq!(plan.refill_price(), 60);
    // Selling returns the price less the repair.
    assert!(plan.sell_troop(LARGE));
    assert_eq!(plan.money(), 700 + 120 - 60);
    assert!(plan.defences().wear.troops.is_empty());
}

#[test]
fn a_refill_costs_less_the_more_is_left_and_a_depot_75() {
    let price = |shots| after_battle(&built(), wear(1.0, shots), 0).refill_price();
    assert_eq!(price(0), 60);
    assert_eq!(price(SHOTS / 2), 30);
    assert_eq!(price(SHOTS - 1), 1);
    assert_eq!(price(SHOTS), 0);

    let mut plan = plan();
    plan.add_troop(TroopKind::Depot, LARGE).unwrap();
    let empty = Wear {
        walls: vec![],
        troops: vec![(LARGE, 0)],
    };
    assert_eq!(after_battle(&plan, empty, 0).refill_price(), 75);
}

#[test]
fn selling_a_worn_thing_and_buying_it_again_never_gains() {
    let sales: [fn(&mut Plan); 3] = [
        |plan| {
            assert!(plan.sell_troop(LARGE));
            plan.add_troop(TroopKind::Garrison, LARGE).unwrap();
        },
        |plan| {
            assert!(plan.sell_at(Vec2::new(-100.0, 0.0), 2.0));
            plan.add_gate(Vec2::new(-100.0, 0.0)).unwrap();
        },
        |plan| {
            let gate = plan.defences().gates.first().copied();
            assert!(plan.sell_at(Vec2::new(100.0, 50.0), 2.0));
            plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
            plan.add_gate(gate.unwrap()).unwrap();
        },
    ];
    // What the player would have with everything mended.
    let net = |plan: &Plan| {
        i64::from(plan.money()) - i64::from(plan.repair_price() + plan.refill_price())
    };
    let whole = built();
    for step in 0..=120 {
        let strength = step as f32 / 120.0;
        for sell in sales {
            let mut plan = after_battle(&whole, wear(strength, step), 1000);
            let before = net(&plan);
            sell(&mut plan);
            assert!(plan.money() <= 1000, "{strength}: {}", plan.money());
            assert!(net(&plan) <= before, "{strength}: {}", net(&plan));
        }
    }
}

#[test]
fn everything_is_repaired_and_refilled_for_the_told_prices() {
    let mut plan = after_battle(&built(), wear(0.0, 0), 100);
    let (repair, refill) = (plan.repair_price(), plan.refill_price());
    assert_eq!((repair, refill), (12 + 6 + 20, 60));

    plan.repair_all().unwrap();
    assert_eq!(plan.money(), 100 - repair);
    assert_eq!(plan.refill_all(), Ok(()));
    assert_eq!(plan.money(), 100 - repair - refill);
    assert_eq!(plan.defences().wear, Wear::default());
}

#[test]
fn one_wall_is_repaired_whole_and_one_house_refilled() {
    let mut plan = after_battle(&built(), wear(0.0, 0), 1000);
    let near_south = Vec2::new(0.0, -98.0);

    let wall = plan.worn_wall(near_south, 5.0).unwrap();
    assert_eq!(wall.price, 12);
    assert!((wall.strength - 0.94).abs() < 0.001, "{}", wall.strength);
    assert_eq!(plan.worn_wall(Vec2::ZERO, 5.0), None);
    plan.repair_wall(wall.edge).unwrap();
    assert_eq!(plan.money(), 1000 - 12);
    assert_eq!(plan.worn_wall(near_south, 5.0), None);
    assert_eq!(plan.repair_price(), 6 + 20);

    // The gate belongs to its wall.
    let west = plan.worn_wall(Vec2::new(-100.0, 0.0), 5.0).unwrap();
    assert_eq!(west.price, 20);

    assert_eq!(plan.house_refill_price(LARGE), 60);
    plan.refill_house(LARGE).unwrap();
    assert_eq!(plan.house_refill_price(LARGE), 0);
    assert_eq!(plan.money(), 1000 - 12 - 60);
}

#[test]
fn without_money_nothing_is_repaired_or_refilled() {
    let mut plan = after_battle(&built(), wear(0.0, 0), 5);
    let before = plan.defences().clone();
    let south = plan.worn_wall(Vec2::new(0.0, -100.0), 5.0).unwrap().edge;

    assert_eq!(plan.repair_all(), Err(Refusal::NoMoney));
    assert_eq!(plan.refill_all(), Err(Refusal::NoMoney));
    assert_eq!(plan.repair_wall(south), Err(Refusal::NoMoney));
    assert_eq!(plan.refill_house(LARGE), Err(Refusal::NoMoney));
    assert_eq!((plan.money(), plan.defences()), (5, &before));
}

#[test]
fn a_sold_wall_takes_its_damage_with_it() {
    let mut plan = after_battle(&built(), wear(0.0, 0), 0);
    let worth = 800 + 20 - 12 - 6 - 20;

    assert!(plan.sell_at(Vec2::new(100.0, 50.0), 2.0));

    assert_eq!(plan.money(), worth);
    assert_eq!(plan.defences().wear.walls, []);
}

#[test]
fn a_gate_does_not_take_a_part_of_a_damaged_wall() {
    // The southern wall is damaged over its first 12 m.
    let mut plan = after_battle(&built(), wear(0.5, SHOTS), 700);
    let gate_at = |plan: &Plan, x| plan.gate_place(Vec2::new(x, -100.0), 1.0);

    assert_eq!(gate_at(&plan, -91.0), Err(Refusal::DamagedWall));
    assert_eq!(gate_at(&plan, -85.0), Err(Refusal::DamagedWall));
    assert!(gate_at(&plan, -83.0).is_ok());

    plan.repair_all().unwrap();
    assert!(gate_at(&plan, -91.0).is_ok());
}
