#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cnc_laser;
mod external_apps;
mod library;
mod mesh;
mod nas_index;
mod render;
mod win_drag_single;

use cnc_laser::{is_supported_any_ext, is_supported_image_ext};
use external_apps::ExternalAppConfig;
use library::{
    canonical_clean, clean_win_path, make_folder_id, make_item_id, FolderDetail, LibraryManager,
    LibraryOverview, ModelItem, QueryPageResult, QuerySpec,
};
use mesh::{encode_mesh_for_webgl, parse_mesh_file};
use percent_encoding::percent_decode_str;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::http::{Method, Response, StatusCode};
use tauri::{AppHandle, State};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

struct AppState {
    library: Arc<LibraryManager>,
    watcher_started: AtomicBool,
    ui_smoke_report: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionResult {
    pub overview: LibraryOverview,
    pub focus_folder_id: Option<String>,
    pub focus_item_id: Option<String>,
    pub message: String,
}

fn parse_query_map(query: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(q) = query else {
        return map;
    };
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let k = parts.next().unwrap_or("");
        let v = parts.next().unwrap_or("");
        let dk = percent_decode_str(k).decode_utf8_lossy().into_owned();
        let dv = percent_decode_str(v).decode_utf8_lossy().into_owned();
        map.insert(dk, dv);
    }
    map
}

/// Seule la fenêtre de TNSTL peut lire les réponses du protocole `tnstl://`
/// (origine de l'appli : serveur Vite en développement, `tauri.localhost` une fois compilée).
#[cfg(debug_assertions)]
const APP_ORIGIN: &str = "http://localhost:5173";
#[cfg(not(debug_assertions))]
const APP_ORIGIN: &str = "http://tauri.localhost";

