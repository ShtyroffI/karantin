use sim::barriers::Barrier;
use sim::crowd::Aftermath;
use sim::defences::{Wear, WornPiece};
use sim::troops::{Loaded, Supply};
use winit::keyboard::KeyCode;

use render::BarrierLook;

use super::*;
use crate::battle::{BattleReport, Stationed};
use crate::hud::HudButton;
use crate::session::tests::{at, draw_zone, over, report, session};
use crate::test_city::{self, LARGE, SMALL};

/// The line beside the cursor.
fn tip(session: &Session, pointer: &Pointer) -> Option<String> {
    match super::tip(session, pointer)? {
        Tip::Text(text) => Some(text),
        Tip::Card(card) => panic!("a card instead of a line: {card:?}"),
    }
}

/// The card beside the cursor.
fn hovered_card(session: &Session, pointer: &Pointer) -> CardState {
    match super::tip(session, pointer) {
        Some(Tip::Card(card)) => card,
        other => panic!("no card: {other:?}"),
    }
}

/// The value of this row of a card.
fn value<'a>(card: &'a CardState, name: &str) -> Option<&'a str> {
    let row = card.rows.iter().find(|row| row.name == name);
    row.map(|row| row.value.as_str())
}

/// What is told about the range from the large house, which is 10 m high.
fn told_range(kind: TroopKind) -> String {
    words::range(kind, 10.0)
}

fn reach_from_large(kind: TroopKind) -> Reach {
    Reach {
        kind,
        house: LARGE,
        range: kind.range(10.0),
    }
}

