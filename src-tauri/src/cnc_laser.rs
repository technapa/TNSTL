use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use image::codecs::png::PngEncoder;
use image::{ColorType, GenericImageView, ImageEncoder, ImageReader, Rgba, RgbaImage};
use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::mesh::MeshStats;

const POSTER_SIZE: u32 = 320;
const SS: u32 = 2;
const CANVAS_SIZE: u32 = POSTER_SIZE * SS; // 640x640 supersampled

// ---------------------------------------------------------------------------
// Format Classification & Helpers
// ---------------------------------------------------------------------------

pub fn asset_family(ext: &str) -> &'static str {
    match ext {
        "stl" | "3mf" => "3d",
        "svg" | "dxf" | "dxg" | "cdr" | "ai" | "eps" => "vector",
        "lbrn" | "lbrn2" | "xcs" | "gcode" | "nc" | "tap" | "cnc" => "cnc",
        "pdf" => "doc",
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => "image",
        _ => "",
    }
}

pub fn is_supported_non_image_ext(ext: &str) -> bool {
    matches!(
        ext,
        "stl"
            | "3mf"
            | "svg"
            | "dxf"
            | "dxg"
            | "cdr"
            | "ai"
            | "eps"
            | "pdf"
            | "lbrn"
            | "lbrn2"
            | "xcs"
            | "gcode"
            | "nc"
            | "tap"
            | "cnc"
    )
}

pub fn is_supported_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "bmp")
}

pub fn is_supported_any_ext(ext: &str) -> bool {
    is_supported_non_image_ext(ext) || is_supported_image_ext(ext)
}

pub fn is_tiny_corrupted(ext: &str, size_bytes: u64) -> bool {
    if ext == "stl" {
        size_bytes < 84
    } else {
        size_bytes == 0
    }
}

pub fn raw_mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "dxf" | "dxg" | "gcode" | "nc" | "tap" | "cnc" | "lbrn" | "lbrn2" | "xcs" => {
            "text/plain; charset=utf-8"
        }
        _ => "application/octet-stream",
    }
}

pub fn inspect_image_stats(path: &Path, ext: &str) -> Option<MeshStats> {
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    let detail = match ext {
        "png" => "Image PNG",
        "jpg" | "jpeg" => "Image JPEG",
        "webp" => "Image WebP",
        "bmp" => "Image BMP",
        _ => "Image Gravure",
    };
    Some(MeshStats {
        format_detail: detail.to_string(),
        triangle_count: w,
        vertex_count: h,
        dims_mm: [
            (w as f32) * 25.4 / 300.0,
            (h as f32) * 25.4 / 300.0,
            0.0,
        ],
        volume_cm3: 0.0,
        object_count: 1,
        has_embedded_thumb: true,
        has_colors: true,
    })
}

// ---------------------------------------------------------------------------
// Pure-Rust Base64 Decoder (for LightBurn <Thumbnail>, XCS, Illustrator XMP)
// ---------------------------------------------------------------------------

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val: u8 = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => {
                // XMP thumbnails sometimes encode newlines as &#xA;
                continue;
            }
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// 2D Stroke Representation, Bounds, Rasterizer & Interactive SVG Exporter
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Stroke2D {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
    pub layer_idx: u8,
    pub is_rapid: bool,
}

const LAYER_PALETTE: [[u8; 3]; 6] = [
    [15, 98, 254],  // #0f62fe - TNBuilder Cobalt Blue
    [234, 103, 12], // #ea670c - TechNapa Industrial Orange
    [25, 128, 56],  // #198038 - Precision Green
    [28, 36, 48],   // #1c2430 - Graphite Ink
    [0, 93, 93],    // #005d5d - Deep Teal
    [159, 24, 83],  // #9f1853 - Dark Crimson
];

const LAYER_HEX: [&str; 6] = [
    "#0f62fe",
    "#ea670c",
    "#198038",
    "#1c2430",
    "#005d5d",
    "#9f1853",
];

fn compute_strokes_metrics(strokes: &[Stroke2D]) -> (Option<[f32; 4]>, f32, usize) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut has_non_rapid = false;

    for s in strokes {
        if s.is_rapid {
            continue;
        }
        for p in &s.points {
            if p[0].is_finite() && p[1].is_finite() {
                min_x = min_x.min(p[0]);
                min_y = min_y.min(p[1]);
                max_x = max_x.max(p[0]);
                max_y = max_y.max(p[1]);
                has_non_rapid = true;
            }
        }
    }

    if !has_non_rapid {
        for s in strokes {
            for p in &s.points {
                if p[0].is_finite() && p[1].is_finite() {
                    min_x = min_x.min(p[0]);
                    min_y = min_y.min(p[1]);
                    max_x = max_x.max(p[0]);
                    max_y = max_y.max(p[1]);
                }
            }
        }
    }

    let mut cut_len = 0.0f32;
    let mut seg_count = 0usize;
    for s in strokes {
        if s.points.len() < 2 {
            continue;
        }
        for w in s.points.windows(2) {
            let dx = w[1][0] - w[0][0];
            let dy = w[1][1] - w[0][1];
            let d = (dx * dx + dy * dy).sqrt();
            if d.is_finite() {
                seg_count += 1;
                if !s.is_rapid {
                    cut_len += d;
                }
            }
        }
        if s.closed && s.points.len() > 2 {
            let first = s.points[0];
            let last = s.points[s.points.len() - 1];
            let dx = first[0] - last[0];
            let dy = first[1] - last[1];
            let d = (dx * dx + dy * dy).sqrt();
            if d.is_finite() {
                seg_count += 1;
                if !s.is_rapid {
                    cut_len += d;
                }
            }
        }
    }

    let bounds = if min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()
    {
        Some([min_x, min_y, max_x, max_y])
    } else {
        None
    };

    (bounds, cut_len, seg_count)
}

fn encode_rgba_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(24 * 1024);
    let enc = PngEncoder::new(&mut out);
    enc.write_image(img.as_raw(), img.width(), img.height(), ColorType::Rgba8.into())
        .map_err(|e| format!("Encodage PNG impossible: {}", e))?;
    Ok(out)
}

fn blend_px(buf: &mut [u8], w: u32, h: u32, x: i32, y: i32, rgb: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || alpha <= 0.001 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    let idx = ((y as u32 * w + x as u32) * 4) as usize;
    buf[idx] = (buf[idx] as f32 * inv + rgb[0] as f32 * a).round() as u8;
    buf[idx + 1] = (buf[idx + 1] as f32 * inv + rgb[1] as f32 * a).round() as u8;
    buf[idx + 2] = (buf[idx + 2] as f32 * inv + rgb[2] as f32 * a).round() as u8;
    buf[idx + 3] = 255;
}

fn fill_rect(buf: &mut [u8], w: u32, h: u32, x0: i32, y0: i32, x1: i32, y1: i32, rgb: [u8; 3], alpha: f32) {
    let sx = x0.max(0);
    let sy = y0.max(0);
    let ex = x1.min(w as i32);
    let ey = y1.min(h as i32);
    for y in sy..ey {
        for x in sx..ex {
            blend_px(buf, w, h, x, y, rgb, alpha);
        }
    }
}

fn draw_capsule_segment(
    buf: &mut [u8],
    w: u32,
    h: u32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    radius: f32,
    rgb: [u8; 3],
    opacity: f32,
) {
    if !ax.is_finite() || !ay.is_finite() || !bx.is_finite() || !by.is_finite() {
        return;
    }
    let pad = radius + 1.2;
    let min_x = (ax.min(bx) - pad).floor() as i32;
    let max_x = (ax.max(bx) + pad).ceil() as i32;
    let min_y = (ay.min(by) - pad).floor() as i32;
    let max_y = (ay.max(by) + pad).ceil() as i32;
    if max_x < 0 || max_y < 0 || min_x >= w as i32 || min_y >= h as i32 {
        return;
    }

    let sx = min_x.max(0);
    let ex = max_x.min(w as i32 - 1);
    let sy = min_y.max(0);
    let ey = max_y.min(h as i32 - 1);

    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = vx * vx + vy * vy;

    for py in sy..=ey {
        let fy = py as f32 + 0.5;
        for px in sx..=ex {
            let fx = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((fx - ax) * vx + (fy - ay) * vy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = ax + t * vx;
            let cy = ay + t * vy;
            let dist = ((fx - cx) * (fx - cx) + (fy - cy) * (fy - cy)).sqrt();
            let cov = (radius + 0.55 - dist).clamp(0.0, 1.0);
            if cov > 0.01 {
                blend_px(buf, w, h, px, py, rgb, cov * opacity);
            }
        }
    }
}

fn downsample_2x(hi: &[u8]) -> RgbaImage {
    let mut out = RgbaImage::new(POSTER_SIZE, POSTER_SIZE);
    for y in 0..POSTER_SIZE {
        for x in 0..POSTER_SIZE {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            for dy in 0..SS {
                for dx in 0..SS {
                    let idx = (((y * SS + dy) * CANVAS_SIZE + (x * SS + dx)) * 4) as usize;
                    r += hi[idx] as u32;
                    g += hi[idx + 1] as u32;
                    b += hi[idx + 2] as u32;
                }
            }
            out.put_pixel(
                x,
                y,
                Rgba([(r / 4) as u8, (g / 4) as u8, (b / 4) as u8, 255]),
            );
        }
    }
    out
}

fn init_blueprint_canvas() -> Vec<u8> {
    let mut buf = vec![255u8; (CANVAS_SIZE * CANVAS_SIZE * 4) as usize];
    // Subtle vertical studio gradient (#f8fafd -> #eef3f9)
    for y in 0..CANVAS_SIZE {
        let t = y as f32 / (CANVAS_SIZE - 1) as f32;
        let r = (248.0 * (1.0 - t) + 238.0 * t).round() as u8;
        let g = (250.0 * (1.0 - t) + 243.0 * t).round() as u8;
        let b = (253.0 * (1.0 - t) + 249.0 * t).round() as u8;
        for x in 0..CANVAS_SIZE {
            let idx = ((y * CANVAS_SIZE + x) * 4) as usize;
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
            buf[idx + 3] = 255;
        }
    }

    // Technical grid every 64px in 2x space (= 32px in 1x)
    let grid_rgb = [223, 231, 241];
    let step = 64i32;
    let margin = 28i32;
    let end = CANVAS_SIZE as i32 - margin;
    let mut g = margin + step;
    while g < end {
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, g, margin, g + 2, end, grid_rgb, 0.7);
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, margin, g, end, g + 2, grid_rgb, 0.7);
        g += step;
    }

    // Outer technical frame
    let border_rgb = [201, 213, 228];
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, margin, margin, end, margin + 2, border_rgb, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, margin, end - 2, end, end, border_rgb, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, margin, margin, margin + 2, end, border_rgb, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, end - 2, margin, end, end, border_rgb, 1.0);

    // Corner registration ticks
    let tick_rgb = [148, 165, 186];
    let tl = 18i32;
    for &(cx, cy, dx, dy) in &[
        (margin, margin, 1, 1),
        (end, margin, -1, 1),
        (margin, end, 1, -1),
        (end, end, -1, -1),
    ] {
        let x0 = cx.min(cx + dx * tl);
        let x1 = cx.max(cx + dx * tl);
        let y0 = cy.min(cy + dy * tl);
        let y1 = cy.max(cy + dy * tl);
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, x0, cy - 1, x1, cy + 2, tick_rgb, 1.0);
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, cx - 1, y0, cx + 2, y1, tick_rgb, 1.0);
    }

    buf
}

