//! A decoded texture as the catalogs keep it: how the image is set up, and
//! its texels wherever they already are.
//!
//! A match holds thousands of these and the common set holds them between
//! matches, long after the GPU has its own copy. So the texels are not an
//! [`Image`]'s own `Vec`: they stay in the mip cache's file, mapped, or in the
//! one buffer every asker shares, and [`Picture::to_image`] copies them out
//! only for an upload.

use std::borrow::Cow;
use std::sync::Arc;

use bevy::prelude::Image;
use bevy::render::render_resource::TextureDescriptor;

/// Texels, mip levels end to end.
pub trait Texels: Send + Sync {
    fn texels(&self) -> Cow<'_, [u8]>;
    fn len(&self) -> usize;
}

enum Held {
    Owned(Vec<u8>),
    Shared(Arc<dyn Texels>),
}

pub struct Picture {
    /// Everything but the texels; `data` is always `None`.
    head: Image,
    held: Held,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("size", &self.head.texture_descriptor.size)
            .field("format", &self.head.texture_descriptor.format)
            .field("bytes", &self.byte_len())
            .finish()
    }
}

impl From<Image> for Picture {
    fn from(mut image: Image) -> Self {
        let held = Held::Owned(image.data.take().unwrap_or_default());
        Self { head: image, held }
    }
}

impl Picture {
    /// `head` (which has no data) over texels somebody else also holds.
    pub fn shared(head: Image, texels: Arc<dyn Texels>) -> Self {
        debug_assert!(head.data.is_none());
        Self { head, held: Held::Shared(texels) }
    }

    pub fn descriptor(&self) -> &TextureDescriptor<'static> {
        &self.head.texture_descriptor
    }

    pub fn width(&self) -> u32 {
        self.head.width()
    }

    pub fn height(&self) -> u32 {
        self.head.height()
    }

    pub fn sampler(&self) -> &bevy::image::ImageSampler {
        &self.head.sampler
    }

    pub fn byte_len(&self) -> usize {
        match &self.held {
            Held::Owned(texels) => texels.len(),
            Held::Shared(texels) => texels.len(),
        }
    }

    pub fn texels(&self) -> Cow<'_, [u8]> {
        match &self.held {
            Held::Owned(texels) => Cow::Borrowed(texels),
            Held::Shared(texels) => texels.texels(),
        }
    }

    /// The image itself, with its own copy of the texels.
    pub fn to_image(&self) -> Image {
        let mut image = self.head.clone();
        let texels = self.texels();
        image.data = (!texels.is_empty()).then(|| texels.into_owned());
        image
    }
}
