//! Loads the city and starts the game.

mod balance;
mod battle;
mod builder;
mod controls;
mod defence;
mod dev_menu;
mod effects;
mod frames;
mod free;
mod game;
mod game_window;
mod hud;
mod options;
mod overlay;
mod play;
mod pointer;
mod presenter;
mod scenario;
mod session;
#[cfg(test)]
mod test_city;
mod words;
mod world;
mod world_clock;

use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ::game::{Plan, WAVES};
use defence::DefencePlay;
use free::FreePlay;
use game::Game;
use options::{Mode, Options};
use play::Play;
use session::Session;
use sim::city::CityMap;
use sim::crowd::{Crowd, STEPS_PER_SECOND};
use sim::ground::Ground;
use winit::event_loop::EventLoop;

const NIZHNY_CENTER: &str = include_str!("../../../assets/maps/nizhny.ron");
/// Measurements always see the same crowd and the same outbreak, one of the fastest.
const MEASURED_SEED: u64 = 5;
/// The same for the battle. With most seeds the troops put the outbreak down or lose at once.
const MEASURED_BATTLE_SEED: u64 = 9;
const MEASURED_TIME: Duration = Duration::from_secs(10);
/// By this time the outbreak is in full swing, and the city needs the most work.
const STEPS_BEFORE_MEASUREMENT: u32 = 180 * STEPS_PER_SECOND;
/// By this time hundreds of zombies storm the defences, and the troops still hold.
const STEPS_BEFORE_BATTLE_MEASUREMENT: u32 = 140 * STEPS_PER_SECOND;

fn main() -> Result<(), Box<dyn Error>> {
    let options = Options::read(std::env::args().skip(1))?;
    balance::load()?;
    let city: Arc<CityMap> = Arc::new(ron::from_str(NIZHNY_CENTER)?);
    let play = prepare(&options, &city);
    let measure_for = options.mode.is_measurement().then_some(MEASURED_TIME);

    let mut game = Game::new(city, play, measure_for);
    EventLoop::new()?.run_app(&mut game)?;
    game.into_result()
}

fn prepare(options: &Options, city: &Arc<CityMap>) -> Box<dyn Play> {
    let speed = options.speed;
    match options.mode {
        Mode::Defence => {
            let ground = scenario::ground(city.clone(), WAVES[0].surface);
            let plan = scenario::new_plan(&ground, new_seed());
            let session = Session::new(ground, plan, speed);
            Box::new(DefencePlay::new(session, city.clone(), new_seed))
        }
        Mode::MeasureDefence => {
            let ground = scenario::ground(city.clone(), WAVES[0].surface);
            let (plan, crowd) = measured_battle(&ground);
            let session = Session::new(ground, plan, speed);
            Box::new(DefencePlay::in_battle(
                session,
                crowd,
                city.clone(),
                new_seed,
            ))
        }
        Mode::Free => Box::new(FreePlay::new(
            free_crowd(city, options.people, new_seed()),
            speed,
        )),
        Mode::Measure => {
            let crowd = free_crowd(city, options.people, MEASURED_SEED);
            let crowd = lived(crowd, STEPS_BEFORE_MEASUREMENT);
            Box::new(FreePlay::new(crowd, speed))
        }
    }
}

/// The defence that is measured and its battle at the moment when the measurement starts.
fn measured_battle(ground: &Arc<Ground>) -> (Plan, Crowd) {
    let plan = scenario::measured_plan(ground, MEASURED_BATTLE_SEED);
    let crowd = Crowd::new(
        ground.clone(),
        plan.residents(),
        plan.defences(),
        MEASURED_BATTLE_SEED,
    );
    (plan, lived(crowd, STEPS_BEFORE_BATTLE_MEASUREMENT))
}

/// A crowd around the centre of the city with nothing built.
fn free_crowd(city: &Arc<CityMap>, people: usize, seed: u64) -> Crowd {
    let ground = scenario::free_ground(city.clone());
    let residents = ground.settle(people, seed);
    Crowd::new(ground, &residents, &Default::default(), seed)
}

fn lived(mut crowd: Crowd, steps: u32) -> Crowd {
    println!("waiting for the outbreak to grow");
    for _ in 0..steps {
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
    use crate::world_clock::Speed;
    use sim::city::RoadLevel;

    #[test]
    fn built_in_map_is_readable_and_not_empty() {
        let city: CityMap = ron::from_str(NIZHNY_CENTER).unwrap();

        assert_eq!(city.name, "Нижний Новгород");
        assert!(city.buildings.len() > 10_000);
        // The widest surroundings of the battle fit.
        let widest = sim::arena::Arena::with_surface(glam::Vec2::ZERO, 45_000_000.0);
        assert!(city.size.min_element() >= 2.0 * widest.radius);
        assert!(
            city.roads
                .iter()
                .any(|road| road.level == RoadLevel::Bridge)
        );
        assert!(!city.water.is_empty() && !city.walls.is_empty());
    }

    #[test]
    fn the_measured_battle_has_a_zone_with_four_gates_and_troops() {
        let city = Arc::new(ron::from_str(NIZHNY_CENTER).unwrap());
        let ground = scenario::ground(city, WAVES[0].surface);

        let plan = scenario::measured_plan(&ground, MEASURED_BATTLE_SEED);

        assert_eq!(plan.defences().zones.len(), 1);
        assert!(
            (0.16..0.18).contains(&plan.coverage()),
            "{}",
            plan.coverage()
        );
        assert_eq!(plan.defences().gates.len(), 4);
        assert!(plan.defences().troops.len() >= 6);
    }

    #[test]
    fn the_measured_battle_goes_on_through_the_whole_measurement() {
        const HUNDREDS: usize = 300;
        const LAST_SECONDS: u32 = 5;
        let city = Arc::new(ron::from_str(NIZHNY_CENTER).unwrap());
        let ground = scenario::ground(city, WAVES[0].surface);
        let (_, mut crowd) = measured_battle(&ground);
        assert!(crowd.census().zombies >= HUNDREDS, "{:?}", crowd.census());

        let fastest = Speed::Quadruple.factor() * STEPS_PER_SECOND;
        let seconds = (frames::WARM_UP + MEASURED_TIME).as_secs() as u32;
        for _ in 0..(seconds - LAST_SECONDS) * fastest {
            crowd.step();
        }
        crowd.take_events();
        for _ in 0..LAST_SECONDS * fastest {
            crowd.step();
        }

        assert!(!crowd.is_over());
        assert!(crowd.census().zombies >= HUNDREDS, "{:?}", crowd.census());
        assert!(!crowd.troops().is_empty());
        assert!(!crowd.take_events().is_empty(), "nobody fires");
    }
}
