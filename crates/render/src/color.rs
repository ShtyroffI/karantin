//! Colours of the city.

use glam::Vec3;
use sim::city::RoadKind;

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

pub const fn road(kind: RoadKind) -> Vec3 {
    match kind {
        RoadKind::Footpath => rgb(0x323943),
        RoadKind::Service => rgb(0x39414c),
        RoadKind::Rail => rgb(0x4a3f45),
        RoadKind::Street => rgb(0x47505d),
        RoadKind::Avenue => rgb(0x5a6574),
    }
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
