//! Textures the picture is drawn into before it gets to the window.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::*;

use crate::color;
use crate::error::RenderError;
use crate::pipeline::{COLOR_FORMAT, DEPTH_FORMAT, SAMPLES};

type Device = ProtocolObject<dyn MTLDevice>;
type Texture = Retained<ProtocolObject<dyn MTLTexture>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelSize {
    pub width: usize,
    pub height: usize,
}

impl PixelSize {
    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Smooth-edge colour and depth. They live only while a frame is drawn, so they take no memory.
pub struct Targets {
    pub size: PixelSize,
    color: Texture,
    depth: Texture,
}

impl Targets {
    pub fn new(device: &Device, size: PixelSize) -> Result<Self, RenderError> {
        let create = |format| {
            let descriptor = texture_descriptor(format, size);
            descriptor.setTextureType(MTLTextureType::Type2DMultisample);
            // SAFETY: every Apple Silicon chip supports four samples.
            unsafe { descriptor.setSampleCount(SAMPLES) };
            descriptor.setStorageMode(MTLStorageMode::Memoryless);
            descriptor.setUsage(MTLTextureUsage::RenderTarget);
            device
                .newTextureWithDescriptor(&descriptor)
                .ok_or(RenderError::OutOfVideoMemory("the picture"))
        };
        Ok(Self {
            size,
            color: create(COLOR_FORMAT)?,
            depth: create(DEPTH_FORMAT)?,
        })
    }

    /// Describes one frame that starts empty and ends in `output`.
    pub fn pass(
        &self,
        output: &ProtocolObject<dyn MTLTexture>,
    ) -> Retained<MTLRenderPassDescriptor> {
        let pass = MTLRenderPassDescriptor::new();

        // SAFETY: attachment 0 always exists.
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(&self.color));
        color.setResolveTexture(Some(output));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setStoreAction(MTLStoreAction::MultisampleResolve);
        color.setClearColor(background());

        let depth = pass.depthAttachment();
        depth.setTexture(Some(&self.depth));
        depth.setLoadAction(MTLLoadAction::Clear);
        depth.setStoreAction(MTLStoreAction::DontCare);
        depth.setClearDepth(1.0);

        let stencil = pass.stencilAttachment();
        stencil.setTexture(Some(&self.depth));
        stencil.setLoadAction(MTLLoadAction::Clear);
        stencil.setStoreAction(MTLStoreAction::DontCare);
        stencil.setClearStencil(0);
        pass
    }
}

pub fn texture_descriptor(
    format: MTLPixelFormat,
    size: PixelSize,
) -> Retained<MTLTextureDescriptor> {
    // SAFETY: callers never pass an empty size.
    unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            format,
            size.width,
            size.height,
            false,
        )
    }
}

fn background() -> MTLClearColor {
    let [red, green, blue] = color::BACKGROUND.to_array().map(f64::from);
    MTLClearColor {
        red,
        green,
        blue,
        alpha: 1.0,
    }
}
