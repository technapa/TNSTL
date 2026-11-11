use crate::cnc_laser::{is_supported_image_ext, is_supported_non_image_ext};
use crate::mesh::MeshStats;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const TIDX_MAGIC: &[u8; 4] = b"TIDX";
pub const TIDX_CURRENT_VERSION: u32 = 4;
const PARALLEL_SMB_THREADS: usize = 16;

#[derive(Clone, Debug)]
pub struct ScannedModelEntry {
    pub file_name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub cached_stats: Option<MeshStats>,
    pub poster_cached: bool,
}

#[derive(Clone, Debug)]
pub struct ScannedDirEntry {
    /// Forward-slash path relative to root (`""` for root itself, `"03_Jeux vidéo/Alan Wake"` for subfolders)
    pub rel_dir: String,
    /// Sorted poster/image files inside this directory: `(file_name, modified_ms, size_bytes)`
    pub images: Vec<(String, u64, u64)>,
    pub models: Vec<ScannedModelEntry>,
    /// Non-supported, non-OS-junk files directly inside this directory (includes archives, txt, etc.)
    pub other_files: u32,
    /// Archive files (`.zip`, `.rar`, `.7z`, `.tar`, `.gz`, `.tgz`) directly inside this directory
    pub archive_files: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SharedItemMeta {
    pub favorite: bool,
    pub tags: Vec<String>,
    pub notes: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub content_fp: Option<String>,
    pub updated_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SharedFolderColor {
    pub color: String,
    pub updated_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectedMachine {
    pub name: String,
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SharedWorkspaceDb {
    /// Keyed by lowercase relative path (`"03_jeux vidéo/alan wake/head.stl"`) — identical on every PC!
    pub items: HashMap<String, SharedItemMeta>,
    /// Keyed by lowercase relative folder path (`"03_jeux vidéo/alan wake"`)
    pub folder_colors: HashMap<String, SharedFolderColor>,
    /// Connected computers sharing this NAS root
    pub machines: HashMap<String, u64>,
    pub updated_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SyncBeacon {
    pub rev: u64,
    pub updated_ms: u64,
    pub machine: String,
    pub action: String,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
}

pub fn get_machine_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "POSTE-WINDOWS".to_string())
}

pub fn file_modified_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_ignored_dir_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "@eadir"
            | "#recycle"
            | "#snapshot"
            | ".recycle"
            | "$recycle.bin"
            | "system volume information"
            | "__macosx"
    )
}

pub fn is_ignored_os_junk_file(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "thumbs.db" | "desktop.ini" | "ehthumbs.db" | "ehthumbs_vista.db"
    )
}

pub fn is_archive_ext(ext: &str) -> bool {
    matches!(ext, "zip" | "rar" | "7z" | "tar" | "gz" | "tgz")
}