// 5x7 crisp bitmap font for technical posters (A-Z, 0-9, ., x, /, -, space)
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        _ => [0; 7],
    }
}

fn draw_text_centered(buf: &mut [u8], text: &str, center_x: i32, top_y: i32, scale: i32, rgb: [u8; 3]) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let char_adv = 6 * scale;
    let total_w = (chars.len() as i32) * char_adv - scale;
    let mut cx = center_x - total_w / 2;
    for ch in chars {
        let rows = glyph_5x7(ch);
        for (ry, row_bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (row_bits & (1 << (4 - rx))) != 0 {
                    let px = cx + (rx as i32) * scale;
                    let py = top_y + (ry as i32) * scale;
                    fill_rect(
                        buf,
                        CANVAS_SIZE,
                        CANVAS_SIZE,
                        px,
                        py,
                        px + scale,
                        py + scale,
                        rgb,
                        1.0,
                    );
                }
            }
        }
        cx += char_adv;
    }
}

pub fn render_strokes_poster_png(
    strokes: &[Stroke2D],
    y_up: bool,
    fallback_badge: &str,
    dim_label: Option<&str>,
) -> Result<Vec<u8>, String> {
    let (bounds_opt, _, _) = compute_strokes_metrics(strokes);
    let Some([min_x, min_y, max_x, max_y]) = bounds_opt else {
        return render_technical_sheet_poster_png(fallback_badge, "AUCUN TRACE", [0.0, 0.0], 1);
    };

    let mut buf = init_blueprint_canvas();

    let span_x = (max_x - min_x).abs().max(1e-3);
    let span_y = (max_y - min_y).abs().max(1e-3);
    let pad = 68.0f32;
    let bottom_extra = if dim_label.is_some() { 26.0 } else { 0.0 };
    let avail_w = CANVAS_SIZE as f32 - pad * 2.0;
    let avail_h = CANVAS_SIZE as f32 - pad * 2.0 - bottom_extra;
    let scale = (avail_w / span_x).min(avail_h / span_y);

    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);
    let screen_cx = CANVAS_SIZE as f32 * 0.5;
    let screen_cy = (CANVAS_SIZE as f32 - bottom_extra) * 0.5;

    let map_pt = |p: [f32; 2]| -> [f32; 2] {
        let sx = screen_cx + (p[0] - cx) * scale;
        let sy = if y_up {
            screen_cy - (p[1] - cy) * scale
        } else {
            screen_cy + (p[1] - cy) * scale
        };
        [sx, sy]
    };

    // Count segments to adapt stroke density decimation for huge CNC files
    let total_pts: usize = strokes.iter().map(|s| s.points.len()).sum();
    let step = if total_pts > 90_000 {
        (total_pts / 45_000).max(1)
    } else {
        1
    };

    // Pass 1: Rapid moves (muted dashed-style thin slate lines)
    for s in strokes.iter().filter(|s| s.is_rapid) {
        if s.points.len() < 2 {
            continue;
        }
        let mut i = 0;
        while i + 1 < s.points.len() {
            let next = (i + step).min(s.points.len() - 1);
            let a = map_pt(s.points[i]);
            let b = map_pt(s.points[next]);
            draw_capsule_segment(
                &mut buf,
                CANVAS_SIZE,
                CANVAS_SIZE,
                a[0],
                a[1],
                b[0],
                b[1],
                0.95,
                [172, 186, 204],
                0.55,
            );
            i = next;
        }
    }

    // Pass 2: Cut / Vector strokes
    let stroke_radius = if total_pts > 25_000 { 1.25 } else { 1.75 };
    for s in strokes.iter().filter(|s| !s.is_rapid) {
        if s.points.len() < 2 {
            continue;
        }
        let rgb = LAYER_PALETTE[(s.layer_idx as usize) % LAYER_PALETTE.len()];
        let mut i = 0;
        while i + 1 < s.points.len() {
            let next = (i + step).min(s.points.len() - 1);
            let a = map_pt(s.points[i]);
            let b = map_pt(s.points[next]);
            draw_capsule_segment(
                &mut buf,
                CANVAS_SIZE,
                CANVAS_SIZE,
                a[0],
                a[1],
                b[0],
                b[1],
                stroke_radius,
                rgb,
                0.96,
            );
            i = next;
        }
        if s.closed && s.points.len() > 2 {
            let a = map_pt(s.points[s.points.len() - 1]);
            let b = map_pt(s.points[0]);
            draw_capsule_segment(
                &mut buf,
                CANVAS_SIZE,
                CANVAS_SIZE,
                a[0],
                a[1],
                b[0],
                b[1],
                stroke_radius,
                rgb,
                0.96,
            );
        }
    }

    if let Some(lbl) = dim_label {
        draw_text_centered(&mut buf, lbl, (CANVAS_SIZE / 2) as i32, (CANVAS_SIZE - 54) as i32, 3, [92, 104, 120]);
    }

    let img = downsample_2x(&buf);
    encode_rgba_png(&img)
}

pub fn render_technical_sheet_poster_png(
    badge: &str,
    subtitle: &str,
    dims_mm: [f32; 2],
    pages: u32,
) -> Result<Vec<u8>, String> {
    let mut buf = init_blueprint_canvas();

    // Determine paper/sheet aspect ratio
    let (ar_w, ar_h) = if dims_mm[0] > 1.0 && dims_mm[1] > 1.0 {
        let r = (dims_mm[0] / dims_mm[1]).clamp(0.45, 2.1);
        if r >= 1.0 {
            (1.0, 1.0 / r)
        } else {
            (r, 1.0)
        }
    } else {
        (0.76, 1.0)
    };

    let max_box = 350.0f32;
    let sw = (max_box * ar_w).round() as i32;
    let sh = (max_box * ar_h).round() as i32;
    let sx0 = (CANVAS_SIZE as i32 - sw) / 2;
    let sy0 = (CANVAS_SIZE as i32 - sh) / 2 - 18;
    let sx1 = sx0 + sw;
    let sy1 = sy0 + sh;

    // Subtle drop shadow + white sheet + crisp border
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0 + 8, sy0 + 10, sx1 + 8, sy1 + 10, [196, 208, 224], 0.55);
    if pages > 1 {
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0 + 12, sy0 - 10, sx1 + 12, sy1 - 10, [255, 255, 255], 0.92);
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0 + 12, sy0 - 10, sx1 + 12, sy0 - 8, [184, 196, 212], 1.0);
        fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx1 + 10, sy0 - 10, sx1 + 12, sy1 - 10, [184, 196, 212], 1.0);
    }
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0, sy0, sx1, sy1, [255, 255, 255], 1.0);
    let sheet_border = [176, 190, 208];
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0, sy0, sx1, sy0 + 3, sheet_border, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0, sy1 - 3, sx1, sy1, sheet_border, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0, sy0, sx0 + 3, sy1, sheet_border, 1.0);
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx1 - 3, sy0, sx1, sy1, sheet_border, 1.0);

    // Accent header bar inside sheet
    let accent = match badge {
        "PDF" => [218, 30, 40],       // Sober document crimson (#da1e28)
        "CDR" => [25, 128, 56],       // Corel green (#198038)
        "AI" | "EPS" => [234, 103, 12], // Vector orange (#ea670c)
        "LBRN2" | "LBRN" | "XCS" => [234, 103, 12],
        _ => [15, 98, 254],           // TNBuilder blue (#0f62fe)
    };
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, sx0 + 3, sy0 + 3, sx1 - 3, sy0 + 18, accent, 1.0);

    // Subtle vector technical illustration inside sheet (bezier crosshair + circle + crop marks)
    let mid_x = (sx0 + sx1) as f32 * 0.5;
    let mid_y = (sy0 + sy1) as f32 * 0.5 - 12.0;
    let r = (sw.min(sh) as f32 * 0.22).max(28.0);
    let segs = 36;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        draw_capsule_segment(
            &mut buf,
            CANVAS_SIZE,
            CANVAS_SIZE,
            mid_x + r * a0.cos(),
            mid_y + r * a0.sin(),
            mid_x + r * a1.cos(),
            mid_y + r * a1.sin(),
            1.4,
            [205, 216, 230],
            1.0,
        );
    }
    draw_capsule_segment(&mut buf, CANVAS_SIZE, CANVAS_SIZE, mid_x - r * 1.35, mid_y, mid_x + r * 1.35, mid_y, 1.2, [216, 224, 236], 1.0);
    draw_capsule_segment(&mut buf, CANVAS_SIZE, CANVAS_SIZE, mid_x, mid_y - r * 1.35, mid_x, mid_y + r * 1.35, 1.2, [216, 224, 236], 1.0);

    // Format badge pill centered
    let pill_w = ((badge.len() as i32) * 30 + 42).max(116);
    let pill_h = 52;
    let px0 = (CANVAS_SIZE as i32 - pill_w) / 2;
    let py0 = mid_y as i32 - pill_h / 2;
    fill_rect(&mut buf, CANVAS_SIZE, CANVAS_SIZE, px0, py0, px0 + pill_w, py0 + pill_h, accent, 1.0);
    draw_text_centered(&mut buf, badge, (CANVAS_SIZE / 2) as i32, py0 + 12, 4, [255, 255, 255]);

    // Subtitle inside bottom of sheet
    if !subtitle.is_empty() {
        draw_text_centered(&mut buf, subtitle, (CANVAS_SIZE / 2) as i32, sy1 - 40, 3, [92, 104, 120]);
    }

    // Bottom footer dimension / page info
    let footer = if dims_mm[0] > 0.5 && dims_mm[1] > 0.5 {
        if pages > 1 {
            format!("{:.0} X {:.0} MM  -  {} P", dims_mm[0], dims_mm[1], pages)
        } else {
            format!("{:.0} X {:.0} MM", dims_mm[0], dims_mm[1])
        }
    } else if pages > 1 {
        format!("{} PAGES", pages)
    } else {
        String::new()
    };
    if !footer.is_empty() {
        draw_text_centered(&mut buf, &footer, (CANVAS_SIZE / 2) as i32, (CANVAS_SIZE - 56) as i32, 3, [92, 104, 120]);
    }

    let img = downsample_2x(&buf);
    encode_rgba_png(&img)
}

