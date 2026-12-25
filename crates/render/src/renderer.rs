//! Sends the city to the video chip and draws it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Duration;

use glam::{Mat4, Vec2, Vec3, Vec4};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_metal::*;
use sim::arena::Arena;
use sim::city::{Building, CityMap};

use crate::barriers::{BarrierMesh, BarrierShape, BarrierVertex};
use crate::camera::Camera;
use crate::city_mesh::CityMesh;
use crate::color;
use crate::dots::{Dot, DotView, LoadedDots};
use crate::effects::{Blast, Effect, EffectShapes};
use crate::error::RenderError;
use crate::ground_marks::{GroundMarks, LoadedMarks};
use crate::houses::{HousePaint, heights_mesh, painted_mesh};
use crate::lines::{Line, Stroke, line_strokes};
use crate::list::LoadedList;
use crate::mesh::{Mesh, Vertex};
use crate::pipeline::{COLOR_FORMAT, Layer, Layers};
use crate::ranges::{LoadedRanges, Reach};
use crate::surface::WindowSurface;
use crate::targets::{PixelSize, Targets, texture_descriptor};

const TO_SUN: Vec3 = Vec3::new(-0.45, 0.35, 0.82);
const VERTICES: usize = 0;
const SCENE: usize = 1;
const BLAST_STYLE: usize = 2;
const CORNERS_OF_A_QUAD: usize = 6;
/// Tells the shaders that the arena is everywhere. They cannot work with infinity.
const NO_EDGE: f32 = -1.0;
/// Snapshots are made as if for a Retina screen.
pub(crate) const SNAPSHOT_PIXELS_PER_POINT: f32 = 2.0;

type Texture = ProtocolObject<dyn MTLTexture>;
type CommandBuffer = Retained<ProtocolObject<dyn MTLCommandBuffer>>;

/// Must match `Scene` in `shaders.metal`.
#[repr(C)]
struct Scene {
    view_projection: Mat4,
    to_sun: Vec4,
    /// Centre, radius and the brightness left outside. A negative radius means no edge.
    arena: Vec4,
    /// Width and height in pixels, pixels per point, pixels of one metre at one metre.
    picture: Vec4,
}

/// Must match `BlastStyle` in `shaders.metal`.
#[repr(C)]
struct BlastStyle {
    core: Vec4,
    flash: Vec4,
    ring: Vec4,
}

pub struct Renderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    layers: Layers,
    ground: LoadedMesh,
    standing: LoadedMesh,
    /// Kept to paint houses.
    buildings: Vec<Building>,
    /// From the middle of the map to its north-east corner.
    half_map: Vec2,
    arena: Arena,
    ground_marks: Option<LoadedMarks>,
    heights: LoadedMesh,
    painted: LoadedMesh,
    ranges: Option<LoadedRanges>,
    hovered_range: Option<LoadedRanges>,
    barrier_strips: LoadedList<BarrierVertex>,
    barrier_glows: LoadedList<BarrierVertex>,
    lines: LoadedList<Stroke>,
    shots: LoadedList<Stroke>,
    blasts: LoadedList<Blast>,
    dots: LoadedDots,
    targets: Option<Targets>,
    /// The latest frames, newest first. The newest one is usually still being drawn.
    recent_frames: [Option<CommandBuffer>; 2],
}

/// A finished picture: rows from top to bottom, four bytes per pixel (blue, green, red, alpha).
pub struct Snapshot {
    pub size: PixelSize,
    pub pixels: Vec<u8>,
}

impl Renderer {
    pub fn new(city: &CityMap) -> Result<Self, RenderError> {
        let device = MTLCreateSystemDefaultDevice().ok_or(RenderError::NoVideoChip)?;
        let queue = device
            .newCommandQueue()
            .ok_or(RenderError::OutOfVideoMemory("commands"))?;
        let mesh = CityMesh::new(city);
        Ok(Self {
            layers: Layers::new(&device)?,
            ground: LoadedMesh::new(&device, &mesh.ground)?,
            standing: LoadedMesh::new(&device, &mesh.standing)?,
            buildings: city.buildings.clone(),
            half_map: city.size / 2.0,
            arena: Arena::everywhere(),
            ground_marks: None,
            heights: LoadedMesh::default(),
            painted: LoadedMesh::default(),
            ranges: None,
            hovered_range: None,
            barrier_strips: LoadedList::default(),
            barrier_glows: LoadedList::default(),
            lines: LoadedList::default(),
            shots: LoadedList::default(),
            blasts: LoadedList::default(),
            dots: LoadedDots::default(),
            targets: None,
            recent_frames: [None, None],
            device,
            queue,
        })
    }

    pub fn create_surface(&self) -> WindowSurface {
        WindowSurface::new(&self.device)
    }