#[test]
fn the_tip_of_a_troop_tool_tells_the_price_or_why_not() {
    let mut session = session();
    session.key(KeyCode::Digit1);

    let allowed = over(LARGE);
    assert_eq!(
        tip(&session, &allowed),
        Some(format!(
            "Гарнизон, 8 бойцов, $120, бьёт на {}",
            told_range(TroopKind::Garrison)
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
fn without_a_tool_a_house_with_a_troop_shows_its_card_and_its_range() {
    let mut session = session();
    session.key(KeyCode::Digit2);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    let mortar = reach_from_large(TroopKind::Mortar);

    let card = hovered_card(&session, &over(LARGE));
    assert_eq!(card.title, "Миномёт");
    assert_eq!(card.bar.part, 1.0);
    assert_eq!(value(&card, "Магазин"), None);
    assert_eq!(value(&card, "Мины"), Some("12 из 12"));
    assert_eq!(value(&card, "Дальность"), Some("100-500 м"));
    assert_eq!(value(&card, "Стоимость"), Some("$200"));
    assert_eq!(card.refill, None);
    assert_eq!(
        hovered_range(&session, Some(&over(LARGE))),
        Some(mortar.clone())
    );
    assert_eq!(hovered_range(&session, None), None);
    assert!(ranges(&session).is_empty());

    session.key(KeyCode::KeyC);
    assert_eq!(ranges(&session), [mortar]);
    assert_eq!(
        paints(&session, None),
        [(LARGE, HousePaint::Troop(TroopKind::Mortar))]
    );
}

#[test]
fn a_pinned_card_stays_and_its_house_is_outlined_at_the_roof() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    assert_eq!(pinned_card(&session), None);
    assert!(lines(&session, None).is_empty());

    session.click(&over(LARGE));

    let card = pinned_card(&session).unwrap();
    assert_eq!(card.title, "Гарнизон, 8 бойцов");
    assert_eq!(value(&card, "Магазин"), Some("240 из 240"));
    assert_eq!(value(&card, "Стрельба"), Some("8 × 51 в минуту"));
    let [roof] = &lines(&session, None)[..] else {
        panic!("expected one outline");
    };
    assert_eq!((roof.color, roof.height), (LineColor::Roof, 10.0));
    // The same card is not shown twice.
    assert_eq!(super::tip(&session, &over(LARGE)), None);

    session.key(KeyCode::Escape);
    assert!(lines(&session, None).is_empty());
    session.key(KeyCode::KeyH);
    assert_eq!(
        lines(&session, None).len(),
        1,
        "it stands out among heights"
    );
}

#[test]
fn the_scale_of_heights_tells_the_tallest_house_of_the_arena_and_the_range_it_gives() {
    let mut session = session();
    assert_eq!(legend(&session), None);
    session.key(KeyCode::KeyH);

    let legend = legend(&session).unwrap();

    assert_eq!(legend.tallest, "самый высокий 10 м");
    let steps = legend.steps.iter();
    let told: Vec<_> = steps
        .map(|step| (step.metres.as_str(), step.bonus.as_str()))
        .collect();
    assert_eq!(told[..3], [("4", "+0"), ("7", "+2"), ("10", "+8")]);
    assert_eq!(told[7], ("100", "+60"));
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
        magazine: None,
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
fn in_battle_a_house_shows_what_its_troop_has_left_with_a_tool_and_without() {
    let mut session = battle_with(vec![Stationed {
        supply: Some(Supply {
            left: 300,
            full: 720,
            magazine: Some(Loaded {
                shots: 60,
                size: 240,
                reload: None,
            }),
        }),
        strength: 0.504,
        ..Stationed::full(TroopKind::Garrison, LARGE)
    }]);

    let card = hovered_card(&session, &over(LARGE));
    assert_eq!(card.bar.part, 0.25);
    assert_eq!(value(&card, "Магазин"), Some("60 из 240"));
    assert_eq!(value(&card, "Патроны"), Some("300 из 720"));
    assert_eq!(value(&card, "Прочность дома"), Some("51%"));
    assert_eq!(
        value(&card, "Дальность"),
        Some(told_range(TroopKind::Garrison).as_str())
    );
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Depot)));
    assert_eq!(hovered_card(&session, &over(LARGE)), card);
}

#[test]
fn the_bar_of_a_reload_grows_to_what_the_last_magazine_will_hold() {
    let part = |left, passed| {
        let supply = Supply {
            left,
            full: 400,
            magazine: Some(Loaded {
                shots: 0,
                size: 100,
                reload: Some(passed),
            }),
        };
        let session = battle_with(vec![Stationed {
            supply: Some(supply),
            ..Stationed::full(TroopKind::Turret, LARGE)
        }]);
        let card = hovered_card(&session, &over(LARGE));
        assert!(card.bar.is_reloading);
        assert_eq!(value(&card, "Лента"), Some("перезарядка"));
        card.bar.part
    };

    assert_eq!(
        [part(300, 0.0), part(300, 0.5), part(300, 1.0)],
        [0.0, 0.5, 1.0]
    );
    assert_eq!(part(40, 0.5), 0.2);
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
fn a_depot_is_offered_with_its_price_and_range_and_then_counts_its_crates() {
    let mut session = session();
    session.key(KeyCode::Digit5);
    let depot = reach_from_large(TroopKind::Depot);

    assert_eq!(
        tip(&session, &over(LARGE)).as_deref(),
        Some("Склад, $150, возит на 150 м")
    );
    assert_eq!(
        hovered_range(&session, Some(&over(LARGE))),
        Some(depot.clone())
    );

    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    let card = hovered_card(&session, &over(LARGE));
    assert_eq!(value(&card, "Ящики"), Some("40 из 40"));
    assert_eq!(value(&card, "Меткость"), None);
    assert_eq!(value(&card, "Стрельба"), None);
    session.key(KeyCode::KeyC);
    assert_eq!(ranges(&session), [depot]);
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
fn in_battle_the_range_is_of_the_troop_the_card_tells_about() {
    let mut session = battle_with(vec![Stationed::full(TroopKind::Garrison, LARGE)]);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Mortar)));

    let card = hovered_card(&session, &over(LARGE));
    assert_eq!(card.kind, TroopKind::Garrison);
    assert_eq!(
        hovered_range(&session, Some(&over(LARGE))),
        Some(reach_from_large(TroopKind::Garrison))
    );
}

#[test]
fn before_the_battle_an_occupied_house_shows_the_range_of_the_tool() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));
    session.key(KeyCode::Digit2);

    assert_eq!(tip(&session, &over(LARGE)).as_deref(), Some("Дом занят"));
    assert_eq!(
        hovered_range(&session, Some(&over(LARGE))),
        Some(reach_from_large(TroopKind::Mortar))
    );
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
    let card = hovered_card(&session, &over(LARGE));
    assert_eq!(value(&card, "Патроны"), Some("0 из 400"));
    assert_eq!(card.bar.part, 0.0);
    assert_eq!(card.refill.unwrap().text, "$75");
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
    let refill = hovered_card(&session, &over(LARGE)).refill;
    assert!(!refill.unwrap().is_affordable);
}
