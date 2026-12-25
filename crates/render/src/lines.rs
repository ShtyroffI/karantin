//! Thin strokes with the same width on the screen at any height, and the lines made of them.

use glam::{Vec2, Vec3, Vec4};

use crate::color;

const LINE_POINTS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineColor {
    Zone,
    Forbidden,
    /// The roof of the house that a card is about.
    Roof,
}

/// A level path. Metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Vec2>,
    pub is_closed: bool,
    pub color: LineColor,
    /// Above the ground.
    pub height: f32,
}

impl Line {
    /// Straight pieces of the path.
    fn pieces(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        let closing = self
            .points
            .last()
            .zip(self.points.first())
            .filter(|_| self.is_closed);
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing.map(|(&last, &first)| (last, first)))
    }
}

/// A straight stroke between two places.
///
/// Must match `Stroke` in `shaders.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    start: [f32; 3],
    width_points: f32,
    end: [f32; 3],
    /// Part of the colour's opacity that the start has. The end has all of it.
    start_opacity: f32,
    color: [f32; 4],
}

impl Stroke {
    pub fn new(start: Vec3, end: Vec3, width_points: f32, color: Vec4, start_opacity: f32) -> Self {
        Self {
            start: start.to_array(),
            width_points,
            end: end.to_array(),
            start_opacity,
            color: color.to_array(),
        }
    }
}

pub fn line_strokes(lines: &[Line]) -> Vec<Stroke> {
    lines
        .iter()
        .flat_map(|line| {
            let color = color::line(line.color);
            line.pieces().map(move |(start, end)| {
                let (start, end) = (start.extend(line.height), end.extend(line.height));
                Stroke::new(start, end, LINE_POINTS, color, 1.0)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scene::*;

    fn across(color: LineColor) -> Line {
        Line {
            points: vec![Vec2::new(-60.0, -10.0), Vec2::new(60.0, -10.0)],
            is_closed: false,
            color,
            height: 0.0,
        }
    }

    #[test]
    fn a_line_is_seen_over_a_house() {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(vec![house()]);
        let roof = Vec3::new(0.0, -10.0, 0.0);
        let bare = color_of(&snapshot(&mut renderer, &camera), &camera, roof);

        renderer.set_lines(&[across(LineColor::Forbidden)]).unwrap();
        let [red, green, blue] = color_of(&snapshot(&mut renderer, &camera), &camera, roof);

        assert_ne!([red, green, blue], bare);
        assert!(red > 220 && green < 160 && blue < 160);
    }

    #[test]
    fn a_line_is_as_thin_far_away_as_near() {
        let width = |distance| {
            let mut renderer = renderer(vec![]);
            renderer.set_lines(&[across(LineColor::Roof)]).unwrap();
            let picture = snapshot(&mut renderer, &camera(distance, 0.0));
            (0..SIDE)
                .filter(|&row| color_at(&picture, MIDDLE, row)[0] > 120)
                .count()
        };

        assert!((2..=4).contains(&width(100.0)));
        assert!((2..=4).contains(&width(4000.0)));
    }

    #[test]
    fn a_line_at_a_height_lies_on_the_roof() {
        let camera = camera(300.0, 0.8);
        let mut renderer = renderer(vec![]);
        let line = Line {
            height: 40.0,
            ..across(LineColor::Roof)
        };

        renderer.set_lines(&[line]).unwrap();
        let picture = snapshot(&mut renderer, &camera);

        let [on_the_line, below] =
            [40.0, 0.0].map(|up| color_of(&picture, &camera, Vec3::new(0.0, -10.0, up)));
        assert!(on_the_line[0] > 200);
        assert!(below[0] < 100);
    }

    #[test]
    fn a_closed_line_has_one_piece_more() {
        let mut line = across(LineColor::Zone);
        line.points.push(Vec2::new(0.0, 50.0));
        let open = line_strokes(&[line.clone()]).len();

        line.is_closed = true;

        assert_eq!(open, 2);
        assert_eq!(line_strokes(&[line]).len(), 3);
    }
}
