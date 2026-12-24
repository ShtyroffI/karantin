//! Reads the command line.

use std::error::Error;

use crate::world_clock::Speed;

const PEOPLE: usize = 20_000;
/// A larger crowd would not fit into the memory or move smoothly.
const MOST_PEOPLE: usize = 100_000;

/// `--measure` lets the camera turn by itself in the middle of an outbreak, prints the speed
/// and quits. `--people N` and `--speed N` change the crowd and the speed of time.
#[derive(Debug, PartialEq)]
pub struct Options {
    pub is_measurement: bool,
    pub people: usize,
    pub speed: Speed,
}

impl Options {
    pub fn read(arguments: impl IntoIterator<Item = String>) -> Result<Self, Box<dyn Error>> {
        let mut options = Self {
            is_measurement: false,
            people: PEOPLE,
            speed: Speed::default(),
        };
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--measure" => options.is_measurement = true,
                "--people" => options.people = people(arguments.next())?,
                "--speed" => options.speed = speed(arguments.next())?,
                unknown => return Err(format!("unknown option {unknown}").into()),
            }
        }
        Ok(options)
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

        assert!(!options.is_measurement);
        assert_eq!((options.people, options.speed), (PEOPLE, Speed::Normal));
    }

    #[test]
    fn options_come_in_any_order() {
        let options = read("--speed 4 --measure --people 500");

        assert_eq!(options, read("--people 500 --speed 4 --measure"));
        let options = options.unwrap();
        assert!(options.is_measurement);
        assert_eq!((options.people, options.speed), (500, Speed::Quadruple));
    }

    #[test]
    fn mistakes_are_reported() {
        for mistake in [
            "--people",
            "--people many",
            "--people 99999999999",
            "--speed 3",
            "--fast",
        ] {
            assert_eq!(read(mistake), None, "{mistake}");
        }
    }
}
