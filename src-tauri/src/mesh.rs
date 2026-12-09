use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use zip::ZipArchive;

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    pub v: [[f32; 3]; 3],
    pub normal: [f32; 3],
    pub color: [u8; 3],
    pub has_color: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct MeshStats {
    pub format_detail: String,
    pub triangle_count: u32,
    pub vertex_count: u32,
    pub dims_mm: [f32; 3],
    pub volume_cm3: f32,
    pub object_count: u32,
    pub has_embedded_thumb: bool,
    pub has_colors: bool,
}

pub struct ParsedMesh {
    pub triangles: Vec<Triangle>,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub stats: MeshStats,
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn compute_face_normal(v0: [f32; 3], v1: [f32; 3], v2: [f32; 3]) -> [f32; 3] {
    let e1 = sub3(v1, v0);
    let e2 = sub3(v2, v0);
    let n = cross3(e1, e2);
    let len_sq = dot3(n, n);
    if len_sq > 1e-18 && len_sq.is_finite() {
        let inv = 1.0 / len_sq.sqrt();
        [n[0] * inv, n[1] * inv, n[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[inline]
fn valid_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn finalize_mesh(
    triangles: Vec<Triangle>,
    format_detail: &str,
    vertex_count_override: Option<u32>,
    object_count: u32,
    has_embedded_thumb: bool,
) -> Result<ParsedMesh, String> {
    if triangles.is_empty() {
        return Err("Aucun triangle valide dans le modèle 3D".to_string());
    }

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut signed_vol6: f64 = 0.0;
    let mut any_color = false;

    for t in &triangles {
        if t.has_color {
            any_color = true;
        }
        for p in &t.v {
            for k in 0..3 {
                if p[k] < min[k] {
                    min[k] = p[k];
                }
                if p[k] > max[k] {
                    max[k] = p[k];
                }
            }
        }
        let v0 = [t.v[0][0] as f64, t.v[0][1] as f64, t.v[0][2] as f64];
        let v1 = [t.v[1][0] as f64, t.v[1][1] as f64, t.v[1][2] as f64];
        let v2 = [t.v[2][0] as f64, t.v[2][1] as f64, t.v[2][2] as f64];
        let cx = v1[1] * v2[2] - v1[2] * v2[1];
        let cy = v1[2] * v2[0] - v1[0] * v2[2];
        let cz = v1[0] * v2[1] - v1[1] * v2[0];
        let det = v0[0] * cx + v0[1] * cy + v0[2] * cz;
        if det.is_finite() {
            signed_vol6 += det;
        }
    }

    if !min[0].is_finite() || !max[0].is_finite() {
        min = [0.0; 3];
        max = [0.0; 3];
    }

    let dims_mm = [
        (max[0] - min[0]).max(0.0),
        (max[1] - min[1]).max(0.0),
        (max[2] - min[2]).max(0.0),
    ];
    // 1 cm³ = 1000 mm³
    let volume_cm3 = ((signed_vol6.abs() / 6.0) / 1000.0) as f32;
    let tri_count = triangles.len() as u32;
    let vertex_count = vertex_count_override.unwrap_or(tri_count.saturating_mul(3));

    Ok(ParsedMesh {
        triangles,
        min,
        max,
        stats: MeshStats {
            format_detail: format_detail.to_string(),
            triangle_count: tri_count,
            vertex_count,
            dims_mm,
            volume_cm3: if volume_cm3.is_finite() { volume_cm3 } else { 0.0 },
            object_count: object_count.max(1),
            has_embedded_thumb,
            has_colors: any_color,
        },
    })
}

pub fn parse_mesh_file(path: &Path) -> Result<ParsedMesh, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "stl" => parse_stl_file(path),
        "3mf" => parse_3mf_file(path),
        _ => Err(format!("Format non supporté: .{}", ext)),
    }
}

fn parse_stl_file(path: &Path) -> Result<ParsedMesh, String> {
    let mut f = File::open(path).map_err(|e| format!("Lecture STL impossible: {}", e))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)
        .map_err(|e| format!("Lecture STL impossible: {}", e))?;

    if bytes.len() < 15 {
        return Err("Fichier STL trop court".to_string());
    }

    if bytes.len() >= 84 {
        let declared_tris = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        let expected_len = 84usize.saturating_add(declared_tris.saturating_mul(50));
        let starts_solid = bytes.len() >= 5
            && bytes[0..5].eq_ignore_ascii_case(b"solid")
            && (bytes[5].is_ascii_whitespace() || bytes[5] == 0);

        // Exact binary size match (or padded by <= 2 bytes) always wins, even if header starts with "solid"
        if declared_tris > 0 && bytes.len() >= expected_len && bytes.len() <= expected_len + 2 {
            if let Ok(mesh) = parse_binary_stl_bytes(&bytes, declared_tris) {
                return Ok(mesh);
            }
        }

        if !starts_solid {
            let max_possible = (bytes.len() - 84) / 50;
            let count = if declared_tris > 0 && declared_tris <= max_possible {
                declared_tris
            } else {
                max_possible
            };
            if count > 0 {
                if let Ok(mesh) = parse_binary_stl_bytes(&bytes, count) {
                    return Ok(mesh);
                }
            }
        }
    }

    // Try ASCII STL, fallback to Binary STL if ASCII yields nothing
    if let Ok(mesh) = parse_ascii_stl_bytes(&bytes) {
        return Ok(mesh);
    }

    if bytes.len() >= 134 {
        let max_possible = (bytes.len() - 84) / 50;
        return parse_binary_stl_bytes(&bytes, max_possible);
    }

    Err("Format STL non reconnu ou vide".to_string())
}

fn parse_binary_stl_bytes(bytes: &[u8], tri_count: usize) -> Result<ParsedMesh, String> {
    let available = (bytes.len().saturating_sub(84)) / 50;
    let count = tri_count.min(available);
    if count == 0 {
        return Err("STL binaire vide".to_string());
    }

    let mut triangles = Vec::with_capacity(count);
    let mut offset = 84usize;

    for _ in 0..count {
        let chunk = &bytes[offset..offset + 50];
        offset += 50;

        let read_f32 = |pos: usize| -> f32 {
            f32::from_le_bytes([chunk[pos], chunk[pos + 1], chunk[pos + 2], chunk[pos + 3]])
        };

        let n_raw = [read_f32(0), read_f32(4), read_f32(8)];
        let v0 = [read_f32(12), read_f32(16), read_f32(20)];
        let v1 = [read_f32(24), read_f32(28), read_f32(32)];
        let v2 = [read_f32(36), read_f32(40), read_f32(44)];

        if !valid_vec3(v0) || !valid_vec3(v1) || !valid_vec3(v2) {
            continue;
        }

        let n_len_sq = dot3(n_raw, n_raw);
        let normal = if valid_vec3(n_raw) && n_len_sq > 0.25 && n_len_sq < 4.0 {
            let inv = 1.0 / n_len_sq.sqrt();
            [n_raw[0] * inv, n_raw[1] * inv, n_raw[2] * inv]
        } else {
            compute_face_normal(v0, v1, v2)
        };

        triangles.push(Triangle {
            v: [v0, v1, v2],
            normal,
            color: [104, 144, 184],
            has_color: false,
        });
    }

    finalize_mesh(triangles, "STL Binaire", None, 1, false)
}

fn parse_ascii_stl_bytes(bytes: &[u8]) -> Result<ParsedMesh, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Non UTF-8 ASCII STL".to_string())?;
    let mut triangles = Vec::new();
    let mut current_verts = [[0.0f32; 3]; 3];
    let mut v_idx = 0usize;

    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.len() > 6 && trimmed[..6].eq_ignore_ascii_case("vertex") {
            let mut nums = trimmed[6..].split_ascii_whitespace();
            if let (Some(sx), Some(sy), Some(sz)) = (nums.next(), nums.next(), nums.next()) {
                if let (Ok(x), Ok(y), Ok(z)) = (sx.parse::<f32>(), sy.parse::<f32>(), sz.parse::<f32>()) {
                    let pt = [x, y, z];
                    if valid_vec3(pt) && v_idx < 3 {
                        current_verts[v_idx] = pt;
                        v_idx += 1;
                        if v_idx == 3 {
                            let normal = compute_face_normal(
                                current_verts[0],
                                current_verts[1],
                                current_verts[2],
                            );
                            triangles.push(Triangle {
                                v: current_verts,
                                normal,
                                color: [104, 144, 184],
                                has_color: false,
                            });
                            v_idx = 0;
                        }
                    }
                }
            }
        } else if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("endloop") {
            v_idx = 0;
        }
    }

