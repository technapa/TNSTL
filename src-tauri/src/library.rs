use crate::cnc_laser::{
    asset_family, generate_cnc_laser_poster_png_and_stats, generate_interactive_vector_svg,
    inspect_and_prepare_svg, inspect_image_stats, is_supported_any_ext, is_supported_image_ext,
    is_supported_non_image_ext, is_tiny_corrupted, raw_mime_for_ext,
    render_technical_sheet_poster_png,
};
use crate::external_apps::{
    check_app_detected, launch_external_app, sync_and_discover_apps, ExternalAppConfig,
};
use crate::mesh::{extract_3mf_embedded_thumbnail, parse_mesh_file, MeshStats};
use crate::nas_index::{
    bump_sync_beacon, file_modified_ms, get_machine_name, is_archive_ext,
    is_folder_cover_image_name, is_ignored_dir_name, is_ignored_os_junk_file,
    load_shared_binary_index, load_shared_workspace, merge_and_save_shared_workspace, now_ms,
    parallel_crawl_root, quick_top_level_scan, read_sync_beacon, register_machine_presence,
    save_shared_binary_index, sort_folder_images, ConnectedMachine, ScannedDirEntry,
    ScannedModelEntry, SharedFolderColor, SharedItemMeta, SharedWorkspaceDb, TIDX_CURRENT_VERSION,
};
use crate::render::render_mesh_poster_png;
use notify::{Config as NotifyConfig, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RootShareStatus {
    pub root_id: String,
    pub path: String,
    pub unc_path: String,
    pub is_network: bool,
    pub shared_hub_path: String,
    pub indexed_models: usize,
    pub shared_posters_ready: usize,
    pub connected_machines: Vec<ConnectedMachine>,
    pub last_sync_ms: u64,
}

fn default_file_filter() -> String {
    "all".to_string()
}

pub fn canonical_dup_stem(stem: &str) -> String {
    let mut s = stem.trim().to_lowercase();
    if let Some(stripped) = s.strip_suffix(" - copie") {
        s = stripped.trim().to_string();
    } else if let Some(stripped) = s.strip_suffix("_copy") {
        s = stripped.trim().to_string();
    }
    if s.ends_with(')') {
        if let Some(open_idx) = s.rfind(" (") {
            let inside = &s[open_idx + 2..s.len() - 1];
            if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
                s.truncate(open_idx);
                s = s.trim().to_string();
            }
        }
    }
    s
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FolderNode {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_root: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    pub direct_count: u32,
    pub recursive_count: u32,
    /// `"fimg:<folder_id>:<ver>"` if folder has its own jpg/png poster, or `"item:<item_id>:<ver>"`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster_ref: Option<String>,
    #[serde(default)]
    pub image_count: u16,
    #[serde(default)]
    pub other_count: u32,
    #[serde(default)]
    pub archive_count: u16,
    #[serde(default)]
    pub recursive_total_files: u32,
    #[serde(default)]
    pub recursive_archives: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<FolderNode>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FolderDetail {
    pub id: String,
    pub name: String,
    pub path: String,
    pub rel_path: String,
    pub is_root: bool,
    pub direct_count: u32,
    pub recursive_count: u32,
    pub other_count: u32,
    pub archive_count: u16,
    pub recursive_total_files: u32,
    pub recursive_archives: u32,
    pub image_names: Vec<String>,
    pub poster_version: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelItem {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub ext: String,
    pub family: String, // "3d" | "vector" | "cnc" | "doc" | "image"
    pub path: String,
    pub folder_id: String,
    pub root_path: String,
    pub rel_key: String,
    pub folder_rel: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub poster_kind: String, // "sidecar" | "3mf" | "render3d" | "svg" | "vector2d" | "embedded" | "image" | "on_demand"
    pub poster_ready: bool,
    pub poster_version: u64,
    pub has_sidecar_poster: bool,
    pub sidecar_poster_path: Option<String>,
    pub favorite: bool,
    pub tags: Vec<String>,
    pub notes: String,
    pub stats: Option<MeshStats>,
    #[serde(default)]
    pub is_duplicate: bool,
    #[serde(skip)]
    pub folder_tin: u32,
    #[serde(skip)]
    pub search_lower: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ScanProgress {
    pub active: bool,
    pub phase: String,
    pub scanned_dirs: usize,
    pub found_models: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct BatchPosterProgress {
    pub active: bool,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryOverview {
    pub revision: u64,
    pub roots: Vec<RootShareStatus>,
    pub folders: Vec<FolderNode>,
    pub all_tags: Vec<String>,
    pub total_items: usize,
    pub fav_count: usize,
    pub untagged_count: usize,
    pub stl_count: usize,
    pub threemf_count: usize,
    pub count_3d: usize,
    pub count_vector: usize,
    pub count_cnc: usize,
    pub count_doc: usize,
    pub count_image: usize,
    pub total_bytes: u64,
    pub empty_folders_strict_count: usize,
    pub empty_folders_no_model_count: usize,
    pub archive_folders_count: usize,
    pub no_poster_folders_count: usize,
    pub duplicate_items_count: usize,
    pub no_poster_items_count: usize,
    pub huge_items_count: usize,
    pub corrupted_items_count: usize,
    pub scan_progress: ScanProgress,
    pub batch_poster_progress: BatchPosterProgress,
    pub machine_name: String,
    pub external_apps: Vec<ExternalAppConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuerySpec {
    pub nav_view: String, // "all" | "favorites" | "untagged" | "folder" | "roots" | "folder_audit"
    pub folder_id: Option<String>,
    pub include_subfolders: bool,
    pub ext_filter: String, // "all" | "stl" | "3mf"
    #[serde(default = "default_file_filter")]
    pub file_filter: String,
    pub tag: Option<String>,
    pub search: String,
    pub sort_by: String, // "name" | "date" | "size" | "volume"
    pub sort_asc: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueryPageResult {
    pub revision: u64,
    pub total_matching: usize,
    pub folder_detail: Option<FolderDetail>,
    pub items: Vec<ModelItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ItemPatchEvent {
    pub id: String,
    pub poster_kind: String,
    pub poster_ready: bool,
    pub poster_version: u64,
    pub stats: Option<MeshStats>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NasConfigFile {
    pub app: String,
    pub version: u32,
    pub exported_by: String,
    pub exported_ms: u64,
    pub roots: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct LocalPcConfig {
    #[serde(default)]
    roots: Vec<String>,
    #[serde(default)]
    external_apps: Vec<ExternalAppConfig>,
}

/// Legacy v1 state file for seamless automatic migration of existing roots
#[derive(Clone, Debug, Deserialize, Default)]
struct LegacyV1Db {
    #[serde(default)]
    roots: Vec<String>,
}

#[derive(Clone)]
struct FolderInternalRecord {
    id: String,
    name: String,
    path: String,
    root_path: String,
    rel_dir: String,
    display_rel: String,
    is_root: bool,
    direct_count: u32,
    recursive_count: u32,
    other_count: u32,
    archive_count: u16,
    recursive_total_files: u32,
    recursive_archives: u32,
    images: Vec<(String, u64, u64)>,
    tin: u32,
    tout: u32,
}

struct RootRuntimeState {
    root_path: String,
    hub_dir: PathBuf,
    dirs: Vec<ScannedDirEntry>,
    workspace: SharedWorkspaceDb,
    last_beacon_rev: u64,
    last_sync_ms: u64,
    index_ver: u32,
    index_dirty: bool,
}

#[derive(Default)]
struct RuntimeCatalog {
    revision: u64,
    roots_status: Vec<RootShareStatus>,
    folders_tree: Vec<FolderNode>,
    folder_map: HashMap<String, FolderInternalRecord>,
    items: Vec<ModelItem>,
    item_idx_by_id: HashMap<String, usize>,
    all_tags: Vec<String>,
    fav_count: usize,
    untagged_count: usize,
    stl_count: usize,
    threemf_count: usize,
    count_3d: usize,
    count_vector: usize,
    count_cnc: usize,
    count_doc: usize,
    count_image: usize,
    total_bytes: u64,
    empty_folders_strict_count: usize,
    empty_folders_no_model_count: usize,
    archive_folders_count: usize,
    no_poster_folders_count: usize,
    duplicate_items_count: usize,
    no_poster_items_count: usize,
    huge_items_count: usize,
    corrupted_items_count: usize,
}

struct CachedQuery {
    revision: u64,
    spec: QuerySpec,
    indices: Vec<u32>,
}

struct RenderSemaphore {
    active: Mutex<usize>,
    cv: Condvar,
    max_slots: usize,
}

impl RenderSemaphore {
    fn new(max_slots: usize) -> Self {
        Self {
            active: Mutex::new(0),
            cv: Condvar::new(),
            max_slots,
        }
    }

    fn acquire(&self) -> RenderPermit<'_> {
        let mut g = self.active.lock().unwrap_or_else(|e| e.into_inner());
        while *g >= self.max_slots {
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        *g += 1;
        RenderPermit { sem: self }
    }
}

struct RenderPermit<'a> {
    sem: &'a RenderSemaphore,
}

impl<'a> Drop for RenderPermit<'a> {
    fn drop(&mut self) {
        let mut g = self.sem.active.lock().unwrap_or_else(|e| e.into_inner());
        *g = g.saturating_sub(1);
        self.sem.cv.notify_one();
    }
}

pub struct LibraryManager {
    app_dir: PathBuf,
    local_mirror_dir: PathBuf,
    local_cfg_path: PathBuf,
    local_cfg: Mutex<LocalPcConfig>,
    roots_state: Mutex<HashMap<String, RootRuntimeState>>, // keyed by norm_key(root_path)
    catalog: Mutex<RuntimeCatalog>,
    query_cache: Mutex<Option<CachedQuery>>,
    scan_progress: Mutex<ScanProgress>,
    batch_poster_active: AtomicBool,
    batch_poster_done: AtomicUsize,
    batch_poster_total: AtomicUsize,
    revision_counter: AtomicU64,
    crawl_generation: AtomicU64,
    render_sem: RenderSemaphore,
    watcher: Mutex<Option<RecommendedWatcher>>,
    watched_set: Mutex<HashSet<String>>,
    suppress_until_ms: AtomicU64,
    last_fs_event_ms: AtomicU64,
    crawling: AtomicBool,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn clean_win_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", stripped)
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        s
    }
}

/// Resolves mapped network drives (`Z:\STL`) AND UNC paths (`\\NAS-VB\MakerDisk\STL`) cleanly!
pub fn canonical_clean(p: &Path) -> PathBuf {
    let raw = clean_win_path(p);
    if raw.starts_with(r"\\") {
        return PathBuf::from(raw.trim_end_matches('\\'));
    }
    match fs::canonicalize(p) {
        Ok(c) => PathBuf::from(clean_win_path(&c)),
        Err(_) => PathBuf::from(raw),
    }
}

pub fn norm_key(p: &str) -> String {
    p.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

pub fn norm_rel_key(rel: &str) -> String {
    rel.replace('\\', "/")
        .trim_matches('/')
        .to_lowercase()
}

pub fn make_folder_id(path: &str) -> String {
    format!("f_{:016x}", fnv1a_64(norm_key(path).as_bytes()))
}

pub fn make_item_id(path: &str) -> String {
    format!("m_{:016x}", fnv1a_64(norm_key(path).as_bytes()))
}

/// Portable cache key identical across ALL computers (uses relative path inside root + size + mtime!)
pub fn make_shared_poster_key(rel_key: &str, size: u64, modified_ms: u64, force_3d: bool) -> String {
    let tag = if force_3d { "r3d" } else { "auto" };
    let s = format!("{}|{}|{}|{}", tag, norm_rel_key(rel_key), size, modified_ms);
    format!("{:016x}", fnv1a_64(s.as_bytes()))
}

pub fn make_shared_img_thumb_key(rel_img: &str, modified_ms: u64) -> String {
    let s = format!("img380|{}|{}", norm_rel_key(rel_img), modified_ms);
    format!("{:016x}", fnv1a_64(s.as_bytes()))
}

fn sharded_path(base_dir: &Path, hex_key: &str, ext: &str) -> PathBuf {
    let shard = if hex_key.len() >= 2 { &hex_key[0..2] } else { "00" };
    base_dir.join(shard).join(format!("{}.{}", hex_key, ext))
}

fn write_cached_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp_{}", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::copy(&tmp, path);
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Computes 32KB content fingerprint ONLY when tagging/favoriting (never during 36,000-file scan!)
fn compute_lazy_fingerprint(path: &Path, size: u64) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(32800);
    buf.extend_from_slice(&size.to_le_bytes());
    let mut head = [0u8; 16384];
    if let Ok(n) = f.read(&mut head) {
        buf.extend_from_slice(&head[..n]);
    }
    if size > 16384 {
        let tail_pos = size.saturating_sub(16384);
        if f.seek(SeekFrom::Start(tail_pos)).is_ok() {
            let mut tail = [0u8; 16384];
            if let Ok(n) = f.read(&mut tail) {
                buf.extend_from_slice(&tail[..n]);
            }
        }
    }
    Some(format!("fp_{:016x}_{:x}", fnv1a_64(&buf), size))
}

fn is_model_ext(ext: &str) -> bool {
    is_supported_non_image_ext(ext)
}

fn is_image_ext(ext: &str) -> bool {
    is_supported_image_ext(ext)
}

fn item_has_native_or_photo_poster(it: &ModelItem) -> bool {
    it.sidecar_poster_path.is_some()
        || matches!(
            it.poster_kind.as_str(),
            "sidecar" | "3mf" | "image" | "svg" | "embedded"
        )
}

impl LibraryManager {
    pub fn new() -> Arc<Self> {
        let base_local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir())
            .join("TNSTL");
        Self::with_base_dir(base_local)
    }

    pub fn with_base_dir(base_local: PathBuf) -> Arc<Self> {
        let local_mirror_dir = base_local.join("mirror");
        let _ = fs::create_dir_all(&local_mirror_dir);

        let local_cfg_path = base_local.join("local_config.json");
        let mut cfg: LocalPcConfig = fs::read(&local_cfg_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();

        // Seamless migration from v1 `library_state.json` if `local_config.json` didn't exist yet
        if cfg.roots.is_empty() {
            let legacy_path = base_local.join("library_state.json");
            if let Ok(bytes) = fs::read(&legacy_path) {
                if let Ok(legacy) = serde_json::from_slice::<LegacyV1Db>(&bytes) {
                    cfg.roots = legacy.roots;
                }
            }
        }

        let mut clean_roots = Vec::new();
        let mut seen = HashSet::new();
        for r in &cfg.roots {
            let p = canonical_clean(Path::new(r));
            let s = clean_win_path(&p);
            let k = norm_key(&s);
            if !s.is_empty() && seen.insert(k) {
                clean_roots.push(s);
            }
        }
        cfg.roots = clean_roots;
        cfg.external_apps = sync_and_discover_apps(cfg.external_apps, false);

        let mgr = Arc::new(Self {
            app_dir: base_local,
            local_mirror_dir,
            local_cfg_path,
            local_cfg: Mutex::new(cfg),
            roots_state: Mutex::new(HashMap::new()),
            catalog: Mutex::new(RuntimeCatalog::default()),
            query_cache: Mutex::new(None),
            scan_progress: Mutex::new(ScanProgress::default()),
            batch_poster_active: AtomicBool::new(false),
            batch_poster_done: AtomicUsize::new(0),
            batch_poster_total: AtomicUsize::new(0),
            revision_counter: AtomicU64::new(1),
            crawl_generation: AtomicU64::new(0),
            render_sem: RenderSemaphore::new(6),
            watcher: Mutex::new(None),
            watched_set: Mutex::new(HashSet::new()),
            suppress_until_ms: AtomicU64::new(0),
            last_fs_event_ms: AtomicU64::new(0),
            crawling: AtomicBool::new(false),
        });
        mgr.save_local_cfg();
        mgr
    }

    fn save_local_cfg(&self) {
        let cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let _ = fs::create_dir_all(&self.app_dir);
        let tmp = self.local_cfg_path.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec_pretty(&cfg) {
            if fs::write(&tmp, &bytes).is_ok() {
                if fs::rename(&tmp, &self.local_cfg_path).is_err() {
                    let _ = fs::copy(&tmp, &self.local_cfg_path);
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
    }

    fn bump_revision(&self) -> u64 {
        let r = self.revision_counter.fetch_add(1, Ordering::SeqCst) + 1;
        *self.query_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
        r
    }

    pub fn current_overview(&self) -> LibraryOverview {
        let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        let sp = self
            .scan_progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let bp = BatchPosterProgress {
            active: self.batch_poster_active.load(Ordering::Relaxed),
            done: self.batch_poster_done.load(Ordering::Relaxed),
            total: self.batch_poster_total.load(Ordering::Relaxed),
        };
        let ext_apps = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .external_apps
            .clone();
        LibraryOverview {
            revision: cat.revision,
            roots: cat.roots_status.clone(),
            folders: cat.folders_tree.clone(),
            all_tags: cat.all_tags.clone(),
            total_items: cat.items.len(),
            fav_count: cat.fav_count,
            untagged_count: cat.untagged_count,
            stl_count: cat.stl_count,
            threemf_count: cat.threemf_count,
            count_3d: cat.count_3d,
            count_vector: cat.count_vector,
            count_cnc: cat.count_cnc,
            count_doc: cat.count_doc,
            count_image: cat.count_image,
            total_bytes: cat.total_bytes,
            empty_folders_strict_count: cat.empty_folders_strict_count,
            empty_folders_no_model_count: cat.empty_folders_no_model_count,
            archive_folders_count: cat.archive_folders_count,
            no_poster_folders_count: cat.no_poster_folders_count,
            duplicate_items_count: cat.duplicate_items_count,
            no_poster_items_count: cat.no_poster_items_count,
            huge_items_count: cat.huge_items_count,
            corrupted_items_count: cat.corrupted_items_count,
            scan_progress: sp,
            batch_poster_progress: bp,
            machine_name: get_machine_name(),
            external_apps: ext_apps,
        }
    }

    fn emit_overview(&self, app: &Option<AppHandle>) {
        if let Some(ref h) = app {
            let _ = h.emit("overview-updated", self.current_overview());
        }
    }

    pub fn get_item(&self, item_id: &str) -> Option<ModelItem> {
        let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        let idx = *cat.item_idx_by_id.get(item_id)?;
        cat.items.get(idx).cloned()
    }

    pub fn get_folder_detail(&self, folder_id: &str) -> Option<FolderDetail> {
        let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        let rec = cat.folder_map.get(folder_id)?;
        Some(FolderDetail {
            id: rec.id.clone(),
            name: rec.name.clone(),
            path: rec.path.clone(),
            rel_path: rec.display_rel.clone(),
            is_root: rec.is_root,
            direct_count: rec.direct_count,
            recursive_count: rec.recursive_count,
            other_count: rec.other_count,
            archive_count: rec.archive_count,
            recursive_total_files: rec.recursive_total_files,
            recursive_archives: rec.recursive_archives,
            image_names: rec.images.iter().map(|(n, _, _)| n.clone()).collect(),
            poster_version: rec.images.first().map(|(_, m, _)| (*m).max(1)).unwrap_or(1),
        })
    }

    // ======================= INITIALIZATION & INSTANT NAS LOADING =======================

    /// Fast startup: loads `.tnstl/index_v2.bin` + `.tnstl/workspace.json` from each root in ~40 ms!
    /// Any root without `index_v2.bin` gets an instant 30ms top-level scan + background 16-thread crawl!
    pub fn initialize_fast(self: &Arc<Self>, app: Option<AppHandle>) -> LibraryOverview {
        let roots = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .roots
            .clone();

        let mut roots_needing_crawl: Vec<String> = Vec::new();
        let mut roots_for_bg_verify: Vec<String> = Vec::new();

        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            for root_str in &roots {
                let root_pb = PathBuf::from(root_str);
                if !root_pb.is_dir() {
                    continue;
                }
                let hub_dir = root_pb.join(".tnstl");
                let ws = register_machine_presence(&hub_dir);
                let beacon_rev = read_sync_beacon(&hub_dir).map(|b| b.rev).unwrap_or(0);

                if let Some((saved_ms, idx_ver, cached_dirs)) = load_shared_binary_index(&hub_dir) {
                    rs_map.insert(
                        norm_key(root_str),
                        RootRuntimeState {
                            root_path: root_str.clone(),
                            hub_dir,
                            dirs: cached_dirs,
                            workspace: ws,
                            last_beacon_rev: beacon_rev,
                            last_sync_ms: saved_ms,
                            index_ver: idx_ver,
                            index_dirty: false,
                        },
                    );
                    roots_for_bg_verify.push(root_str.clone());
                } else {
                    // Instant 30ms depth-1 top-level scan so UI opens immediately!
                    let top_dirs = quick_top_level_scan(&root_pb);
                    rs_map.insert(
                        norm_key(root_str),
                        RootRuntimeState {
                            root_path: root_str.clone(),
                            hub_dir,
                            dirs: top_dirs,
                            workspace: ws,
                            last_beacon_rev: beacon_rev,
                            last_sync_ms: now_ms(),
                            index_ver: TIDX_CURRENT_VERSION,
                            index_dirty: false,
                        },
                    );
                    roots_needing_crawl.push(root_str.clone());
                }
            }
        }

        self.rebuild_catalog_from_roots();

        if !roots_needing_crawl.is_empty() {
            if app.is_some() {
                self.spawn_parallel_crawl(roots_needing_crawl, false, app);
            } else {
                self.run_parallel_crawl_sync(roots_needing_crawl, false, None);
            }
        } else if !roots_for_bg_verify.is_empty() && app.is_some() {
            // Silent background verification after instant cached startup
            self.spawn_parallel_crawl(roots_for_bg_verify, true, app);
        }

        self.current_overview()
    }

    fn spawn_parallel_crawl(
        self: &Arc<Self>,
        target_roots: Vec<String>,
        silent_verify: bool,
        app: Option<AppHandle>,
    ) {
        let gen = self.crawl_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mgr = Arc::clone(self);
        std::thread::spawn(move || {
            mgr.execute_crawl_job(gen, target_roots, silent_verify, app);
        });
    }

    fn run_parallel_crawl_sync(
        self: &Arc<Self>,
        target_roots: Vec<String>,
        silent_verify: bool,
        app: Option<AppHandle>,
    ) {
        let gen = self.crawl_generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.execute_crawl_job(gen, target_roots, silent_verify, app);
    }

    fn execute_crawl_job(
        self: &Arc<Self>,
        gen: u64,
        target_roots: Vec<String>,
        silent_verify: bool,
        app: Option<AppHandle>,
    ) {
        self.crawling.store(true, Ordering::SeqCst);
        if !silent_verify {
            {
                let mut sp = self.scan_progress.lock().unwrap_or_else(|e| e.into_inner());
                sp.active = true;
                sp.phase = "Indexation parallèle NAS (16 flux SMB)...".to_string();
                sp.scanned_dirs = 0;
                sp.found_models = 0;
            }
            self.emit_overview(&app);
        }

        let mut any_changed = !silent_verify;

        for root_str in target_roots {
            if self.crawl_generation.load(Ordering::SeqCst) != gen {
                self.crawling.store(false, Ordering::SeqCst);
                return;
            }
            let root_pb = PathBuf::from(&root_str);
            if !root_pb.is_dir() {
                continue;
            }

            let mgr_for_cb = Arc::clone(self);
            let app_for_cb = app.clone();
            let crawled = parallel_crawl_root(&root_pb, move |dirs_cnt, models_cnt| {
                if !silent_verify {
                    {
                        let mut sp = mgr_for_cb
                            .scan_progress
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        sp.active = true;
                        sp.scanned_dirs = dirs_cnt;
                        sp.found_models = models_cnt;
                    }
                    mgr_for_cb.emit_overview(&app_for_cb);
                }
            });

            // Merge previously cached MeshStats & poster_cached flags from existing state!
            let hub_dir = root_pb.join(".tnstl");
            let mut merged_dirs = crawled;
            let mut diff_detected = false;

            {
                let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
                let rkey = norm_key(&root_str);
                if let Some(prev_state) = rs_map.get(&rkey) {
                    // Build lookup `(rel_dir_lower, file_name_lower) -> (size, mtime, stats, poster_cached)`
                    let mut prev_models: HashMap<(String, String), (u64, u64, Option<MeshStats>, bool)> =
                        HashMap::with_capacity(prev_state.dirs.iter().map(|d| d.models.len()).sum());
                    for d in &prev_state.dirs {
                        let dk = d.rel_dir.to_lowercase();
                        for m in &d.models {
                            prev_models.insert(
                                (dk.clone(), m.file_name.to_lowercase()),
                                (
                                    m.size_bytes,
                                    m.modified_ms,
                                    m.cached_stats.clone(),
                                    m.poster_cached,
                                ),
                            );
                        }
                    }

                    let new_total_models: usize = merged_dirs.iter().map(|d| d.models.len()).sum();
                    if prev_state.index_ver < TIDX_CURRENT_VERSION
                        || prev_state.dirs.len() != merged_dirs.len()
                        || prev_models.len() != new_total_models
                        || prev_state.dirs.iter().zip(merged_dirs.iter()).any(|(a, b)| {
                            a.other_files != b.other_files
                                || a.archive_files != b.archive_files
                                || a.images.len() != b.images.len()
                        })
                    {
                        diff_detected = true;
                    }

                    for d in &mut merged_dirs {
                        let dk = d.rel_dir.to_lowercase();
                        for m in &mut d.models {
                            if let Some((psz, pmtime, pstats, pcached)) =
                                prev_models.get(&(dk.clone(), m.file_name.to_lowercase()))
                            {
                                if *psz == m.size_bytes && *pmtime == m.modified_ms {
                                    m.cached_stats = pstats.clone();
                                    m.poster_cached = *pcached;
                                } else {
                                    diff_detected = true;
                                }
                            } else {
                                diff_detected = true;
                            }
                        }
                    }
                } else {
                    diff_detected = true;
                }

                let mut ws = load_shared_workspace(&hub_dir);

                // Reconcile any tagged/favorited items moved externally in Windows Explorer (size + 32KB lazy fingerprint, 0 reads on untagged files!)
                {
                    let mut present_rels: HashSet<String> = HashSet::new();
                    for d in &merged_dirs {
                        for m in &d.models {
                            let rk = if d.rel_dir.is_empty() {
                                norm_rel_key(&m.file_name)
                            } else {
                                norm_rel_key(&format!("{}/{}", d.rel_dir, m.file_name))
                            };
                            present_rels.insert(rk);
                        }
                        for (iname, _, _) in &d.images {
                            let rk = if d.rel_dir.is_empty() {
                                norm_rel_key(iname)
                            } else {
                                norm_rel_key(&format!("{}/{}", d.rel_dir, iname))
                            };
                            present_rels.insert(rk);
                        }
                    }

                    let orphans: Vec<(String, SharedItemMeta)> = ws
                        .items
                        .iter()
                        .filter(|(k, v)| {
                            (v.favorite || !v.tags.is_empty() || !v.notes.is_empty())
                                && v.content_fp.is_some()
                                && v.size_bytes > 0
                                && !present_rels.contains(*k)
                        })
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();

                    if !orphans.is_empty() {
                        let target_sizes: HashSet<u64> =
                            orphans.iter().map(|(_, v)| v.size_bytes).collect();
                        let mut relocated_changed = false;

                        for d in &merged_dirs {
                            for m in &d.models {
                                if !target_sizes.contains(&m.size_bytes) {
                                    continue;
                                }
                                let cand_rel = if d.rel_dir.is_empty() {
                                    norm_rel_key(&m.file_name)
                                } else {
                                    norm_rel_key(&format!("{}/{}", d.rel_dir, m.file_name))
                                };
                                if ws.items.contains_key(&cand_rel) {
                                    continue;
                                }
                                let full_p = if d.rel_dir.is_empty() {
                                    root_pb.join(&m.file_name)
                                } else {
                                    root_pb
                                        .join(d.rel_dir.replace('/', "\\"))
                                        .join(&m.file_name)
                                };
                                if let Some(fp) = compute_lazy_fingerprint(&full_p, m.size_bytes) {
                                    if let Some((old_k, mut old_meta)) = orphans
                                        .iter()
                                        .find(|(_, om)| om.content_fp.as_deref() == Some(fp.as_str()))
                                        .cloned()
                                    {
                                        old_meta.updated_ms = now_ms();
                                        ws.items.remove(&old_k);
                                        ws.items.insert(cand_rel, old_meta);
                                        relocated_changed = true;
                                    }
                                }
                            }
                        }

                        if relocated_changed {
                            ws = merge_and_save_shared_workspace(&hub_dir, &ws, "meta");
                            any_changed = true;
                        }
                    }
                }

                let rev = read_sync_beacon(&hub_dir).map(|b| b.rev).unwrap_or(0);
                if !silent_verify || diff_detected {
                    let _ = save_shared_binary_index(&hub_dir, &merged_dirs);
                    any_changed = true;
                }

                rs_map.insert(
                    rkey,
                    RootRuntimeState {
                        root_path: root_str.clone(),
                        hub_dir,
                        dirs: merged_dirs,
                        workspace: ws,
                        last_beacon_rev: rev,
                        last_sync_ms: now_ms(),
                        index_ver: TIDX_CURRENT_VERSION,
                        index_dirty: false,
                    },
                );
            }
        }

        {
            let mut sp = self.scan_progress.lock().unwrap_or_else(|e| e.into_inner());
            sp.active = false;
            sp.phase.clear();
        }
        self.crawling.store(false, Ordering::SeqCst);

        if any_changed {
            self.rebuild_catalog_from_roots();
        }
        self.emit_overview(&app);
    }

    // ======================= FAST IN-MEMORY CATALOG BUILDER (~18 ms FOR 36,696 ITEMS) =======================

    fn rebuild_catalog_from_roots(&self) {
        let roots_order = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .roots
            .clone();
        let rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());

        let mut all_items: Vec<ModelItem> = Vec::new();
        let mut folder_map: HashMap<String, FolderInternalRecord> = HashMap::new();
        let mut root_trees: Vec<FolderNode> = Vec::new();
        let mut roots_status: Vec<RootShareStatus> = Vec::new();

        let mut fav_count = 0usize;
        let mut untagged_count = 0usize;
        let mut stl_count = 0usize;
        let mut threemf_count = 0usize;
        let mut count_3d = 0usize;
        let mut count_vector = 0usize;
        let mut count_cnc = 0usize;
        let mut count_doc = 0usize;
        let mut count_image = 0usize;
        let mut total_bytes = 0u64;
        let mut tag_set = BTreeSet::new();
        let mut dfs_clock: u32 = 0;

        for root_str in &roots_order {
            let rkey = norm_key(root_str);
            let Some(rs) = rs_map.get(&rkey) else {
                continue;
            };

            let root_pb = PathBuf::from(&rs.root_path);
            let root_name = root_pb
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&rs.root_path)
                .to_string();

            let mut root_model_count = 0usize;
            let mut root_posters_ready = 0usize;

            let mut nodes_by_id: HashMap<String, FolderNode> =
                HashMap::with_capacity(rs.dirs.len());
            let mut children_ids: HashMap<String, Vec<String>> =
                HashMap::with_capacity(rs.dirs.len());
            let mut ordered_ids: Vec<String> = Vec::with_capacity(rs.dirs.len());

            // Ensure every parent path exists even if a parent directory had an intermediate gap
            let mut known_rels: HashSet<String> = HashSet::with_capacity(rs.dirs.len());
            for d in &rs.dirs {
                known_rels.insert(d.rel_dir.clone());
            }

            let mut extra_empty_dirs: Vec<ScannedDirEntry> = Vec::new();
            for d in &rs.dirs {
                if !d.rel_dir.is_empty() {
                    let mut cur = d.rel_dir.as_str();
                    while let Some(slash) = cur.rfind('/') {
                        let parent_rel = &cur[..slash];
                        if !known_rels.contains(parent_rel) {
                            known_rels.insert(parent_rel.to_string());
                            extra_empty_dirs.push(ScannedDirEntry {
                                rel_dir: parent_rel.to_string(),
                                images: Vec::new(),
                                models: Vec::new(),
                                other_files: 0,
                                archive_files: 0,
                            });
                        }
                        cur = parent_rel;
                    }
                }
            }
            if !known_rels.contains("") {
                extra_empty_dirs.push(ScannedDirEntry {
                    rel_dir: String::new(),
                    images: Vec::new(),
                    models: Vec::new(),
                    other_files: 0,
                    archive_files: 0,
                });
            }

            let mut all_dirs: Vec<&ScannedDirEntry> =
                rs.dirs.iter().chain(extra_empty_dirs.iter()).collect();
            all_dirs.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));

            // Identify folders whose subtree contains non-image, non-PDF assets so explicit cover/kit posters
            // (`cover.jpg`, `<FolderName>.jpg`) act as folder posters without duplicating as engraving items,
            // while standalone images and pure image folders are indexed as first-class `"image"` items!
            let mut dirs_with_models_in_subtree: HashSet<String> =
                HashSet::with_capacity(all_dirs.len());
            for d in &all_dirs {
                if d.models.iter().any(|m| m.ext != "pdf") {
                    dirs_with_models_in_subtree.insert(d.rel_dir.clone());
                    let mut cur = d.rel_dir.as_str();
                    while let Some(slash) = cur.rfind('/') {
                        let parent_rel = &cur[..slash];
                        if !dirs_with_models_in_subtree.insert(parent_rel.to_string()) {
                            break;
                        }
                        cur = parent_rel;
                    }
                    if !d.rel_dir.is_empty() {
                        dirs_with_models_in_subtree.insert(String::new());
                    }
                }
            }

            for d in all_dirs {
                let is_root = d.rel_dir.is_empty();
                let has_subtree_models = dirs_with_models_in_subtree.contains(&d.rel_dir);
                let full_dir_str = if is_root {
                    rs.root_path.clone()
                } else {
                    format!("{}\\{}", rs.root_path, d.rel_dir.replace('/', "\\"))
                };
                let fid = make_folder_id(&full_dir_str);

                let parent_id = if is_root {
                    None
                } else if let Some(slash) = d.rel_dir.rfind('/') {
                    let p_rel = &d.rel_dir[..slash];
                    let p_full = format!("{}\\{}", rs.root_path, p_rel.replace('/', "\\"));
                    Some(make_folder_id(&p_full))
                } else {
                    Some(make_folder_id(&rs.root_path))
                };

                let folder_name = if is_root {
                    root_name.clone()
                } else {
                    d.rel_dir
                        .rsplit('/')
                        .next()
                        .unwrap_or(&d.rel_dir)
                        .to_string()
                };

                let display_rel = if is_root {
                    root_name.clone()
                } else {
                    format!("{}/{}", root_name, d.rel_dir)
                };

                let color = rs
                    .workspace
                    .folder_colors
                    .get(&norm_rel_key(&d.rel_dir))
                    .map(|c| c.color.clone())
                    .unwrap_or_default();

                // Map lowercase stem -> (image_file_name, mtime) for O(1) exact sidecar detection
                let mut img_by_stem: HashMap<String, (&str, u64)> = HashMap::new();
                for (iname, imtime, _) in &d.images {
                    if let Some(st) = Path::new(iname).file_stem().and_then(|s| s.to_str()) {
                        img_by_stem
                            .entry(st.to_lowercase())
                            .or_insert((iname.as_str(), *imtime));
                    }
                }
                let mut claimed_images_lower: HashSet<String> = HashSet::new();
                let mut first_3d_item_ref: Option<String> = None;
                let mut first_item_ref: Option<String> = None;
                let non_pdf_model_count = d.models.iter().filter(|m| m.ext != "pdf").count();
                let sole_folder_img: Option<(&str, u64)> = if non_pdf_model_count == 1
                    && !d.images.is_empty()
                    && is_folder_cover_image_name(&folder_name, &d.images[0].0)
                {
                    Some((d.images[0].0.as_str(), d.images[0].1))
                } else {
                    None
                };

                for m in &d.models {
                    let full_model_path = format!("{}\\{}", full_dir_str, m.file_name);
                    let item_id = make_item_id(&full_model_path);
                    let stem = Path::new(&m.file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&m.file_name)
                        .to_string();
                    let stem_low = stem.to_lowercase();

                    let rel_key = if is_root {
                        m.file_name.clone()
                    } else {
                        format!("{}/{}", d.rel_dir, m.file_name)
                    };
                    let rel_key_low = norm_rel_key(&rel_key);

                    let sidecar_hit = if m.ext == "pdf" {
                        None
                    } else {
                        img_by_stem
                            .get(&stem_low)
                            .or_else(|| img_by_stem.get(&format!("{}.poster", stem_low)))
                            .or_else(|| img_by_stem.get(&format!("{}.thumb", stem_low)))
                            .copied()
                            .or(sole_folder_img)
                    };

                    if let Some((sname, _)) = sidecar_hit {
                        claimed_images_lower.insert(sname.to_lowercase());
                    }

                    let ext_str = m.ext.clone();
                    let fam_str = asset_family(&ext_str).to_string();

                    let (poster_kind, poster_ready, poster_ver, has_sidecar, sidecar_full) =
                        if let Some((sname, smtime)) = sidecar_hit {
                            let exact_only = img_by_stem.contains_key(&stem_low)
                                || img_by_stem.contains_key(&format!("{}.poster", stem_low));
                            (
                                "sidecar".to_string(),
                                true,
                                m.modified_ms.wrapping_add(smtime).max(1),
                                exact_only,
                                Some(format!("{}\\{}", full_dir_str, sname)),
                            )
                        } else if ext_str == "svg" {
                            ("svg".to_string(), true, m.modified_ms.max(1), false, None)
                        } else if m.poster_cached {
                            let has_emb = m
                                .cached_stats
                                .as_ref()
                                .map(|s| s.has_embedded_thumb)
                                .unwrap_or(false);
                            let kind = if ext_str == "3mf" && has_emb {
                                "3mf"
                            } else if fam_str == "3d" {
                                "render3d"
                            } else if has_emb {
                                "embedded"
                            } else {
                                "vector2d"
                            };
                            (kind.to_string(), true, m.modified_ms.max(1), false, None)
                        } else {
                            // Lazy on-demand via `http://tnstl.localhost/poster?id=...` when scrolled into view!
                            ("on_demand".to_string(), true, m.modified_ms.max(1), false, None)
                        };

                    if has_sidecar || m.poster_cached || ext_str == "svg" {
                        root_posters_ready += 1;
                    }
                    if ext_str != "pdf" {
                        let ref_str = format!("item:{}:{}", item_id, poster_ver);
                        if fam_str == "3d" && first_3d_item_ref.is_none() {
                            first_3d_item_ref = Some(ref_str.clone());
                        }
                        if first_item_ref.is_none() {
                            first_item_ref = Some(ref_str);
                        }
                    }

                    let meta = rs
                        .workspace
                        .items
                        .get(&rel_key_low)
                        .cloned()
                        .unwrap_or_default();

                    if meta.favorite {
                        fav_count += 1;
                    }
                    if meta.tags.is_empty() {
                        untagged_count += 1;
                    } else {
                        for t in &meta.tags {
                            tag_set.insert(t.clone());
                        }
                    }

                    if ext_str == "3mf" {
                        threemf_count += 1;
                    } else if ext_str == "stl" {
                        stl_count += 1;
                    }
                    match fam_str.as_str() {
                        "3d" => count_3d += 1,
                        "vector" => count_vector += 1,
                        "cnc" => count_cnc += 1,
                        "doc" => count_doc += 1,
                        "image" => count_image += 1,
                        _ => {}
                    }
                    total_bytes = total_bytes.saturating_add(m.size_bytes);
                    root_model_count += 1;

                    let search_lower = format!(
                        "{} {} {} {} {}",
                        stem_low,
                        ext_str,
                        display_rel.to_lowercase(),
                        meta.tags.join(" ").to_lowercase(),
                        meta.notes.to_lowercase()
                    );

                    all_items.push(ModelItem {
                        id: item_id,
                        name: stem,
                        file_name: m.file_name.clone(),
                        ext: ext_str,
                        family: fam_str,
                        path: full_model_path,
                        folder_id: fid.clone(),
                        root_path: rs.root_path.clone(),
                        rel_key,
                        folder_rel: display_rel.clone(),
                        size_bytes: m.size_bytes,
                        modified_ms: m.modified_ms,
                        poster_kind,
                        poster_ready,
                        poster_version: poster_ver,
                        has_sidecar_poster: has_sidecar,
                        sidecar_poster_path: sidecar_full,
                        favorite: meta.favorite,
                        tags: meta.tags,
                        notes: meta.notes,
                        stats: m.cached_stats.clone(),
                        is_duplicate: false,
                        folder_tin: 0,
                        search_lower,
                    });
                }

                // Index standalone engraving images (`.jpg`, `.png`, `.webp`, `.bmp`):
                // - In pure 3D print folders (containing only `.stl`/`.3mf` files, ignoring accompanying `.pdf` notices),
                //   accompanying photos/renders remain clean folder posters & gallery previews (zero clutter on 3D kit libraries).
                // - In pure image folders, Laser/Vector/CNC folders, or folders without direct 3D models,
                //   all unclaimed non-cover images are indexed as first-class `"image"` items!
                let dir_is_pure_3d_kit = d
                    .models
                    .iter()
                    .any(|m| matches!(m.ext.as_str(), "stl" | "3mf"))
                    && d.models
                        .iter()
                        .all(|m| matches!(m.ext.as_str(), "stl" | "3mf" | "pdf"));
                let mut emitted_image_items = 0u32;
                for (iname, imtime, isize) in &d.images {
                    if dir_is_pure_3d_kit {
                        continue;
                    }
                    if claimed_images_lower.contains(&iname.to_lowercase()) {
                        continue;
                    }
                    if has_subtree_models && is_folder_cover_image_name(&folder_name, iname) {
                        continue;
                    }

                    let full_img_path = format!("{}\\{}", full_dir_str, iname);
                    let item_id = make_item_id(&full_img_path);
                    let stem = Path::new(iname)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(iname)
                        .to_string();
                    let stem_low = stem.to_lowercase();
                    let ext_str = Path::new(iname)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("png")
                        .to_ascii_lowercase();

                    let rel_key = if is_root {
                        iname.clone()
                    } else {
                        format!("{}/{}", d.rel_dir, iname)
                    };
                    let rel_key_low = norm_rel_key(&rel_key);
                    let poster_ver = (*imtime).max(1);

                    if first_item_ref.is_none() {
                        first_item_ref = Some(format!("item:{}:{}", item_id, poster_ver));
                    }

                    let meta = rs
                        .workspace
                        .items
                        .get(&rel_key_low)
                        .cloned()
                        .unwrap_or_default();

                    if meta.favorite {
                        fav_count += 1;
                    }
                    if meta.tags.is_empty() {
                        untagged_count += 1;
                    } else {
                        for t in &meta.tags {
                            tag_set.insert(t.clone());
                        }
                    }

                    let eff_size = if *isize > 0 { *isize } else { 1024 };
                    count_image += 1;
                    total_bytes = total_bytes.saturating_add(eff_size);
                    root_model_count += 1;
                    root_posters_ready += 1;
                    emitted_image_items += 1;

                    let search_lower = format!(
                        "{} {} {} {} {}",
                        stem_low,
                        ext_str,
                        display_rel.to_lowercase(),
                        meta.tags.join(" ").to_lowercase(),
                        meta.notes.to_lowercase()
                    );

                    all_items.push(ModelItem {
                        id: item_id,
                        name: stem,
                        file_name: iname.clone(),
                        ext: ext_str,
                        family: "image".to_string(),
                        path: full_img_path,
                        folder_id: fid.clone(),
                        root_path: rs.root_path.clone(),
                        rel_key,
                        folder_rel: display_rel.clone(),
                        size_bytes: eff_size,
                        modified_ms: *imtime,
                        poster_kind: "image".to_string(),
                        poster_ready: true,
                        poster_version: poster_ver,
                        has_sidecar_poster: true,
                        sidecar_poster_path: None,
                        favorite: meta.favorite,
                        tags: meta.tags,
                        notes: meta.notes,
                        stats: None,
                        is_duplicate: false,
                        folder_tin: 0,
                        search_lower,
                    });
                }

                // Prefer folder's own image (`alan-wake.jpg`, `Animal Crossing Diorama.jpg`) for the folder poster,
                // then a 3D model (`stl`/`3mf`), then another non-PDF item (NEVER a `.pdf`!).
                let own_poster_ref = if !d.images.is_empty() {
                    Some(format!("fimg:{}:{}", fid, d.images[0].1.max(1)))
                } else {
                    first_3d_item_ref.or(first_item_ref)
                };

                let direct_count = (d.models.len() as u32).saturating_add(emitted_image_items);
                let image_count_u16 = d.images.len().min(u16::MAX as usize) as u16;
                let direct_total_files = (d.models.len() as u32)
                    .saturating_add(d.images.len() as u32)
                    .saturating_add(d.other_files);
                let direct_archives_u32 = d.archive_files as u32;

                if let Some(ref pid) = parent_id {
                    children_ids.entry(pid.clone()).or_default().push(fid.clone());
                }
                ordered_ids.push(fid.clone());

                folder_map.insert(
                    fid.clone(),
                    FolderInternalRecord {
                        id: fid.clone(),
                        name: folder_name.clone(),
                        path: full_dir_str,
                        root_path: rs.root_path.clone(),
                        rel_dir: d.rel_dir.clone(),
                        display_rel,
                        is_root,
                        direct_count,
                        recursive_count: direct_count,
                        other_count: d.other_files,
                        archive_count: d.archive_files,
                        recursive_total_files: direct_total_files,
                        recursive_archives: direct_archives_u32,
                        images: d.images.clone(),
                        tin: 0,
                        tout: 0,
                    },
                );

                nodes_by_id.insert(
                    fid.clone(),
                    FolderNode {
                        id: fid,
                        name: folder_name,
                        parent_id,
                        is_root,
                        color,
                        direct_count,
                        recursive_count: direct_count,
                        poster_ref: own_poster_ref,
                        image_count: image_count_u16,
                        other_count: d.other_files,
                        archive_count: d.archive_files,
                        recursive_total_files: direct_total_files,
                        recursive_archives: direct_archives_u32,
                        children: Vec::new(),
                    },
                );
            }

            // Bottom-up tree assembly (propagates recursive_count, recursive_total_files, recursive_archives & fallback poster_ref!)
            for fid in ordered_ids.iter().rev() {
                let mut child_nodes = Vec::new();
                if let Some(cids) = children_ids.get(fid) {
                    for cid in cids {
                        if let Some(cn) = nodes_by_id.remove(cid) {
                            child_nodes.push(cn);
                        }
                    }
                }
                child_nodes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

                if let Some(node) = nodes_by_id.get_mut(fid) {
                    let mut rec = node.direct_count;
                    let mut rec_total = node.recursive_total_files;
                    let mut rec_arch = node.recursive_archives;
                    let mut poster = node.poster_ref.clone();
                    // Prefer folder's own `fimg:` poster even if children exist; otherwise inherit child's `fimg:` or `item:`!
                    if poster.is_none() {
                        for c in &child_nodes {
                            if c.poster_ref.as_deref().unwrap_or("").starts_with("fimg:") {
                                poster = c.poster_ref.clone();
                                break;
                            }
                        }
                    }
                    if poster.is_none() {
                        for c in &child_nodes {
                            if c.poster_ref.is_some() {
                                poster = c.poster_ref.clone();
                                break;
                            }
                        }
                    }
                    for c in &child_nodes {
                        rec = rec.saturating_add(c.recursive_count);
                        rec_total = rec_total.saturating_add(c.recursive_total_files);
                        rec_arch = rec_arch.saturating_add(c.recursive_archives);
                    }
                    node.recursive_count = rec;
                    node.recursive_total_files = rec_total;
                    node.recursive_archives = rec_arch;
                    node.poster_ref = poster;
                    node.children = child_nodes;

                    if let Some(frec) = folder_map.get_mut(fid) {
                        frec.recursive_count = rec;
                        frec.recursive_total_files = rec_total;
                        frec.recursive_archives = rec_arch;
                    }
                }
            }

            let root_fid = make_folder_id(&rs.root_path);
            if let Some(root_node) = nodes_by_id.remove(&root_fid) {
                // Assign Euler tour `[tin..=tout]` intervals for O(1) subtree filtering!
                fn assign_euler(
                    node: &FolderNode,
                    clock: &mut u32,
                    fmap: &mut HashMap<String, FolderInternalRecord>,
                ) {
                    *clock += 1;
                    let enter = *clock;
                    for child in &node.children {
                        assign_euler(child, clock, fmap);
                    }
                    let exit = *clock;
                    if let Some(rec) = fmap.get_mut(&node.id) {
                        rec.tin = enter;
                        rec.tout = exit;
                    }
                }
                assign_euler(&root_node, &mut dfs_clock, &mut folder_map);
                root_trees.push(root_node);
            }

            let mut machines: Vec<ConnectedMachine> = rs
                .workspace
                .machines
                .iter()
                .map(|(name, ts)| ConnectedMachine {
                    name: name.clone(),
                    last_seen_ms: *ts,
                })
                .collect();
            machines.sort_by(|a, b| b.last_seen_ms.cmp(&a.last_seen_ms));

            let is_network = rs.root_path.starts_with(r"\\");
            roots_status.push(RootShareStatus {
                root_id: root_fid,
                path: rs.root_path.clone(),
                unc_path: rs.root_path.clone(),
                is_network,
                shared_hub_path: clean_win_path(&rs.hub_dir),
                indexed_models: root_model_count,
                shared_posters_ready: root_posters_ready,
                connected_machines: machines,
                last_sync_ms: rs.last_sync_ms,
            });
        }

        // Compute O(N) duplicate groups, item audit counters,
        // stamp `folder_tin` on every item, and build `item_idx_by_id`
        let mut dup_counts: HashMap<(u64, String, String), usize> =
            HashMap::with_capacity(all_items.len() / 2 + 16);
        for it in &all_items {
            if !is_tiny_corrupted(&it.ext, it.size_bytes) && it.size_bytes >= 16 {
                let key = (it.size_bytes, it.ext.clone(), canonical_dup_stem(&it.name));
                *dup_counts.entry(key).or_insert(0) += 1;
            }
        }

        let mut duplicate_items_count = 0usize;
        let mut no_poster_items_count = 0usize;
        let mut huge_items_count = 0usize;
        let mut corrupted_items_count = 0usize;

        let mut item_idx_by_id = HashMap::with_capacity(all_items.len());
        for (idx, it) in all_items.iter_mut().enumerate() {
            if let Some(frec) = folder_map.get(&it.folder_id) {
                it.folder_tin = frec.tin;
            }
            if is_tiny_corrupted(&it.ext, it.size_bytes) {
                corrupted_items_count += 1;
            } else if it.size_bytes >= 16 {
                let key = (it.size_bytes, it.ext.clone(), canonical_dup_stem(&it.name));
                if dup_counts.get(&key).copied().unwrap_or(0) > 1 {
                    it.is_duplicate = true;
                    duplicate_items_count += 1;
                }
            }
            if !item_has_native_or_photo_poster(it) {
                no_poster_items_count += 1;
            }
            if it.size_bytes >= 50 * 1024 * 1024 {
                huge_items_count += 1;
            }
            item_idx_by_id.insert(it.id.clone(), idx);
        }

        let mut empty_folders_strict_count = 0usize;
        let mut empty_folders_no_model_count = 0usize;
        let mut archive_folders_count = 0usize;
        let mut no_poster_folders_count = 0usize;
        for frec in folder_map.values() {
            if !frec.is_root {
                if frec.recursive_total_files == 0 {
                    empty_folders_strict_count += 1;
                }
                if frec.recursive_count == 0 {
                    empty_folders_no_model_count += 1;
                }
                if frec.archive_count > 0 {
                    archive_folders_count += 1;
                }
                if frec.direct_count > 0 && frec.images.is_empty() {
                    no_poster_folders_count += 1;
                }
            }
        }

        let rev = self.bump_revision();
        let mut cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        *cat = RuntimeCatalog {
            revision: rev,
            roots_status,
            folders_tree: root_trees,
            folder_map,
            items: all_items,
            item_idx_by_id,
            all_tags: tag_set.into_iter().collect(),
            fav_count,
            untagged_count,
            stl_count,
            threemf_count,
            count_3d,
            count_vector,
            count_cnc,
            count_doc,
            count_image,
            total_bytes,
            empty_folders_strict_count,
            empty_folders_no_model_count,
            archive_folders_count,
            no_poster_folders_count,
            duplicate_items_count,
            no_poster_items_count,
            huge_items_count,
            corrupted_items_count,
        };
    }

    // ======================= ULTRA-FAST PAGINATED QUERY ENGINE (< 2 ms) =======================

    pub fn query_items(&self, spec: QuerySpec, offset: usize, limit: usize) -> QueryPageResult {
        let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        let rev = cat.revision;

        if spec.nav_view == "folder_audit"
            || (spec.nav_view == "roots"
                && spec.search.trim().is_empty()
                && spec.tag.is_none()
                && (spec.file_filter.is_empty() || spec.file_filter == "all"))
        {
            return QueryPageResult {
                revision: rev,
                total_matching: 0,
                folder_detail: None,
                items: Vec::new(),
            };
        }

        let folder_detail = spec.folder_id.as_ref().and_then(|fid| {
            cat.folder_map.get(fid).map(|rec| FolderDetail {
                id: rec.id.clone(),
                name: rec.name.clone(),
                path: rec.path.clone(),
                rel_path: rec.display_rel.clone(),
                is_root: rec.is_root,
                direct_count: rec.direct_count,
                recursive_count: rec.recursive_count,
                other_count: rec.other_count,
                archive_count: rec.archive_count,
                recursive_total_files: rec.recursive_total_files,
                recursive_archives: rec.recursive_archives,
                image_names: rec.images.iter().map(|(n, _, _)| n.clone()).collect(),
                poster_version: rec.images.first().map(|(_, m, _)| (*m).max(1)).unwrap_or(1),
            })
        });

        // Hit cached index slice if query spec & revision haven't changed!
        {
            let qcache = self.query_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref cq) = *qcache {
                if cq.revision == rev && cq.spec == spec {
                    let total = cq.indices.len();
                    let start = offset.min(total);
                    let end = (start + limit).min(total);
                    let page: Vec<ModelItem> = cq.indices[start..end]
                        .iter()
                        .filter_map(|&i| cat.items.get(i as usize).cloned())
                        .collect();
                    return QueryPageResult {
                        revision: rev,
                        total_matching: total,
                        folder_detail,
                        items: page,
                    };
                }
            }
        }

        // Compute filtered indices in ~1.2 ms using Euler tour interval `[tin..=tout]`
        let folder_bounds: Option<(u32, u32, &str)> = if spec.nav_view == "folder" {
            spec.folder_id.as_deref().and_then(|fid| {
                cat.folder_map
                    .get(fid)
                    .map(|rec| (rec.tin, rec.tout, fid))
            })
        } else {
            None
        };

        let q_tokens: Vec<String> = spec
            .search
            .trim()
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();

        let ff = spec.file_filter.as_str();
        let now_ts = now_ms();
        let cutoff_7d = now_ts.saturating_sub(7 * 86_400_000);
        let cutoff_30d = now_ts.saturating_sub(30 * 86_400_000);

        let mut matched: Vec<u32> = Vec::with_capacity(2048);
        for (idx, it) in cat.items.iter().enumerate() {
            if spec.nav_view == "favorites" && !it.favorite {
                continue;
            }
            if spec.nav_view == "untagged" && !it.tags.is_empty() {
                continue;
            }
            if let Some((tin, tout, exact_fid)) = folder_bounds {
                if spec.include_subfolders {
                    if it.folder_tin < tin || it.folder_tin > tout {
                        continue;
                    }
                } else if it.folder_id != exact_fid {
                    continue;
                }
            } else if spec.nav_view == "folder" {
                continue;
            }

            let ef = spec.ext_filter.as_str();
            if !ef.is_empty() && ef != "all" {
                let ext_ok = if let Some(fam) = ef.strip_prefix("family:") {
                    it.family == fam
                } else if ef == "dxf" {
                    it.ext == "dxf" || it.ext == "dxg"
                } else if ef == "jpg" {
                    it.ext == "jpg" || it.ext == "jpeg"
                } else if ef == "lbrn2" {
                    it.ext == "lbrn2" || it.ext == "lbrn"
                } else if ef == "gcode" {
                    matches!(it.ext.as_str(), "gcode" | "nc" | "tap" | "cnc")
                } else {
                    it.ext == ef
                };
                if !ext_ok {
                    continue;
                }
            }

            match ff {
                "" | "all" => {}
                "has_poster" => {
                    if !item_has_native_or_photo_poster(it) {
                        continue;
                    }
                }
                "no_poster" => {
                    if item_has_native_or_photo_poster(it) {
                        continue;
                    }
                }
                "duplicates" => {
                    if !it.is_duplicate {
                        continue;
                    }
                }
                "size_huge" => {
                    if it.size_bytes < 50 * 1024 * 1024 {
                        continue;
                    }
                }
                "size_large" => {
                    if it.size_bytes < 10 * 1024 * 1024 || it.size_bytes >= 50 * 1024 * 1024 {
                        continue;
                    }
                }
                "size_medium" => {
                    if it.size_bytes < 1024 * 1024 || it.size_bytes >= 10 * 1024 * 1024 {
                        continue;
                    }
                }
                "size_small" => {
                    if it.size_bytes >= 1024 * 1024 {
                        continue;
                    }
                }
                "corrupted_tiny" => {
                    if !is_tiny_corrupted(&it.ext, it.size_bytes) {
                        continue;
                    }
                }
                "recent_7d" => {
                    if it.modified_ms < cutoff_7d {
                        continue;
                    }
                }
                "recent_30d" => {
                    if it.modified_ms < cutoff_30d {
                        continue;
                    }
                }
                "with_notes" => {
                    if it.notes.trim().is_empty() {
                        continue;
                    }
                }
                "tagged" => {
                    if it.tags.is_empty() {
                        continue;
                    }
                }
                _ => {}
            }

            if let Some(ref tag) = spec.tag {
                if !it.tags.iter().any(|t| t == tag) {
                    continue;
                }
            }
            if !q_tokens.is_empty() && !q_tokens.iter().all(|tok| it.search_lower.contains(tok)) {
                continue;
            }
            matched.push(idx as u32);
        }

        // Sort matched indices (groups duplicates adjacent when `file_filter == "duplicates"`)
        let asc = spec.sort_asc;
        let is_dup_mode = ff == "duplicates";
        match spec.sort_by.as_str() {
            "date" => {
                matched.sort_by(|&a, &b| {
                    let cmp = cat.items[a as usize]
                        .modified_ms
                        .cmp(&cat.items[b as usize].modified_ms);
                    if asc { cmp } else { cmp.reverse() }
                });
            }
            "size" => {
                matched.sort_by(|&a, &b| {
                    let ia = &cat.items[a as usize];
                    let ib = &cat.items[b as usize];
                    let cmp = ia
                        .size_bytes
                        .cmp(&ib.size_bytes)
                        .then_with(|| canonical_dup_stem(&ia.name).cmp(&canonical_dup_stem(&ib.name)));
                    if asc { cmp } else { cmp.reverse() }
                });
            }
            "volume" => {
                matched.sort_by(|&a, &b| {
                    let va = cat.items[a as usize]
                        .stats
                        .as_ref()
                        .map(|s| s.volume_cm3)
                        .unwrap_or(0.0);
                    let vb = cat.items[b as usize]
                        .stats
                        .as_ref()
                        .map(|s| s.volume_cm3)
                        .unwrap_or(0.0);
                    let cmp = va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal);
                    if asc { cmp } else { cmp.reverse() }
                });
            }
            _ => {
                if is_dup_mode {
                    matched.sort_by(|&a, &b| {
                        let ia = &cat.items[a as usize];
                        let ib = &cat.items[b as usize];
                        let cmp = canonical_dup_stem(&ia.name)
                            .cmp(&canonical_dup_stem(&ib.name))
                            .then_with(|| ia.size_bytes.cmp(&ib.size_bytes))
                            .then_with(|| ia.path.cmp(&ib.path));
                        if asc { cmp } else { cmp.reverse() }
                    });
                } else {
                    matched.sort_by(|&a, &b| {
                        let ia = &cat.items[a as usize];
                        let ib = &cat.items[b as usize];
                        let cmp = ia
                            .search_lower
                            .cmp(&ib.search_lower)
                            .then_with(|| ia.file_name.cmp(&ib.file_name));
                        if asc { cmp } else { cmp.reverse() }
                    });
                }
            }
        }

        let total = matched.len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        let page: Vec<ModelItem> = matched[start..end]
            .iter()
            .filter_map(|&i| cat.items.get(i as usize).cloned())
            .collect();

        *self.query_cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(CachedQuery {
            revision: rev,
            spec,
            indices: matched,
        });

        QueryPageResult {
            revision: rev,
            total_matching: total,
            folder_detail,
            items: page,
        }
    }

    // ======================= SHARED NAS + LOCAL SSD POSTER & FOLDER IMAGE SERVING =======================

    /// Serves folder poster images (`Alan Wake/alan-wake.jpg`, `Animal Crossing Diorama.jpg`)
    /// with 380x380 cached thumbnails stored in BOTH `<Root>/.tnstl/posters_3d/` AND local SSD mirror!
    pub fn resolve_folder_poster_bytes(
        &self,
        folder_id: &str,
        img_index: usize,
        full_res: bool,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let (folder_path, root_path, rel_dir, img_name, img_mtime) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(folder_id)
                .ok_or_else(|| "Dossier introuvable".to_string())?;
            let (iname, imtime, _) = rec
                .images
                .get(img_index)
                .or_else(|| rec.images.first())
                .ok_or_else(|| "Aucune affiche dans ce dossier".to_string())?
                .clone();
            (
                rec.path.clone(),
                rec.root_path.clone(),
                rec.rel_dir.clone(),
                iname,
                imtime,
            )
        };

        let full_img_path = Path::new(&folder_path).join(&img_name);
        if full_res {
            let bytes = fs::read(&full_img_path).map_err(|e| e.to_string())?;
            let ext = full_img_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("jpg")
                .to_ascii_lowercase();
            let mime = match ext.as_str() {
                "png" => "image/png",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                _ => "image/jpeg",
            };
            return Ok((bytes, mime));
        }

        let rel_img = if rel_dir.is_empty() {
            img_name
        } else {
            format!("{}/{}", rel_dir, img_name)
        };
        let key = make_shared_img_thumb_key(&rel_img, img_mtime);
        let nas_cache_dir = Path::new(&root_path).join(".tnstl").join("posters_3d");

        self.resolve_or_resize_image_thumb(&full_img_path, &key, &nas_cache_dir)
    }

    fn resolve_or_resize_image_thumb(
        &self,
        src_img: &Path,
        key: &str,
        nas_cache_dir: &Path,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let local_jpg = sharded_path(&self.local_mirror_dir, key, "jpg");
        if let Ok(bytes) = fs::read(&local_jpg) {
            return Ok((bytes, "image/jpeg"));
        }
        let local_png = sharded_path(&self.local_mirror_dir, key, "png");
        if let Ok(bytes) = fs::read(&local_png) {
            return Ok((bytes, "image/png"));
        }

        let nas_jpg = sharded_path(nas_cache_dir, key, "jpg");
        if let Ok(bytes) = fs::read(&nas_jpg) {
            write_cached_file(&local_jpg, &bytes);
            return Ok((bytes, "image/jpeg"));
        }
        let nas_png = sharded_path(nas_cache_dir, key, "png");
        if let Ok(bytes) = fs::read(&nas_png) {
            write_cached_file(&local_png, &bytes);
            return Ok((bytes, "image/png"));
        }

        let raw = fs::read(src_img).map_err(|e| format!("Lecture image impossible: {}", e))?;
        // If already compact (< 95 KB), serve & mirror directly without re-encoding
        let ext = src_img
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_ascii_lowercase();
        if raw.len() < 95_000 && matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
            let is_png = ext == "png";
            let out_ext = if is_png { "png" } else { "jpg" };
            write_cached_file(&sharded_path(&self.local_mirror_dir, key, out_ext), &raw);
            write_cached_file(&sharded_path(nas_cache_dir, key, out_ext), &raw);
            return Ok((raw, if is_png { "image/png" } else { "image/jpeg" }));
        }

        if let Ok(decoded) = image::load_from_memory(&raw) {
            let thumb = if decoded.width() > 384 || decoded.height() > 384 {
                decoded.thumbnail(384, 384)
            } else {
                decoded
            };
            let has_alpha = thumb.color().has_alpha();
            let mut out = Vec::with_capacity(32_000);
            if has_alpha {
                if thumb
                    .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
                    .is_ok()
                {
                    write_cached_file(&local_png, &out);
                    write_cached_file(&nas_png, &out);
                    return Ok((out, "image/png"));
                }
            } else if thumb
                .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
                .is_ok()
            {
                write_cached_file(&local_jpg, &out);
                write_cached_file(&nas_jpg, &out);
                return Ok((out, "image/jpeg"));
            }
        }

        let mime = match ext.as_str() {
            "png" => "image/png",
            "webp" => "image/webp",
            _ => "image/jpeg",
        };
        Ok((raw, mime))
    }

    /// Serves asset poster (`http://tnstl.localhost/poster?id=...&mode=auto|3d`):
    /// 1. Standalone images (`.png`, `.jpg`, `.webp`, `.bmp`) -> 384x384 cached thumbnail + resolution stats
    /// 2. `.svg` -> direct sanitized `image/svg+xml` + vector dimensions
    /// 3. Local SSD mirror (`0.1 ms`) & Shared NAS `<Root>/.tnstl/posters_3d/` (`1.5 ms`)
    /// 4. Sidecar image (`<stem>.png/.jpg`, resized & mirrored)
    /// 5. On-demand 3D mesh render (`stl`, `3mf`) or 2D Laser/CNC/CAD/PDF render (`dxf`, `dxg`, `cdr`, `pdf`, `lbrn2`, `gcode`, ...)
    pub fn resolve_poster_bytes(
        &self,
        item_id: &str,
        force_3d: bool,
        app: Option<&AppHandle>,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Fichier introuvable".to_string())?;
        let nas_cache_dir = Path::new(&item.root_path).join(".tnstl").join("posters_3d");
        let model_path = Path::new(&item.path);

        // Standalone engraving image (`.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`)
        if item.family == "image" {
            if item.stats.is_none() {
                if let Some(st) = inspect_image_stats(model_path, &item.ext) {
                    self.record_item_poster_cached(&item, Some(st), "image", app);
                }
            }
            let key = make_shared_img_thumb_key(&item.rel_key, item.modified_ms);
            return self.resolve_or_resize_image_thumb(model_path, &key, &nas_cache_dir);
        }

        // For non-3D files, `force_3d` falls back to normal `auto` poster
        let eff_force_3d = force_3d && item.family == "3d";

        if !eff_force_3d {
            if let Some(ref sidecar) = item.sidecar_poster_path {
                let sp = Path::new(sidecar);
                if sp.is_file() {
                    let key = make_shared_img_thumb_key(&item.rel_key, item.poster_version);
                    return self.resolve_or_resize_image_thumb(sp, &key, &nas_cache_dir);
                }
            }
        }

        // Direct infinitely-sharp vector serving for `.svg`
        if item.ext == "svg" {
            match inspect_and_prepare_svg(model_path) {
                Ok((svg_bytes, stats)) => {
                    self.record_item_poster_cached(&item, Some(stats), "svg", app);
                    return Ok((svg_bytes, "image/svg+xml"));
                }
                Err(_) => {
                    let fallback =
                        render_technical_sheet_poster_png("SVG", "VECTEUR SVG", [0.0, 0.0], 1)?;
                    return Ok((fallback, "image/png"));
                }
            }
        }

        let key =
            make_shared_poster_key(&item.rel_key, item.size_bytes, item.modified_ms, eff_force_3d);

        // 1. Check Local SSD Mirror (`0.1 ms`, zero semaphore wait!)
        let local_png = sharded_path(&self.local_mirror_dir, &key, "png");
        if let Ok(bytes) = fs::read(&local_png) {
            return Ok((bytes, "image/png"));
        }
        if !eff_force_3d && item.ext == "3mf" {
            let local_jpg = sharded_path(&self.local_mirror_dir, &key, "jpg");
            if let Ok(bytes) = fs::read(&local_jpg) {
                return Ok((bytes, "image/jpeg"));
            }
        }

        // 2. Check Shared NAS Cache (`1.5 ms`, generated by any PC on the network!)
        let nas_png = sharded_path(&nas_cache_dir, &key, "png");
        if let Ok(bytes) = fs::read(&nas_png) {
            write_cached_file(&local_png, &bytes);
            let cached_kind = if item.family == "3d" {
                "render3d"
            } else {
                "vector2d"
            };
            self.record_item_poster_cached(&item, None, cached_kind, app);
            return Ok((bytes, "image/png"));
        }
        if !eff_force_3d && item.ext == "3mf" {
            let nas_jpg = sharded_path(&nas_cache_dir, &key, "jpg");
            if let Ok(bytes) = fs::read(&nas_jpg) {
                let local_jpg = sharded_path(&self.local_mirror_dir, &key, "jpg");
                write_cached_file(&local_jpg, &bytes);
                self.record_item_poster_cached(&item, None, "3mf", app);
                return Ok((bytes, "image/jpeg"));
            }
        }

        // 3. Cache miss -> acquire 1 of 6 bounded render slots so NAS never saturates
        let _permit = self.render_sem.acquire();

        // Double-check after acquiring permit in case duplicate request just finished
        if let Ok(bytes) = fs::read(&local_png) {
            return Ok((bytes, "image/png"));
        }

        // Non-3D CNC / Vector / CAD / Document formats (`dxf`, `dxg`, `cdr`, `pdf`, `lbrn2`, `gcode`, ...)
        if item.family != "3d" {
            let (png, stats) = generate_cnc_laser_poster_png_and_stats(model_path, &item.ext)?;
            write_cached_file(&local_png, &png);
            write_cached_file(&nas_png, &png);
            let kind = if stats.has_embedded_thumb {
                "embedded"
            } else {
                "vector2d"
            };
            self.record_item_poster_cached(&item, Some(stats), kind, app);
            return Ok((png, "image/png"));
        }

        // Fast path for 3MF in `auto` mode: check embedded slicer thumbnail BEFORE parsing 500k XML triangles!
        if !eff_force_3d && item.ext == "3mf" {
            if let Some((emb_bytes, ext)) = extract_3mf_embedded_thumbnail(model_path) {
                let is_jpg = ext == "jpg" || ext == "jpeg";
                let out_ext = if is_jpg { "jpg" } else { "png" };
                let mime = if is_jpg { "image/jpeg" } else { "image/png" };
                write_cached_file(&sharded_path(&self.local_mirror_dir, &key, out_ext), &emb_bytes);
                write_cached_file(&sharded_path(&nas_cache_dir, &key, out_ext), &emb_bytes);
                self.record_item_poster_cached(&item, None, "3mf", app);
                return Ok((emb_bytes, mime));
            }
        }

        let parsed = parse_mesh_file(model_path)?;
        let stats = parsed.stats.clone();
        let png = render_mesh_poster_png(&parsed, None)?;

        // Write to BOTH Local SSD mirror AND Shared NAS cache (and both `r3d` and `auto` keys if STL!)
        let r3d_key = make_shared_poster_key(&item.rel_key, item.size_bytes, item.modified_ms, true);
        write_cached_file(&sharded_path(&self.local_mirror_dir, &r3d_key, "png"), &png);
        write_cached_file(&sharded_path(&nas_cache_dir, &r3d_key, "png"), &png);

        if !eff_force_3d {
            write_cached_file(&local_png, &png);
            write_cached_file(&nas_png, &png);
        } else if item.ext == "stl" {
            let auto_key =
                make_shared_poster_key(&item.rel_key, item.size_bytes, item.modified_ms, false);
            write_cached_file(&sharded_path(&self.local_mirror_dir, &auto_key, "png"), &png);
            write_cached_file(&sharded_path(&nas_cache_dir, &auto_key, "png"), &png);
        }

        self.record_item_poster_cached(&item, Some(stats), "render3d", app);
        Ok((png, "image/png"))
    }

    /// Streams raw file bytes (`application/pdf`, `image/svg+xml`, full-res `image/png`, etc.) for interactive preview
    pub fn resolve_raw_item_bytes(
        &self,
        item_id: &str,
        app: Option<&AppHandle>,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Fichier introuvable".to_string())?;
        let p = Path::new(&item.path);

        if item.ext == "svg" {
            let (svg_bytes, stats) = inspect_and_prepare_svg(p)?;
            if item.stats.is_none() {
                self.record_item_poster_cached(&item, Some(stats), "svg", app);
            }
            return Ok((svg_bytes, "image/svg+xml"));
        }

        if item.family == "image" && item.stats.is_none() {
            if let Some(st) = inspect_image_stats(p, &item.ext) {
                self.record_item_poster_cached(&item, Some(st), "image", app);
            }
        }

        let bytes = fs::read(p).map_err(|e| format!("Lecture fichier impossible: {}", e))?;
        Ok((bytes, raw_mime_for_ext(&item.ext)))
    }

    /// Generates an interactive `<svg>` (`image/svg+xml`) for `.dxf`, `.dxg`, `.gcode`, `.nc`, `.tap`, `.cnc`, `.svg`
    pub fn resolve_vector2d_svg(
        &self,
        item_id: &str,
        app: Option<&AppHandle>,
    ) -> Result<(Vec<u8>, &'static str), String> {
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Fichier introuvable".to_string())?;
        let p = Path::new(&item.path);
        let (svg_bytes, stats) = generate_interactive_vector_svg(p, &item.ext)?;
        if item.stats.is_none() {
            let kind = if item.ext == "svg" { "svg" } else { "vector2d" };
            self.record_item_poster_cached(&item, Some(stats), kind, app);
        }
        Ok((svg_bytes, "image/svg+xml"))
    }

    fn record_item_poster_cached(
        &self,
        item: &ModelItem,
        new_stats: Option<MeshStats>,
        kind: &str,
        app: Option<&AppHandle>,
    ) {
        let mut patch_to_emit: Option<ItemPatchEvent> = None;
        {
            let mut cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&idx) = cat.item_idx_by_id.get(&item.id) {
                let mut dec_no_poster = false;
                if let Some(it) = cat.items.get_mut(idx) {
                    let changed = it.poster_kind == "on_demand"
                        || (new_stats.is_some() && it.stats.is_none());
                    let had_img_poster = item_has_native_or_photo_poster(it);
                    if it.sidecar_poster_path.is_none() {
                        it.poster_kind = kind.to_string();
                    }
                    let now_has_img_poster = item_has_native_or_photo_poster(it);
                    if !had_img_poster && now_has_img_poster {
                        dec_no_poster = true;
                    }
                    it.poster_ready = true;
                    if new_stats.is_some() {
                        it.stats = new_stats.clone();
                    }
                    if changed {
                        patch_to_emit = Some(ItemPatchEvent {
                            id: it.id.clone(),
                            poster_kind: it.poster_kind.clone(),
                            poster_ready: true,
                            poster_version: it.poster_version,
                            stats: it.stats.clone(),
                        });
                    }
                }
                if dec_no_poster {
                    cat.no_poster_items_count = cat.no_poster_items_count.saturating_sub(1);
                }
            }
        }

        // Also update RootRuntimeState so periodic flush persists `MeshStats` & `poster_cached` into `.tnstl/index_v2.bin`!
        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rs) = rs_map.get_mut(&norm_key(&item.root_path)) {
                let rel_norm = item.rel_key.replace('\\', "/");
                let (rel_d, fname) = match rel_norm.rfind('/') {
                    Some(pos) => (&rel_norm[..pos], &rel_norm[pos + 1..]),
                    None => ("", rel_norm.as_str()),
                };
                if let Some(d) = rs
                    .dirs
                    .iter_mut()
                    .find(|d| d.rel_dir.eq_ignore_ascii_case(rel_d))
                {
                    if let Some(m) = d
                        .models
                        .iter_mut()
                        .find(|m| m.file_name.eq_ignore_ascii_case(fname))
                    {
                        let mark_png_cached = kind != "svg";
                        if (mark_png_cached && !m.poster_cached)
                            || (new_stats.is_some() && m.cached_stats.is_none())
                        {
                            if mark_png_cached {
                                m.poster_cached = true;
                            }
                            if new_stats.is_some() {
                                m.cached_stats = new_stats;
                            }
                            rs.index_dirty = true;
                        }
                    }
                }
            }
        }

        if let (Some(h), Some(ev)) = (app, patch_to_emit) {
            let _ = h.emit("item-patched", ev);
        }
    }

    // ======================= OPTIONAL THROTTLED NAS POSTER PRE-WARMER =======================

    pub fn set_batch_poster_worker(self: &Arc<Self>, active: bool, app: Option<AppHandle>) {
        let was_active = self.batch_poster_active.swap(active, Ordering::SeqCst);
        if !active {
            self.emit_overview(&app);
            return;
        }
        if was_active {
            return;
        }

        let queue: Vec<String> = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            cat.items
                .iter()
                .filter(|it| it.poster_kind == "on_demand")
                .map(|it| it.id.clone())
                .collect()
        };

        self.batch_poster_done.store(0, Ordering::SeqCst);
        self.batch_poster_total.store(queue.len(), Ordering::SeqCst);
        self.emit_overview(&app);

        if queue.is_empty() {
            self.batch_poster_active.store(false, Ordering::SeqCst);
            self.emit_overview(&app);
            return;
        }

        let mgr = Arc::clone(self);
        std::thread::spawn(move || {
            // Throttled 2-worker chunk loop so browsing remains 100% responsive over SMB!
            for (idx, item_id) in queue.iter().enumerate() {
                if !mgr.batch_poster_active.load(Ordering::SeqCst) {
                    break;
                }
                let _ = mgr.resolve_poster_bytes(item_id, false, app.as_ref());
                mgr.batch_poster_done.store(idx + 1, Ordering::Relaxed);
                if idx % 15 == 0 {
                    mgr.emit_overview(&app);
                }
            }
            mgr.flush_dirty_indexes();
            mgr.batch_poster_active.store(false, Ordering::SeqCst);
            mgr.emit_overview(&app);
        });
    }

    pub fn flush_dirty_indexes(&self) {
        let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
        for rs in rs_map.values_mut() {
            if rs.index_dirty {
                let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
                rs.index_ver = TIDX_CURRENT_VERSION;
                rs.index_dirty = false;
            }
        }
    }

    // ======================= MULTI-PC WATCHER & NAS HEARTBEAT LOOP =======================

    pub fn start_watcher_loop(self: &Arc<Self>, app: AppHandle) {
        self.sync_watcher_roots();

        let mgr = Arc::clone(self);
        std::thread::spawn(move || {
            let mut tick = 0u64;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                tick += 1;

                // 1. Local / SMB ReadDirectoryChangesW debounced trigger
                let last_ev = mgr.last_fs_event_ms.load(Ordering::SeqCst);
                if last_ev > 0 {
                    let now = now_ms();
                    if now < mgr.suppress_until_ms.load(Ordering::SeqCst) {
                        mgr.last_fs_event_ms.store(0, Ordering::SeqCst);
                    } else if now.saturating_sub(last_ev) >= 450
                        && !mgr.crawling.load(Ordering::SeqCst)
                    {
                        mgr.last_fs_event_ms.store(0, Ordering::SeqCst);
                        let roots = mgr
                            .local_cfg
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .roots
                            .clone();
                        mgr.spawn_parallel_crawl(roots, true, Some(app.clone()));
                    }
                }

                // 1b. Every 500ms: check if a second TNSTL instance forwarded CLI paths before exiting!
                if tick % 2 == 0 {
                    let forwarded = crate::win_drag_single::take_forwarded_args_file();
                    if !forwarded.is_empty() {
                        let _ = mgr.add_watched_roots(forwarded, Some(app.clone()));
                        let _ = app.emit("overview-updated", mgr.current_overview());
                    }
                }

                // 2. Every 2.5s: check `.tnstl/sync_beacon.json` on each NAS root for multi-PC live sync!
                if tick % 10 == 0 && !mgr.crawling.load(Ordering::SeqCst) {
                    mgr.poll_multi_pc_nas_beacons(&app);
                }

                // 3. Every 12.5s: flush any dirty `index_v2.bin` (new MeshStats / cached posters) to NAS
                if tick % 50 == 0 && !mgr.crawling.load(Ordering::SeqCst) {
                    mgr.flush_dirty_indexes();
                }
            }
        });
    }

    fn poll_multi_pc_nas_beacons(self: &Arc<Self>, app: &AppHandle) {
        let my_machine = get_machine_name();
        let mut need_rebuild = false;
        let mut roots_to_reload_index: Vec<String> = Vec::new();

        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            for rs in rs_map.values_mut() {
                if let Some(beacon) = read_sync_beacon(&rs.hub_dir) {
                    if beacon.rev > rs.last_beacon_rev {
                        rs.last_beacon_rev = beacon.rev;
                        rs.last_sync_ms = now_ms();
                        if beacon.machine != my_machine {
                            rs.workspace = load_shared_workspace(&rs.hub_dir);
                            if beacon.action == "fs" || beacon.action == "index" {
                                if let Some((_, idx_ver, cached_dirs)) =
                                    load_shared_binary_index(&rs.hub_dir)
                                {
                                    rs.dirs = cached_dirs;
                                    rs.index_ver = idx_ver;
                                } else {
                                    roots_to_reload_index.push(rs.root_path.clone());
                                }
                            }
                            need_rebuild = true;
                        }
                    }
                }
            }
        }

        if need_rebuild {
            self.rebuild_catalog_from_roots();
            let _ = app.emit("overview-updated", self.current_overview());
        }
        if !roots_to_reload_index.is_empty() {
            self.spawn_parallel_crawl(roots_to_reload_index, true, Some(app.clone()));
        }
    }

    fn suppress_watcher(&self, duration_ms: u64) {
        self.suppress_until_ms
            .store(now_ms() + duration_ms, Ordering::SeqCst);
    }

    fn sync_watcher_roots(self: &Arc<Self>) {
        let roots = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .roots
            .clone();

        let mut watcher_guard = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
        if watcher_guard.is_none() {
            let mgr_weak = Arc::downgrade(self);
            let created = RecommendedWatcher::new(
                move |res: Result<notify::Event, notify::Error>| {
                    if let Ok(event) = res {
                        let relevant = matches!(
                            event.kind,
                            notify::EventKind::Create(_)
                                | notify::EventKind::Modify(_)
                                | notify::EventKind::Remove(_)
                        );
                        if !relevant {
                            return;
                        }
                        // Ignore internal `.tnstl` cache/index writes and OS junk files so we never trigger self-loops!
                        let touches_user_files = event.paths.iter().any(|p| {
                            let s = p.to_string_lossy();
                            if s.contains("\\.tnstl\\") || s.ends_with("\\.tnstl") {
                                return false;
                            }
                            if p.is_dir() {
                                return true;
                            }
                            let fname = p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("");
                            !fname.is_empty() && !is_ignored_os_junk_file(fname)
                        });
                        if touches_user_files {
                            if let Some(mgr) = mgr_weak.upgrade() {
                                if now_ms() >= mgr.suppress_until_ms.load(Ordering::SeqCst) {
                                    mgr.last_fs_event_ms.store(now_ms(), Ordering::SeqCst);
                                }
                            }
                        }
                    }
                },
                NotifyConfig::default(),
            );
            if let Ok(w) = created {
                *watcher_guard = Some(w);
            }
        }

        if let Some(ref mut w) = *watcher_guard {
            let mut watched = self.watched_set.lock().unwrap_or_else(|e| e.into_inner());
            let desired: HashSet<String> = roots.iter().cloned().collect();

            for old in watched.difference(&desired).cloned().collect::<Vec<_>>() {
                let _ = w.unwatch(Path::new(&old));
                watched.remove(&old);
            }
            for r in desired.difference(&watched).cloned().collect::<Vec<_>>() {
                if Path::new(&r).is_dir() && w.watch(Path::new(&r), RecursiveMode::Recursive).is_ok()
                {
                    watched.insert(r);
                }
            }
        }
    }

    /// Re-scans only a single modified directory on disk (takes ~5 ms over SMB instead of rescanning 36,696 files!)
    /// and updates `.tnstl/index_v2.bin` + `.tnstl/sync_beacon.json` for all computers!
    fn refresh_single_directory_in_root(&self, root_path: &str, rel_dir: &str) {
        let root_pb = PathBuf::from(root_path);
        let dir_pb = if rel_dir.is_empty() {
            root_pb.clone()
        } else {
            root_pb.join(rel_dir.replace('/', "\\"))
        };

        let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rs) = rs_map.get_mut(&norm_key(root_path)) else {
            return;
        };

        if !dir_pb.is_dir() {
            let prefix = format!("{}/", rel_dir.to_lowercase());
            rs.dirs.retain(|d| {
                let dl = d.rel_dir.to_lowercase();
                dl != rel_dir.to_lowercase() && !dl.starts_with(&prefix)
            });
            let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
            rs.index_ver = TIDX_CURRENT_VERSION;
            bump_sync_beacon(&rs.hub_dir, "fs");
            rs.last_beacon_rev = read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
            return;
        }

        let mut models = Vec::new();
        let mut images = Vec::new();
        let mut other_files = 0u32;
        let mut archive_files = 0u16;

        // Keep existing cached stats for unchanged files in this directory
        let prev_map: HashMap<String, (u64, u64, Option<MeshStats>, bool)> = rs
            .dirs
            .iter()
            .find(|d| d.rel_dir.eq_ignore_ascii_case(rel_dir))
            .map(|d| {
                d.models
                    .iter()
                    .map(|m| {
                        (
                            m.file_name.to_lowercase(),
                            (
                                m.size_bytes,
                                m.modified_ms,
                                m.cached_stats.clone(),
                                m.poster_cached,
                            ),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        if let Ok(rd) = fs::read_dir(&dir_pb) {
            for entry in rd.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                if ft.is_file() && !is_ignored_os_junk_file(&fname) {
                    let ext = Path::new(&fname)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if is_model_ext(&ext) {
                        if let Ok(meta) = entry.metadata() {
                            let sz = meta.len();
                            let mt = file_modified_ms(&meta);
                            let (stats, pcached) = prev_map
                                .get(&fname.to_lowercase())
                                .and_then(|(psz, pmt, st, pc)| {
                                    if *psz == sz && *pmt == mt {
                                        Some((st.clone(), *pc))
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or((None, false));
                            models.push(ScannedModelEntry {
                                file_name: fname,
                                ext,
                                size_bytes: sz,
                                modified_ms: mt,
                                cached_stats: stats,
                                poster_cached: pcached,
                            });
                        }
                    } else if is_image_ext(&ext) {
                        let (mt, sz) = entry
                            .metadata()
                            .map(|m| (file_modified_ms(&m), m.len()))
                            .unwrap_or((1, 0));
                        images.push((fname, mt, sz));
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
        sort_folder_images(folder_name, &mut images);

        if let Some(existing) = rs
            .dirs
            .iter_mut()
            .find(|d| d.rel_dir.eq_ignore_ascii_case(rel_dir))
        {
            existing.models = models;
            existing.images = images;
            existing.other_files = other_files;
            existing.archive_files = archive_files;
        } else {
            rs.dirs.push(ScannedDirEntry {
                rel_dir: rel_dir.to_string(),
                images,
                models,
                other_files,
                archive_files,
            });
            rs.dirs.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));
        }

        let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
        rs.index_ver = TIDX_CURRENT_VERSION;
        bump_sync_beacon(&rs.hub_dir, "fs");
        rs.last_beacon_rev = read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
    }

    // ======================= BIDIRECTIONAL FOLDER & NAS OPERATIONS =======================

    pub fn force_full_reindex(self: &Arc<Self>, app: Option<AppHandle>) -> LibraryOverview {
        let roots = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .roots
            .clone();
        if app.is_some() {
            self.spawn_parallel_crawl(roots, false, app);
        } else {
            self.run_parallel_crawl_sync(roots, false, None);
        }
        self.current_overview()
    }

    pub fn add_watched_roots(
        self: &Arc<Self>,
        paths: Vec<String>,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, Option<String>), String> {
        let mut focus_folder_id: Option<String> = None;
        let mut newly_added_uncached: Vec<String> = Vec::new();
        let mut newly_added_cached: Vec<String> = Vec::new();

        // Expand any `.tnstl-nas` config files included in `paths`!
        let mut expanded_paths: Vec<String> = Vec::new();
        for raw in paths {
            let trimmed = raw.trim().trim_matches('"').to_string();
            if trimmed.to_ascii_lowercase().ends_with(".tnstl-nas") {
                if let Ok(bytes) = fs::read(&trimmed) {
                    if let Ok(cfg) = serde_json::from_slice::<NasConfigFile>(&bytes) {
                        expanded_paths.extend(cfg.roots);
                        continue;
                    }
                }
            }
            expanded_paths.push(trimmed);
        }

        let mut subdirs_to_refresh: Vec<(String, String)> = Vec::new();

        {
            let mut cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());

            for raw in expanded_paths {
                let p = canonical_clean(Path::new(&raw));
                let dir = if p.is_file() {
                    p.parent().map(Path::to_path_buf).unwrap_or(p)
                } else {
                    p
                };
                if !dir.is_dir() {
                    return Err(format!("Le dossier « {} » est introuvable ou inaccessible.", raw));
                }
                let dir_str = clean_win_path(&dir);
                let dir_key = norm_key(&dir_str);

                if focus_folder_id.is_none() {
                    focus_folder_id = Some(make_folder_id(&dir_str));
                }

                let parent_root_opt = cfg.roots.iter().find(|existing| {
                    let ek = norm_key(existing);
                    dir_key == ek || dir_key.starts_with(&format!("{}\\", ek))
                }).cloned();

                if let Some(parent_root) = parent_root_opt {
                    let pk = norm_key(&parent_root);
                    if dir_key != pk && rs_map.contains_key(&pk) {
                        // Already inside an active root: refresh just this dropped subdirectory in ~5ms!
                        let rel = dir_str[parent_root.len()..]
                            .trim_matches('\\')
                            .replace('\\', "/");
                        subdirs_to_refresh.push((parent_root, rel));
                        continue;
                    }
                } else {
                    let prefix = format!("{}\\", dir_key);
                    cfg.roots.retain(|existing| {
                        let k = norm_key(existing);
                        if k.starts_with(&prefix) {
                            rs_map.remove(&k);
                            false
                        } else {
                            true
                        }
                    });
                    cfg.roots.push(dir_str.clone());
                }

                if !rs_map.contains_key(&dir_key) {
                    let hub_dir = dir.join(".tnstl");
                    let ws = register_machine_presence(&hub_dir);
                    let rev = read_sync_beacon(&hub_dir).map(|b| b.rev).unwrap_or(0);

                    if let Some((saved_ms, idx_ver, cached_dirs)) =
                        load_shared_binary_index(&hub_dir)
                    {
                        rs_map.insert(
                            dir_key,
                            RootRuntimeState {
                                root_path: dir_str.clone(),
                                hub_dir,
                                dirs: cached_dirs,
                                index_ver: idx_ver,
                                workspace: ws,
                                last_beacon_rev: rev,
                                last_sync_ms: saved_ms,
                                index_dirty: false,
                            },
                        );
                        newly_added_cached.push(dir_str);
                    } else {
                        // Instant 30ms depth-1 top-level mount!
                        let top_dirs = quick_top_level_scan(&dir);
                        rs_map.insert(
                            dir_key,
                            RootRuntimeState {
                                root_path: dir_str.clone(),
                                hub_dir,
                                dirs: top_dirs,
                                index_ver: TIDX_CURRENT_VERSION,
                                workspace: ws,
                                last_beacon_rev: rev,
                                last_sync_ms: now_ms(),
                                index_dirty: false,
                            },
                        );
                        newly_added_uncached.push(dir_str);
                    }
                }
            }
        }

        for (p_root, rel_d) in subdirs_to_refresh {
            self.refresh_single_directory_in_root(&p_root, &rel_d);
        }

        self.save_local_cfg();
        self.sync_watcher_roots();
        self.rebuild_catalog_from_roots();

        if !newly_added_uncached.is_empty() {
            if app.is_some() {
                self.spawn_parallel_crawl(newly_added_uncached, false, app);
            } else {
                self.run_parallel_crawl_sync(newly_added_uncached, false, None);
            }
        } else if !newly_added_cached.is_empty() && app.is_some() {
            self.spawn_parallel_crawl(newly_added_cached, true, app);
        }

        Ok((self.current_overview(), focus_folder_id))
    }

    pub fn export_nas_config(&self, target_file: &Path) -> Result<String, String> {
        let roots = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .roots
            .clone();
        if roots.is_empty() {
            return Err("Aucun dossier synchronisé à exporter.".to_string());
        }
        let payload = NasConfigFile {
            app: "TNSTL".to_string(),
            version: 2,
            exported_by: get_machine_name(),
            exported_ms: now_ms(),
            roots,
        };
        let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
        fs::write(target_file, bytes)
            .map_err(|e| format!("Écriture du fichier .tnstl-nas impossible: {}", e))?;
        Ok(clean_win_path(target_file))
    }

    pub fn remove_watched_root(
        self: &Arc<Self>,
        folder_id: &str,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let (folder_path, is_root) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(folder_id)
                .ok_or_else(|| "Dossier racine introuvable".to_string())?;
            (rec.path.clone(), rec.is_root)
        };

        if !is_root {
            return Err("Seul un dossier racine peut être retiré de la surveillance.".to_string());
        }

        let k = norm_key(&folder_path);
        {
            let mut cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
            cfg.roots.retain(|r| norm_key(r) != k);
        }
        self.roots_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&k);

        self.save_local_cfg();
        self.sync_watcher_roots();
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    pub fn create_subfolder(
        self: &Arc<Self>,
        parent_folder_id: &str,
        name: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, String), String> {
        let trimmed = sanitize_fs_name(name)?;
        let (parent_path, root_path, parent_rel) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(parent_folder_id)
                .ok_or_else(|| "Dossier parent introuvable".to_string())?;
            (rec.path.clone(), rec.root_path.clone(), rec.rel_dir.clone())
        };

        let new_dir = Path::new(&parent_path).join(&trimmed);
        if new_dir.exists() {
            return Err(format!("Le dossier « {} » existe déjà sur le disque.", trimmed));
        }

        self.suppress_watcher(900);
        fs::create_dir_all(&new_dir)
            .map_err(|e| format!("Création du dossier impossible: {}", e))?;

        let new_rel = if parent_rel.is_empty() {
            trimmed
        } else {
            format!("{}/{}", parent_rel, trimmed)
        };
        self.refresh_single_directory_in_root(&root_path, &new_rel);
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);

        let new_id = make_folder_id(&clean_win_path(&new_dir));
        Ok((self.current_overview(), new_id))
    }

    pub fn rename_folder(
        self: &Arc<Self>,
        folder_id: &str,
        new_name: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, String), String> {
        let trimmed = sanitize_fs_name(new_name)?;
        let (old_path_str, root_path, old_rel, is_root) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(folder_id)
                .ok_or_else(|| "Dossier introuvable".to_string())?;
            (
                rec.path.clone(),
                rec.root_path.clone(),
                rec.rel_dir.clone(),
                rec.is_root,
            )
        };

        let old_path = Path::new(&old_path_str);
        let parent = old_path
            .parent()
            .ok_or_else(|| "Impossible de renommer la racine d'un lecteur.".to_string())?;
        let new_path = parent.join(&trimmed);
        let new_path_str = clean_win_path(&new_path);

        if norm_key(&old_path_str) != norm_key(&new_path_str) && new_path.exists() {
            return Err(format!("Un dossier « {} » existe déjà à cet emplacement.", trimmed));
        }

        self.suppress_watcher(1200);
        fs::rename(old_path, &new_path)
            .map_err(|e| format!("Renommage impossible sur le disque/NAS: {}", e))?;

        let new_id = make_folder_id(&new_path_str);

        if is_root {
            let old_k = norm_key(&old_path_str);
            {
                let mut cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
                for r in &mut cfg.roots {
                    if norm_key(r) == old_k {
                        *r = new_path_str.clone();
                    }
                }
            }
            {
                let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(mut st) = rs_map.remove(&old_k) {
                    st.root_path = new_path_str.clone();
                    st.hub_dir = PathBuf::from(&new_path_str).join(".tnstl");
                    rs_map.insert(norm_key(&new_path_str), st);
                }
            }
            self.save_local_cfg();
            self.sync_watcher_roots();
        } else {
            let new_rel = match old_rel.rfind('/') {
                Some(pos) => format!("{}/{}", &old_rel[..pos], trimmed),
                None => trimmed,
            };
            self.migrate_rel_prefix_in_root(&root_path, &old_rel, &new_rel);
        }

        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok((self.current_overview(), new_id))
    }

    /// Migrates all `ScannedDirEntry` paths AND shared `workspace.json` metadata under `old_rel` -> `new_rel` in O(N) RAM (< 3 ms)!
    fn migrate_rel_prefix_in_root(&self, root_path: &str, old_rel: &str, new_rel: &str) {
        let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rs) = rs_map.get_mut(&norm_key(root_path)) else {
            return;
        };

        let old_low = norm_rel_key(old_rel);
        let old_prefix = format!("{}/", old_low);
        let new_low = norm_rel_key(new_rel);

        for d in &mut rs.dirs {
            let dl = norm_rel_key(&d.rel_dir);
            if dl == old_low {
                d.rel_dir = new_rel.to_string();
            } else if dl.starts_with(&old_prefix) {
                let suffix = &d.rel_dir[old_rel.len()..];
                d.rel_dir = format!("{}{}", new_rel, suffix);
            }
        }
        rs.dirs.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));

        // Migrate shared item metadata & folder colors in `workspace.json` so all PCs keep tags/favorites!
        let now = now_ms();
        let mut migrated_items = Vec::new();
        for (k, v) in &rs.workspace.items {
            if let Some(rest) = k.strip_prefix(&old_prefix) {
                let mut nv = v.clone();
                nv.updated_ms = now;
                migrated_items.push((k.clone(), format!("{}/{}", new_low, rest), nv));
            }
        }
        for (old_k, new_k, nv) in migrated_items {
            rs.workspace.items.remove(&old_k);
            rs.workspace.items.insert(new_k, nv);
        }

        let mut migrated_cols = Vec::new();
        for (k, v) in &rs.workspace.folder_colors {
            if *k == old_low {
                let mut nv = v.clone();
                nv.updated_ms = now;
                migrated_cols.push((k.clone(), new_low.clone(), nv));
            } else if let Some(rest) = k.strip_prefix(&old_prefix) {
                let mut nv = v.clone();
                nv.updated_ms = now;
                migrated_cols.push((k.clone(), format!("{}/{}", new_low, rest), nv));
            }
        }
        for (old_k, new_k, nv) in migrated_cols {
            rs.workspace.folder_colors.remove(&old_k);
            rs.workspace.folder_colors.insert(new_k, nv);
        }

        let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
        rs.workspace = merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "fs");
        rs.last_beacon_rev = read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
    }

    pub fn move_folder(
        self: &Arc<Self>,
        folder_id: &str,
        target_parent_id: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, String), String> {
        if folder_id == target_parent_id {
            return Err("Impossible de déplacer un dossier dans lui-même.".to_string());
        }

        let (src_str, src_root, src_rel, is_root, dst_parent_str, dst_root, dst_parent_rel) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let src = cat
                .folder_map
                .get(folder_id)
                .ok_or_else(|| "Dossier source introuvable".to_string())?;
            let dst = cat
                .folder_map
                .get(target_parent_id)
                .ok_or_else(|| "Dossier cible introuvable".to_string())?;
            (
                src.path.clone(),
                src.root_path.clone(),
                src.rel_dir.clone(),
                src.is_root,
                dst.path.clone(),
                dst.root_path.clone(),
                dst.rel_dir.clone(),
            )
        };

        if is_root {
            return Err(
                "Un dossier racine synchronisé ne peut pas être déplacé comme sous-dossier."
                    .to_string(),
            );
        }

        let src_key = norm_key(&src_str);
        let dst_parent_key = norm_key(&dst_parent_str);
        if dst_parent_key == src_key || dst_parent_key.starts_with(&format!("{}\\", src_key)) {
            return Err(
                "Impossible de déplacer un dossier dans l'un de ses propres sous-dossiers."
                    .to_string(),
            );
        }

        let src_path = Path::new(&src_str);
        let folder_name = src_path
            .file_name()
            .ok_or_else(|| "Nom de dossier invalide".to_string())?;
        let fname_str = folder_name.to_string_lossy().to_string();
        let dst_path = Path::new(&dst_parent_str).join(folder_name);
        let dst_str = clean_win_path(&dst_path);

        if norm_key(&dst_str) == src_key {
            return Ok((self.current_overview(), folder_id.to_string()));
        }
        if dst_path.exists() {
            return Err(format!(
                "Un dossier « {} » existe déjà dans le dossier cible.",
                fname_str
            ));
        }

        self.suppress_watcher(1500);
        move_dir_cross_volume(src_path, &dst_path)?;

        let new_rel = if dst_parent_rel.is_empty() {
            fname_str
        } else {
            format!("{}/{}", dst_parent_rel, fname_str)
        };

        if norm_key(&src_root) == norm_key(&dst_root) {
            self.migrate_rel_prefix_in_root(&src_root, &src_rel, &new_rel);
        } else {
            self.run_parallel_crawl_sync(vec![src_root, dst_root], false, app.clone());
        }

        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok((self.current_overview(), make_folder_id(&dst_str)))
    }

    pub fn set_folder_color(
        self: &Arc<Self>,
        folder_id: &str,
        color: &str,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let (root_path, rel_dir) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(folder_id)
                .ok_or_else(|| "Dossier introuvable".to_string())?;
            (rec.root_path.clone(), rec.rel_dir.clone())
        };

        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rs) = rs_map.get_mut(&norm_key(&root_path)) {
                rs.workspace.folder_colors.insert(
                    norm_rel_key(&rel_dir),
                    SharedFolderColor {
                        color: color.to_string(),
                        updated_ms: now_ms(),
                    },
                );
                rs.workspace =
                    merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "meta");
                rs.last_beacon_rev =
                    read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
            }
        }

        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    pub fn delete_folder_to_trash(
        self: &Arc<Self>,
        folder_id: &str,
        allow_permanent: bool,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let (ov, _) =
            self.delete_folders_batch(vec![folder_id.to_string()], allow_permanent, app)?;
        Ok(ov)
    }

    pub fn delete_folders_batch(
        self: &Arc<Self>,
        folder_ids: Vec<String>,
        allow_permanent: bool,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, usize), String> {
        if folder_ids.is_empty() {
            return Ok((self.current_overview(), 0));
        }

        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut raw_targets: Vec<(String, String, String)> = Vec::new();
        let mut skipped_roots = 0usize;

        {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            for fid in folder_ids {
                if !seen_ids.insert(fid.clone()) {
                    continue;
                }
                if let Some(rec) = cat.folder_map.get(&fid) {
                    if rec.is_root {
                        skipped_roots += 1;
                        continue;
                    }
                    raw_targets.push((rec.path.clone(), rec.root_path.clone(), rec.rel_dir.clone()));
                }
            }
        }

        if raw_targets.is_empty() {
            if skipped_roots > 0 {
                return Err(
                    "Utilisez « Retirer de la surveillance » pour un dossier racine.".to_string(),
                );
            }
            return Err("Aucun sous-dossier valide sélectionné.".to_string());
        }

        let requested_count = raw_targets.len();

        // Sort shortest paths first and deduplicate descendants whose ancestor is already in the batch
        raw_targets.sort_by_key(|(p, _, _)| norm_key(p).len());
        let mut top_targets: Vec<(String, String, String)> = Vec::new();
        for (p, r, rel) in raw_targets {
            let pk = norm_key(&p);
            let covered_by_ancestor = top_targets.iter().any(|(anc_p, _, _)| {
                let ak = norm_key(anc_p);
                pk == ak || pk.starts_with(&format!("{}\\", ak))
            });
            if !covered_by_ancestor {
                top_targets.push((p, r, rel));
            }
        }

        self.suppress_watcher(2200);

        let existing_paths: Vec<PathBuf> = top_targets
            .iter()
            .map(|(p, _, _)| PathBuf::from(p))
            .filter(|pb| pb.exists())
            .collect();

        delete_paths_safe(&existing_paths, true, allow_permanent)?;

        // Prune deleted directory prefixes from `rs.dirs` and `rs.workspace` in one batch per root!
        let mut by_root: HashMap<String, Vec<String>> = HashMap::new();
        for (_, root_p, rel_d) in &top_targets {
            by_root
                .entry(norm_key(root_p))
                .or_default()
                .push(norm_rel_key(rel_d));
        }

        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            for (rkey, rels_low) in by_root {
                let Some(rs) = rs_map.get_mut(&rkey) else {
                    continue;
                };
                let prefixes: Vec<(String, String)> = rels_low
                    .into_iter()
                    .map(|rl| {
                        let pref = format!("{}/", rl);
                        (rl, pref)
                    })
                    .collect();

                rs.dirs.retain(|d| {
                    let dl = norm_rel_key(&d.rel_dir);
                    !prefixes
                        .iter()
                        .any(|(exact, pref)| dl == *exact || dl.starts_with(pref))
                });

                let before_cols = rs.workspace.folder_colors.len();
                rs.workspace.folder_colors.retain(|k, _| {
                    !prefixes
                        .iter()
                        .any(|(exact, pref)| *k == *exact || k.starts_with(pref))
                });
                let before_items = rs.workspace.items.len();
                rs.workspace
                    .items
                    .retain(|k, _| !prefixes.iter().any(|(_, pref)| k.starts_with(pref)));

                let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
                rs.index_ver = TIDX_CURRENT_VERSION;
                if rs.workspace.folder_colors.len() != before_cols
                    || rs.workspace.items.len() != before_items
                {
                    rs.workspace =
                        merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "fs");
                } else {
                    bump_sync_beacon(&rs.hub_dir, "fs");
                }
                rs.last_beacon_rev = read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
            }
        }

        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok((self.current_overview(), requested_count))
    }

    pub fn import_paths_into_folder(
        self: &Arc<Self>,
        source_paths: Vec<String>,
        target_folder_id: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, usize), String> {
        let (target_dir_str, root_path, target_rel) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(target_folder_id)
                .ok_or_else(|| "Dossier cible introuvable".to_string())?;
            (rec.path.clone(), rec.root_path.clone(), rec.rel_dir.clone())
        };

        let target_dir = Path::new(&target_dir_str);
        if !target_dir.is_dir() {
            return Err("Le dossier cible n'existe plus sur le disque.".to_string());
        }

        self.suppress_watcher(2000);
        let mut copied_count = 0usize;
        let mut imported_subdirs = false;

        for raw in source_paths {
            let src = canonical_clean(Path::new(&raw));
            if !src.exists() {
                continue;
            }
            if src.is_dir() {
                let Some(dir_name) = src.file_name() else {
                    continue;
                };
                let dst_root = unique_dest_dir(target_dir, &dir_name.to_string_lossy());
                if norm_key(&clean_win_path(&dst_root))
                    .starts_with(&format!("{}\\", norm_key(&clean_win_path(&src))))
                {
                    continue;
                }
                copied_count += copy_model_tree_recursive(&src, &dst_root)?;
                imported_subdirs = true;
            } else if src.is_file() {
                let ext = src
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if is_supported_any_ext(&ext) {
                    if let Some(fname) = src.file_name() {
                        let dst_file = unique_dest_file(target_dir, &fname.to_string_lossy());
                        if fs::copy(&src, &dst_file).is_ok() {
                            copied_count += 1;
                        }
                        if is_model_ext(&ext) {
                            if let (Some(parent), Some(stem)) = (src.parent(), src.file_stem()) {
                                for img_ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
                                    let companion = parent
                                        .join(format!("{}.{}", stem.to_string_lossy(), img_ext));
                                    if companion.is_file() {
                                        if let Some(dst_stem) = dst_file.file_stem() {
                                            let dst_comp = target_dir.join(format!(
                                                "{}.{}",
                                                dst_stem.to_string_lossy(),
                                                img_ext
                                            ));
                                            if !dst_comp.exists() {
                                                let _ = fs::copy(&companion, &dst_comp);
                                            }
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if imported_subdirs {
            // Crawl just the imported subtree and merge into `rs.dirs`!
            let target_pb = PathBuf::from(&target_dir_str);
            let sub_crawled = parallel_crawl_root(&target_pb, |_, _| {});
            {
                let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(rs) = rs_map.get_mut(&norm_key(&root_path)) {
                    let prefix_low = if target_rel.is_empty() {
                        String::new()
                    } else {
                        format!("{}/", target_rel.to_lowercase())
                    };
                    rs.dirs.retain(|d| {
                        if target_rel.is_empty() {
                            false
                        } else {
                            let dl = d.rel_dir.to_lowercase();
                            dl != target_rel.to_lowercase() && !dl.starts_with(&prefix_low)
                        }
                    });
                    for mut sd in sub_crawled {
                        sd.rel_dir = if target_rel.is_empty() {
                            sd.rel_dir
                        } else if sd.rel_dir.is_empty() {
                            target_rel.clone()
                        } else {
                            format!("{}/{}", target_rel, sd.rel_dir)
                        };
                        rs.dirs.push(sd);
                    }
                    rs.dirs.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));
                    let _ = save_shared_binary_index(&rs.hub_dir, &rs.dirs);
                    bump_sync_beacon(&rs.hub_dir, "fs");
                    rs.last_beacon_rev =
                        read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
                }
            }
        } else {
            self.refresh_single_directory_in_root(&root_path, &target_rel);
        }

        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok((self.current_overview(), copied_count))
    }

    pub fn rename_item(
        self: &Arc<Self>,
        item_id: &str,
        new_stem: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, String), String> {
        let clean_stem = sanitize_fs_name(new_stem)?;
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Modèle introuvable".to_string())?;

        let final_stem = clean_stem
            .strip_suffix(&format!(".{}", item.ext))
            .or_else(|| clean_stem.strip_suffix(&format!(".{}", item.ext.to_ascii_uppercase())))
            .unwrap_or(&clean_stem)
            .trim();
        if final_stem.is_empty() {
            return Err("Nom de fichier vide.".to_string());
        }

        let old_path = Path::new(&item.path);
        let parent = old_path
            .parent()
            .ok_or_else(|| "Dossier parent introuvable".to_string())?;
        let new_file_name = format!("{}.{}", final_stem, item.ext);
        let new_path = parent.join(&new_file_name);
        let new_path_str = clean_win_path(&new_path);

        if norm_key(&item.path) == norm_key(&new_path_str) {
            return Ok((self.current_overview(), item.id));
        }
        if new_path.exists() {
            return Err(format!(
                "Un fichier « {} » existe déjà dans ce dossier.",
                new_file_name
            ));
        }

        self.suppress_watcher(1000);
        fs::rename(old_path, &new_path)
            .map_err(|e| format!("Renommage du fichier impossible: {}", e))?;

        if item.family != "image" {
            for img_ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
                let old_side = parent.join(format!("{}.{}", item.name, img_ext));
                if old_side.is_file() {
                    let new_side = parent.join(format!("{}.{}", final_stem, img_ext));
                    if !new_side.exists() {
                        let _ = fs::rename(&old_side, &new_side);
                    }
                }
            }
        }

        let rel_dir = match item.rel_key.rfind('/') {
            Some(pos) => &item.rel_key[..pos],
            None => "",
        };
        let new_rel_key = if rel_dir.is_empty() {
            new_file_name.clone()
        } else {
            format!("{}/{}", rel_dir, new_file_name)
        };

        // Migrate shared NAS metadata (`favorite`, `tags`, `notes`) from old_rel -> new_rel!
        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rs) = rs_map.get_mut(&norm_key(&item.root_path)) {
                let old_k = norm_rel_key(&item.rel_key);
                if let Some(mut meta) = rs.workspace.items.remove(&old_k) {
                    meta.updated_ms = now_ms();
                    rs.workspace
                        .items
                        .insert(norm_rel_key(&new_rel_key), meta);
                    rs.workspace =
                        merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "meta");
                }
            }
        }

        self.refresh_single_directory_in_root(&item.root_path, rel_dir);
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);

        Ok((self.current_overview(), make_item_id(&new_path_str)))
    }

    pub fn move_items_to_folder(
        self: &Arc<Self>,
        item_ids: Vec<String>,
        target_folder_id: &str,
        app: Option<AppHandle>,
    ) -> Result<(LibraryOverview, usize), String> {
        let (target_dir_str, dst_root, dst_rel_dir) = {
            let cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            let rec = cat
                .folder_map
                .get(target_folder_id)
                .ok_or_else(|| "Dossier cible introuvable".to_string())?;
            (rec.path.clone(), rec.root_path.clone(), rec.rel_dir.clone())
        };

        let target_dir = Path::new(&target_dir_str);
        if !target_dir.is_dir() {
            return Err("Le dossier cible n'existe pas sur le disque.".to_string());
        }

        self.suppress_watcher(1500);
        let mut moved = 0usize;
        let mut touched_dirs: HashSet<(String, String)> = HashSet::new();
        touched_dirs.insert((dst_root.clone(), dst_rel_dir.clone()));

        let mut meta_migrations: Vec<(String, String, String, String)> = Vec::new();

        for id in item_ids {
            let Some(item) = self.get_item(&id) else {
                continue;
            };
            if item.folder_id == target_folder_id {
                continue;
            }
            let src_path = Path::new(&item.path);
            if !src_path.is_file() {
                continue;
            }
            let dst_path = unique_dest_file(target_dir, &item.file_name);
            let dst_fname = dst_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&item.file_name)
                .to_string();

            if move_file_cross_volume(src_path, &dst_path).is_ok() {
                moved += 1;
                if item.family != "image" {
                    if let (Some(src_parent), Some(dst_stem)) =
                        (src_path.parent(), dst_path.file_stem())
                    {
                        for img_ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
                            let old_side = src_parent.join(format!("{}.{}", item.name, img_ext));
                            if old_side.is_file() {
                                let new_side = target_dir
                                    .join(format!("{}.{}", dst_stem.to_string_lossy(), img_ext));
                                let _ = move_file_cross_volume(&old_side, &new_side);
                            }
                        }
                    }
                }
                let src_rel_dir = match item.rel_key.rfind('/') {
                    Some(pos) => item.rel_key[..pos].to_string(),
                    None => String::new(),
                };
                touched_dirs.insert((item.root_path.clone(), src_rel_dir));

                let new_rel_key = if dst_rel_dir.is_empty() {
                    dst_fname
                } else {
                    format!("{}/{}", dst_rel_dir, dst_fname)
                };
                meta_migrations.push((
                    item.root_path.clone(),
                    norm_rel_key(&item.rel_key),
                    dst_root.clone(),
                    norm_rel_key(&new_rel_key),
                ));
            }
        }

        // Migrate shared metadata across directories / roots
        if !meta_migrations.is_empty() {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            let mut dirty_roots = HashSet::new();
            let now = now_ms();
            for (s_root, old_k, d_root, new_k) in meta_migrations {
                let extracted = rs_map
                    .get_mut(&norm_key(&s_root))
                    .and_then(|rs| rs.workspace.items.remove(&old_k));
                if let Some(mut meta) = extracted {
                    meta.updated_ms = now;
                    dirty_roots.insert(norm_key(&s_root));
                    if let Some(drs) = rs_map.get_mut(&norm_key(&d_root)) {
                        drs.workspace.items.insert(new_k, meta);
                        dirty_roots.insert(norm_key(&d_root));
                    }
                }
            }
            for rk in dirty_roots {
                if let Some(rs) = rs_map.get_mut(&rk) {
                    rs.workspace =
                        merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "meta");
                }
            }
        }

        for (rpath, rdir) in touched_dirs {
            self.refresh_single_directory_in_root(&rpath, &rdir);
        }
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok((self.current_overview(), moved))
    }

    pub fn delete_items_to_trash(
        self: &Arc<Self>,
        item_ids: Vec<String>,
        allow_permanent: bool,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let mut to_delete: Vec<PathBuf> = Vec::new();
        let mut touched_dirs: HashSet<(String, String)> = HashSet::new();

        for id in item_ids {
            if let Some(item) = self.get_item(&id) {
                let p = PathBuf::from(&item.path);
                if p.is_file() {
                    if item.family != "image" {
                        if let Some(parent) = p.parent() {
                            for img_ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
                                let side = parent.join(format!("{}.{}", item.name, img_ext));
                                if side.is_file() {
                                    to_delete.push(side);
                                }
                            }
                        }
                    }
                    to_delete.push(p);
                    let rel_dir = match item.rel_key.rfind('/') {
                        Some(pos) => item.rel_key[..pos].to_string(),
                        None => String::new(),
                    };
                    touched_dirs.insert((item.root_path, rel_dir));
                }
            }
        }

        if !to_delete.is_empty() {
            self.suppress_watcher(1200);
            delete_files_safe(&to_delete, allow_permanent)?;
        }

        for (rpath, rdir) in touched_dirs {
            self.refresh_single_directory_in_root(&rpath, &rdir);
        }
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    pub fn set_custom_poster_bytes(
        self: &Arc<Self>,
        item_id: &str,
        png_bytes: &[u8],
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Modèle introuvable".to_string())?;
        if item.family == "image" {
            return Err("Ce fichier est déjà une image autonome.".to_string());
        }
        let model_path = Path::new(&item.path);
        let parent = model_path
            .parent()
            .ok_or_else(|| "Dossier du fichier introuvable".to_string())?;

        self.suppress_watcher(1000);
        for other_ext in ["jpg", "jpeg", "webp", "bmp"] {
            let old = parent.join(format!("{}.{}", item.name, other_ext));
            if old.is_file() {
                let _ = delete_files_safe(&[old], true);
            }
        }

        let poster_path = parent.join(format!("{}.png", item.name));
        fs::write(&poster_path, png_bytes)
            .map_err(|e| format!("Écriture de l'affiche PNG impossible: {}", e))?;

        let rel_dir = match item.rel_key.rfind('/') {
            Some(pos) => &item.rel_key[..pos],
            None => "",
        };
        self.refresh_single_directory_in_root(&item.root_path, rel_dir);
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    pub fn set_custom_poster_from_file(
        self: &Arc<Self>,
        item_id: &str,
        image_path: &str,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let src = Path::new(image_path);
        if !src.is_file() {
            return Err("Fichier image introuvable.".to_string());
        }
        let img = image::open(src).map_err(|e| format!("Image non valide: {}", e))?;
        let resized = if img.width() > 720 || img.height() > 720 {
            img.thumbnail(720, 720)
        } else {
            img
        };
        let mut png_bytes = Vec::new();
        resized
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .map_err(|e| format!("Conversion PNG impossible: {}", e))?;

        self.set_custom_poster_bytes(item_id, &png_bytes, app)
    }

    pub fn clear_custom_poster(
        self: &Arc<Self>,
        item_id: &str,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let item = self
            .get_item(item_id)
            .ok_or_else(|| "Modèle introuvable".to_string())?;
        if item.family == "image" {
            return Ok(self.current_overview());
        }
        if let Some(parent) = Path::new(&item.path).parent() {
            self.suppress_watcher(1000);
            let mut to_del = Vec::new();
            for ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
                let side = parent.join(format!("{}.{}", item.name, ext));
                if side.is_file() {
                    to_del.push(side);
                }
            }
            if !to_del.is_empty() {
                let _ = delete_files_safe(&to_del, true);
            }
        }
        let rel_dir = match item.rel_key.rfind('/') {
            Some(pos) => &item.rel_key[..pos],
            None => "",
        };
        self.refresh_single_directory_in_root(&item.root_path, rel_dir);
        self.rebuild_catalog_from_roots();
        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    /// Updates favorites, tags, and notes in BOTH in-memory catalog (< 0.5 ms) AND shared `<Root>/.tnstl/workspace.json`!
    pub fn update_item_metadata(
        self: &Arc<Self>,
        item_ids: Vec<String>,
        favorite: Option<bool>,
        tags: Option<Vec<String>>,
        add_tag: Option<String>,
        remove_tag: Option<String>,
        notes: Option<String>,
        app: Option<AppHandle>,
    ) -> Result<LibraryOverview, String> {
        let now = now_ms();
        let mut dirty_roots: HashMap<String, Vec<(String, SharedItemMeta)>> = HashMap::new();

        {
            let mut cat = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
            for id in &item_ids {
                let Some(&idx) = cat.item_idx_by_id.get(id) else {
                    continue;
                };
                let it = &mut cat.items[idx];

                let old_fav = it.favorite;
                let old_untagged = it.tags.is_empty();

                if let Some(fav) = favorite {
                    it.favorite = fav;
                }
                if let Some(ref new_tags) = tags {
                    let mut clean: Vec<String> = new_tags
                        .iter()
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                    clean.sort_by_key(|a| a.to_lowercase());
                    clean.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
                    it.tags = clean;
                }
                if let Some(ref at) = add_tag {
                    let t = at.trim();
                    if !t.is_empty() && !it.tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                        it.tags.push(t.to_string());
                        it.tags.sort_by_key(|a| a.to_lowercase());
                    }
                }
                if let Some(ref rt) = remove_tag {
                    it.tags.retain(|x| !x.eq_ignore_ascii_case(rt.trim()));
                }
                if let Some(ref n) = notes {
                    it.notes = n.clone();
                }

                it.search_lower = format!(
                    "{} {} {} {}",
                    it.name.to_lowercase(),
                    it.folder_rel.to_lowercase(),
                    it.tags.join(" ").to_lowercase(),
                    it.notes.to_lowercase()
                );

                // Lazy 32KB fingerprint ONLY for items that actually carry user metadata!
                let content_fp = if it.favorite || !it.tags.is_empty() || !it.notes.is_empty() {
                    compute_lazy_fingerprint(Path::new(&it.path), it.size_bytes)
                } else {
                    None
                };

                let shared_meta = SharedItemMeta {
                    favorite: it.favorite,
                    tags: it.tags.clone(),
                    notes: it.notes.clone(),
                    size_bytes: it.size_bytes,
                    content_fp,
                    updated_ms: now,
                };

                dirty_roots
                    .entry(norm_key(&it.root_path))
                    .or_default()
                    .push((norm_rel_key(&it.rel_key), shared_meta));

                let new_fav = it.favorite;
                let new_untagged = it.tags.is_empty();

                if !old_fav && new_fav {
                    cat.fav_count += 1;
                } else if old_fav && !new_fav {
                    cat.fav_count = cat.fav_count.saturating_sub(1);
                }
                if !old_untagged && new_untagged {
                    cat.untagged_count += 1;
                } else if old_untagged && !new_untagged {
                    cat.untagged_count = cat.untagged_count.saturating_sub(1);
                }
            }

            // Recompute global tag cloud
            let mut tset = BTreeSet::new();
            for it in &cat.items {
                for t in &it.tags {
                    tset.insert(t.clone());
                }
            }
            cat.all_tags = tset.into_iter().collect();
            cat.revision = self.bump_revision();
        }

        // Persist atomically to `<Root>/.tnstl/workspace.json` so all PCs see the updated tags/favorites!
        {
            let mut rs_map = self.roots_state.lock().unwrap_or_else(|e| e.into_inner());
            for (rkey, updates) in dirty_roots {
                if let Some(rs) = rs_map.get_mut(&rkey) {
                    for (rel_k, meta) in updates {
                        rs.workspace.items.insert(rel_k, meta);
                    }
                    rs.workspace =
                        merge_and_save_shared_workspace(&rs.hub_dir, &rs.workspace, "meta");
                    rs.last_beacon_rev =
                        read_sync_beacon(&rs.hub_dir).map(|b| b.rev).unwrap_or(0);
                }
            }
        }

        self.emit_overview(&app);
        Ok(self.current_overview())
    }

    // ======================= EXTERNAL APPLICATIONS ("Ouvrir...") =======================

    pub fn save_external_apps(
        &self,
        mut apps: Vec<ExternalAppConfig>,
        app: Option<AppHandle>,
    ) -> LibraryOverview {
        for entry in &mut apps {
            entry.name = entry.name.trim().to_string();
            entry.target = entry.target.trim().trim_matches('"').to_string();
            entry.detected = check_app_detected(entry);
        }
        {
            let mut cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
            cfg.external_apps = apps;
        }
        self.save_local_cfg();
        self.emit_overview(&app);
        self.current_overview()
    }

    pub fn redetect_external_apps(&self, app: Option<AppHandle>) -> LibraryOverview {
        let existing = self
            .local_cfg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .external_apps
            .clone();
        let synced = sync_and_discover_apps(existing, true);
        {
            let mut cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
            cfg.external_apps = synced;
        }
        self.save_local_cfg();
        self.emit_overview(&app);
        self.current_overview()
    }

    pub fn open_with_external_app(
        &self,
        app_id: &str,
        paths: Vec<String>,
    ) -> Result<String, String> {
        let app_cfg = {
            let cfg = self.local_cfg.lock().unwrap_or_else(|e| e.into_inner());
            cfg.external_apps
                .iter()
                .find(|a| a.id == app_id)
                .cloned()
                .ok_or_else(|| "Application externe non trouvée dans la configuration.".to_string())?
        };
        launch_external_app(&app_cfg, &paths)?;
        let msg = if paths.len() > 1 {
            format!("{} modèles ouverts dans « {} ».", paths.len(), app_cfg.name)
        } else {
            format!("Ouverture dans « {} ».", app_cfg.name)
        };
        Ok(msg)
    }
}

