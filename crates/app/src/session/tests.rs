mod waves;

use game::BUDGET;
use glam::{Vec2, Vec3};
use sim::defences::Defences;

use super::*;
use crate::test_city::{self, LARGE, SMALL};

/// A session with one resident and nothing built.
pub fn session() -> Session {
    let ground = test_city::ground();
    let plan = Plan::new(ground.clone(), vec![Vec3::new(-50.0, -50.0, 0.0)]);
    Session::new(ground, plan, Speed::Normal)
}

/// The cursor over a place, one metre of which is one point.
pub fn at(x: f32, y: f32) -> Pointer {
    Pointer {
        ground: Vec2::new(x, y),
        house: None,
        metres_per_point: 1.0,
    }
}

pub fn over(house: usize) -> Pointer {
    Pointer {
        house: Some(house),
        ..at(10.0, 10.0)
    }
}

/// Draws a square zone with sides of 200 m with the clicks of a player.
pub fn draw_zone(session: &mut Session) {
    session.key(KeyCode::KeyB);
    for (x, y) in [(-100.0, -100.0), (100.0, -100.0), (100.0, 100.0)] {
        session.click(&at(x, y));
    }
    session.click(&at(-100.0, 100.0));
    session.click(&at(-95.0, -95.0));
}

pub fn report(healthy: usize, zombies: usize, is_over: bool) -> BattleReport {
    BattleReport {
        census: Census {
            healthy,
            zombies,
            ..Census::default()
        },
        troops: vec![],
        barriers: vec![],
        deployed: 0,
        aftermath: is_over.then(Default::default),
    }
}

#[test]
fn clicks_at_the_corners_and_at_the_first_one_again_make_a_zone() {
    let mut session = session();
    let revision = session.revision();

    draw_zone(&mut session);

    assert_eq!(session.plan().defences().zones.len(), 1);
    assert!(session.builder().corners().is_empty());
    assert_eq!(session.builder().tool(), Some(Tool::Zone));
    assert!(session.money() < 2300);
    assert!(session.revision() > revision);
    assert!(session.coverage() > 0.03);
}

#[test]
fn enter_closes_a_zone_and_two_corners_are_not_enough() {
    let mut session = session();
    session.key(KeyCode::KeyB);
    session.click(&at(0.0, -100.0));
    session.click(&at(100.0, -100.0));

    session.key(KeyCode::Enter);
    assert_eq!(session.notice(), Some(Notice::Refused(Refusal::NotAZone)));
    assert_eq!(session.builder().corners().len(), 2);

    session.click(&at(100.0, -200.0));
    session.key(KeyCode::Enter);
    assert_eq!(session.plan().defences().zones.len(), 1);
    assert_eq!(session.notice(), None);
}

#[test]
fn a_right_click_takes_back_corners_and_then_the_tool() {
    let mut session = session();
    session.key(KeyCode::KeyB);
    session.click(&at(0.0, 0.0));
    session.click(&at(50.0, 0.0));

    session.right_click(&at(0.0, 0.0));
    assert_eq!(session.builder().corners(), [Vec2::ZERO]);
    session.right_click(&at(0.0, 0.0));
    assert_eq!(session.builder().tool(), Some(Tool::Zone));
    session.right_click(&at(0.0, 0.0));
    assert_eq!(session.builder().tool(), None);
}

#[test]
fn the_same_key_or_button_and_escape_put_the_tool_away() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    assert_eq!(
        session.builder().tool(),
        Some(Tool::Troop(TroopKind::Sniper))
    );
    session.key(KeyCode::Digit3);
    assert_eq!(session.builder().tool(), None);

    session.button(HudButton::Tool(Tool::Gate));
    session.button(HudButton::Tool(Tool::Gate));
    assert_eq!(session.builder().tool(), None);

    session.key(KeyCode::KeyZ);
    session.key(KeyCode::Escape);
    assert_eq!(session.builder().tool(), None);
}

#[test]
fn two_clicks_make_a_wall_and_a_right_click_sells_it() {
    let mut session = session();
    session.key(KeyCode::KeyZ);
    session.click(&at(-100.0, -100.0));
    session.click(&at(0.0, -100.0));

    assert_eq!(session.plan().defences().walls.len(), 1);
    assert_eq!(session.money(), BUDGET - 100);
    assert_eq!(session.builder().wall_start(), None);

    session.key(KeyCode::Escape);
    session.right_click(&at(-50.0, -90.0));
    assert_eq!(session.money(), BUDGET);
}

#[test]
fn a_troop_is_placed_on_a_house_and_sold_for_the_full_price() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));
    assert_eq!(session.money(), BUDGET - 8 * 15);

    session.click(&over(LARGE));
    assert_eq!(session.notice(), Some(Notice::Refused(Refusal::HouseTaken)));
    session.key(KeyCode::Escape);
    session.right_click(&over(LARGE));
    assert_eq!(session.money(), BUDGET);
    assert!(session.troops().is_empty());
}

#[test]
fn everything_can_be_sold_at_once() {
    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));

    session.button(HudButton::SellAll);

    assert_eq!(session.plan().defences(), &Defences::default());
    assert_eq!(session.money(), BUDGET);
}

#[test]
fn a_zone_without_gates_is_warned_about_once_before_the_start() {
    let mut session = session();
    draw_zone(&mut session);

    assert_eq!(session.key(KeyCode::Space), None);
    assert_eq!(session.notice(), Some(Notice::NoGates));
    // Taking a tool does not take the warning back.
    session.key(KeyCode::Digit1);
    assert_eq!(session.key(KeyCode::Space), Some(Command::Start));
    assert!(matches!(session.stage(), Stage::Battle(_)));
    assert_eq!(session.builder().tool(), None);
}

