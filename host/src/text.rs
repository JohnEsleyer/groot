use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use std::collections::HashMap;
use wgpu::*;

const ATLAS_SIZE: u32 = 1024;
const GLYPH_PAD: u32 = 1;
static DEFAULT_FONT_BYTES: &[u8] = include_bytes!("../assets/default_sans.ttf");

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct GlyphKey {
    ch: char,
    /// Size quantized to 0.5 px steps so animations/zooms don't thrash the atlas.
    size_half_px: u16,
}

#[derive(Clone, Copy)]
struct GlyphInfo {
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    offset_x: f32,
    offset_y: f32,
    width: f32,
    height: f32,
}

pub struct TextRenderer {
    font: FontRef<'static>,
    atlas_texture: Texture,
    pub bind_group: BindGroup,
    pub bind_group_layout: BindGroupLayout,
    cache: HashMap<GlyphKey, Option<GlyphInfo>>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    pub vertices: Vec<f32>,
}

impl TextRenderer {
    pub fn new(device: &Device, queue: &Queue) -> Self {
        let font = FontRef::try_from_slice(DEFAULT_FONT_BYTES)
            .expect("host/assets/default_sans.ttf must be a valid TTF/OTF font");

        let atlas_texture = device.create_texture(&TextureDescriptor {
            label: Some("Groot Font Atlas"),
            size: Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });

        // Clear atlas to 0 coverage
        let zero = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        queue.write_texture(
            ImageCopyTexture {
                texture: &atlas_texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &zero,
            ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE),
                rows_per_image: Some(ATLAS_SIZE),
            },
            Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
        );

        let view = atlas_texture.create_view(&TextureViewDescriptor::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Groot Font Linear Sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Groot Font Bind Group Layout"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Groot Font Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        });

        Self {
            font,
            atlas_texture,
            bind_group,
            bind_group_layout,
            cache: HashMap::new(),
            cursor_x: GLYPH_PAD,
            cursor_y: GLYPH_PAD,
            shelf_h: 0,
            vertices: Vec::with_capacity(4096),
        }
    }

    pub fn measure_text(&self, size_px: f32, text: &str) -> f32 {
        let size_px = size_px.clamp(4.0, 256.0);
        let scaled = self.font.as_scaled(PxScale::from(size_px));
        let mut width = 0.0f32;
        let mut max_width = 0.0f32;
        let mut prev: Option<GlyphId> = None;

        for ch in text.chars() {
            if ch == '\n' {
                max_width = max_width.max(width);
                width = 0.0;
                prev = None;
                continue;
            }
            let gid = self.font.glyph_id(ch);
            if let Some(p) = prev {
                width += scaled.kern(p, gid);
            }
            width += scaled.h_advance(gid);
            prev = Some(gid);
        }
        max_width.max(width)
    }

    pub fn queue_text(
        &mut self,
        queue: &Queue,
        x: f32,
        y: f32,
        size_px: f32,
        text: &str,
        color: [f32; 4],
    ) {
        let size_px = size_px.clamp(4.0, 256.0);
        let size_half_px = (size_px * 2.0).round() as u16;
        let snapped_px = size_half_px as f32 * 0.5;
        let font = self.font.clone();
        let scaled = font.as_scaled(PxScale::from(snapped_px));
        let line_height = (scaled.ascent() - scaled.descent() + scaled.line_gap()).ceil();

        let mut pen_x = x;
        let mut baseline_y = y + scaled.ascent();
        let mut prev: Option<GlyphId> = None;

        for ch in text.chars() {
            if ch == '\n' {
                pen_x = x;
                baseline_y += line_height;
                prev = None;
                continue;
            }
            let gid = self.font.glyph_id(ch);
            if let Some(p) = prev {
                pen_x += scaled.kern(p, gid);
            }

            if let Some(info) =
                self.get_or_rasterize(queue, GlyphKey { ch, size_half_px }, gid, snapped_px)
            {
                let x0 = pen_x.round() + info.offset_x;
                let y0 = baseline_y.round() + info.offset_y;
                let x1 = x0 + info.width;
                let y1 = y0 + info.height;

                self.push_quad(x0, y0, x1, y1, info.u0, info.v0, info.u1, info.v1, color);
            }

            pen_x += scaled.h_advance(gid);
            prev = Some(gid);
        }
    }

    pub fn vertex_count(&self) -> u32 {
        (self.vertices.len() / 8) as u32
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    fn get_or_rasterize(
        &mut self,
        queue: &Queue,
        key: GlyphKey,
        gid: GlyphId,
        size_px: f32,
    ) -> Option<GlyphInfo> {
        if let Some(&cached) = self.cache.get(&key) {
            return cached;
        }

        let glyph = gid.with_scale(PxScale::from(size_px));
        let Some(outlined) = self.font.outline_glyph(glyph) else {
            self.cache.insert(key, None);
            return None;
        };

        let bounds = outlined.px_bounds();
        let w = bounds.width().ceil() as u32;
        let h = bounds.height().ceil() as u32;
        if w == 0 || h == 0 {
            self.cache.insert(key, None);
            return None;
        }

        if self.cursor_x + w + GLYPH_PAD > ATLAS_SIZE {
            self.cursor_x = GLYPH_PAD;
            self.cursor_y += self.shelf_h + GLYPH_PAD;
            self.shelf_h = 0;
        }
        if self.cursor_y + h + GLYPH_PAD > ATLAS_SIZE {
            // Atlas full; skip caching so we don't corrupt in-flight frame quads.
            return None;
        }

        let mut bitmap = vec![0u8; (w * h) as usize];
        outlined.draw(|gx, gy, cov| {
            let idx = (gy * w + gx) as usize;
            if idx < bitmap.len() {
                bitmap[idx] = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });

        queue.write_texture(
            ImageCopyTexture {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: Origin3d {
                    x: self.cursor_x,
                    y: self.cursor_y,
                    z: 0,
                },
                aspect: TextureAspect::All,
            },
            &bitmap,
            ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        let inv = 1.0 / ATLAS_SIZE as f32;
        let info = GlyphInfo {
            u0: self.cursor_x as f32 * inv,
            v0: self.cursor_y as f32 * inv,
            u1: (self.cursor_x + w) as f32 * inv,
            v1: (self.cursor_y + h) as f32 * inv,
            offset_x: bounds.min.x,
            offset_y: bounds.min.y,
            width: w as f32,
            height: h as f32,
        };

        self.cursor_x += w + GLYPH_PAD;
        self.shelf_h = self.shelf_h.max(h);
        self.cache.insert(key, Some(info));
        Some(info)
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        c: [f32; 4],
    ) {
        self.vertices.extend_from_slice(&[
            x0, y0, u0, v0, c[0], c[1], c[2], c[3],
            x1, y0, u1, v0, c[0], c[1], c[2], c[3],
            x0, y1, u0, v1, c[0], c[1], c[2], c[3],
            x0, y1, u0, v1, c[0], c[1], c[2], c[3],
            x1, y0, u1, v0, c[0], c[1], c[2], c[3],
            x1, y1, u1, v1, c[0], c[1], c[2], c[3],
        ]);
    }
}
