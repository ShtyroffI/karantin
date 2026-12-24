//! How zombies hunt people and break what is in their way.

use glam::Vec2;

use super::{Crowd, Deed, STEP_TIME};
use crate::grid::CELL;
use crate::knob::Knob;
use crate::person::{Health, Person};
use crate::walk_map::Walker;

/// How many times faster zombies run than before the bite.
pub static ZOMBIE_HASTE: Knob = Knob::new(1.25);
/// All zombies march to far survivors at one speed, so that they stay a horde.
/// Metres per second of city time for a haste of 1.
const ZOMBIE_MARCH: f32 = 2.0;
/// Zombies reach this far, in metres. More than people keep apart, or a push would save them.
const BITE_REACH: f32 = 1.6;
/// Closer than this zombies run straight at people, in metres.
pub(super) const ATTACK_REACH: f32 = 8.0;

impl Person {
    /// Whether a zombie here can bite somebody at `place`.
    pub(super) fn reaches(&self, place: Vec2) -> bool {
        self.ground().distance(place) <= BITE_REACH
    }
}

impl Crowd {
    /// Runs to the people in sight and bites them. Breaks walls and storms houses with soldiers
    /// on the way. Without prey in sight marches to the nearest survivors, however far.
    pub(super) fn hunting_step(&self, person: &Person) -> (Vec2, Option<Deed>) {
        let haste = ZOMBIE_HASTE.get();
        let position = person.ground();
        let run = person.running_speed * haste;
        if self.hunt.sees_people(position) {
            if let Some(victim) = self.nearest_healthy(position) {
                let victim_place = self.people[victim].ground();
                let to_victim = victim_place - position;
                let bite = person.reaches(victim_place).then_some(Deed::Bite(victim));
                return (to_victim.clamp_length_max(run), bite);
            }
            if let Some(troop) = self.troop_beside(position) {
                return (Vec2::ZERO, Some(Deed::Storm(troop)));
            }
        }
        let cell = self.map.open_cell_at(position);
        let to_prey = cell.and_then(|cell| self.hunt.way_to_people(&self.map, cell));
        let to_far = || cell.and_then(|cell| self.hunt.way_to_survivors(&self.map, cell));
        let step = to_prey
            .map(|direction| direction * run)
            .or_else(|| to_far().map(|direction| direction * haste * ZOMBIE_MARCH * STEP_TIME));
        if let Some(step) = step {
            let piece = self.piece_ahead(position, step.normalize_or_zero());
            return (step, piece.map(Deed::Break));
        }
        let (direction, deed) = self.walk(person);
        (direction * person.walking_speed, deed)
    }

    /// Whoever is caught in a gate falls out of it, or the gate would keep them forever.
    pub(super) fn infect(&mut self, victim: usize, zombie: usize) {
        // Another zombie may have been faster in this step.
        if self.people[victim].health != Health::Healthy {
            return;
        }
        self.bite(victim);
        let place = self.people[victim].ground();
        if self.map.cell_for(Walker::Infected, place).is_none() {
            self.people[victim].position = self.people[zombie].position;
        }
    }

    /// Only those to whom a zombie can run straight.
    fn nearest_healthy(&self, position: Vec2) -> Option<usize> {
        let mut nearest = None;
        let mut smallest_distance = f32::INFINITY;
        self.healthy.for_each_near(position, |index, _| {
            let person = &self.people[index];
            let distance = person.ground().distance(position);
            if distance < smallest_distance
                && self
                    .map
                    .is_way_open(Walker::Infected, position, person.ground())
            {
                nearest = Some(index);
                smallest_distance = distance;
            }
        });
        nearest
    }

    /// The house with soldiers whose door is beside the zombie.
    fn troop_beside(&self, position: Vec2) -> Option<usize> {
        let cell = self.map.open_cell_at(position)?;
        let is_beside = |doorstep: &[usize]| doorstep.binary_search(&cell).is_ok();
        let troops = self.army.troops();
        troops.iter().position(|troop| is_beside(troop.doorstep()))
    }

    /// The piece of wall right in front of the zombie, if there is one.
    fn piece_ahead(&self, position: Vec2, direction: Vec2) -> Option<usize> {
        let ahead = direction * CELL;
        // A zombie at a corner touches the wall only with a side.
        let steps = [
            ahead,
            Vec2::new(ahead.x, 0.0),
            Vec2::new(0.0, ahead.y),
            ahead * 2.0,
        ];
        steps.into_iter().find_map(|step| {
            let cell = self.map.grid().cell_at(position + step)?;
            self.barriers.piece_at(cell)
        })
    }
}
