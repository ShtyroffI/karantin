//! People as round dots that move between two steps of the world. Zombies also glow.

use std::ffi::c_void;
use std::ptr::NonNull;

use glam::{Vec3, Vec4};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::*;

use crate::camera::Camera;
use crate::color;
use crate::error::RenderError;
use crate::pipeline::{Layer, Layers};
use crate::renderer::{Encoder, buffer};

/// Width of a person in metres.
const PERSON_WIDTH: f32 = 1.0;
/// Smallest diameters in points, so that people never get too small to see.
const SMALLEST_NEAR: f32 = 4.0;
const SMALLEST_FAR: f32 = 2.0;
/// Metres from the camera up to which the smallest diameter is `SMALLEST_NEAR`.
const SHRINK_DISTANCE: f32 = 1500.0;
/// Metres added to the depth shift, so that houses beside a street do not cut a dot.
const DEPTH_MARGIN: f32 = 2.0;
/// How many dot diameters the glow of a zombie is wide.
const GLOW_WIDTH: f32 = 3.0;
/// Part of the way to the cloud colour that one zombie takes the ground under its middle.
const GLOW_STRENGTH: f32 = 0.45;

const DOTS: usize = 0;
const STYLE: usize = 2;

/// What a dot shows about a person.
///
/// The numbers are the places of the colours in `DotStyle`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DotLook {
    Healthy,
    Bitten,
    Zombie,
}

/// One person on the map. Moves from `from` to `to` during one step of the world. Metres, z is up.
///
/// Must match `Dot` in `shaders.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    from: [f32; 3],
    to: [f32; 3],
    look: DotLook,
}

impl Dot {
    pub fn new(from: Vec3, to: Vec3, look: DotLook) -> Self {
        Self {
            from: from.to_array(),
            to: to.to_array(),
            look,
        }
    }
}

/// Must match `DotStyle` in `shaders.metal`.
#[repr(C)]
struct DotStyle {
    eye: Vec4,
    /// One colour for each `DotLook`.
    colors: [Vec4; 3],
    cloud: Vec4,
    progress: f32,
    /// Pixels that one metre takes at a distance of one metre.
    pixels_per_metre: f32,
    person_width: f32,
    near_pixels: f32,
    far_pixels: f32,
    shrink_distance: f32,
    depth_margin: f32,
    glow_width: f32,
    glow_strength: f32,
}

impl DotStyle {
    fn new(camera: &Camera, view: DotView) -> Self {
        Self {
            eye: camera.eye().extend(1.0),
            colors: [color::PERSON, color::BITTEN, color::ZOMBIE].map(|color| color.extend(1.0)),
            cloud: color::ZOMBIE_CLOUD.extend(1.0),
            progress: view.progress,
            pixels_per_metre: camera.projection_y_scale() * view.picture_height / 2.0,
            person_width: PERSON_WIDTH,
            near_pixels: SMALLEST_NEAR * view.pixels_per_point,
            far_pixels: SMALLEST_FAR * view.pixels_per_point,
            shrink_distance: SHRINK_DISTANCE,
            depth_margin: DEPTH_MARGIN,
            glow_width: GLOW_WIDTH,
            glow_strength: GLOW_STRENGTH,
        }
    }
}

/// What the look of the dots depends on, besides the camera.
#[derive(Clone, Copy)]
pub struct DotView {
    /// How far the dots are between `from` and `to`, from 0 to 1.
    pub progress: f32,
    /// Height of the picture in pixels.
    pub picture_height: f32,
    pub pixels_per_point: f32,
}

/// Dots in video memory.
#[derive(Default)]
pub struct LoadedDots {
    everyone: DotBuffer,
    /// A copy of the glowing dots, so that the others cost nothing in the glow pass.
    zombies: DotBuffer,
}