fn sanitize_fs_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return Err("Le nom ne peut pas être vide.".to_string());
    }
    let forbidden = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    if trimmed.chars().any(|c| forbidden.contains(&c) || c.is_control()) {
        return Err("Le nom contient des caractères non autorisés par Windows.".to_string());
    }
    Ok(trimmed.to_string())
}

/// Marqueur d'erreur reconnu par l'interface : un dossier réseau sans corbeille de NAS
/// (`#recycle`) ne peut être supprimé que définitivement. L'interface demande alors
/// confirmation puis relance avec `allow_permanent = true`.
pub const NEED_PERMANENT_DELETE: &str = "TNSTL_NEED_PERMANENT_DELETE";

fn need_permanent_err(count: usize) -> String {
    format!(
        "{}|{}|Ce dossier réseau n'a pas de corbeille (#recycle).",
        NEED_PERMANENT_DELETE, count
    )
}

/// Racine du partage réseau contenant `p` : `\\serveur\partage` pour un chemin UNC,
/// `Y:\` pour un lecteur réseau. `None` pour un chemin local.
fn network_share_root(p: &Path) -> Option<PathBuf> {
    let s = clean_win_path(p).replace('/', "\\");
    if let Some(rest) = s.strip_prefix(r"\\") {
        let mut parts = rest.split('\\').filter(|x| !x.is_empty());
        let server = parts.next()?;
        let share = parts.next()?;
        return Some(PathBuf::from(format!(r"\\{}\{}", server, share)));
    }
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        let root = format!(r"{}:\", &s[..1]);
        if is_remote_drive(&root) {
            return Some(PathBuf::from(root));
        }
    }
    None
}