fn frame_bitmap_into_poster_png(decoded: image::DynamicImage) -> Result<Vec<u8>, String> {
    let (src_w, src_h) = decoded.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err("Dimensions d'aperçu nulles.".to_string());
    }
    let pad = 16u32;
    let avail = POSTER_SIZE - pad * 2;
    let resized = decoded.thumbnail(avail, avail).to_rgba8();
    let (rw, rh) = resized.dimensions();

    // Clean studio card canvas (#f5f7fb with white inner mat for transparent previews)
    let mut out = RgbaImage::from_pixel(POSTER_SIZE, POSTER_SIZE, Rgba([244, 247, 251, 255]));
    let ox = (POSTER_SIZE.saturating_sub(rw)) / 2;
    let oy = (POSTER_SIZE.saturating_sub(rh)) / 2;

    // White paper mat behind preview area
    for y in oy.saturating_sub(4)..(oy + rh + 4).min(POSTER_SIZE) {
        for x in ox.saturating_sub(4)..(ox + rw + 4).min(POSTER_SIZE) {
            out.put_pixel(x, y, Rgba([255, 255, 255, 255]));
        }
    }

    for y in 0..rh {
        for x in 0..rw {
            let p = resized.get_pixel(x, y);
            let a = p[3] as f32 / 255.0;
            let r = (255.0 * (1.0 - a) + p[0] as f32 * a).round() as u8;
            let g = (255.0 * (1.0 - a) + p[1] as f32 * a).round() as u8;
            let b = (255.0 * (1.0 - a) + p[2] as f32 * a).round() as u8;
            out.put_pixel(ox + x, oy + y, Rgba([r, g, b, 255]));
        }
    }

    encode_rgba_png(&out)
}

pub fn strokes_to_interactive_svg(strokes: &[Stroke2D], y_up: bool) -> String {
    let (bounds_opt, _, _) = compute_strokes_metrics(strokes);
    let Some([min_x, min_y, max_x, max_y]) = bounds_opt else {
        return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><rect width="200" height="200" fill="#f6f8fb"/></svg>"##.to_string();
    };

    let span_x = (max_x - min_x).abs().max(1.0);
    let span_y = (max_y - min_y).abs().max(1.0);
    let max_span = span_x.max(span_y);
    let pad = max_span * 0.06;
    let vb_w = span_x + pad * 2.0;
    let vb_h = span_y + pad * 2.0;
    let stroke_w = (max_span * 0.0028).max(0.08);
    let rapid_w = stroke_w * 0.65;

    let map_x = |x: f32| -> f32 { (x - min_x) + pad };
    let map_y = |y: f32| -> f32 {
        if y_up {
            (max_y - y) + pad
        } else {
            (y - min_y) + pad
        }
    };

    let total_pts: usize = strokes.iter().map(|s| s.points.len()).sum();
    let step = if total_pts > 70_000 {
        (total_pts / 35_000).max(1)
    } else {
        1
    };

    let mut layer_paths: [String; 6] = Default::default();
    let mut rapid_path = String::new();

    for s in strokes {
        if s.points.len() < 2 {
            continue;
        }
        let target = if s.is_rapid {
            &mut rapid_path
        } else {
            &mut layer_paths[(s.layer_idx as usize) % 6]
        };

        let p0 = s.points[0];
        use std::fmt::Write;
        let _ = write!(target, "M{:.3} {:.3}", map_x(p0[0]), map_y(p0[1]));
        let mut i = step;
        while i < s.points.len() {
            let p = s.points[i];
            let _ = write!(target, "L{:.3} {:.3}", map_x(p[0]), map_y(p[1]));
            i += step;
        }
        let last_idx = s.points.len() - 1;
        if (last_idx % step) != 0 {
            let p = s.points[last_idx];
            let _ = write!(target, "L{:.3} {:.3}", map_x(p[0]), map_y(p[1]));
        }
        if s.closed {
            target.push('Z');
        }
    }

    let mut svg = String::with_capacity(rapid_path.len() + layer_paths.iter().map(|p| p.len()).sum::<usize>() + 512);
    use std::fmt::Write;
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {:.3} {:.3}" width="100%" height="100%" stroke-linecap="round" stroke-linejoin="round" fill="none">"#,
        vb_w, vb_h
    );

    // Subtle origin/workpiece bounding rectangle
    let _ = write!(
        svg,
        r##"<rect x="{:.3}" y="{:.3}" width="{:.3}" height="{:.3}" stroke="#cfd9e6" stroke-width="{:.4}" stroke-dasharray="{:.3} {:.3}"/>"##,
        pad,
        pad,
        span_x,
        span_y,
        rapid_w * 0.8,
        stroke_w * 4.0,
        stroke_w * 3.0
    );

    if !rapid_path.is_empty() {
        let _ = write!(
            svg,
            r##"<path d="{}" stroke="#9fb0c6" stroke-width="{:.4}" stroke-opacity="0.55" stroke-dasharray="{:.3} {:.3}"/>"##,
            rapid_path,
            rapid_w,
            stroke_w * 3.0,
            stroke_w * 2.5
        );
    }

    for (idx, d) in layer_paths.iter().enumerate() {
        if !d.is_empty() {
            let _ = write!(
                svg,
                r#"<path d="{}" stroke="{}" stroke-width="{:.4}"/>"#,
                d, LAYER_HEX[idx], stroke_w
            );
        }
    }

    svg.push_str("</svg>");
    svg
}

// ---------------------------------------------------------------------------
// DXF / DXG Parser (Pure Rust: HEADER, BLOCKS/INSERT, ENTITIES + Bulge Arcs)
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum DxfEntity {
    Stroke {
        pts: Vec<[f32; 2]>,
        closed: bool,
        layer: String,
    },
    Insert {
        block: String,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        rot_deg: f32,
        layer: String,
    },
}

fn append_bulge_segment(out: &mut Vec<[f32; 2]>, p0: [f32; 2], p1: [f32; 2], bulge: f32) {
    if bulge.abs() < 1e-4 {
        out.push(p1);
        return;
    }
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-5 {
        out.push(p1);
        return;
    }
    let theta = 4.0 * bulge.atan();
    let half_theta = 0.5 * theta;
    let sin_ht = half_theta.sin();
    if sin_ht.abs() < 1e-5 {
        out.push(p1);
        return;
    }
    let radius = (0.5 * chord) / sin_ht.abs();
    let sag_factor = (0.5 * chord) / half_theta.tan(); // signed distance from midpoint to center along normal
    let mx = 0.5 * (p0[0] + p1[0]);
    let my = 0.5 * (p0[1] + p1[1]);
    let nx = -dy / chord;
    let ny = dx / chord;
    let cx = mx + nx * sag_factor;
    let cy = my + ny * sag_factor;

    let a0 = (p0[1] - cy).atan2(p0[0] - cx);
    let steps = ((theta.abs() / (std::f32::consts::PI / 18.0)).ceil() as usize).clamp(3, 32);
    for s in 1..=steps {
        let a = a0 + theta * (s as f32 / steps as f32);
        out.push([cx + radius * a.cos(), cy + radius * a.sin()]);
    }
}

fn chaikin_smooth(ctrl: &[[f32; 2]], closed: bool, passes: usize) -> Vec<[f32; 2]> {
    if ctrl.len() < 3 || passes == 0 {
        return ctrl.to_vec();
    }
    let mut cur = ctrl.to_vec();
    for _ in 0..passes {
        if cur.len() > 2048 {
            break;
        }
        let mut next = Vec::with_capacity(cur.len() * 2);
        if !closed {
            next.push(cur[0]);
        }
        let n = cur.len();
        let limit = if closed { n } else { n - 1 };
        for i in 0..limit {
            let p0 = cur[i];
            let p1 = cur[(i + 1) % n];
            next.push([0.75 * p0[0] + 0.25 * p1[0], 0.75 * p0[1] + 0.25 * p1[1]]);
            next.push([0.25 * p0[0] + 0.75 * p1[0], 0.25 * p0[1] + 0.75 * p1[1]]);
        }
        if !closed {
            next.push(cur[n - 1]);
        }
        cur = next;
    }
    cur
}

