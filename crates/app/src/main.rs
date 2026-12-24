//! Loads the city and starts the game.

mod controls;
mod frames;
mod game;
mod game_window;
mod overlay;

use std::error::Error;
use std::time::Duration;

use game::Game;
use sim::city::CityMap;
use winit::event_loop::EventLoop;

const NIZHNY_CENTER: &str = include_str!("../../../assets/maps/nizhny_center.ron");
const MEASURE: &str = "--measure";
const MEASURED_TIME: Duration = Duration::from_secs(10);

fn main() -> Result<(), Box<dyn Error>> {
    let measure_for = std::env::args()
        .any(|argument| argument == MEASURE)
        .then_some(MEASURED_TIME);
    let city: CityMap = ron::from_str(NIZHNY_CENTER)?;

    let mut game = Game::new(city, measure_for);
    EventLoop::new()?.run_app(&mut game)?;
    game.into_result()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_map_is_readable_and_not_empty() {
        let city: CityMap = ron::from_str(NIZHNY_CENTER).unwrap();

        assert_eq!(city.name, "Нижний Новгород");
        assert!(city.buildings.len() > 3000);
        assert!(city.roads.iter().any(|road| road.is_bridge));
        assert!(!city.water.is_empty() && !city.walls.is_empty());
    }
}
