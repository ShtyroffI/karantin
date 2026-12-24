//! Cuts a polygon with holes into triangles by clipping its "ears".

use glam::{DVec2, Vec2};
use sim::city::Area;

/// Three indices into `Triangulation::points`, counter-clockwise.
pub type Triangle = [u32; 3];

pub struct Triangulation {
    pub points: Vec<Vec2>,
    pub triangles: Vec<Triangle>,
}

pub fn triangulate(area: &Area) -> Triangulation {
    let points: Vec<Vec2> = area.rings().flatten().copied().collect();
    let polygon = Polygon {
        points: points.iter().map(|point| point.as_dvec2()).collect(),
    };
    let ring = polygon.join_holes(area);
    Triangulation {
        triangles: polygon.clip_ears(ring),
        points,
    }
}

struct Polygon {
    points: Vec<DVec2>,
}

impl Polygon {
    /// Connects every hole to the outline with a zero-width bridge, which leaves one ring.
    fn join_holes(&self, area: &Area) -> Vec<u32> {
        let mut next_index = 0;
        let mut rings = area.rings().map(|ring| {
            let first = next_index;
            next_index += ring.len() as u32;
            (first..next_index).collect::<Vec<u32>>()
        });
        let mut joined = rings.next().unwrap_or_default();
        let mut holes: Vec<Vec<u32>> = rings.collect();

        // The rightmost hole goes first, so that its bridge cannot cross a hole not joined yet.
        holes.sort_by(|a, b| self.rightmost_x(b).total_cmp(&self.rightmost_x(a)));
        for hole in holes {
            self.join_hole(&mut joined, hole);
        }
        joined
    }

