//! Turns the city model into two meshes: things that lie on the ground and things that stand on it.

use glam::{Vec2, Vec3};
use sim::city::{Area, BRIDGE_HEIGHT, Building, CityMap, Road, RoadLevel};

use crate::color;
use crate::mesh::Mesh;

/// How much the brightness of neighbouring houses may differ.
const BUILDING_SHADE_SPREAD: f32 = 0.16;

/// Taller houses are a little brighter, up to this height.
const TALL_BUILDING: f32 = 60.0;

pub struct CityMesh {
    /// Drawn in order, without hiding: later parts cover earlier ones.
    pub ground: Mesh,
    /// Hides what is behind it and casts shadows.
    pub standing: Mesh,
}

impl CityMesh {
    pub fn new(city: &CityMap) -> Self {
        Self {
            ground: ground_mesh(city),
            standing: standing_mesh(city),
        }
    }
}

fn ground_mesh(city: &CityMap) -> Mesh {
    let mut mesh = Mesh::default();
    if let Some(ground) = whole_map(city.size) {
        mesh.add_flat_area(&ground, 0.0, color::GROUND);
    }
    for area in &city.greenery {
        mesh.add_flat_area(area, 0.0, color::GREENERY);
    }
    for area in &city.water {
        mesh.add_flat_area(area, 0.0, color::WATER);
    }
    let mut roads: Vec<&Road> = city
        .roads
        .iter()
        .filter(|road| road.level != RoadLevel::Bridge)
        .collect();
    roads.sort_by_key(|road| road.kind);
    for road in roads {
        mesh.add_ribbon(&road.path, road.width, 0.0, color::road(road.kind));
    }
    mesh
}

fn standing_mesh(city: &CityMap) -> Mesh {
    let mut mesh = Mesh::default();
    for building in &city.buildings {
        mesh.add_block(
            &building.footprint,
            building.height,
            building_color(building),
        );
    }
    for wall in &city.walls {
        let paint = color::FORTRESS_WALL;
        mesh.add_raised_ribbon(&wall.path, wall.width, wall.height, paint, paint);
    }
    for road in city
        .roads
        .iter()
        .filter(|road| road.level == RoadLevel::Bridge)
    {
        mesh.add_raised_ribbon(
            &road.path,
            road.width,
            BRIDGE_HEIGHT,
            color::road(road.kind),
            color::BRIDGE_SIDE,
        );
    }
    mesh
}

fn whole_map(size: Vec2) -> Option<Area> {
    let half = size / 2.0;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    Area::new(
        corners.map(|(x, y)| Vec2::new(x, y) * half).to_vec(),
        vec![],
    )
}

fn building_color(building: &Building) -> Vec3 {
    let variety = stable_fraction(building.footprint.outline()[0]) - 0.5;
    let tallness = (building.height / TALL_BUILDING).min(1.0);
    color::BUILDING * (0.8 + variety * BUILDING_SHADE_SPREAD + tallness * 0.3)
}

/// The same point always gives the same number from 0 to 1, different points look random.
fn stable_fraction(point: Vec2) -> f32 {
    let mixed = point.x.to_bits().wrapping_mul(0x9e37_79b1) ^ point.y.to_bits();
    (mixed.wrapping_mul(0x85eb_ca6b) >> 16) as f32 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::city::RoadKind;

    fn city_with_road(level: RoadLevel) -> CityMap {
        CityMap {
            name: "Test".into(),
            size: Vec2::splat(100.0),
            buildings: vec![],
            walls: vec![],
            roads: vec![Road {
                kind: RoadKind::Street,
                path: vec![Vec2::ZERO, Vec2::new(20.0, 0.0)],
                width: 6.0,
                level,
            }],
            water: vec![],
            greenery: vec![],
        }
    }

    #[test]
    fn a_road_lies_on_the_ground_and_a_bridge_stands_above_it() {
        assert!(
            CityMesh::new(&city_with_road(RoadLevel::Ground))
                .standing
                .indices
                .is_empty()
        );

        let bridge = CityMesh::new(&city_with_road(RoadLevel::Bridge)).standing;
        let top = bridge.vertices.iter().map(|vertex| vertex.position[2]);
        assert_eq!(top.fold(0.0, f32::max), BRIDGE_HEIGHT);
    }

    #[test]
    fn stable_fraction_stays_between_zero_and_one() {
        for step in 0..1000 {
            let fraction = stable_fraction(Vec2::new(step as f32 * 3.7, -step as f32));
            assert!((0.0..=1.0).contains(&fraction));
        }
    }
}
