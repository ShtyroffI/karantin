//! One game from the preparation to the result: what each click and key means.
//!
//! It knows nothing about the window and the picture. What the city thread has to do is returned
//! as a [`Command`].

mod campaign;
mod mend;

use std::sync::Arc;

use game::{Outcome, Plan, Refusal, Tool, troop_price};
use sim::crowd::Census;
use sim::ground::Ground;
use sim::survey::Survey;
use sim::troops::TroopKind;
use winit::keyboard::KeyCode;

use crate::battle::{Battle, BattleReport, Stationed};
use crate::builder::{Builder, WALL_REACH_POINTS};
use crate::hud::HudButton;
use crate::pointer::Pointer;
use crate::world_clock::{Speed, WorldClock};

/// What the city thread is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Start the outbreak against what the plan holds.
    Start,
    Deploy(TroopKind, usize),
    /// Forget the battle: the city stands still again.
    Restart,
    /// Open the next wave, which needs a larger ground.
    NextWave,
    /// Back to the first wave with nothing built.
    StartOver,
}

pub enum Stage {
    Preparation,
    Battle(Battle),
    Result(Battle, Outcome),
}

/// What the player has to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Refused(Refusal),
    /// The zones have no gates. The next start goes ahead.
    NoGates,
}

pub struct Session {
    ground: Arc<Ground>,
    plan: Plan,
    /// What the plan means, counted again after each change because it takes a while.
    survey: Survey,
    coverage: f32,
    /// The height of the tallest house of the arena, in metres.
    tallest_house: f32,
    /// Grows with each change of the plan.
    revision: u64,
    stage: Stage,
    builder: Builder,
    pub clock: WorldClock,
    are_ranges_shown: bool,
    are_heights_shown: bool,
    /// The house whose card stays on the screen. Its troop may be gone already.
    pinned: Option<usize>,
    notice: Option<Notice>,
    /// Counted from 0.
    wave: usize,
}

impl Session {
    pub fn new(ground: Arc<Ground>, plan: Plan, speed: Speed) -> Self {
        let mut clock = WorldClock::default();
        clock.set_speed(speed);
        Self {
            survey: ground.survey(plan.defences(), plan.residents()),
            coverage: plan.coverage(),
            tallest_house: tallest_house(&ground),
            ground,
            plan,
            revision: 0,
            stage: Stage::Preparation,
            builder: Builder::default(),
            clock,
            are_ranges_shown: false,
            are_heights_shown: false,
            pinned: None,
            notice: None,
            wave: 0,
        }
    }

