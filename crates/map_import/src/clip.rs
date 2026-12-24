//! Clipping to the map rectangle, which is centred on the origin.

use glam::Vec2;

use crate::projection::round_point;

/// Sutherland-Hodgman. A concave ring that leaves the map twice stays one ring, joined along the
/// border, which covers the same surface.
pub fn clip_ring(ring: &[Vec2], half_size: Vec2) -> Vec<Vec2> {
    let mut ring = ring.to_vec();
    for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
        ring = clip_to_side(&ring, axis, sign, sign * half_size[axis]);
    }
    ring
}

/// Keeps the part of the ring on the inner side of the line `point[axis] == limit`.
fn clip_to_side(ring: &[Vec2], axis: usize, sign: f32, limit: f32) -> Vec<Vec2> {
    let is_inside = |p: Vec2| sign * p[axis] <= sign * limit;
    let mut clipped = Vec::with_capacity(ring.len());
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if is_inside(a) {
            clipped.push(a);
        }
        if is_inside(a) != is_inside(b) {
            let mut crossing = a.lerp(b, (limit - a[axis]) / (b[axis] - a[axis]));
            crossing[axis] = limit;
            clipped.push(round_point(crossing));
        }
    }
    clipped
}

/// Cuts a path into the pieces that lie on the map.
pub fn clip_path(path: &[Vec2], half_size: Vec2) -> Vec<Vec<Vec2>> {
    let mut pieces = Vec::new();
    let mut piece: Vec<Vec2> = Vec::new();
    for segment in path.windows(2) {
        match clip_segment(segment[0], segment[1], half_size) {
            Some((start, end)) => {
                if piece.last() != Some(&start) {
                    finish(&mut piece, &mut pieces);
                    piece.push(start);
                }
                if end != start {
                    piece.push(end);
                }
            }
            None => finish(&mut piece, &mut pieces),
        }
    }
    finish(&mut piece, &mut pieces);
    pieces
}

fn finish(piece: &mut Vec<Vec2>, pieces: &mut Vec<Vec<Vec2>>) {
    let piece = std::mem::take(piece);
    if piece.len() > 1 {
        pieces.push(piece);
    }
}

/// Liang-Barsky. Returns the part of the segment inside the rectangle.
fn clip_segment(a: Vec2, b: Vec2, half_size: Vec2) -> Option<(Vec2, Vec2)> {
    let step = b - a;
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for axis in 0..2 {
        if step[axis] == 0.0 {
            if a[axis].abs() > half_size[axis] {
                return None;
            }
            continue;
        }
        let low = (-half_size[axis] - a[axis]) / step[axis];
        let high = (half_size[axis] - a[axis]) / step[axis];
        enter = enter.max(low.min(high));
        leave = leave.min(low.max(high));
    }
    let at = |t: f32| {
        if t <= 0.0 {
            a
        } else if t >= 1.0 {
            b
        } else {
            round_point((a + step * t).clamp(-half_size, half_size))
        }
    };
    (enter <= leave).then(|| (at(enter), at(leave)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Vec2 = Vec2::new(10.0, 10.0);

    fn v(x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn a_ring_is_cut_at_the_border() {
        let ring = [v(0.0, 0.0), v(20.0, 0.0), v(20.0, 20.0), v(0.0, 20.0)];

        let clipped = clip_ring(&ring, HALF);

        assert_eq!(clipped.len(), 4);
        assert_eq!(sim::city::signed_surface(&clipped), 100.0);
    }

    #[test]
    fn a_ring_outside_disappears() {
        let ring = [v(20.0, 20.0), v(30.0, 20.0), v(30.0, 30.0)];

        assert!(clip_ring(&ring, HALF).is_empty());
    }

    #[test]
    fn a_path_that_leaves_and_returns_becomes_two_pieces() {
        let path = [v(0.0, 0.0), v(20.0, 0.0), v(20.0, 5.0), v(0.0, 5.0)];

        let pieces = clip_path(&path, HALF);

        assert_eq!(
            pieces,
            [
                vec![v(0.0, 0.0), v(10.0, 0.0)],
                vec![v(10.0, 5.0), v(0.0, 5.0)],
            ]
        );
    }

    #[test]
    fn a_segment_crossing_the_whole_map_keeps_its_middle() {
        let pieces = clip_path(&[v(-20.0, 1.0), v(20.0, 1.0)], HALF);

        assert_eq!(pieces, [vec![v(-10.0, 1.0), v(10.0, 1.0)]]);
    }
}
