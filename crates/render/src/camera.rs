//! A camera that looks at a point on the ground and moves around it.

use std::f32::consts::{FRAC_PI_4, TAU};

use glam::camera::rh::proj::directx::perspective;
use glam::camera::rh::view::look_at_mat4;
use glam::{Mat4, Vec2, Vec3};

const FIELD_OF_VIEW: f32 = FRAC_PI_4;
const NEAREST: f32 = 60.0;
/// Far enough to see the arena of the last wave in the smallest window.
const FARTHEST: f32 = 10_000.0;
/// Radians between a straight look down and the lowest camera position.
const LARGEST_TILT: f32 = 1.3;
const START_TILT: f32 = 0.75;
/// Ground farther than this many camera distances is too close to the horizon to grab:
/// there one pixel covers kilometres.
const LONGEST_REACH: f32 = 4.0;
/// Part of the map visible from the start position.
const START_ZOOM: f32 = 0.55;

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    target: Vec2,
    distance: f32,
    heading: f32,
    tilt: f32,
    map_size: Vec2,
    aspect: f32,
}

impl Camera {
    pub fn new(map_size: Vec2) -> Self {
        Self {
            target: Vec2::ZERO,
            distance: (map_size.max_element() * START_ZOOM).clamp(NEAREST, FARTHEST),
            heading: 0.0,
            tilt: START_TILT,
            map_size,
            aspect: 1.0,
        }
    }

    pub fn set_aspect(&mut self, width: f32, height: f32) {
        if width > 0.0 && height > 0.0 {
            self.aspect = width / height;
        }
    }

    pub fn distance(&self) -> f32 {
        self.distance
    }

    pub fn look_at(&mut self, target: Vec2) {
        let half = self.map_size / 2.0;
        self.target = target.clamp(-half, half);
    }

    /// Moves over the ground: `x` to the right, `y` forward, in metres.
    pub fn slide(&mut self, offset: Vec2) {
        self.look_at(self.target + Vec2::from_angle(self.heading).rotate(offset));
    }

    /// Turns around the target. Positive angles turn the camera to the left.
    pub fn turn(&mut self, angle: f32) {
        self.heading = (self.heading + angle).rem_euclid(TAU);
    }

    /// Positive angles lower the camera towards the horizon.
    pub fn lean(&mut self, angle: f32) {
        self.tilt = (self.tilt + angle).clamp(0.0, LARGEST_TILT);
    }

    /// Changes the distance. A factor below one moves closer.
    pub fn zoom(&mut self, factor: f32) {
        // Trackpads may report a pinch that is not a number.
        if !factor.is_finite() {
            return;
        }
        self.distance = (self.distance * factor).clamp(NEAREST, FARTHEST);
    }

    /// Zooms and keeps the ground under the cursor in place.
    pub fn zoom_at(&mut self, cursor: Vec2, factor: f32) {
        let before = self.ground_at(cursor);
        self.zoom(factor);
        if let (Some(before), Some(after)) = (before, self.ground_at(cursor)) {
            self.look_at(self.target + before - after);
        }
    }

    /// Moves so that the ground grabbed at one cursor position gets to another.
    pub fn drag(&mut self, from: Vec2, to: Vec2) {
        if let (Some(from), Some(to)) = (self.ground_at(from), self.ground_at(to)) {
            self.look_at(self.target + from - to);
        }
    }

    /// The ground point under the cursor, or `None` when the cursor is above or near the horizon.
    ///
    /// Cursor coordinates run from -1 to 1, `x` to the right and `y` up.
    pub fn ground_at(&self, cursor: Vec2) -> Option<Vec2> {
        let (start, direction) = self.ray(cursor);
        if direction.z >= 0.0 {
            return None;
        }
        let ground = (start - direction * (start.z / direction.z)).truncate();
        let reach = self.distance * LONGEST_REACH;
        (ground.distance(self.target) <= reach).then_some(ground)
    }

    /// The line from the camera through the cursor: where it starts and where it goes.
    pub fn ray(&self, cursor: Vec2) -> (Vec3, Vec3) {
        let to_world = self.view_projection().inverse();
        let start = to_world.project_point3(cursor.extend(0.0));
        (start, to_world.project_point3(cursor.extend(0.5)) - start)
    }