    pub fn ground(&self) -> &Arc<Ground> {
        &self.ground
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn survey(&self) -> &Survey {
        &self.survey
    }

    pub fn coverage(&self) -> f32 {
        self.coverage
    }

    pub fn tallest_house(&self) -> f32 {
        self.tallest_house
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn builder(&self) -> &Builder {
        &self.builder
    }

    pub fn are_ranges_shown(&self) -> bool {
        self.are_ranges_shown
    }

    pub fn are_heights_shown(&self) -> bool {
        self.are_heights_shown
    }

    /// The troop whose card stays on the screen.
    pub fn pinned(&self) -> Option<Stationed> {
        self.troop_in(self.pinned?)
    }

    pub fn notice(&self) -> Option<Notice> {
        self.notice
    }

    pub fn money(&self) -> u32 {
        match &self.stage {
            Stage::Preparation => self.plan.money(),
            Stage::Battle(battle) | Stage::Result(battle, _) => {
                self.plan.money().saturating_sub(battle.spent)
            }
        }
    }

    /// The troops that stand in houses now.
    pub fn troops(&self) -> Vec<Stationed> {
        match &self.stage {
            Stage::Preparation => planned_troops(&self.ground, &self.plan),
            Stage::Battle(battle) | Stage::Result(battle, _) => battle.troops().collect(),
        }
    }

    pub fn troop_in(&self, house: usize) -> Option<Stationed> {
        let mut troops = self.troops().into_iter();
        troops.find(|troop| troop.house == house)
    }

    /// The price of a new troop in this house.
    pub fn check_troop(&self, kind: TroopKind, house: usize) -> Result<u32, Refusal> {
        if matches!(self.stage, Stage::Preparation) {
            return self.plan.check_troop(kind, house);
        }
        let price = troop_price(&self.ground, kind, house)?;
        if self.troop_in(house).is_some() {
            Err(Refusal::HouseTaken)
        } else if price > self.money() {
            Err(Refusal::NoMoney)
        } else {
            Ok(price)
        }
    }

    pub fn key(&mut self, key: KeyCode) -> Option<Command> {
        match key {
            KeyCode::Escape if self.builder.tool().is_some() => self.builder.put_away(),
            KeyCode::Escape => self.pinned = None,
            KeyCode::KeyC => self.are_ranges_shown = !self.are_ranges_shown,
            KeyCode::KeyH => self.are_heights_shown = !self.are_heights_shown,
            _ => match self.stage {
                Stage::Preparation => return self.preparation_key(key),
                Stage::Battle(_) => self.battle_key(key),
                Stage::Result(..) => {}
            },
        }
        None
    }

    pub fn button(&mut self, button: HudButton) -> Option<Command> {
        match button {
            HudButton::Tool(tool) => self.pick(tool),
            HudButton::ShowRanges => self.are_ranges_shown = !self.are_ranges_shown,
            HudButton::ShowHeights => self.are_heights_shown = !self.are_heights_shown,
            HudButton::Ready => return self.ready(),
            HudButton::SellAll => self.sell_everything(),
            HudButton::Restart => return self.restart(),
            HudButton::Speed(speed) => self.clock.set_speed(speed),
            HudButton::OpenTroops => self.toggle_shop(),
            HudButton::RepairAll | HudButton::RefillAll | HudButton::Refill => self.mend(button),
            HudButton::Next => return self.reward().map(|_| Command::NextWave),
            HudButton::NewGame => return Some(Command::StartOver),
        }
        None
    }

    /// A left click on the city.
    pub fn click(&mut self, pointer: &Pointer) -> Option<Command> {
        match self.stage {
            Stage::Preparation | Stage::Battle(_) if self.builder.tool().is_none() => {
                self.repair_under(pointer);
                self.pinned = pointer
                    .house
                    .filter(|&house| self.troop_in(house).is_some());
                None
            }
            Stage::Preparation => {
                let built = self.builder.build(&mut self.plan, pointer);
                self.take_change(built);
                None
            }
            Stage::Battle(_) => self.buy(pointer.house?),
            Stage::Result(..) => None,
        }
    }

    /// Steps back with a tool, sells without one.
    pub fn right_click(&mut self, pointer: &Pointer) {
        if self.builder.tool().is_some() {
            self.builder.step_back();
            self.notice = None;
        } else if matches!(self.stage, Stage::Preparation) {
            let is_sold = pointer
                .house
                .is_some_and(|house| self.plan.sell_troop(house))
                || self
                    .plan
                    .sell_at(pointer.ground, pointer.reach(WALL_REACH_POINTS));
            self.take_change(Ok(is_sold));
        }
    }

    /// Takes the news of the battle. The last news ends it.
    pub fn take_report(&mut self, report: BattleReport) {
        let Stage::Battle(battle) = &mut self.stage else {
            return;
        };
        battle.report = report;
        if battle.report.aftermath.is_none() {
            // Another troop in the same house later has to be pinned anew.
            self.pinned = self.pinned().map(|troop| troop.house);
            return;
        }
        self.pinned = None;
        if let Stage::Battle(mut battle) = std::mem::replace(&mut self.stage, Stage::Preparation) {
            battle.is_shop_open = false;
            let outcome = Outcome::new(battle.report.census);
            self.stage = Stage::Result(battle, outcome);
        }
        self.builder.put_away();
        self.notice = None;
    }

    fn preparation_key(&mut self, key: KeyCode) -> Option<Command> {
        match key {
            KeyCode::Digit1 => self.pick(Tool::Troop(TroopKind::Garrison)),
            KeyCode::Digit2 => self.pick(Tool::Troop(TroopKind::Mortar)),
            KeyCode::Digit3 => self.pick(Tool::Troop(TroopKind::Sniper)),
            KeyCode::Digit4 => self.pick(Tool::Troop(TroopKind::Turret)),
            KeyCode::Digit5 => self.pick(Tool::Troop(TroopKind::Depot)),
            KeyCode::KeyB => self.pick(Tool::Zone),
            KeyCode::KeyZ => self.pick(Tool::Wall),
            KeyCode::KeyG => self.pick(Tool::Gate),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let built = self.builder.close_zone(&mut self.plan);
                self.take_change(built);
            }
            KeyCode::Space => return self.ready(),
            _ => {}
        }
        None
    }

    fn battle_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Space => self.clock.toggle_pause(),
            KeyCode::Digit1 => self.clock.set_speed(Speed::Normal),
            KeyCode::Digit2 => self.clock.set_speed(Speed::Double),
            KeyCode::Digit3 => self.clock.set_speed(Speed::Quadruple),
            _ => {}
        }
    }

    fn pick(&mut self, tool: Tool) {
        self.builder.pick(tool);
        self.forget_refusal();
    }

    /// The warning about gates stays until the plan changes.
    fn forget_refusal(&mut self) {
        if self.notice != Some(Notice::NoGates) {
            self.notice = None;
        }
    }

    /// Takes in what a click has done to the plan.
    fn take_change(&mut self, change: Result<bool, Refusal>) {
        match change {
            Ok(true) => {
                self.survey = self
                    .ground
                    .survey(self.plan.defences(), self.plan.residents());
                self.coverage = self.plan.coverage();
                self.revision += 1;
                self.notice = None;
                self.pinned = self.pinned().map(|troop| troop.house);
            }
            Ok(false) => self.forget_refusal(),
            Err(refusal) => self.notice = Some(Notice::Refused(refusal)),
        }
    }

    fn sell_everything(&mut self) {
        if matches!(self.stage, Stage::Preparation) {
            self.builder.put_away();
            self.plan.sell_everything();
            self.take_change(Ok(true));
        }
    }

    /// Starts the battle. Zones without gates are warned about once.
    fn ready(&mut self) -> Option<Command> {
        if !matches!(self.stage, Stage::Preparation) {
            return None;
        }
        if self.plan.lacks_gates() && self.notice != Some(Notice::NoGates) {
            self.notice = Some(Notice::NoGates);
            return None;
        }
        let start = BattleReport {
            census: Census {
                healthy: self.plan.residents().len(),
                ..Census::default()
            },
            troops: planned_troops(&self.ground, &self.plan),
            barriers: Vec::new(),
            deployed: 0,
            aftermath: None,
        };
        self.stage = Stage::Battle(Battle::new(start));
        self.builder.put_away();
        self.notice = None;
        self.clock = self.clock.restarted();
        Some(Command::Start)
    }

    fn restart(&mut self) -> Option<Command> {
        if matches!(self.stage, Stage::Preparation) {
            return None;
        }
        self.stage = Stage::Preparation;
        self.builder.put_away();
        self.pinned = None;
        self.notice = None;
        Some(Command::Restart)
    }

    fn toggle_shop(&mut self) {
        if let Stage::Battle(battle) = &mut self.stage {
            battle.is_shop_open = !battle.is_shop_open;
            self.builder.put_away();
            self.notice = None;
        }
    }

    /// Buys a troop with the tool in the hand during the battle.
    fn buy(&mut self, house: usize) -> Option<Command> {
        let Some(Tool::Troop(kind)) = self.builder.tool() else {
            return None;
        };
        let price = self.check_troop(kind, house);
        self.notice = price.err().map(Notice::Refused);
        let (Ok(price), Stage::Battle(battle)) = (price, &mut self.stage) else {
            return None;
        };
        battle.buy(kind, house, price);
        Some(Command::Deploy(kind, house))
    }
}

fn tallest_house(ground: &Ground) -> f32 {
    let houses = ground.city().buildings.iter();
    houses
        .filter(|house| ground.arena().contains(house.footprint.middle()))
        .map(|house| house.height)
        .fold(0.0, f32::max)
}

/// The troops as they are before the battle, with what they have left from the one before.
fn planned_troops(ground: &Ground, plan: &Plan) -> Vec<Stationed> {
    let defences = plan.defences();
    let stationed = |&(kind, house): &(TroopKind, usize)| {
        let left = defences.wear.troops.iter().find(|(of, _)| *of == house);
        let supply = left.and_then(|&(_, left)| {
            let footprint = &ground.house(house)?.footprint;
            Some(kind.worn_supply(kind.fighters(footprint.surface()), left))
        });
        Stationed {
            supply,
            ..Stationed::full(kind, house)
        }
    };
    defences.troops.iter().map(stationed).collect()
}

#[cfg(test)]
pub mod tests;
