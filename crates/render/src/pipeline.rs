//! Describes to Metal how each layer of the picture is drawn.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::*;

use crate::error::RenderError;
use crate::renderer::Encoder;

pub const COLOR_FORMAT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm_sRGB;
pub const DEPTH_FORMAT: MTLPixelFormat = MTLPixelFormat::Depth32Float_Stencil8;
pub const SAMPLES: usize = 4;

type Device = ProtocolObject<dyn MTLDevice>;
type Library = ProtocolObject<dyn MTLLibrary>;

/// Shaders together with the rules for hiding and blending.
pub struct Layer {
    pub pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pub depth: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    pub cull: MTLCullMode,
}

impl Layer {
    /// Makes the following draws of the encoder follow these rules.
    pub fn apply(&self, encoder: &Encoder) {
        encoder.setRenderPipelineState(&self.pipeline);
        encoder.setDepthStencilState(Some(&self.depth));
        encoder.setCullMode(self.cull);
    }
}

pub struct Layers {
    /// Lies on the ground, drawn in order.
    pub ground: Layer,
    /// The ground with marks on it.
    pub marked_ground: Layer,
    /// Darkens every pixel at most once, however many shadows overlap there.
    pub shadow: Layer,
    /// Tint of the ground that troops reach.
    pub range_fill: Layer,
    /// The border of that ground, over everything.
    pub range_outline: Layer,
    /// Hides what is behind it.
    pub standing: Layer,
    /// Painted houses, at the same place as houses that are already drawn.
    pub painted: Layer,
    /// Light beside walls and gates.
    pub barrier_glow: Layer,
    pub barriers: Layer,
    pub blasts: Layer,
    /// Strokes that the city hides.
    pub shots: Layer,
    /// Strokes over everything.
    pub lines: Layer,
    /// Light around points. The city hides it, and it hides nothing.
    pub glow: Layer,
    /// Round points that the city hides, but that hide nothing themselves.
    pub dots: Layer,
}

impl Layers {
    pub fn new(device: &Device) -> Result<Self, RenderError> {
        let source = NSString::from_str(include_str!("shaders.metal"));
        let library = device
            .newLibraryWithSource_options_error(&source, None)
            .map_err(|error| RenderError::Metal(error.localizedDescription().to_string()))?;
        let layer = |vertex, fragment, is_transparent, depth| -> Result<Layer, RenderError> {
            Ok(Layer {
                pipeline: pipeline(device, &library, vertex, fragment, is_transparent)?,
                depth,
                cull: MTLCullMode::None,
            })
        };
        let city = |fragment, depth| layer("city_vertex", fragment, false, depth);
        Ok(Self {
            ground: city("city_fragment", always_visible(device)?)?,
            marked_ground: city("ground_fragment", always_visible(device)?)?,
            range_fill: layer(
                "range_vertex",
                "range_fill_fragment",
                true,
                always_visible(device)?,
            )?,
            range_outline: layer(
                "range_vertex",
                "range_outline_fragment",
                true,
                always_visible(device)?,
            )?,
            standing: Layer {
                cull: MTLCullMode::Back,
                ..city("city_fragment", nearest_visible(device)?)?
            },
            painted: Layer {
                cull: MTLCullMode::Back,
                ..city("city_fragment", nearest_or_same_visible(device)?)?
            },
            shadow: layer(
                "shadow_vertex",
                "shadow_fragment",
                true,
                once_per_pixel(device)?,
            )?,
            // Glows mix with the picture below themselves in the shader.
            barrier_glow: layer(
                "barrier_vertex",
                "barrier_glow_fragment",
                false,
                hidden_by_nearer(device)?,
            )?,
            barriers: layer(
                "barrier_vertex",
                "barrier_fragment",
                false,
                nearest_visible(device)?,
            )?,
            glow: layer(
                "glow_vertex",
                "glow_fragment",
                false,
                hidden_by_nearer(device)?,
            )?,
            dots: layer(
                "dot_vertex",
                "dot_fragment",
                true,
                hidden_by_nearer(device)?,
            )?,
            blasts: layer(
                "blast_vertex",
                "blast_fragment",
                true,
                hidden_by_nearer(device)?,
            )?,
            shots: layer(
                "stroke_vertex",
                "stroke_fragment",
                true,
                hidden_by_nearer(device)?,
            )?,
            lines: layer(
                "stroke_vertex",
                "stroke_fragment",
                true,
                always_visible(device)?,
            )?,
        })
    }
}