impl LoadedDots {
    /// Always makes new buffers: a frame that is still being drawn keeps the old ones.
    pub fn new(device: &ProtocolObject<dyn MTLDevice>, dots: &[Dot]) -> Result<Self, RenderError> {
        let zombies: Vec<Dot> = dots
            .iter()
            .copied()
            .filter(|dot| dot.look == DotLook::Zombie)
            .collect();
        Ok(Self {
            everyone: DotBuffer::new(device, dots)?,
            zombies: DotBuffer::new(device, &zombies)?,
        })
    }

    /// Expects the scene to be set already.
    pub fn draw(&self, encoder: &Encoder, layers: &Layers, camera: &Camera, view: DotView) {
        let style = DotStyle::new(camera, view);
        // All glows come first, so that they lie under every dot.
        self.zombies.draw(encoder, &layers.glow, &style);
        self.everyone.draw(encoder, &layers.dots, &style);
    }
}

/// A list of dots in video memory. No dots are not stored and not drawn.
#[derive(Default)]
struct DotBuffer(Option<FilledBuffer>);

struct FilledBuffer {
    dots: Retained<ProtocolObject<dyn MTLBuffer>>,
    count: usize,
}

impl DotBuffer {
    fn new(device: &ProtocolObject<dyn MTLDevice>, dots: &[Dot]) -> Result<Self, RenderError> {
        if dots.is_empty() {
            return Ok(Self(None));
        }
        Ok(Self(Some(FilledBuffer {
            dots: buffer(device, dots, "people")?,
            count: dots.len(),
        })))
    }