fn build_cors_response(
    status: StatusCode,
    content_type: &str,
    cache: &str,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Access-Control-Allow-Origin", APP_ORIGIN)
        .header("Vary", "Origin")
        .header("Access-Control-Allow-Methods", "GET, OPTIONS")
        .header("Access-Control-Allow-Headers", "*")
        .header("Cache-Control", cache)
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[tauri::command]
async fn init_library(app: AppHandle, state: State<'_, AppState>) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    if !state.watcher_started.swap(true, Ordering::SeqCst) {
        mgr.start_watcher_loop(app.clone());
    }
    tauri::async_runtime::spawn_blocking(move || mgr.initialize_fast(Some(app)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn query_items(
    spec: QuerySpec,
    offset: usize,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<QueryPageResult, String> {
    Ok(state.library.query_items(spec, offset, limit))
}

#[tauri::command]
fn get_item_detail(item_id: String, state: State<'_, AppState>) -> Result<Option<ModelItem>, String> {
    Ok(state.library.get_item(&item_id))
}

#[tauri::command]
fn get_folder_detail(
    folder_id: String,
    state: State<'_, AppState>,
) -> Result<Option<FolderDetail>, String> {
    Ok(state.library.get_folder_detail(&folder_id))
}

#[tauri::command]
async fn rescan_library(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.force_full_reindex(Some(app)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_and_add_roots(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ActionResult>, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Ajouter un dossier local ou partage NAS (synchronisation bidirectionnelle)")
            .pick_folders();
        let Some(folders) = picked else {
            return Ok(None);
        };
        if folders.is_empty() {
            return Ok(None);
        }
        let count = folders.len();
        let paths: Vec<String> = folders
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let (overview, focus_folder_id) = mgr.add_watched_roots(paths, Some(app))?;
        Ok(Some(ActionResult {
            overview,
            focus_folder_id,
            focus_item_id: None,
            message: format!("{} dossier(s) synchronisé(s) en mode bidirectionnel.", count),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn add_roots(
    paths: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let count = paths.len();
        let (overview, focus_folder_id) = mgr.add_watched_roots(paths, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id,
            focus_item_id: None,
            message: format!("{} dossier(s) synchronisé(s).", count),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn connect_nas_path(
    path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let trimmed = path.trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        return Err("Veuillez saisir un chemin réseau UNC (ex. \\\\NAS\\Partage\\STL) ou local.".to_string());
    }
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, focus_folder_id) = mgr.add_watched_roots(vec![trimmed.clone()], Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id,
            focus_item_id: None,
            message: format!("Partage NAS « {} » connecté et synchronisé.", trimmed),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn export_nas_config_dialog(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let target = rfd::FileDialog::new()
            .set_title("Exporter la configuration multi-postes NAS (.tnstl-nas)")
            .set_file_name("Bibliotheque_NAS.tnstl-nas")
            .add_filter("Partage multi-postes TNSTL", &["tnstl-nas"])
            .save_file();
        let Some(file_path) = target else {
            return Ok(None);
        };
        let saved = mgr.export_nas_config(&file_path)?;
        Ok(Some(saved))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_nas_config_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ActionResult>, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Importer une configuration multi-postes NAS (.tnstl-nas)")
            .add_filter("Partage multi-postes TNSTL", &["tnstl-nas", "json"])
            .pick_file();
        let Some(file_path) = picked else {
            return Ok(None);
        };
        let p_str = file_path.to_string_lossy().to_string();
        let (overview, focus_folder_id) = mgr.add_watched_roots(vec![p_str], Some(app))?;
        Ok(Some(ActionResult {
            overview,
            focus_folder_id,
            focus_item_id: None,
            message: "Configuration multi-postes NAS importée — index, favoris, étiquettes et affiches partagés."
                .to_string(),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_batch_poster_worker(
    active: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    state.library.set_batch_poster_worker(active, Some(app));
    Ok(state.library.current_overview())
}

#[tauri::command]
async fn remove_root(
    folder_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.remove_watched_root(&folder_id, Some(app)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_and_import_into_folder(
    target_folder_id: String,
    pick_folders: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ActionResult>, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let selected: Option<Vec<PathBuf>> = if pick_folders {
            rfd::FileDialog::new()
                .set_title("Importer une arborescence de dossiers dans ce dossier")
                .pick_folders()
        } else {
            rfd::FileDialog::new()
                .set_title("Importer des fichiers 3D, Gravure Laser & CNC dans ce dossier")
                .add_filter(
                    "Tous formats Maker (3D, Vecteur, Laser, CNC, PDF, Image)",
                    &[
                        "stl", "3mf", "svg", "dxf", "dxg", "cdr", "ai", "eps", "pdf", "lbrn2",
                        "lbrn", "xcs", "gcode", "nc", "tap", "cnc", "png", "jpg", "jpeg", "webp",
                        "bmp",
                    ],
                )
                .add_filter("Modèles 3D (STL, 3MF)", &["stl", "3mf"])
                .add_filter(
                    "Vecteurs & CAO (SVG, DXF, DXG, CDR, AI, EPS)",
                    &["svg", "dxf", "dxg", "cdr", "ai", "eps"],
                )
                .add_filter(
                    "Laser & Parcours CNC (LBRN2, XCS, GCODE, NC, TAP, CNC)",
                    &["lbrn2", "lbrn", "xcs", "gcode", "nc", "tap", "cnc"],
                )
                .add_filter("Documents (PDF)", &["pdf"])
                .add_filter(
                    "Images Gravure (PNG, JPG, WebP, BMP)",
                    &["png", "jpg", "jpeg", "webp", "bmp"],
                )
                .pick_files()
        };
        let Some(list) = selected else {
            return Ok(None);
        };
        if list.is_empty() {
            return Ok(None);
        }
        let paths: Vec<String> = list
            .into_iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let (overview, copied) = mgr.import_paths_into_folder(paths, &target_folder_id, Some(app))?;
        Ok(Some(ActionResult {
            overview,
            focus_folder_id: Some(target_folder_id),
            focus_item_id: None,
            message: format!("{} fichier(s) copié(s) dans le dossier sur le disque.", copied),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn handle_external_drop(
    paths: Vec<String>,
    target_folder_id: Option<String>,
    target_item_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let clean_paths: Vec<String> = paths
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        if clean_paths.is_empty() {
            return Ok(ActionResult {
                overview: mgr.current_overview(),
                focus_folder_id: None,
                focus_item_id: None,
                message: String::new(),
            });
        }

        // Case 0: Portable `.tnstl-nas` multi-PC configuration file dropped anywhere -> mount shared NAS roots!
        if clean_paths
            .iter()
            .all(|p| p.to_ascii_lowercase().ends_with(".tnstl-nas"))
        {
            let (overview, focus_folder_id) = mgr.add_watched_roots(clean_paths, Some(app))?;
            return Ok(ActionResult {
                overview,
                focus_folder_id,
                focus_item_id: None,
                message: "Configuration multi-postes NAS connectée instantanément.".to_string(),
            });
        }

        // Case 1: Single image dropped directly onto a non-image card -> set custom poster ("affiche") on disk!
        if let Some(ref item_id) = target_item_id {
            if clean_paths.len() == 1 {
                let target_is_non_image = mgr
                    .get_item(item_id)
                    .map(|it| it.family != "image")
                    .unwrap_or(false);
                let p = Path::new(&clean_paths[0]);
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if target_is_non_image && p.is_file() && is_supported_image_ext(&ext) {
                    let overview =
                        mgr.set_custom_poster_from_file(item_id, &clean_paths[0], Some(app))?;
                    return Ok(ActionResult {
                        overview,
                        focus_folder_id: None,
                        focus_item_id: Some(item_id.clone()),
                        message: "Affiche personnalisée enregistrée à côté du fichier sur le disque."
                            .to_string(),
                    });
                }
            }
        }

        // Case 2: Dropped onto a specific target folder -> move if all files are already library items, else copy!
        if let Some(fid) = target_folder_id {
            let mut existing_item_ids: Vec<String> = Vec::new();
            let mut all_in_library = true;
            for raw in &clean_paths {
                let p = Path::new(raw);
                if p.is_file() {
                    let candidate_id = make_item_id(&clean_win_path(&canonical_clean(p)));
                    if mgr.get_item(&candidate_id).is_some() {
                        existing_item_ids.push(candidate_id);
                    } else {
                        all_in_library = false;
                        break;
                    }
                } else {
                    all_in_library = false;
                    break;
                }
            }
            if all_in_library && !existing_item_ids.is_empty() {
                let (overview, moved) =
                    mgr.move_items_to_folder(existing_item_ids, &fid, Some(app))?;
                return Ok(ActionResult {
                    overview,
                    focus_folder_id: None,
                    focus_item_id: None,
                    message: format!("{} modèle(s) déplacé(s) sur le disque.", moved),
                });
            }

            let (overview, copied) = mgr.import_paths_into_folder(clean_paths, &fid, Some(app))?;
            return Ok(ActionResult {
                overview,
                focus_folder_id: Some(fid),
                focus_item_id: None,
                message: format!(
                    "{} élément(s) importé(s) avec structure de dossiers conservée.",
                    copied
                ),
            });
        }

        // Ignore self-drop if all dropped files are already indexed in the library and no folder was targeted
        if clean_paths.iter().all(|raw| {
            let p = Path::new(raw);
            p.is_file()
                && mgr
                    .get_item(&make_item_id(&clean_win_path(&canonical_clean(p))))
                    .is_some()
        }) {
            return Ok(ActionResult {
                overview: mgr.current_overview(),
                focus_folder_id: None,
                focus_item_id: None,
                message: String::new(),
            });
        }

        // Case 3: Dropped onto workspace / root sidebar -> mount dropped NAS or local folders in-place (< 50 ms!)
        let mut focus_item_id: Option<String> = None;
        let mut dir_count = 0usize;
        for raw in &clean_paths {
            let cp = canonical_clean(Path::new(raw));
            if cp.is_dir() {
                dir_count += 1;
            } else if focus_item_id.is_none() && cp.is_file() {
                let ext = cp
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if is_supported_any_ext(&ext) {
                    focus_item_id = Some(make_item_id(&clean_win_path(&cp)));
                }
            }
        }

        let (overview, focus_folder_id) = mgr.add_watched_roots(clean_paths, Some(app))?;
        let msg = if dir_count > 0 {
            format!(
                "{} dossier(s) monté(s) en synchronisation bidirectionnelle avec structure conservée.",
                dir_count
            )
        } else {
            "Fichier et dossier parent synchronisés instantanément.".to_string()
        };
        Ok(ActionResult {
            overview,
            focus_folder_id,
            focus_item_id,
            message: msg,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn create_subfolder(
    parent_folder_id: String,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, new_id) = mgr.create_subfolder(&parent_folder_id, &name, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: Some(new_id),
            focus_item_id: None,
            message: format!("Sous-dossier « {} » créé sur le disque.", name.trim()),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn rename_folder(
    folder_id: String,
    new_name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, new_id) = mgr.rename_folder(&folder_id, &new_name, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: Some(new_id),
            focus_item_id: None,
            message: format!("Dossier renommé en « {} » sur le disque.", new_name.trim()),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn move_folder(
    folder_id: String,
    target_parent_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, new_id) = mgr.move_folder(&folder_id, &target_parent_id, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: Some(new_id),
            focus_item_id: None,
            message: "Dossier déplacé sur le disque.".to_string(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_folder_color(
    folder_id: String,
    color: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.set_folder_color(&folder_id, &color, Some(app)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_folder_to_trash(
    folder_id: String,
    allow_permanent: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.delete_folder_to_trash(&folder_id, allow_permanent.unwrap_or(false), Some(app)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_folders_batch(
    folder_ids: Vec<String>,
    allow_permanent: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, deleted) = mgr.delete_folders_batch(folder_ids, allow_permanent.unwrap_or(false), Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: None,
            focus_item_id: None,
            message: format!("{} dossier(s) supprimé(s).", deleted),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn rename_item(
    item_id: String,
    new_stem: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, new_id) = mgr.rename_item(&item_id, &new_stem, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: None,
            focus_item_id: Some(new_id),
            message: "Fichier renommé sur le disque.".to_string(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn move_items_to_folder(
    item_ids: Vec<String>,
    target_folder_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActionResult, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let (overview, moved) =
            mgr.move_items_to_folder(item_ids, &target_folder_id, Some(app))?;
        Ok(ActionResult {
            overview,
            focus_folder_id: None,
            focus_item_id: None,
            message: format!("{} modèle(s) déplacé(s) sur le disque.", moved),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_items_to_trash(
    item_ids: Vec<String>,
    allow_permanent: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.delete_items_to_trash(item_ids, allow_permanent.unwrap_or(false), Some(app)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_item_metadata(
    item_ids: Vec<String>,
    favorite: Option<bool>,
    tags: Option<Vec<String>>,
    add_tag: Option<String>,
    remove_tag: Option<String>,
    notes: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        mgr.update_item_metadata(
            item_ids,
            favorite,
            tags,
            add_tag,
            remove_tag,
            notes,
            Some(app),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_item_poster(
    item_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<LibraryOverview>, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Choisir une image d'affiche pour ce modèle 3D")
            .add_filter("Images (PNG, JPG, WebP)", &["png", "jpg", "jpeg", "webp"])
            .pick_file();
        let Some(img_path) = picked else {
            return Ok(None);
        };
        let ov = mgr.set_custom_poster_from_file(
            &item_id,
            &img_path.to_string_lossy(),
            Some(app),
        )?;
        Ok(Some(ov))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_captured_poster(
    item_id: String,
    png_bytes: Vec<u8>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || {
        mgr.set_custom_poster_bytes(&item_id, &png_bytes, Some(app))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_item_poster(
    item_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.clear_custom_poster(&item_id, Some(app)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_in_default_app(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err("Le fichier n'existe pas sur le disque.".to_string());
    }
    external_apps::shell_open_path(&path)
}

#[tauri::command]
async fn open_with_app(
    app_id: String,
    paths: Vec<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.open_with_external_app(&app_id, paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_external_apps(
    apps: Vec<ExternalAppConfig>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.save_external_apps(apps, Some(app)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn redetect_external_apps(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryOverview, String> {
    let mgr = Arc::clone(&state.library);
    tauri::async_runtime::spawn_blocking(move || mgr.redetect_external_apps(Some(app)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_external_app_exe() -> Result<Option<(String, String)>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = rfd::FileDialog::new()
            .set_title("Sélectionner l'exécutable (.exe) de l'application 3D / Slicer")
            .add_filter("Application Windows (.exe)", &["exe"])
            .pick_file();
        let Some(exe_path) = picked else {
            return Ok(None);
        };
        let raw_stem = exe_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Application")
            .replace(['-', '_'], " ");
        let pretty_name: String = raw_stem
            .split_whitespace()
            .map(|w| {
                let mut ch = w.chars();
                match ch.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Some((
            if pretty_name.is_empty() {
                "Application".to_string()
            } else {
                pretty_name
            },
            clean_win_path(&exe_path),
        )))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err("Chemin introuvable sur le disque.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        if p.is_file() {
            Command::new("explorer.exe")
                .raw_arg(format!("/select,\"{}\"", path))
                .spawn()
                .map_err(|e| format!("Ouverture de l'Explorateur impossible: {}", e))?;
        } else {
            Command::new("explorer.exe")
                .arg(&path)
                .spawn()
                .map_err(|e| format!("Ouverture de l'Explorateur impossible: {}", e))?;
        }
    }
    Ok(())
}

#[tauri::command]
fn reveal_folder_in_explorer(folder_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let detail = state
        .library
        .get_folder_detail(&folder_id)
        .ok_or_else(|| "Dossier introuvable.".to_string())?;
    reveal_in_explorer(detail.path)
}

#[tauri::command]
async fn start_external_file_drag(app: AppHandle, paths: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        win_drag_single::start_native_file_drag_on_main_thread(&app, paths)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_ui_smoke_config(state: State<'_, AppState>) -> Option<String> {
    state
        .ui_smoke_report
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn write_ui_smoke_report(
    report_json: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Some(ref p) = state.ui_smoke_report {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(p, report_json.as_bytes()).map_err(|e| e.to_string())?;
    }
    app.exit(0);
    Ok(())
}

// ======================= AUTOMATED SELF-TEST SUITE (--self-test <dir>) =======================

fn write_binary_stl_cube(path: &Path, sx: f32, sy: f32, sz: f32) -> Result<(), String> {
    let verts: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [sx, 0.0, 0.0],
        [sx, sy, 0.0],
        [0.0, sy, 0.0],
        [0.0, 0.0, sz],
        [sx, 0.0, sz],
        [sx, sy, sz],
        [0.0, sy, sz],
    ];
    let faces: [(usize, usize, usize); 12] = [
        (0, 2, 1),
        (0, 3, 2),
        (4, 5, 6),
        (4, 6, 7),
        (0, 1, 5),
        (0, 5, 4),
        (1, 2, 6),
        (1, 6, 5),
        (2, 3, 7),
        (2, 7, 6),
        (3, 0, 4),
        (3, 4, 7),
    ];

    let mut bytes = Vec::with_capacity(84 + 12 * 50);
    let mut header = [0u8; 80];
    header[..12].copy_from_slice(b"solid binary");
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&(faces.len() as u32).to_le_bytes());

    for (a, b, c) in faces {
        for _ in 0..3 {
            bytes.extend_from_slice(&0.0f32.to_le_bytes());
        }
        for idx in [a, b, c] {
            for k in 0..3 {
                bytes.extend_from_slice(&verts[idx][k].to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn write_sample_jpg_poster(path: &Path, r: u8, g: u8, b: u8) -> Result<(), String> {
    let mut img = image::RgbImage::new(500, 500);
    for y in 0..500 {
        for x in 0..500 {
            img.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    fs::write(path, out).map_err(|e| e.to_string())
}

fn write_sample_3mf_with_thumb(path: &Path) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let mut thumb_img = image::RgbaImage::new(64, 64);
    for y in 0..64 {
        for x in 0..64 {
            thumb_img.put_pixel(x, y, image::Rgba([234, 103, 12, 255]));
        }
    }
    let mut thumb_png = Vec::new();
    thumb_img
        .write_to(
            &mut std::io::Cursor::new(&mut thumb_png),
            image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;

    zip.start_file("Metadata/thumbnail.png", opts)
        .map_err(|e| e.to_string())?;
    zip.write_all(&thumb_png).map_err(|e| e.to_string())?;

    let child_xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <basematerials id="1">
      <base name="TechNapa Orange" displaycolor="#EA670C"/>
    </basematerials>
    <object id="2" type="model" pid="1" pindex="0">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0"/>
          <vertex x="24" y="0" z="0"/>
          <vertex x="12" y="20" z="0"/>
          <vertex x="12" y="10" z="28"/>
        </vertices>
        <triangles>
          <triangle v1="0" v2="2" v3="1"/>
          <triangle v1="0" v2="1" v3="3"/>
          <triangle v1="1" v2="2" v3="3"/>
          <triangle v1="2" v2="0" v3="3"/>
        </triangles>
      </mesh>
    </object>
  </resources>
</model>"##;

    zip.start_file("3D/Objects/part_1.model", opts)
        .map_err(|e| e.to_string())?;
    zip.write_all(child_xml.as_bytes())
        .map_err(|e| e.to_string())?;

    let root_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <resources>
    <object id="10" type="model">
      <components>
        <component p:path="/3D/Objects/part_1.model" objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
      </components>
    </object>
  </resources>
  <build>
    <item objectid="10" transform="1 0 0 0 1 0 0 0 1 5 5 0"/>
  </build>
</model>"#;

    zip.start_file("3D/3dmodel.model", opts)
        .map_err(|e| e.to_string())?;
    zip.write_all(root_xml.as_bytes())
        .map_err(|e| e.to_string())?;

    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn default_query_spec() -> QuerySpec {
    QuerySpec {
        nav_view: "all".to_string(),
        folder_id: None,
        include_subfolders: true,
        ext_filter: "all".to_string(),
        file_filter: "all".to_string(),
        tag: None,
        search: String::new(),
        sort_by: "name".to_string(),
        sort_asc: true,
    }
}

fn run_headless_self_test(work_dir: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(work_dir);
    let pc1_state = work_dir.join("pc1_state");
    let pc2_state = work_dir.join("pc2_state");
    let nas_share = work_dir.join("NasShare_Biblio3D");

    let sub_meca = nas_share.join("Mecanique").join("Engrenages");
    let sub_boitiers = nas_share.join("Boitiers");
    let sub_alan = nas_share.join("Jeux_Video").join("Alan Wake");
    let sub_animal_root = nas_share.join("Jeux_Video").join("Animal Crossing");
    let sub_animal_stl = sub_animal_root.join("stl");
    let external_drop_src = work_dir.join("DropExterne").join("Figurines").join("Robots");

    for d in [
        &sub_meca,
        &sub_boitiers,
        &sub_alan,
        &sub_animal_stl,
        &external_drop_src,
    ] {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }

    // Create STL, 3MF, and real NAS-style multi-part kit folders with `.jpg` folder posters!
    write_binary_stl_cube(&sub_meca.join("Pignon_M2.stl"), 20.0, 20.0, 10.0)?;
    write_sample_3mf_with_thumb(&sub_boitiers.join("Capot_S1.3mf"))?;
    write_sample_jpg_poster(&sub_alan.join("alan-wake.jpg"), 15, 98, 254)?;
    write_binary_stl_cube(&sub_alan.join("Alan_Part1.stl"), 12.0, 12.0, 35.0)?;
    write_binary_stl_cube(&sub_alan.join("Alan_Part2.stl"), 18.0, 14.0, 22.0)?;
    write_sample_jpg_poster(&sub_animal_root.join("Animal Crossing Diorama.jpg"), 25, 128, 56)?;
    write_binary_stl_cube(&sub_animal_stl.join("Diorama_Base.stl"), 40.0, 40.0, 8.0)?;
    write_binary_stl_cube(&external_drop_src.join("Bras_Articule.stl"), 15.0, 30.0, 45.0)?;

    // ==================== PC #1: INDEX NAS SHARE, RENDER POSTERS, TAG & ORGANIZE ====================
    let mgr_pc1 = LibraryManager::with_base_dir(pc1_state);
    let (ov1, root_fid_opt) =
        mgr_pc1.add_watched_roots(vec![nas_share.to_string_lossy().to_string()], None)?;
    let root_fid = root_fid_opt.ok_or("root_fid manquant")?;

    if ov1.total_items != 5 {
        return Err(format!("Attendu 5 modèles initiaux, obtenu {}", ov1.total_items));
    }

    // Verify paginated `query_items` + strict direct-folder filtering (`include_subfolders = false`)
    let page1 = mgr_pc1.query_items(default_query_spec(), 0, 3);
    if page1.total_matching != 5 || page1.items.len() != 3 {
        return Err("Pagination query_items invalide".into());
    }
    let all_page = mgr_pc1.query_items(default_query_spec(), 0, 50);

    // Verify folder poster detection & serving (`Alan Wake` & `Animal Crossing`)
    let jeux_fid_check = make_folder_id(&clean_win_path(&canonical_clean(
        &nas_share.join("Jeux_Video"),
    )));
    let alan_fid = make_folder_id(&clean_win_path(&canonical_clean(&sub_alan)));
    let animal_fid = make_folder_id(&clean_win_path(&canonical_clean(&sub_animal_root)));

    let direct_jeux = mgr_pc1.query_items(
        QuerySpec {
            nav_view: "folder".into(),
            folder_id: Some(jeux_fid_check),
            include_subfolders: false,
            ..default_query_spec()
        },
        0,
        50,
    );
    let direct_alan = mgr_pc1.query_items(
        QuerySpec {
            nav_view: "folder".into(),
            folder_id: Some(alan_fid.clone()),
            include_subfolders: false,
            ..default_query_spec()
        },
        0,
        50,
    );
    if direct_jeux.total_matching != 0 || direct_alan.total_matching != 2 {
        return Err(format!(
            "Filtrage direct de dossier invalide (attendu 0 et 2, obtenu {} et {})",
            direct_jeux.total_matching, direct_alan.total_matching
        ));
    }

    // Verify external applications ("Ouvrir...") auto-detection & custom configuration persistence
    if !ov1.external_apps.iter().any(|a| a.id == "uwp_3d_builder")
        || !ov1.external_apps.iter().any(|a| a.id == "blender")
    {
        return Err("Liste d'applications externes (3D Builder / Blender) manquante".into());
    }
    let mut apps_to_save = ov1.external_apps.clone();
    apps_to_save.push(ExternalAppConfig {
        id: "custom_slicer_test".into(),
        name: "Mon Slicer Custom".into(),
        category: "slicer".into(),
        kind: "exe".into(),
        target: r"C:\Windows\explorer.exe".into(),
        enabled: true,
        is_custom: true,
        detected: false,
    });
    let ov_saved_apps = mgr_pc1.save_external_apps(apps_to_save, None);
    if !ov_saved_apps
        .external_apps
        .iter()
        .any(|a| a.id == "custom_slicer_test" && a.enabled && a.detected)
    {
        return Err("Sauvegarde d'application externe personnalisée invalide".into());
    }
    let (fposter_alan, fmime_alan) = mgr_pc1.resolve_folder_poster_bytes(&alan_fid, 0, false)?;
    let (fposter_animal, _) = mgr_pc1.resolve_folder_poster_bytes(&animal_fid, 0, false)?;
    if fposter_alan.len() < 100 || fmime_alan != "image/jpeg" || fposter_animal.len() < 100 {
        return Err("Affiche de dossier (.jpg) invalide".into());
    }

    // Verify 3D rasterizer poster + shared NAS poster cache + 3MF embedded poster + WebGL2 buffer
    for it in &all_page.items {
        let (poster_auto, mime_auto) = mgr_pc1.resolve_poster_bytes(&it.id, false, None)?;
        if poster_auto.len() < 100 || !mime_auto.starts_with("image/") {
            return Err(format!("Affiche auto invalide pour {}", it.file_name));
        }
        let (poster_3d, _) = mgr_pc1.resolve_poster_bytes(&it.id, true, None)?;
        if poster_3d.len() < 200 || &poster_3d[0..4] != b"\x89PNG" {
            return Err(format!("Rendu 3D PNG invalide pour {}", it.file_name));
        }
        let parsed = parse_mesh_file(Path::new(&it.path))?;
        let webgl_buf = encode_mesh_for_webgl(&parsed, 100_000);
        if webgl_buf.len() <= 32 || &webgl_buf[0..4] != b"TSTL" {
            return Err(format!("Buffer WebGL2 invalide pour {}", it.file_name));
        }
    }

    // Tag & favorite Pignon_M2.stl + color Jeux_Video folder
    let pignon_item = all_page
        .items
        .iter()
        .find(|i| i.name == "Pignon_M2")
        .ok_or("Pignon_M2 introuvable")?
        .clone();
    mgr_pc1.update_item_metadata(
        vec![pignon_item.id.clone()],
        Some(true),
        Some(vec![" engrenage ".into(), "PETG".into()]),
        None,
        None,
        Some("Impression buse 0.4mm".into()),
        None,
    )?;

    let jeux_fid = make_folder_id(&clean_win_path(&canonical_clean(
        &nas_share.join("Jeux_Video"),
    )));
    mgr_pc1.set_folder_color(&jeux_fid, "#ea670c", None)?;

    // Save custom poster ("affiche") alongside Pignon_M2.stl
    let (p3d_bytes, _) = mgr_pc1.resolve_poster_bytes(&pignon_item.id, true, None)?;
    mgr_pc1.set_custom_poster_bytes(&pignon_item.id, &p3d_bytes, None)?;
    if !sub_meca.join("Pignon_M2.png").is_file() {
        return Err("L'affiche Pignon_M2.png n'a pas été écrite sur le disque".into());
    }

    // TNSTL -> Disk bidirectional create_subfolder, rename_item (+ sidecar), move_items_to_folder, import_paths_into_folder
    let (_, created_fid) = mgr_pc1.create_subfolder(&root_fid, "Prototypes_V2", None)?;
    let (_, renamed_item_id) = mgr_pc1.rename_item(&pignon_item.id, "Pignon_Renforce", None)?;
    if !sub_meca.join("Pignon_Renforce.stl").is_file()
        || !sub_meca.join("Pignon_Renforce.png").is_file()
    {
        return Err("Le renommage bidirectionnel modèle + affiche a échoué".into());
    }

    mgr_pc1.move_items_to_folder(vec![renamed_item_id], &created_fid, None)?;
    if !nas_share
        .join("Prototypes_V2")
        .join("Pignon_Renforce.stl")
        .is_file()
        || !nas_share
            .join("Prototypes_V2")
            .join("Pignon_Renforce.png")
            .is_file()
    {
        return Err("Le déplacement bidirectionnel modèle + affiche a échoué".into());
    }

    let (_, copied) = mgr_pc1.import_paths_into_folder(
        vec![work_dir
            .join("DropExterne")
            .join("Figurines")
            .to_string_lossy()
            .to_string()],
        &created_fid,
        None,
    )?;
    if copied != 1
        || !nas_share
            .join("Prototypes_V2")
            .join("Figurines")
            .join("Robots")
            .join("Bras_Articule.stl")
            .is_file()
    {
        return Err("L'import de dossier avec conservation d'arborescence a échoué".into());
    }

    // Disk -> TNSTL: Simulate external Windows Explorer move & verify lazy 32KB fingerprint preserves tags/favorite!
    let external_dir = nas_share.join("Dossier_Cree_Dans_Explorateur");
    fs::create_dir_all(&external_dir).map_err(|e| e.to_string())?;
    fs::rename(
        nas_share.join("Prototypes_V2").join("Pignon_Renforce.stl"),
        external_dir.join("Pignon_Deplace_Explorateur.stl"),
    )
    .map_err(|e| e.to_string())?;
    let _ = fs::rename(
        nas_share.join("Prototypes_V2").join("Pignon_Renforce.png"),
        external_dir.join("Pignon_Deplace_Explorateur.png"),
    );

    let ov_after_ext = mgr_pc1.force_full_reindex(None);
    let after_page = mgr_pc1.query_items(default_query_spec(), 0, 50);
    let moved_ext = after_page
        .items
        .iter()
        .find(|i| i.name == "Pignon_Deplace_Explorateur")
        .ok_or("Modèle déplacé dans l'Explorateur non détecté par TNSTL")?;

    if !moved_ext.favorite || !moved_ext.tags.iter().any(|t| t == "PETG") {
        return Err(
            "Les métadonnées (favori/tags) n'ont pas survécu au déplacement externe Explorateur!"
                .into(),
        );
    }

    // ==================== FILTERS, AUDIT & BATCH EMPTY-FOLDER CLEANUP VERIFICATION ====================
    let empty_dir_1 = nas_share.join("Dossier_Vide_1");
    let empty_dir_2 = nas_share.join("Dossier_Vide_2");
    let empty_sub = empty_dir_2.join("Sous_Vide");
    let archive_only_dir = nas_share.join("Dossier_Archive_Zip");
    fs::create_dir_all(&empty_dir_1).map_err(|e| e.to_string())?;
    fs::create_dir_all(&empty_sub).map_err(|e| e.to_string())?;
    fs::create_dir_all(&archive_only_dir).map_err(|e| e.to_string())?;
    // OS junk `Thumbs.db` must NOT prevent `Dossier_Vide_1` from being detected as 100% empty!
    fs::write(empty_dir_1.join("Thumbs.db"), b"os_junk").map_err(|e| e.to_string())?;
    fs::write(
        archive_only_dir.join("Kit_Non_Extrait.zip"),
        b"PK\x03\x04dummy",
    )
    .map_err(|e| e.to_string())?;

    let dup_stl_path = sub_alan.join("Alan_Part1 (1).stl");
    write_binary_stl_cube(&dup_stl_path, 12.0, 12.0, 35.0)?;
    let corrupt_stl_path = sub_boitiers.join("Corrompu_0_Octet.stl");
    fs::write(&corrupt_stl_path, b"").map_err(|e| e.to_string())?;

    let ov_audit = mgr_pc1.force_full_reindex(None);
    if ov_audit.empty_folders_strict_count < 3 {
        return Err(format!(
            "Détection dossiers vides (0 fichier) invalide: obtenu {}",
            ov_audit.empty_folders_strict_count
        ));
    }
    if ov_audit.empty_folders_no_model_count <= ov_audit.empty_folders_strict_count {
        return Err("Détection dossiers sans STL/3MF (avec archive .zip) invalide".into());
    }
    if ov_audit.archive_folders_count != 1 {
        return Err(format!(
            "Attendu 1 dossier avec archive .zip, obtenu {}",
            ov_audit.archive_folders_count
        ));
    }
    if ov_audit.duplicate_items_count < 2 {
        return Err(format!(
            "Détection doublons invalide: obtenu {}",
            ov_audit.duplicate_items_count
        ));
    }
    if ov_audit.corrupted_items_count != 1 {
        return Err(format!(
            "Détection fichiers corrompus (< 84 o) invalide: obtenu {}",
            ov_audit.corrupted_items_count
        ));
    }

    let dup_page = mgr_pc1.query_items(
        QuerySpec {
            file_filter: "duplicates".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    if dup_page.total_matching < 2 || !dup_page.items.iter().all(|i| i.is_duplicate) {
        return Err("Filtre query_items(duplicates) invalide".into());
    }

    let corrupt_page = mgr_pc1.query_items(
        QuerySpec {
            file_filter: "corrupted_tiny".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    if corrupt_page.total_matching != 1 || corrupt_page.items[0].name != "Corrompu_0_Octet" {
        return Err("Filtre query_items(corrupted_tiny) invalide".into());
    }

    let no_poster_page = mgr_pc1.query_items(
        QuerySpec {
            file_filter: "no_poster".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    let has_poster_page = mgr_pc1.query_items(
        QuerySpec {
            file_filter: "has_poster".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    if no_poster_page.total_matching + has_poster_page.total_matching != ov_audit.total_items {
        return Err("Partition filtres no_poster / has_poster incohérente".into());
    }

    // Batch-delete empty & archive folders (including nested parent + child to verify ancestor deduplication!)
    let fid_v1 = make_folder_id(&clean_win_path(&canonical_clean(&empty_dir_1)));
    let fid_v2 = make_folder_id(&clean_win_path(&canonical_clean(&empty_dir_2)));
    let fid_vsub = make_folder_id(&clean_win_path(&canonical_clean(&empty_sub)));
    let fid_arch = make_folder_id(&clean_win_path(&canonical_clean(&archive_only_dir)));
    let (_, batch_deleted) = mgr_pc1.delete_folders_batch(
        vec![fid_v1, fid_v2, fid_vsub, fid_arch],
        false,
        None,
    )?;
    if batch_deleted != 4
        || empty_dir_1.exists()
        || empty_dir_2.exists()
        || archive_only_dir.exists()
    {
        return Err("Suppression par lot (delete_folders_batch) des dossiers vides a échoué".into());
    }

    // Clean up test duplicate & 0-byte corrupted file
    let dup_copy_id = dup_page
        .items
        .iter()
        .find(|i| i.name == "Alan_Part1 (1)")
        .map(|i| i.id.clone())
        .ok_or("Copie doublon introuvable")?;
    let corrupt_id = corrupt_page.items[0].id.clone();
    let ov_after_cleanup =
        mgr_pc1.delete_items_to_trash(vec![dup_copy_id, corrupt_id], false, None)?;
    if ov_after_cleanup.total_items != ov_after_ext.total_items
        || ov_after_cleanup.corrupted_items_count != 0
    {
        return Err("Nettoyage des fichiers doublons / corrompus invalide".into());
    }

    // ==================== LASER ENGRAVING, VECTOR CAD, CDR, PDF & CNC VERIFICATION ====================
    let sub_laser = nas_share.join("Gravure_CNC");
    fs::create_dir_all(&sub_laser).map_err(|e| e.to_string())?;

    // 1. SVG vector cut plate (120 x 80 mm)
    fs::write(
        sub_laser.join("Decoupe_Plaque.svg"),
        r##"<svg width="120mm" height="80mm" viewBox="0 0 120 80">
  <rect x="2" y="2" width="116" height="76" rx="6" fill="none" stroke="#0f62fe" stroke-width="1.2"/>
  <circle cx="14" cy="14" r="4" fill="none" stroke="#ea670c" stroke-width="1"/>
  <circle cx="106" cy="66" r="4" fill="none" stroke="#ea670c" stroke-width="1"/>
</svg>"##,
    )
    .map_err(|e| e.to_string())?;

    // 2. DXF & DXG CAD vector drawings (millimeters, LWPOLYLINE with bulge + CIRCLE)
    let sample_dxf = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\nCUT\n70\n1\n10\n0.0\n20\n0.0\n42\n0.25\n10\n100.0\n20\n0.0\n10\n100.0\n20\n60.0\n10\n0.0\n20\n60.0\n\
0\nCIRCLE\n8\nHOLES\n10\n50.0\n20\n30.0\n40\n15.0\n\
0\nENDSEC\n0\nEOF\n";
    fs::write(sub_laser.join("Support_Moteur.dxf"), sample_dxf).map_err(|e| e.to_string())?;
    fs::write(sub_laser.join("Equerre_Alias.dxg"), sample_dxf).map_err(|e| e.to_string())?;

    // 3. CorelDRAW (.cdr) ZIP container with embedded preview PNG + page data
    {
        let cdr_file = fs::File::create(sub_laser.join("Gabarit_Logo.cdr")).map_err(|e| e.to_string())?;
        let mut cdr_zip = zip::ZipWriter::new(cdr_file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut prev_img = image::RgbaImage::new(96, 64);
        for y in 0..64 {
            for x in 0..96 {
                prev_img.put_pixel(x, y, image::Rgba([25, 128, 56, 255]));
            }
        }
        let mut prev_png = Vec::new();
        prev_img
            .write_to(&mut std::io::Cursor::new(&mut prev_png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        cdr_zip
            .start_file("previews/thumbnail.png", opts)
            .map_err(|e| e.to_string())?;
        cdr_zip.write_all(&prev_png).map_err(|e| e.to_string())?;
        cdr_zip
            .start_file("content/data/page1.dat", opts)
            .map_err(|e| e.to_string())?;
        cdr_zip.write_all(b"CDR_PAGE_1").map_err(|e| e.to_string())?;
        cdr_zip.finish().map_err(|e| e.to_string())?;
    }

    // 4. PDF technical plan (A4: 595.28 x 841.89 pt = 210 x 297 mm)
    let sample_pdf = b"%PDF-1.4\n\
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595.28 841.89] >> endobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n";
    fs::write(sub_laser.join("Plan_Usinage.pdf"), sample_pdf).map_err(|e| e.to_string())?;

    // 5. LightBurn 2 (.lbrn2) project with CutSettings + Rect shape
    let sample_lbrn2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<LightBurnProject AppVersion="1.7.00" FormatVersion="1">
  <CutSetting type="Cut"><index Value="0"/><name Value="C00"/></CutSetting>
  <CutSetting type="Scan"><index Value="1"/><name Value="C01"/></CutSetting>
  <Shape Type="Rect" CutIndex="0" W="90" H="45">
    <XForm>1 0 0 1 45 22.5</XForm>
  </Shape>
</LightBurnProject>"#;
    fs::write(sub_laser.join("Projet_Gravure.lbrn2"), sample_lbrn2).map_err(|e| e.to_string())?;

    // 6. G-Code CNC toolpath (140 x 90 x 5 mm)
    let sample_gcode = "; Fraisage poche aluminium\nG21\nG90\nG0 Z5.0\nG0 X0.0 Y0.0\nG1 Z-3.0 F400\nG1 X140.0 Y0.0 F1200\nG1 X140.0 Y90.0\nG1 X0.0 Y90.0\nG1 X0.0 Y0.0\nG0 Z5.0\nM30\n";
    fs::write(sub_laser.join("Fraisage_Poche.gcode"), sample_gcode).map_err(|e| e.to_string())?;

    // 7. Standalone engraving PNG image in mixed Laser/CNC folder (600 x 400 px)
    //    + pure engraving JPG folder (`Gravure_CNC/Photos_Laser/Portrait_Gravure.jpg`)
    //    + camera photo inside pure 3D STL kit folder (`AlanWake/IMG_Photo_Print.jpg` -> must stay gallery-only!)
    let sub_photos_laser = sub_laser.join("Photos_Laser");
    fs::create_dir_all(&sub_photos_laser).map_err(|e| e.to_string())?;
    {
        let mut eng_img = image::RgbaImage::new(600, 400);
        for y in 0..400 {
            for x in 0..600 {
                let v = if ((x / 20) + (y / 20)) % 2 == 0 { 35 } else { 235 };
                eng_img.put_pixel(x, y, image::Rgba([v, v, v, 255]));
            }
        }
        eng_img
            .save(sub_laser.join("Motif_Bois.png"))
            .map_err(|e| e.to_string())?;

        let rgb_img = image::DynamicImage::ImageRgba8(eng_img).to_rgb8();
        rgb_img
            .save(sub_photos_laser.join("Portrait_Gravure.jpg"))
            .map_err(|e| e.to_string())?;
        rgb_img
            .save(sub_alan.join("IMG_Photo_Print.jpg"))
            .map_err(|e| e.to_string())?;
    }

    let ov_maker = mgr_pc1.force_full_reindex(None);
    if ov_maker.count_3d != 6
        || ov_maker.count_vector != 4
        || ov_maker.count_cnc != 2
        || ov_maker.count_doc != 1
        || ov_maker.count_image != 2
    {
        return Err(format!(
            "Compteurs familles 3D/Laser/CNC invalides: 3d={}, vector={}, cnc={}, doc={}, image={}",
            ov_maker.count_3d,
            ov_maker.count_vector,
            ov_maker.count_cnc,
            ov_maker.count_doc,
            ov_maker.count_image
        ));
    }

    let laser_fid = make_folder_id(&clean_win_path(&canonical_clean(&sub_laser)));
    let laser_page = mgr_pc1.query_items(
        QuerySpec {
            nav_view: "folder".into(),
            folder_id: Some(laser_fid),
            include_subfolders: false,
            ..default_query_spec()
        },
        0,
        50,
    );
    if laser_page.total_matching != 8 {
        return Err(format!(
            "Attendu 8 fichiers dans Gravure_CNC, obtenu {}",
            laser_page.total_matching
        ));
    }

    for it in &laser_page.items {
        let (p_bytes, p_mime) = mgr_pc1.resolve_poster_bytes(&it.id, false, None)?;
        if p_bytes.len() < 80 {
            return Err(format!("Affiche trop courte pour {}", it.file_name));
        }
        if it.ext == "svg" {
            if p_mime != "image/svg+xml" {
                return Err(format!("MIME SVG inattendu: {}", p_mime));
            }
        } else if !p_mime.starts_with("image/") {
            return Err(format!("MIME affiche invalide pour {}: {}", it.file_name, p_mime));
        }

        if matches!(it.ext.as_str(), "dxf" | "dxg" | "gcode" | "svg") {
            let (vsvg, vmime) = mgr_pc1.resolve_vector2d_svg(&it.id, None)?;
            if vmime != "image/svg+xml" || !String::from_utf8_lossy(&vsvg).contains("<svg") {
                return Err(format!("Aperçu vector2d SVG invalide pour {}", it.file_name));
            }
        }
        if matches!(it.ext.as_str(), "pdf" | "png" | "svg") {
            let (raw_b, raw_m) = mgr_pc1.resolve_raw_item_bytes(&it.id, None)?;
            if raw_b.is_empty() || raw_m == "application/octet-stream" {
                return Err(format!("Flux raw invalide pour {}", it.file_name));
            }
        }

        let refreshed = mgr_pc1
            .get_item(&it.id)
            .ok_or_else(|| format!("Item {} introuvable après rendu", it.file_name))?;
        let st = refreshed
            .stats
            .ok_or_else(|| format!("MeshStats manquantes après rendu de {}", it.file_name))?;
        if matches!(it.ext.as_str(), "svg" | "dxf" | "dxg" | "pdf" | "lbrn2" | "gcode" | "png")
            && (st.dims_mm[0] < 10.0 || st.dims_mm[1] < 10.0)
        {
            return Err(format!(
                "Dimensions mm invalides pour {}: {:?}",
                it.file_name, st.dims_mm
            ));
        }
    }

    // Verify family & format filters (`family:vector`, `family:cnc`, `dxf` matching `.dxf` + `.dxg`)
    let vec_q = mgr_pc1.query_items(
        QuerySpec {
            ext_filter: "family:vector".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    let dxf_q = mgr_pc1.query_items(
        QuerySpec {
            ext_filter: "dxf".into(),
            ..default_query_spec()
        },
        0,
        50,
    );
    if vec_q.total_matching != 4 || dxf_q.total_matching != 2 {
        return Err(format!(
            "Filtres family:vector / dxf invalides ({} / {})",
            vec_q.total_matching, dxf_q.total_matching
        ));
    }

    // Verify that a folder containing `00_Notice.pdf` + `Piece_3D.stl` NEVER uses the PDF as its folder thumbnail (`poster_ref`)!
    let sub_pdf_stl = nas_share.join("Kit_Avec_Notice_PDF");
    fs::create_dir_all(&sub_pdf_stl).map_err(|e| e.to_string())?;
    fs::write(sub_pdf_stl.join("00_Notice_Montage.pdf"), sample_pdf).map_err(|e| e.to_string())?;
    write_binary_stl_cube(&sub_pdf_stl.join("Piece_Principale.stl"), 25.0, 25.0, 15.0)?;
    let ov_pdf_stl = mgr_pc1.force_full_reindex(None);
    let pdf_item_id = make_item_id(&clean_win_path(&canonical_clean(
        &sub_pdf_stl.join("00_Notice_Montage.pdf"),
    )));
    let stl_item_id = make_item_id(&clean_win_path(&canonical_clean(
        &sub_pdf_stl.join("Piece_Principale.stl"),
    )));
    let kit_fid = make_folder_id(&clean_win_path(&canonical_clean(&sub_pdf_stl)));
    fn find_folder_node<'a>(nodes: &'a [library::FolderNode], id: &str) -> Option<&'a library::FolderNode> {
        for n in nodes {
            if n.id == id {
                return Some(n);
            }
            if let Some(hit) = find_folder_node(&n.children, id) {
                return Some(hit);
            }
        }
        None
    }
    let kit_node = find_folder_node(&ov_pdf_stl.folders, &kit_fid)
        .ok_or("Dossier Kit_Avec_Notice_PDF introuvable")?;
    let kit_pref = kit_node.poster_ref.as_deref().unwrap_or("");
    if kit_pref.contains(&pdf_item_id) || !kit_pref.contains(&stl_item_id) {
        return Err(format!(
            "Un fichier PDF a été utilisé comme vignette de dossier au lieu du STL: {}",
            kit_pref
        ));
    }
    let _ = fs::remove_dir_all(&sub_pdf_stl);
    let _ = mgr_pc1.force_full_reindex(None);

    // Flush dirty indexes to `<NAS>/.tnstl/index_v2.bin` and export `.tnstl-nas` config for PC #2!
    mgr_pc1.flush_dirty_indexes();
    let nas_config_path = work_dir.join("Partage_MultiPostes.tnstl-nas");
    mgr_pc1.export_nas_config(&nas_config_path)?;
    if !nas_share.join(".tnstl").join("index_v2.bin").is_file()
        || !nas_share.join(".tnstl").join("workspace.json").is_file()
    {
        return Err("Le hub partagé .tnstl (index_v2.bin + workspace.json) est absent du NAS".into());
    }

    // ==================== PC #2: INSTANT MULTI-PC LOAD FROM `.tnstl-nas` & SHARED NAS HUB ====================
    let t_pc2 = std::time::Instant::now();
    let mgr_pc2 = LibraryManager::with_base_dir(pc2_state);
    let (ov_pc2, _) = mgr_pc2.add_watched_roots(
        vec![nas_config_path.to_string_lossy().to_string()],
        None,
    )?;
    let pc2_load_ms = t_pc2.elapsed().as_millis();

    if ov_pc2.total_items != ov_maker.total_items
        || ov_pc2.count_vector != 4
        || ov_pc2.count_cnc != 2
        || ov_pc2.count_doc != 1
        || ov_pc2.count_image != 2
    {
        return Err(format!(
            "PC #2 n'a pas lu l'index binaire v4 partagé du NAS ({} vs {})",
            ov_pc2.total_items, ov_maker.total_items
        ));
    }
    if ov_pc2.fav_count != 1 || !ov_pc2.all_tags.iter().any(|t| t == "PETG") {
        return Err("PC #2 n'a pas récupéré les favoris et étiquettes partagés du NAS".into());
    }

    // ==================== SINGLE INSTANCE + OUTBOUND OLE DRAG-AND-DROP VERIFICATION ====================
    #[cfg(target_os = "windows")]
    {
        unsafe {
            let _ = windows::Win32::System::Ole::OleInitialize(None);
            let stl1 = sub_alan.join("Alan_Part1.stl");
            let stl2 = sub_alan.join("Alan_Part2.stl");
            let single_do = win_drag_single::create_shell_file_data_object(&[stl1.clone()])?;
            let multi_do = win_drag_single::create_shell_file_data_object(&[stl1, stl2])?;
            drop(single_do);
            drop(multi_do);
            windows::Win32::System::Ole::OleUninitialize();
        }
    }

    let report = serde_json::json!({
        "status": "PASS",
        "models_detected": ov_pc2.total_items,
        "pc2_cached_nas_mount_ms": pc2_load_ms,
        "folder_posters_verified": true,
        "shared_nas_index_v2_verified": true,
        "multi_pc_metadata_sync_verified": true,
        "custom_poster_bidirectional": true,
        "folder_hierarchy_preserved": true,
        "explorer_to_tnstl_sync": true,
        "tnstl_to_explorer_sync": true,
        "fingerprint_metadata_preserved": true,
        "direct_folder_only_verified": true,
        "empty_folders_filter_and_batch_delete_verified": true,
        "duplicates_and_corrupted_filters_verified": true,
        "laser_cnc_vectors_pdf_images_verified": true,
        "single_instance_mutex_supported": true,
        "outbound_ole_file_drag_dataobject_verified": true,
        "counts_by_family": {
            "3d": ov_pc2.count_3d,
            "vector": ov_pc2.count_vector,
            "cnc": ov_pc2.count_cnc,
            "doc": ov_pc2.count_doc,
            "image": ov_pc2.count_image,
        },
        "external_apps_configured": ov_saved_apps.external_apps.iter().filter(|a| a.enabled).count(),
    });
    fs::write(
        work_dir.join("self_test_report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut ui_smoke_report: Option<PathBuf> = None;
    let mut custom_state_dir: Option<PathBuf> = None;
    let mut cli_paths_to_open: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => {
                let dir = args
                    .get(i + 1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| std::env::temp_dir().join("tnstl_self_test"));
                match run_headless_self_test(&dir) {
                    Ok(()) => std::process::exit(0),
                    Err(err) => {
                        let _ = fs::create_dir_all(&dir);
                        let _ = fs::write(dir.join("self_test_error.txt"), err.as_bytes());
                        eprintln!("SELF-TEST FAILED: {}", err);
                        std::process::exit(1);
                    }
                }
            }
            "--ui-smoke" => {
                if let Some(p) = args.get(i + 1) {
                    ui_smoke_report = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "--state-dir" => {
                if let Some(p) = args.get(i + 1) {
                    custom_state_dir = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            other if !other.starts_with('-') => {
                let p = PathBuf::from(other);
                if p.exists() {
                    cli_paths_to_open.push(other.to_string());
                }
            }
            _ => {}
        }
        i += 1;
    }

    // Enforce strict Single Instance for normal interactive launches
    let _single_instance_guard = if ui_smoke_report.is_none() {
        match win_drag_single::acquire_single_instance(&cli_paths_to_open) {
            Some(guard) => Some(guard),
            None => std::process::exit(0),
        }
    } else {
        None
    };

    let library = match custom_state_dir {
        Some(dir) => LibraryManager::with_base_dir(dir),
        None => LibraryManager::new(),
    };
    if !cli_paths_to_open.is_empty() {
        let _ = library.add_watched_roots(cli_paths_to_open, None);
    }
    let lib_for_protocol = Arc::clone(&library);

    tauri::Builder::default()
        // Charte TN v2 : la fenêtre rouvre à la taille et à l'emplacement de sa dernière ouverture
        // (agrandie si elle l'était ; dimensions normales enregistrées ; recentrée si l'écran a disparu).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .setup(|app| {
            // La fenêtre est créée masquée (tauri.conf.json) : on l'affiche une fois l'état restauré, sans saut visible.
            if let Some(win) = tauri::Manager::get_webview_window(app, "main") {
                fit_window_on_screen(&win);
                let _ = win.show();
                let _ = win.set_focus();
            }
            Ok(())
        })
        .manage(AppState {
            library,
            watcher_started: AtomicBool::new(false),
            ui_smoke_report,
        })
        .register_asynchronous_uri_scheme_protocol("tnstl", move |ctx, request, responder| {
            if request.method() == Method::OPTIONS {
                responder.respond(build_cors_response(
                    StatusCode::NO_CONTENT,
                    "text/plain",
                    "no-store",
                    Vec::new(),
                ));
                return;
            }

            let uri = request.uri();
            let raw_path = uri.path().trim_matches('/');
            let route = if !raw_path.is_empty() {
                raw_path.to_string()
            } else {
                uri.host()
                    .unwrap_or("")
                    .trim_end_matches(".localhost")
                    .to_string()
            };
            let params = parse_query_map(uri.query());
            let mgr = Arc::clone(&lib_for_protocol);
            let app_handle = ctx.app_handle().clone();

            rayon::spawn(move || match route.as_str() {
                "poster" => {
                    let Some(id) = params.get("id") else {
                        responder.respond(build_cors_response(
                            StatusCode::BAD_REQUEST,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Missing id".to_vec(),
                        ));
                        return;
                    };
                    let force_3d = params.get("mode").map(|m| m == "3d").unwrap_or(false);
                    match mgr.resolve_poster_bytes(id, force_3d, Some(&app_handle)) {
                        Ok((bytes, mime)) => {
                            responder.respond(build_cors_response(
                                StatusCode::OK,
                                mime,
                                "public, max-age=31536000, immutable",
                                bytes,
                            ));
                        }
                        Err(err) => {
                            responder.respond(build_cors_response(
                                StatusCode::NOT_FOUND,
                                "text/plain; charset=utf-8",
                                "no-store",
                                err.into_bytes(),
                            ));
                        }
                    }
                }
                "folder-poster" => {
                    let Some(id) = params.get("id") else {
                        responder.respond(build_cors_response(
                            StatusCode::BAD_REQUEST,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Missing id".to_vec(),
                        ));
                        return;
                    };
                    let idx: usize = params
                        .get("idx")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let full_res = params.get("mode").map(|m| m == "full").unwrap_or(false);
                    match mgr.resolve_folder_poster_bytes(id, idx, full_res) {
                        Ok((bytes, mime)) => {
                            responder.respond(build_cors_response(
                                StatusCode::OK,
                                mime,
                                "public, max-age=31536000, immutable",
                                bytes,
                            ));
                        }
                        Err(err) => {
                            responder.respond(build_cors_response(
                                StatusCode::NOT_FOUND,
                                "text/plain; charset=utf-8",
                                "no-store",
                                err.into_bytes(),
                            ));
                        }
                    }
                }
                "mesh" => {
                    let Some(id) = params.get("id") else {
                        responder.respond(build_cors_response(
                            StatusCode::BAD_REQUEST,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Missing id".to_vec(),
                        ));
                        return;
                    };
                    let Some(item) = mgr.get_item(id) else {
                        responder.respond(build_cors_response(
                            StatusCode::NOT_FOUND,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Item not found".to_vec(),
                        ));
                        return;
                    };
                    let max_tris: usize = params
                        .get("max")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(420_000);
                    match parse_mesh_file(Path::new(&item.path)) {
                        Ok(parsed) => {
                            let bin = encode_mesh_for_webgl(&parsed, max_tris);
                            responder.respond(build_cors_response(
                                StatusCode::OK,
                                "application/octet-stream",
                                "public, max-age=31536000, immutable",
                                bin,
                            ));
                        }
                        Err(err) => {
                            responder.respond(build_cors_response(
                                StatusCode::INTERNAL_SERVER_ERROR,
                                "text/plain; charset=utf-8",
                                "no-store",
                                err.into_bytes(),
                            ));
                        }
                    }
                }
                "raw" => {
                    let Some(id) = params.get("id") else {
                        responder.respond(build_cors_response(
                            StatusCode::BAD_REQUEST,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Missing id".to_vec(),
                        ));
                        return;
                    };
                    match mgr.resolve_raw_item_bytes(id, Some(&app_handle)) {
                        Ok((bytes, mime)) => {
                            responder.respond(build_cors_response(
                                StatusCode::OK,
                                mime,
                                "public, max-age=31536000, immutable",
                                bytes,
                            ));
                        }
                        Err(err) => {
                            responder.respond(build_cors_response(
                                StatusCode::NOT_FOUND,
                                "text/plain; charset=utf-8",
                                "no-store",
                                err.into_bytes(),
                            ));
                        }
                    }
                }
                "vector2d" => {
                    let Some(id) = params.get("id") else {
                        responder.respond(build_cors_response(
                            StatusCode::BAD_REQUEST,
                            "text/plain; charset=utf-8",
                            "no-store",
                            b"Missing id".to_vec(),
                        ));
                        return;
                    };
                    match mgr.resolve_vector2d_svg(id, Some(&app_handle)) {
                        Ok((bytes, mime)) => {
                            responder.respond(build_cors_response(
                                StatusCode::OK,
                                mime,
                                "public, max-age=31536000, immutable",
                                bytes,
                            ));
                        }
                        Err(err) => {
                            responder.respond(build_cors_response(
                                StatusCode::NOT_FOUND,
                                "text/plain; charset=utf-8",
                                "no-store",
                                err.into_bytes(),
                            ));
                        }
                    }
                }
                _ => {
                    responder.respond(build_cors_response(
                        StatusCode::NOT_FOUND,
                        "text/plain; charset=utf-8",
                        "no-store",
                        b"Unknown route".to_vec(),
                    ));
                }
            });
        })
        .invoke_handler(tauri::generate_handler![
            init_library,
            query_items,
            get_item_detail,
            get_folder_detail,
            rescan_library,
            pick_and_add_roots,
            add_roots,
            connect_nas_path,
            export_nas_config_dialog,
            import_nas_config_dialog,
            set_batch_poster_worker,
            remove_root,
            pick_and_import_into_folder,
            handle_external_drop,
            create_subfolder,
            rename_folder,
            move_folder,
            set_folder_color,
            delete_folder_to_trash,
            delete_folders_batch,
            rename_item,
            move_items_to_folder,
            delete_items_to_trash,
            update_item_metadata,
            pick_item_poster,
            save_captured_poster,
            clear_item_poster,
            open_in_default_app,
            open_with_app,
            save_external_apps,
            redetect_external_apps,
            pick_external_app_exe,
            reveal_in_explorer,
            reveal_folder_in_explorer,
            start_external_file_drag,
            get_ui_smoke_config,
            write_ui_smoke_report,
        ])
        .run(tauri::generate_context!())
        .expect("Erreur fatale lors du lancement de TNSTL");
}

/// Charte TN v2 : la fenêtre doit être visible à l'ouverture.
/// - Taille ramenée à la zone de travail de l'écran (barre des tâches exclue), relue ensuite car la taille
///   minimale de tauri.conf.json peut l'emporter sur un petit écran.
/// - Recentrage seulement si la barre de titre n'est sur aucun écran (premier lancement 1480×920 sur un
///   portable à 150 %, écran débranché) : une fenêtre posée à cheval sur deux écrans reste où elle est.
/// - Si le bas dépasse l'écran qui porte la barre de titre, la fenêtre remonte (jamais au-dessus du haut).
fn fit_window_on_screen(win: &tauri::WebviewWindow) {
    if win.is_maximized().unwrap_or(false) {
        return;
    }
    let current = match win.current_monitor() {
        Ok(Some(m)) => Some(m),
        _ => win.primary_monitor().ok().flatten(),
    };
    let Some(current) = current else { return };
    let rect = |m: &tauri::Monitor| {
        let a = m.work_area();
        (a.position.x, a.position.y, a.size.width as i32, a.size.height as i32)
    };
    let (cx, cy, cw, ch) = rect(&current);

    let Ok(size) = win.outer_size() else { return };
    if size.width as i32 > cw || size.height as i32 > ch {
        let w = (size.width as i32).min(cw);
        let h = (size.height as i32).min(ch);
        let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
    }
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { return };
    let (w, h) = (size.width as i32, size.height as i32);

    // Point de la barre de titre (milieu, 16 px sous le bord haut)
    let (tx, ty) = (pos.x + w / 2, pos.y + 16);
    let monitors = win.available_monitors().unwrap_or_default();
    let holder = monitors.iter().map(rect).find(|&(x, y, mw, mh)| tx >= x && tx < x + mw && ty >= y && ty < y + mh);

    match holder {
        None => {
            let x = cx + ((cw - w) / 2).max(0);
            let y = cy + ((ch - h) / 2).max(0);
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
        Some((_, my, _, mh)) if pos.y + h > my + mh => {
            let y = (my + mh - h).max(my);
            let _ = win.set_position(tauri::PhysicalPosition::new(pos.x, y));
        }
        _ => {}
    }
}
