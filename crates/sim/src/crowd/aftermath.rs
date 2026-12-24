//! What a battle leaves to the next one.

use glam::Vec3;

use super::Crowd;
use crate::defences::Wear;
use crate::person::Health;
use crate::troops::TroopKind;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aftermath {
    /// The surviving troops and the numbers of their houses.
    pub troops: Vec<(TroopKind, usize)>,
    /// What their walls and supplies have lost, in this battle and before.
    pub wear: Wear,
    /// Where the healthy people stand.
    pub survivors: Vec<Vec3>,
}

impl Crowd {
    /// `None` while the battle goes on.
    pub fn aftermath(&self) -> Option<Aftermath> {
        self.is_over().then(|| {
            let troops = self.troops().iter();
            let spent = troops.clone().filter_map(|troop| {
                let supply = troop.supply();
                (supply.left < supply.full).then_some((troop.house, supply.left))
            });
            let healthy = self
                .people
                .iter()
                .filter(|person| person.health == Health::Healthy);
            Aftermath {
                wear: Wear {
                    walls: self.barriers.wear(),
                    troops: spent.collect(),
                },
                troops: troops.map(|troop| (troop.kind, troop.house)).collect(),
                survivors: healthy.map(|person| person.position).collect(),
            }
        })
    }
}
