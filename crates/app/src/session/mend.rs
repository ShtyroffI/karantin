//! Repairs and refills in the preparation.

use game::WornWall;

use super::{Session, Stage};
use crate::builder::WALL_REACH_POINTS;
use crate::hud::HudButton;
use crate::pointer::Pointer;

impl Session {
    /// The wall that a left click without a tool repairs. A house with troops lies over walls.
    pub fn repair_offer(&self, pointer: &Pointer) -> Option<WornWall> {
        if !matches!(self.stage, Stage::Preparation) || self.builder.tool().is_some() {
            return None;
        }
        let is_over_troop = pointer
            .house
            .is_some_and(|house| self.plan.troop_in(house).is_some());
        if is_over_troop {
            return None;
        }
        let reach = pointer.reach(WALL_REACH_POINTS);
        self.plan.worn_wall(pointer.ground, reach)
    }

    /// The price of a refill of the troop in this house. Zero when there is nothing to pay for.
    pub fn refill_price(&self, house: usize) -> u32 {
        match self.stage {
            Stage::Preparation => self.plan.house_refill_price(house),
            Stage::Battle(_) | Stage::Result(..) => 0,
        }
    }

    pub(super) fn repair_under(&mut self, pointer: &Pointer) {
        if let Some(wall) = self.repair_offer(pointer) {
            let done = self.plan.repair_wall(wall.edge);
            self.take_change(done.map(|()| true));
        }
    }

    pub(super) fn mend(&mut self, button: HudButton) {
        if !matches!(self.stage, Stage::Preparation) {
            return;
        }
        let done = match (button, self.pinned) {
            (HudButton::RepairAll, _) => self.plan.repair_all(),
            (HudButton::Refill, Some(house)) => self.plan.refill_house(house),
            (HudButton::Refill, None) => return,
            _ => self.plan.refill_all(),
        };
        self.take_change(done.map(|()| true));
    }
}
