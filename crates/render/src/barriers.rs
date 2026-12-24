//! Walls and gates of the player: bright raised strips with a soft glow on the ground.

use glam::{Vec2, Vec3};

use crate::color;

const WALL: Shape = Shape {
    half_width: 1.0,
    height: 3.0,
};
/// A gate is wider and a little taller, so that it shows where it covers a wall.
const GATE: Shape = Shape {
    half_width: 1.6,
    height: 3.3,
};
/// Smallest half width of a wall on the screen in points, so that it is seen from far away.
const SMALLEST_HALF_POINTS: f32 = 1.25;
/// How many times the glow is wider than the strip.
const GLOW_REACH: f32 = 5.0;
/// Part of the way to its colour that the glow takes the ground right beside the strip.
const GLOW_STRENGTH: f32 = 0.6;
/// The sides are darker than the top, so that the strip looks raised.
const SIDE_SHADE: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarrierLook {
    Wall,
    Gate,
}

/// A straight piece of a wall or a gate. Metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrierShape {
    pub start: Vec2,
    pub end: Vec2,
    pub kind: BarrierLook,
    /// 1 is whole, 0 is broken.
    pub strength: f32,
}

#[derive(Clone, Copy)]
struct Shape {
    half_width: f32,
    height: f32,
}

/// The place of a corner is `position + offset * half width`. The half width grows far away.
///
/// Must match `BarrierVertex` in `shaders.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrierVertex {
    position: [f32; 3],
    half_width: f32,
    offset: [f32; 2],
    /// Where the corner is inside the glow: 0 on the line of the strip, 1 at the edge.
    glow: [f32; 2],
    color: [f32; 3],
    smallest_half_points: f32,
    opacity: f32,
}

/// Triangles of the strips and of their glow.
#[derive(Default)]
pub struct BarrierMesh {
    pub strips: Vec<BarrierVertex>,
    pub glows: Vec<BarrierVertex>,
}

/// One straight piece that is being turned into triangles.
struct Piece {
    start: Vec2,
    end: Vec2,
    along: Vec2,
    side: Vec2,
    shape: Shape,
    color: Vec3,
    strength: f32,
}

impl BarrierMesh {
    pub fn new(barriers: &[BarrierShape]) -> Self {
        let mut mesh = Self::default();
        for piece in barriers.iter().filter_map(Piece::new) {
            mesh.add_strip(&piece);
            mesh.add_glow(&piece);
        }
        mesh
    }

    fn add_strip(&mut self, piece: &Piece) {
        // Corners around the strip. They reach past the ends, so that pieces join at turns.
        let corners = [
            (piece.start, -piece.along + piece.side),
            (piece.start, -piece.along - piece.side),
            (piece.end, piece.along - piece.side),
            (piece.end, piece.along + piece.side),
        ];
        let top = piece.shape.height;
        let vertex = |(anchor, offset): (Vec2, Vec2), height: f32, shade: f32| {
            piece
                .vertex(anchor.extend(height), offset, piece.shape.half_width)
                .painted(piece.color * shade, 1.0)
        };
        add_quad(
            &mut self.strips,
            corners.map(|corner| vertex(corner, top, 1.0)),
        );
        for index in 0..corners.len() {
            let [left, right] = [corners[index], corners[(index + 1) % corners.len()]];
            add_quad(
                &mut self.strips,
                [
                    vertex(left, 0.0, SIDE_SHADE),
                    vertex(right, 0.0, SIDE_SHADE),
                    vertex(right, top, SIDE_SHADE),
                    vertex(left, top, SIDE_SHADE),
                ],
            );
        }
    }

    /// The glow is a flat band with round ends.
    fn add_glow(&mut self, piece: &Piece) {
        let half_width = piece.shape.half_width * GLOW_REACH;
        let vertex = |anchor: Vec2, along: f32, side: f32| {
            let offset = piece.along * along + piece.side * side;
            let mut vertex = piece.vertex(anchor.extend(0.0), offset, half_width);
            vertex.glow = [along, side];
            vertex.painted(piece.color, GLOW_STRENGTH * piece.strength)
        };
        let sections = [
            [(piece.start, -1.0), (piece.start, 0.0)],
            [(piece.start, 0.0), (piece.end, 0.0)],
            [(piece.end, 0.0), (piece.end, 1.0)],
        ];
        for [(from, from_along), (to, to_along)] in sections {
            add_quad(
                &mut self.glows,
                [
                    vertex(from, from_along, -1.0),
                    vertex(to, to_along, -1.0),
                    vertex(to, to_along, 1.0),
                    vertex(from, from_along, 1.0),
                ],
            );
        }
    }
}

