//! Loads the city and starts the game.

mod controls;
mod frames;
mod game;
mod game_window;
mod overlay;
mod world_clock;

use std::error::Error;
use std::time::Duration;

use game::Game;
use sim::city::CityMap;
use sim::crowd::Crowd;
use winit::event_loop::EventLoop;

const NIZHNY_CENTER: &str = include_str!("../../../assets/maps/nizhny_center.ron");
const PEOPLE: usize = 20_000;
/// The same number gives the same crowd at every start.
const SEED: u64 = 1221;
const MEASURE: &str = "--measure";
/// Followed by a number of people, for speed measurements.
const PEOPLE_OPTION: &str = "--people";
const MEASURED_TIME: Duration = Duration::from_secs(10);

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let measure_for = arguments
        .iter()
        .any(|argument| argument == MEASURE)
        .then_some(MEASURED_TIME);
    let city: CityMap = ron::from_str(NIZHNY_CENTER)?;
    let crowd = Crowd::new(&city, people_count(&arguments)?, SEED);

    let mut game = Game::new(city, crowd, measure_for);
    EventLoop::new()?.run_app(&mut game)?;
    game.into_result()
}

fn people_count(arguments: &[String]) -> Result<usize, Box<dyn Error>> {
    let Some(option) = arguments.iter().position(|text| text == PEOPLE_OPTION) else {
        return Ok(PEOPLE);
    };
    arguments
        .get(option + 1)
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| format!("{PEOPLE_OPTION} needs a number").into())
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

    #[test]
    fn the_number_of_people_can_be_given() {
        let count = |arguments: &[&str]| {
            let arguments: Vec<String> = arguments.iter().map(ToString::to_string).collect();
            people_count(&arguments).ok()
        };

        assert_eq!(count(&["--measure"]), Some(PEOPLE));
        assert_eq!(count(&["--people", "500", "--measure"]), Some(500));
        assert_eq!(count(&["--people"]), None);
        assert_eq!(count(&["--people", "many"]), None);
    }
}
