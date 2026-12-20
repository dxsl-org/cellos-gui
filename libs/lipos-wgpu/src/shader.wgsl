// SPDX-License-Identifier: MIT OR Apache-2.0
// Instanced ubershader for Lipos GPU rendering (Bgra8Unorm straight sRGB target).

struct ScreenUniform {
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> screen: ScreenUniform;
@group(0) @binding(1) var data_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;

const KIND_RECT: u32 = 0u;
const KIND_WU_LINE: u32 = 1u;
const KIND_RRECT: u32 = 2u;
const KIND_WIDE_LINE: u32 = 3u;
const KIND_SHADOW: u32 = 4u;
const KIND_RESTORE_CLIP: u32 = 5u;
const KIND_RESTORE_OPACITY: u32 = 6u;
const KIND_GLYPH: u32 = 7u;
const KIND_COLOR_GLYPH: u32 = 8u;
const KIND_BITMAP: u32 = 9u;
const KIND_LAYER_COMPOSITE: u32 = 10u;
const KIND_PATH_BAND: u32 = 11u;
const KIND_SPRITE: u32 = 12u;

const PAINT_SOLID: u32 = 0u;
const PAINT_LINEAR: u32 = 1u;
const PAINT_RADIAL: u32 = 2u;

struct InstanceIn {
    @location(0) quad: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) geom: vec4<f32>,
    @location(3) radii: vec4<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) flags: vec4<u32>,
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) geom: vec4<f32>,
    @location(2) radii: vec4<f32>,
    @location(3) extra: vec4<f32>,
    @location(4) @interpolate(flat) flags: vec4<u32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut {
    var corner = vec2<f32>(0.0, 0.0);
    switch vid {
        case 0u: { corner = vec2<f32>(0.0, 0.0); }
        case 1u: { corner = vec2<f32>(1.0, 0.0); }
        case 2u: { corner = vec2<f32>(0.0, 1.0); }
        case 3u: { corner = vec2<f32>(1.0, 0.0); }
        case 4u: { corner = vec2<f32>(1.0, 1.0); }
        default: { corner = vec2<f32>(0.0, 1.0); }
    }
    var px = mix(inst.quad.xy, inst.quad.zw, corner);
    var out_geom = inst.geom;
    if inst.flags.x == KIND_SPRITE {
        let local_p = inst.quad.xy + corner * inst.quad.zw;
        px = vec2<f32>(
            inst.geom.x * local_p.x + inst.geom.z * local_p.y + inst.radii.x,
            inst.geom.y * local_p.x + inst.geom.w * local_p.y + inst.radii.y,
        );
        out_geom = vec4<f32>(corner.x, corner.y, 0.0, 0.0);
    }
    let ndc = vec2<f32>(
        (px.x / screen.size.x) * 2.0 - 1.0,
        1.0 - (px.y / screen.size.y) * 2.0,
    );
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.color = inst.color;
    out.geom = out_geom;
    out.radii = inst.radii;
    out.extra = inst.extra;
    out.flags = inst.flags;
    return out;
}

fn data_load(index: u32) -> vec4<f32> {
    return textureLoad(data_tex, vec2<i32>(i32(index & 1023u), i32(index >> 10u)), 0);
}

fn eval_stops(base: u32, count: u32, t: f32) -> vec4<f32> {
    if count == 0u {
        return vec4<f32>(0.0);
    }
    var a_off = data_load(base).x;
    var a_col = data_load(base + 1u);
    if t <= a_off || count == 1u {
        return a_col;
    }
    for (var i: u32 = 1u; i < count; i = i + 1u) {
        let b_off = data_load(base + 2u * i).x;
        let b_col = data_load(base + 2u * i + 1u);
        if t <= b_off {
            let span = b_off - a_off;
            let f = select(1.0, clamp((t - a_off) / span, 0.0, 1.0), span > 0.0);
            return mix(a_col, b_col, f);
        }
        a_off = b_off;
        a_col = b_col;
    }
    return a_col;
}

