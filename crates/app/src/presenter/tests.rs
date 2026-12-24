use sim::barriers::Barrier;
use sim::crowd::Aftermath;
use sim::defences::{Wear, WornPiece, edges};
use sim::troops::Supply;
use winit::keyboard::KeyCode;

use render::BarrierLook;

use super::*;
use crate::battle::{BattleReport, Stationed};
use crate::hud::HudButton;
use crate::session::tests::{at, draw_zone, over, report, session};
use crate::test_city::{self, LARGE, SMALL};

/// What a tip says about the range from a house of 10 m.
fn reach(kind: TroopKind) -> String {
    format!("бьёт на {} м", kind.range(10.0).end())
}

#[test]
fn the_tip_of_a_troop_tool_tells_the_price_or_why_not() {
    let mut session = session();
    session.key(KeyCode::Digit1);

    let allowed = over(LARGE);
    assert_eq!(
        tip(&session, &allowed),
        Some(format!(
            "Гарнизон, 8 бойцов, $120, {}",
            reach(TroopKind::Garrison)
        ))
    );
    assert_eq!(
        paints(&session, Some(&allowed)),
        [(LARGE, HousePaint::Allowed)]
    );
    assert_eq!(
        tip(&session, &over(SMALL)).as_deref(),
        Some("Дом слишком мал")
    );
    assert_eq!(
        paints(&session, Some(&over(SMALL))),
        [(SMALL, HousePaint::Forbidden)]
    );
    session.click(&allowed);
    assert_eq!(tip(&session, &allowed).as_deref(), Some("Дом занят"));
    assert_eq!(tip(&session, &at(300.0, 0.0)), None);
}

#[test]
fn without_a_tool_a_house_with_a_troop_tells_about_it() {
    let mut session = session();
    session.key(KeyCode::Digit2);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);

    assert_eq!(
        tip(&session, &over(LARGE)).as_deref(),
        Some("Миномёт, патроны 100%, бьёт на 100-500 м")
    );
    // A mortar has two circles.
    assert_eq!(lines(&session, Some(&over(LARGE))).len(), 2);
    assert!(lines(&session, None).is_empty());

    session.key(KeyCode::KeyC);
    assert_eq!(lines(&session, None).len(), 2);
    assert_eq!(
        paints(&session, None),
        [(LARGE, HousePaint::Troop(TroopKind::Mortar))]
    );
}

#[test]
fn a_drawn_zone_shows_its_edges_and_the_price_of_its_wall() {
    let mut session = session();
    session.key(KeyCode::KeyB);
    session.click(&at(-100.0, -100.0));
    session.click(&at(100.0, -100.0));

    assert_eq!(
        tip(&session, &at(100.0, 0.0)).as_deref(),
        Some("Стена: $524")
    );
    let drawn = lines(&session, Some(&at(100.0, 0.0)));
    assert_eq!(drawn.len(), 2);
    assert!(drawn.iter().all(|line| line.color == LineColor::Zone));

    let crossed = lines(&session, Some(&at(900.0, 0.0)));
    assert_eq!(crossed[1].color, LineColor::Forbidden);
    assert_eq!(
        tip(&session, &at(900.0, 0.0)).as_deref(),
        Some("За пределами участка")
    );
}

#[test]
fn a_zone_too_dear_to_close_is_not_shown_as_allowed() {
    let mut session = session();
    // Two long walls leave $1820.
    session.key(KeyCode::KeyZ);
    for (x, y) in [
        (-390.0, 300.0),
        (390.0, 300.0),
        (-200.0, 350.0),
        (200.0, 350.0),
    ] {
        session.click(&at(x, y));
    }
    session.key(KeyCode::KeyB);
    for (x, y) in [(-250.0, -250.0), (250.0, -250.0), (250.0, 250.0)] {
        session.click(&at(x, y));
    }
    session.click(&at(-250.0, 250.0));
    // Up to here the wall is affordable, with the way back to the first corner it is not.
    let cursor = at(-250.0, 0.0);

    let tip = tip(&session, &cursor).unwrap();
    assert!(tip.ends_with("не хватает денег"), "{tip}");
    assert_eq!(
        lines(&session, Some(&cursor))[1].color,
        LineColor::Forbidden
    );
}

#[test]
fn ranges_keep_their_distance_from_the_walls_of_the_house() {
    let mut session = session();
    session.key(KeyCode::Digit2);
    let house = session.ground().house(LARGE).unwrap().footprint.clone();

    let drawn = lines(&session, Some(&over(LARGE)));

    let range = TroopKind::Mortar.range(10.0);
    assert_eq!(drawn.len(), 2);
    for (line, distance) in drawn.iter().zip([*range.start(), *range.end()]) {
        assert!(line.is_closed);
        for &point in &line.points {
            let to_walls = edges(house.outline()).map(|wall| wall.distance(point));
            let nearest = to_walls.fold(f32::INFINITY, f32::min);
            assert!((nearest - distance).abs() < 0.01, "{nearest}");
        }
    }
}