impl Piece {
    /// `None` for a broken piece and for a piece without length.
    fn new(barrier: &BarrierShape) -> Option<Self> {
        let along = (barrier.end - barrier.start).try_normalize()?;
        if barrier.strength <= 0.0 {
            return None;
        }
        let (shape, whole) = match barrier.kind {
            BarrierLook::Wall => (WALL, color::WALL),
            BarrierLook::Gate => (GATE, color::GATE),
        };
        let strength = barrier.strength.min(1.0);
        Some(Self {
            start: barrier.start,
            end: barrier.end,
            along,
            side: along.perp(),
            shape,
            color: color::barrier(whole, strength),
            strength,
        })
    }

    fn vertex(&self, position: Vec3, offset: Vec2, half_width: f32) -> BarrierVertex {
        BarrierVertex {
            position: position.to_array(),
            half_width,
            offset: offset.to_array(),
            glow: [0.0; 2],
            color: [0.0; 3],
            smallest_half_points: SMALLEST_HALF_POINTS * half_width / WALL.half_width,
            opacity: 0.0,
        }
    }
}

impl BarrierVertex {
    fn painted(self, color: Vec3, opacity: f32) -> Self {
        Self {
            color: color.to_array(),
            opacity,
            ..self
        }
    }
}

/// Two triangles from four corners that go around.
fn add_quad(vertices: &mut Vec<BarrierVertex>, corners: [BarrierVertex; 4]) {
    vertices.extend([0, 1, 2, 0, 2, 3].map(|index: usize| corners[index]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scene::*;

    fn barrier(kind: BarrierLook, strength: f32) -> BarrierShape {
        BarrierShape {
            start: Vec2::new(-60.0, 0.0),
            end: Vec2::new(60.0, 0.0),
            kind,
            strength,
        }
    }

    /// Colour at `place` with these barriers.
    fn seen(barriers: &[BarrierShape], distance: f32, place: Vec3) -> [u8; 3] {
        let camera = camera(distance, 0.0);
        let mut renderer = renderer(vec![]);
        renderer.set_barriers(barriers).unwrap();
        color_of(&snapshot(&mut renderer, &camera), &camera, place)
    }

    #[test]
    fn a_wall_is_cyan_and_a_gate_is_yellow() {
        let top = Vec3::new(0.0, 0.0, 3.0);

        let [red, green, blue] = seen(&[barrier(BarrierLook::Wall, 1.0)], 200.0, top);
        assert!(red < 160 && green > 220 && blue > 220);

        let [red, green, blue] = seen(&[barrier(BarrierLook::Gate, 1.0)], 200.0, top);
        assert!(red > 220 && green > 180 && blue < 110);
    }

    #[test]
    fn a_wall_glows_on_the_ground_beside_it() {
        let beside = Vec3::new(0.0, 2.5, 0.0);

        let ground = seen(&[], 200.0, beside);
        let glow = seen(&[barrier(BarrierLook::Wall, 1.0)], 200.0, beside);

        assert!(glow[1] > ground[1] + 20 && glow[2] > ground[2] + 20);
    }

    #[test]
    fn a_damaged_wall_is_darker_and_redder() {
        let top = Vec3::new(0.0, 0.0, 3.0);

        let whole = seen(&[barrier(BarrierLook::Wall, 1.0)], 200.0, top);
        let damaged = seen(&[barrier(BarrierLook::Wall, 0.2)], 200.0, top);

        assert!(damaged[1] < whole[1] - 50);
        assert!(damaged[0] > damaged[1]);
    }

    #[test]
    fn a_broken_wall_is_not_drawn() {
        let place = Vec3::ZERO;

        let ground = seen(&[], 200.0, place);

        assert_eq!(
            seen(&[barrier(BarrierLook::Wall, 0.0)], 200.0, place),
            ground
        );
    }

    #[test]
    fn a_far_wall_is_still_seen() {
        let [_, green, blue] = seen(&[barrier(BarrierLook::Wall, 1.0)], 4000.0, Vec3::ZERO);

        assert!(green > 180 && blue > 180);
    }

    #[test]
    fn a_house_hides_the_wall_that_runs_through_it() {
        let camera = camera(200.0, 0.0);
        let mut renderer = renderer(vec![house()]);
        let roof = Vec3::new(0.0, -10.0, 40.0);
        let bare = color_of(&snapshot(&mut renderer, &camera), &camera, roof);

        let mut through = barrier(BarrierLook::Wall, 1.0);
        through.start.y = -10.0;
        through.end.y = -10.0;
        renderer.set_barriers(&[through]).unwrap();

        assert_eq!(
            color_of(&snapshot(&mut renderer, &camera), &camera, roof),
            bare
        );
    }
}
