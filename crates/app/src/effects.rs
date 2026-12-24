//! Shots and blasts, which are seen for a moment of real time.

use std::time::Duration;

use render::Effect;
use sim::troops::{BLAST_RADIUS, BattleEvent};

const SHOT_TIME: Duration = Duration::from_millis(100);
const BLAST_TIME: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Effects {
    /// What has happened and how long ago.
    seen: Vec<(BattleEvent, Duration)>,
}

impl Effects {
    pub fn add(&mut self, events: Vec<BattleEvent>) {
        let new = events.into_iter().map(|event| (event, Duration::ZERO));
        self.seen.extend(new);
    }

    /// Makes everything older and forgets what is over.
    pub fn advance(&mut self, elapsed: Duration) {
        for (_, age) in &mut self.seen {
            *age += elapsed;
        }
        self.seen.retain(|&(event, age)| age < lifetime(event));
    }

    pub fn clear(&mut self) {
        self.seen.clear();
    }

    /// Ready to draw, with ages from 0 to 1.
    pub fn shown(&self) -> Vec<Effect> {
        let effect = |&(event, age): &(BattleEvent, Duration)| {
            let age = age.div_duration_f32(lifetime(event));
            match event {
                BattleEvent::Shot { from, to } => Effect::Shot { from, to, age },
                BattleEvent::Blast { center } => Effect::Blast {
                    center,
                    radius: BLAST_RADIUS,
                    age,
                },
            }
        };
        self.seen.iter().map(effect).collect()
    }
}

fn lifetime(event: BattleEvent) -> Duration {
    match event {
        BattleEvent::Shot { .. } => SHOT_TIME,
        BattleEvent::Blast { .. } => BLAST_TIME,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};

    #[test]
    fn a_shot_is_gone_before_a_blast() {
        let mut effects = Effects::default();
        effects.add(vec![
            BattleEvent::Shot {
                from: Vec3::ZERO,
                to: Vec3::X,
            },
            BattleEvent::Blast { center: Vec2::ZERO },
        ]);

        effects.advance(SHOT_TIME / 2);
        assert!(matches!(
            effects.shown()[..],
            [Effect::Shot { age: 0.5, .. }, Effect::Blast { .. }]
        ));
        effects.advance(SHOT_TIME);
        assert!(matches!(
            effects.shown()[..],
            [Effect::Blast { age, radius: BLAST_RADIUS, .. }] if (age - 0.3).abs() < 0.001
        ));
        effects.advance(BLAST_TIME);
        assert!(effects.shown().is_empty());
    }
}
