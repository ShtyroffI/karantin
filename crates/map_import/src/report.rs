//! The summary printed after an import.

use std::fmt::Write;

use sim::city::{Area, CityMap, RoadKind, RoadLevel};

use crate::convert::Report;

pub fn summary(map: &CityMap, report: &Report) -> String {
    let mut text = String::new();
    // Writing into a String cannot fail.
    let _ = write_summary(&mut text, map, report);
    text
}

fn write_summary(out: &mut String, map: &CityMap, report: &Report) -> std::fmt::Result {
    writeln!(out, "map: {:.0} x {:.0} m", map.size.x, map.size.y)?;
    writeln!(
        out,
        "buildings: {} (heights: {} tagged, {} estimated)",
        map.buildings.len(),
        report.tagged_heights,
        report.estimated_heights
    )?;
    writeln!(out, "walls: {}", map.walls.len())?;
    write_roads(out, map)?;
    write_areas(out, "water", &map.water, map)?;
    write_areas(out, "greenery", &map.greenery, map)?;
    writeln!(
        out,
        "skipped: {} unclosed rings, {} holes without outline, {} degenerate polygons, \
         {} buildings outside, {} underground, {} tunnels, {} other highways",
        report.unclosed_rings,
        report.homeless_holes,
        report.degenerate_polygons,
        report.buildings_outside,
        report.underground_buildings,
        report.tunnels,
        report.ignored_roads
    )
}

fn write_roads(out: &mut String, map: &CityMap) -> std::fmt::Result {
    let bridges = map
        .roads
        .iter()
        .filter(|road| road.level == RoadLevel::Bridge)
        .count();
    write!(out, "roads: {} ({bridges} bridge)", map.roads.len())?;
    for kind in [
        RoadKind::Avenue,
        RoadKind::Street,
        RoadKind::Service,
        RoadKind::Footpath,
        RoadKind::Rail,
    ] {
        let count = map.roads.iter().filter(|road| road.kind == kind).count();
        write!(out, ", {kind:?} {count}")?;
    }
    writeln!(out)
}

fn write_areas(out: &mut String, label: &str, areas: &[Area], map: &CityMap) -> std::fmt::Result {
    let surface: f32 = areas.iter().map(Area::surface).sum();
    writeln!(
        out,
        "{label}: {} areas, {:.2} km2 ({:.1}% of the map)",
        areas.len(),
        surface / 1e6,
        100.0 * surface / (map.size.x * map.size.y)
    )
}