fn eval_paint(mode: u32, offset: u32, count: u32, solid: vec4<f32>, frag_xy: vec2<f32>) -> vec4<f32> {
    if mode == PAINT_SOLID {
        return solid;
    }
    if mode == PAINT_LINEAR {
        let h0 = data_load(offset);
        let h1 = data_load(offset + 1u);
        let p = frag_xy - h0.xy;
        let t = select(0.0, (p.x * h0.z + p.y * h0.w) / h1.x + 0.5, h1.x > 0.0);
        return eval_stops(offset + 2u, count, t);
    }
    if mode == PAINT_RADIAL {
        let h0 = data_load(offset);
        let p = frag_xy - h0.xy;
        let t = select(1.0, length(p) / h0.z, h0.z > 0.0);
        return eval_stops(offset + 2u, count, t);
    }
    return solid;
}

fn corner_coverage(r: u32, col: u32, row: u32) -> u32 {
    let dx = 2.0 * f32(r - col) - 1.0;
    let dy = 2.0 * f32(r - row) - 1.0;
    let dist256 = i32(floor(sqrt(dx * dx + dy * dy) * 128.0));
    return u32(clamp(128 - (dist256 - 256 * i32(r)), 0, 256));
}

fn rrect_coverage(w: u32, h: u32, radii: vec4<u32>, col: i32, row: i32) -> u32 {
    if col < 0 || row < 0 || u32(col) >= w || u32(row) >= h {
        return 0u;
    }
    let c = u32(col);
    let r_row = u32(row);
    let left = 2u * c < w;
    let top = 2u * r_row < h;
    var r = 0u;
    if top && left {
        r = radii.x;
    } else if top && !left {
        r = radii.y;
    } else if !top && !left {
        r = radii.z;
    } else {
        r = radii.w;
    }
    let cap = min(w / 2u, h / 2u);
    r = min(r, cap);
    let from_left = min(c, w - 1u - c);
    let from_top = min(r_row, h - 1u - r_row);
    if r == 0u || from_left >= r || from_top >= r {
        return 256u;
    }
    return corner_coverage(r, from_left, from_top);
}

fn corner_inset(r: u32, row: u32) -> u32 {
    if row >= r {
        return 0u;
    }
    let d = 2u * (r - row) - 1u;
    let disc = f32(4u * r * r - d * d);
    let s = u32(floor(sqrt(disc)));
    let half_ceil = (s + 1u) / 2u;
    return select(0u, r - half_ceil, r > half_ceil);
}

struct AxisTaps {
    idx: vec4<u32>,
    wt: vec4<u32>,
    len: u32,
}

// Overflow-free 32-bit exact port of lipos::canvas::resample::Taps::new.
fn axis_taps(d: u32, src: u32, dst: u32) -> AxisTaps {
    let last = src - 1u;
    var out: AxisTaps;
    out.idx = vec4<u32>(0u);
    out.wt = vec4<u32>(0u);
    if src == dst {
        out.idx.x = min(d, last);
        out.wt.x = 256u;
        out.len = 1u;
        return out;
    }
    if src < dst {
        let den = 2u * dst;
        let num = (2u * d + 1u) * src;
        let q = num / den;
        let rem = num % den;
        let u_raw = q * 256u + (rem * 256u) / den;
        let u = select(0u, u_raw - 128u, u_raw > 128u);
        let i = u >> 8u;
        let f = u & 255u;
        out.idx.x = min(i, last);
        out.wt.x = 256u - f;
        out.idx.y = min(i + 1u, last);
        out.wt.y = f;
        out.len = 2u;
        return out;
    }
    let n = min((src + dst - 1u) / dst, 4u);
    let share = 256u / n;
    let den = 2u * n * dst;
    var idxs = array<u32, 4>(0u, 0u, 0u, 0u);
    var wts = array<u32, 4>(0u, 0u, 0u, 0u);
    for (var k: u32 = 0u; k < n; k = k + 1u) {
        let m = d * 2u * n + (2u * k + 1u);
        let q = m / den;
        let rem = m % den;
        let at = q * src + (rem * src) / den;
        idxs[k] = min(at, last);
        wts[k] = share;
    }
    wts[0] = wts[0] + (256u - share * n);
    out.idx = vec4<u32>(idxs[0], idxs[1], idxs[2], idxs[3]);
    out.wt = vec4<u32>(wts[0], wts[1], wts[2], wts[3]);
    out.len = n;
    return out;
}

