//! The battle as the player sees and changes it: what the city tells and what was bought since.

use render::BarrierShape;
use sim::crowd::Census;
use sim::troops::TroopKind;

/// What the city tells about a moment of the battle.
#[derive(Clone, Debug, PartialEq)]
pub struct BattleReport {
    pub census: Census,
    /// The troops that are still alive.
    pub troops: Vec<(TroopKind, usize)>,
    /// Walls and gates, the broken ones too. Empty before the city has told about them.
    pub barriers: Vec<BarrierShape>,
    /// How many of the bought troops the city has put into houses.
    pub deployed: usize,
    pub is_over: bool,
}

pub struct Battle {
    pub report: BattleReport,
    /// Troops bought during the battle, in the order of buying.
    bought: Vec<(TroopKind, usize)>,
    /// The money spent on them.
    pub spent: u32,
    pub is_shop_open: bool,
}

impl Battle {
    /// `start` is what the player has built, before the city tells anything.
    pub fn new(start: BattleReport) -> Self {
        Self {
            report: start,
            bought: Vec::new(),
            spent: 0,
            is_shop_open: false,
        }
    }

    /// Living troops and those the city has not heard about yet.
    pub fn troops(&self) -> impl Iterator<Item = (TroopKind, usize)> {
        let on_the_way = self.bought.iter().skip(self.report.deployed);
        self.report.troops.iter().chain(on_the_way).copied()
    }

    pub fn buy(&mut self, kind: TroopKind, house: usize, price: u32) {
        self.bought.push((kind, house));
        self.spent += price;
    }
}