    finalize_mesh(triangles, "STL ASCII", None, 1, false)
}

// ======================= 3MF EMBEDDED THUMBNAIL & GEOMETRY PARSER =======================

/// Plafond de décompression d'une image d'aperçu contenue dans une archive (anti « bombe de décompression »).
pub(crate) const ZIP_IMAGE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Plafond de décompression d'un fichier `.model` 3MF (aucun modèle réel n'approche cette taille).
pub(crate) const ZIP_MODEL_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Lit une entrée d'archive sans jamais décompresser plus de `cap` octets.
/// La taille annoncée dans l'en-tête ZIP n'est pas fiable : seul le volume réellement lu compte.
pub(crate) fn read_zip_entry_capped<R: Read>(entry: &mut R, cap: u64) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    entry.take(cap + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > cap {
        return None;
    }
    Some(buf)
}

pub fn extract_3mf_embedded_thumbnail(path: &Path) -> Option<(Vec<u8>, String)> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;

    let priority_candidates = [
        "Metadata/thumbnail.png",
        "Metadata/thumbnail.jpg",
        "Metadata/thumbnail.jpeg",
        "Metadata/plate_1.png",
        "Auxiliaries/.thumbnails/thumbnail_3mf.png",
        "Auxiliaries/.thumbnails/thumbnail_middle.png",
        "3D/Metadata/thumbnail.png",
    ];

    for name in &priority_candidates {
        if let Ok(mut entry) = archive.by_name(name) {
            if entry.size() > 128 && entry.size() < 15_000_000 {
                if let Some(buf) = read_zip_entry_capped(&mut entry, ZIP_IMAGE_MAX_BYTES) {
                    let ext = Path::new(name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("png")
                        .to_ascii_lowercase();
                    return Some((buf, ext));
                }
            }
        }
    }

    // Fallback scan for any image inside Metadata or thumbnails folder
    let mut best_idx: Option<(usize, u64, String)> = None;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().replace('\\', "/");
            let lower = name.to_ascii_lowercase();
            let is_img = lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".webp");
            let is_thumb_like = lower.contains("thumb")
                || lower.starts_with("metadata/plate_")
                || lower.contains("preview");
            let is_ignored = lower.contains("top_") || lower.contains("pick_") || lower.contains("calib");
            if is_img && is_thumb_like && !is_ignored && entry.size() > 200 && entry.size() < 15_000_000 {
                let size = entry.size();
                if best_idx.as_ref().map_or(true, |b| size > b.1) {
                    let ext = Path::new(&lower)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("png")
                        .to_string();
                    best_idx = Some((i, size, ext));
                }
            }
        }
    }

    if let Some((idx, _size, ext)) = best_idx {
        if let Ok(mut entry) = archive.by_index(idx) {
            if let Some(buf) = read_zip_entry_capped(&mut entry, ZIP_IMAGE_MAX_BYTES) {
                return Some((buf, ext));
            }
        }
    }

    None
}

