//! Shots and explosions of one moment.

use glam::{Vec2, Vec3};

use crate::color;
use crate::lines::Stroke;

const SHOT_POINTS: f32 = 1.0;
/// The tail of a tracer is weaker than its head, so that many shots do not turn into a wall.
const SHOT_TAIL_OPACITY: f32 = 0.15;

/// Something that is seen for a short time. `age` 0 has just happened, 1 is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Shot { from: Vec3, to: Vec3, age: f32 },
    Blast { center: Vec2, radius: f32, age: f32 },
}

/// Must match `Blast` in `shaders.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    center: [f32; 2],
    radius: f32,
    age: f32,
}

/// The effects that are not over, ready for the shaders.
#[derive(Default)]
pub struct EffectShapes {
    pub shots: Vec<Stroke>,
    pub blasts: Vec<Blast>,
}

impl EffectShapes {
    pub fn new(effects: &[Effect]) -> Self {
        let mut shapes = Self::default();
        for &effect in effects {
            shapes.add(effect);
        }
        shapes
    }

    fn add(&mut self, effect: Effect) {
        match effect {
            Effect::Shot { from, to, age } if age < 1.0 => {
                let color = color::TRACER.truncate();
                let opacity = color::TRACER.w * (1.0 - age.max(0.0));
                self.shots.push(Stroke::new(
                    from,
                    to,
                    SHOT_POINTS,
                    color.extend(opacity),
                    SHOT_TAIL_OPACITY,
                ));
            }
            Effect::Blast {
                center,
                radius,
                age,
            } if age < 1.0 => self.blasts.push(Blast {
                center: center.to_array(),
                radius,
                age: age.max(0.0),
            }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scene::*;

    fn seen(effects: &[Effect], place: Vec3) -> [u8; 3] {
        let camera = camera(100.0, 0.0);
        let mut renderer = renderer(vec![]);
        renderer.set_effects(effects).unwrap();
        color_of(&snapshot(&mut renderer, &camera), &camera, place)
    }

    fn shot(age: f32) -> Effect {
        Effect::Shot {
            from: Vec3::new(-20.0, 0.0, 1.0),
            to: Vec3::new(20.0, 0.0, 1.0),
            age,
        }
    }

    fn blast(age: f32) -> Effect {
        Effect::Blast {
            center: Vec2::ZERO,
            radius: 10.0,
            age,
        }
    }

    #[test]
    fn a_shot_is_a_yellow_tracer_that_fades() {
        let head = Vec3::new(15.0, 0.0, 1.0);
        let ground = seen(&[], head);

        let [red, green, blue] = seen(&[shot(0.0)], head);
        let old = seen(&[shot(0.8)], head);

        assert!(red > 200 && green > 170 && blue < red - 40);
        assert!(old[0] > ground[0] && old[0] < red - 40);
        assert_eq!(seen(&[shot(1.0)], head), ground);
    }

    #[test]
    fn a_new_blast_is_an_orange_flash() {
        let [red, green, blue] = seen(&[blast(0.2)], Vec3::new(3.0, 0.0, 0.0));

        assert!(red > 220 && (90..230).contains(&green) && blue < 130);
    }

    #[test]
    fn an_old_blast_is_a_ring_that_goes_away() {
        let middle = Vec3::ZERO;
        let rim = Vec3::new(9.0, 0.0, 0.0);
        let ground = seen(&[], middle);

        assert_eq!(seen(&[blast(0.6)], middle), ground);
        assert!(seen(&[blast(0.6)], rim)[0] > ground[0] + 40);
        assert_eq!(seen(&[blast(1.0)], rim), seen(&[], rim));
    }
}
