//! Reads the command line.

use std::error::Error;

use crate::world_clock::Speed;

const PEOPLE: usize = 20_000;
/// A larger crowd would not fit into the memory or move smoothly.
const MOST_PEOPLE: usize = 100_000;

/// What to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The game.
    Defence,
    /// The city around its centre with nothing to build.
    Free,
    /// The free city in the middle of an outbreak with a turning camera: prints the speed and
    /// quits.
    Measure,
    /// The same for a battle against a fixed defence.
    MeasureDefence,
}

impl Mode {
    pub fn is_measurement(self) -> bool {
        matches!(self, Self::Measure | Self::MeasureDefence)
    }
}

/// `--free`, `--measure` and `--measure-defence` choose the mode. `--speed N` changes the speed
/// of time, and `--people N` the crowd of the free city.
#[derive(Debug, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub people: usize,
    pub speed: Speed,
}

impl Options {
    pub fn read(arguments: impl IntoIterator<Item = String>) -> Result<Self, Box<dyn Error>> {
        let mut mode = Mode::Defence;
        let mut number_of_people = None;
        let mut chosen_speed = Speed::default();
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                // A measurement of the free city is free already.
                "--free" if mode == Mode::Defence => mode = Mode::Free,
                "--free" => {}
                "--measure" => mode = Mode::Measure,
                "--measure-defence" => mode = Mode::MeasureDefence,
                "--people" => number_of_people = Some(people(arguments.next())?),
                "--speed" => chosen_speed = speed(arguments.next())?,
                unknown => return Err(format!("unknown option {unknown}").into()),
            }
        }
        let has_fixed_crowd = matches!(mode, Mode::Defence | Mode::MeasureDefence);
        if has_fixed_crowd && number_of_people.is_some() {
            return Err("--people works only with --free or --measure".into());
        }
        Ok(Self {
            mode,
            people: number_of_people.unwrap_or(PEOPLE),
            speed: chosen_speed,
        })
    }
}

fn people(value: Option<String>) -> Result<usize, String> {
    value
        .and_then(|number| number.parse().ok())
        .filter(|&count| count <= MOST_PEOPLE)
        .ok_or_else(|| format!("--people needs a number up to {MOST_PEOPLE}"))
}

fn speed(value: Option<String>) -> Result<Speed, String> {
    let speeds = [Speed::Normal, Speed::Double, Speed::Quadruple];
    value
        .and_then(|number| number.parse().ok())
        .and_then(|factor: u32| speeds.into_iter().find(|speed| speed.factor() == factor))
        .ok_or_else(|| "--speed needs 1, 2 or 4".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &str) -> Option<Options> {
        Options::read(arguments.split_whitespace().map(String::from)).ok()
    }

    #[test]
    fn without_options_the_game_starts_normally() {
        let options = read("").unwrap();

        assert_eq!(options.mode, Mode::Defence);
        assert_eq!(options.speed, Speed::Normal);
    }

    #[test]
    fn options_come_in_any_order() {
        let options = read("--speed 4 --measure --people 500");

        assert_eq!(options, read("--people 500 --speed 4 --measure --free"));
        let options = options.unwrap();
        assert_eq!(options.mode, Mode::Measure);
        assert_eq!((options.people, options.speed), (500, Speed::Quadruple));
    }

    #[test]
    fn the_modes_have_their_options() {
        let mode = |arguments| read(arguments).map(|options| options.mode);

        assert_eq!(mode("--free"), Some(Mode::Free));
        assert_eq!(mode("--measure-defence"), Some(Mode::MeasureDefence));
        assert_eq!(read("--free").unwrap().people, PEOPLE);
    }

    #[test]
    fn mistakes_are_reported() {
        for mistake in [
            "--people",
            "--people 500",
            "--measure-defence --people 500",
            "--free --people many",
            "--free --people 99999999999",
            "--speed 3",
            "--fast",
        ] {
            assert_eq!(read(mistake), None, "{mistake}");
        }
    }
}