    /// Replaces all dots. Call after each step of the world.
    pub fn set_dots(&mut self, dots: &[Dot]) -> Result<(), RenderError> {
        self.dots = LoadedDots::new(&self.device, dots)?;
        Ok(())
    }

    /// Everything outside is grey and dark. By default the whole city is in colour.
    pub fn set_arena(&mut self, arena: Arena) {
        self.arena = arena;
    }

    /// Tints the ground cell by cell. `None` removes the tint.
    pub fn set_ground_marks(&mut self, marks: Option<&GroundMarks>) -> Result<(), RenderError> {
        self.ground_marks = marks
            .map(|marks| LoadedMarks::new(&self.device, marks))
            .transpose()?;
        Ok(())
    }

    /// Colours the houses of the arena by their height, under the painted ones. Call again
    /// after the arena changes.
    pub fn show_heights(&mut self, is_shown: bool) -> Result<(), RenderError> {
        let mesh = if is_shown {
            heights_mesh(&self.buildings, self.arena)
        } else {
            Mesh::default()
        };
        self.heights = LoadedMesh::new(&self.device, &mesh)?;
        Ok(())
    }

    /// Tints and outlines what the troops reach. Replaces the ranges given before.
    pub fn set_ranges(&mut self, all: &[Reach]) -> Result<(), RenderError> {
        self.ranges =
            LoadedRanges::in_kind_colors(&self.device, all, &self.buildings, self.half_map)?;
        Ok(())
    }

    /// Outlines the range of the troop under the cursor. `None` removes the outline.
    pub fn set_hovered_range(&mut self, one: Option<&Reach>) -> Result<(), RenderError> {
        self.hovered_range = one
            .map(|one| LoadedRanges::hovered(&self.device, one, &self.buildings, self.half_map))
            .transpose()?
            .flatten();
        Ok(())
    }

    /// Paints whole houses. Replaces the paint given before. The key is the index in
    /// `CityMap::buildings`.
    pub fn paint_houses(&mut self, paints: &[(usize, HousePaint)]) -> Result<(), RenderError> {
        self.painted = LoadedMesh::new(&self.device, &painted_mesh(&self.buildings, paints))?;
        Ok(())
    }

    /// Replaces all walls and gates of the player.
    pub fn set_barriers(&mut self, barriers: &[BarrierShape]) -> Result<(), RenderError> {
        let mesh = BarrierMesh::new(barriers);
        self.barrier_strips = LoadedList::new(&self.device, &mesh.strips, "walls")?;
        self.barrier_glows = LoadedList::new(&self.device, &mesh.glows, "walls")?;
        Ok(())
    }

    /// Thin bright lines over everything: the zone being drawn, the roof of a chosen house.
    /// Replaces the lines given before.
    pub fn set_lines(&mut self, lines: &[Line]) -> Result<(), RenderError> {
        self.lines = LoadedList::new(&self.device, &line_strokes(lines), "lines")?;
        Ok(())
    }

    /// Shots and explosions of this moment. Replaces those given before.
    pub fn set_effects(&mut self, effects: &[Effect]) -> Result<(), RenderError> {
        let shapes = EffectShapes::new(effects);
        self.shots = LoadedList::new(&self.device, &shapes.shots, "shots")?;
        self.blasts = LoadedList::new(&self.device, &shapes.blasts, "blasts")?;
        Ok(())
    }

    /// Draws one frame. Skips it when the window has no picture to draw into, for example minimized.
    ///
    /// `progress` from 0 to 1 tells how far the dots are between their two places.
    pub fn draw(
        &mut self,
        surface: &WindowSurface,
        camera: &Camera,
        progress: f32,
    ) -> Result<(), RenderError> {
        if surface.size().is_empty() {
            return Ok(());
        }
        autoreleasepool(|_| {
            let Some(drawable) = surface.next_drawable() else {
                return Ok(());
            };
            let output = objc2_quartz_core::CAMetalDrawable::texture(&*drawable);
            let view = DotView {
                progress,
                picture_height: surface.size().height as f32,
                pixels_per_point: surface.layer().contentsScale() as f32,
            };
            let commands = self.encode(&output, surface.size(), camera, view)?;
            commands.presentDrawable(ProtocolObject::from_ref(&*drawable));
            commands.commit();
            self.remember(commands);
            Ok(())
        })
    }

    /// Time the video chip spent on the latest finished frame.
    pub fn last_frame_time(&self) -> Option<Duration> {
        let frame = self
            .recent_frames
            .iter()
            .flatten()
            .find(|frame| frame.status() == MTLCommandBufferStatus::Completed)?;
        Duration::try_from_secs_f64(frame.GPUEndTime() - frame.GPUStartTime()).ok()
    }