fn parse_dxf_entity_records(
    etype: &str,
    pairs: &[(i32, &str)],
    min_z: &mut f32,
    max_z: &mut f32,
) -> Option<DxfEntity> {
    let mut layer = "0".to_string();
    for &(c, v) in pairs {
        if c == 8 {
            layer = v.trim().to_string();
        } else if (c == 30 || c == 31) && !v.is_empty() {
            if let Ok(z) = v.parse::<f32>() {
                if z.is_finite() {
                    *min_z = min_z.min(z);
                    *max_z = max_z.max(z);
                }
            }
        }
    }

    let get_f = |code: i32, def: f32| -> f32 {
        pairs
            .iter()
            .find(|&&(c, _)| c == code)
            .and_then(|&(_, v)| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(def)
    };
    let get_i = |code: i32, def: i32| -> i32 {
        pairs
            .iter()
            .find(|&&(c, _)| c == code)
            .and_then(|&(_, v)| v.trim().parse::<i32>().ok())
            .unwrap_or(def)
    };

    match etype {
        "LINE" => {
            let x0 = get_f(10, 0.0);
            let y0 = get_f(20, 0.0);
            let x1 = get_f(11, 0.0);
            let y1 = get_f(21, 0.0);
            Some(DxfEntity::Stroke {
                pts: vec![[x0, y0], [x1, y1]],
                closed: false,
                layer,
            })
        }
        "LWPOLYLINE" => {
            let closed = (get_i(70, 0) & 1) != 0;
            let mut raw_v: Vec<([f32; 2], f32)> = Vec::new();
            let mut cur_x: Option<f32> = None;
            for &(c, v) in pairs {
                match c {
                    10 => {
                        if let Ok(x) = v.parse::<f32>() {
                            cur_x = Some(x);
                        }
                    }
                    20 => {
                        if let (Some(x), Ok(y)) = (cur_x.take(), v.parse::<f32>()) {
                            if x.is_finite() && y.is_finite() {
                                raw_v.push(([x, y], 0.0));
                            }
                        }
                    }
                    42 => {
                        if let (Some(last), Ok(b)) = (raw_v.last_mut(), v.parse::<f32>()) {
                            if b.is_finite() {
                                last.1 = b;
                            }
                        }
                    }
                    _ => {}
                }
            }
            if raw_v.len() < 2 {
                return None;
            }
            let mut pts = Vec::with_capacity(raw_v.len() + 8);
            pts.push(raw_v[0].0);
            for i in 0..(raw_v.len() - 1) {
                append_bulge_segment(&mut pts, raw_v[i].0, raw_v[i + 1].0, raw_v[i].1);
            }
            let last_bulge = raw_v[raw_v.len() - 1].1;
            let is_closed = if closed && last_bulge.abs() > 1e-4 {
                append_bulge_segment(&mut pts, raw_v[raw_v.len() - 1].0, raw_v[0].0, last_bulge);
                false
            } else {
                closed
            };
            Some(DxfEntity::Stroke {
                pts,
                closed: is_closed,
                layer,
            })
        }
        "CIRCLE" => {
            let cx = get_f(10, 0.0);
            let cy = get_f(20, 0.0);
            let r = get_f(40, 0.0).abs();
            if r <= 1e-5 {
                return None;
            }
            let segs = 48usize;
            let mut pts = Vec::with_capacity(segs);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                pts.push([cx + r * a.cos(), cy + r * a.sin()]);
            }
            Some(DxfEntity::Stroke {
                pts,
                closed: true,
                layer,
            })
        }
        "ARC" => {
            let cx = get_f(10, 0.0);
            let cy = get_f(20, 0.0);
            let r = get_f(40, 0.0).abs();
            if r <= 1e-5 {
                return None;
            }
            let a0_deg = get_f(50, 0.0);
            let mut a1_deg = get_f(51, 360.0);
            while a1_deg <= a0_deg {
                a1_deg += 360.0;
            }
            let sweep = (a1_deg - a0_deg).min(360.0).to_radians();
            let a0 = a0_deg.to_radians();
            let segs = ((sweep / (std::f32::consts::PI / 24.0)).ceil() as usize).clamp(4, 64);
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let a = a0 + sweep * (i as f32 / segs as f32);
                pts.push([cx + r * a.cos(), cy + r * a.sin()]);
            }
            Some(DxfEntity::Stroke {
                pts,
                closed: false,
                layer,
            })
        }
        "ELLIPSE" => {
            let cx = get_f(10, 0.0);
            let cy = get_f(20, 0.0);
            let mx = get_f(11, 1.0);
            let my = get_f(21, 0.0);
            let ratio = get_f(40, 1.0).abs();
            let t0 = get_f(41, 0.0);
            let mut t1 = get_f(42, std::f32::consts::TAU);
            while t1 <= t0 {
                t1 += std::f32::consts::TAU;
            }
            let sweep = (t1 - t0).min(std::f32::consts::TAU);
            let nx = -my * ratio;
            let ny = mx * ratio;
            let segs = 48usize;
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = t0 + sweep * (i as f32 / segs as f32);
                let ct = t.cos();
                let st = t.sin();
                pts.push([cx + mx * ct + nx * st, cy + my * ct + ny * st]);
            }
            Some(DxfEntity::Stroke {
                pts,
                closed: false,
                layer,
            })
        }
        "SPLINE" => {
            let closed = (get_i(70, 0) & 1) != 0;
            let mut ctrl = Vec::new();
            let mut fit = Vec::new();
            let mut cx10: Option<f32> = None;
            let mut cx11: Option<f32> = None;
            for &(c, v) in pairs {
                match c {
                    10 => cx10 = v.parse::<f32>().ok(),
                    20 => {
                        if let (Some(x), Ok(y)) = (cx10.take(), v.parse::<f32>()) {
                            if x.is_finite() && y.is_finite() {
                                ctrl.push([x, y]);
                            }
                        }
                    }
                    11 => cx11 = v.parse::<f32>().ok(),
                    21 => {
                        if let (Some(x), Ok(y)) = (cx11.take(), v.parse::<f32>()) {
                            if x.is_finite() && y.is_finite() {
                                fit.push([x, y]);
                            }
                        }
                    }
                    _ => {}
                }
            }
            let pts = if ctrl.len() >= 2 {
                chaikin_smooth(&ctrl, closed, 3)
            } else if fit.len() >= 2 {
                chaikin_smooth(&fit, closed, 2)
            } else {
                return None;
            };
            Some(DxfEntity::Stroke { pts, closed, layer })
        }
        "INSERT" => {
            let block = pairs
                .iter()
                .find(|&&(c, _)| c == 2)
                .map(|&(_, v)| v.trim().to_string())
                .unwrap_or_default();
            if block.is_empty() {
                return None;
            }
            Some(DxfEntity::Insert {
                block,
                x: get_f(10, 0.0),
                y: get_f(20, 0.0),
                sx: get_f(41, 1.0),
                sy: get_f(42, 1.0),
                rot_deg: get_f(50, 0.0),
                layer,
            })
        }
        _ => None,
    }
}