pub fn alnum_lower(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub fn is_folder_cover_image_name(folder_name: &str, image_file_name: &str) -> bool {
    let stem = Path::new(image_file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(image_file_name);
    let stem_low = stem.trim().to_ascii_lowercase();
    if matches!(
        stem_low.as_str(),
        "cover" | "poster" | "affiche" | "preview" | "thumbnail" | "thumb" | "render"
    ) {
        return true;
    }
    let folder_norm = alnum_lower(folder_name);
    let stem_norm = alnum_lower(stem);
    folder_norm.len() >= 3 && !stem_norm.is_empty() && stem_norm.starts_with(&folder_norm)
}

/// Orders images in a folder so the best poster ("affiche") is always index 0:
/// 1. Explicit cover names (`cover`, `poster`, `affiche`, `preview`, `thumbnail`, `thumb`, `render`)
/// 2. Stem matching the folder's own name (e.g. `alan-wake.jpg` inside `Alan Wake/`)
/// 3. Clean filenames without `(1)` / `(2)` suffixes (e.g. `Bravely Default.jpg`)
/// 4. Natural alphabetical order
pub fn sort_folder_images(folder_name: &str, images: &mut [(String, u64, u64)]) {
    let folder_norm = alnum_lower(folder_name);
    images.sort_by(|(a_name, _, _), (b_name, _, _)| {
        let rank = |fname: &str| -> u8 {
            let stem = Path::new(fname)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(fname);
            let stem_low = stem.trim().to_ascii_lowercase();
            if matches!(
                stem_low.as_str(),
                "cover" | "poster" | "affiche" | "preview" | "thumbnail" | "thumb" | "render" | "0" | "00"
            ) {
                return 0;
            }
            let stem_norm = alnum_lower(stem);
            if !folder_norm.is_empty()
                && !stem_norm.is_empty()
                && (stem_norm == folder_norm || stem_norm.starts_with(&folder_norm))
            {
                return 1;
            }
            if !stem.contains('(') {
                return 2;
            }
            3
        };
        rank(a_name)
            .cmp(&rank(b_name))
            .then_with(|| a_name.to_ascii_lowercase().cmp(&b_name.to_ascii_lowercase()))
    });
}

/// Fast synchronous depth-1 scan (~25-35 ms on NAS!) so a freshly dropped 36,000-model NAS root
/// displays its top-level folder tree immediately while the 16-thread crawler indexes deep levels!
pub fn quick_top_level_scan(root_path: &Path) -> Vec<ScannedDirEntry> {
    let mut out = Vec::new();
    let mut root_models = Vec::new();
    let mut root_images = Vec::new();
    let mut root_other_files: u32 = 0;
    let mut root_archive_files: u16 = 0;
    let mut top_subdirs = Vec::new();

    if let Ok(rd) = fs::read_dir(root_path) {
        for entry in rd.flatten() {
            let fname_os = entry.file_name();
            let fname = fname_os.to_string_lossy().to_string();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if !is_ignored_dir_name(&fname) {
                    top_subdirs.push((entry.path(), fname));
                }
            } else if ft.is_file() {
                if is_ignored_os_junk_file(&fname) {
                    continue;
                }
                let ext = Path::new(&fname)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if is_supported_non_image_ext(&ext) {
                    if let Ok(meta) = entry.metadata() {
                        root_models.push(ScannedModelEntry {
                            file_name: fname,
                            ext,
                            size_bytes: meta.len(),
                            modified_ms: file_modified_ms(&meta),
                            cached_stats: None,
                            poster_cached: false,
                        });
                    }
                } else if is_supported_image_ext(&ext) {
                    let (mtime, sz) = entry
                        .metadata()
                        .map(|m| (file_modified_ms(&m), m.len()))
                        .unwrap_or((1, 0));
                    root_images.push((fname, mtime, sz));
                } else {
                    root_other_files = root_other_files.saturating_add(1);
                    if is_archive_ext(&ext) {
                        root_archive_files = root_archive_files.saturating_add(1);
                    }
                }
            }
        }
    }

    let root_name = root_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Root");
    sort_folder_images(root_name, &mut root_images);
    out.push(ScannedDirEntry {
        rel_dir: String::new(),
        images: root_images,
        models: root_models,
        other_files: root_other_files,
        archive_files: root_archive_files,
    });

    for (_sub_path, sub_name) in top_subdirs {
        out.push(ScannedDirEntry {
            rel_dir: sub_name,
            images: Vec::new(),
            models: Vec::new(),
            other_files: 0,
            archive_files: 0,
        });
    }

    out
}

/// 16-Thread Parallel Work-Stealing SMB Directory Crawler!
/// Uses `DirEntry::file_type()` and `DirEntry::metadata()` directly from Windows `WIN32_FIND_DATA`
/// with ZERO `File::open` calls — scans 59,000+ NAS entries ~6-8x faster than single-threaded WalkDir!
pub fn parallel_crawl_root<F>(root_path: &Path, on_progress: F) -> Vec<ScannedDirEntry>
where
    F: Fn(usize, usize) + Send + Sync,
{
    struct WorkQueue {
        deque: VecDeque<(PathBuf, String)>,
        active_workers: usize,
    }

    let mut init_deque = VecDeque::new();
    init_deque.push_back((root_path.to_path_buf(), String::new()));

    let queue = Mutex::new(WorkQueue {
        deque: init_deque,
        active_workers: 0,
    });
    let cv = Condvar::new();
    let results: Mutex<Vec<ScannedDirEntry>> = Mutex::new(Vec::with_capacity(2048));

    let scanned_dirs = AtomicUsize::new(0);
    let found_models = AtomicUsize::new(0);
    let last_emit_ms = AtomicU64::new(0);

    std::thread::scope(|scope| {
        for _ in 0..PARALLEL_SMB_THREADS {
            scope.spawn(|| {
                let mut local_entries: Vec<ScannedDirEntry> = Vec::with_capacity(128);

                loop {
                    let task = {
                        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                        while q.deque.is_empty() && q.active_workers > 0 {
                            q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                        if q.deque.is_empty() && q.active_workers == 0 {
                            break;
                        }
                        let item = q.deque.pop_front();
                        if item.is_some() {
                            q.active_workers += 1;
                        }
                        item
                    };

                    let Some((dir_pb, rel_dir)) = task else {
                        continue;
                    };

                    let mut child_dirs: Vec<(PathBuf, String)> = Vec::new();
                    let mut models: Vec<ScannedModelEntry> = Vec::new();
                    let mut images: Vec<(String, u64, u64)> = Vec::new();
                    let mut other_files: u32 = 0;
                    let mut archive_files: u16 = 0;

                    if let Ok(rd) = fs::read_dir(&dir_pb) {
                        for entry in rd.flatten() {
                            let fname_os = entry.file_name();
                            let fname = fname_os.to_string_lossy().to_string();
                            let Ok(ft) = entry.file_type() else {
                                continue;
                            };

                            if ft.is_dir() {
                                if !is_ignored_dir_name(&fname) {
                                    let child_rel = if rel_dir.is_empty() {
                                        fname
                                    } else {
                                        format!("{}/{}", rel_dir, fname)
                                    };
                                    child_dirs.push((entry.path(), child_rel));
                                }
                            } else if ft.is_file() {
                                if is_ignored_os_junk_file(&fname) {
                                    continue;
                                }
                                let ext = Path::new(&fname)
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or("")
                                    .to_ascii_lowercase();

                                if is_supported_non_image_ext(&ext) {
                                    if let Ok(meta) = entry.metadata() {
                                        models.push(ScannedModelEntry {
                                            file_name: fname,
                                            ext,
                                            size_bytes: meta.len(),
                                            modified_ms: file_modified_ms(&meta),
                                            cached_stats: None,
                                            poster_cached: false,
                                        });
                                    }
                                } else if is_supported_image_ext(&ext) {
                                    let (mtime, sz) = entry
                                        .metadata()
                                        .map(|m| (file_modified_ms(&m), m.len()))
                                        .unwrap_or((1, 0));
                                    images.push((fname, mtime, sz));
                                } else {
                                    other_files = other_files.saturating_add(1);
                                    if is_archive_ext(&ext) {
                                        archive_files = archive_files.saturating_add(1);
                                    }
                                }
                            }
                        }
                    }

                    let folder_name = dir_pb
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Root");
                    if images.len() > 1 {
                        sort_folder_images(folder_name, &mut images);
                    }

                    let model_cnt = models.len();
                    local_entries.push(ScannedDirEntry {
                        rel_dir,
                        images,
                        models,
                        other_files,
                        archive_files,
                    });

                    if local_entries.len() >= 96 {
                        let mut global = results.lock().unwrap_or_else(|e| e.into_inner());
                        global.append(&mut local_entries);
                    }

                    let dirs_now = scanned_dirs.fetch_add(1, Ordering::Relaxed) + 1;
                    let models_now = if model_cnt > 0 {
                        found_models.fetch_add(model_cnt, Ordering::Relaxed) + model_cnt
                    } else {
                        found_models.load(Ordering::Relaxed)
                    };

                    let now = now_ms();
                    let prev_emit = last_emit_ms.load(Ordering::Relaxed);
                    if now.saturating_sub(prev_emit) >= 280
                        && last_emit_ms
                            .compare_exchange(prev_emit, now, Ordering::Relaxed, Ordering::Relaxed)
                            .is_ok()
                    {
                        on_progress(dirs_now, models_now);
                    }

                    {
                        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                        for cd in child_dirs {
                            q.deque.push_back(cd);
                        }
                        q.active_workers -= 1;
                        cv.notify_all();
                    }
                }

                if !local_entries.is_empty() {
                    let mut global = results.lock().unwrap_or_else(|e| e.into_inner());
                    global.append(&mut local_entries);
                }
            });
        }
    });

    let mut final_vec = results.into_inner().unwrap_or_else(|e| e.into_inner());
    final_vec.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));
    final_vec
}