    fn remember(&mut self, frame: CommandBuffer) {
        self.recent_frames.swap(0, 1);
        self.recent_frames[0] = Some(frame);
    }

    /// Draws one picture without a window and waits for it.
    pub fn snapshot(
        &mut self,
        size: PixelSize,
        camera: &Camera,
        progress: f32,
    ) -> Result<Snapshot, RenderError> {
        if size.is_empty() {
            return Err(RenderError::EmptyPicture);
        }
        let descriptor = texture_descriptor(COLOR_FORMAT, size);
        descriptor.setUsage(MTLTextureUsage::RenderTarget);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let output = self
            .device
            .newTextureWithDescriptor(&descriptor)
            .ok_or(RenderError::OutOfVideoMemory("the snapshot"))?;
        let view = DotView {
            progress,
            picture_height: size.height as f32,
            pixels_per_point: SNAPSHOT_PIXELS_PER_POINT,
        };
        let commands = self.encode(&output, size, camera, view)?;
        commands.commit();
        commands.waitUntilCompleted();
        if let Some(error) = commands.error() {
            return Err(RenderError::Metal(error.localizedDescription().to_string()));
        }
        self.remember(commands);
        Ok(read_pixels(&output, size))
    }

    fn encode(
        &mut self,
        output: &Texture,
        size: PixelSize,
        camera: &Camera,
        view: DotView,
    ) -> Result<CommandBuffer, RenderError> {
        self.prepare_targets(size)?;
        let targets = self
            .targets
            .as_ref()
            .ok_or(RenderError::OutOfVideoMemory("the picture"))?;
        let commands = self
            .queue
            .commandBuffer()
            .ok_or(RenderError::OutOfVideoMemory("commands"))?;
        let encoder = commands
            .renderCommandEncoderWithDescriptor(&targets.pass(output))
            .ok_or(RenderError::OutOfVideoMemory("commands"))?;

        encoder.setFrontFacingWinding(MTLWinding::CounterClockwise);
        set_scene(&encoder, camera, self.arena, size, view.pixels_per_point);
        self.draw_city(&encoder);
        self.draw_barriers(&encoder);
        self.dots.draw(&encoder, &self.layers, camera, view);
        self.draw_marks_in_the_air(&encoder);
        encoder.endEncoding();
        Ok(commands)
    }

    fn draw_city(&self, encoder: &Encoder) {
        match &self.ground_marks {
            Some(marks) => {
                marks.bind(encoder);
                self.ground.draw(encoder, &self.layers.marked_ground);
            }
            None => self.ground.draw(encoder, &self.layers.ground),
        }
        if let Some(ranges) = &self.ranges {
            ranges.draw(encoder, &self.layers.range_fill);
        }
        self.standing.draw(encoder, &self.layers.shadow);
        self.standing.draw(encoder, &self.layers.standing);
        self.heights.draw(encoder, &self.layers.painted);
        self.painted.draw(encoder, &self.layers.painted);
    }

    fn draw_barriers(&self, encoder: &Encoder) {
        draw_triangles(encoder, &self.barrier_glows, &self.layers.barrier_glow);
        draw_triangles(encoder, &self.barrier_strips, &self.layers.barriers);
    }

    /// Blasts, shots and lines lie over the people.
    fn draw_marks_in_the_air(&self, encoder: &Encoder) {
        set_blast_style(encoder);
        draw_quads(encoder, &self.blasts, &self.layers.blasts);
        draw_quads(encoder, &self.shots, &self.layers.shots);
        for ranges in [&self.ranges, &self.hovered_range].into_iter().flatten() {
            ranges.draw(encoder, &self.layers.range_outline);
        }
        draw_quads(encoder, &self.lines, &self.layers.lines);
    }

    fn prepare_targets(&mut self, size: PixelSize) -> Result<(), RenderError> {
        if self.targets.as_ref().map(|targets| targets.size) != Some(size) {
            self.targets = Some(Targets::new(&self.device, size)?);
        }
        Ok(())
    }
}

pub(crate) type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;

fn set_scene(
    encoder: &Encoder,
    camera: &Camera,
    arena: Arena,
    size: PixelSize,
    pixels_per_point: f32,
) {
    let radius = if arena.radius.is_finite() {
        arena.radius
    } else {
        NO_EDGE
    };
    let scene = Scene {
        view_projection: camera.view_projection(),
        to_sun: TO_SUN.normalize().extend(0.0),
        arena: arena
            .center
            .extend(radius)
            .extend(color::OUTSIDE_BRIGHTNESS),
        picture: Vec4::new(
            size.width as f32,
            size.height as f32,
            pixels_per_point,
            camera.projection_y_scale() * size.height as f32 / 2.0,
        ),
    };
    let bytes = NonNull::from(&scene).cast::<c_void>();
    // SAFETY: Metal copies the bytes during the call, and the layout matches the shader.
    unsafe {
        encoder.setVertexBytes_length_atIndex(bytes, size_of::<Scene>(), SCENE);
        encoder.setFragmentBytes_length_atIndex(bytes, size_of::<Scene>(), SCENE);
    }
}

