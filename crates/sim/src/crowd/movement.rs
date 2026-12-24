//! One step of everybody. First all think at once on several threads, reading the crowd as it was
//! when the step began, then what they have decided is done in the order of the people.

use std::thread;

use glam::{Vec2, Vec3};

use super::{CLOCK_STEP, Crowd, PERSONAL_SPACE, PUSH, SMALLEST_PUSH};
use crate::person::{Health, Person};
use crate::walk_map::{WalkMap, Walker};

/// Best of 2, 4 and 6 on eight cores with the search for ways running beside.
pub(super) const MOST_THREADS: usize = 6;
/// Fewer people than this are not worth a thread of their own.
pub(super) const SMALLEST_RUN: usize = 1000;

/// What one person does to others or to the city, at most once in a step.
#[derive(Clone, Copy)]
pub(super) enum Deed {
    Bite(usize),
    Storm(usize),
    Break(usize),
    ChooseGoal,
}

/// A person as they are after the step, and their deed.
pub(super) type Thought = (Person, Option<Deed>);

impl Crowd {
    pub(super) fn move_everybody(&mut self) {
        let mut thoughts = std::mem::take(&mut self.thoughts);
        thoughts.clear();
        thoughts.extend(self.people.iter().map(|&person| (person, None)));
        self.think(&mut thoughts);
        self.act(&mut thoughts);
        self.thoughts = thoughts;
    }

    /// Every thread takes an equal run of people and writes only there.
    fn think(&self, thoughts: &mut [Thought]) {
        let length = thoughts.len().div_ceil(self.threads).max(1);
        let think_run = |start: usize, run: &mut [Thought]| {
            for (index, (person, deed)) in (start..).zip(run) {
                if person.health != Health::Dead {
                    *deed = self.think_of(index, person);
                }
            }
        };
        thread::scope(|scope| {
            let mut runs = thoughts.chunks_mut(length).enumerate();
            let own_run = runs.next();
            for (number, run) in runs {
                scope.spawn(move || think_run(number * length, run));
            }
            if let Some((_, run)) = own_run {
                think_run(0, run);
            }
        });
    }

    /// Changes only `person`, the copy of the one with this number.
    fn think_of(&self, index: usize, person: &mut Person) -> Option<Deed> {
        let push = self.push(index);
        let (own_step, deed) = match person.health {
            Health::Zombie => self.hunting_step(person),
            Health::Healthy | Health::Bitten | Health::Dead => self.resident_step(person),
        };
        let walker = person.walker();
        person.position = shifted(&self.map, walker, person.position, own_step + push);
        deed
    }

    /// Everybody is put to the new place first, then the deeds follow.
    fn act(&mut self, thoughts: &mut [Thought]) {
        // Before anyone is moved, the people still tell where the zombies bite from.
        self.spare_the_escaped(thoughts);
        for (person, &(after, _)) in self.people.iter_mut().zip(&*thoughts) {
            *person = after;
        }
        for (index, &(_, deed)) in thoughts.iter().enumerate() {
            match deed {
                Some(Deed::Bite(victim)) => self.infect(victim, index),
                Some(Deed::Storm(troop)) => self.army.hit(troop, CLOCK_STEP),
                Some(Deed::Break(piece)) => {
                    if self.barriers.hit(&mut self.map, piece, CLOCK_STEP) {
                        self.surroundings.find_way_in(&self.map);
                    }
                }
                Some(Deed::ChooseGoal) => self.choose_goal(index),
                None => {}
            }
        }
    }

    /// As if they moved in turn: a victim who comes before the zombie has already stepped away.
    /// Without this the outbreak is much harder to hold.
    fn spare_the_escaped(&self, thoughts: &mut [Thought]) {
        for index in 0..thoughts.len() {
            if let Some(Deed::Bite(victim)) = thoughts[index].1
                && victim < index
                && !self.people[index].reaches(thoughts[victim].0.ground())
            {
                thoughts[index].1 = None;
            }
        }
    }

    /// Keeps people from standing on each other.
    fn push(&self, index: usize) -> Vec2 {
        let position = self.people[index].ground();
        let mut push = Vec2::ZERO;
        self.neighbours
            .for_each_near(position, |other, other_position| {
                if other != index {
                    let away = position - other_position;
                    let overlap = PERSONAL_SPACE - away.length();
                    push += away.try_normalize().unwrap_or(own_direction(index)) * overlap;
                }
            });
        let push = (push * PUSH).clamp_length_max(PERSONAL_SPACE / 2.0);
        if push.length() < SMALLEST_PUSH {
            Vec2::ZERO
        } else {
            push
        }
    }
}

/// Moves along each axis separately: whoever meets a wall slides along it and never enters it.
fn shifted(map: &WalkMap, walker: Walker, position: Vec3, shift: Vec2) -> Vec3 {
    let mut end = position;
    for step in [Vec2::new(shift.x, 0.0), Vec2::new(0.0, shift.y)] {
        let next = end.truncate() + step;
        if let Some(cell) = map.cell_for(walker, next) {
            end = next.extend(map.height(cell));
        }
    }
    end
}

/// Two people at one point need different directions to part.
fn own_direction(index: usize) -> Vec2 {
    Vec2::from_angle(index as f32)
}