fn sample_layer_u8(x: i32, y: i32, w: i32, h: i32) -> vec4<u32> {
    if x < 0 || y < 0 || x >= w || y >= h {
        return vec4<u32>(0u);
    }
    let t = textureLoad(color_tex, vec2<i32>(x, y), 0);
    return vec4<u32>(
        u32(round(t.r * 255.0)),
        u32(round(t.g * 255.0)),
        u32(round(t.b * 255.0)),
        u32(round(t.a * 255.0)),
    );
}

fn segment_pixel_area(px: f32, py: f32, edge: vec4<f32>) -> f32 {
    let x0 = edge.x;
    let y0 = edge.y;
    let x1 = edge.z;
    let y1 = edge.w;
    var dir = 1.0;
    var xa = x0;
    var ya = y0;
    var xb = x1;
    var yb = y1;
    if y1 < y0 {
        dir = -1.0;
        xa = x1;
        ya = y1;
        xb = x0;
        yb = y0;
    }
    let py1 = py + 1.0;
    if yb <= py || ya >= py1 {
        return 0.0;
    }
    let cy0 = clamp(ya, py, py1);
    let cy1 = clamp(yb, py, py1);
    let dy = cy1 - cy0;
    if dy <= 0.0 {
        return 0.0;
    }
    let inv_slope = (xb - xa) / (yb - ya);
    let cx0 = xa + (cy0 - ya) * inv_slope;
    let cx1 = xa + (cy1 - ya) * inv_slope;
    let xmin = min(cx0, cx1);
    let xmax = max(cx0, cx1);
    let px1 = px + 1.0;

    if xmax <= px {
        return dir * dy;
    }
    if xmin >= px1 {
        return 0.0;
    }
    if xmin >= px && xmax <= px1 {
        return dir * dy * (px1 - 0.5 * (cx0 + cx1));
    }

    let dx = cx1 - cx0;
    var y_left = cy0;
    var y_right = cy1;
    if abs(dx) > 1e-8 {
        y_left = clamp(cy0 + (px - cx0) / dx * dy, cy0, cy1);
        y_right = clamp(cy0 + (px1 - cx0) / dx * dy, cy0, cy1);
    }
    let ya_cut = min(y_left, y_right);
    let yb_cut = max(y_left, y_right);
    let ys = array<f32, 4>(cy0, ya_cut, yb_cut, cy1);
    var area = 0.0;
    for (var i: u32 = 0u; i < 3u; i = i + 1u) {
        let h = ys[i + 1u] - ys[i];
        if h <= 0.0 {
            continue;
        }
        let ym = 0.5 * (ys[i] + ys[i + 1u]);
        let xm = xa + (ym - ya) * inv_slope;
        area = area + h * clamp(px1 - xm, 0.0, 1.0);
    }
    return dir * area;
}

