//! The way through the three waves and the repairs between them.

use game::{BUDGET, WAVES};
use sim::barriers::Barrier;
use sim::crowd::{Aftermath, STEPS_PER_SECOND};
use sim::defences::{Wear, WornPiece};

use super::*;
use crate::defence::battle_crowd;

/// Ends the battle with this many healthy people left in a city of this many.
fn finish(session: &mut Session, healthy: usize, residents: usize, wear: Wear) {
    let troops = session.plan().defences().troops.clone();
    let dead = residents - healthy;
    session.take_report(BattleReport {
        census: Census {
            healthy,
            dead,
            ..Census::default()
        },
        aftermath: Some(Aftermath {
            troops,
            wear,
            survivors: vec![Vec3::ZERO; healthy],
        }),
        ..report(healthy, 0, false)
    });
}

/// Wins the wave at hand with this many saved and goes on.
fn win_and_go_on(session: &mut Session, saved: usize) {
    session.key(KeyCode::Space);
    session.key(KeyCode::Space);
    finish(session, saved, session.wave().residents(), Wear::default());
    assert_eq!(session.button(HudButton::Next), Some(Command::NextWave));
    session.next_wave(test_city::ground(), 1);
}

#[test]
fn three_won_waves_lead_to_the_end_and_back_to_the_start() {
    let mut session = session();
    session.key(KeyCode::Digit3);
    session.click(&over(LARGE));
    let spent = BUDGET - session.money();

    let mut money = session.money();
    for (saved, number) in [(1000, 2), (2000, 3)] {
        let reward = WAVES[number - 2].reward().unwrap() + saved as u32;
        let revision = session.revision();
        win_and_go_on(&mut session, saved);

        money += reward;
        assert!(matches!(session.stage(), Stage::Preparation));
        assert_eq!(session.wave_number(), number);
        assert_eq!(session.money(), money);
        assert_eq!(
            session.plan().residents().len(),
            WAVES[number - 1].residents()
        );
        // The survivors stay where they stood.
        assert_eq!(session.plan().residents()[saved - 1], Vec3::ZERO);
        assert_eq!(session.plan().defences().troops.len(), 1);
        assert!(session.revision() > revision);
    }

    session.key(KeyCode::Space);
    finish(&mut session, 5000, WAVES[2].residents(), Wear::default());
    assert_eq!(session.reward(), None);
    assert_eq!(session.button(HudButton::Next), None);
    assert_eq!(session.button(HudButton::NewGame), Some(Command::StartOver));

    session.start_over(test_city::ground(), 1);
    assert!(matches!(session.stage(), Stage::Preparation));
    assert_eq!((session.wave_number(), session.money()), (1, BUDGET));
    assert_eq!(session.plan().defences(), &Defences::default());
    assert!(spent > 0);
}

#[test]
fn a_lost_wave_is_played_again_with_the_same_money_and_defences() {
    let mut session = session();
    session.key(KeyCode::Digit1);
    session.click(&over(LARGE));
    win_and_go_on(&mut session, 1000);
    let (money, defences) = (session.money(), session.plan().defences().clone());
    let residents = session.plan().residents().to_vec();

    session.key(KeyCode::Space);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Depot)));
    session.click(&over(SMALL));
    finish(&mut session, 0, WAVES[1].residents(), Wear::default());

    assert_eq!(session.reward(), None);
    assert_eq!(session.button(HudButton::Next), None);
    assert_eq!(session.button(HudButton::Restart), Some(Command::Restart));
    assert_eq!(session.wave_number(), 2);
    assert_eq!(session.money(), money);
    assert_eq!(session.plan().defences(), &defences);
    assert_eq!(session.plan().residents(), residents);
}

#[test]
fn a_troop_bought_at_the_last_moment_goes_on_to_the_next_wave() {
    let mut session = session();
    session.key(KeyCode::Space);
    session.button(HudButton::OpenTroops);
    session.button(HudButton::Tool(Tool::Troop(TroopKind::Sniper)));
    session.click(&over(LARGE));
    let money = session.money();
    finish(&mut session, 1000, 3000, Wear::default());

    session.next_wave(test_city::ground(), 1);

    assert_eq!(
        session.plan().defences().troops,
        [(TroopKind::Sniper, LARGE)]
    );
    assert_eq!(session.money(), money + 2000 + 1000);
}

/// The second wave with a wall of 100 m half broken in one piece and an empty turret.
fn damaged() -> Session {
    let mut session = session();
    session.key(KeyCode::KeyZ);
    session.click(&at(-100.0, -100.0));
    session.click(&at(0.0, -100.0));
    session.key(KeyCode::Digit4);
    session.click(&over(LARGE));
    session.key(KeyCode::Space);
    let wear = Wear {
        walls: vec![WornPiece {
            edge: session.plan().defences().walls[0],
            kind: Barrier::Wall,
            strength: 0.4,
        }],
        troops: vec![(LARGE, 0)],
    };
    finish(&mut session, 1000, 3000, wear);
    session.next_wave(test_city::ground(), 1);
    session
}

#[test]
fn a_click_without_a_tool_repairs_the_wall_and_the_button_of_the_card_refills() {
    let mut session = damaged();
    let money = session.money();
    let wall = at(-50.0, -97.0);
    assert_eq!(session.repair_offer(&wall).unwrap().price, 60);

    session.click(&wall);
    assert_eq!(session.money(), money - 60);
    assert_eq!(session.repair_offer(&wall), None);

    session.button(HudButton::Refill);
    session.click(&over(LARGE));
    assert_eq!(session.money(), money - 60, "a click only shows the card");
    session.button(HudButton::Refill);
    assert_eq!(session.money(), money - 60 - 75);
    assert!(session.plan().defences().wear.troops.is_empty());
}

#[test]
fn the_buttons_mend_everything_in_the_preparation_only() {
    let mut session = damaged();
    let money = session.money();

    session.button(HudButton::RepairAll);
    session.button(HudButton::RefillAll);
    assert_eq!(session.money(), money - 60 - 75);
    assert_eq!(session.plan().defences().wear, Wear::default());

    let mut session = damaged();
    session.key(KeyCode::Space);
    let wear = session.plan().defences().wear.clone();
    session.button(HudButton::RepairAll);
    assert_eq!(session.plan().defences().wear, wear);
}

#[test]
fn the_battle_starts_with_what_the_troops_have_left() {
    let session = damaged();

    let [troop] = session.troops()[..] else {
        panic!("expected one troop");
    };
    assert!(troop.is_out_of_ammunition());
}

#[test]
fn the_battle_has_the_outbreaks_of_its_wave() {
    let mut session = session();
    win_and_go_on(&mut session, 1000);
    let mut crowd = battle_crowd(&session, 1)();

    // The outbreak starts after ten seconds, and nobody has turned yet.
    for _ in 0..=10 * STEPS_PER_SECOND {
        crowd.step();
    }

    assert_eq!(session.wave().outbreaks, 2);
    assert_eq!(
        crowd.census().bitten,
        2 * sim::crowd::FIRST_INFECTED.get() as usize
    );
}
