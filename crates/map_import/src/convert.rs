//! Turns tagged elements into the city model.

use std::collections::HashSet;

use glam::Vec2;
use sim::city::{Area, Building, CityMap, Road, Wall};

use crate::clip::{clip_path, clip_ring};
use crate::heights::building_height;
use crate::osm::{Element, ElementKind};
use crate::polygons::polygons;
use crate::projection::{Bounds, Projection};
use crate::rings::Polygon;
use crate::roads::{Classified, classify};
use crate::tags;

const WALL_WIDTH: f32 = 4.0;
const WALL_HEIGHT: f32 = 12.0;

/// What did not go into the map as it is, and where heights came from.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub tagged_heights: usize,
    pub estimated_heights: usize,
    pub unclosed_rings: usize,
    pub homeless_holes: usize,
    pub degenerate_polygons: usize,
    pub buildings_outside: usize,
    pub underground_buildings: usize,
    pub tunnels: usize,
    pub ignored_roads: usize,
}

pub fn convert(name: String, bounds: Bounds, elements: &[Element]) -> (CityMap, Report) {
    let projection = Projection::new(bounds);
    let mut converter = Converter {
        map: CityMap {
            name,
            size: projection.half_size() * 2.0,
            buildings: Vec::new(),
            walls: Vec::new(),
            roads: Vec::new(),
            water: Vec::new(),
            greenery: Vec::new(),
        },
        projection,
        report: Report::default(),
        outlines: building_outlines(elements),
    };
    for element in elements {
        if element.kind != ElementKind::Node {
            converter.add(element);
        }
    }
    (converter.map, converter.report)
}

struct Converter {
    projection: Projection,
    map: CityMap,
    report: Report,
    /// Ways that are already drawn as the outline of a building relation.
    outlines: HashSet<u64>,
}

impl Converter {
    fn add(&mut self, element: &Element) {
        let is_drawn_twice =
            element.kind == ElementKind::Way && self.outlines.contains(&element.id);
        if is_building(element) && !is_drawn_twice {
            if is_underground(element) {
                self.report.underground_buildings += 1;
            } else {
                self.add_buildings(element);
            }
        }
        if is_water(element) {
            let areas = self.clipped_areas(element);
            self.map.water.extend(areas);
        }
        if is_greenery(element) {
            let areas = self.clipped_areas(element);
            self.map.greenery.extend(areas);
        }
        if element.kind == ElementKind::Way {
            if element.tag("barrier") == Some("city_wall") {
                self.add_wall(element);
            }
            self.add_roads(element);
        }
    }

    fn polygons(&mut self, element: &Element) -> Vec<Polygon> {
        let found = polygons(element, &self.projection);
        self.report.unclosed_rings += found.unclosed_rings;
        self.report.homeless_holes += found.homeless_holes;
        found.polygons
    }

    fn add_buildings(&mut self, element: &Element) {
        for polygon in self.polygons(element) {
            let Some(footprint) = Area::new(polygon.outline, polygon.holes) else {
                self.report.degenerate_polygons += 1;
                continue;
            };
            if !self.map.contains(average(footprint.outline())) {
                self.report.buildings_outside += 1;
                continue;
            }
            let height = building_height(element, footprint.surface());
            if height.is_estimated {
                self.report.estimated_heights += 1;
            } else {
                self.report.tagged_heights += 1;
            }
            self.map.buildings.push(Building {
                footprint,
                height: height.metres,
            });
        }
    }

    /// Areas cut to the map. Those entirely outside vanish without being counted.
    fn clipped_areas(&mut self, element: &Element) -> Vec<Area> {
        let half_size = self.projection.half_size();
        let mut areas = Vec::new();
        for polygon in self.polygons(element) {
            let outline = clip_ring(&polygon.outline, half_size);
            if outline.is_empty() {
                continue;
            }
            let holes = polygon
                .holes
                .iter()
                .map(|hole| clip_ring(hole, half_size))
                .collect();
            match Area::new(outline, holes) {
                Some(area) => areas.push(area),
                None => self.report.degenerate_polygons += 1,
            }
        }
        areas
    }

    fn add_wall(&mut self, element: &Element) {
        let mut path = self.projection.project_line(&element.geometry);
        path.dedup();
        let height = element.tag("height").and_then(tags::metres);
        for path in clip_path(&path, self.projection.half_size()) {
            self.map.walls.push(Wall {
                path,
                width: WALL_WIDTH,
                height: height.unwrap_or(WALL_HEIGHT),
            });
        }
    }

    fn add_roads(&mut self, element: &Element) {
        match classify(element) {
            Classified::Road { kind, width, level } => {
                let mut path = self.projection.project_line(&element.geometry);
                path.dedup();
                for path in clip_path(&path, self.projection.half_size()) {
                    self.map.roads.push(Road {
                        kind,
                        path,
                        width,
                        level,
                    });
                }
            }
            Classified::Tunnel => self.report.tunnels += 1,
            Classified::Ignored => self.report.ignored_roads += 1,
            Classified::NotARoad => {}
        }
    }
}

fn is_building(element: &Element) -> bool {
    element.tag("building").is_some_and(|value| value != "no")
}