type Mat3x4 = [f32; 12]; // 3MF: m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32

const IDENTITY_MAT: Mat3x4 = [
    1.0, 0.0, 0.0, // row 0
    0.0, 1.0, 0.0, // row 1
    0.0, 0.0, 1.0, // row 2
    0.0, 0.0, 0.0, // row 3 (tx, ty, tz)
];

fn parse_transform(s: &str) -> Mat3x4 {
    let mut vals = [0.0f32; 12];
    let mut count = 0;
    for part in s.split_ascii_whitespace() {
        if count < 12 {
            if let Ok(v) = part.parse::<f32>() {
                if v.is_finite() {
                    vals[count] = v;
                    count += 1;
                }
            }
        }
    }
    if count == 12 {
        vals
    } else {
        IDENTITY_MAT
    }
}

#[inline]
fn apply_mat(m: &Mat3x4, p: [f32; 3]) -> [f32; 3] {
    [
        p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
        p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
        p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
    ]
}

fn mul_mat(parent: &Mat3x4, local: &Mat3x4) -> Mat3x4 {
    // Row-vector convention: p' = (p * local) * parent
    let mut out = [0.0f32; 12];
    for r in 0..3 {
        for c in 0..3 {
            out[r * 3 + c] = local[r * 3] * parent[c]
                + local[r * 3 + 1] * parent[3 + c]
                + local[r * 3 + 2] * parent[6 + c];
        }
    }
    let t = apply_mat(parent, [local[9], local[10], local[11]]);
    out[9] = t[0];
    out[10] = t[1];
    out[11] = t[2];
    out
}

fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let clean = s.trim().trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
        Some([r, g, b])
    } else {
        None
    }
}

#[derive(Default)]
struct RawTriRef {
    v1: u32,
    v2: u32,
    v3: u32,
    color: Option<[u8; 3]>,
}

#[derive(Default)]
struct ComponentRef {
    model_path: Option<String>,
    object_id: String,
    transform: Mat3x4,
}

#[derive(Default)]
struct ModelObject {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<RawTriRef>,
    components: Vec<ComponentRef>,
    default_color: Option<[u8; 3]>,
}

#[derive(Default)]
struct BuildItem {
    object_id: String,
    model_path: Option<String>,
    transform: Mat3x4,
}

#[derive(Default)]
struct ModelDocument {
    unit_scale: f32,
    objects: HashMap<String, ModelObject>,
    build_items: Vec<BuildItem>,
}

fn normalize_zip_path(p: &str) -> String {
    p.trim().trim_start_matches('/').replace('\\', "/")
}

fn unit_to_mm(unit: &str) -> f32 {
    match unit.trim().to_ascii_lowercase().as_str() {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        _ => 1.0,
    }
}

fn parse_3mf_model_xml(xml_bytes: &[u8]) -> ModelDocument {
    let mut reader = Reader::from_reader(xml_bytes);
    reader.config_mut().trim_text(true);

    let mut doc = ModelDocument {
        unit_scale: 1.0,
        objects: HashMap::new(),
        build_items: Vec::new(),
    };

    let mut palettes: HashMap<String, Vec<[u8; 3]>> = HashMap::new();
    let mut current_palette_id: Option<String> = None;
    let mut current_obj_id: Option<String> = None;
    let mut current_obj = ModelObject::default();
    let mut in_build = false;
    let mut buf = Vec::new();

    loop {
        let ev = reader.read_event_into(&mut buf);
        let is_empty_tag = matches!(ev, Ok(Event::Empty(_)));
        match ev {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qname = e.name();
                let local = qname
                    .as_ref()
                    .rsplit(|&b| b == b':')
                    .next()
                    .unwrap_or(qname.as_ref());

                match local {
                    b"model" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref().ends_with(b"unit") {
                                if let Ok(s) = std::str::from_utf8(&attr.value) {
                                    doc.unit_scale = unit_to_mm(s);
                                }
                            }
                        }
                    }
                    b"basematerials" | b"colorgroup" => {
                        if !is_empty_tag {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"id" {
                                    if let Ok(id) = std::str::from_utf8(&attr.value) {
                                        current_palette_id = Some(id.to_string());
                                        palettes.entry(id.to_string()).or_default();
                                    }
                                }
                            }
                        }
                    }
                    b"base" | b"color" => {
                        if let Some(ref pid) = current_palette_id {
                            for attr in e.attributes().flatten() {
                                let k = attr.key.as_ref();
                                if k == b"displaycolor" || k == b"color" {
                                    if let Ok(val) = std::str::from_utf8(&attr.value) {
                                        if let Some(rgb) = parse_hex_color(val) {
                                            if let Some(vec) = palettes.get_mut(pid) {
                                                vec.push(rgb);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"object" => {
                        if !is_empty_tag {
                            let mut oid = None;
                            let mut pid = None;
                            let mut pindex: Option<usize> = None;
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"id" => oid = std::str::from_utf8(&attr.value).ok().map(String::from),
                                    b"pid" => pid = std::str::from_utf8(&attr.value).ok().map(String::from),
                                    b"pindex" => {
                                        pindex = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                    }
                                    _ => {}
                                }
                            }
                            current_obj_id = oid;
                            current_obj = ModelObject::default();
                            if let (Some(p), Some(idx)) = (pid, pindex) {
                                current_obj.default_color =
                                    palettes.get(&p).and_then(|v| v.get(idx).copied());
                            }
                        }
                    }
                    b"vertex" => {
                        if current_obj_id.is_some() {
                            let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"x" => {
                                        x = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0.0)
                                    }
                                    b"y" => {
                                        y = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0.0)
                                    }
                                    b"z" => {
                                        z = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0.0)
                                    }
                                    _ => {}
                                }
                            }
                            current_obj.vertices.push([x, y, z]);
                        }
                    }
                    b"triangle" => {
                        if current_obj_id.is_some() {
                            let (mut v1, mut v2, mut v3) = (0u32, 0u32, 0u32);
                            let mut pid: Option<String> = None;
                            let mut p1: Option<usize> = None;
                            let mut paint_color: Option<[u8; 3]> = None;

                            for attr in e.attributes().flatten() {
                                let k = attr.key.as_ref();
                                match k {
                                    b"v1" => {
                                        v1 = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0)
                                    }
                                    b"v2" => {
                                        v2 = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0)
                                    }
                                    b"v3" => {
                                        v3 = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0)
                                    }
                                    b"pid" => {
                                        pid = std::str::from_utf8(&attr.value).ok().map(String::from)
                                    }
                                    b"p1" => {
                                        p1 = std::str::from_utf8(&attr.value)
                                            .ok()
                                            .and_then(|s| s.parse().ok())
                                    }
                                    b"paint_color" => {
                                        // Bambu / OrcaSlicer extruder paint hint
                                        if let Ok(s) = std::str::from_utf8(&attr.value) {
                                            if !s.is_empty() && s != "0" {
                                                paint_color = Some(match s {
                                                    "4" => [234, 103, 12],
                                                    "8" => [36, 130, 214],
                                                    "C" | "c" => [48, 164, 108],
                                                    _ => [218, 92, 68],
                                                });
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            let resolved_color = pid
                                .and_then(|p| palettes.get(&p).and_then(|v| p1.and_then(|i| v.get(i).copied())))
                                .or(paint_color)
                                .or(current_obj.default_color);
                            current_obj.triangles.push(RawTriRef {
                                v1,
                                v2,
                                v3,
                                color: resolved_color,
                            });
                        }
                    }
                    b"component" => {
                        if current_obj_id.is_some() {
                            let mut comp = ComponentRef {
                                model_path: None,
                                object_id: String::new(),
                                transform: IDENTITY_MAT,
                            };
                            for attr in e.attributes().flatten() {
                                let k = attr.key.as_ref();
                                if k == b"objectid" {
                                    comp.object_id =
                                        std::str::from_utf8(&attr.value).unwrap_or("").to_string();
                                } else if k == b"transform" {
                                    if let Ok(s) = std::str::from_utf8(&attr.value) {
                                        comp.transform = parse_transform(s);
                                    }
                                } else if k.ends_with(b"path") {
                                    if let Ok(s) = std::str::from_utf8(&attr.value) {
                                        comp.model_path = Some(normalize_zip_path(s));
                                    }
                                }
                            }
                            if !comp.object_id.is_empty() {
                                current_obj.components.push(comp);
                            }
                        }
                    }
                    b"build" => {
                        in_build = true;
                    }
                    b"item" => {
                        if in_build {
                            let mut bi = BuildItem {
                                object_id: String::new(),
                                model_path: None,
                                transform: IDENTITY_MAT,
                            };
                            for attr in e.attributes().flatten() {
                                let k = attr.key.as_ref();
                                if k == b"objectid" {
                                    bi.object_id =
                                        std::str::from_utf8(&attr.value).unwrap_or("").to_string();
                                } else if k == b"transform" {
                                    if let Ok(s) = std::str::from_utf8(&attr.value) {
                                        bi.transform = parse_transform(s);
                                    }
                                } else if k.ends_with(b"path") {
                                    if let Ok(s) = std::str::from_utf8(&attr.value) {
                                        bi.model_path = Some(normalize_zip_path(s));
                                    }
                                }
                            }
                            if !bi.object_id.is_empty() {
                                doc.build_items.push(bi);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let qname = e.name();
                let local = qname
                    .as_ref()
                    .rsplit(|&b| b == b':')
                    .next()
                    .unwrap_or(qname.as_ref());
                match local {
                    b"object" => {
                        if let Some(oid) = current_obj_id.take() {
                            doc.objects.insert(oid, std::mem::take(&mut current_obj));
                        }
                    }
                    b"basematerials" | b"colorgroup" => {
                        current_palette_id = None;
                    }
                    b"build" => {
                        in_build = false;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    if let Some(oid) = current_obj_id.take() {
        doc.objects.insert(oid, current_obj);
    }

    doc
}

fn instantiate_3mf_object(
    docs: &HashMap<String, ModelDocument>,
    doc_path: &str,
    obj_id: &str,
    world_mat: &Mat3x4,
    scale: f32,
    depth: u32,
    out_tris: &mut Vec<Triangle>,
    total_verts: &mut u32,
) {
    if depth > 12 {
        return;
    }
    let Some(doc) = docs.get(doc_path) else {
        return;
    };
    let Some(obj) = doc.objects.get(obj_id) else {
        return;
    };

    let effective_scale = if depth == 0 { doc.unit_scale } else { scale };
    *total_verts = total_verts.saturating_add(obj.vertices.len() as u32);

    for t in &obj.triangles {
        let (i0, i1, i2) = (t.v1 as usize, t.v2 as usize, t.v3 as usize);
        if i0 < obj.vertices.len() && i1 < obj.vertices.len() && i2 < obj.vertices.len() {
            let p0 = apply_mat(world_mat, obj.vertices[i0]);
            let p1 = apply_mat(world_mat, obj.vertices[i1]);
            let p2 = apply_mat(world_mat, obj.vertices[i2]);
            let v0 = [p0[0] * effective_scale, p0[1] * effective_scale, p0[2] * effective_scale];
            let v1 = [p1[0] * effective_scale, p1[1] * effective_scale, p1[2] * effective_scale];
            let v2 = [p2[0] * effective_scale, p2[1] * effective_scale, p2[2] * effective_scale];
            if valid_vec3(v0) && valid_vec3(v1) && valid_vec3(v2) {
                let normal = compute_face_normal(v0, v1, v2);
                let (color, has_color) = match t.color {
                    Some(c) => (c, true),
                    None => ([104, 144, 184], false),
                };
                out_tris.push(Triangle {
                    v: [v0, v1, v2],
                    normal,
                    color,
                    has_color,
                });
            }
        }
    }

    for comp in &obj.components {
        let target_doc = comp.model_path.as_deref().unwrap_or(doc_path);
        let child_mat = mul_mat(world_mat, &comp.transform);
        instantiate_3mf_object(
            docs,
            target_doc,
            &comp.object_id,
            &child_mat,
            effective_scale,
            depth + 1,
            out_tris,
            total_verts,
        );
    }
}

fn parse_3mf_file(path: &Path) -> Result<ParsedMesh, String> {
    let has_thumb = extract_3mf_embedded_thumbnail(path).is_some();
    let file = File::open(path).map_err(|e| format!("Ouverture 3MF impossible: {}", e))?;
    let mut archive =
        ZipArchive::new(BufReader::new(file)).map_err(|e| format!("Archive 3MF invalide: {}", e))?;

    let mut docs: HashMap<String, ModelDocument> = HashMap::new();
    let mut root_model_path: Option<String> = None;

    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let norm_name = normalize_zip_path(entry.name());
        if norm_name.to_ascii_lowercase().ends_with(".model") {
            if let Some(xml_bytes) = read_zip_entry_capped(&mut entry, ZIP_MODEL_MAX_BYTES) {
                let is_root = norm_name.eq_ignore_ascii_case("3D/3dmodel.model")
                    || (!norm_name.to_ascii_lowercase().contains("/objects/")
                        && root_model_path.is_none());
                if is_root {
                    root_model_path = Some(norm_name.clone());
                }
                let parsed = parse_3mf_model_xml(&xml_bytes);
                docs.insert(norm_name, parsed);
            }
        }
    }

    if docs.is_empty() {
        return Err("Aucun fichier .model trouvé dans l'archive 3MF".to_string());
    }

    let root_key = root_model_path
        .or_else(|| docs.keys().next().cloned())
        .unwrap();

    let mut triangles = Vec::new();
    let mut total_verts = 0u32;
    let mut object_count = 0u32;

    if let Some(root_doc) = docs.get(&root_key) {
        for item in &root_doc.build_items {
            let target_doc = item.model_path.as_deref().unwrap_or(&root_key);
            instantiate_3mf_object(
                &docs,
                target_doc,
                &item.object_id,
                &item.transform,
                root_doc.unit_scale,
                0,
                &mut triangles,
                &mut total_verts,
            );
            object_count += 1;
        }
    }

    // Fallback if build section didn't instantiate triangles directly
    if triangles.is_empty() {
        for (doc_key, doc) in &docs {
            for (oid, obj) in &doc.objects {
                if !obj.triangles.is_empty() {
                    instantiate_3mf_object(
                        &docs,
                        doc_key,
                        oid,
                        &IDENTITY_MAT,
                        doc.unit_scale,
                        0,
                        &mut triangles,
                        &mut total_verts,
                    );
                    object_count += 1;
                }
            }
        }
    }

    finalize_mesh(
        triangles,
        "3MF",
        if total_verts > 0 { Some(total_verts) } else { None },
        object_count.max(1),
        has_thumb,
    )
}

/// Encodes mesh into compact binary WebGL2 vertex buffer:
/// Header: 32 bytes
///   u32 magic = 0x4C545354 ("TSTL")
///   u32 rendered_tris
///   u32 true_tris
///   u32 has_colors
///   f32 dim_x, f32 dim_y, f32 dim_z, f32 radius
/// Body: rendered_tris * 3 vertices * 9 f32 (px, py, pz, nx, ny, nz, r, g, b)
/// Centered on X/Y and placed on Z=0 build plate!
pub fn encode_mesh_for_webgl(mesh: &ParsedMesh, max_tris: usize) -> Vec<u8> {
    let total = mesh.triangles.len();
    let step = if total > max_tris && max_tris > 0 {
        (total + max_tris - 1) / max_tris
    } else {
        1
    };
    let rendered = (total + step - 1) / step;

    let cx = 0.5 * (mesh.min[0] + mesh.max[0]);
    let cy = 0.5 * (mesh.min[1] + mesh.max[1]);
    let z0 = mesh.min[2];
    let dx = mesh.stats.dims_mm[0];
    let dy = mesh.stats.dims_mm[1];
    let dz = mesh.stats.dims_mm[2];
    let radius = (0.5 * (dx * dx + dy * dy + dz * dz).sqrt()).max(1.0);

    let mut out = Vec::with_capacity(32 + rendered * 3 * 9 * 4);
    out.extend_from_slice(&0x4C545354u32.to_le_bytes());
    out.extend_from_slice(&(rendered as u32).to_le_bytes());
    out.extend_from_slice(&mesh.stats.triangle_count.to_le_bytes());
    out.extend_from_slice(&(if mesh.stats.has_colors { 1u32 } else { 0u32 }).to_le_bytes());
    out.extend_from_slice(&dx.to_le_bytes());
    out.extend_from_slice(&dy.to_le_bytes());
    out.extend_from_slice(&dz.to_le_bytes());
    out.extend_from_slice(&radius.to_le_bytes());

    let mut idx = 0usize;
    while idx < total {
        let t = &mesh.triangles[idx];
        let cr = t.color[0] as f32 / 255.0;
        let cg = t.color[1] as f32 / 255.0;
        let cb = t.color[2] as f32 / 255.0;
        for v in &t.v {
            let px = v[0] - cx;
            let py = v[1] - cy;
            let pz = v[2] - z0;
            for f in [px, py, pz, t.normal[0], t.normal[1], t.normal[2], cr, cg, cb] {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        idx += step;
    }

    out
}