    fn rightmost_x(&self, ring: &[u32]) -> f64 {
        ring.iter()
            .map(|&index| self.point(index).x)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn join_hole(&self, ring: &mut Vec<u32>, mut hole: Vec<u32>) {
        let Some(start) = (0..hole.len())
            .max_by(|&a, &b| self.point(hole[a]).x.total_cmp(&self.point(hole[b]).x))
        else {
            return;
        };
        hole.rotate_left(start);
        // A hole outside its outline is broken data: the area is then drawn without the hole.
        let Some(bridge) = self.visible_position(ring, self.point(hole[0])) else {
            return;
        };
        let way_back = [hole[0], ring[bridge]];
        ring.splice(bridge + 1..bridge + 1, hole.into_iter().chain(way_back));
    }

    /// Finds a ring position that can be connected to `from` without crossing the ring.
    fn visible_position(&self, ring: &[u32], from: DVec2) -> Option<usize> {
        let (edge, hit) = self.first_edge_to_the_right(ring, from)?;
        let next = (edge + 1) % ring.len();
        let candidate = if self.point(ring[edge]).x > self.point(ring[next]).x {
            edge
        } else {
            next
        };

        let corner = self.point(ring[candidate]);
        let blocking = (0..ring.len()).filter(|&position| {
            let point = self.point(ring[position]);
            point != corner
                && self.is_reflex(ring, position)
                && triangle_contains([from, hit, corner], point)
        });
        let by_angle_then_distance = |position: usize| {
            let offset = self.point(ring[position]) - from;
            ((offset.y / offset.x).abs(), offset.length_squared())
        };
        blocking
            .min_by(|&a, &b| {
                let (a, b) = (by_angle_then_distance(a), by_angle_then_distance(b));
                a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
            })
            .or(Some(candidate))
    }

    fn first_edge_to_the_right(&self, ring: &[u32], from: DVec2) -> Option<(usize, DVec2)> {
        (0..ring.len())
            .filter_map(|position| {
                let a = self.point(ring[position]);
                let b = self.point(ring[(position + 1) % ring.len()]);
                // Only upward edges face a point inside a counter-clockwise ring.
                if a.y > from.y || b.y < from.y || a.y == b.y {
                    return None;
                }
                let x = a.x + (from.y - a.y) / (b.y - a.y) * (b.x - a.x);
                (x >= from.x).then_some((position, DVec2::new(x, from.y)))
            })
            .min_by(|a, b| a.1.x.total_cmp(&b.1.x))
    }

    fn clip_ears(&self, mut ring: Vec<u32>) -> Vec<Triangle> {
        let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
        let mut position = 0;
        let mut misses = 0;
        while ring.len() > 3 {
            position %= ring.len();
            // After a full turn without an ear the ring touches itself: cut anyway to finish.
            let is_stuck = misses > ring.len();
            if is_stuck || self.is_flat(&ring, position) || self.is_ear(&ring, position) {
                self.push_corner(&mut triangles, &ring, position);
                ring.remove(position);
                misses = 0;
                // Skipping a corner spreads the cuts and avoids long thin triangles.
                position += usize::from(!is_stuck);
            } else {
                position += 1;
                misses += 1;
            }
        }
        if ring.len() == 3 {
            self.push_corner(&mut triangles, &ring, 1);
        }
        triangles
    }

    fn push_corner(&self, triangles: &mut Vec<Triangle>, ring: &[u32], position: usize) {
        if self.turn(ring, position) > 0.0 {
            triangles.push(corner(ring, position));
        }
    }

    fn is_ear(&self, ring: &[u32], position: usize) -> bool {
        if self.is_reflex(ring, position) {
            return false;
        }
        let ear = corner(ring, position).map(|index| self.point(index));
        !(0..ring.len()).any(|other| {
            let point = self.point(ring[other]);
            !ear.contains(&point) && triangle_contains(ear, point) && self.is_reflex(ring, other)
        })
    }

    fn is_flat(&self, ring: &[u32], position: usize) -> bool {
        self.turn(ring, position) == 0.0
    }

    fn is_reflex(&self, ring: &[u32], position: usize) -> bool {
        self.turn(ring, position) <= 0.0
    }

    /// Positive when the ring turns left at this position.
    fn turn(&self, ring: &[u32], position: usize) -> f64 {
        let [a, b, c] = corner(ring, position).map(|index| self.point(index));
        (b - a).perp_dot(c - b)
    }

    fn point(&self, index: u32) -> DVec2 {
        self.points[index as usize]
    }
}

fn corner(ring: &[u32], position: usize) -> Triangle {
    let count = ring.len();
    [
        ring[(position + count - 1) % count],
        ring[position],
        ring[(position + 1) % count],
    ]
}

/// Works for both windings. Points on the border count as inside.
fn triangle_contains([a, b, c]: [DVec2; 3], point: DVec2) -> bool {
    let sides = [
        (b - a).perp_dot(point - a),
        (c - b).perp_dot(point - b),
        (a - c).perp_dot(point - c),
    ];
    sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f32, f32)]) -> Vec<Vec2> {
        points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
    }

    fn square(x: f32, y: f32, size: f32) -> Vec<Vec2> {
        ring(&[(x, y), (x + size, y), (x + size, y + size), (x, y + size)])
    }

    fn covered_surface(area: &Area) -> f32 {
        let result = triangulate(area);
        result
            .triangles
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|index| result.points[index as usize]);
                (b - a).perp_dot(c - a) / 2.0
            })
            .sum()
    }

    fn assert_fully_covered(area: Area) {
        let (covered, expected) = (covered_surface(&area), area.surface());
        assert!(
            (covered - expected).abs() < expected * 0.001,
            "covered {covered} of {expected}"
        );
    }

    #[test]
    fn square_needs_two_triangles() {
        let area = Area::new(square(0.0, 0.0, 10.0), vec![]).unwrap();

        assert_eq!(triangulate(&area).triangles.len(), 2);
        assert_fully_covered(area);
    }

    #[test]
    fn concave_outline_is_covered() {
        let comb = ring(&[
            (0.0, 0.0),
            (50.0, 0.0),
            (50.0, 30.0),
            (40.0, 5.0),
            (30.0, 30.0),
            (20.0, 5.0),
            (10.0, 30.0),
            (5.0, 5.0),
            (0.0, 30.0),
        ]);

        assert_fully_covered(Area::new(comb, vec![]).unwrap());
    }

    #[test]
    fn holes_stay_empty() {
        let holes = vec![
            square(10.0, 10.0, 10.0),
            square(60.0, 12.0, 20.0),
            square(30.0, 60.0, 25.0),
            square(62.0, 62.0, 5.0),
        ];

        assert_fully_covered(Area::new(square(0.0, 0.0, 100.0), holes).unwrap());
    }

    #[test]
    fn points_on_a_straight_line_are_fine() {
        let outline = ring(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (10.0, 0.0),
            (10.0, 5.0),
            (10.0, 10.0),
            (0.0, 10.0),
        ]);

        assert_fully_covered(Area::new(outline, vec![]).unwrap());
    }

    #[test]
    fn long_wavy_river_with_an_island_is_covered() {
        let bank = |side: f32| {
            move |step: i32| {
                let x = step as f32 * 10.0;
                Vec2::new(x, (x / 90.0).sin() * 200.0 + side)
            }
        };
        let mut outline: Vec<Vec2> = (0..400).map(bank(-60.0)).collect();
        outline.extend((0..400).rev().map(bank(60.0)));

        assert_fully_covered(Area::new(outline, vec![square(1995.0, -50.0, 20.0)]).unwrap());
    }
}
