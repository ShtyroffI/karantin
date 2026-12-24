//! One inhabitant of the city, healthy or not.

use glam::{Vec2, Vec3};

use crate::walk_map::Walker;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Healthy,
    /// Still runs from zombies, but soon becomes one.
    Bitten,
    Zombie,
    Dead,
}

#[derive(Clone, Copy)]
pub struct Person {
    /// Metres from the map centre, `z` is the height of the ground under the feet.
    pub position: Vec3,
    pub health: Health,
    /// Steps until a bitten person becomes a zombie.
    pub(crate) turns_in: u32,
    /// Steps until a frightened person calms down.
    pub(crate) fear: u32,
    /// The direction of the last frightened step.
    pub(crate) flight: Vec2,
    /// Metres per step.
    pub(crate) walking_speed: f32,
    pub(crate) running_speed: f32,
    /// The own lane beside the common way.
    pub(crate) lane: Vec2,
    /// The near place where this person started. Every second walk leads back to it.
    pub(crate) home: Option<usize>,
    pub(crate) goal: Goal,
    /// Where the walk ends: 0 is the middle of the goal, 1 is its edge.
    pub(crate) stop: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Goal {
    /// Stands still, because there is nowhere to go.
    None,
    Near(usize),
    Far(usize),
    /// Any safe zone.
    Zone,
    /// A place inside a safe zone.
    Room(usize),
}

impl Person {
    pub(crate) fn ground(&self) -> Vec2 {
        self.position.truncate()
    }

    pub(crate) fn walker(&self) -> Walker {
        match self.health {
            Health::Healthy => Walker::Healthy,
            Health::Bitten | Health::Zombie | Health::Dead => Walker::Infected,
        }
    }

    pub(crate) fn bite(&mut self, turns_in: u32) {
        self.health = Health::Bitten;
        self.turns_in = turns_in;
    }

    /// Brings a bitten person one step closer to becoming a zombie.
    pub(crate) fn sicken(&mut self) {
        if self.health == Health::Bitten {
            self.turns_in = self.turns_in.saturating_sub(1);
            if self.turns_in == 0 {
                self.health = Health::Zombie;
                self.home = None;
                self.goal = Goal::None;
            }
        }
    }
}
