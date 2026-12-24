//! The three waves of the game and the money between them.

/// Money before the first wave.
pub const BUDGET: u32 = 3000;
/// Paid for each survivor of a won wave.
pub const PER_SURVIVOR: u32 = 1;

pub struct Wave {
    /// Of the arena, in square metres.
    pub surface: f32,
    pub residents: usize,
    /// Places where the outbreak starts.
    pub outbreaks: usize,
    /// Paid when the wave is won. The last wave wins the game and pays nothing.
    pub reward: Option<u32>,
}

pub const WAVES: [Wave; 3] = [
    Wave {
        surface: 1_000_000.0,
        residents: 3000,
        outbreaks: 1,
        reward: Some(2000),
    },
    Wave {
        surface: 3_000_000.0,
        residents: 6000,
        outbreaks: 2,
        reward: Some(5000),
    },
    Wave {
        surface: 16_000_000.0,
        residents: 20_000,
        outbreaks: 4,
        reward: None,
    },
];
