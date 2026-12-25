//! The numbers of the troops, all in one place to tune the balance.

use std::ops::RangeInclusive;

use super::TroopKind;
use crate::knob::Knob;

/// Seconds between two crates from one depot.
pub(super) const SECONDS_PER_CRATE: f32 = 4.0;
/// The crate of a garrison holds one magazine for this many fighters.
const FIGHTERS_PER_CRATE: u32 = 5;
/// A crate of any other shooter holds this part of its full supply.
const CRATES_PER_SUPPLY: u32 = 4;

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
    /// Of one fighter. The sniper and the mortar shoot as fast as the real ones.
    pub shots_per_second: Knob,
    /// Part of the shots that hit.
    pub accuracy: Knob,
    /// How long one zombie needs to storm an empty house, in seconds.
    pub storm_seconds: f32,
    /// Added to it by every fighter.
    pub storm_seconds_per_fighter: f32,
    /// Shots of one fighter at the start, or crates of a depot.
    pub supply: Knob,
    /// `None` when the troop shoots without pauses.
    pub magazine: Option<MagazineNumbers>,
}

pub(super) struct MagazineNumbers {
    /// Of one fighter.
    pub shots: Knob,
    pub reload_seconds: Knob,
}

static GARRISON: Numbers = Numbers {
    nearest: 0.0,
    farthest: Knob::new(100.0),
    gains_range_with_height: true,
    shots_per_second: Knob::new(0.85),
    accuracy: Knob::new(0.6),
    storm_seconds: 60.0,
    storm_seconds_per_fighter: 12.0,
    supply: Knob::new(90.0),
    magazine: Some(MagazineNumbers {
        shots: Knob::new(30.0),
        reload_seconds: Knob::new(6.0),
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
    supply: Knob::new(12.0),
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
    supply: Knob::new(40.0),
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
    supply: Knob::new(400.0),
    magazine: Some(MagazineNumbers {
        shots: Knob::new(100.0),
        reload_seconds: Knob::new(5.0),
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
    supply: Knob::new(40.0),
    magazine: None,
};

/// What a house of this height adds to the range of the troops that gain from it, in metres.
pub fn height_bonus(house_height: f32) -> f32 {
    let metres_above = house_height - LOW_HOUSE;
    (metres_above * RANGE_PER_METRE_OF_HEIGHT).clamp(0.0, LARGEST_HEIGHT_BONUS)
}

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
        numbers.nearest..=numbers.farthest.get() + self.height_bonus(house_height)
    }

    /// The part of its range that it owes to the height of the house, in metres.
    pub fn height_bonus(self, house_height: f32) -> f32 {
        if self.numbers().gains_range_with_height {
            height_bonus(house_height)
        } else {
            0.0
        }
    }

    /// How far it shoots from a low house, in metres.
    pub fn farthest(self) -> &'static Knob {
        &self.numbers().farthest
    }

    /// Of one fighter.
    pub fn shots_per_second(self) -> &'static Knob {
        &self.numbers().shots_per_second
    }

    /// Shots of one fighter at the start, or crates of a depot.
    pub fn supply(self) -> &'static Knob {
        &self.numbers().supply
    }

    /// Shots of one fighter in a magazine, and how many seconds it takes to change it.
    pub fn magazine(self) -> Option<(&'static Knob, &'static Knob)> {
        let magazine = self.numbers().magazine.as_ref();
        magazine.map(|magazine| (&magazine.shots, &magazine.reload_seconds))
    }

    /// Part of the shots that hit.
    pub fn accuracy(self) -> &'static Knob {
        &self.numbers().accuracy
    }

    /// Shots that one crate from a depot brings. `None` for a depot, which gets no crates.
    pub(super) fn crate_shots(self) -> Option<u32> {
        match self {
            Self::Garrison => {
                let (magazine, _) = self.magazine()?;
                Some(FIGHTERS_PER_CRATE * magazine.whole())
            }
            // A crate is never empty, even when the full supply is tiny.
            Self::Mortar | Self::Sniper | Self::Turret => {
                Some((self.supply().whole() / CRATES_PER_SUPPLY).max(1))
            }
            Self::Depot => None,
        }
    }
}