#[test]
fn a_changed_plan_is_warned_about_again() {
    let mut session = session();
    draw_zone(&mut session);
    session.button(HudButton::Ready);
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));

    assert_eq!(session.button(HudButton::Ready), None);
}

#[test]
fn a_start_without_defences_or_with_gates_is_immediate() {
    assert_eq!(session().key(KeyCode::Space), Some(Command::Start));

    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::KeyG);
    session.click(&at(-92.0, 0.0));
    assert_eq!(session.plan().defences().gates.len(), 1);
    assert_eq!(session.key(KeyCode::Space), Some(Command::Start));
}

#[test]
fn keys_in_battle_change_time_and_not_the_tool() {
    let mut session = session();
    session.key(KeyCode::Space);

    session.key(KeyCode::Digit3);
    assert_eq!(session.clock.speed(), Some(Speed::Quadruple));
    session.key(KeyCode::Space);
    assert_eq!(session.clock.speed(), None);
    session.key(KeyCode::KeyB);
    assert_eq!(session.builder().tool(), None);
}

#[test]
fn troops_are_bought_in_battle_with_the_money_left() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));
    session.button(HudButton::Ready);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Turret)));

    // The house is taken until the city tells that its troop is lost.
    assert_eq!(session.click(&over(LARGE)), None);
    assert_eq!(session.notice(), Some(Notice::Refused(Refusal::HouseTaken)));
    assert_eq!(session.click(&over(SMALL)), None);

    session.take_report(report(1, 1, false));
    assert_eq!(
        session.click(&over(LARGE)),
        Some(Command::Deploy(TroopKind::Turret, LARGE))
    );
    assert_eq!(session.money(), BUDGET - 60 - 150);
    assert_eq!(
        session.troops(),
        [Stationed::full(TroopKind::Turret, LARGE)]
    );
    // The city has not heard about it yet.
    assert_eq!(session.click(&over(LARGE)), None);

    session.take_report(BattleReport {
        deployed: 1,
        troops: vec![Stationed::full(TroopKind::Turret, LARGE)],
        ..report(1, 1, false)
    });
    assert_eq!(
        session.troops(),
        [Stationed::full(TroopKind::Turret, LARGE)]
    );

    session.button(HudButton::OpenTroops);
    assert_eq!(session.builder().tool(), None);
}

#[test]
fn the_end_shows_the_result_and_a_restart_brings_the_plan_back() {
    let mut session = session();
    draw_zone(&mut session);
    session.key(KeyCode::Escape);
    let money = session.money();
    session.button(HudButton::Ready);
    session.button(HudButton::Ready);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Sniper)));
    session.click(&over(LARGE));

    session.take_report(report(1, 0, true));
    let Stage::Result(_, outcome) = session.stage() else {
        panic!("the game has not ended");
    };
    assert!(outcome.is_victory);
    assert_eq!(session.key(KeyCode::Space), None);
    assert_eq!(session.click(&over(LARGE)), None);

    assert_eq!(session.button(HudButton::Restart), Some(Command::Restart));
    assert!(matches!(session.stage(), Stage::Preparation));
    assert_eq!(session.plan().defences().zones.len(), 1);
    assert_eq!(session.money(), money);
    assert!(session.troops().is_empty());
}

#[test]
fn a_click_pins_the_card_of_a_troop_and_a_click_beside_or_escape_puts_it_away() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));
    assert_eq!(session.pinned(), None, "the click has bought the troop");
    session.key(KeyCode::Escape);
    session.click(&over(SMALL));
    assert_eq!(session.pinned(), None, "nobody lives there");

    session.click(&over(LARGE));
    assert_eq!(session.pinned().map(|troop| troop.house), Some(LARGE));
    session.click(&at(300.0, 0.0));
    assert_eq!(session.pinned(), None);

    session.click(&over(LARGE));
    session.key(KeyCode::Digit1);
    session.key(KeyCode::Escape);
    assert!(session.pinned().is_some(), "the tool goes first");
    session.key(KeyCode::Escape);
    assert_eq!(session.pinned(), None);
}

#[test]
fn a_new_troop_in_a_sold_house_does_not_bring_the_old_card_back() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    session.click(&over(LARGE));
    assert!(session.pinned().is_some());

    session.right_click(&over(LARGE));
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));

    assert_eq!(session.troops().len(), 1);
    assert_eq!(session.pinned(), None);
}

#[test]
fn a_pinned_card_goes_into_the_battle_and_ends_with_its_troop() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));
    session.key(KeyCode::Escape);
    session.click(&over(LARGE));
    session.key(KeyCode::Space);
    assert!(session.pinned().is_some());

    session.take_report(report(1, 1, false));
    assert_eq!(session.pinned(), None);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Turret)));
    session.click(&over(LARGE));
    assert_eq!(session.pinned(), None, "the new troop is another one");

    session.button(HudButton::OpenTroops);
    session.click(&over(LARGE));
    assert!(session.pinned().is_some());
    session.button(HudButton::Restart);
    assert_eq!(session.pinned(), None);
}

#[test]
fn heights_and_ranges_are_shown_before_and_in_the_battle() {
    let mut session = session();
    session.key(KeyCode::KeyH);
    assert!(session.are_heights_shown() && !session.are_ranges_shown());
    session.button(HudButton::ShowHeights);
    assert!(!session.are_heights_shown());

    session.key(KeyCode::Space);
    session.key(KeyCode::KeyH);
    session.key(KeyCode::KeyC);
    assert!(session.are_heights_shown() && session.are_ranges_shown());
}
