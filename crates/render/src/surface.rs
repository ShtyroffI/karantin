//! The part of a window that Metal draws into.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSSize;
use objc2_metal::MTLDevice;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use crate::pipeline::COLOR_FORMAT;
use crate::targets::PixelSize;

pub struct WindowSurface {
    layer: Retained<CAMetalLayer>,
    size: PixelSize,
}

impl WindowSurface {
    pub(crate) fn new(device: &ProtocolObject<dyn MTLDevice>) -> Self {
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(device));
        layer.setPixelFormat(COLOR_FORMAT);
        layer.setFramebufferOnly(true);
        Self {
            layer,
            size: PixelSize {
                width: 0,
                height: 0,
            },
        }
    }

    /// The layer to attach to a window.
    pub fn layer(&self) -> &CAMetalLayer {
        &self.layer
    }

    pub fn size(&self) -> PixelSize {
        self.size
    }

    pub fn resize(&mut self, size: PixelSize) {
        self.size = size;
        if !size.is_empty() {
            self.layer
                .setDrawableSize(NSSize::new(size.width as f64, size.height as f64));
        }
    }

    pub(crate) fn next_drawable(&self) -> Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> {
        self.layer.nextDrawable()
    }
}