fn building_outlines(elements: &[Element]) -> HashSet<u64> {
    elements
        .iter()
        .filter(|element| element.kind == ElementKind::Relation && is_building(element))
        .flat_map(|relation| &relation.members)
        .filter(|member| member.kind == ElementKind::Way && member.role == "outer")
        .map(|member| member.id)
        .collect()
}

fn is_underground(element: &Element) -> bool {
    ["location", "parking"]
        .iter()
        .any(|key| element.tag(key) == Some("underground"))
}

fn is_water(element: &Element) -> bool {
    element.tag("natural") == Some("water") || element.tag("waterway") == Some("riverbank")
}

fn is_greenery(element: &Element) -> bool {
    let is_leisure = matches!(
        element.tag("leisure"),
        Some("park" | "garden" | "pitch" | "stadium")
    ) && element.tag("building").is_none();
    is_leisure
        || element.tag("natural") == Some("wood")
        || matches!(element.tag("landuse"), Some("grass" | "forest"))
}

fn average(points: &[Vec2]) -> Vec2 {
    points.iter().sum::<Vec2>() / points.len() as f32
}

#[cfg(test)]
mod tests {
    use sim::city::RoadLevel;

    use super::*;
    use crate::osm::tests_support::{relation, way};

    /// Roughly 222 m by 222 m around (0, 0).
    fn convert_ways(elements: &[Element]) -> (CityMap, Report) {
        let bounds = Bounds::new(-0.001, -0.001, 0.001, 0.001).unwrap();
        convert("Test".into(), bounds, elements)
    }

    const SQUARE: [(f64, f64); 5] = [
        (0.0, 0.0),
        (0.0, 0.0005),
        (0.0005, 0.0005),
        (0.0005, 0.0),
        (0.0, 0.0),
    ];

    fn town() -> Vec<Element> {
        let line = [(0.0, -0.002), (0.0, 0.002)];
        vec![
            way(&[("building", "yes")], &SQUARE),
            way(&[("natural", "water")], &SQUARE),
            way(&[("leisure", "park")], &SQUARE),
            way(&[("barrier", "city_wall")], &SQUARE),
            way(&[("highway", "residential"), ("bridge", "yes")], &line),
            way(&[("highway", "path"), ("tunnel", "yes")], &line),
        ]
    }

    #[test]
    fn every_kind_of_element_reaches_the_map() {
        let (map, report) = convert_ways(&town());

        assert_eq!(map.buildings.len(), 1);
        assert_eq!(map.water.len(), 1);
        assert_eq!(map.greenery.len(), 1);
        assert_eq!(map.walls[0].path.first(), map.walls[0].path.last());
        assert_eq!(map.roads.len(), 1);
        assert_eq!(map.roads[0].level, RoadLevel::Bridge);
        assert!(map.roads[0].path.iter().all(|&point| map.contains(point)));
        assert_eq!(report.tunnels, 1);
        assert_eq!(report.estimated_heights, 1);
    }

    #[test]
    fn a_courtyard_stays_open() {
        let yard = [
            (0.0002, 0.0002),
            (0.0002, 0.0003),
            (0.0003, 0.0003),
            (0.0003, 0.0002),
            (0.0002, 0.0002),
        ];
        let rings: [(&str, &[(f64, f64)]); 2] = [("outer", &SQUARE), ("inner", &yard)];
        let (map, _) = convert_ways(&[relation(&[("building", "yes")], &rings)]);

        let footprint = &map.buildings[0].footprint;
        assert_eq!(footprint.holes().len(), 1);
        // The yard is a fifth of the house in each direction.
        let solid = Area::new(footprint.outline().to_vec(), vec![]).unwrap();
        assert!((footprint.surface() / solid.surface() - 24.0 / 25.0).abs() < 0.01);
    }

    #[test]
    fn a_house_tagged_on_its_outline_too_is_drawn_once() {
        let mut house = relation(&[("building", "yes")], &[("outer", &SQUARE)]);
        house.members[0].id = 7;
        let mut outline = way(&[("building", "yes")], &SQUARE);
        outline.id = 7;

        let (map, _) = convert_ways(&[outline, house]);

        assert_eq!(map.buildings.len(), 1);
    }

    #[test]
    fn underground_car_parks_are_not_buildings() {
        let (map, report) = convert_ways(&[way(
            &[("building", "yes"), ("parking", "underground")],
            &SQUARE,
        )]);

        assert!(map.buildings.is_empty());
        assert_eq!(report.underground_buildings, 1);
    }

    #[test]
    fn a_wall_ends_at_the_border_of_the_map() {
        let line = [(0.0, -0.002), (0.0, 0.002)];
        let (map, _) = convert_ways(&[way(&[("barrier", "city_wall")], &line)]);

        assert_eq!(map.walls.len(), 1);
        assert!(map.walls[0].path.iter().all(|&point| map.contains(point)));
    }

    #[test]
    fn the_map_survives_a_ron_round_trip() {
        let (map, _) = convert_ways(&town());

        let text = ron::to_string(&map).unwrap();

        assert_eq!(ron::from_str::<CityMap>(&text).unwrap(), map);
    }
}