fn set_blast_style(encoder: &Encoder) {
    let style = BlastStyle {
        core: color::BLAST_CORE.extend(1.0),
        flash: color::BLAST_FLASH.extend(1.0),
        ring: color::BLAST_RING.extend(1.0),
    };
    // SAFETY: Metal copies the bytes during the call, and the layout matches the shader.
    unsafe {
        encoder.setFragmentBytes_length_atIndex(
            NonNull::from(&style).cast::<c_void>(),
            size_of::<BlastStyle>(),
            BLAST_STYLE,
        );
    }
}

/// Draws a list in which every three items are a triangle.
fn draw_triangles<T: Copy>(encoder: &Encoder, list: &LoadedList<T>, layer: &Layer) {
    draw_list(encoder, list, layer, 1);
}

/// Draws a list in which every item is a shape of two triangles.
fn draw_quads<T: Copy>(encoder: &Encoder, list: &LoadedList<T>, layer: &Layer) {
    draw_list(encoder, list, layer, CORNERS_OF_A_QUAD);
}

fn draw_list<T: Copy>(
    encoder: &Encoder,
    list: &LoadedList<T>,
    layer: &Layer,
    corners_per_item: usize,
) {
    let Some(filled) = list.filled() else {
        return;
    };
    layer.apply(encoder);
    // SAFETY: the shader of the layer reads only the item of each corner, inside the buffer.
    unsafe {
        encoder.setVertexBuffer_offset_atIndex(Some(&filled.buffer), 0, VERTICES);
        encoder.drawPrimitives_vertexStart_vertexCount(
            MTLPrimitiveType::Triangle,
            0,
            filled.count * corners_per_item,
        );
    }
}

/// A mesh in video memory. An empty mesh is not stored and not drawn.
#[derive(Default)]
struct LoadedMesh(Option<MeshBuffers>);

struct MeshBuffers {
    vertices: Retained<ProtocolObject<dyn MTLBuffer>>,
    indices: Retained<ProtocolObject<dyn MTLBuffer>>,
    index_count: usize,
}

impl LoadedMesh {
    fn new(device: &ProtocolObject<dyn MTLDevice>, mesh: &Mesh) -> Result<Self, RenderError> {
        if mesh.indices.is_empty() {
            return Ok(Self(None));
        }
        Ok(Self(Some(MeshBuffers {
            vertices: buffer::<Vertex>(device, &mesh.vertices, "the city")?,
            indices: buffer::<u32>(device, &mesh.indices, "the city")?,
            index_count: mesh.indices.len(),
        })))
    }

    fn draw(&self, encoder: &Encoder, layer: &Layer) {
        let Some(mesh) = &self.0 else {
            return;
        };
        layer.apply(encoder);
        // SAFETY: the index buffer holds `index_count` indices, all inside the vertex buffer.
        unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&mesh.vertices), 0, VERTICES);
            encoder.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset(
                MTLPrimitiveType::Triangle,
                mesh.index_count,
                MTLIndexType::UInt32,
                &mesh.indices,
                0,
            );
        }
    }
}

/// Copies a list that is not empty into video memory.
pub(crate) fn buffer<T: Copy>(
    device: &ProtocolObject<dyn MTLDevice>,
    items: &[T],
    what: &'static str,
) -> Result<Retained<ProtocolObject<dyn MTLBuffer>>, RenderError> {
    // SAFETY: Metal copies the slice during the call.
    unsafe {
        device.newBufferWithBytes_length_options(
            NonNull::from(items).cast::<c_void>(),
            size_of_val(items),
            MTLResourceOptions::StorageModeShared,
        )
    }
    .ok_or(RenderError::OutOfVideoMemory(what))
}

fn read_pixels(texture: &Texture, size: PixelSize) -> Snapshot {
    let bytes_per_row = size.width * 4;
    let mut pixels = vec![0_u8; bytes_per_row * size.height];
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width: size.width,
            height: size.height,
            depth: 1,
        },
    };
    // SAFETY: `pixels` has room for exactly this region.
    unsafe {
        texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
            NonNull::from(pixels.as_mut_slice()).cast::<c_void>(),
            bytes_per_row,
            region,
            0,
        );
    }
    Snapshot { size, pixels }
}
