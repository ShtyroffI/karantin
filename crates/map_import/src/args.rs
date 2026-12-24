//! Command line arguments.

use crate::projection::Bounds;

const USAGE: &str = "usage: map_import --name NAME --bounds SOUTH,WEST,NORTH,EAST \
                     --output FILE INPUT.json...";

#[derive(Debug)]
pub struct Args {
    pub name: String,
    pub bounds: Bounds,
    pub output: String,
    pub inputs: Vec<String>,
}

impl Args {
    pub fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let (mut name, mut bounds, mut output) = (None, None, None);
        let mut inputs = Vec::new();
        while let Some(argument) = arguments.next() {
            let mut value = || {
                arguments
                    .next()
                    .ok_or_else(|| format!("{argument} needs a value\n{USAGE}"))
            };
            match argument.as_str() {
                "--name" => name = Some(value()?),
                "--bounds" => bounds = Some(parse_bounds(&value()?)?),
                "--output" => output = Some(value()?),
                flag if flag.starts_with("--") => {
                    return Err(format!("unknown option {flag}\n{USAGE}"));
                }
                _ => inputs.push(argument),
            }
        }
        if inputs.is_empty() {
            return Err(format!("no input files\n{USAGE}"));
        }
        Ok(Self {
            name: name.ok_or_else(|| format!("--name is missing\n{USAGE}"))?,
            bounds: bounds.ok_or_else(|| format!("--bounds is missing\n{USAGE}"))?,
            output: output.ok_or_else(|| format!("--output is missing\n{USAGE}"))?,
            inputs,
        })
    }
}

fn parse_bounds(text: &str) -> Result<Bounds, String> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|part| part.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|e| format!("bad --bounds {text:?}: {e}"))?;
    let [south, west, north, east] = numbers[..] else {
        return Err(format!("--bounds needs four numbers, got {text:?}"));
    };
    Bounds::new(south, west, north, east)
        .ok_or_else(|| format!("--bounds {text:?} is not south,west,north,east of a rectangle"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        Args::parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn a_full_command_line_is_accepted() {
        let args = parse("--name Town --bounds 1,2,3,4 --output map.ron a.json b.json").unwrap();

        assert_eq!(args.name, "Town");
        assert_eq!(args.inputs, ["a.json", "b.json"]);
    }

    #[test]
    fn broken_command_lines_are_errors() {
        assert!(parse("--name Town --output map.ron a.json").is_err());
        assert!(parse("--name Town --bounds 3,2,1,4 --output map.ron a.json").is_err());
        assert!(parse("--name Town --bounds 1,2,3 --output map.ron a.json").is_err());
        assert!(parse("--name").is_err());
        assert!(parse("--wat").is_err());
    }
}
