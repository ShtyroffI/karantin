//! Building heights.

use crate::osm::Element;
use crate::tags;

const LEVEL_HEIGHT: f32 = 3.2;
const ROOF_HEIGHT: f32 = 1.0;
const LOWEST: f32 = 2.5;
const HIGHEST: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Height {
    pub metres: f32,
    pub is_estimated: bool,
}

/// `surface` is the footprint in square metres.
pub fn building_height(element: &Element, surface: f32) -> Height {
    let tagged = tagged_height(element);
    let metres = tagged.unwrap_or_else(|| estimate(element.tag("building"), surface));
    Height {
        metres: metres.clamp(LOWEST, HIGHEST),
        is_estimated: tagged.is_none(),
    }
}

fn tagged_height(element: &Element) -> Option<f32> {
    let explicit = element.tag("height").and_then(tags::metres);
    explicit.or_else(|| {
        let levels = element.tag("building:levels").and_then(tags::positive)?;
        Some(levels * LEVEL_HEIGHT + ROOF_HEIGHT)
    })
}

fn estimate(kind: Option<&str>, surface: f32) -> f32 {
    match kind {
        Some("garage" | "garages" | "shed" | "roof" | "service" | "ruins") => 3.5,
        Some("house" | "detached") => 6.5,
        Some("church" | "cathedral" | "chapel") => 18.0,
        _ if surface < 100.0 => 4.5,
        _ if surface < 400.0 => 8.0,
        _ => 12.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::tests_support::way;

    fn height(tags: &[(&str, &str)], surface: f32) -> f32 {
        building_height(&way(tags, &[]), surface).metres
    }

    #[test]
    fn height_tag_wins_over_levels() {
        let tags = [("height", "12.5 m"), ("building:levels", "9")];

        assert_eq!(height(&tags, 50.0), 12.5);
    }

    #[test]
    fn levels_are_used_without_a_readable_height() {
        let tags = [("height", "tall"), ("building:levels", "5")];

        assert_eq!(height(&tags, 50.0), 17.0);
    }

    #[test]
    fn estimates_follow_kind_then_surface() {
        assert_eq!(height(&[("building", "garage")], 1000.0), 3.5);
        assert_eq!(height(&[("building", "house")], 1000.0), 6.5);
        assert_eq!(height(&[("building", "chapel")], 10.0), 18.0);
        assert_eq!(height(&[("building", "yes")], 99.0), 4.5);
        assert_eq!(height(&[("building", "yes")], 100.0), 8.0);
        assert_eq!(height(&[("building", "yes")], 400.0), 12.0);
    }

    #[test]
    fn heights_are_clamped() {
        assert_eq!(height(&[("height", "1")], 50.0), 2.5);
        assert_eq!(height(&[("height", "900")], 50.0), 150.0);
    }
}