/// Checks that the only outline keeps this distance from the walls of the large house.
fn assert_one_outline(session: &Session, pointer: Option<&Pointer>, distance: f32) {
    let house = session.ground().house(LARGE).unwrap().footprint.clone();
    let drawn = lines(session, pointer);
    assert_eq!(drawn.len(), 1);
    for &point in &drawn[0].points {
        let to_walls = edges(house.outline()).map(|wall| wall.distance(point));
        let nearest = to_walls.fold(f32::INFINITY, f32::min);
        assert!((nearest - distance).abs() < 0.01, "{nearest}");
    }
}

#[test]
fn every_outline_of_a_garrison_shows_the_range_of_its_house() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    // The house is 10 m high.
    let farthest = *TroopKind::Garrison.range(10.0).end();

    assert_one_outline(&session, Some(&over(LARGE)), farthest);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    assert_one_outline(&session, Some(&over(LARGE)), farthest);
    session.key(KeyCode::KeyC);
    assert_one_outline(&session, None, farthest);
}

#[test]
fn a_gate_is_seen_before_the_click() {
    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::KeyG);
    let near = at(-92.0, 0.0);
    let gates = |shapes: Vec<BarrierShape>| {
        let is_gate = |shape: &&BarrierShape| shape.kind == BarrierLook::Gate;
        shapes.iter().filter(is_gate).count()
    };

    assert_eq!(gates(barriers(&session, Some(&near))), 1);
    assert_eq!(gates(barriers(&session, None)), 0);
    assert_eq!(tip(&session, &near).as_deref(), Some("Ворота, $20"));
    assert_eq!(
        tip(&session, &at(0.0, 0.0)).as_deref(),
        Some("Здесь нет стены")
    );

    session.click(&near);
    assert_eq!(gates(barriers(&session, None)), 1);
}

#[test]
fn the_panel_shows_the_money_the_prices_and_the_warning() {
    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::Space);

    let HudState::Preparation(state) = hud_state(&session) else {
        panic!("not a preparation");
    };
    assert_eq!(state.largest_coverage, 30);
    assert_eq!(state.safe, 100);
    assert_eq!(state.shop.money, session.money());
    assert!(state.message.unwrap().starts_with("Есть зона без ворот"));
    let price = |tool| {
        let prices = &state.shop.prices.0;
        let (_, price) = prices.iter().find(|(priced, _)| *priced == tool).unwrap();
        price.text.as_str()
    };
    assert_eq!(price(Tool::Troop(TroopKind::Garrison)), "$30-$300");
    assert_eq!(price(Tool::Troop(TroopKind::Turret)), "$150");
    assert_eq!(price(Tool::Wall), "$1/м");
}

#[test]
fn the_panel_of_the_battle_and_of_the_result_count_the_living() {
    let mut session = session();
    session.key(KeyCode::Space);
    session.take_report(report(3, 1, false));

    let HudState::Battle(battle) = hud_state(&session) else {
        panic!("not a battle");
    };
    assert_eq!((battle.remaining, battle.zombies), (75, 1));
    assert_eq!(battle.wave, "Волна 1 из 3");
    assert!(battle.shop.is_none());

    session.take_report(report(0, 4, true));
    let HudState::Result(result) = hud_state(&session) else {
        panic!("not a result");
    };
    assert!(!result.is_victory);
    assert_eq!(result.lines, ["Спасено 0% жителей: 0 из 4"]);
}

#[test]
fn the_catchment_is_marked_only_before_the_battle() {
    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::KeyG);
    session.click(&at(-92.0, 0.0));
    let count = |marks: &GroundMarks, mark| marks.marks.iter().filter(|&&own| own == mark).count();

    let before = ground_marks(session.survey(), true);
    let after = ground_marks(session.survey(), false);

    assert!(count(&before, GroundMark::Catchment) > 0);
    assert_eq!(count(&after, GroundMark::Catchment), 0);
    assert_eq!(
        count(&before, GroundMark::Zone),
        count(&after, GroundMark::Zone)
    );
}

#[test]
fn walls_stay_in_sight_while_the_city_of_the_battle_is_being_made() {
    let mut session = session();
    draw_zone(&mut session);
    let planned = barriers(&session, None);
    session.key(KeyCode::Space);
    session.key(KeyCode::Space);

    assert_eq!(barriers(&session, None), planned);
}

