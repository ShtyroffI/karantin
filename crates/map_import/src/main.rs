//! `map_import`: turns OpenStreetMap JSON into the city map file of the game.

mod args;
mod clip;
mod convert;
mod heights;
mod osm;
mod polygons;
mod projection;
mod report;
mod rings;
mod roads;
mod tags;

use std::fs;
use std::process::ExitCode;

use sim::city::CityMap;

use crate::args::Args;

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("map_import: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: impl Iterator<Item = String>) -> Result<(), String> {
    let args = Args::parse(arguments)?;
    let elements = read_elements(&args.inputs)?;
    let (map, report) = convert::convert(args.name, args.bounds, &elements);
    let size = write_map(&map, &args.output)?;
    print!("{}", report::summary(&map, &report));
    println!("written: {} ({size} bytes)", args.output);
    Ok(())
}

fn read_elements(paths: &[String]) -> Result<Vec<osm::Element>, String> {
    let mut files = Vec::new();
    for path in paths {
        let text = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
        files.push(osm::parse(&text).map_err(|e| format!("cannot parse {path}: {e}"))?);
    }
    Ok(osm::merge(files))
}

fn write_map(map: &CityMap, path: &str) -> Result<usize, String> {
    let text = ron::to_string(map).map_err(|e| format!("cannot serialize the map: {e}"))?;
    fs::write(path, &text).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(text.len())
}
