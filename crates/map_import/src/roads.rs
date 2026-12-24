//! Which ways are roads, and what kind.

use sim::city::{RoadKind, RoadLevel};

use crate::osm::Element;
use crate::tags;

const LANE_WIDTH: f32 = 3.25;
const NARROWEST: f32 = 1.0;
const WIDEST: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Classified {
    Road {
        kind: RoadKind,
        width: f32,
        level: RoadLevel,
    },
    Tunnel,
    /// Planned, under construction, a surface rather than a line, or a kind the game ignores.
    Ignored,
    NotARoad,
}

pub fn classify(element: &Element) -> Classified {
    let highway = element.tag("highway");
    let is_rail = element.tag("railway") == Some("rail");
    if highway.is_none() && !is_rail {
        return Classified::NotARoad;
    }
    if matches!(element.tag("tunnel"), Some("yes")) {
        return Classified::Tunnel;
    }
    let kind = match highway {
        Some(value) => highway_kind(value),
        None => Some(RoadKind::Rail),
    };
    match kind {
        Some(kind) if element.tag("area") != Some("yes") => Classified::Road {
            kind,
            width: width(element, kind),
            level: level(element),
        },
        _ => Classified::Ignored,
    }
}

fn level(element: &Element) -> RoadLevel {
    if element.tag("tunnel") == Some("building_passage") {
        RoadLevel::Passage
    } else if element.tag("bridge").is_some_and(|value| value != "no") {
        RoadLevel::Bridge
    } else {
        RoadLevel::Ground
    }
}

fn highway_kind(value: &str) -> Option<RoadKind> {
    match value.strip_suffix("_link").unwrap_or(value) {
        "primary" | "secondary" | "tertiary" | "trunk" | "motorway" => Some(RoadKind::Avenue),
        "residential" | "unclassified" | "living_street" | "pedestrian" => Some(RoadKind::Street),
        "service" | "track" => Some(RoadKind::Service),
        "footway" | "path" | "steps" | "cycleway" => Some(RoadKind::Footpath),
        _ => None,
    }
}

fn width(element: &Element, kind: RoadKind) -> f32 {
    let tagged = element.tag("width").and_then(tags::metres);
    let from_lanes = || {
        let has_lanes = matches!(kind, RoadKind::Avenue | RoadKind::Street);
        let lanes = element.tag("lanes").and_then(tags::positive)?;
        has_lanes.then_some(lanes * LANE_WIDTH)
    };
    tagged
        .or_else(from_lanes)
        .unwrap_or_else(|| default_width(kind))
        .clamp(NARROWEST, WIDEST)
}

fn default_width(kind: RoadKind) -> f32 {
    match kind {
        RoadKind::Avenue => 13.0,
        RoadKind::Street => 7.0,
        RoadKind::Service => 4.0,
        RoadKind::Footpath => 2.0,
        RoadKind::Rail => 2.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::tests_support::way;

    fn road(tags: &[(&str, &str)]) -> (RoadKind, f32) {
        match classify(&way(tags, &[])) {
            Classified::Road { kind, width, .. } => (kind, width),
            other => panic!("{tags:?} is {other:?}"),
        }
    }

    #[test]
    fn kinds_and_default_widths() {
        let cases = [
            ("motorway_link", RoadKind::Avenue, 13.0),
            ("tertiary", RoadKind::Avenue, 13.0),
            ("living_street", RoadKind::Street, 7.0),
            ("track", RoadKind::Service, 4.0),
            ("steps", RoadKind::Footpath, 2.0),
        ];
        for (highway, kind, width) in cases {
            assert_eq!(road(&[("highway", highway)]), (kind, width), "{highway}");
        }
        assert_eq!(road(&[("railway", "rail")]), (RoadKind::Rail, 2.5));
    }

    #[test]
    fn width_comes_from_the_tag_then_the_lanes() {
        let primary = ("highway", "primary");

        assert_eq!(road(&[primary, ("width", "9"), ("lanes", "6")]).1, 9.0);
        assert_eq!(road(&[primary, ("lanes", "2")]).1, 6.5);
        assert_eq!(road(&[("highway", "service"), ("lanes", "2")]).1, 4.0);
        assert_eq!(road(&[primary, ("width", "100")]).1, 40.0);
        assert_eq!(road(&[primary, ("width", "0.2")]).1, 1.0);
    }

    #[test]
    fn bridges_and_passages_differ_from_roads_on_the_ground() {
        let level_with = |key, value| {
            let element = way(&[("highway", "footway"), (key, value)], &[]);
            match classify(&element) {
                Classified::Road { level, .. } => level,
                other => panic!("{other:?} is not a road"),
            }
        };

        assert_eq!(level_with("bridge", "yes"), RoadLevel::Bridge);
        assert_eq!(level_with("bridge", "no"), RoadLevel::Ground);
        assert_eq!(level_with("tunnel", "building_passage"), RoadLevel::Passage);
    }

    #[test]
    fn tunnels_and_unbuilt_roads_are_skipped() {
        let classified = |tags: &[(&str, &str)]| classify(&way(tags, &[]));

        let tunnel = [("highway", "footway"), ("tunnel", "yes")];
        assert_eq!(classified(&tunnel), Classified::Tunnel);
        assert_eq!(classified(&[("highway", "proposed")]), Classified::Ignored);
        let square = [("highway", "pedestrian"), ("area", "yes")];
        assert_eq!(classified(&square), Classified::Ignored);
        assert_eq!(classified(&[("railway", "tram")]), Classified::NotARoad);
    }
}
