use sim::defences::edges;
use winit::keyboard::KeyCode;

use super::*;
use crate::session::tests::{at, draw_zone, over, report, session};
use crate::test_city::{LARGE, SMALL};

#[test]
fn the_tip_of_a_troop_tool_tells_the_price_or_why_not() {
    let mut session = session();
    session.key(KeyCode::Digit1);

    let allowed = over(LARGE);
    assert_eq!(
        tip(&session, &allowed).as_deref(),
        Some("Гарнизон, 8 бойцов, $120")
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
        Some("Миномёт, $200")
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
    session.key(KeyCode::KeyB);
    for (x, y) in [(-390.0, -390.0), (390.0, -390.0), (390.0, 390.0)] {
        session.click(&at(x, y));
    }
    session.click(&at(-390.0, 390.0));
    // Up to here the wall is affordable, with the way back to the first corner it is not.
    let cursor = at(-390.0, 0.0);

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

    let range = TroopKind::Mortar.range();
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
    assert!(battle.shop.is_none());

    session.take_report(report(0, 4, true));
    let HudState::Result(result) = hud_state(&session) else {
        panic!("not a result");
    };
    assert!(!result.is_victory);
    assert_eq!((result.saved, result.all_people), (0, 4));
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
