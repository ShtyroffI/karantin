//! Colour on the ground, cell by cell: the safe zone and where people will come to it from.

use std::ffi::c_void;
use std::ptr::NonNull;

use glam::{Vec2, Vec4};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::*;

use crate::color::{self, Tint};
use crate::error::RenderError;
use crate::renderer::Encoder;
use crate::targets::{PixelSize, texture_descriptor};

const MARKS_TEXTURE: usize = 0;
const MARKS_STYLE: usize = 2;
/// Bytes of one cell in the texture: how much it is in the zone and in the catchment.
const CELL_BYTES: usize = 2;

/// What the ground of one cell shows.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroundMark {
    #[default]
    None,
    /// People from here will go to the zone.
    Catchment,
    /// Inside the safe zone.
    Zone,
}

/// A grid of marks over a part of the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundMarks {
    /// South-west corner of the first cell, metres.
    pub south_west: Vec2,
    /// Side of a cell, metres.
    pub cell: f32,
    pub columns: usize,
    pub rows: usize,
    /// Rows from south to north, cells from west to east.
    pub marks: Vec<GroundMark>,
}

impl GroundMarks {
    fn fills_its_grid(&self) -> bool {
        self.cell > 0.0
            && self.columns > 0
            && self.rows > 0
            && self.columns.checked_mul(self.rows) == Some(self.marks.len())
    }
}

/// Must match `MarkStyle` in `shaders.metal`.
#[repr(C)]
struct MarkStyle {
    south_west: Vec2,
    /// Width and height of the whole grid in metres.
    extent: Vec2,
    zone_gain: Vec4,
    zone_base: Vec4,
    catchment_gain: Vec4,
    catchment_base: Vec4,
}

/// Marks in video memory.
pub struct LoadedMarks {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    style: MarkStyle,
}

impl LoadedMarks {
    pub fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        marks: &GroundMarks,
    ) -> Result<Self, RenderError> {
        if !marks.fills_its_grid() {
            return Err(RenderError::WrongGroundMarks);
        }
        let size = PixelSize {
            width: marks.columns,
            height: marks.rows,
        };
        let descriptor = texture_descriptor(MTLPixelFormat::RG8Unorm, size);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let texture = device
            .newTextureWithDescriptor(&descriptor)
            .ok_or(RenderError::OutOfVideoMemory("ground marks"))?;
        fill(&texture, size, &cell_bytes(&marks.marks));
        let with_strength = |Tint { gain, base }| {
            (
                gain.extend(color::TINT_STRENGTH),
                base.extend(color::TINT_STRENGTH),
            )
        };
        let (zone_gain, zone_base) = with_strength(color::ZONE_TINT);
        let (catchment_gain, catchment_base) = with_strength(color::CATCHMENT_TINT);
        Ok(Self {
            texture,
            style: MarkStyle {
                south_west: marks.south_west,
                extent: Vec2::new(marks.columns as f32, marks.rows as f32) * marks.cell,
                zone_gain,
                zone_base,
                catchment_gain,
                catchment_base,
            },
        })
    }

    /// Hands the marks to the ground shader.
    pub fn bind(&self, encoder: &Encoder) {
        // SAFETY: Metal copies the style during the call, and its layout matches the shader.
        unsafe {
            encoder.setFragmentTexture_atIndex(Some(&self.texture), MARKS_TEXTURE);
            encoder.setFragmentBytes_length_atIndex(
                NonNull::from(&self.style).cast::<c_void>(),
                size_of::<MarkStyle>(),
                MARKS_STYLE,
            );
        }
    }
}

fn cell_bytes(marks: &[GroundMark]) -> Vec<[u8; CELL_BYTES]> {
    marks
        .iter()
        .map(|mark| match mark {
            GroundMark::None => [0, 0],
            GroundMark::Zone => [u8::MAX, 0],
            GroundMark::Catchment => [0, u8::MAX],
        })
        .collect()
}

fn fill(texture: &ProtocolObject<dyn MTLTexture>, size: PixelSize, cells: &[[u8; CELL_BYTES]]) {
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width: size.width,
            height: size.height,
            depth: 1,
        },
    };
    // SAFETY: `cells` holds one entry for every texel of the region.
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            region,
            0,
            NonNull::from(cells).cast::<c_void>(),
            size.width * CELL_BYTES,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scene::*;
    use glam::Vec3;

    /// A grid of 10 m cells over the west half of a square around the middle.
    fn west_of_the_middle(mark: GroundMark) -> GroundMarks {
        GroundMarks {
            south_west: Vec2::new(-200.0, -200.0),
            cell: 10.0,
            columns: 20,
            rows: 40,
            marks: vec![mark; 800],
        }
    }

    fn west_and_east(mark: GroundMark) -> ([u8; 3], [u8; 3]) {
        let mut renderer = renderer(vec![]);
        renderer
            .set_ground_marks(Some(&west_of_the_middle(mark)))
            .unwrap();
        let camera = camera(300.0, 0.0);
        let picture = snapshot(&mut renderer, &camera);
        (
            color_of(&picture, &camera, Vec3::new(-50.0, 0.0, 0.0)),
            color_of(&picture, &camera, Vec3::new(50.0, 0.0, 0.0)),
        )
    }

    #[test]
    fn a_marked_cell_of_the_zone_is_teal() {
        let ([red, green, blue], [_, unmarked_green, _]) = west_and_east(GroundMark::Zone);

        assert!(green > red + 30 && blue > red + 30);
        assert!(green > unmarked_green + 20);
    }

    #[test]
    fn a_marked_cell_of_the_catchment_is_purple() {
        let ([red, green, blue], [unmarked_red, ..]) = west_and_east(GroundMark::Catchment);

        assert!(red > green + 20 && blue > green + 20);
        assert!(red > unmarked_red + 10);
    }

    #[test]
    fn removed_marks_leave_the_ground_as_it_was() {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(vec![]);
        let bare = snapshot(&mut renderer, &camera);

        renderer
            .set_ground_marks(Some(&west_of_the_middle(GroundMark::Zone)))
            .unwrap();
        renderer.set_ground_marks(None).unwrap();

        assert!(snapshot(&mut renderer, &camera).pixels == bare.pixels);
    }

    #[test]
    fn the_roof_of_a_house_is_not_tinted() {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(vec![house()]);
        let roof = Vec3::new(-10.0, -12.0, 40.0);
        let bare = color_of(&snapshot(&mut renderer, &camera), &camera, roof);

        renderer
            .set_ground_marks(Some(&west_of_the_middle(GroundMark::Zone)))
            .unwrap();

        assert_eq!(
            color_of(&snapshot(&mut renderer, &camera), &camera, roof),
            bare
        );
    }

    #[test]
    fn marks_that_do_not_fill_their_grid_are_refused() {
        let mut marks = west_of_the_middle(GroundMark::Zone);
        marks.marks.pop();

        let answer = renderer(vec![]).set_ground_marks(Some(&marks));

        assert_eq!(answer, Err(RenderError::WrongGroundMarks));
    }
}
