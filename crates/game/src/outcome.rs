use sim::crowd::Census;

/// Part of the residents that must live to the end.
const SAVED_TO_WIN: f32 = 0.1;

/// How the game has ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    pub saved: usize,
    pub residents: usize,
    pub is_victory: bool,
}

impl Outcome {
    pub fn new(census: Census) -> Self {
        let residents = census.healthy + census.bitten + census.zombies + census.dead;
        let is_infected = census.bitten + census.zombies > 0;
        let enough = residents as f32 * SAVED_TO_WIN;
        Self {
            saved: census.healthy,
            residents,
            is_victory: !is_infected && census.healthy > 0 && census.healthy as f32 >= enough,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_victory(healthy: usize, zombies: usize, dead: usize) -> bool {
        Outcome::new(Census {
            healthy,
            bitten: 0,
            zombies,
            dead,
        })
        .is_victory
    }

    #[test]
    fn a_tenth_of_the_city_is_enough_to_win() {
        assert!(is_victory(10, 0, 90));
        assert!(!is_victory(9, 0, 91));
        assert!(!is_victory(0, 100, 0));
        assert!(!is_victory(50, 1, 49));
        assert!(!is_victory(0, 0, 0));
    }
}
