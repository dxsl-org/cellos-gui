// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shelf-packed LRU glyph atlases (`R8Unorm` for coverage masks, `Bgra8Unorm`
//! for colour emoji).

use std::collections::HashMap;

use lipos_text::fonts::FontId;

use crate::device::Gpu;

/// Page side length in pixels.
pub const ATLAS_PAGE_SIZE: u32 = 1024;
/// Maximum number of resident pages per atlas kind.
const MAX_PAGES: usize = 4;
/// Padding between packed glyphs to prevent bleeding.
const PAD: u32 = 1;

/// Lookup key for a cached glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    /// Canonical resolved font id.
    pub font: FontId,
    /// Glyph index in `font`.
    pub glyph: u16,
    /// Normalized `usable_px(px).to_bits()`.
    pub px_bits: u32,
}

/// Allocated region inside an atlas page or standalone oversize texture.
#[derive(Clone)]
pub struct GlyphSlot {
    /// Texture view holding the glyph pixels.
    pub view: wgpu::TextureView,
    /// Stable bind-group cache key for this page/texture.
    pub tex_key: u64,
    /// Top-left texel X inside `view`.
    pub u: u32,
    /// Top-left texel Y inside `view`.
    pub v: u32,
}

struct Shelf {
    y: u32,
    height: u32,
    next_x: u32,
}

struct Page {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    tex_key: u64,
    shelves: Vec<Shelf>,
    next_y: u32,
    last_used_frame: u64,
    entries: HashMap<GlyphKey, (u32, u32)>,
}

impl Page {
    fn new(gpu: &Gpu, format: wgpu::TextureFormat, tex_key: u64, label: &str) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: ATLAS_PAGE_SIZE,
                height: ATLAS_PAGE_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self {
            texture,
            view,
            tex_key,
            shelves: Vec::new(),
            next_y: 0,
            last_used_frame: 0,
            entries: HashMap::new(),
        }
    }

    fn alloc(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let pw = w + PAD;
        let ph = h + PAD;
        for shelf in &mut self.shelves {
            if ph <= shelf.height
                && shelf.height <= ph * 2 + 8
                && shelf.next_x + pw <= ATLAS_PAGE_SIZE
            {
                let pos = (shelf.next_x, shelf.y);
                shelf.next_x += pw;
                return Some(pos);
            }
        }
        if self.next_y + ph <= ATLAS_PAGE_SIZE && pw <= ATLAS_PAGE_SIZE {
            let y = self.next_y;
            self.shelves.push(Shelf {
                y,
                height: ph,
                next_x: pw,
            });
            self.next_y += ph;
            return Some((0, y));
        }
        None
    }

    fn reset(&mut self) {
        self.shelves.clear();
        self.next_y = 0;
        self.entries.clear();
    }
}

/// Multi-page shelf-packing glyph atlas for one texture format.
pub struct GlyphAtlasGpu {
    format: wgpu::TextureFormat,
    bytes_per_pixel: u32,
    label: &'static str,
    pages: Vec<Page>,
    ephemeral: Vec<wgpu::Texture>,
    next_key: u64,
    frame: u64,
}

impl GlyphAtlasGpu {
    /// Create a mask (`R8Unorm`) or colour (`Bgra8Unorm`) atlas with disjoint
    /// key namespace starting at `key_base`.
    pub fn new(
        format: wgpu::TextureFormat,
        bytes_per_pixel: u32,
        key_base: u64,
        label: &'static str,
    ) -> Self {
        Self {
            format,
            bytes_per_pixel,
            label,
            pages: Vec::new(),
            ephemeral: Vec::new(),
            next_key: key_base,
            frame: 0,
        }
    }