    fn draw(&self, encoder: &Encoder, layer: &Layer, style: &DotStyle) {
        let Some(filled) = &self.0 else {
            return;
        };
        encoder.setRenderPipelineState(&layer.pipeline);
        encoder.setDepthStencilState(Some(&layer.depth));
        encoder.setCullMode(layer.cull);
        // SAFETY: Metal copies the style during the call, its layout matches the shader,
        // and the buffer holds `count` dots.
        unsafe {
            encoder.setVertexBytes_length_atIndex(
                NonNull::from(style).cast::<c_void>(),
                size_of::<DotStyle>(),
                STYLE,
            );
            encoder.setFragmentBytes_length_atIndex(
                NonNull::from(style).cast::<c_void>(),
                size_of::<DotStyle>(),
                STYLE,
            );
            encoder.setVertexBuffer_offset_atIndex(Some(&filled.dots), 0, DOTS);
            encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::Point,
                0,
                filled.count,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{Renderer, SNAPSHOT_PIXELS_PER_POINT, Snapshot};
    use crate::targets::PixelSize;
    use glam::Vec2;
    use sim::city::{Area, Building, CityMap};

    const SIDE: usize = 200;
    const SIZE: PixelSize = PixelSize {
        width: SIDE,
        height: SIDE,
    };
    /// Tall enough for a metre to be wider than the smallest dot.
    const TALL: PixelSize = PixelSize {
        width: SIDE,
        height: 1600,
    };
    const MIDDLE: usize = SIDE / 2;

    fn city(buildings: Vec<Building>) -> CityMap {
        CityMap {
            name: "Test".into(),
            size: Vec2::splat(20_000.0),
            buildings,
            walls: vec![],
            roads: vec![],
            water: vec![],
            greenery: vec![],
        }
    }

    /// A wide house just south of the middle of the map, between it and a tilted camera.
    fn house() -> Building {
        let corners = [(-20.0, -20.0), (20.0, -20.0), (20.0, -5.0), (-20.0, -5.0)];
        let outline = corners.map(|(x, y)| Vec2::new(x, y)).to_vec();
        Building {
            footprint: Area::new(outline, vec![]).unwrap(),
            height: 40.0,
        }
    }

    fn camera(distance: f32, tilt: f32) -> Camera {
        let mut camera = Camera::new(Vec2::splat(20_000.0));
        camera.zoom(distance / camera.distance());
        camera.lean(f32::NEG_INFINITY);
        camera.lean(tilt);
        camera
    }

    fn standing(place: Vec3) -> Dot {
        looking(DotLook::Healthy, place)
    }

    fn looking(look: DotLook, place: Vec3) -> Dot {
        Dot::new(place, place, look)
    }

    /// Red, green and blue of a pixel.
    fn color_at(picture: &Snapshot, column: usize, row: usize) -> [u8; 3] {
        let start = (row * picture.size.width + column) * 4;
        let [blue, green, red] = [0, 1, 2].map(|channel| picture.pixels[start + channel]);
        [red, green, blue]
    }

    fn picture(buildings: Vec<Building>, dots: &[Dot], camera: &Camera, progress: f32) -> Snapshot {
        picture_of_size(SIZE, buildings, dots, camera, progress)
    }

    fn picture_of_size(
        size: PixelSize,
        buildings: Vec<Building>,
        dots: &[Dot],
        camera: &Camera,
        progress: f32,
    ) -> Snapshot {
        let mut renderer = Renderer::new(&city(buildings)).unwrap();
        renderer.set_dots(dots).unwrap();
        renderer.snapshot(size, camera, progress).unwrap()
    }

    /// The ground is dark, so only a dot or a lit house gives a pixel this bright.
    fn is_bright(pixel: &[u8]) -> bool {
        pixel[..3].iter().all(|&channel| channel > 160)
    }

    fn is_bright_in_the_middle(picture: &Snapshot) -> bool {
        is_bright(&picture.pixels[(MIDDLE * SIDE + MIDDLE) * 4..])
    }

    /// Columns of the bright pixels.
    fn bright_columns(picture: &Snapshot) -> Vec<usize> {
        picture
            .pixels
            .chunks(4)
            .enumerate()
            .filter(|(_, pixel)| is_bright(pixel))
            .map(|(index, _)| index % picture.size.width)
            .collect()
    }

    fn bright_width(picture: &Snapshot) -> usize {
        let columns = bright_columns(picture);
        let left = columns.iter().min().expect("no dot in the picture");
        let right = columns.iter().max().expect("no dot in the picture");
        right - left + 1
    }

    #[test]
    fn a_dot_is_bright_in_the_middle_of_the_picture() {
        let camera = camera(100.0, 0.0);

        let with_dot = picture(vec![], &[standing(Vec3::ZERO)], &camera, 0.0);
        let without = picture(vec![], &[], &camera, 0.0);

        assert!(is_bright_in_the_middle(&with_dot));
        assert!(bright_columns(&without).is_empty());
    }

    #[test]
    fn progress_moves_a_dot_from_one_place_to_the_other() {
        let camera = camera(100.0, 0.0);
        let end = Vec3::new(20.0, 0.0, 0.0);
        let dot = [Dot::new(Vec3::ZERO, end, DotLook::Healthy)];

        let start = picture(vec![], &dot, &camera, 0.0);
        let end = picture(vec![], &dot, &camera, 1.0);

        assert!(is_bright_in_the_middle(&start));
        assert!(!is_bright_in_the_middle(&end));
        assert!(bright_columns(&end).iter().all(|&column| column > MIDDLE));
        assert!(!bright_columns(&end).is_empty());
    }

    #[test]
    fn a_tall_house_hides_the_people_behind_it_only() {
        let camera = camera(300.0, 1.0);
        let behind = standing(Vec3::ZERO);
        let in_front = standing(Vec3::new(0.0, -30.0, 0.0));
        let beside = standing(Vec3::new(30.0, 0.0, 0.0));
        let empty = picture(vec![house()], &[], &camera, 0.0);
        // The roof is bright too, so look for what the dot has changed.
        let seen = |dot| picture(vec![house()], &[dot], &camera, 0.0).pixels != empty.pixels;

        assert!(!seen(behind));
        assert!(seen(in_front));
        assert!(seen(beside));
    }

    #[test]
    fn a_far_dot_is_two_points_wide() {
        let dot = [standing(Vec3::ZERO)];

        let far = picture(vec![], &dot, &camera(6000.0, 0.0), 0.0);

        let two_points = (SMALLEST_FAR * SNAPSHOT_PIXELS_PER_POINT) as usize;
        let width = bright_width(&far);
        assert!(
            width.abs_diff(two_points) <= 1,
            "{width} is not {two_points}"
        );
    }

    #[test]
    fn a_near_dot_is_a_metre_wide() {
        let dot = [standing(Vec3::ZERO)];
        let camera = camera(60.0, 0.0);

        let near = picture_of_size(TALL, vec![], &dot, &camera, 0.0);

        let metre = camera.projection_y_scale() * TALL.height as f32 / 2.0 / camera.distance();
        let width = bright_width(&near);
        assert!(
            width.abs_diff(metre as usize) <= 2,
            "{width} is not {metre}"
        );
    }

    #[test]
    fn each_look_has_its_colour() {
        let camera = camera(60.0, 0.0);
        let middle = |look| {
            let dot = [looking(look, Vec3::ZERO)];
            color_at(&picture(vec![], &dot, &camera, 0.0), MIDDLE, MIDDLE)
        };

        let [red, green, blue] = middle(DotLook::Healthy);
        assert!(red > 220 && green > 220 && blue > 200);
        let [red, green, blue] = middle(DotLook::Bitten);
        assert!(red > 220 && (170..220).contains(&green) && blue < 90);
        let [red, green, blue] = middle(DotLook::Zombie);
        assert!(red < 120 && green > 220 && blue < 100);
    }

    /// Column of the ground 1 metre east of the middle: outside a dot, inside its glow.
    fn beside_the_dot(camera: &Camera) -> usize {
        let metre = camera.projection_y_scale() * SIDE as f32 / 2.0 / camera.distance();
        let dot = (SMALLEST_NEAR * SNAPSHOT_PIXELS_PER_POINT).max(metre);
        MIDDLE + dot as usize
    }

    #[test]
    fn only_a_zombie_brightens_the_ground_around_it() {
        let camera = camera(100.0, 0.0);
        let around = |dots: &[Dot]| {
            let picture = picture(vec![], dots, &camera, 0.0);
            color_at(&picture, beside_the_dot(&camera), MIDDLE)
        };

        let ground = around(&[]);
        let zombie = around(&[looking(DotLook::Zombie, Vec3::ZERO)]);

        assert!(zombie[1] > ground[1] + 10);
        assert!(zombie[1] - ground[1] > zombie[0].abs_diff(ground[0]) * 2);
        assert_eq!(around(&[standing(Vec3::ZERO)]), ground);
        assert_eq!(around(&[looking(DotLook::Bitten, Vec3::ZERO)]), ground);
    }

    #[test]
    fn a_glow_does_not_cover_a_neighbouring_person() {
        let camera = camera(100.0, 0.0);
        let neighbour = standing(Vec3::ZERO);
        let zombie = looking(DotLook::Zombie, Vec3::new(4.0, 0.0, 0.0));
        let middle = |dots: &[Dot]| color_at(&picture(vec![], dots, &camera, 0.0), MIDDLE, MIDDLE);

        assert_eq!(middle(&[neighbour, zombie]), middle(&[neighbour]));
        assert_eq!(middle(&[zombie, neighbour]), middle(&[neighbour]));
    }

    #[test]
    fn a_house_hides_the_glow_of_a_zombie_behind_it() {
        let camera = camera(300.0, 1.0);
        // Far enough behind for the whole glow to be inside the outline of the house.
        let zombie = [looking(DotLook::Zombie, Vec3::new(0.0, 10.0, 0.0))];

        let empty = picture(vec![house()], &[], &camera, 0.0);
        let hidden = picture(vec![house()], &zombie, &camera, 0.0);

        assert!(hidden.pixels == empty.pixels);
    }
}
