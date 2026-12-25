//! Colours of the city.

use glam::{Vec3, Vec4};
use sim::city::RoadKind;
use sim::troops::TroopKind;

use crate::houses::HousePaint;
use crate::lines::LineColor;

pub const BACKGROUND: Vec3 = rgb(0x0f1217);
pub const GROUND: Vec3 = rgb(0x232830);
pub const WATER: Vec3 = rgb(0x1b4a6b);
pub const GREENERY: Vec3 = rgb(0x2b4634);
pub const BUILDING: Vec3 = rgb(0xb3ab9b);
pub const FORTRESS_WALL: Vec3 = rgb(0xa5503c);
pub const BRIDGE_SIDE: Vec3 = rgb(0x6d7683);
/// Slightly warm white. The sun does not light people, so that they read everywhere.
pub const PERSON: Vec3 = rgb(0xf7f3ea);
pub const BITTEN: Vec3 = rgb(0xffc62e);
pub const ZOMBIE: Vec3 = rgb(0x54ff3d);
/// What the ground under a dense group of zombies glows up to. Darker than houses and people,
/// so that the glow leaves them readable.
pub const ZOMBIE_CLOUD: Vec3 = rgb(0x37b02a);

/// Part of its brightness that the grey city outside the arena keeps.
pub const OUTSIDE_BRIGHTNESS: f32 = 0.55;

/// A tint made from how light the ground is: `gain * lightness + base`, in screen values.
pub struct Tint {
    pub gain: Vec3,
    pub base: Vec3,
}

/// Teal.
pub const ZONE_TINT: Tint = Tint {
    gain: Vec3::new(0.45, 1.45, 1.4),
    base: Vec3::new(0.0, 38.0 / 255.0, 44.0 / 255.0),
};
/// Purple.
pub const CATCHMENT_TINT: Tint = Tint {
    gain: Vec3::new(1.2, 0.65, 1.1),
    base: Vec3::new(28.0 / 255.0, 0.0, 26.0 / 255.0),
};
/// Part of the way to its tint that marked ground goes.
pub const TINT_STRENGTH: f32 = 0.6;

pub const WALL: Vec3 = rgb(0x7af0ff);
pub const GATE: Vec3 = rgb(0xffd23f);
/// What walls and gates turn into as they lose strength: orange at half, dark red near broken.
const WORN_BARRIER: Vec3 = rgb(0xf0702c);
const RUINED_BARRIER: Vec3 = rgb(0x8c1c14);

/// Colour of a wall or a gate. `strength` is 1 for a whole one and near 0 for a broken one.
/// The way goes over orange, because a straight mix of cyan and red is grey.
pub fn barrier(whole: Vec3, strength: f32) -> Vec3 {
    if strength >= 0.5 {
        WORN_BARRIER.lerp(whole, strength * 2.0 - 1.0)
    } else {
        RUINED_BARRIER.lerp(WORN_BARRIER, strength * 2.0)
    }
}

/// Warm yellow. The last number is the opacity of a new shot.
pub const TRACER: Vec4 = see_through(rgb(0xffdc6b), 0.85);
pub const BLAST_CORE: Vec3 = rgb(0xfff0b0);
pub const BLAST_FLASH: Vec3 = rgb(0xff8a1f);
pub const BLAST_RING: Vec3 = rgb(0xffa340);

/// Height of a house in metres and its screen colour, from the lowest step to the highest.
pub const HEIGHT_STEPS: [(f32, [u8; 3]); 8] = [
    (4.0, [158, 150, 130]),
    (7.0, [176, 190, 200]),
    (10.0, [140, 195, 240]),
    (15.0, [75, 155, 240]),
    (22.0, [40, 105, 230]),
    (32.0, [35, 60, 200]),
    (50.0, [25, 28, 140]),
    (100.0, [14, 11, 84]),
];

