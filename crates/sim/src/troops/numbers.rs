//! The numbers of the troops, all in one place to tune the balance.

use std::ops::RangeInclusive;

use super::TroopKind;
use crate::knob::Knob;

/// Crates in a fresh depot.
const DEPOT_CRATES: u32 = 40;
/// Seconds between two crates from one depot.
pub(super) const SECONDS_PER_CRATE: f32 = 4.0;
/// The crate of a garrison holds one magazine for this many fighters.
const FIGHTERS_PER_CRATE: u32 = 5;
/// A crate of any other shooter holds this part of its full supply.
const CRATES_PER_SUPPLY: u32 = 4;

const GARRISON_MAGAZINE: u32 = 8;

/// A house this high or lower adds nothing to the range, in metres.
const LOW_HOUSE: f32 = 6.0;
const RANGE_PER_METRE_OF_HEIGHT: f32 = 2.0;
const LARGEST_HEIGHT_BONUS: f32 = 60.0;

pub(super) struct Numbers {
    /// How far from a low house it shoots or brings ammunition, in metres.
    pub nearest: f32,
    pub farthest: Knob,
    /// Whether a higher house lets it shoot farther.
    pub gains_range_with_height: bool,
    /// Of one fighter. Taken from real weapons: a Kalashnikov, a sniper rifle, a mortar.
    pub shots_per_second: Knob,
    /// Part of the shots that hit.
    pub accuracy: Knob,
    /// How long one zombie needs to storm an empty house, in seconds.
    pub storm_seconds: f32,
    /// Added to it by every fighter.
    pub storm_seconds_per_fighter: f32,
    /// Shots of one fighter at the start, or crates of a depot.
    pub supply: u32,
    /// `None` when the troop shoots without pauses.
    pub magazine: Option<MagazineNumbers>,
}

#[derive(Clone, Copy)]
pub(super) struct MagazineNumbers {
    /// Of one fighter.
    pub shots: u32,
    pub reload_seconds: f32,
}

static GARRISON: Numbers = Numbers {
    nearest: 0.0,
    farthest: Knob::new(100.0),
    gains_range_with_height: true,
    shots_per_second: Knob::new(1.65),
    accuracy: Knob::new(0.6),
    storm_seconds: 60.0,
    storm_seconds_per_fighter: 12.0,
    supply: 3 * GARRISON_MAGAZINE,
    magazine: Some(MagazineNumbers {
        shots: GARRISON_MAGAZINE,
        reload_seconds: 6.0,
    }),
};

static MORTAR: Numbers = Numbers {
    nearest: 100.0,
    farthest: Knob::new(500.0),
    gains_range_with_height: false,
    shots_per_second: Knob::new(0.15),
    accuracy: Knob::new(1.0),
    storm_seconds: 80.0,
    storm_seconds_per_fighter: 0.0,
    supply: 12,
    magazine: None,
};

static SNIPER: Numbers = Numbers {
    nearest: 0.0,
    farthest: Knob::new(250.0),
    gains_range_with_height: true,
    shots_per_second: Knob::new(0.5),
    accuracy: Knob::new(1.0),
    storm_seconds: 80.0,
    storm_seconds_per_fighter: 0.0,
    supply: 40,
    magazine: None,
};

static TURRET: Numbers = Numbers {
    nearest: 0.0,
    farthest: Knob::new(70.0),
    gains_range_with_height: true,
    shots_per_second: Knob::new(10.0),
    accuracy: Knob::new(0.75),
    storm_seconds: 50.0,
    storm_seconds_per_fighter: 0.0,
    supply: 400,
    magazine: Some(MagazineNumbers {
        shots: 100,
        reload_seconds: 5.0,
    }),
};

static DEPOT: Numbers = Numbers {
    nearest: 0.0,
    farthest: Knob::new(150.0),
    gains_range_with_height: false,
    shots_per_second: Knob::new(0.0),
    accuracy: Knob::new(0.0),
    storm_seconds: 80.0,
    storm_seconds_per_fighter: 0.0,
    supply: DEPOT_CRATES,
    magazine: None,
};

impl TroopKind {
    pub(super) fn numbers(self) -> &'static Numbers {
        match self {
            Self::Garrison => &GARRISON,
            Self::Mortar => &MORTAR,
            Self::Sniper => &SNIPER,
            Self::Turret => &TURRET,
            Self::Depot => &DEPOT,
        }
    }

    /// How far it shoots or brings ammunition from a house of this height, in metres.
    pub fn range(self, house_height: f32) -> RangeInclusive<f32> {
        let numbers = self.numbers();
        let bonus = if numbers.gains_range_with_height {
            let metres_above = house_height - LOW_HOUSE;
            (metres_above * RANGE_PER_METRE_OF_HEIGHT).clamp(0.0, LARGEST_HEIGHT_BONUS)
        } else {
            0.0
        };
        numbers.nearest..=numbers.farthest.get() + bonus
    }

    /// How far it shoots from a low house, in metres.
    pub fn farthest(self) -> &'static Knob {
        &self.numbers().farthest
    }

    /// Of one fighter.
    pub fn shots_per_second(self) -> &'static Knob {
        &self.numbers().shots_per_second
    }

    /// Part of the shots that hit.
    pub fn accuracy(self) -> &'static Knob {
        &self.numbers().accuracy
    }

    /// Shots that one crate from a depot brings. `None` for a depot, which gets no crates.
    pub(super) fn crate_shots(self) -> Option<u32> {
        match self {
            Self::Garrison => Some(FIGHTERS_PER_CRATE * GARRISON_MAGAZINE),
            Self::Mortar | Self::Sniper | Self::Turret => {
                Some(self.numbers().supply / CRATES_PER_SUPPLY)
            }
            Self::Depot => None,
        }
    }
}
