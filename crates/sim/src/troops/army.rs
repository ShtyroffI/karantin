//! All troops of the player, fighting together.

use super::shooting::{self, Shell};
use super::{BattleEvent, Troop, TroopKind, supply};
use crate::person::Person;
use crate::random::Random;
use crate::skyline::Skyline;

/// All troops of the player and their shells in the air.
#[derive(Default)]
pub(crate) struct Army {
    pub(super) troops: Vec<Troop>,
    shells: Vec<Shell>,
}

impl Army {
    pub fn troops(&self) -> &[Troop] {
        &self.troops
    }

    /// Only one troop fits in a house.
    pub fn deploy(&mut self, troop: Troop) -> bool {
        let is_free = self.troops.iter().all(|other| other.house != troop.house);
        if is_free {
            self.troops.push(troop);
        }
        is_free
    }

    /// Troops of these houses have only this much of their supply left.
    pub fn keep_supplies(&mut self, supplies: &[(usize, u32)]) {
        for troop in &mut self.troops {
            let kept = supplies.iter().find(|(house, _)| *house == troop.house);
            if let Some(&(_, left)) = kept {
                troop.stock.keep(left);
            }
        }
    }

    pub fn hit(&mut self, troop: usize, seconds: f32) {
        self.troops[troop].hit(seconds);
    }

    /// Removes the troops whose houses were taken. Tells whether there were any.
    pub fn bury(&mut self) -> bool {
        let before = self.troops.len();
        self.troops.retain(|troop| troop.strength > 0.0);
        self.troops.len() < before
    }

    /// Everyone shoots for some seconds, depots send crates, and the shells in the air fly on.
    pub fn fight(
        &mut self,
        seconds: f32,
        people: &mut [Person],
        skyline: &Skyline,
        random: &mut Random,
    ) -> Vec<BattleEvent> {
        let mut events = shooting::land_shells(&mut self.shells, people);
        supply::deliver(&mut self.troops, seconds);
        for troop in &mut self.troops {
            let shells = &mut self.shells;
            fire(troop, seconds, people, skyline, random, shells, &mut events);
        }
        events
    }
}

/// One troop shoots for some seconds, if it can and sees somebody.
fn fire(
    troop: &mut Troop,
    seconds: f32,
    people: &mut [Person],
    skyline: &Skyline,
    random: &mut Random,
    shells: &mut Vec<Shell>,
    events: &mut Vec<BattleEvent>,
) {
    troop.stock.pass(seconds);
    let ready = troop.stock.ready();
    if ready == 0 {
        return;
    }
    let shots = troop.take_shots(seconds).min(ready);
    if shots == 0 {
        return;
    }
    let fired = if troop.kind == TroopKind::Mortar {
        shooting::launch(troop, people, random, shells)
    } else {
        shooting::shoot(troop, shots, people, skyline, random, events)
    };
    if fired == 0 {
        troop.wait(seconds);
    } else {
        troop.stock.spend(fired);
    }
}
