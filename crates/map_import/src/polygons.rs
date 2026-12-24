//! The polygons of a way or of a multipolygon relation.

use glam::Vec2;

use crate::osm::{Element, ElementKind};
use crate::projection::Projection;
use crate::rings::{self, Polygon};

#[derive(Debug, Default)]
pub struct Polygons {
    pub polygons: Vec<Polygon>,
    pub unclosed_rings: usize,
    pub homeless_holes: usize,
}

pub fn polygons(element: &Element, projection: &Projection) -> Polygons {
    let (outer, inner) = match element.kind {
        ElementKind::Way => (vec![projection.project_line(&element.geometry)], Vec::new()),
        ElementKind::Relation => (
            member_lines(element, projection, "outer"),
            member_lines(element, projection, "inner"),
        ),
        ElementKind::Node => return Polygons::default(),
    };
    let outer = rings::join(outer);
    let inner = rings::join(inner);
    let (polygons, homeless_holes) = rings::assign_holes(outer.rings, inner.rings);
    Polygons {
        polygons,
        unclosed_rings: outer.unclosed + inner.unclosed,
        homeless_holes,
    }
}

fn member_lines(element: &Element, projection: &Projection, role: &str) -> Vec<Vec<Vec2>> {
    element
        .members
        .iter()
        .filter(|member| member.kind == ElementKind::Way && member.role == role)
        .map(|member| projection.project_line(&member.geometry))
        .collect()
}