@fragment
fn fs_main(v_in: VsOut) -> @location(0) vec4<f32> {
    let kind = v_in.flags.x;

    if kind == KIND_RECT {
        if v_in.color.a <= 0.0 {
            discard;
        }
        return v_in.color;
    }

    if kind == KIND_WU_LINE {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let steep = v_in.flags.y != 0u;
        let iu = select(p.x, p.y, steep);
        let iv = select(p.y, p.x, steep);
        let first = i32(v_in.extra.x);
        let last = i32(v_in.extra.y);
        if iu < first || iu > last {
            discard;
        }
        let v = v_in.extra.z + v_in.extra.w * f32(iu - first);
        let base_f = floor(v);
        let base = i32(base_f);
        let frac = v - base_f;
        let near = min(u32((1.0 - frac) * 256.0 + 0.5), 256u);
        var cov = 0u;
        if iv == base {
            cov = near;
        } else if iv == base + 1 {
            cov = 256u - near;
        }
        if cov == 0u {
            discard;
        }
        let alpha_u8 = (v_in.flags.z * cov + 128u) >> 8u;
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(v_in.color.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_RRECT {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let sx = i32(v_in.geom.x);
        let sy = i32(v_in.geom.y);
        let sw = u32(v_in.geom.z);
        let sh = u32(v_in.geom.w);
        let r_u = vec4<u32>(v_in.radii);
        let col = p.x - sx;
        let row = p.y - sy;
        let outer = rrect_coverage(sw, sh, r_u, col, row);
        let stroke_w = u32(v_in.extra.x);
        var cov = outer;
        if stroke_w > 0u && sw > 2u * stroke_w && sh > 2u * stroke_w {
            let iw = sw - 2u * stroke_w;
            let ih = sh - 2u * stroke_w;
            let ir = vec4<u32>(
                select(0u, r_u.x - stroke_w, r_u.x > stroke_w),
                select(0u, r_u.y - stroke_w, r_u.y > stroke_w),
                select(0u, r_u.z - stroke_w, r_u.z > stroke_w),
                select(0u, r_u.w - stroke_w, r_u.w > stroke_w),
            );
            let inner = rrect_coverage(iw, ih, ir, col - i32(stroke_w), row - i32(stroke_w));
            cov = select(0u, outer - inner, outer > inner);
        }
        if cov == 0u {
            discard;
        }
        let c = eval_paint(v_in.flags.y, v_in.flags.z, v_in.flags.w, v_in.color, v_in.pos.xy);
        let c_a = u32(round(c.a * 255.0));
        let alpha_u8 = (c_a * cov + 128u) >> 8u;
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(c.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_WIDE_LINE {
        let p = floor(v_in.pos.xy);
        let a = v_in.geom.xy;
        let b = v_in.geom.zw;
        let d = b - a;
        let len2 = dot(d, d);
        let rel = p - a;
        let t = select(0.0, clamp(dot(rel, d) / len2, 0.0, 1.0), len2 > 0.0);
        let e = rel - t * d;
        let d256 = i32(floor(length(e) * 256.0));
        let edge256 = i32((v_in.extra.x * 0.5 + 0.5) * 256.0);
        let cov = u32(clamp(edge256 - d256, 0, 256));
        if cov == 0u {
            discard;
        }
        let alpha_u8 = (v_in.flags.y * cov + 128u) >> 8u;
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(v_in.color.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_SHADOW {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let sx = i32(v_in.geom.x);
        let sy = i32(v_in.geom.y);
        let sw = u32(v_in.geom.z);
        let sh = u32(v_in.geom.w);
        let r_u = vec4<u32>(v_in.radii);
        // Skip pixels inside the unmoved caster (exact RoundRect::insets).
        let c_row = p.y - sy;
        if c_row >= 0 && u32(c_row) < sh {
            let row_u = u32(c_row);
            let down = sh - 1u - row_u;
            let li = max(corner_inset(r_u.x, row_u), corner_inset(r_u.w, down));
            let ri = max(corner_inset(r_u.y, row_u), corner_inset(r_u.z, down));
            if p.x >= sx + i32(li) && p.x < sx + i32(sw) - i32(ri) {
                discard;
            }
        }
        let left = sx + i32(v_in.extra.x);
        let top = sy + i32(v_in.extra.y);
        let spread = i32(v_in.extra.z);
        let west = 2 * p.x < 2 * left + i32(sw) - 1;
        let north = 2 * p.y < 2 * top + i32(sh) - 1;
        var rad = 0u;
        if north && west {
            rad = r_u.x;
        } else if north && !west {
            rad = r_u.y;
        } else if !north && !west {
            rad = r_u.z;
        } else {
            rad = r_u.w;
        }
        let r_i = i32(rad);
        let reach = 96 + r_i;
        let dx = clamp(max(left + r_i - p.x, p.x - (left + i32(sw) - 1 - r_i)), 0, reach);
        let dy = clamp(max(top + r_i - p.y, p.y - (top + i32(sh) - 1 - r_i)), 0, reach);
        let length16 = i32(floor(sqrt(256.0 * f32(dx * dx + dy * dy))));
        let d16 = max(length16 - 16 * r_i, 0);
        let span = spread * 16;
        if d16 >= span {
            discard;
        }
        let rem = u32(span - d16);
        let span_u = u32(span);
        let alpha_u8 = (v_in.flags.y * rem * rem) / (span_u * span_u);
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(v_in.color.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_RESTORE_CLIP {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let sx = i32(v_in.geom.x);
        let sy = i32(v_in.geom.y);
        let sw = u32(v_in.geom.z);
        let sh = u32(v_in.geom.w);
        let r_u = vec4<u32>(v_in.radii);
        let cov = rrect_coverage(sw, sh, r_u, p.x - sx, p.y - sy);
        let local = vec2<i32>(p.x - i32(v_in.extra.x), p.y - i32(v_in.extra.y));
        let now = textureLoad(mask_tex, local, 0);
        if cov >= 256u {
            return now;
        }
        let saved = textureLoad(color_tex, local, 0);
        return saved + (now - saved) * (f32(cov) / 256.0);
    }

    if kind == KIND_RESTORE_OPACITY {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let local = vec2<i32>(p.x - i32(v_in.geom.x), p.y - i32(v_in.geom.y));
        let now = textureLoad(mask_tex, local, 0);
        let saved = textureLoad(color_tex, local, 0);
        let factor = 1.0 - v_in.extra.x;
        return saved + (now - saved) * factor;
    }

    if kind == KIND_GLYPH {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let uv = vec2<i32>(p.x - i32(v_in.geom.x) + i32(v_in.geom.z), p.y - i32(v_in.geom.y) + i32(v_in.geom.w));
        let cov_f = textureLoad(mask_tex, uv, 0).r;
        let cov_u8 = u32(round(cov_f * 255.0));
        let alpha_u8 = (v_in.flags.y * cov_u8 + 127u) / 255u;
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(v_in.color.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_COLOR_GLYPH {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let uv = vec2<i32>(p.x - i32(v_in.geom.x) + i32(v_in.geom.z), p.y - i32(v_in.geom.y) + i32(v_in.geom.w));
        let tex = textureLoad(color_tex, uv, 0);
        let a_u8 = u32(round(tex.a * 255.0));
        let alpha_u8 = (a_u8 * v_in.flags.y + 127u) / 255u;
        if alpha_u8 == 0u || a_u8 == 0u {
            discard;
        }
        let r_u8 = min((u32(round(tex.r * 255.0)) * 255u + a_u8 / 2u) / a_u8, 255u);
        let g_u8 = min((u32(round(tex.g * 255.0)) * 255u + a_u8 / 2u) / a_u8, 255u);
        let b_u8 = min((u32(round(tex.b * 255.0)) * 255u + a_u8 / 2u) / a_u8, 255u);
        return vec4<f32>(f32(r_u8) / 255.0, f32(g_u8) / 255.0, f32(b_u8) / 255.0, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_BITMAP {
        let p = vec2<i32>(floor(v_in.pos.xy));
        let dx = u32(max(p.x - i32(v_in.geom.x), 0));
        let dy = u32(max(p.y - i32(v_in.geom.y), 0));
        let dst_w = u32(v_in.geom.z);
        let dst_h = u32(v_in.geom.w);
        let src_w = v_in.flags.y;
        let src_h = v_in.flags.z;
        if src_w == dst_w && src_h == dst_h {
            let tex = textureLoad(color_tex, vec2<i32>(i32(dx), i32(dy)), 0);
            if tex.a <= 0.0 {
                discard;
            }
            return tex;
        }
        let cols = axis_taps(dx, src_w, dst_w);
        let rows = axis_taps(dy, src_h, dst_h);
        var acc_r = 0u;
        var acc_g = 0u;
        var acc_b = 0u;
        var acc_a = 0u;
        let c_idx = array<u32, 4>(cols.idx.x, cols.idx.y, cols.idx.z, cols.idx.w);
        let c_wt = array<u32, 4>(cols.wt.x, cols.wt.y, cols.wt.z, cols.wt.w);
        let r_idx = array<u32, 4>(rows.idx.x, rows.idx.y, rows.idx.z, rows.idx.w);
        let r_wt = array<u32, 4>(rows.wt.x, rows.wt.y, rows.wt.z, rows.wt.w);
        for (var ry: u32 = 0u; ry < rows.len; ry = ry + 1u) {
            let sy = i32(r_idx[ry]);
            let wy = r_wt[ry];
            for (var rx: u32 = 0u; rx < cols.len; rx = rx + 1u) {
                let sx = i32(c_idx[rx]);
                let wx = c_wt[rx];
                let tex = textureLoad(color_tex, vec2<i32>(sx, sy), 0);
                let sa = u32(round(tex.a * 255.0));
                let w = wx * wy * sa;
                acc_r = acc_r + u32(round(tex.r * 255.0)) * w;
                acc_g = acc_g + u32(round(tex.g * 255.0)) * w;
                acc_b = acc_b + u32(round(tex.b * 255.0)) * w;
                acc_a = acc_a + w;
            }
        }
        if acc_a == 0u {
            discard;
        }
        let r_u8 = (acc_r + acc_a / 2u) / acc_a;
        let g_u8 = (acc_g + acc_a / 2u) / acc_a;
        let b_u8 = (acc_b + acc_a / 2u) / acc_a;
        let a_u8 = (acc_a + 32768u) >> 16u;
        if a_u8 == 0u {
            discard;
        }
        return vec4<f32>(f32(r_u8) / 255.0, f32(g_u8) / 255.0, f32(b_u8) / 255.0, f32(a_u8) / 255.0);
    }

    if kind == KIND_LAYER_COMPOSITE {
        let d0 = data_load(v_in.flags.y);
        let d1 = data_load(v_in.flags.y + 1u);
        let px_c = v_in.pos.xy;
        let lx = d0.x * px_c.x + d0.z * px_c.y + d1.x;
        let ly = d0.y * px_c.x + d0.w * px_c.y + d1.y;
        let scale = v_in.geom.z;
        let u = (lx - d1.z) * scale - 0.5;
        let v = (ly - d1.w) * scale - 0.5;
        let lw = i32(v_in.flags.z);
        let lh = i32(v_in.flags.w);
        if !(u > -1.0 && v > -1.0 && u < f32(lw) && v < f32(lh)) {
            discard;
        }
        let x0 = i32(floor(u));
        let y0 = i32(floor(v));
        let fx = u32((u - f32(x0)) * 256.0);
        let fy = u32((v - f32(y0)) * 256.0);
        let fade = u32(clamp(v_in.geom.w, 0.0, 1.0) * 256.0);

        let a = sample_layer_u8(x0, y0, lw, lh);
        let b = sample_layer_u8(x0 + 1, y0, lw, lh);
        let c = sample_layer_u8(x0, y0 + 1, lw, lh);
        let d = sample_layer_u8(x0 + 1, y0 + 1, lw, lh);

        let top = a * (256u - fx) + b * fx;
        let bot = c * (256u - fx) + d * fx;
        let px = (((top * (256u - fy) + bot * fy) >> vec4<u32>(16u)) * fade) >> vec4<u32>(8u);
        if px.a == 0u {
            discard;
        }
        let pa = min(px.a, 255u);
        let r_u8 = min((px.r * 255u + pa / 2u) / pa, 255u);
        let g_u8 = min((px.g * 255u + pa / 2u) / pa, 255u);
        let b_u8 = min((px.b * 255u + pa / 2u) / pa, 255u);
        return vec4<f32>(f32(r_u8) / 255.0, f32(g_u8) / 255.0, f32(b_u8) / 255.0, f32(pa) / 255.0);
    }

    if kind == KIND_PATH_BAND {
        let p = floor(v_in.pos.xy);
        let seg_offset = v_in.flags.z;
        let seg_count = v_in.flags.w;
        var winding = 0.0;
        for (var i: u32 = 0u; i < seg_count; i = i + 1u) {
            let edge = data_load(seg_offset + i);
            winding = winding + segment_pixel_area(p.x, p.y, edge);
        }
        let packed = v_in.flags.y;
        let even_odd = ((packed >> 2u) & 1u) != 0u;
        let a_w = abs(winding);
        var cov_f = min(a_w, 1.0);
        if even_odd {
            let m = a_w - 2.0 * floor(a_w * 0.5);
            cov_f = select(m, 2.0 - m, m > 1.0);
        }
        let cov = u32(cov_f * 256.0 + 0.5);
        if cov == 0u {
            discard;
        }
        let paint_mode = packed & 3u;
        let stop_count = (packed >> 3u) & 255u;
        let paint_off = u32(round(v_in.geom.x)) | (u32(round(v_in.geom.y)) << 16u);
        let c = eval_paint(paint_mode, paint_off, stop_count, v_in.color, v_in.pos.xy);
        let c_a = u32(round(c.a * 255.0));
        let alpha_u8 = min((c_a * cov + 128u) >> 8u, 255u);
        if alpha_u8 == 0u {
            discard;
        }
        return vec4<f32>(c.rgb, f32(alpha_u8) / 255.0);
    }

    if kind == KIND_SPRITE {
        let tx = clamp(v_in.geom.x, 0.0, 1.0);
        let ty = clamp(v_in.geom.y, 0.0, 1.0);
        let sx = v_in.radii.z;
        let sy = v_in.radii.w;
        let sw = v_in.extra.x;
        let sh = v_in.extra.y;
        let bw = i32(v_in.flags.y);
        let bh = i32(v_in.flags.z);
        let min_x = clamp(i32(floor(sx)), 0, bw - 1);
        let min_y = clamp(i32(floor(sy)), 0, bh - 1);
        let max_x = clamp(i32(ceil(sx + sw)) - 1, min_x, bw - 1);
        let max_y = clamp(i32(ceil(sy + sh)) - 1, min_y, bh - 1);
        let u = sx + tx * sw - 0.5;
        let v = sy + ty * sh - 0.5;
        let x0 = i32(floor(u));
        let y0 = i32(floor(v));
        let fx = u32(clamp(u - f32(x0), 0.0, 1.0) * 256.0 + 0.5);
        let fy = u32(clamp(v - f32(y0), 0.0, 1.0) * 256.0 + 0.5);
        let ix0 = clamp(x0, min_x, max_x);
        let ix1 = clamp(x0 + 1, min_x, max_x);
        let iy0 = clamp(y0, min_y, max_y);
        let iy1 = clamp(y0 + 1, min_y, max_y);
        let a = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix0, iy0), 0) * 255.0));
        let b = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix1, iy0), 0) * 255.0));
        let c = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix0, iy1), 0) * 255.0));
        let d = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix1, iy1), 0) * 255.0));
        let top = a * (256u - fx) + b * fx;
        let bot = c * (256u - fx) + d * fx;
        let tex_u8 = min((top * (256u - fy) + bot * fy + vec4<u32>(32768u)) >> vec4<u32>(16u), vec4<u32>(255u));
        let tint_u8 = vec4<u32>(round(v_in.color * 255.0));
        let out_u8 = (tex_u8 * tint_u8 + vec4<u32>(127u)) / vec4<u32>(255u);
        if out_u8.a == 0u {
            discard;
        }
        return vec4<f32>(out_u8) / 255.0;
    }

    discard;
}
