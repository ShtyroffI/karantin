//! Builds closed rings from the pieces of multipolygon relations.

use glam::Vec2;

#[derive(Debug, Default)]
pub struct Joined {
    /// Closed rings, without the repeated closing point.
    pub rings: Vec<Vec<Vec2>>,
    pub unclosed: usize,
}

/// Connects lines end to end, in either direction, until each chain closes.
pub fn join(mut lines: Vec<Vec<Vec2>>) -> Joined {
    lines.retain(|line| line.len() > 1);
    let mut joined = Joined::default();
    while let Some(mut chain) = lines.pop() {
        grow(&mut chain, &mut lines);
        if !is_closed(&chain) {
            // Collect the other end too, so that a broken ring is counted once.
            chain.reverse();
            grow(&mut chain, &mut lines);
        }
        if is_closed(&chain) {
            chain.pop();
            joined.rings.push(chain);
        } else {
            joined.unclosed += 1;
        }
    }
    joined
}

fn is_closed(chain: &[Vec2]) -> bool {
    chain.len() > 2 && chain.first() == chain.last()
}

fn grow(chain: &mut Vec<Vec2>, lines: &mut Vec<Vec<Vec2>>) {
    while !is_closed(chain) && extend(chain, lines) {}
}

/// Appends one line that starts or ends where the chain ends.
fn extend(chain: &mut Vec<Vec2>, lines: &mut Vec<Vec<Vec2>>) -> bool {
    let Some(&end) = chain.last() else {
        return false;
    };
    let Some(index) = lines
        .iter()
        .position(|line| line.first() == Some(&end) || line.last() == Some(&end))
    else {
        return false;
    };
    let mut next = lines.swap_remove(index);
    if next.first() != Some(&end) {
        next.reverse();
    }
    chain.extend(next.into_iter().skip(1));
    true
}

#[derive(Debug)]
pub struct Polygon {
    pub outline: Vec<Vec2>,
    pub holes: Vec<Vec<Vec2>>,
}

/// Gives every hole to the smallest outline around it. Returns the number of homeless holes too.
pub fn assign_holes(outlines: Vec<Vec<Vec2>>, holes: Vec<Vec<Vec2>>) -> (Vec<Polygon>, usize) {
    let mut polygons: Vec<Polygon> = outlines
        .into_iter()
        .map(|outline| Polygon {
            outline,
            holes: Vec::new(),
        })
        .collect();
    let mut homeless = 0;
    for hole in holes {
        let owner = polygons
            .iter_mut()
            .filter(|polygon| is_inside(&hole, &polygon.outline))
            .min_by(|a, b| surface(&a.outline).total_cmp(&surface(&b.outline)));
        match owner {
            Some(polygon) => polygon.holes.push(hole),
            None => homeless += 1,
        }
    }
    (polygons, homeless)
}

fn surface(ring: &[Vec2]) -> f32 {
    sim::city::signed_surface(ring).abs()
}

/// A hole may touch its outline, so most of its points decide, not any single one.
fn is_inside(hole: &[Vec2], outline: &[Vec2]) -> bool {
    let inside = hole.iter().filter(|&&p| contains(outline, p)).count();
    inside * 2 > hole.len()
}

fn contains(ring: &[Vec2], point: Vec2) -> bool {
    let edges = ring.iter().zip(ring.iter().cycle().skip(1));
    let crossings = edges.filter(|&(&a, &b)| {
        (a.y > point.y) != (b.y > point.y)
            && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
    });
    crossings.count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: &[(f32, f32)]) -> Vec<Vec2> {
        points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
    }

    fn square(min: f32, max: f32) -> Vec<Vec2> {
        line(&[(min, min), (max, min), (max, max), (min, max)])
    }

    #[test]
    fn lines_of_mixed_directions_join_into_one_ring() {
        let joined = join(vec![
            line(&[(0.0, 0.0), (1.0, 0.0)]),
            line(&[(1.0, 1.0), (1.0, 0.0)]),
            line(&[(0.0, 1.0), (0.0, 0.0)]),
            line(&[(0.0, 1.0), (1.0, 1.0)]),
        ]);

        assert_eq!(joined.unclosed, 0);
        assert_eq!(joined.rings.len(), 1);
        assert_eq!(joined.rings[0].len(), 4);
    }

    #[test]
    fn an_unclosed_chain_is_counted_and_dropped() {
        let joined = join(vec![
            line(&[(0.0, 0.0), (1.0, 0.0)]),
            line(&[(1.0, 0.0), (1.0, 1.0)]),
        ]);

        assert!(joined.rings.is_empty());
        assert_eq!(joined.unclosed, 1);
    }

    #[test]
    fn holes_go_to_the_smallest_outline_around_them() {
        let outlines = vec![square(0.0, 100.0), square(200.0, 300.0), square(10.0, 50.0)];
        let holes = vec![
            square(210.0, 220.0),
            square(20.0, 30.0),
            square(400.0, 410.0),
        ];

        let (polygons, homeless) = assign_holes(outlines, holes);

        assert_eq!(polygons[0].holes.len(), 0);
        assert_eq!(polygons[1].holes, [square(210.0, 220.0)]);
        assert_eq!(polygons[2].holes, [square(20.0, 30.0)]);
        assert_eq!(homeless, 1);
    }
}
