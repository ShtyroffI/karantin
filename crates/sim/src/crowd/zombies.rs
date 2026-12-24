//! How zombies hunt people and break what is in their way.

use glam::Vec2;

use super::{CLOCK_STEP, Crowd, STEP_TIME};
use crate::grid::CELL;
use crate::person::Health;
use crate::walk_map::Walker;

/// All zombies march to far survivors at one speed, so that they stay a horde.
/// Metres per second of city time.
const ZOMBIE_MARCH: f32 = 2.5;
/// How many times faster zombies run than before the bite.
const ZOMBIE_HASTE: f32 = 1.25;
/// Zombies reach this far, in metres. More than people keep apart, or a push would save them.
const BITE_REACH: f32 = 1.6;
/// Closer than this zombies run straight at people, in metres.
pub(super) const ATTACK_REACH: f32 = 8.0;

impl Crowd {
    /// Runs to the people in sight and bites them. Breaks walls and storms houses with soldiers
    /// on the way. Without prey in sight marches to the nearest survivors, however far.
    pub(super) fn hunting_step(&mut self, index: usize) -> Vec2 {
        const MARCH: f32 = ZOMBIE_MARCH * STEP_TIME;
        let position = self.people[index].ground();
        let run = self.people[index].running_speed * ZOMBIE_HASTE;
        if self.hunt.sees_people(position) {
            if let Some(victim) = self.nearest_healthy(position) {
                let to_victim = self.people[victim].ground() - position;
                if to_victim.length() <= BITE_REACH {
                    self.infect(victim, index);
                }
                return to_victim.clamp_length_max(run);
            }
            if self.storm(position) {
                return Vec2::ZERO;
            }
        }
        let cell = self.map.open_cell_at(position);
        let to_prey = cell.and_then(|cell| self.hunt.way_to_people(&self.map, cell));
        let to_far = || cell.and_then(|cell| self.hunt.way_to_survivors(&self.map, cell));
        let step = to_prey
            .map(|direction| direction * run)
            .or_else(|| to_far().map(|direction| direction * MARCH));
        if let Some(step) = step {
            self.break_through(position, step.normalize_or_zero());
            return step;
        }
        self.walk(index) * self.people[index].walking_speed
    }

    /// Whoever is caught in a gate falls out of it, or the gate would keep them forever.
    fn infect(&mut self, victim: usize, zombie: usize) {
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
            // Another zombie may have been faster in this step.
            if person.health == Health::Healthy
                && distance < smallest_distance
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

    /// Works on the door of the house with soldiers beside the zombie. `false` without one.
    fn storm(&mut self, position: Vec2) -> bool {
        let Some(cell) = self.map.open_cell_at(position) else {
            return false;
        };
        let is_beside = |doorstep: &[usize]| doorstep.binary_search(&cell).is_ok();
        let troops = self.army.troops();
        let Some(troop) = troops.iter().position(|troop| is_beside(troop.doorstep())) else {
            return false;
        };
        self.army.hit(troop, CLOCK_STEP);
        true
    }

    /// Works on the wall right in front of the zombie, if there is one.
    fn break_through(&mut self, position: Vec2, direction: Vec2) {
        let ahead = direction * CELL;
        // A zombie at a corner touches the wall only with a side.
        let steps = [
            ahead,
            Vec2::new(ahead.x, 0.0),
            Vec2::new(0.0, ahead.y),
            ahead * 2.0,
        ];
        let piece = steps.into_iter().find_map(|step| {
            let cell = self.map.grid().cell_at(position + step)?;
            self.barriers.piece_at(cell)
        });
        if let Some(piece) = piece
            && self.barriers.hit(&mut self.map, piece, CLOCK_STEP)
        {
            self.surroundings.find_way_in(&self.map);
        }
    }
}
