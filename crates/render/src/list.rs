//! Lists of small things in video memory.

use std::marker::PhantomData;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::*;

use crate::error::RenderError;
use crate::renderer::buffer;

/// A list in video memory. An empty list is not stored and not drawn.
pub struct LoadedList<T> {
    filled: Option<FilledList>,
    items: PhantomData<T>,
}

/// The buffer with the items and how many there are.
pub struct FilledList {
    pub buffer: Retained<ProtocolObject<dyn MTLBuffer>>,
    pub count: usize,
}

impl<T> Default for LoadedList<T> {
    fn default() -> Self {
        Self {
            filled: None,
            items: PhantomData,
        }
    }
}

impl<T: Copy> LoadedList<T> {
    /// Always makes a new buffer: a frame that is still being drawn keeps the old one.
    pub fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        items: &[T],
        what: &'static str,
    ) -> Result<Self, RenderError> {
        if items.is_empty() {
            return Ok(Self::default());
        }
        Ok(Self {
            filled: Some(FilledList {
                buffer: buffer(device, items, what)?,
                count: items.len(),
            }),
            items: PhantomData,
        })
    }

    pub fn filled(&self) -> Option<&FilledList> {
        self.filled.as_ref()
    }
}