fn crates(left: u32, full: u32) -> Option<Supply> {
    Some(Supply {
        left,
        full,
        is_reloading: false,
    })
}

/// A battle in which the city tells that these troops stand.
fn battle_with(troops: Vec<Stationed>) -> Session {
    let mut session = session();
    session.key(KeyCode::Space);
    session.take_report(BattleReport {
        troops,
        ..report(1, 1, false)
    });
    session
}

#[test]
fn in_battle_a_house_tells_what_its_troop_has_left_with_a_tool_and_without() {
    let mut session = battle_with(vec![Stationed {
        supply: crates(3, 5),
        ..Stationed::full(TroopKind::Garrison, LARGE)
    }]);
    let expected = Some(format!(
        "Гарнизон, 8 бойцов, патроны 60%, {}",
        reach(TroopKind::Garrison)
    ));

    assert_eq!(tip(&session, &over(LARGE)), expected);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Depot)));
    assert_eq!(tip(&session, &over(LARGE)), expected);
}

#[test]
fn only_empty_shooters_are_counted_as_out_of_ammunition() {
    let troop = |kind, house, left| Stationed {
        supply: crates(left, 40),
        ..Stationed::full(kind, house)
    };
    let session = battle_with(vec![
        troop(TroopKind::Sniper, LARGE, 0),
        troop(TroopKind::Depot, SMALL, 0),
        troop(TroopKind::Turret, 2, 1),
        Stationed::full(TroopKind::Mortar, 3),
    ]);

    let HudState::Battle(battle) = hud_state(&session) else {
        panic!("not a battle");
    };
    assert_eq!(battle.out_of_ammunition, 1);
}

#[test]
fn a_depot_is_offered_with_its_price_and_range_and_then_tells_it_is_full() {
    let mut session = session();
    session.key(KeyCode::Digit5);

    assert_eq!(tip(&session, &over(LARGE)).as_deref(), Some("Склад, $150"));
    assert_eq!(lines(&session, Some(&over(LARGE))).len(), 1);

    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    assert_eq!(
        tip(&session, &over(LARGE)).as_deref(),
        Some("Склад, ящиков 40 из 40")
    );
    session.key(KeyCode::KeyC);
    assert_eq!(lines(&session, None).len(), 1);
}

/// A session with a zone being drawn through these corners.
fn drawing(corners: &[(f32, f32)]) -> Session {
    let mut session = session();
    session.key(KeyCode::KeyB);
    for &(x, y) in corners {
        session.click(&at(x, y));
    }
    session
}

fn assert_refused(session: &Session, cursor: &Pointer, reason: &str) {
    assert_eq!(tip(session, cursor).as_deref(), Some(reason));
    let drawn = lines(session, Some(cursor));
    assert_eq!(
        drawn.last().map(|line| line.color),
        Some(LineColor::Forbidden)
    );
}

#[test]
fn a_closing_wall_that_would_cross_another_is_told_beforehand() {
    let session = drawing(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);

    assert_refused(&session, &at(100.0, 100.0), "Стены зоны пересекаются");
}

#[test]
fn a_zone_that_would_cover_too_much_is_told_beforehand() {
    let session = drawing(&[(-300.0, -300.0), (300.0, -300.0), (300.0, 300.0)]);
    let cursor = at(-300.0, 300.0);

    assert_refused(&session, &cursor, "Зоны займут больше 30% участка");
}

#[test]
fn over_the_first_corner_the_tip_judges_the_closing_of_the_zone() {
    let session = drawing(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)]);
    // Just past the first corner: a corner here would cross, a click here closes the zone.
    let cursor = at(5.0, -5.0);

    assert!(tip(&session, &cursor).unwrap().starts_with("Стена: $"));
    assert_eq!(lines(&session, Some(&cursor))[1].color, LineColor::Zone);
}

#[test]
fn zones_that_lie_on_each_other_are_counted_once() {
    let mut session = drawing(&[(-200.0, -200.0), (200.0, -200.0), (200.0, 200.0)]);
    session.click(&at(-200.0, 200.0));
    session.key(KeyCode::Enter);
    // The surfaces of the two zones add up to over 30%, the area they cover does not.
    for (x, y) in [(-205.0, -205.0), (205.0, -205.0), (205.0, 205.0)] {
        session.click(&at(x, y));
    }
    let cursor = at(-205.0, 205.0);

    for _ in 0..2 {
        assert!(tip(&session, &cursor).unwrap().starts_with("Стена: $"));
    }
}

