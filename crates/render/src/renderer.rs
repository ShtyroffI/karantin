//! Sends the city to the video chip and draws it.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Duration;

use glam::{Mat4, Vec3, Vec4};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_metal::*;
use sim::city::CityMap;

use crate::camera::Camera;
use crate::city_mesh::CityMesh;
use crate::dots::{Dot, DotView, LoadedDots};
use crate::error::RenderError;
use crate::mesh::{Mesh, Vertex};
use crate::pipeline::{COLOR_FORMAT, Layer, Layers};
use crate::surface::WindowSurface;
use crate::targets::{PixelSize, Targets, texture_descriptor};

const TO_SUN: Vec3 = Vec3::new(-0.45, 0.35, 0.82);
const VERTICES: usize = 0;
const SCENE: usize = 1;
/// Snapshots are made as if for a Retina screen.
pub(crate) const SNAPSHOT_PIXELS_PER_POINT: f32 = 2.0;

type Texture = ProtocolObject<dyn MTLTexture>;
type CommandBuffer = Retained<ProtocolObject<dyn MTLCommandBuffer>>;

/// Must match `Scene` in `shaders.metal`.
#[repr(C)]
struct Scene {
    view_projection: Mat4,
    to_sun: Vec4,
}

pub struct Renderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    layers: Layers,
    ground: LoadedMesh,
    standing: LoadedMesh,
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
        set_scene(&encoder, camera);
        self.ground.draw(&encoder, &self.layers.ground);
        self.standing.draw(&encoder, &self.layers.shadow);
        self.standing.draw(&encoder, &self.layers.standing);
        self.dots.draw(&encoder, &self.layers.dots, camera, view);
        encoder.endEncoding();
        Ok(commands)
    }

    fn prepare_targets(&mut self, size: PixelSize) -> Result<(), RenderError> {
        if self.targets.as_ref().map(|targets| targets.size) != Some(size) {
            self.targets = Some(Targets::new(&self.device, size)?);
        }
        Ok(())
    }
}

pub(crate) type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;

fn set_scene(encoder: &Encoder, camera: &Camera) {
    let scene = Scene {
        view_projection: camera.view_projection(),
        to_sun: TO_SUN.normalize().extend(0.0),
    };
    // SAFETY: Metal copies the bytes during the call, and the layout matches the shader.
    unsafe {
        encoder.setVertexBytes_length_atIndex(
            NonNull::from(&scene).cast::<c_void>(),
            size_of::<Scene>(),
            SCENE,
        );
    }
}

/// A mesh in video memory. An empty mesh is not stored and not drawn.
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
        encoder.setRenderPipelineState(&layer.pipeline);
        encoder.setDepthStencilState(Some(&layer.depth));
        encoder.setCullMode(layer.cull);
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
