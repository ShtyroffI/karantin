//! Triangles in the form the video chip reads.

use glam::{Vec2, Vec3};
use sim::city::Area;

use crate::triangulate::triangulate;

/// Must match `Vertex` in `shaders.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Walls get darker towards the ground, as if less light reached the bottom.
const WALL_BOTTOM_SHADE: f32 = 0.55;

const CAP_CORNERS: usize = 10;

/// Longest allowed corner of a ribbon, in half-widths. Sharper turns are cut.
const MITER_LIMIT: f32 = 2.0;

impl Mesh {
    pub fn add_flat_area(&mut self, area: &Area, height: f32, color: Vec3) {
        let surface = triangulate(area);
        let first = self.next_index();
        for point in surface.points {
            self.add_vertex(point.extend(height), Vec3::Z, color);
        }
        let indices = surface.triangles.into_iter().flatten();
        self.indices.extend(indices.map(|index| first + index));
    }

    /// Adds a block with a flat top and vertical sides standing on the ground.
    pub fn add_block(&mut self, footprint: &Area, height: f32, color: Vec3) {
        self.add_flat_area(footprint, height, color);
        for ring in footprint.rings() {
            for (index, &start) in ring.iter().enumerate() {
                self.add_side(start, ring[(index + 1) % ring.len()], height, color);
            }
        }
    }

    /// Adds a flat strip along a path, with round ends that close the gaps at crossings.
    pub fn add_ribbon(&mut self, path: &[Vec2], width: f32, height: f32, color: Vec3) {
        let edges = ribbon_edges(path, width);
        let first = self.next_index();
        for &(left, right) in &edges {
            self.add_vertex(left.extend(height), Vec3::Z, color);
            self.add_vertex(right.extend(height), Vec3::Z, color);
        }
        for segment in 0..edges.len().saturating_sub(1) as u32 {
            let [left, right, next_left, next_right] =
                [0, 1, 2, 3].map(|i| first + segment * 2 + i);
            self.indices
                .extend([left, right, next_right, left, next_right, next_left]);
        }
        for cap in caps(path, width) {
            self.add_convex(&cap, height, color);
        }
    }

    /// Adds a wall or a bridge: a strip raised above the ground, with sides.
    pub fn add_raised_ribbon(
        &mut self,
        path: &[Vec2],
        width: f32,
        height: f32,
        top: Vec3,
        side: Vec3,
    ) {
        self.add_ribbon(path, width, height, top);
        for pair in ribbon_edges(path, width).windows(2) {
            let [(left, right), (next_left, next_right)] = [pair[0], pair[1]];
            self.add_side(right, next_right, height, side);
            self.add_side(next_left, left, height, side);
        }
        for cap in caps(path, width) {
            for (index, &start) in cap.iter().enumerate() {
                self.add_side(start, cap[(index + 1) % cap.len()], height, side);
            }
        }
    }

    /// The visible face is on the right when looking from `start` to `end`.
    fn add_side(&mut self, start: Vec2, end: Vec2, height: f32, color: Vec3) {
        let normal = -(end - start).perp().normalize_or_zero().extend(0.0);
        let first = self.next_index();
        let bottom = color * WALL_BOTTOM_SHADE;
        self.add_vertex(start.extend(0.0), normal, bottom);
        self.add_vertex(end.extend(0.0), normal, bottom);
        self.add_vertex(end.extend(height), normal, color);
        self.add_vertex(start.extend(height), normal, color);
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|index| first + index));
    }

    fn add_convex(&mut self, corners: &[Vec2], height: f32, color: Vec3) {
        let first = self.next_index();
        for corner in corners {
            self.add_vertex(corner.extend(height), Vec3::Z, color);
        }
        for corner in 2..corners.len() as u32 {
            self.indices
                .extend([first, first + corner - 1, first + corner]);
        }
    }

    fn add_vertex(&mut self, position: Vec3, normal: Vec3, color: Vec3) {
        self.vertices.push(Vertex {
            position: position.to_array(),
            normal: normal.to_array(),
            color: color.to_array(),
        });
    }

    fn next_index(&self) -> u32 {
        self.vertices.len() as u32
    }
}