#[test]
fn right_after_the_first_corner_no_price_is_told() {
    let session = drawing(&[(0.0, 0.0)]);

    for cursor in [at(0.0, 0.0), at(5.0, -5.0)] {
        assert_eq!(tip(&session, &cursor), None);
        assert!(lines(&session, Some(&cursor)).is_empty());
    }
}

#[test]
fn closing_two_corners_is_told_to_be_refused() {
    let mut session = drawing(&[(0.0, 0.0), (100.0, 0.0)]);
    let cursor = at(5.0, -5.0);
    let reason = "Для зоны нужны хотя бы три угла";

    assert_refused(&session, &cursor, reason);
    session.click(&cursor);
    assert_eq!(message(&session).as_deref(), Some(reason));
}

#[test]
fn in_battle_the_range_is_of_the_troop_the_tip_tells_about() {
    let mut session = battle_with(vec![Stationed::full(TroopKind::Garrison, LARGE)]);
    let without_a_tool = lines(&session, Some(&over(LARGE)));
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Mortar)));

    assert!(tip(&session, &over(LARGE)).unwrap().starts_with("Гарнизон"));
    assert_eq!(lines(&session, Some(&over(LARGE))), without_a_tool);
}

#[test]
fn before_the_battle_an_occupied_house_shows_the_range_of_the_tool() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));
    session.key(KeyCode::Digit2);

    assert_eq!(tip(&session, &over(LARGE)).as_deref(), Some("Дом занят"));
    // A mortar has two circles, the garrison in the house only one.
    assert_eq!(lines(&session, Some(&over(LARGE))).len(), 2);
}

/// A second wave with a wall 40% strong and an empty turret.
fn damaged() -> Session {
    let mut session = session();
    session.key(KeyCode::KeyZ);
    session.click(&at(-10.0, -100.0));
    session.click(&at(-4.0, -100.0));
    session.key(KeyCode::Digit4);
    session.click(&over(LARGE));
    session.key(KeyCode::Space);
    let aftermath = Aftermath {
        troops: vec![(TroopKind::Turret, LARGE)],
        wear: Wear {
            walls: vec![WornPiece {
                edge: session.plan().defences().walls[0],
                kind: Barrier::Wall,
                strength: 0.4,
            }],
            troops: vec![(LARGE, 0)],
        },
        survivors: vec![],
    };
    session.take_report(BattleReport {
        aftermath: Some(aftermath),
        ..report(1000, 0, false)
    });
    let HudState::Result(result) = hud_state(&session) else {
        panic!("not a result");
    };
    assert_eq!(
        result.lines,
        [
            "Спасено 100% жителей: 1000 из 1000",
            "За волну $2000",
            "За выживших $1000"
        ]
    );
    session.next_wave(test_city::ground(), 1);
    session
}

#[test]
fn worn_things_tell_their_price_and_look_worn() {
    let mut session = damaged();

    assert_eq!(
        tip(&session, &at(-7.0, -99.0)).as_deref(),
        Some("Стена, прочность 40%, починить $4")
    );
    assert_eq!(
        tip(&session, &over(LARGE)),
        Some(format!(
            "Турель, без патронов, {}, пополнить $75",
            reach(TroopKind::Turret)
        ))
    );
    let [wall] = barriers(&session, None)[..] else {
        panic!("expected one piece");
    };
    assert_eq!(wall.strength, 0.4);

    let HudState::Preparation(state) = hud_state(&session) else {
        panic!("not a preparation");
    };
    assert_eq!(state.wave, "Волна 2 из 3");
    assert_eq!(state.repair.unwrap().text, "$4");
    assert_eq!(state.refill.unwrap().text, "$75");

    session.button(HudButton::RepairAll);
    session.button(HudButton::RefillAll);
    let HudState::Preparation(state) = hud_state(&session) else {
        panic!("not a preparation");
    };
    assert_eq!((state.repair, state.refill), (None, None));
    assert_eq!(tip(&session, &at(-7.0, -99.0)), None);
}

#[test]
fn a_mending_dearer_than_the_money_left_says_so() {
    let rich = damaged();
    let ground = rich.ground().clone();
    let residents = rich.plan().residents().to_vec();
    let defences = rich.plan().defences().clone();
    let poor = game::Plan::with_money(ground.clone(), residents, defences, 0);
    let session = Session::new(ground, poor, crate::world_clock::Speed::Normal);

    assert_eq!(
        tip(&session, &at(-7.0, -99.0)).as_deref(),
        Some("Стена, прочность 40%, починить $4, не хватает денег")
    );
    assert_eq!(
        tip(&session, &over(LARGE)),
        Some(format!(
            "Турель, без патронов, {}, пополнить $75, не хватает денег",
            reach(TroopKind::Turret)
        ))
    );
}