/// Colour of a house of this height. Between two steps the screen colours are mixed.
pub fn height(metres: f32) -> Vec3 {
    let above = HEIGHT_STEPS.partition_point(|&(step, _)| step <= metres);
    let (low, low_color) = HEIGHT_STEPS[above.saturating_sub(1)];
    let (high, high_color) = HEIGHT_STEPS[above.min(HEIGHT_STEPS.len() - 1)];
    let part = if high > low {
        (metres - low) / (high - low)
    } else {
        0.0
    };
    let screen = |color: [u8; 3]| Vec3::from(color.map(f32::from)) / 255.0;
    let mixed = screen(low_color).lerp(screen(high_color), part);
    mixed * mixed
}

/// How far the colour of a range is from the colour of its house towards white.
const RANGE_LIGHTER: f32 = 0.25;

/// Lighter than the house of the troop.
pub fn range(kind: TroopKind) -> Vec3 {
    paint(HousePaint::Troop(kind)).lerp(Vec3::ONE, RANGE_LIGHTER)
}

/// The outline of the range under the cursor.
pub const HOVERED_RANGE: Vec4 = see_through(rgb(0xf2f6ff), 0.7);

pub const fn paint(paint: HousePaint) -> Vec3 {
    match paint {
        HousePaint::Troop(TroopKind::Garrison) => rgb(0xd6348c),
        HousePaint::Troop(TroopKind::Sniper) => rgb(0xf0c846),
        HousePaint::Troop(TroopKind::Mortar) => rgb(0xcd96eb),
        HousePaint::Troop(TroopKind::Turret) => rgb(0x508cff),
        HousePaint::Troop(TroopKind::Depot) => rgb(0xff8c28),
        HousePaint::Allowed => rgb(0xeef8ff),
        HousePaint::Forbidden => rgb(0xe8403c),
    }
}

/// Light and a little transparent.
pub const fn line(color: LineColor) -> Vec4 {
    match color {
        LineColor::Zone => see_through(rgb(0xc4f8ff), 0.85),
        LineColor::Roof => see_through(rgb(0xf7faff), 0.95),
        LineColor::Forbidden => see_through(rgb(0xff6e66), 0.9),
    }
}

pub const fn road(kind: RoadKind) -> Vec3 {
    match kind {
        RoadKind::Footpath => rgb(0x323943),
        RoadKind::Service => rgb(0x39414c),
        RoadKind::Rail => rgb(0x4a3f45),
        RoadKind::Street => rgb(0x47505d),
        RoadKind::Avenue => rgb(0x5a6574),
    }
}

const fn see_through(color: Vec3, opacity: f32) -> Vec4 {
    Vec4::new(color.x, color.y, color.z, opacity)
}

/// Converts a `0xRRGGBB` screen colour to the linear light values used by the shaders.
const fn rgb(hex: u32) -> Vec3 {
    Vec3::new(
        linear((hex >> 16) & 0xff),
        linear((hex >> 8) & 0xff),
        linear(hex & 0xff),
    )
}

/// Square curve: close to sRGB and usable in constants, where `powf` is not available.
const fn linear(channel: u32) -> f32 {
    let value = channel as f32 / 255.0;
    value * value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(color: [u8; 3]) -> Vec3 {
        let value = Vec3::from(color.map(f32::from)) / 255.0;
        value * value
    }

    fn is_near(color: Vec3, expected: [u8; 3]) -> bool {
        color.distance(screen(expected)) < 0.001
    }

    #[test]
    fn a_step_of_the_scale_has_exactly_its_colour() {
        for (metres, color) in HEIGHT_STEPS {
            assert!(is_near(height(metres), color), "{metres} m");
        }
    }

    #[test]
    fn between_two_steps_the_screen_colours_are_mixed() {
        let between = height(13.0);

        assert!(is_near(between, [101, 171, 240]), "{between}");
    }

    #[test]
    fn beyond_the_ends_of_the_scale_the_colour_stays() {
        assert_eq!(height(0.0), height(4.0));
        assert_eq!(height(250.0), height(100.0));
    }
}