pub fn parse_dxf_file(path: &Path, ext: &str) -> Result<(Vec<Stroke2D>, MeshStats), String> {
    let raw = fs::read(path).map_err(|e| format!("Lecture DXF impossible: {}", e))?;
    if raw.is_empty() {
        return Err("Fichier DXF vide.".to_string());
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.lines();

    let mut pairs: Vec<(i32, &str)> = Vec::with_capacity(raw.len() / 12);
    while let Some(c_line) = lines.next() {
        let c_trim = c_line.trim();
        if c_trim.is_empty() {
            continue;
        }
        let Some(v_line) = lines.next() else {
            break;
        };
        if let Ok(code) = c_trim.parse::<i32>() {
            pairs.push((code, v_line.trim()));
        }
    }

    let mut unit_scale = 1.0f32;
    let mut section = "";
    let mut blocks: HashMap<String, ([f32; 2], Vec<DxfEntity>)> = HashMap::new();
    let mut entities: Vec<DxfEntity> = Vec::new();
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    let mut i = 0usize;
    let mut cur_block_name: Option<String> = None;
    let mut cur_block_base = [0.0f32, 0.0f32];
    let mut cur_block_ents: Vec<DxfEntity> = Vec::new();

    while i < pairs.len() {
        let (code, val) = pairs[i];
        if code == 0 && val == "SECTION" {
            if i + 1 < pairs.len() && pairs[i + 1].0 == 2 {
                section = pairs[i + 1].1;
                i += 2;
                continue;
            }
        } else if code == 0 && val == "ENDSEC" {
            section = "";
            i += 1;
            continue;
        } else if code == 0 && val == "EOF" {
            break;
        }

        match section {
            "HEADER" => {
                if code == 9 && val == "$INSUNITS" {
                    let mut j = i + 1;
                    while j < pairs.len() && pairs[j].0 != 9 && pairs[j].0 != 0 {
                        if pairs[j].0 == 70 {
                            if let Ok(u) = pairs[j].1.parse::<i32>() {
                                unit_scale = match u {
                                    1 => 25.4,
                                    2 => 304.8,
                                    4 => 1.0,
                                    5 => 10.0,
                                    6 => 1000.0,
                                    14 => 100.0,
                                    _ => 1.0,
                                };
                            }
                            break;
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            "BLOCKS" => {
                if code == 0 && val == "BLOCK" {
                    let mut j = i + 1;
                    let mut bname = String::new();
                    let mut bx = 0.0f32;
                    let mut by = 0.0f32;
                    while j < pairs.len() && pairs[j].0 != 0 {
                        match pairs[j].0 {
                            2 | 3 if bname.is_empty() => bname = pairs[j].1.to_string(),
                            10 => bx = pairs[j].1.parse::<f32>().unwrap_or(0.0),
                            20 => by = pairs[j].1.parse::<f32>().unwrap_or(0.0),
                            _ => {}
                        }
                        j += 1;
                    }
                    cur_block_name = Some(bname);
                    cur_block_base = [bx, by];
                    cur_block_ents.clear();
                    i = j;
                } else if code == 0 && val == "ENDBLK" {
                    if let Some(bname) = cur_block_name.take() {
                        if !bname.is_empty() {
                            blocks.insert(bname, (cur_block_base, std::mem::take(&mut cur_block_ents)));
                        }
                    }
                    i += 1;
                } else if code == 0 && cur_block_name.is_some() {
                    let (ent_opt, next_i) = consume_dxf_entity_or_polyline(&pairs, i, &mut min_z, &mut max_z);
                    if let Some(ent) = ent_opt {
                        cur_block_ents.push(ent);
                    }
                    i = next_i;
                } else {
                    i += 1;
                }
            }
            "ENTITIES" => {
                if code == 0 {
                    let (ent_opt, next_i) = consume_dxf_entity_or_polyline(&pairs, i, &mut min_z, &mut max_z);
                    if let Some(ent) = ent_opt {
                        entities.push(ent);
                    }
                    i = next_i;
                } else {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    // Flatten entities & INSERT blocks with affine transforms + unit_scale
    let mut layer_map: HashMap<String, u8> = HashMap::new();
    let mut strokes: Vec<Stroke2D> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn emit_entities(
        ents: &[DxfEntity],
        blocks: &HashMap<String, ([f32; 2], Vec<DxfEntity>)>,
        tx: [f32; 6], // [a, b, c, d, e, f]: x' = a*x + c*y + e, y' = b*x + d*y + f
        unit_scale: f32,
        inherited_layer: Option<&str>,
        layer_map: &mut HashMap<String, u8>,
        out: &mut Vec<Stroke2D>,
        depth: u8,
    ) {
        if depth > 5 || out.len() > 80_000 {
            return;
        }
        for ent in ents {
            match ent {
                DxfEntity::Stroke { pts, closed, layer } => {
                    let eff_layer = if layer == "0" {
                        inherited_layer.unwrap_or("0")
                    } else {
                        layer.as_str()
                    };
                    let next_id = (layer_map.len() % 6) as u8;
                    let lidx = *layer_map.entry(eff_layer.to_string()).or_insert(next_id);
                    let transformed: Vec<[f32; 2]> = pts
                        .iter()
                        .map(|p| {
                            let x = (tx[0] * p[0] + tx[2] * p[1] + tx[4]) * unit_scale;
                            let y = (tx[1] * p[0] + tx[3] * p[1] + tx[5]) * unit_scale;
                            [x, y]
                        })
                        .collect();
                    out.push(Stroke2D {
                        points: transformed,
                        closed: *closed,
                        layer_idx: lidx,
                        is_rapid: false,
                    });
                }
                DxfEntity::Insert {
                    block,
                    x,
                    y,
                    sx,
                    sy,
                    rot_deg,
                    layer,
                } => {
                    if let Some((base, b_ents)) = blocks.get(block) {
                        let rad = rot_deg.to_radians();
                        let cr = rad.cos();
                        let sr = rad.sin();
                        // Local block transform: p_local = R * S * (p - base) + [x, y]
                        let la = cr * sx;
                        let lb = sr * sx;
                        let lc = -sr * sy;
                        let ld = cr * sy;
                        let le = x - (la * base[0] + lc * base[1]);
                        let lf = y - (lb * base[0] + ld * base[1]);
                        let combined = [
                            tx[0] * la + tx[2] * lb,
                            tx[1] * la + tx[3] * lb,
                            tx[0] * lc + tx[2] * ld,
                            tx[1] * lc + tx[3] * ld,
                            tx[0] * le + tx[2] * lf + tx[4],
                            tx[1] * le + tx[3] * lf + tx[5],
                        ];
                        let eff_inh = if layer == "0" {
                            inherited_layer
                        } else {
                            Some(layer.as_str())
                        };
                        emit_entities(
                            b_ents,
                            blocks,
                            combined,
                            unit_scale,
                            eff_inh,
                            layer_map,
                            out,
                            depth + 1,
                        );
                    }
                }
            }
        }
    }

    emit_entities(
        &entities,
        &blocks,
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        unit_scale,
        None,
        &mut layer_map,
        &mut strokes,
        0,
    );

    let (bounds_opt, cut_len, seg_count) = compute_strokes_metrics(&strokes);
    let dims_mm = if let Some([min_x, min_y, max_x, max_y]) = bounds_opt {
        let z_span = if min_z.is_finite() && max_z.is_finite() {
            ((max_z - min_z).abs() * unit_scale).max(0.0)
        } else {
            0.0
        };
        [(max_x - min_x).abs(), (max_y - min_y).abs(), z_span]
    } else {
        [0.0, 0.0, 0.0]
    };

    let stats = MeshStats {
        format_detail: if ext == "dxg" {
            "DXF/DXG CAO".to_string()
        } else {
            "DXF CAO Vectoriel".to_string()
        },
        triangle_count: seg_count as u32,
        vertex_count: strokes.len() as u32,
        dims_mm,
        volume_cm3: cut_len,
        object_count: layer_map.len().max(1) as u32,
        has_embedded_thumb: false,
        has_colors: layer_map.len() > 1,
    };

    Ok((strokes, stats))
}

fn consume_dxf_entity_or_polyline<'a>(
    pairs: &[(i32, &'a str)],
    start_idx: usize,
    min_z: &mut f32,
    max_z: &mut f32,
) -> (Option<DxfEntity>, usize) {
    let etype = pairs[start_idx].1;
    let mut j = start_idx + 1;
    while j < pairs.len() && pairs[j].0 != 0 {
        j += 1;
    }

    if etype == "POLYLINE" {
        let header = &pairs[start_idx + 1..j];
        let mut layer = "0".to_string();
        let mut closed = false;
        for &(c, v) in header {
            if c == 8 {
                layer = v.trim().to_string();
            } else if c == 70 {
                if let Ok(fl) = v.trim().parse::<i32>() {
                    closed = (fl & 1) != 0;
                }
            }
        }
        let mut raw_v: Vec<([f32; 2], f32)> = Vec::new();
        while j < pairs.len() {
            let sub_type = pairs[j].1;
            let mut k = j + 1;
            while k < pairs.len() && pairs[k].0 != 0 {
                k += 1;
            }
            if sub_type == "VERTEX" {
                let mut vx = 0.0f32;
                let mut vy = 0.0f32;
                let mut bulge = 0.0f32;
                let mut vflags = 0i32;
                for &(c, v) in &pairs[j + 1..k] {
                    match c {
                        10 => vx = v.parse::<f32>().unwrap_or(0.0),
                        20 => vy = v.parse::<f32>().unwrap_or(0.0),
                        30 => {
                            if let Ok(vz) = v.parse::<f32>() {
                                if vz.is_finite() {
                                    *min_z = min_z.min(vz);
                                    *max_z = max_z.max(vz);
                                }
                            }
                        }
                        42 => bulge = v.parse::<f32>().unwrap_or(0.0),
                        70 => vflags = v.trim().parse::<i32>().unwrap_or(0),
                        _ => {}
                    }
                }
                // Skip spline control frame helper vertices (bit 16)
                if (vflags & 16) == 0 && vx.is_finite() && vy.is_finite() {
                    raw_v.push(([vx, vy], bulge));
                }
                j = k;
            } else if sub_type == "SEQEND" {
                j = k;
                break;
            } else {
                break;
            }
        }
        if raw_v.len() < 2 {
            return (None, j);
        }
        let mut pts = Vec::with_capacity(raw_v.len() + 8);
        pts.push(raw_v[0].0);
        for idx in 0..(raw_v.len() - 1) {
            append_bulge_segment(&mut pts, raw_v[idx].0, raw_v[idx + 1].0, raw_v[idx].1);
        }
        let last_bulge = raw_v[raw_v.len() - 1].1;
        let is_closed = if closed && last_bulge.abs() > 1e-4 {
            append_bulge_segment(&mut pts, raw_v[raw_v.len() - 1].0, raw_v[0].0, last_bulge);
            false
        } else {
            closed
        };
        (
            Some(DxfEntity::Stroke {
                pts,
                closed: is_closed,
                layer,
            }),
            j,
        )
    } else {
        let ent = parse_dxf_entity_records(etype, &pairs[start_idx + 1..j], min_z, max_z);
        (ent, j)
    }
}

// ---------------------------------------------------------------------------
// G-Code Parser (gcode, nc, tap, cnc)
// ---------------------------------------------------------------------------

pub fn parse_gcode_file(path: &Path, ext: &str) -> Result<(Vec<Stroke2D>, MeshStats), String> {
    let file = File::open(path).map_err(|e| format!("Ouverture G-Code impossible: {}", e))?;
    let reader = BufReader::new(file);

    let mut strokes: Vec<Stroke2D> = Vec::new();
    let mut cur_pts: Vec<[f32; 2]> = Vec::new();
    let mut cur_rapid = true;
    let mut cur_layer: u8 = 0;

    let mut pos = [0.0f32, 0.0f32, 0.0f32];
    let mut min_z = 0.0f32;
    let mut max_z = 0.0f32;
    let mut has_z = false;

    let mut motion_mode: u8 = 0; // 0=G0, 1=G1, 2=G2, 3=G3
    let mut unit_scale = 1.0f32; // G21=1.0, G20=25.4
    let mut abs_xyz = true; // G90=true, G91=false
    let mut total_moves = 0u32;
    let mut tools_seen = 1u32;
    let mut current_tool: Option<i32> = None;

    for line_res in reader.lines() {
        let Ok(raw_line) = line_res else {
            break;
        };
        let line = raw_line.split(';').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('%') {
            continue;
        }

        let mut nx: Option<f32> = None;
        let mut ny: Option<f32> = None;
        let mut nz: Option<f32> = None;
        let mut ni: Option<f32> = None;
        let mut nj: Option<f32> = None;
        let mut has_coord = false;
        let mut in_paren = false;

        let bytes = line.as_bytes();
        let mut idx = 0usize;
        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'(' {
                in_paren = true;
                idx += 1;
                continue;
            }
            if b == b')' {
                in_paren = false;
                idx += 1;
                continue;
            }
            if in_paren || b.is_ascii_whitespace() {
                idx += 1;
                continue;
            }
            if b.is_ascii_alphabetic() {
                let letter = (b as char).to_ascii_uppercase();
                idx += 1;
                let num_start = idx;
                while idx < bytes.len()
                    && (bytes[idx].is_ascii_digit()
                        || bytes[idx] == b'.'
                        || bytes[idx] == b'-'
                        || bytes[idx] == b'+')
                {
                    idx += 1;
                }
                if idx > num_start {
                    if let Ok(val) = line[num_start..idx].parse::<f32>() {
                        if val.is_finite() {
                            match letter {
                                'G' => {
                                    let gi = val.round() as i32;
                                    match gi {
                                        0 => motion_mode = 0,
                                        1 => motion_mode = 1,
                                        2 => motion_mode = 2,
                                        3 => motion_mode = 3,
                                        20 => unit_scale = 25.4,
                                        21 => unit_scale = 1.0,
                                        90 => abs_xyz = true,
                                        91 => abs_xyz = false,
                                        _ => {}
                                    }
                                }
                                'T' => {
                                    let ti = val.round() as i32;
                                    if current_tool != Some(ti) {
                                        if current_tool.is_some() {
                                            tools_seen += 1;
                                            cur_layer = ((tools_seen - 1) % 6) as u8;
                                        }
                                        current_tool = Some(ti);
                                    }
                                }
                                'X' => {
                                    nx = Some(val * unit_scale);
                                    has_coord = true;
                                }
                                'Y' => {
                                    ny = Some(val * unit_scale);
                                    has_coord = true;
                                }
                                'Z' => {
                                    nz = Some(val * unit_scale);
                                    has_coord = true;
                                }
                                'I' => ni = Some(val * unit_scale),
                                'J' => nj = Some(val * unit_scale),
                                _ => {}
                            }
                        }
                    }
                }
            } else {
                idx += 1;
            }
        }

        if !has_coord {
            continue;
        }

        let tx = match nx {
            Some(v) => if abs_xyz { v } else { pos[0] + v },
            None => pos[0],
        };
        let ty = match ny {
            Some(v) => if abs_xyz { v } else { pos[1] + v },
            None => pos[1],
        };
        let tz = match nz {
            Some(v) => if abs_xyz { v } else { pos[2] + v },
            None => pos[2],
        };

        if nz.is_some() {
            if !has_z {
                min_z = tz;
                max_z = tz;
                has_z = true;
            } else {
                min_z = min_z.min(tz);
                max_z = max_z.max(tz);
            }
        }

        let xy_moved = (tx - pos[0]).abs() > 1e-5 || (ty - pos[1]).abs() > 1e-5;
        if xy_moved && total_moves < 180_000 {
            let is_rapid = motion_mode == 0;
            if cur_pts.is_empty() {
                cur_rapid = is_rapid;
                cur_pts.push([pos[0], pos[1]]);
            } else if cur_rapid != is_rapid {
                if cur_pts.len() >= 2 {
                    strokes.push(Stroke2D {
                        points: std::mem::take(&mut cur_pts),
                        closed: false,
                        layer_idx: cur_layer,
                        is_rapid: cur_rapid,
                    });
                } else {
                    cur_pts.clear();
                }
                cur_rapid = is_rapid;
                cur_pts.push([pos[0], pos[1]]);
            }

            if (motion_mode == 2 || motion_mode == 3) && (ni.is_some() || nj.is_some()) {
                let cx = pos[0] + ni.unwrap_or(0.0);
                let cy = pos[1] + nj.unwrap_or(0.0);
                let r = ((pos[0] - cx).powi(2) + (pos[1] - cy).powi(2)).sqrt();
                if r > 1e-4 {
                    let a0 = (pos[1] - cy).atan2(pos[0] - cx);
                    let a1 = (ty - cy).atan2(tx - cx);
                    let mut sweep = if motion_mode == 3 { a1 - a0 } else { a0 - a1 };
                    while sweep <= 0.0 {
                        sweep += std::f32::consts::TAU;
                    }
                    let dir = if motion_mode == 3 { 1.0 } else { -1.0 };
                    let segs = ((sweep / (std::f32::consts::PI / 16.0)).ceil() as usize).clamp(3, 32);
                    for s in 1..segs {
                        let a = a0 + dir * sweep * (s as f32 / segs as f32);
                        cur_pts.push([cx + r * a.cos(), cy + r * a.sin()]);
                    }
                }
                cur_pts.push([tx, ty]);
            } else {
                cur_pts.push([tx, ty]);
            }
            total_moves += 1;
        }

        pos = [tx, ty, tz];
    }

    if cur_pts.len() >= 2 {
        strokes.push(Stroke2D {
            points: cur_pts,
            closed: false,
            layer_idx: cur_layer,
            is_rapid: cur_rapid,
        });
    }

    let (bounds_opt, cut_len, _) = compute_strokes_metrics(&strokes);
    let dims_mm = if let Some([min_x, min_y, max_x, max_y]) = bounds_opt {
        let z_span = if has_z { (max_z - min_z).abs() } else { 0.0 };
        [(max_x - min_x).abs(), (max_y - min_y).abs(), z_span]
    } else {
        [0.0, 0.0, 0.0]
    };

    let detail = match ext {
        "nc" => "Parcours CNC (.nc)",
        "tap" => "Parcours CNC (.tap)",
        "cnc" => "Parcours CNC (.cnc)",
        _ => "G-Code Laser/CNC",
    };

    let stats = MeshStats {
        format_detail: detail.to_string(),
        triangle_count: total_moves,
        vertex_count: strokes.len() as u32,
        dims_mm,
        volume_cm3: cut_len,
        object_count: tools_seen.max(1),
        has_embedded_thumb: false,
        has_colors: true,
    };

    Ok((strokes, stats))
}

// ---------------------------------------------------------------------------
// SVG Inspection & Sanitized Direct Serving
// ---------------------------------------------------------------------------

fn parse_svg_length_mm(raw: &str) -> Option<f32> {
    let s = raw.trim();
    if s.is_empty() || s.ends_with('%') {
        return None;
    }
    let split_idx = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')
        .unwrap_or(s.len());
    let num: f32 = s[..split_idx].trim().parse().ok()?;
    if !num.is_finite() || num <= 0.0 {
        return None;
    }
    let unit = s[split_idx..].trim().to_ascii_lowercase();
    let factor = match unit.as_str() {
        "mm" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        _ => 25.4 / 96.0, // px or unitless at 96 DPI
    };
    Some(num * factor)
}

pub fn inspect_and_prepare_svg(path: &Path) -> Result<(Vec<u8>, MeshStats), String> {
    let raw = fs::read(path).map_err(|e| format!("Lecture SVG impossible: {}", e))?;
    if raw.is_empty() {
        return Err("Fichier SVG vide.".to_string());
    }

    let mut reader = Reader::from_reader(raw.as_slice());
    reader.config_mut().trim_text(true);
    let mut buf = Vec::with_capacity(512);

    let mut found_svg_root = false;
    let mut has_xmlns = false;
    let mut w_mm: Option<f32> = None;
    let mut h_mm: Option<f32> = None;
    let mut vb_dims: Option<[f32; 2]> = None;
    let mut shape_count = 0u32;
    let mut layer_count = 0u32;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name_bytes = e.local_name();
                let tag = std::str::from_utf8(name_bytes.as_ref()).unwrap_or("");
                if tag.eq_ignore_ascii_case("svg") && !found_svg_root {
                    found_svg_root = true;
                    for attr in e.attributes().flatten() {
                        let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let v = String::from_utf8_lossy(&attr.value);
                        if k == "xmlns" {
                            has_xmlns = true;
                        } else if k.eq_ignore_ascii_case("width") {
                            w_mm = parse_svg_length_mm(&v);
                        } else if k.eq_ignore_ascii_case("height") {
                            h_mm = parse_svg_length_mm(&v);
                        } else if k.eq_ignore_ascii_case("viewBox") {
                            let nums: Vec<f32> = v
                                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| s.parse::<f32>().ok())
                                .collect();
                            if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                                vb_dims = Some([nums[2] * 25.4 / 96.0, nums[3] * 25.4 / 96.0]);
                            }
                        }
                    }
                } else if matches!(
                    tag,
                    "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "text"
                ) {
                    shape_count += 1;
                } else if tag == "g" {
                    for attr in e.attributes().flatten() {
                        let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let v = String::from_utf8_lossy(&attr.value);
                        if k.ends_with("groupmode") && v == "layer" {
                            layer_count += 1;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    if !found_svg_root {
        return Err("Balise racine <svg> introuvable.".to_string());
    }

    let final_w = w_mm.or_else(|| vb_dims.map(|d| d[0])).unwrap_or(0.0);
    let final_h = h_mm.or_else(|| vb_dims.map(|d| d[1])).unwrap_or(0.0);

    // Ensure xmlns="http://www.w3.org/2000/svg" is present so <img src="..."> renders reliably
    let prepared = if !has_xmlns {
        let s = String::from_utf8_lossy(&raw);
        if let Some(pos) = s.find("<svg") {
            let mut patched = String::with_capacity(s.len() + 44);
            patched.push_str(&s[..pos + 4]);
            patched.push_str(r#" xmlns="http://www.w3.org/2000/svg""#);
            patched.push_str(&s[pos + 4..]);
            patched.into_bytes()
        } else {
            raw
        }
    } else {
        raw
    };

    let stats = MeshStats {
        format_detail: "SVG Vectoriel".to_string(),
        triangle_count: shape_count,
        vertex_count: shape_count,
        dims_mm: [final_w, final_h, 0.0],
        volume_cm3: 0.0,
        object_count: layer_count.max(1),
        has_embedded_thumb: true,
        has_colors: true,
    };

    Ok((prepared, stats))
}

// ---------------------------------------------------------------------------
// LightBurn (.lbrn2, .lbrn) & xTool (.xcs)
// ---------------------------------------------------------------------------

pub fn parse_lightburn_poster_and_stats(path: &Path, ext: &str) -> Result<(Vec<u8>, MeshStats), String> {
    let raw = fs::read(path).map_err(|e| format!("Lecture LightBurn impossible: {}", e))?;
    if raw.is_empty() {
        return Err("Projet LightBurn vide.".to_string());
    }

    let mut reader = Reader::from_reader(raw.as_slice());
    reader.config_mut().trim_text(true);
    let mut buf = Vec::with_capacity(1024);

    let mut thumb_b64: Option<String> = None;
    let mut cut_layers = 0u32;
    let mut shape_count = 0u32;

    // Fallback geometry extraction when <Thumbnail> is absent
    let mut strokes: Vec<Stroke2D> = Vec::new();
    let mut in_shape = false;
    let mut shape_type = String::new();
    let mut shape_w = 0.0f32;
    let mut shape_h = 0.0f32;
    let mut shape_cut_idx: u8 = 0;
    let mut xform = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut current_tag = String::new();
    let mut shape_verts: Vec<[f32; 2]> = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if tag == "Thumbnail" && thumb_b64.is_none() {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"Source") {
                            thumb_b64 = Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                    }
                } else if tag == "CutSetting" {
                    cut_layers += 1;
                } else if tag == "Shape" {
                    shape_count += 1;
                    in_shape = true;
                    shape_type.clear();
                    shape_w = 0.0;
                    shape_h = 0.0;
                    shape_cut_idx = 0;
                    xform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    shape_verts.clear();
                    for attr in e.attributes().flatten() {
                        let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let v = String::from_utf8_lossy(&attr.value);
                        if k == "Type" {
                            shape_type = v.to_string();
                        } else if k == "CutIndex" {
                            shape_cut_idx = (v.parse::<u32>().unwrap_or(0) % 6) as u8;
                        } else if k == "W" {
                            shape_w = v.parse::<f32>().unwrap_or(0.0);
                        } else if k == "H" {
                            shape_h = v.parse::<f32>().unwrap_or(0.0);
                        }
                    }
                }
                current_tag = tag;
            }
            Ok(Event::Empty(ref e)) => {
                let ln = e.local_name();
                let tag = String::from_utf8_lossy(ln.as_ref());
                if tag == "Thumbnail" && thumb_b64.is_none() {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref().eq_ignore_ascii_case(b"Source") {
                            thumb_b64 = Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                    }
                } else if tag == "CutSetting" {
                    cut_layers += 1;
                } else if tag == "Shape" {
                    shape_count += 1;
                    let mut stype = String::new();
                    let mut sw = 0.0f32;
                    let mut sh = 0.0f32;
                    let mut cidx = 0u8;
                    for attr in e.attributes().flatten() {
                        let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let v = String::from_utf8_lossy(&attr.value);
                        if k == "Type" {
                            stype = v.to_string();
                        } else if k == "CutIndex" {
                            cidx = (v.parse::<u32>().unwrap_or(0) % 6) as u8;
                        } else if k == "W" {
                            sw = v.parse::<f32>().unwrap_or(0.0);
                        } else if k == "H" {
                            sh = v.parse::<f32>().unwrap_or(0.0);
                        }
                    }
                    if stype == "Rect" && sw > 0.0 && sh > 0.0 {
                        let hw = 0.5 * sw;
                        let hh = 0.5 * sh;
                        strokes.push(Stroke2D {
                            points: vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]],
                            closed: true,
                            layer_idx: cidx,
                            is_rapid: false,
                        });
                    }
                }
            }
            Ok(Event::Text(ref t)) if in_shape => {
                let txt = String::from_utf8_lossy(t.as_ref());
                if current_tag == "XForm" {
                    let nums: Vec<f32> = txt
                        .split_whitespace()
                        .filter_map(|s| s.parse::<f32>().ok())
                        .collect();
                    if nums.len() >= 6 {
                        xform = [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]];
                    }
                } else if current_tag == "VertList" {
                    // Format: V10.0 20.0c0x1V30.0 40.0...
                    for part in txt.split('V').skip(1) {
                        let mut it = part.split(|c: char| c.is_ascii_whitespace() || c == 'c');
                        if let (Some(xs), Some(ys)) = (it.next(), it.next()) {
                            if let (Ok(x), Ok(y)) = (xs.parse::<f32>(), ys.parse::<f32>()) {
                                shape_verts.push([x, y]);
                            }
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = e.local_name();
                let tag = String::from_utf8_lossy(ln.as_ref());
                if tag == "Shape" && in_shape {
                    in_shape = false;
                    let apply_xf = |p: [f32; 2]| -> [f32; 2] {
                        [
                            xform[0] * p[0] + xform[2] * p[1] + xform[4],
                            xform[1] * p[0] + xform[3] * p[1] + xform[5],
                        ]
                    };
                    if shape_type == "Rect" && shape_w > 0.0 && shape_h > 0.0 {
                        let hw = 0.5 * shape_w;
                        let hh = 0.5 * shape_h;
                        strokes.push(Stroke2D {
                            points: vec![
                                apply_xf([-hw, -hh]),
                                apply_xf([hw, -hh]),
                                apply_xf([hw, hh]),
                                apply_xf([-hw, hh]),
                            ],
                            closed: true,
                            layer_idx: shape_cut_idx,
                            is_rapid: false,
                        });
                    } else if shape_type == "Ellipse" && shape_w > 0.0 && shape_h > 0.0 {
                        let rx = 0.5 * shape_w;
                        let ry = 0.5 * shape_h;
                        let mut pts = Vec::with_capacity(36);
                        for i in 0..36 {
                            let a = (i as f32 / 36.0) * std::f32::consts::TAU;
                            pts.push(apply_xf([rx * a.cos(), ry * a.sin()]));
                        }
                        strokes.push(Stroke2D {
                            points: pts,
                            closed: true,
                            layer_idx: shape_cut_idx,
                            is_rapid: false,
                        });
                    } else if shape_verts.len() >= 2 {
                        let pts: Vec<[f32; 2]> = shape_verts.iter().copied().map(apply_xf).collect();
                        strokes.push(Stroke2D {
                            points: pts,
                            closed: false,
                            layer_idx: shape_cut_idx,
                            is_rapid: false,
                        });
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let (bounds_opt, cut_len, _) = compute_strokes_metrics(&strokes);
    let dims_mm = if let Some([min_x, min_y, max_x, max_y]) = bounds_opt {
        [(max_x - min_x).abs(), (max_y - min_y).abs(), 0.0]
    } else {
        [0.0, 0.0, 0.0]
    };

    let mut has_thumb = false;
    let png_bytes = if let Some(b64) = thumb_b64 {
        if let Some(decoded_raw) = decode_base64(&b64) {
            if let Ok(img) = image::load_from_memory(&decoded_raw) {
                has_thumb = true;
                frame_bitmap_into_poster_png(img)?
            } else if !strokes.is_empty() {
                render_strokes_poster_png(&strokes, false, "LBRN2", None)?
            } else {
                render_technical_sheet_poster_png("LBRN2", "LIGHTBURN", [dims_mm[0], dims_mm[1]], 1)?
            }
        } else if !strokes.is_empty() {
            render_strokes_poster_png(&strokes, false, "LBRN2", None)?
        } else {
            render_technical_sheet_poster_png("LBRN2", "LIGHTBURN", [dims_mm[0], dims_mm[1]], 1)?
        }
    } else if !strokes.is_empty() {
        render_strokes_poster_png(&strokes, false, "LBRN2", None)?
    } else {
        let badge = if ext == "lbrn" { "LBRN" } else { "LBRN2" };
        render_technical_sheet_poster_png(badge, "LIGHTBURN", [dims_mm[0], dims_mm[1]], 1)?
    };

    let stats = MeshStats {
        format_detail: if ext == "lbrn" {
            "Projet LightBurn".to_string()
        } else {
            "Projet LightBurn 2".to_string()
        },
        triangle_count: shape_count,
        vertex_count: strokes.len() as u32,
        dims_mm,
        volume_cm3: cut_len,
        object_count: cut_layers.max(1),
        has_embedded_thumb: has_thumb,
        has_colors: true,
    };

    Ok((png_bytes, stats))
}

pub fn parse_xcs_poster_and_stats(path: &Path) -> Result<(Vec<u8>, MeshStats), String> {
    let raw = fs::read(path).map_err(|e| format!("Lecture XCS impossible: {}", e))?;
    let text = String::from_utf8_lossy(&raw);

    // Check for embedded data:image/png;base64, or data:image/jpeg;base64,
    let mut embedded_png: Option<Vec<u8>> = None;
    for marker in ["data:image/png;base64,", "data:image/jpeg;base64,"] {
        if let Some(pos) = text.find(marker) {
            let start = pos + marker.len();
            if let Some(end_rel) = text[start..].find('"') {
                if let Some(bytes) = decode_base64(&text[start..start + end_rel]) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        if let Ok(framed) = frame_bitmap_into_poster_png(img) {
                            embedded_png = Some(framed);
                            break;
                        }
                    }
                }
            }
        }
    }

    let displays_count = text.matches("\"type\"").count() as u32;
    let png = match embedded_png {
        Some(p) => p,
        None => render_technical_sheet_poster_png("XCS", "XTOOL STUDIO", [0.0, 0.0], 1)?,
    };

    let stats = MeshStats {
        format_detail: "Projet xTool XCS".to_string(),
        triangle_count: displays_count,
        vertex_count: displays_count,
        dims_mm: [0.0, 0.0, 0.0],
        volume_cm3: 0.0,
        object_count: 1,
        has_embedded_thumb: true,
        has_colors: true,
    };

    Ok((png, stats))
}

// ---------------------------------------------------------------------------
// Win32 Shell Thumbnail Extractor (IShellItemImageFactory::GetImage)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Copy, Clone)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WinSize {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct IShellItemImageFactoryVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_image: unsafe extern "system" fn(*mut c_void, WinSize, i32, *mut *mut c_void) -> i32,
}

#[repr(C)]
struct IShellItemImageFactory {
    vtbl: *const IShellItemImageFactoryVtbl,
}

#[repr(C)]
struct WinBitmap {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: *mut c_void,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    fn CoUninitialize();
}

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(
        psz_path: *const u16,
        pbc: *mut c_void,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn DeleteObject(ho: *mut c_void) -> i32;
    fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
    fn GetDIBits(
        hdc: *mut c_void,
        hbm: *mut c_void,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
}

const IID_ISHELL_ITEM_IMAGE_FACTORY: Guid = Guid {
    data1: 0xbcc18b79,
    data2: 0xba16,
    data3: 0x442f,
    data4: [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b],
};

fn extract_windows_shell_thumbnail_png(path: &Path) -> Option<Vec<u8>> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    unsafe {
        // COINIT_APARTMENTTHREADED = 0x2, fallback to MULTITHREADED = 0x0
        let hr_co = CoInitializeEx(std::ptr::null_mut(), 0x2);
        let should_uninit = hr_co == 0 || hr_co == 1;

        let mut factory_ptr: *mut c_void = std::ptr::null_mut();
        let hr_item = SHCreateItemFromParsingName(
            wide.as_ptr(),
            std::ptr::null_mut(),
            &IID_ISHELL_ITEM_IMAGE_FACTORY,
            &mut factory_ptr,
        );
        if hr_item < 0 || factory_ptr.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return None;
        }

        let factory = factory_ptr as *mut IShellItemImageFactory;
        let mut hbmp: *mut c_void = std::ptr::null_mut();
        // SIIGBF_THUMBNAILONLY = 0x08 (never return generic file-type icons)
        let hr_img = ((*(*factory).vtbl).get_image)(
            factory_ptr,
            WinSize {
                cx: POSTER_SIZE as i32,
                cy: POSTER_SIZE as i32,
            },
            0x08,
            &mut hbmp,
        );
        ((*(*factory).vtbl).release)(factory_ptr);

        if hr_img < 0 || hbmp.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return None;
        }

        let mut bm = WinBitmap {
            bm_type: 0,
            bm_width: 0,
            bm_height: 0,
            bm_width_bytes: 0,
            bm_planes: 0,
            bm_bits_pixel: 0,
            bm_bits: std::ptr::null_mut(),
        };
        let got_obj = GetObjectW(
            hbmp,
            std::mem::size_of::<WinBitmap>() as i32,
            &mut bm as *mut _ as *mut c_void,
        );
        if got_obj == 0 || bm.bm_width <= 0 || bm.bm_height <= 0 || bm.bm_width > 4096 || bm.bm_height > 4096 {
            DeleteObject(hbmp);
            if should_uninit {
                CoUninitialize();
            }
            return None;
        }

        let w = bm.bm_width as u32;
        let h = bm.bm_height as u32;
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let mut bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w as i32,
            bi_height: -(h as i32), // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };

        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            h,
            bgra.as_mut_ptr() as *mut c_void,
            &mut bmi,
            0,
        );
        if !hdc.is_null() {
            DeleteDC(hdc);
        }
        DeleteObject(hbmp);
        if should_uninit {
            CoUninitialize();
        }

        if lines == 0 {
            return None;
        }

        let any_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
        let mut rgba = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let b = bgra[idx];
                let g = bgra[idx + 1];
                let r = bgra[idx + 2];
                let a = if any_alpha { bgra[idx + 3] } else { 255 };
                rgba.put_pixel(x, y, Rgba([r, g, b, a]));
            }
        }

        frame_bitmap_into_poster_png(image::DynamicImage::ImageRgba8(rgba)).ok()
    }
}

// ---------------------------------------------------------------------------
// CorelDRAW (.cdr), PDF (.pdf), Illustrator (.ai) & PostScript (.eps)
// ---------------------------------------------------------------------------

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn scan_embedded_png_or_jpeg(raw: &[u8]) -> Option<image::DynamicImage> {
    // 1. Embedded PNG (\x89PNG\r\n\x1a\n ... IEND + 4 byte CRC)
    let png_sig = b"\x89PNG\r\n\x1a\n";
    if let Some(start) = find_subslice(raw, png_sig) {
        if let Some(iend_rel) = find_subslice(&raw[start..], b"IEND") {
            let end = (start + iend_rel + 8).min(raw.len());
            if let Ok(img) = image::load_from_memory(&raw[start..end]) {
                return Some(img);
            }
        }
    }

    // 2. XMP <xmpGImg:image> Base64 JPEG thumbnail (Adobe Illustrator .ai / .eps / PDF)
    if let Some(tag_pos) = find_subslice(raw, b"<xmpGImg:image>") {
        let content_start = tag_pos + b"<xmpGImg:image>".len();
        if let Some(end_rel) = find_subslice(&raw[content_start..], b"</xmpGImg:image>") {
            let b64_raw = String::from_utf8_lossy(&raw[content_start..content_start + end_rel]);
            let cleaned = b64_raw.replace("&#xA;", "\n").replace("&#xD;", "\r");
            if let Some(bytes) = decode_base64(&cleaned) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    return Some(img);
                }
            }
        }
    }

    None
}

pub fn parse_cdr_poster_and_stats(path: &Path) -> Result<(Vec<u8>, MeshStats), String> {
    let mut file = File::open(path).map_err(|e| format!("Ouverture CDR impossible: {}", e))?;
    let mut header = [0u8; 4];
    let n = file.read(&mut header).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(0));

    let mut page_count = 1u32;
    let mut preview_img: Option<image::DynamicImage> = None;

    // CorelDRAW X4+ (ZIP container starting with PK\x03\x04)
    if n == 4 && &header == b"PK\x03\x04" {
        if let Ok(mut archive) = ZipArchive::new(&mut file) {
            let mut candidate_names: Vec<String> = Vec::new();
            let mut pages_found = 0u32;
            for idx in 0..archive.len() {
                if let Ok(entry) = archive.by_index(idx) {
                    let name = entry.name().to_string();
                    let lower = name.to_ascii_lowercase();
                    if lower.starts_with("content/data/page") && lower.ends_with(".dat") {
                        pages_found += 1;
                    }
                    if (lower.contains("preview") || lower.contains("thumb"))
                        && (lower.ends_with(".png")
                            || lower.ends_with(".bmp")
                            || lower.ends_with(".jpg")
                            || lower.ends_with(".jpeg"))
                    {
                        candidate_names.push(name);
                    }
                }
            }
            if pages_found > 0 {
                page_count = pages_found;
            }
            // Prefer page1.png > thumbnail.png > thumbnail.bmp
            candidate_names.sort_by_key(|n| {
                let l = n.to_ascii_lowercase();
                if l.ends_with("page1.png") {
                    0
                } else if l.ends_with("thumbnail.png") {
                    1
                } else if l.ends_with(".png") {
                    2
                } else {
                    3
                }
            });

            for cname in candidate_names {
                if let Ok(mut entry) = archive.by_name(&cname) {
                    if let Some(bytes) =
                        crate::mesh::read_zip_entry_capped(&mut entry, crate::mesh::ZIP_IMAGE_MAX_BYTES)
                    {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            preview_img = Some(img);
                            break;
                        }
                    }
                }
            }
        }
    } else {
        // Legacy RIFF CDR container: scan up to 4 MB for embedded PNG/XMP preview
        let mut sample = vec![0u8; 0];
        let _ = file.take(4 * 1024 * 1024).read_to_end(&mut sample);
        preview_img = scan_embedded_png_or_jpeg(&sample);
    }

    let mut has_thumb = preview_img.is_some();
    let png = if let Some(img) = preview_img {
        frame_bitmap_into_poster_png(img)?
    } else if let Some(shell_png) = extract_windows_shell_thumbnail_png(path) {
        has_thumb = true;
        shell_png
    } else {
        render_technical_sheet_poster_png("CDR", "CORELDRAW", [0.0, 0.0], page_count)?
    };

    let stats = MeshStats {
        format_detail: "CorelDRAW (.cdr)".to_string(),
        triangle_count: 0,
        vertex_count: 0,
        dims_mm: [0.0, 0.0, 0.0],
        volume_cm3: 0.0,
        object_count: page_count.max(1),
        has_embedded_thumb: has_thumb,
        has_colors: true,
    };

    Ok((png, stats))
}