/// Round ends of a strip, corners counter-clockwise.
fn caps(path: &[Vec2], width: f32) -> impl Iterator<Item = [Vec2; CAP_CORNERS]> {
    let corners: [Vec2; CAP_CORNERS] = std::array::from_fn(|corner| {
        let angle = corner as f32 / CAP_CORNERS as f32 * std::f32::consts::TAU;
        Vec2::from_angle(angle) * width / 2.0
    });
    let ends = path.first().into_iter().chain(path.last());
    ends.map(move |&end| corners.map(|corner| end + corner))
}

/// Left and right border points of a strip along the path.
fn ribbon_edges(path: &[Vec2], width: f32) -> Vec<(Vec2, Vec2)> {
    (0..path.len())
        .map(|index| {
            let point = path[index];
            let before = index.checked_sub(1).map(|previous| path[previous]);
            let after = path.get(index + 1).copied();
            let offset = corner_offset(before, point, after) * width / 2.0;
            (point + offset, point - offset)
        })
        .collect()
}

/// Offset to the left border for a strip with a half-width of one.
fn corner_offset(before: Option<Vec2>, point: Vec2, after: Option<Vec2>) -> Vec2 {
    let incoming = before.map(|before| (point - before).normalize_or_zero());
    let outgoing = after.map(|after| (after - point).normalize_or_zero());
    let (incoming, outgoing) = match (incoming, outgoing) {
        (Some(incoming), Some(outgoing)) => (incoming, outgoing),
        (Some(only), None) | (None, Some(only)) => (only, only),
        (None, None) => return Vec2::ZERO,
    };
    let bisector = (incoming + outgoing).normalize_or(outgoing).perp();
    let stretch = 1.0 / bisector.dot(outgoing.perp()).max(1.0 / MITER_LIMIT);
    bisector * stretch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_block() -> Mesh {
        let corners = vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        let mut mesh = Mesh::default();
        mesh.add_block(&Area::new(corners, vec![]).unwrap(), 2.0, Vec3::ONE);
        mesh
    }

    fn triangle_normals(mesh: &Mesh) -> Vec<(Vec3, Vec3)> {
        mesh.indices
            .chunks(3)
            .map(|triangle| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
                let [pa, pb, pc] = [a, b, c].map(|vertex| Vec3::from(vertex.position));
                ((pb - pa).cross(pc - pa).normalize(), Vec3::from(a.normal))
            })
            .collect()
    }

    #[test]
    fn block_has_a_top_and_four_sides() {
        assert_eq!(unit_block().indices.len(), (2 + 4 * 2) * 3);
    }

    #[test]
    fn every_triangle_faces_its_normal() {
        let mut mesh = unit_block();
        let bend = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)];
        mesh.add_raised_ribbon(&bend, 2.0, 3.0, Vec3::ONE, Vec3::ONE);

        for (actual, stored) in triangle_normals(&mesh) {
            assert!(actual.dot(stored) > 0.99, "{actual} against {stored}");
        }
    }

    #[test]
    fn raised_ribbon_has_nothing_hanging_in_the_air() {
        let mut mesh = Mesh::default();
        mesh.add_raised_ribbon(&[Vec2::ZERO, Vec2::X * 9.0], 2.0, 3.0, Vec3::ONE, Vec3::ONE);
        let reach = |height: f32| {
            let level = mesh.vertices.iter().filter(|v| v.position[2] == height);
            level.map(|v| v.position[0]).fold(f32::MIN, f32::max)
        };

        assert_eq!(reach(0.0), reach(3.0));
    }

    #[test]
    fn ribbon_keeps_its_width_in_a_right_turn() {
        let bend = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)];

        let edges = ribbon_edges(&bend, 2.0);

        assert!(edges[1].0.distance(Vec2::new(9.0, 1.0)) < 0.001);
        assert!(edges[1].1.distance(Vec2::new(11.0, -1.0)) < 0.001);
    }

    #[test]
    fn a_path_that_turns_back_has_no_broken_points() {
        let back = [Vec2::ZERO, Vec2::X, Vec2::ZERO];

        assert!(
            ribbon_edges(&back, 2.0)
                .iter()
                .all(|(left, right)| left.is_finite() && right.is_finite())
        );
    }
}