    /// Advance the frame counter and drop any standalone oversize textures
    /// retained for the previous submit.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
    }

    /// Drop standalone oversize textures after a GPU submission completes.
    pub fn clear_ephemeral(&mut self) {
        self.ephemeral.clear();
    }

    /// Fetch or upload `key` (`w × h`, tightly packed `pixels`). If all pages
    /// are full, invokes `flush_before_evict()` before resetting the LRU page
    /// so already-recorded draws are never corrupted.
    #[allow(clippy::too_many_arguments)]
    pub fn get_or_upload(
        &mut self,
        gpu: &Gpu,
        key: GlyphKey,
        w: u32,
        h: u32,
        pixels: &[u8],
        mut flush_before_evict: impl FnMut(),
    ) -> Option<GlyphSlot> {
        if w == 0 || h == 0 || pixels.len() < (w * h * self.bytes_per_pixel) as usize {
            return None;
        }
        for page in &mut self.pages {
            if let Some(&(u, v)) = page.entries.get(&key) {
                page.last_used_frame = self.frame;
                return Some(GlyphSlot {
                    view: page.view.clone(),
                    tex_key: page.tex_key,
                    u,
                    v,
                });
            }
        }

        // Oversize glyph: standalone ephemeral texture for this submit.
        if w + PAD > ATLAS_PAGE_SIZE || h + PAD > ATLAS_PAGE_SIZE {
            let max_dim = gpu.max_texture_dimension_2d();
            if w > max_dim || h > max_dim {
                return None;
            }
            let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lipos-wgpu oversize glyph"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            upload_rect(&gpu.queue, &tex, 0, 0, w, h, self.bytes_per_pixel, pixels);
            let view = tex.create_view(&Default::default());
            let tex_key = self.alloc_key();
            self.ephemeral.push(tex);
            return Some(GlyphSlot {
                view,
                tex_key,
                u: 0,
                v: 0,
            });
        }

        // Try packing into an existing page's unused space.
        for page in &mut self.pages {
            if let Some((u, v)) = page.alloc(w, h) {
                upload_rect(
                    &gpu.queue,
                    &page.texture,
                    u,
                    v,
                    w,
                    h,
                    self.bytes_per_pixel,
                    pixels,
                );
                page.entries.insert(key, (u, v));
                page.last_used_frame = self.frame;
                return Some(GlyphSlot {
                    view: page.view.clone(),
                    tex_key: page.tex_key,
                    u,
                    v,
                });
            }
        }

        // Allocate a new page if below MAX_PAGES.
        if self.pages.len() < MAX_PAGES {
            let tex_key = self.alloc_key();
            let mut page = Page::new(gpu, self.format, tex_key, self.label);
            let (u, v) = page.alloc(w, h)?;
            upload_rect(
                &gpu.queue,
                &page.texture,
                u,
                v,
                w,
                h,
                self.bytes_per_pixel,
                pixels,
            );
            page.entries.insert(key, (u, v));
            page.last_used_frame = self.frame;
            let slot = GlyphSlot {
                view: page.view.clone(),
                tex_key: page.tex_key,
                u,
                v,
            };
            self.pages.push(page);
            return Some(slot);
        }

        // All pages full: flush & submit pending draws BEFORE evicting the LRU page.
        flush_before_evict();
        let victim = self
            .pages
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| p.last_used_frame)
            .map(|(i, _)| i)
            .unwrap_or(0);
        let page = &mut self.pages[victim];
        page.reset();
        let (u, v) = page.alloc(w, h)?;
        upload_rect(
            &gpu.queue,
            &page.texture,
            u,
            v,
            w,
            h,
            self.bytes_per_pixel,
            pixels,
        );
        page.entries.insert(key, (u, v));
        page.last_used_frame = self.frame;
        Some(GlyphSlot {
            view: page.view.clone(),
            tex_key: page.tex_key,
            u,
            v,
        })
    }

    fn alloc_key(&mut self) -> u64 {
        let k = self.next_key;
        self.next_key += 1;
        k
    }
}

#[allow(clippy::too_many_arguments)]
fn upload_rect(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    bpp: u32,
    pixels: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &pixels[..(w * h * bpp) as usize],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * bpp),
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

    #[test]
    fn shelf_packing_evicts_and_flushes_when_full() {
        let Ok(gpu) = Gpu::headless() else {
            return;
        };
        let mut atlas = GlyphAtlasGpu::new(wgpu::TextureFormat::R8Unorm, 1, 100, "test");
        let block = vec![255u8; 512 * 512];
        let mut flushes = 0u32;
        // 4 pages of 1024^2 hold 12 blocks of 512x512 (with 1px padding each).
        for i in 0..20u16 {
            atlas.begin_frame();
            let slot = atlas.get_or_upload(
                &gpu,
                GlyphKey {
                    font: FontId::UI,
                    glyph: i,
                    px_bits: 16.0f32.to_bits(),
                },
                512,
                512,
                &block,
                || flushes += 1,
            );
            assert!(slot.is_some());
        }
        assert!(flushes > 0, "overflow must trigger flush before eviction");
    }
}