    /// Where the camera is in the world.
    pub(crate) fn eye(&self) -> Vec3 {
        let (sin, cos) = self.tilt.sin_cos();
        self.target.extend(0.0) + (Vec3::Z * cos - self.forward() * sin) * self.distance
    }

    /// How much the view enlarges heights: 1 / tan of half the field of view.
    pub(crate) fn projection_y_scale(&self) -> f32 {
        (FIELD_OF_VIEW / 2.0).tan().recip()
    }

    /// The direction on the ground that the camera faces.
    fn forward(&self) -> Vec3 {
        Vec2::from_angle(self.heading).perp().extend(0.0)
    }

    pub fn view_projection(&self) -> Mat4 {
        let (sin, cos) = self.tilt.sin_cos();
        let target = self.target.extend(0.0);
        let up = self.forward() * cos + Vec3::Z * sin;

        let near = self.distance * 0.05;
        let far = self.distance + self.map_size.length() * 1.5;
        perspective(FIELD_OF_VIEW, self.aspect, near, far) * look_at_mat4(self.eye(), target, up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        let mut camera = Camera::new(Vec2::splat(4000.0));
        camera.set_aspect(16.0, 9.0);
        camera
    }

    fn assert_near(actual: Vec2, expected: Vec2) {
        assert!(
            actual.distance(expected) < 1.0,
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn target_is_in_the_middle_of_the_screen() {
        let mut camera = camera();
        camera.look_at(Vec2::new(300.0, -200.0));

        assert_near(
            camera.ground_at(Vec2::ZERO).unwrap(),
            Vec2::new(300.0, -200.0),
        );
    }

    #[test]
    fn north_is_up_and_east_is_right_at_the_start() {
        let camera = camera();

        assert!(camera.ground_at(Vec2::new(0.0, 0.3)).unwrap().y > 0.0);
        assert!(camera.ground_at(Vec2::new(0.3, 0.0)).unwrap().x > 0.0);
    }

    #[test]
    fn sliding_follows_the_heading() {
        let mut camera = camera();
        camera.turn(std::f32::consts::FRAC_PI_2);
        camera.slide(Vec2::new(0.0, 100.0));

        assert_near(
            camera.ground_at(Vec2::ZERO).unwrap(),
            Vec2::new(-100.0, 0.0),
        );
    }

    #[test]
    fn zoom_keeps_the_ground_under_the_cursor() {
        let mut camera = camera();
        let cursor = Vec2::new(0.4, -0.3);
        let before = camera.ground_at(cursor).unwrap();
        camera.zoom_at(cursor, 0.5);

        assert_near(camera.ground_at(cursor).unwrap(), before);
    }

    #[test]
    fn dragged_ground_stays_under_the_cursor() {
        let mut camera = camera();
        let (from, to) = (Vec2::new(0.1, 0.1), Vec2::new(-0.2, -0.3));
        let grabbed = camera.ground_at(from).unwrap();
        camera.drag(from, to);

        assert_near(camera.ground_at(to).unwrap(), grabbed);
    }

    #[test]
    fn zoom_near_the_horizon_keeps_the_place() {
        let mut camera = camera();
        camera.lean(10.0);
        let before = camera.target;
        camera.zoom_at(Vec2::new(0.0, 0.6), 0.9);

        assert_near(camera.target, before);
    }

    #[test]
    fn broken_zoom_factor_is_ignored() {
        let mut camera = camera();
        let before = camera.clone();
        camera.zoom_at(Vec2::splat(0.3), f32::NAN);

        assert_near(camera.target, before.target);
        assert_eq!(camera.distance(), before.distance());
    }

    #[test]
    fn camera_stays_over_the_map_and_above_the_ground() {
        let mut camera = camera();
        camera.slide(Vec2::splat(1.0e6));
        camera.zoom(0.0);
        camera.lean(10.0);

        assert_near(camera.ground_at(Vec2::ZERO).unwrap(), Vec2::splat(2000.0));
        assert_eq!(camera.distance(), NEAREST);
        assert_eq!(camera.ground_at(Vec2::new(0.0, 0.99)), None);
    }
}
