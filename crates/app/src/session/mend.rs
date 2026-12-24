//! Repairs and refills in the preparation.

use game::WornWall;

use super::{Session, Stage};
use crate::builder::WALL_REACH_POINTS;
use crate::hud::HudButton;
use crate::pointer::Pointer;

/// What a left click without a tool repairs or refills.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mend {
    Refill { house: usize, price: u32 },
    Repair(WornWall),
}

impl Session {
    /// A house with troops is about its troop, and any other place about the wall there.
    pub fn mend_under(&self, pointer: &Pointer) -> Option<Mend> {
        if !matches!(self.stage, Stage::Preparation) || self.builder.tool().is_some() {
            return None;
        }
        let house = pointer
            .house
            .filter(|&house| self.plan.troop_in(house).is_some());
        match house {
            Some(house) => {
                let price = self.plan.house_refill_price(house);
                (price > 0).then_some(Mend::Refill { house, price })
            }
            None => {
                let reach = pointer.reach(WALL_REACH_POINTS);
                self.plan.worn_wall(pointer.ground, reach).map(Mend::Repair)
            }
        }
    }

    pub(super) fn mend(&mut self, pointer: &Pointer) {
        let done = match self.mend_under(pointer) {
            Some(Mend::Refill { house, .. }) => self.plan.refill_house(house),
            Some(Mend::Repair(wall)) => self.plan.repair_wall(wall.edge),
            None => return,
        };
        self.take_change(done.map(|()| true));
    }

    pub(super) fn mend_all(&mut self, button: HudButton) {
        if !matches!(self.stage, Stage::Preparation) {
            return;
        }
        let done = match button {
            HudButton::RepairAll => self.plan.repair_all(),
            _ => self.plan.refill_all(),
        };
        self.take_change(done.map(|()| true));
    }
}