#[cfg(windows)]
fn is_remote_drive(root: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOTE: u32 = 4;
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_REMOTE }
}

#[cfg(not(windows))]
fn is_remote_drive(_root: &str) -> bool {
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeleteRoute {
    /// Disque local : Corbeille Windows.
    WindowsTrash,
    /// Partage réseau avec `#recycle` : le NAS garde une copie de ce qu'on supprime.
    NasRecycle,
    /// Partage réseau sans `#recycle` : suppression définitive, après accord seulement.
    Permanent,
}

/// La Corbeille Windows ne fonctionne pas sur un partage réseau : Windows y supprime
/// définitivement tout en répondant « succès ». On ne l'utilise donc que pour les disques locaux.
fn route_existing_paths(paths: &[PathBuf]) -> Vec<(PathBuf, DeleteRoute)> {
    let mut recycle_cache: HashMap<PathBuf, bool> = HashMap::new();
    paths
        .iter()
        .filter(|p| p.exists())
        .map(|p| {
            let route = match network_share_root(p) {
                None => DeleteRoute::WindowsTrash,
                Some(root) => {
                    let has_recycle = *recycle_cache
                        .entry(root.clone())
                        .or_insert_with(|| root.join("#recycle").is_dir());
                    if has_recycle {
                        DeleteRoute::NasRecycle
                    } else {
                        DeleteRoute::Permanent
                    }
                }
            };
            (p.clone(), route)
        })
        .collect()
}

/// Supprime des fichiers (`dirs = false`) ou des dossiers (`dirs = true`) :
/// Corbeille Windows en local, suppression directe sur un NAS qui a `#recycle`,
/// et sur un NAS sans `#recycle` seulement si `allow_permanent` est vrai.
/// Sans accord, renvoie l'erreur `NEED_PERMANENT_DELETE` avant de toucher à quoi que ce soit.
fn delete_paths_safe(paths: &[PathBuf], dirs: bool, allow_permanent: bool) -> Result<(), String> {
    let routed = route_existing_paths(paths);
    let permanent = routed
        .iter()
        .filter(|(_, r)| *r == DeleteRoute::Permanent)
        .count();
    if permanent > 0 && !allow_permanent {
        return Err(need_permanent_err(permanent));
    }

    let local: Vec<PathBuf> = routed
        .iter()
        .filter(|(_, r)| *r == DeleteRoute::WindowsTrash)
        .map(|(p, _)| p.clone())
        .collect();
    if !local.is_empty() && trash::delete_all(&local).is_err() {
        for p in local.iter().filter(|p| p.exists()) {
            trash::delete(p).map_err(|e| {
                if dirs {
                    format!("Envoi du dossier à la Corbeille Windows impossible: {}", e)
                } else {
                    format!("Envoi à la Corbeille Windows impossible: {}", e)
                }
            })?;
        }
    }

    for (p, _) in routed
        .iter()
        .filter(|(p, r)| *r != DeleteRoute::WindowsTrash && p.exists())
    {
        if dirs {
            fs::remove_dir_all(p)
                .map_err(|e| format!("Suppression du dossier réseau impossible: {}", e))?;
        } else {
            fs::remove_file(p).map_err(|e| format!("Suppression réseau impossible: {}", e))?;
        }
    }
    Ok(())
}

fn delete_files_safe(paths: &[PathBuf], allow_permanent: bool) -> Result<(), String> {
    delete_paths_safe(paths, false, allow_permanent)
}

fn unique_dest_file(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(file_name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("modele");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    for i in 1..10000 {
        let name = if ext.is_empty() {
            format!("{} ({})", stem, i)
        } else {
            format!("{} ({}).{}", stem, i, ext)
        };
        let c = dir.join(name);
        if !c.exists() {
            return c;
        }
    }
    candidate
}

fn unique_dest_dir(parent: &Path, dir_name: &str) -> PathBuf {
    let candidate = parent.join(dir_name);
    if !candidate.exists() {
        return candidate;
    }
    for i in 1..10000 {
        let c = parent.join(format!("{} ({})", dir_name, i));
        if !c.exists() {
            return c;
        }
    }
    candidate
}

fn move_file_cross_volume(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst).map_err(|e| format!("Copie lors du déplacement impossible: {}", e))?;
    fs::remove_file(src).map_err(|e| format!("Nettoyage source impossible: {}", e))?;
    Ok(())
}

fn move_dir_cross_volume(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_full_dir_recursive(src, dst)?;
    fs::remove_dir_all(src).map_err(|e| format!("Nettoyage dossier source impossible: {}", e))?;
    Ok(())
}

fn copy_full_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_full_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn copy_model_tree_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| format!("Création dossier impossible: {}", e))?;
    let mut count = 0usize;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let fname = entry.file_name();
        let name_str = fname.to_string_lossy();
        if is_ignored_dir_name(&name_str) {
            continue;
        }
        let target = dst.join(&fname);
        if p.is_dir() {
            count += copy_model_tree_recursive(&p, &target)?;
        } else if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if is_supported_any_ext(&ext) {
                if fs::copy(&p, &target).is_ok() {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod permanent_delete_tests {
    use super::*;

    #[test]
    fn share_root_of_unc_paths() {
        assert_eq!(
            network_share_root(Path::new(r"\\NAS-VB\MakerDisk\STL\piece.stl")),
            Some(PathBuf::from(r"\\NAS-VB\MakerDisk"))
        );
        assert_eq!(
            network_share_root(Path::new(r"\\?\UNC\NAS-VB\MakerDisk\STL")),
            Some(PathBuf::from(r"\\NAS-VB\MakerDisk"))
        );
        assert_eq!(network_share_root(Path::new(r"\\NAS-VB")), None);
        assert_eq!(network_share_root(Path::new(r"C:\Modeles\piece.stl")), None);
    }

    /// Vérifie sur un vrai partage réseau que rien n'est supprimé définitivement sans accord :
    /// avec `#recycle` le NAS garde une copie, sans `#recycle` l'accord est exigé.
    /// Le test crée puis efface son propre dossier `tnstl_s05_test`.
    /// Lancement : définir `TNSTL_TEST_UNC_DIR=\\NAS\partage`, puis
    /// `cargo test --release permanent_delete -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn unc_delete_asks_before_permanent() {
        let Ok(root) = std::env::var("TNSTL_TEST_UNC_DIR") else {
            eprintln!("TNSTL_TEST_UNC_DIR non défini : test ignoré.");
            return;
        };
        let base = PathBuf::from(root).join("tnstl_s05_test");
        let share = network_share_root(&base).expect("TNSTL_TEST_UNC_DIR doit être un chemin réseau");
        let has_recycle = share.join("#recycle").is_dir();
        eprintln!("Partage {:?} : #recycle {}", share, if has_recycle { "présent" } else { "absent" });
        fs::create_dir_all(&base).unwrap();

        let file = base.join("piece.stl");
        fs::write(&file, b"solid t\nendsolid t\n").unwrap();
        let dir = base.join("sous_dossier");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.stl"), b"x").unwrap();

        if has_recycle {
            delete_files_safe(&[file.clone()], false).unwrap();
            delete_paths_safe(&[dir.clone()], true, false).unwrap();
            assert!(!file.exists() && !dir.exists());
            let rec = share.join("#recycle").join("tnstl_s05_test");
            assert!(rec.join("piece.stl").exists(), "copie absente du #recycle du NAS");
            eprintln!("Copies présentes dans {:?}", rec);
        } else {
            let err = delete_files_safe(&[file.clone()], false).unwrap_err();
            assert!(err.starts_with(NEED_PERMANENT_DELETE), "erreur inattendue: {}", err);
            let err = delete_paths_safe(&[dir.clone()], true, false).unwrap_err();
            assert!(err.starts_with(NEED_PERMANENT_DELETE), "erreur inattendue: {}", err);
            assert!(file.exists() && dir.exists(), "supprimé sans accord");
            delete_files_safe(&[file.clone()], true).unwrap();
            delete_paths_safe(&[dir.clone()], true, true).unwrap();
            assert!(!file.exists() && !dir.exists());
        }
        let _ = fs::remove_dir(&base);
    }
}
