//! The three waves of the game and the money between them.

use sim::knob::Knob;

/// Money before the first wave.
pub const BUDGET: u32 = 2000;
/// The same for the menu of the developer.
pub static START_MONEY: Knob = Knob::new(BUDGET as f32);
/// Paid for each survivor of a won wave.
pub const PER_SURVIVOR: u32 = 1;

pub struct Wave {
    /// Of the arena, in square metres.
    pub surface: f32,
    pub residents: Knob,
    /// Places where the outbreak starts.
    pub outbreaks: usize,
    /// Paid when the wave is won. The last wave wins the game and pays nothing.
    pub reward: Option<Knob>,
}

pub static WAVES: [Wave; 3] = [
    Wave {
        surface: 1_000_000.0,
        residents: Knob::new(3000.0),
        outbreaks: 1,
        reward: Some(Knob::new(2000.0)),
    },
    Wave {
        surface: 3_000_000.0,
        residents: Knob::new(6000.0),
        outbreaks: 2,
        reward: Some(Knob::new(6000.0)),
    },
    Wave {
        surface: 16_000_000.0,
        residents: Knob::new(20_000.0),
        outbreaks: 4,
        reward: None,
    },
];

impl Wave {
    pub fn residents(&self) -> usize {
        self.residents.get() as usize
    }

    pub fn reward(&self) -> Option<u32> {
        self.reward.as_ref().map(|reward| reward.get() as u32)
    }
}
