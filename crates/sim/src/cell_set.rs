//! Marks cells of a grid with a bit each.

use std::{iter, mem};

const BITS: usize = u64::BITS as usize;

#[derive(Clone)]
pub struct CellSet {
    words: Vec<u64>,
}

impl CellSet {
    pub fn new(cell_count: usize) -> Self {
        Self {
            words: vec![0; cell_count.div_ceil(BITS)],
        }
    }

    pub fn contains(&self, cell: usize) -> bool {
        self.words[cell / BITS] & (1 << (cell % BITS)) != 0
    }

    /// Tells whether the cell was not in the set yet.
    pub fn insert(&mut self, cell: usize) -> bool {
        let is_new = !self.contains(cell);
        self.words[cell / BITS] |= 1 << (cell % BITS);
        is_new
    }

    /// From the lowest number to the highest.
    pub fn iter(&self) -> impl Iterator<Item = usize> + Clone {
        let words = self.words.iter().enumerate();
        words.flat_map(|(number, &word)| set_bits(word).map(move |bit| number * BITS + bit))
    }

    /// Empties the set and calls `visit` for every cell that was in it.
    pub fn drain(&mut self, mut visit: impl FnMut(usize)) {
        for (number, word) in self.words.iter_mut().enumerate() {
            // Writing only where needed leaves untouched memory alone.
            if *word != 0 {
                set_bits(mem::take(word)).for_each(|bit| visit(number * BITS + bit));
            }
        }
    }
}

fn set_bits(mut word: u64) -> impl Iterator<Item = usize> + Clone {
    iter::from_fn(move || {
        let bit = (word != 0).then(|| word.trailing_zeros() as usize);
        word &= word.wrapping_sub(1);
        bit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_inserted_once() {
        let mut set = CellSet::new(200);

        assert!(set.insert(130));
        assert!(set.insert(3));
        assert!(!set.insert(130));
        assert!(set.contains(3) && !set.contains(4));
        assert_eq!(set.iter().collect::<Vec<_>>(), [3, 130]);
        let mut drained = Vec::new();
        set.drain(|cell| drained.push(cell));
        assert_eq!(drained, [3, 130]);
        assert_eq!(set.iter().next(), None);
    }
}