fn inspect_pdf_or_ps_header(path: &Path) -> ([f32; 2], u32, Option<image::DynamicImage>) {
    let Ok(mut file) = File::open(path) else {
        return ([0.0, 0.0], 1, None);
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let head_len = len.min(512 * 1024) as usize;
    let mut buf = vec![0u8; head_len];
    let _ = file.read_exact(&mut buf);

    if len > 512 * 1024 {
        let tail_len = (len - 512 * 1024).min(128 * 1024) as usize;
        let _ = file.seek(SeekFrom::End(-(tail_len as i64)));
        let mut tail = vec![0u8; tail_len];
        if file.read_exact(&mut tail).is_ok() {
            buf.push(b'\n');
            buf.extend_from_slice(&tail);
        }
    }

    let embedded = scan_embedded_png_or_jpeg(&buf);
    let text = String::from_utf8_lossy(&buf);

    // 1. Parse /MediaBox [ x0 y0 x1 y1 ] (PDF & AI)
    let mut dims_mm = [0.0f32, 0.0f32];
    if let Some(pos) = text.find("/MediaBox") {
        if let Some(b0_rel) = text[pos..].find('[') {
            let start = pos + b0_rel + 1;
            if let Some(b1_rel) = text[start..].find(']') {
                let nums: Vec<f32> = text[start..start + b1_rel]
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                if nums.len() >= 4 {
                    let w_pt = (nums[2] - nums[0]).abs();
                    let h_pt = (nums[3] - nums[1]).abs();
                    dims_mm = [w_pt * 25.4 / 72.0, h_pt * 25.4 / 72.0];
                }
            }
        }
    } else if let Some(pos) = text.find("%%BoundingBox:") {
        // EPS BoundingBox in points
        let after = &text[pos + "%%BoundingBox:".len()..];
        let line = after.lines().next().unwrap_or("");
        let nums: Vec<f32> = line
            .split_whitespace()
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if nums.len() >= 4 {
            let w_pt = (nums[2] - nums[0]).abs();
            let h_pt = (nums[3] - nums[1]).abs();
            dims_mm = [w_pt * 25.4 / 72.0, h_pt * 25.4 / 72.0];
        }
    }

    // 2. Count PDF pages (/Type /Page not followed by 's')
    let mut pages = 0u32;
    let mut search_from = 0usize;
    while let Some(rel) = text[search_from..].find("/Type") {
        let after_type = search_from + rel + 5;
        let rest = text[after_type..].trim_start();
        if let Some(after_page) = rest.strip_prefix("/Page") {
            let next_ch = after_page.chars().next().unwrap_or(' ');
            if !next_ch.is_ascii_alphabetic() {
                pages += 1;
            }
        }
        search_from = after_type;
    }

    (dims_mm, pages.max(1), embedded)
}

pub fn parse_pdf_ai_eps_poster_and_stats(
    path: &Path,
    ext: &str,
) -> Result<(Vec<u8>, MeshStats), String> {
    let (dims_mm, pages, embedded) = inspect_pdf_or_ps_header(path);

    let (badge, subtitle, detail) = match ext {
        "pdf" => ("PDF", "DOCUMENT PDF", "Document PDF"),
        "ai" => ("AI", "ILLUSTRATOR", "Adobe Illustrator (.ai)"),
        "eps" => ("EPS", "POSTSCRIPT", "Vecteur EPS"),
        _ => ("DOC", "DOCUMENT", "Document"),
    };

    let mut has_thumb = embedded.is_some();
    let png = if let Some(img) = embedded {
        frame_bitmap_into_poster_png(img)?
    } else if let Some(shell_png) = extract_windows_shell_thumbnail_png(path) {
        has_thumb = true;
        shell_png
    } else {
        render_technical_sheet_poster_png(badge, subtitle, dims_mm, pages)?
    };

    let stats = MeshStats {
        format_detail: detail.to_string(),
        triangle_count: 0,
        vertex_count: 0,
        dims_mm: [dims_mm[0], dims_mm[1], 0.0],
        volume_cm3: 0.0,
        object_count: pages,
        has_embedded_thumb: has_thumb,
        has_colors: true,
    };

    Ok((png, stats))
}

// ---------------------------------------------------------------------------
// Unified Entrypoints for LibraryManager (Poster + Interactive 2D SVG)
// ---------------------------------------------------------------------------

/// Generates a PNG poster (`image/png`) + `MeshStats` for all non-3D, non-SVG, non-raster-image formats.
/// (`.svg` is served directly via `inspect_and_prepare_svg` with `image/svg+xml`).
pub fn generate_cnc_laser_poster_png_and_stats(
    path: &Path,
    ext: &str,
) -> Result<(Vec<u8>, MeshStats), String> {
    match ext {
        "dxf" | "dxg" => {
            let (strokes, stats) = parse_dxf_file(path, ext)?;
            let lbl = if stats.dims_mm[0] > 0.05 || stats.dims_mm[1] > 0.05 {
                Some(format!("{:.1} X {:.1} MM", stats.dims_mm[0], stats.dims_mm[1]))
            } else {
                None
            };
            let badge = if ext == "dxg" { "DXG" } else { "DXF" };
            let png = render_strokes_poster_png(&strokes, true, badge, lbl.as_deref())?;
            Ok((png, stats))
        }
        "gcode" | "nc" | "tap" | "cnc" => {
            let (strokes, stats) = parse_gcode_file(path, ext)?;
            let lbl = if stats.dims_mm[0] > 0.05 || stats.dims_mm[1] > 0.05 {
                Some(format!("{:.1} X {:.1} MM", stats.dims_mm[0], stats.dims_mm[1]))
            } else {
                None
            };
            let png = render_strokes_poster_png(&strokes, true, "GCODE", lbl.as_deref())?;
            Ok((png, stats))
        }
        "lbrn2" | "lbrn" => parse_lightburn_poster_and_stats(path, ext),
        "xcs" => parse_xcs_poster_and_stats(path),
        "cdr" => parse_cdr_poster_and_stats(path),
        "pdf" | "ai" | "eps" => parse_pdf_ai_eps_poster_and_stats(path, ext),
        _ => Err(format!("Extension non prise en charge pour affiche CNC/Laser: {}", ext)),
    }
}

/// Generates an interactive vector `<svg>` (`image/svg+xml`) for `.dxf`, `.dxg`, `.gcode`, `.nc`, `.tap`, `.cnc`
/// (and sanitizes `.svg` directly).
pub fn generate_interactive_vector_svg(path: &Path, ext: &str) -> Result<(Vec<u8>, MeshStats), String> {
    match ext {
        "svg" => inspect_and_prepare_svg(path),
        "dxf" | "dxg" => {
            let (strokes, stats) = parse_dxf_file(path, ext)?;
            let svg = strokes_to_interactive_svg(&strokes, true);
            Ok((svg.into_bytes(), stats))
        }
        "gcode" | "nc" | "tap" | "cnc" => {
            let (strokes, stats) = parse_gcode_file(path, ext)?;
            let svg = strokes_to_interactive_svg(&strokes, true);
            Ok((svg.into_bytes(), stats))
        }
        _ => Err(format!("Aperçu vectoriel SVG non applicable à .{}", ext)),
    }
}

#[allow(dead_code)]
fn _keep_cursor_import(_: Cursor<&[u8]>) {}
