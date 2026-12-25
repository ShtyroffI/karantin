//! The battle as the player sees and changes it: what the city tells and what was bought since.

use render::BarrierShape;
use sim::crowd::{Aftermath, Census};
use sim::troops::{Supply, TroopKind};

/// A troop in a house and what it has left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stationed {
    pub kind: TroopKind,
    pub house: usize,
    /// `None` until the city tells about the troop: it has all it came with.
    pub supply: Option<Supply>,
    /// From 1 for an untouched house to 0 for a lost one.
    pub strength: f32,
}

impl Stationed {
    pub fn full(kind: TroopKind, house: usize) -> Self {
        Self {
            kind,
            house,
            supply: None,
            strength: 1.0,
        }
    }

    /// A depot shoots nothing, so it never lacks ammunition.
    pub fn is_out_of_ammunition(&self) -> bool {
        self.kind != TroopKind::Depot && self.supply.is_some_and(|supply| supply.left == 0)
    }
}

/// What the city tells about a moment of the battle.
#[derive(Clone, Debug, PartialEq)]
pub struct BattleReport {
    pub census: Census,
    /// The troops that are still alive.
    pub troops: Vec<Stationed>,
    /// Walls and gates, the broken ones too. Empty before the city has told about them.
    pub barriers: Vec<BarrierShape>,
    /// How many of the bought troops the city has put into houses.
    pub deployed: usize,
    /// Told once the battle is over.
    pub aftermath: Option<Aftermath>,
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
    pub fn troops(&self) -> impl Iterator<Item = Stationed> {
        let full = self
            .on_the_way()
            .map(|(kind, house)| Stationed::full(kind, house));
        self.report.troops.iter().copied().chain(full)
    }

    /// Bought, but the city has not heard about them yet.
    pub fn on_the_way(&self) -> impl Iterator<Item = (TroopKind, usize)> {
        self.bought.iter().skip(self.report.deployed).copied()
    }

    pub fn buy(&mut self, kind: TroopKind, house: usize, price: u32) {
        self.bought.push((kind, house));
        self.spent += price;
    }
}
