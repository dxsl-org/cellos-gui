// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Bitmap`]: image pixels shared by handle, buildable on any thread.

extern crate alloc;
use alloc::{sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
struct Data {
    id: u64,
    /// Bumped by every in-place change (a [`Texture`](super::Texture)
    /// update); caches key on `(id, version)`.
    version: u64,
    width: u32,
    height: u32,
    /// Tightly packed BGRA rows (straight alpha).
    pixels: Vec<u8>,
}

/// Image pixels behind a shared handle: cloning shares them, and the
/// [`id`](Self::id) stays the same, so a backend uploads a bitmap once and
/// keys its copy by the id. `Send + Sync`: decode or generate on another
/// thread, then hand it to the UI (for example through a `Signal` set from
/// `App::channel`).
///
/// ```
/// use lipos::render::Bitmap;
///
/// let red = Bitmap::from_bgra(2, 1, vec![0, 0, 255, 255, 0, 0, 255, 255]).unwrap();
/// assert_eq!((red.width(), red.height()), (2, 1));
/// assert_eq!(red.id(), red.clone().id());
/// ```
#[derive(Clone)]
pub struct Bitmap(Arc<Data>);

impl Bitmap {
    /// A `width` × `height` bitmap of tightly packed BGRA rows; `None` unless
    /// `pixels` holds exactly `width * height * 4` bytes.
    pub fn from_bgra(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (pixels.len() == len).then(|| {
            Self(Arc::new(Data {
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                version: 0,
                width,
                height,
                pixels,
            }))
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// Unique among the bitmaps of this program; shared by clones.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// The BGRA rows, `width * 4` bytes each.
    pub fn pixels(&self) -> &[u8] {
        &self.0.pixels
    }

    /// How many times the pixels were changed in place (0 for a bitmap
    /// never behind a [`Texture`](super::Texture)). With [`id`](Self::id),
    /// the key of a backend's copy.
    pub fn version(&self) -> u64 {
        self.0.version
    }

    /// The pixels to change in place, then a new version. Copies them first
    /// (keeping the id) when another handle shares them.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut [u8])) {
        let data = Arc::make_mut(&mut self.0);
        f(&mut data.pixels);
        data.version += 1;
    }

    /// The same pixels under a new id, at version 0 (copied unless this was
    /// the only handle): a texture made from it must not share an id with
    /// other holders of the bitmap.
    pub(crate) fn renamed(self) -> Self {
        let mut data = Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone());
        data.id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        data.version = 0;
        Self(Arc::new(data))
    }

    /// The pixels, without a copy unless another handle shares them.
    #[cfg(feature = "image-decode")]
    pub(crate) fn into_pixels(self) -> Vec<u8> {
        Arc::try_unwrap(self.0).map_or_else(|shared| shared.pixels.clone(), |d| d.pixels)
    }

    /// New pixels and size under the same id, as a new version; `None`
    /// (unchanged) unless `pixels` holds `width * height * 4` bytes.
    pub(crate) fn replace(&mut self, width: u32, height: u32, pixels: Vec<u8>) -> Option<()> {
        let len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if pixels.len() != len {
            return None;
        }
        let (id, version) = (self.0.id, self.0.version + 1);
        self.0 = Arc::new(Data {
            id,
            version,
            width,
            height,
            pixels,
        });
        Some(())
    }
}

impl PartialEq for Bitmap {
    /// The same bitmap (not equal pixels).
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl core::fmt::Debug for Bitmap {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Bitmap")
            .field("id", &self.0.id)
            .field("version", &self.0.version)
            .field("width", &self.0.width)
            .field("height", &self.0.height)
            .finish()
    }
}
