// SPDX-License-Identifier: MIT OR Apache-2.0
//! Version-aware GPU bitmap texture cache backed by Lipos's [`MipCache`].

use std::collections::HashMap;

use lipos::render::{halve, Bitmap, MipCache};

use crate::device::Gpu;

/// Maximum resident bitmap bytes in VRAM (64 MiB).
const BITMAP_BUDGET_BYTES: usize = 64 << 20;
/// Evict cached bitmaps unused for this many frames.
const MAX_IDLE_FRAMES: u64 = 120;

/// Resolved GPU texture ready to bind for `draw_bitmap`.
pub struct CachedBitmap {
    /// Texture view to bind to slot 3 (`color_tex`).
    pub view: wgpu::TextureView,
    /// Stable bind-group cache key.
    pub tex_key: u64,
    /// Width of the uploaded texture in texels.
    pub width: u32,
    /// Height of the uploaded texture in texels.
    pub height: u32,
}

struct Entry {
    version: u64,
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    tex_key: u64,
    last_frame: u64,
    used_this_submit: bool,
    bytes: usize,
}

struct OversizeEntry {
    version: u64,
    max_dim: u32,
    fitted: Bitmap,
    last_frame: u64,
}

/// GPU cache for [`Bitmap`]s, [`MipCache`] halving levels and registered
/// external `wgpu::Texture`s.
pub struct BitmapCache {
    mips: MipCache,
    entries: HashMap<u64, Entry>,
    oversize: HashMap<u64, OversizeEntry>,
    external: HashMap<u64, ExternalEntry>,
    retired: Vec<wgpu::Texture>,
    total_bytes: usize,
    frame: u64,
    next_key: u64,
}

struct ExternalEntry {
    #[allow(dead_code)]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    tex_key: u64,
    width: u32,
    height: u32,
}

impl BitmapCache {
    /// Create an empty cache with texture key namespace starting at `key_base`.
    pub fn new(key_base: u64) -> Self {
        Self {
            mips: MipCache::default(),
            entries: HashMap::new(),
            oversize: HashMap::new(),
            external: HashMap::new(),
            retired: Vec::new(),
            total_bytes: 0,
            frame: 0,
            next_key: key_base,
        }
    }

    /// Register an external `Bgra8Unorm` `wgpu::Texture` for zero-copy drawing
    /// whenever `bitmap_id` is drawn.
    pub fn register_external(&mut self, bitmap_id: u64, texture: wgpu::Texture) {
        let size = texture.size();
        let view = texture.create_view(&Default::default());
        let tex_key = self.alloc_key();
        self.external.insert(
            bitmap_id,
            ExternalEntry {
                texture,
                view,
                tex_key,
                width: size.width,
                height: size.height,
            },
        );
    }

    /// Remove a previously registered external GPU texture.
    pub fn unregister_external(&mut self, bitmap_id: u64) {
        if let Some(old) = self.external.remove(&bitmap_id) {
            self.retired.push(old.texture);
        }
    }

