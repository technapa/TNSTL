use crate::mesh::ParsedMesh;
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;

const OUT_W: usize = 320;
const OUT_H: usize = 320;
const SS: usize = 2;
const FB_W: usize = OUT_W * SS;
const FB_H: usize = OUT_H * SS;

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = dot3(a, a).sqrt();
    if l > 1e-8 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Pure-Rust 2x-SSAA Z-Buffer Studio 3D Poster Rasterizer.
/// Renders any STL/3MF mesh in ~4-10 ms into a crisp 320x320 PNG poster.
pub fn render_mesh_poster_png(mesh: &ParsedMesh, base_rgb: Option<[u8; 3]>) -> Result<Vec<u8>, String> {
    let mut color_fb = vec![[0u8; 4]; FB_W * FB_H];
    let mut z_fb = vec![f32::INFINITY; FB_W * FB_H];

    // 1. Clean CAD Studio background gradient + soft ground shadow ellipse
    let scx = FB_W as f32 * 0.5;
    let scy = FB_H as f32 * 0.72;
    let srx = FB_W as f32 * 0.34;
    let sry = FB_H as f32 * 0.11;

    for y in 0..FB_H {
        let ty = y as f32 / (FB_H - 1) as f32;
        let bg_r = (246.0 - ty * 17.0) as f32;
        let bg_g = (248.0 - ty * 16.0) as f32;
        let bg_b = (252.0 - ty * 13.0) as f32;

        let dy = (y as f32 - scy) / sry;
        let dy2 = dy * dy;

        for x in 0..FB_W {
            let mut r = bg_r;
            let mut g = bg_g;
            let mut b = bg_b;

            if dy2 < 1.0 {
                let dx = (x as f32 - scx) / srx;
                let d2 = dx * dx + dy2;
                if d2 < 1.0 {
                    let shadow = (1.0 - d2) * (1.0 - d2) * 0.11;
                    r *= 1.0 - shadow;
                    g *= 1.0 - shadow;
                    b *= 1.0 - shadow * 0.85;
                }
            }

            color_fb[y * FB_W + x] = [r as u8, g as u8, b as u8, 255];
        }
    }

    // 2. Z-up 3/4 isometric-perspective CAD camera framing
    let center = [
        0.5 * (mesh.min[0] + mesh.max[0]),
        0.5 * (mesh.min[1] + mesh.max[1]),
        0.5 * (mesh.min[2] + mesh.max[2]),
    ];

    // Azimuth -48 deg (front-right view in Z-up right-handed), elevation 27 deg
    let az: f32 = -48.0f32.to_radians();
    let el: f32 = 27.0f32.to_radians();
    let eye_dir = norm3([
        el.cos() * az.cos(),
        el.cos() * az.sin(),
        el.sin(),
    ]);
    let world_up = [0.0f32, 0.0, 1.0];
    let cam_right = norm3(cross3(world_up, eye_dir));
    let cam_up = norm3(cross3(eye_dir, cam_right));

    // Measure exact projected 2D extents in camera basis with mild perspective
    let diag = ((mesh.stats.dims_mm[0].powi(2)
        + mesh.stats.dims_mm[1].powi(2)
        + mesh.stats.dims_mm[2].powi(2))
    .sqrt())
    .max(1e-3);
    let cam_dist = diag * 2.4;

    let project_cam = |p: [f32; 3]| -> (f32, f32, f32) {
        let rel = [p[0] - center[0], p[1] - center[1], p[2] - center[2]];
        let cx = dot3(rel, cam_right);
        let cy = dot3(rel, cam_up);
        let cz = cam_dist - dot3(rel, eye_dir); // positive depth from camera
        let persp = cam_dist / cz.max(diag * 0.25);
        (cx * persp, cy * persp, cz)
    };

    // Sample vertices (up to ~12,000 triangles) to get tight screen-space bounding box
    let total_tris = mesh.triangles.len();
    let sample_step = (total_tris / 12000).max(1);
    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    let mut v_min = f32::INFINITY;
    let mut v_max = f32::NEG_INFINITY;

    let mut s_idx = 0;
    while s_idx < total_tris {
        for p in &mesh.triangles[s_idx].v {
            let (u, v, _) = project_cam(*p);
            if u < u_min {
                u_min = u;
            }
            if u > u_max {
                u_max = u;
            }
            if v < v_min {
                v_min = v;
            }
            if v > v_max {
                v_max = v;
            }
        }
        s_idx += sample_step;
    }

    let span_u = (u_max - u_min).max(1e-4);
    let span_v = (v_max - v_min).max(1e-4);
    let mid_u = 0.5 * (u_min + u_max);
    let mid_v = 0.5 * (v_min + v_max);
    let fit_px = (FB_W as f32 * 0.80) / span_u.max(span_v);

    // 3-point studio lighting in world space (tied to camera basis so every orientation reads crisply)
    let key_dir = norm3([
        eye_dir[0] * 0.45 - cam_right[0] * 0.55 + cam_up[0] * 0.72,
        eye_dir[1] * 0.45 - cam_right[1] * 0.55 + cam_up[1] * 0.72,
        eye_dir[2] * 0.45 - cam_right[2] * 0.55 + cam_up[2] * 0.72,
    ]);
    let fill_dir = norm3([
        eye_dir[0] * 0.50 + cam_right[0] * 0.70 - cam_up[0] * 0.20,
        eye_dir[1] * 0.50 + cam_right[1] * 0.70 - cam_up[1] * 0.20,
        eye_dir[2] * 0.50 + cam_right[2] * 0.70 - cam_up[2] * 0.20,
    ]);
    let half_vec = norm3([
        key_dir[0] + eye_dir[0],
        key_dir[1] + eye_dir[1],
        key_dir[2] + eye_dir[2],
    ]);

    let default_mat = base_rgb.unwrap_or([86, 130, 182]); // Sober CAD Steel Blue

    // Stride-cap only truly astronomical meshes (>1.2M triangles) for <15ms thumbnail latency
    let rast_step = if total_tris > 1_200_000 {
        total_tris / 900_000
    } else {
        1
    };

    let half_w = FB_W as f32 * 0.5;
    let half_h = FB_H as f32 * 0.505;

    let mut t_idx = 0;
    while t_idx < total_tris {
        let tri = &mesh.triangles[t_idx];
        t_idx += rast_step;

        let (u0, v0, z0) = project_cam(tri.v[0]);
        let (u1, v1, z1) = project_cam(tri.v[1]);
        let (u2, v2, z2) = project_cam(tri.v[2]);

        let sx0 = half_w + (u0 - mid_u) * fit_px;
        let sy0 = half_h - (v0 - mid_v) * fit_px;
        let sx1 = half_w + (u1 - mid_u) * fit_px;
        let sy1 = half_h - (v1 - mid_v) * fit_px;
        let sx2 = half_w + (u2 - mid_u) * fit_px;
        let sy2 = half_h - (v2 - mid_v) * fit_px;

        let area = (sx1 - sx0) * (sy2 - sy0) - (sy1 - sy0) * (sx2 - sx0);
        if area.abs() < 1e-4 {
            continue;
        }

        // Double-sided normal alignment toward viewer so flipped-normal STLs still look clean
        let mut n = tri.normal;
        if dot3(n, eye_dir) < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }

        let ndotl_key = dot3(n, key_dir).max(0.0);
        let ndotl_fill = dot3(n, fill_dir).max(0.0);
        let hemi = 0.5 + 0.5 * n[2]; // Z-up sky hemisphere
        let ndoth = dot3(n, half_vec).max(0.0);
        let spec = ndoth.powi(24) * 0.22;
        let fresnel_rim = (1.0 - dot3(n, eye_dir).abs()).powi(3) * 0.14;

        let base = if tri.has_color { tri.color } else { default_mat };
        let light = 0.26 + 0.14 * hemi + 0.54 * ndotl_key + 0.20 * ndotl_fill;

        let shade_r = ((base[0] as f32 * light) + (spec + fresnel_rim) * 255.0).clamp(0.0, 255.0) as u8;
        let shade_g = ((base[1] as f32 * light) + (spec + fresnel_rim) * 255.0).clamp(0.0, 255.0) as u8;
        let shade_b = ((base[2] as f32 * light) + (spec + fresnel_rim * 1.05) * 255.0).clamp(0.0, 255.0) as u8;

        let min_x = sx0.min(sx1).min(sx2).floor().max(0.0) as usize;
        let max_x = sx0.max(sx1).max(sx2).ceil().min((FB_W - 1) as f32) as usize;
        let min_y = sy0.min(sy1).min(sy2).floor().max(0.0) as usize;
        let max_y = sy0.max(sy1).max(sy2).ceil().min((FB_H - 1) as f32) as usize;

        if min_x > max_x || min_y > max_y {
            continue;
        }

        let inv_area = 1.0 / area;

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            let row_off = py * FB_W;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let w0 = ((sx1 - fx) * (sy2 - fy) - (sy1 - fy) * (sx2 - fx)) * inv_area;
                let w1 = ((sx2 - fx) * (sy0 - fy) - (sy2 - fy) * (sx0 - fx)) * inv_area;
                let w2 = 1.0 - w0 - w1;

                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    let z = w0 * z0 + w1 * z1 + w2 * z2;
                    let idx = row_off + px;
                    if z < z_fb[idx] {
                        z_fb[idx] = z;
                        color_fb[idx] = [shade_r, shade_g, shade_b, 255];
                    }
                }
            }
        }
    }

    // 3. 2x2 Box-Filter Downsample to crisp anti-aliased 320x320 PNG
    let mut img = RgbaImage::new(OUT_W as u32, OUT_H as u32);
    for oy in 0..OUT_H {
        let sy = oy * 2;
        for ox in 0..OUT_W {
            let sx = ox * 2;
            let c00 = color_fb[sy * FB_W + sx];
            let c10 = color_fb[sy * FB_W + sx + 1];
            let c01 = color_fb[(sy + 1) * FB_W + sx];
            let c11 = color_fb[(sy + 1) * FB_W + sx + 1];

            let r = ((c00[0] as u16 + c10[0] as u16 + c01[0] as u16 + c11[0] as u16 + 2) >> 2) as u8;
            let g = ((c00[1] as u16 + c10[1] as u16 + c01[1] as u16 + c11[1] as u16 + 2) >> 2) as u8;
            let b = ((c00[2] as u16 + c10[2] as u16 + c01[2] as u16 + c11[2] as u16 + 2) >> 2) as u8;
            img.put_pixel(ox as u32, oy as u32, image::Rgba([r, g, b, 255]));
        }
    }

    let mut png_bytes = Vec::with_capacity(48_000);
    img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|e| format!("Encodage PNG impossible: {}", e))?;
    Ok(png_bytes)
}