fn pipeline(
    device: &Device,
    library: &Library,
    vertex: &'static str,
    fragment: &'static str,
    is_transparent: bool,
) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, RenderError> {
    let descriptor = MTLRenderPipelineDescriptor::new();
    descriptor.setVertexFunction(Some(&*shader(library, vertex)?));
    descriptor.setFragmentFunction(Some(&*shader(library, fragment)?));
    descriptor.setRasterSampleCount(SAMPLES);
    descriptor.setDepthAttachmentPixelFormat(DEPTH_FORMAT);
    descriptor.setStencilAttachmentPixelFormat(DEPTH_FORMAT);

    // SAFETY: attachment 0 always exists.
    let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
    color.setPixelFormat(COLOR_FORMAT);
    if is_transparent {
        color.setBlendingEnabled(true);
        color.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        color.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    }
    device
        .newRenderPipelineStateWithDescriptor_error(&descriptor)
        .map_err(|error| RenderError::Metal(error.localizedDescription().to_string()))
}

fn shader(
    library: &Library,
    name: &'static str,
) -> Result<Retained<ProtocolObject<dyn MTLFunction>>, RenderError> {
    library
        .newFunctionWithName(&NSString::from_str(name))
        .ok_or(RenderError::MissingShader(name))
}

type DepthState = Retained<ProtocolObject<dyn MTLDepthStencilState>>;

fn always_visible(device: &Device) -> Result<DepthState, RenderError> {
    depth_state(device, &MTLDepthStencilDescriptor::new())
}

fn nearest_visible(device: &Device) -> Result<DepthState, RenderError> {
    let descriptor = MTLDepthStencilDescriptor::new();
    descriptor.setDepthCompareFunction(MTLCompareFunction::Less);
    descriptor.setDepthWriteEnabled(true);
    depth_state(device, &descriptor)
}

/// Lets a house be drawn a second time over itself.
fn nearest_or_same_visible(device: &Device) -> Result<DepthState, RenderError> {
    let descriptor = MTLDepthStencilDescriptor::new();
    descriptor.setDepthCompareFunction(MTLCompareFunction::LessEqual);
    descriptor.setDepthWriteEnabled(true);
    depth_state(device, &descriptor)
}

fn hidden_by_nearer(device: &Device) -> Result<DepthState, RenderError> {
    let descriptor = MTLDepthStencilDescriptor::new();
    descriptor.setDepthCompareFunction(MTLCompareFunction::Less);
    depth_state(device, &descriptor)
}

fn once_per_pixel(device: &Device) -> Result<DepthState, RenderError> {
    let untouched = MTLStencilDescriptor::new();
    untouched.setStencilCompareFunction(MTLCompareFunction::Equal);
    untouched.setDepthStencilPassOperation(MTLStencilOperation::IncrementClamp);

    let descriptor = MTLDepthStencilDescriptor::new();
    descriptor.setFrontFaceStencil(Some(&untouched));
    descriptor.setBackFaceStencil(Some(&untouched));
    depth_state(device, &descriptor)
}

fn depth_state(
    device: &Device,
    descriptor: &MTLDepthStencilDescriptor,
) -> Result<DepthState, RenderError> {
    device
        .newDepthStencilStateWithDescriptor(descriptor)
        .ok_or(RenderError::OutOfVideoMemory("depth rules"))
}
