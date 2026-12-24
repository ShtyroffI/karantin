//! Numbers of the balance that can be turned while the game runs.

use std::sync::atomic::{AtomicU32, Ordering};

// shortcut: one value for the whole program, give every crowd its own when two battles with
// different numbers have to run at once.
pub struct Knob {
    start: f32,
    bits: AtomicU32,
}

impl Knob {
    pub const fn new(start: f32) -> Self {
        Self {
            start,
            bits: AtomicU32::new(start.to_bits()),
        }
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }

    pub fn set(&self, value: f32) {
        self.bits.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.set(self.start);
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
    }
}
