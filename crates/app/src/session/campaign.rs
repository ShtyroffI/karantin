//! The way through the three waves: what a won wave pays and what goes on into the next one.

use std::sync::Arc;

use game::{PER_SURVIVOR, Plan, WAVES, Wave};
use sim::defences::Defences;
use sim::ground::Ground;

use super::{Command, Session, Stage};
use crate::hud::HudButton;

/// What a won wave pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    pub for_wave: u32,
    pub for_survivors: u32,
}

impl Session {
    pub fn wave(&self) -> &'static Wave {
        &WAVES[self.wave]
    }

    /// Counted from 1.
    pub fn wave_number(&self) -> usize {
        self.wave + 1
    }

    pub fn next_surface(&self) -> Option<f32> {
        WAVES.get(self.wave + 1).map(|wave| wave.surface)
    }

    /// The people saved in all waves so far, this one too.
    pub fn saved_in_all_waves(&self) -> usize {
        let now = match &self.stage {
            Stage::Result(_, outcome) if outcome.is_victory => outcome.saved,
            _ => 0,
        };
        self.saved_before + now
    }

    /// `None` unless a wave with a next one has been won.
    pub fn reward(&self) -> Option<Reward> {
        match &self.stage {
            Stage::Result(_, outcome) if outcome.is_victory => {
                self.wave().reward.map(|for_wave| Reward {
                    for_wave,
                    for_survivors: outcome.saved as u32 * PER_SURVIVOR,
                })
            }
            _ => None,
        }
    }

    /// What the buttons of the result ask for.
    pub(super) fn leave_result(&self, button: HudButton) -> Option<Command> {
        if !matches!(self.stage, Stage::Result(..)) {
            return None;
        }
        match button {
            HudButton::Next => self.reward().map(|_| Command::NextWave),
            _ => Some(Command::StartOver),
        }
    }

    /// Opens the preparation of the next wave on its larger ground. The survivors stay where
    /// they stand, and newcomers join them.
    pub fn next_wave(&mut self, ground: Arc<Ground>, seed: u64) {
        let Some(reward) = self.reward() else {
            return;
        };
        let Stage::Result(battle, _) = &self.stage else {
            return;
        };
        let Some(aftermath) = &battle.report.aftermath else {
            return;
        };
        let wave = self.wave + 1;
        let survived = Defences {
            troops: aftermath
                .troops
                .iter()
                .copied()
                .chain(battle.on_the_way())
                .collect(),
            wear: aftermath.wear.clone(),
            ..self.plan.defences().clone()
        };
        let mut residents = aftermath.survivors.clone();
        let newcomers = WAVES[wave].residents.saturating_sub(residents.len());
        residents.extend(ground.settle(newcomers, seed));
        let money = self.money() + reward.for_wave + reward.for_survivors;
        let plan = Plan::with_money(ground.clone(), residents, survived, money);
        self.saved_before = self.saved_in_all_waves();
        self.open_preparation(wave, ground, plan);
    }

    /// The first wave again with nothing built. `ground` is that of the first wave.
    pub fn start_over(&mut self, ground: Arc<Ground>, seed: u64) {
        let residents = ground.settle(WAVES[0].residents, seed);
        let plan = Plan::new(ground.clone(), residents);
        self.saved_before = 0;
        self.open_preparation(0, ground, plan);
    }

    fn open_preparation(&mut self, wave: usize, ground: Arc<Ground>, plan: Plan) {
        self.wave = wave;
        self.survey = ground.survey(plan.defences(), plan.residents());
        self.coverage = plan.coverage();
        self.ground = ground;
        self.plan = plan;
        self.revision += 1;
        self.stage = Stage::Preparation;
        self.builder.put_away();
        self.notice = None;
    }
}
