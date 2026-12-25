//! Ammunition: what a troop has, its magazines, and the crates that depots send around.

use super::numbers::SECONDS_PER_CRATE;
use super::{Troop, TroopKind};

/// What a troop still has: shots of a shooter, crates of a depot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply {
    /// With the shots in the magazine.
    pub left: u32,
    pub full: u32,
    /// `None` when the troop shoots without pauses.
    pub magazine: Option<Loaded>,
}

/// The magazines of the whole house taken together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loaded {
    pub shots: u32,
    pub size: u32,
    /// The passed part of the reload, from 0 to 1. The house is silent until it is over.
    pub reload: Option<f32>,
}

impl Supply {
    pub fn is_reloading(&self) -> bool {
        self.magazine
            .is_some_and(|magazine| magazine.reload.is_some())
    }
}

/// Seconds that are left to wait.
#[derive(Clone, Copy, Default)]
pub(super) struct Countdown(f32);

impl Countdown {
    /// Small enough to hide the rounding errors of many short steps.
    const ROUNDING: f32 = 1e-3;

    pub fn start(&mut self, seconds: f32) {
        self.0 = seconds;
    }

    pub fn pass(&mut self, seconds: f32) {
        self.0 = (self.0 - seconds).max(0.0);
    }

    pub fn is_over(self) -> bool {
        self.0 < Self::ROUNDING
    }
}

struct Magazine {
    size: u32,
    loaded: u32,
    reload_seconds: f32,
    reload: Countdown,
    /// Runs while nobody is in sight. When it ends, the magazine is full again.
    lull: Countdown,
}

impl Magazine {
    fn state(&self) -> Loaded {
        let passed = || (1.0 - self.reload.0 / self.reload_seconds).clamp(0.0, 1.0);
        Loaded {
            shots: self.loaded,
            size: self.size,
            reload: (!self.reload.is_over()).then(passed),
        }
    }
}

pub(super) struct Stock {
    /// With the shots in the magazine.
    left: u32,
    full: u32,
    magazine: Option<Magazine>,
}

impl Stock {
    pub fn new(kind: TroopKind, fighters: u32) -> Self {
        let numbers = kind.numbers();
        let full = kind.supply().whole() * fighters;
        let magazine = numbers.magazine.as_ref().map(|magazine| Magazine {
            size: magazine.shots.whole() * fighters,
            loaded: full.min(magazine.shots.whole() * fighters),
            reload_seconds: magazine.reload_seconds.get(),
            reload: Countdown::default(),
            lull: Countdown::default(),
        });
        Self {
            left: full,
            full,
            magazine,
        }
    }

    pub fn supply(&self) -> Supply {
        Supply {
            left: self.left,
            full: self.full,
            magazine: self.magazine.as_ref().map(Magazine::state),
        }
    }

    /// Shots that can be fired before the next pause.
    pub fn ready(&self) -> u32 {
        match &self.magazine {
            Some(magazine) if !magazine.reload.is_over() => 0,
            Some(magazine) => magazine.loaded,
            None => self.left,
        }
    }

    /// The last shot of a magazine starts the reload.
    pub fn spend(&mut self, shots: u32) {
        self.left -= shots;
        if let Some(magazine) = &mut self.magazine {
            magazine.loaded -= shots;
            magazine.lull.start(magazine.reload_seconds);
            if magazine.loaded == 0 && self.left > 0 {
                magazine.reload.start(magazine.reload_seconds);
            }
        }
    }

    /// Only so many shots or crates are left from before.
    pub fn keep(&mut self, left: u32) {
        self.left = left.min(self.full);
        if let Some(magazine) = &mut self.magazine {
            magazine.loaded = magazine.size.min(self.left);
        }
    }

    /// Adds what a crate brings, up to the full supply.
    pub fn add(&mut self, shots: u32) {
        let was_empty = self.left == 0;
        self.left = self.full.min(self.left + shots);
        if let Some(magazine) = &mut self.magazine
            && was_empty
        {
            magazine.reload.start(magazine.reload_seconds);
        }
    }

    /// Goes on with the reload.
    pub fn pass(&mut self, seconds: f32) {
        if let Some(magazine) = &mut self.magazine
            && !magazine.reload.is_over()
        {
            magazine.reload.pass(seconds);
            if magazine.reload.is_over() {
                magazine.loaded = magazine.size.min(self.left);
            }
        }
    }

    /// Nobody is in sight. A long enough lull is used to reload a half-empty magazine, and a
    /// shorter one costs nothing: the troop goes on with what is in it.
    pub fn rest(&mut self, seconds: f32) {
        if let Some(magazine) = &mut self.magazine {
            magazine.lull.pass(seconds);
            if magazine.lull.is_over() {
                magazine.loaded = magazine.size.min(self.left);
            }
        }
    }

    /// A crate may hold more than the whole supply of a few fighters.
    fn lacks(&self, shots: u32) -> bool {
        self.full - self.left >= shots.min(self.full)
    }
}

/// Every depot whose time has come sends a crate to a troop around that has room for it.
pub(super) fn deliver(troops: &mut [Troop], seconds: f32) {
    for depot in 0..troops.len() {
        if troops[depot].kind != TroopKind::Depot {
            continue;
        }
        troops[depot].next_crate.pass(seconds);
        if !troops[depot].next_crate.is_over() || troops[depot].stock.left == 0 {
            continue;
        }
        let Some((receiver, shots)) = neediest(troops, &troops[depot]) else {
            continue;
        };
        troops[receiver].stock.add(shots);
        troops[depot].stock.spend(1);
        troops[depot].next_crate.start(SECONDS_PER_CRATE);
    }
}

/// The troop in range with the smallest part of its supply left that lacks a whole crate, and the
/// shots in a crate for it.
fn neediest(troops: &[Troop], depot: &Troop) -> Option<(usize, u32)> {
    troops
        .iter()
        .enumerate()
        .filter_map(|(index, troop)| {
            let shots = troop.kind.crate_shots()?;
            troop.stock.lacks(shots).then_some((index, troop, shots))
        })
        .filter(|(_, troop, _)| depot.range().contains(&depot.distance_to(troop)))
        .min_by(|(_, a, _), (_, b, _)| {
            // Compares the parts `left / full` without rounding.
            let part = |one: &Troop, other: &Troop| {
                u64::from(one.stock.left) * u64::from(other.stock.full)
            };
            part(a, b).cmp(&part(b, a))
        })
        .map(|(index, _, shots)| (index, shots))
}

#[cfg(test)]
mod test_support {
    use super::Stock;

    impl Stock {
        /// As if these shots had been fired.
        pub(in crate::troops) fn lose(&mut self, shots: u32) {
            self.keep(self.left - shots);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crate_larger_than_the_whole_supply_is_still_brought() {
        let mut stock = Stock::new(TroopKind::Garrison, 1);
        let crate_shots = TroopKind::Garrison.crate_shots().unwrap();
        assert!(crate_shots > stock.full);
        assert!(!stock.lacks(crate_shots));

        stock.lose(stock.full);
        assert!(stock.lacks(crate_shots));
        stock.add(crate_shots);
        assert_eq!(stock.left, stock.full);
    }
}
