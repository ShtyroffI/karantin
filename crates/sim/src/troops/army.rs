//! All troops of the player, fighting together.

use glam::Vec2;

use super::shooting::{self, Shell};
use super::{BattleEvent, Troop, TroopKind, supply};
use crate::person::{Health, Person};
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
        // Collected once, because every shooter without a target looks around at every step.
        let zombies: Vec<(usize, Vec2)> = people
            .iter()
            .enumerate()
            .filter(|(_, person)| person.health == Health::Zombie)
            .map(|(index, person)| (index, person.ground()))
            .collect();
        for troop in &mut self.troops {
            troop.stock.pass(seconds);
            let ready = troop.stock.ready();
            if ready == 0 {
                continue;
            }
            let shots = troop.take_shots(seconds).min(ready);
            if shots == 0 {
                continue;
            }
            let fired = if troop.kind == TroopKind::Mortar {
                shooting::launch(troop, &zombies, people, random, &mut self.shells)
            } else {
                shooting::shoot(troop, shots, &zombies, people, skyline, random, &mut events)
            };
            if fired == 0 {
                troop.wait(seconds);
            } else {
                troop.stock.spend(fired);
            }
        }
        events
    }
}
