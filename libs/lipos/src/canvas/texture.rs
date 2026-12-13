// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`Texture`]: a bitmap changed in place (video, a screencast).

extern crate alloc;
use alloc::rc::{Rc, Weak};
use alloc::vec::Vec;
use core::cell::RefCell;

use super::Bitmap;
use crate::signal::Signal;

/// A bitmap whose pixels change in place, frame after frame, without a new
/// allocation or a new [`id`](Self::id): each change bumps its
/// [`version`](Self::version), and an [`Image`](crate::widgets::Image)
/// showing it repaints only its own rectangle. UI thread only (cloning
/// shares it); decode or render frames elsewhere and hand the bytes over
/// with [`update_from`](Self::update_from).
///
/// ```
/// use lipos::render::Texture;
///
/// let frame = Texture::new(2, 2);
/// let id = frame.id();
/// frame.update(|bgra| bgra.fill(255));
/// assert_eq!((frame.id(), frame.version()), (id, 1));
/// ```
#[derive(Clone)]
pub struct Texture {
    bitmap: Rc<RefCell<Bitmap>>,
    version: Signal<u64>,
}

impl Texture {
    /// A transparent `width` × `height` texture.
    ///
    /// # Panics
    /// When `width * height * 4` bytes do not fit the address space.
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .expect("texture size overflows");
        Self::from_bitmap(Bitmap::from_bgra(width, height, alloc::vec![0; len]).expect("sized"))
    }

    /// A texture starting with `bitmap`'s pixels, under an id of its own
    /// (the pixels are copied if `bitmap` has other handles).
    pub fn from_bitmap(bitmap: Bitmap) -> Self {
        let bitmap = bitmap.renamed();
        let version = Signal::new(bitmap.version());
        Self {
            bitmap: Rc::new(RefCell::new(bitmap)),
            version,
        }
    }

    /// Stable across updates.
    pub fn id(&self) -> u64 {
        self.bitmap.borrow().id()
    }

    /// Bumped by every update.
    pub fn version(&self) -> u64 {
        self.bitmap.borrow().version()
    }

    /// `(width, height)` in pixels.
    pub fn size(&self) -> (u32, u32) {
        let b = self.bitmap.borrow();
        (b.width(), b.height())
    }

    /// Change the pixels (tightly packed straight-alpha BGRA rows) in place.
    /// Allocates only if a [`snapshot`](Self::snapshot) still shares them.
    pub fn update(&self, f: impl FnOnce(&mut [u8])) {
        self.bitmap.borrow_mut().edit(f);
        self.changed();
    }

    /// Take `width` × `height` BGRA `pixels`: copied in place when the size
    /// is unchanged, a new buffer (same id) once when it changes. `false`
    /// (unchanged) unless `pixels` holds `width * height * 4` bytes.
    pub fn update_from(&self, width: u32, height: u32, pixels: &[u8]) -> bool {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if len != Some(pixels.len()) {
            return false;
        }
        if self.size() == (width, height) {
            self.update(|dst| dst.copy_from_slice(pixels));
            return true;
        }
        self.resize_with(width, height, pixels.to_vec())
    }

    /// Replace the pixels with a buffer of another size (same id).
    pub(crate) fn resize_with(&self, width: u32, height: u32, pixels: Vec<u8>) -> bool {
        let done = self
            .bitmap
            .borrow_mut()
            .replace(width, height, pixels)
            .is_some();
        if done {
            self.changed();
        }
        done
    }

    /// The current pixels as a bitmap sharing them (an update after that
    /// copies them once).
    pub fn snapshot(&self) -> Bitmap {
        self.bitmap.borrow().clone()
    }

    /// Run `f` with the current bitmap, without sharing it.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&Bitmap) -> R) -> R {
        f(&self.bitmap.borrow())
    }

    /// A handle that does not keep the pixels alive.
    pub(crate) fn downgrade(&self) -> WeakTexture {
        WeakTexture(Rc::downgrade(&self.bitmap))
    }

    /// Fires on every update.
    pub(crate) fn version_signal(&self) -> &Signal<u64> {
        &self.version
    }

    fn changed(&self) {
        self.version.set(self.version());
    }
}

impl core::fmt::Debug for Texture {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.bitmap.borrow().fmt(f)
    }
}

/// [`Texture::downgrade`]: for subscriptions stored in the texture's own
/// signal, which must not keep it alive.
pub(crate) struct WeakTexture(Weak<RefCell<Bitmap>>);

impl WeakTexture {
    /// The texture's size, unless it is gone.
    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        let bitmap = self.0.upgrade()?;
        let b = bitmap.borrow();
        Some((b.width(), b.height()))
    }
}
