//! What is under the cursor, and whether the left button clicks or drags.

use glam::Vec2;
use render::Camera;
use sim::skyline::Skyline;

/// A press and a release this close together are a click, in points.
const LARGEST_SHAKE: f32 = 4.0;

/// The place of the city under the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    pub ground: Vec2,
    pub house: Option<usize>,
    /// How much ground one point of the screen covers there.
    pub metres_per_point: f32,
}

impl Pointer {
    /// `cursor` runs from -1 to 1, and `point` is one point of the screen to the right in the
    /// same coordinates. `None` above the horizon.
    pub fn new(camera: &Camera, skyline: &Skyline, cursor: Vec2, point: f32) -> Option<Self> {
        let ground = camera.ground_at(cursor)?;
        let beside = camera.ground_at(cursor + Vec2::new(point, 0.0))?;
        let (start, direction) = camera.ray(cursor);
        Some(Self {
            ground,
            house: skyline.first_house(start, direction),
            metres_per_point: ground.distance(beside),
        })
    }

    /// Metres of ground covered by this many points of the screen.
    pub fn reach(&self, points: f32) -> f32 {
        points * self.metres_per_point
    }
}

/// Tells a click from a drag. Places are in points of the window.
#[derive(Default)]
pub struct ClickDetector {
    pressed_at: Option<Vec2>,
}

impl ClickDetector {
    pub fn press(&mut self, place: Vec2) {
        self.pressed_at = Some(place);
    }

    /// `true` once, when the held cursor has moved too far for a click.
    pub fn moved(&mut self, place: Vec2) -> bool {
        let is_far = |start: Vec2| start.distance(place) > LARGEST_SHAKE;
        let becomes_drag = self.pressed_at.is_some_and(is_far);
        if becomes_drag {
            self.pressed_at = None;
        }
        becomes_drag
    }

    /// `true` when the button was released where it was pressed.
    pub fn release(&mut self) -> bool {
        self.pressed_at.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_city;

    #[test]
    fn a_small_shake_is_a_click_and_a_long_move_is_a_drag() {
        let mut clicks = ClickDetector::default();
        clicks.press(Vec2::ZERO);
        assert!(!clicks.moved(Vec2::splat(2.0)));
        assert!(clicks.release());

        clicks.press(Vec2::ZERO);
        assert!(clicks.moved(Vec2::new(5.0, 0.0)));
        assert!(!clicks.moved(Vec2::ZERO), "a drag starts once");
        assert!(!clicks.release());
    }

    #[test]
    fn the_pointer_finds_the_house_and_the_scale() {
        let mut camera = Camera::new(Vec2::splat(2000.0));
        camera.look_at(Vec2::new(10.0, 10.0));
        camera.lean(-10.0);
        camera.zoom(0.0);
        let ground = test_city::ground();

        let pointer = Pointer::new(&camera, ground.skyline(), Vec2::ZERO, 0.01).unwrap();

        assert_eq!(pointer.house, Some(test_city::LARGE));
        assert!(pointer.ground.distance(Vec2::new(10.0, 10.0)) < 1.0);
        assert!(pointer.metres_per_point > 0.0);
        assert_eq!(pointer.reach(10.0), 10.0 * pointer.metres_per_point);
    }
}
