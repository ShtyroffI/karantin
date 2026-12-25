//! Numbers of the balance that can be turned while the game runs.

use std::sync::atomic::{AtomicU32, Ordering};

// shortcut: one value for the whole program, give every crowd its own when two battles with
// different numbers have to run at once.
pub struct Knob {
    start: AtomicU32,
    bits: AtomicU32,
}

impl Knob {
    pub const fn new(start: f32) -> Self {
        Self {
            start: AtomicU32::new(start.to_bits()),
            bits: AtomicU32::new(start.to_bits()),
        }
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }

    pub fn set(&self, value: f32) {
        self.bits.store(value.to_bits(), Ordering::Relaxed);
    }

    /// For numbers that are only counted in whole ones.
    pub fn whole(&self) -> u32 {
        self.get() as u32
    }

    /// The number to begin with, and to come back to.
    pub fn start_with(&self, value: f32) {
        self.start.store(value.to_bits(), Ordering::Relaxed);
        self.reset();
    }

    pub fn reset(&self) {
        self.bits
            .store(self.start.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knob_goes_back_to_its_start() {
        let knob = Knob::new(0.45);
        knob.set(0.7);
        assert_eq!(knob.get(), 0.7);
        knob.reset();
        assert_eq!(knob.get(), 0.45);

        knob.start_with(30.0);
        knob.set(7.9);
        assert_eq!(knob.whole(), 7);
        knob.reset();
        assert_eq!(knob.whole(), 30);
    }
}