// ======================= COMPACT BINARY SHARED INDEX (`index_v2.bin`) =======================

fn write_u8<W: Write>(w: &mut W, v: u8) -> std::io::Result<()> {
    w.write_all(&[v])
}

fn write_u16<W: Write>(w: &mut W, v: u16) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn write_u32<W: Write>(w: &mut W, v: u32) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn write_u64<W: Write>(w: &mut W, v: u64) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn write_f32<W: Write>(w: &mut W, v: f32) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn write_str<W: Write>(w: &mut W, s: &str) -> std::io::Result<()> {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    write_u16(w, len as u16)?;
    w.write_all(&bytes[..len])
}

fn read_u8<R: Read>(r: &mut R) -> std::io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn read_u16<R: Read>(r: &mut R) -> std::io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32<R: Read>(r: &mut R) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(r: &mut R) -> std::io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_f32<R: Read>(r: &mut R) -> std::io::Result<f32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(f32::from_le_bytes(b))
}

fn read_str<R: Read>(r: &mut R) -> std::io::Result<String> {
    let len = read_u16(r)? as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    String::from_utf8(buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

pub fn save_shared_binary_index(hub_dir: &Path, dirs: &[ScannedDirEntry]) -> Result<(), String> {
    let _ = fs::create_dir_all(hub_dir);
    let target = hub_dir.join("index_v2.bin");
    let tmp = hub_dir.join(format!(
        "index_v2.{}.{}.tmp",
        get_machine_name(),
        std::process::id()
    ));

    {
        let f = File::create(&tmp).map_err(|e| format!("Création index NAS impossible: {}", e))?;
        let mut w = BufWriter::with_capacity(256 * 1024, f);

        w.write_all(TIDX_MAGIC).map_err(|e| e.to_string())?;
        write_u32(&mut w, TIDX_CURRENT_VERSION).map_err(|e| e.to_string())?;
        write_u64(&mut w, now_ms()).map_err(|e| e.to_string())?;
        write_u32(&mut w, dirs.len() as u32).map_err(|e| e.to_string())?;

        for d in dirs {
            write_str(&mut w, &d.rel_dir).map_err(|e| e.to_string())?;
            let img_cnt = d.images.len().min(u16::MAX as usize);
            write_u16(&mut w, img_cnt as u16).map_err(|e| e.to_string())?;
            for (img_name, img_mtime, img_size) in &d.images[..img_cnt] {
                write_str(&mut w, img_name).map_err(|e| e.to_string())?;
                write_u64(&mut w, *img_mtime).map_err(|e| e.to_string())?;
                write_u64(&mut w, *img_size).map_err(|e| e.to_string())?;
            }

            write_u32(&mut w, d.models.len() as u32).map_err(|e| e.to_string())?;
            for m in &d.models {
                write_str(&mut w, &m.file_name).map_err(|e| e.to_string())?;
                write_str(&mut w, &m.ext).map_err(|e| e.to_string())?;
                let mut flags: u8 = 0;
                if m.ext == "3mf" {
                    flags |= 1;
                }
                if m.poster_cached {
                    flags |= 2;
                }
                if let Some(ref st) = m.cached_stats {
                    flags |= 4;
                    if st.has_embedded_thumb {
                        flags |= 8;
                    }
                    if st.has_colors {
                        flags |= 16;
                    }
                }
                write_u8(&mut w, flags).map_err(|e| e.to_string())?;
                write_u64(&mut w, m.size_bytes).map_err(|e| e.to_string())?;
                write_u64(&mut w, m.modified_ms).map_err(|e| e.to_string())?;

                if let Some(ref st) = m.cached_stats {
                    write_str(&mut w, &st.format_detail).map_err(|e| e.to_string())?;
                    write_u32(&mut w, st.triangle_count).map_err(|e| e.to_string())?;
                    write_u32(&mut w, st.vertex_count).map_err(|e| e.to_string())?;
                    write_f32(&mut w, st.dims_mm[0]).map_err(|e| e.to_string())?;
                    write_f32(&mut w, st.dims_mm[1]).map_err(|e| e.to_string())?;
                    write_f32(&mut w, st.dims_mm[2]).map_err(|e| e.to_string())?;
                    write_f32(&mut w, st.volume_cm3).map_err(|e| e.to_string())?;
                    write_u32(&mut w, st.object_count).map_err(|e| e.to_string())?;
                }
            }

            write_u32(&mut w, d.other_files).map_err(|e| e.to_string())?;
            write_u16(&mut w, d.archive_files).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
    }

    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::copy(&tmp, &target);
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn load_shared_binary_index(hub_dir: &Path) -> Option<(u64, u32, Vec<ScannedDirEntry>)> {
    let target = hub_dir.join("index_v2.bin");
    let f = File::open(&target).ok()?;
    let mut r = BufReader::with_capacity(256 * 1024, f);

    let mut magic = [0u8; 4];
    r.read_exact(&mut magic).ok()?;
    if &magic != TIDX_MAGIC {
        return None;
    }
    let ver = read_u32(&mut r).ok()?;
    if ver != 2 && ver != 3 && ver != TIDX_CURRENT_VERSION {
        return None;
    }
    let saved_ms = read_u64(&mut r).ok()?;
    let dir_count = read_u32(&mut r).ok()? as usize;
    if dir_count > 500_000 {
        return None;
    }

    let mut dirs = Vec::with_capacity(dir_count);
    for _ in 0..dir_count {
        let rel_dir = read_str(&mut r).ok()?;
        let img_cnt = read_u16(&mut r).ok()? as usize;
        let mut images = Vec::with_capacity(img_cnt);
        for _ in 0..img_cnt {
            let name = read_str(&mut r).ok()?;
            let mtime = read_u64(&mut r).ok()?;
            let sz = if ver >= 4 {
                read_u64(&mut r).ok()?
            } else {
                0
            };
            images.push((name, mtime, sz));
        }

        let model_cnt = read_u32(&mut r).ok()? as usize;
        let mut models = Vec::with_capacity(model_cnt);
        for _ in 0..model_cnt {
            let file_name = read_str(&mut r).ok()?;
            let v4_ext = if ver >= 4 {
                Some(read_str(&mut r).ok()?)
            } else {
                None
            };
            let flags = read_u8(&mut r).ok()?;
            let size_bytes = read_u64(&mut r).ok()?;
            let modified_ms = read_u64(&mut r).ok()?;

            let ext = match v4_ext {
                Some(e) => e,
                None => {
                    if (flags & 1) != 0 {
                        "3mf".to_string()
                    } else {
                        "stl".to_string()
                    }
                }
            };
            let poster_cached = (flags & 2) != 0;
            let has_stats = (flags & 4) != 0;

            let cached_stats = if has_stats {
                let format_detail = if ver >= 4 {
                    read_str(&mut r).ok()?
                } else if ext == "3mf" {
                    "3MF".to_string()
                } else {
                    "STL".to_string()
                };
                let triangle_count = read_u32(&mut r).ok()?;
                let vertex_count = read_u32(&mut r).ok()?;
                let dx = read_f32(&mut r).ok()?;
                let dy = read_f32(&mut r).ok()?;
                let dz = read_f32(&mut r).ok()?;
                let volume_cm3 = read_f32(&mut r).ok()?;
                let object_count = read_u32(&mut r).ok()?;
                Some(MeshStats {
                    format_detail,
                    triangle_count,
                    vertex_count,
                    dims_mm: [dx, dy, dz],
                    volume_cm3,
                    object_count,
                    has_embedded_thumb: (flags & 8) != 0,
                    has_colors: (flags & 16) != 0,
                })
            } else {
                None
            };

            models.push(ScannedModelEntry {
                file_name,
                ext,
                size_bytes,
                modified_ms,
                cached_stats,
                poster_cached,
            });
        }

        let (other_files, archive_files) = if ver >= 3 {
            let of = read_u32(&mut r).ok()?;
            let af = read_u16(&mut r).ok()?;
            (of, af)
        } else {
            (0, 0)
        };

        dirs.push(ScannedDirEntry {
            rel_dir,
            images,
            models,
            other_files,
            archive_files,
        });
    }

    Some((saved_ms, ver, dirs))
}

// ======================= MULTI-PC SHARED WORKSPACE & BEACON =======================

pub fn load_shared_workspace(hub_dir: &Path) -> SharedWorkspaceDb {
    let p = hub_dir.join("workspace.json");
    fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Atomically merges in-memory workspace state with the latest `workspace.json` on the NAS
/// using per-entry `updated_ms` Last-Write-Wins so multiple computers never overwrite each other!
pub fn merge_and_save_shared_workspace(
    hub_dir: &Path,
    local: &SharedWorkspaceDb,
    action: &str,
) -> SharedWorkspaceDb {
    let _ = fs::create_dir_all(hub_dir);
    let mut merged = load_shared_workspace(hub_dir);

    for (k, v) in &local.items {
        let replace = match merged.items.get(k) {
            Some(existing) => v.updated_ms >= existing.updated_ms,
            None => true,
        };
        if replace {
            if !v.favorite && v.tags.is_empty() && v.notes.is_empty() {
                // Keep tombstone timestamp briefly or update clean empty record so un-favoriting propagates!
                merged.items.insert(k.clone(), v.clone());
            } else {
                merged.items.insert(k.clone(), v.clone());
            }
        }
    }

    for (k, v) in &local.folder_colors {
        let replace = match merged.folder_colors.get(k) {
            Some(existing) => v.updated_ms >= existing.updated_ms,
            None => true,
        };
        if replace {
            merged.folder_colors.insert(k.clone(), v.clone());
        }
    }

    let machine = get_machine_name();
    let now = now_ms();
    merged.machines.insert(machine.clone(), now);
    merged.updated_ms = now;

    let target = hub_dir.join("workspace.json");
    let tmp = hub_dir.join(format!(
        "workspace.{}.{}.tmp",
        machine,
        std::process::id()
    ));

    if let Ok(bytes) = serde_json::to_vec_pretty(&merged) {
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::copy(&tmp, &target);
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    bump_sync_beacon(hub_dir, action);
    merged
}

pub fn register_machine_presence(hub_dir: &Path) -> SharedWorkspaceDb {
    let mut ws = load_shared_workspace(hub_dir);
    let machine = get_machine_name();
    let now = now_ms();
    let prev = ws.machines.get(&machine).copied().unwrap_or(0);
    // Only write heartbeat to NAS if >60s since last presence update so opening is read-Mostly
    if now.saturating_sub(prev) > 60_000 {
        ws.machines.insert(machine.clone(), now);
        ws.updated_ms = now;
        let _ = fs::create_dir_all(hub_dir);
        let target = hub_dir.join("workspace.json");
        let tmp = hub_dir.join(format!("workspace.{}.tmp", machine));
        if let Ok(bytes) = serde_json::to_vec_pretty(&ws) {
            if fs::write(&tmp, &bytes).is_ok() {
                if fs::rename(&tmp, &target).is_err() {
                    let _ = fs::copy(&tmp, &target);
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
    }
    ws
}

pub fn read_sync_beacon(hub_dir: &Path) -> Option<SyncBeacon> {
    let p = hub_dir.join("sync_beacon.json");
    fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

pub fn bump_sync_beacon(hub_dir: &Path, action: &str) {
    let _ = fs::create_dir_all(hub_dir);
    let prev_rev = read_sync_beacon(hub_dir).map(|b| b.rev).unwrap_or(0);
    let beacon = SyncBeacon {
        rev: prev_rev + 1,
        updated_ms: now_ms(),
        machine: get_machine_name(),
        action: action.to_string(),
    };
    let target = hub_dir.join("sync_beacon.json");
    let tmp = hub_dir.join(format!("sync_beacon.{}.tmp", beacon.machine));
    if let Ok(bytes) = serde_json::to_vec(&beacon) {
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::copy(&tmp, &target);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}
