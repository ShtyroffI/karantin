//! Loads the city and starts the game.

mod controls;
mod frames;
mod game;
mod game_window;
mod options;
mod overlay;
mod world;
mod world_clock;

use std::error::Error;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use game::Game;
use options::Options;
use sim::city::CityMap;
use sim::crowd::{Crowd, STEPS_PER_SECOND};
use winit::event_loop::EventLoop;

const NIZHNY_CENTER: &str = include_str!("../../../assets/maps/nizhny_center.ron");
/// Measurements always see the same crowd and the same outbreak, one of the fastest.
const MEASURED_SEED: u64 = 5;
const MEASURED_TIME: Duration = Duration::from_secs(10);
/// By this time the outbreak is in full swing, and the city needs the most work.
const STEPS_BEFORE_MEASUREMENT: u32 = 180 * STEPS_PER_SECOND;

fn main() -> Result<(), Box<dyn Error>> {
    let options = Options::read(std::env::args().skip(1))?;
    let city: CityMap = ron::from_str(NIZHNY_CENTER)?;
    let (crowd, measure_for) = if options.is_measurement {
        (infected_crowd(&city, options.people), Some(MEASURED_TIME))
    } else {
        (Crowd::new(&city, options.people, new_seed()), None)
    };

    let mut game = Game::new(city, crowd, options.speed, measure_for);
    EventLoop::new()?.run_app(&mut game)?;
    game.into_result()
}

fn infected_crowd(city: &CityMap, people: usize) -> Crowd {
    println!("waiting for the outbreak to grow");
    let mut crowd = Crowd::new(city, people, MEASURED_SEED);
    for _ in 0..STEPS_BEFORE_MEASUREMENT {
        crowd.step();
    }
    crowd
}

/// Differs at every start, so that the outbreak begins in a new place.
fn new_seed() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |time| time.as_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::city::RoadLevel;

    #[test]
    fn built_in_map_is_readable_and_not_empty() {
        let city: CityMap = ron::from_str(NIZHNY_CENTER).unwrap();

        assert_eq!(city.name, "Нижний Новгород");
        assert!(city.buildings.len() > 3000);
        assert!(
            city.roads
                .iter()
                .any(|road| road.level == RoadLevel::Bridge)
        );
        assert!(!city.water.is_empty() && !city.walls.is_empty());
    }
}