    /// Advance frame clock and evict stale entries.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let cutoff = self.frame.saturating_sub(MAX_IDLE_FRAMES);
        let mut removed_bytes = 0usize;
        self.entries.retain(|_, e| {
            let keep = e.used_this_submit || e.last_frame >= cutoff;
            if !keep {
                removed_bytes += e.bytes;
            }
            keep
        });
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
        self.oversize.retain(|_, e| e.last_frame >= cutoff);
    }

    /// Clear `used_this_submit` markers and drop retired textures after submit.
    pub fn after_submit(&mut self) {
        self.retired.clear();
        for e in self.entries.values_mut() {
            e.used_this_submit = false;
        }
    }

    /// Select the CPU-matched mip level for drawing `bitmap` at `dst_w × dst_h`
    /// and upload/fetch its GPU texture (or resolve zero-copy if registered as
    /// a [`GpuViewport`](crate::GpuViewport) or external GPU texture).
    pub fn resolve_for_draw(
        &mut self,
        gpu: &Gpu,
        bitmap: &Bitmap,
        dst_w: u64,
        dst_h: u64,
    ) -> Option<CachedBitmap> {
        self.resolve_inner(gpu, bitmap, Some((dst_w, dst_h)))
    }

    /// Upload or fetch the full-resolution (or halved-to-fit) `bitmap` without
    /// mip-level reduction (used for sprites/meshes), or resolve zero-copy if
    /// registered as a [`GpuViewport`](crate::GpuViewport) or external texture.
    pub fn resolve_exact(&mut self, gpu: &Gpu, bitmap: &Bitmap) -> Option<CachedBitmap> {
        self.resolve_inner(gpu, bitmap, None)
    }

    fn resolve_inner(
        &mut self,
        gpu: &Gpu,
        bitmap: &Bitmap,
        mip_dst: Option<(u64, u64)>,
    ) -> Option<CachedBitmap> {
        if let Some(ext) = self.resolve_zero_copy(gpu, bitmap.id()) {
            return Some(ext);
        }
        if bitmap.width() == 0 || bitmap.height() == 0 {
            return None;
        }
        let base = mip_dst
            .and_then(|(dw, dh)| self.mips.level(bitmap, dw, dh))
            .unwrap_or_else(|| bitmap.clone());
        let max_dim = gpu.max_texture_dimension_2d();
        let source = self.fit_to_limit(&base, max_dim);
        self.upload_or_get(gpu, &source)
    }

    fn fit_to_limit(&mut self, source: &Bitmap, max_dim: u32) -> Bitmap {
        if source.width() <= max_dim && source.height() <= max_dim {
            return source.clone();
        }
        let id = source.id();
        let ver = source.version();
        if let Some(entry) = self.oversize.get_mut(&id) {
            if entry.version == ver && entry.max_dim == max_dim {
                entry.last_frame = self.frame;
                return entry.fitted.clone();
            }
        }
        let mut fitted = source.clone();
        while fitted.width() > max_dim || fitted.height() > max_dim {
            fitted = halve(&fitted);
        }
        self.oversize.insert(
            id,
            OversizeEntry {
                version: ver,
                max_dim,
                fitted: fitted.clone(),
                last_frame: self.frame,
            },
        );
        fitted
    }

    fn resolve_zero_copy(&self, gpu: &Gpu, id: u64) -> Option<CachedBitmap> {
        if let Some(ext) = self.external.get(&id) {
            return Some(CachedBitmap {
                view: ext.view.clone(),
                tex_key: ext.tex_key,
                width: ext.width,
                height: ext.height,
            });
        }
        crate::viewport::resolve_viewport(gpu, id)
    }

    fn upload_or_get(&mut self, gpu: &Gpu, source: &Bitmap) -> Option<CachedBitmap> {
        let id = source.id();
        let ver = source.version();
        let (w, h) = (source.width(), source.height());
        let bytes = (w as usize) * (h as usize) * 4;

        if let Some(entry) = self.entries.get_mut(&id) {
            if entry.version == ver && entry.width == w && entry.height == h {
                entry.last_frame = self.frame;
                entry.used_this_submit = true;
                return Some(CachedBitmap {
                    view: entry.view.clone(),
                    tex_key: entry.tex_key,
                    width: w,
                    height: h,
                });
            }
            if !entry.used_this_submit && entry.width == w && entry.height == h {
                upload_bgra(&gpu.queue, &entry.texture, w, h, source.pixels());
                entry.version = ver;
                entry.last_frame = self.frame;
                entry.used_this_submit = true;
                return Some(CachedBitmap {
                    view: entry.view.clone(),
                    tex_key: entry.tex_key,
                    width: w,
                    height: h,
                });
            }
            // Different size or already used in this unsubmitted encoder: retire old texture.
            let old = self.entries.remove(&id).unwrap();
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            if old.used_this_submit {
                self.retired.push(old.texture);
            }
        }

        let texture = create_bgra_texture(&gpu.device, w, h);
        upload_bgra(&gpu.queue, &texture, w, h, source.pixels());
        let view = texture.create_view(&Default::default());
        let tex_key = self.alloc_key();
        self.total_bytes += bytes;
        self.entries.insert(
            id,
            Entry {
                version: ver,
                width: w,
                height: h,
                texture,
                view: view.clone(),
                tex_key,
                last_frame: self.frame,
                used_this_submit: true,
                bytes,
            },
        );
        self.evict_over_budget(id);

        Some(CachedBitmap {
            view,
            tex_key,
            width: w,
            height: h,
        })
    }

    fn evict_over_budget(&mut self, keep: u64) {
        while self.total_bytes > BITMAP_BUDGET_BYTES {
            let victim = self
                .entries
                .iter()
                .filter(|(&id, e)| id != keep && !e.used_this_submit)
                .min_by_key(|(_, e)| e.last_frame)
                .map(|(&id, _)| id);
            let Some(id) = victim else { break };
            if let Some(old) = self.entries.remove(&id) {
                self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            }
        }
    }

    fn alloc_key(&mut self) -> u64 {
        let k = self.next_key;
        self.next_key += 1;
        k
    }
}

fn create_bgra_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lipos-wgpu bitmap"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn upload_bgra(queue: &wgpu::Queue, texture: &wgpu::Texture, w: u32, h: u32, pixels: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &pixels[..(w as usize * h as usize * 4)],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 4),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::render::Texture;

    #[test]
    fn oversize_fit_reuses_stable_bitmap_id_until_version_changes() {
        let mut cache = BitmapCache::new(100);
        let tex = Texture::new(16, 16);
        let bmp = tex.snapshot();
        let first = cache.fit_to_limit(&bmp, 8);
        let second = cache.fit_to_limit(&bmp, 8);
        assert_eq!(first.width(), 8);
        assert_eq!(first.height(), 8);
        assert_eq!(
            first.id(),
            second.id(),
            "oversize bitmap must reuse cached halving id across draws"
        );
        tex.update(|px| px[0] = 42);
        let bmp2 = tex.snapshot();
        assert_eq!(bmp.id(), bmp2.id());
        let updated = cache.fit_to_limit(&bmp2, 8);
        assert_ne!(
            first.id(),
            updated.id(),
            "version bump must refresh the cached oversize halving"
        );
    }
}
