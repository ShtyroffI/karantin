//! Describes to Metal how each layer of the picture is drawn.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::*;

use crate::error::RenderError;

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

pub struct Layers {
    /// Lies on the ground, drawn in order.
    pub ground: Layer,
    /// Darkens every pixel at most once, however many shadows overlap there.
    pub shadow: Layer,
    /// Hides what is behind it.
    pub standing: Layer,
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
        let city = |depth, cull| -> Result<Layer, RenderError> {
            Ok(Layer {
                pipeline: pipeline(device, &library, "city_vertex", "city_fragment", false)?,
                depth,
                cull,
            })
        };
        Ok(Self {
            ground: city(always_visible(device)?, MTLCullMode::None)?,
            standing: city(nearest_visible(device)?, MTLCullMode::Back)?,
            shadow: Layer {
                pipeline: pipeline(device, &library, "shadow_vertex", "shadow_fragment", true)?,
                depth: once_per_pixel(device)?,
                cull: MTLCullMode::None,
            },
            glow: Layer {
                // The shader mixes with the picture below itself.
                pipeline: pipeline(device, &library, "glow_vertex", "glow_fragment", false)?,
                depth: hidden_by_nearer(device)?,
                cull: MTLCullMode::None,
            },
            dots: Layer {
                pipeline: pipeline(device, &library, "dot_vertex", "dot_fragment", true)?,
                depth: hidden_by_nearer(device)?,
                cull: MTLCullMode::None,
            },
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
