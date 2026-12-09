use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExternalAppConfig {
    pub id: String,
    pub name: String,
    /// "slicer" | "viewer" | "cad" | "system"
    pub category: String,
    /// "exe" | "uwp" | "system_default"
    pub kind: String,
    /// Full `.exe` path (for `"exe"`), UWP AUMID (for `"uwp"`), or `""` (for `"system_default"`)
    pub target: String,
    pub enabled: bool,
    pub is_custom: bool,
    #[serde(default)]
    pub detected: bool,
}

struct KnownAppPreset {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    kind: &'static str,
    uwp_aumid: &'static str,
    uwp_reg_class: &'static str,
    /// `(folder_prefix, exe_candidates)` searched under `Program Files`, `Program Files (x86)`, `%LOCALAPPDATA%\Programs`, `C:\App`
    dir_patterns: &'static [(&'static str, &'static [&'static str])],
}

const KNOWN_PRESETS: &[KnownAppPreset] = &[
    KnownAppPreset {
        id: "uwp_3d_builder",
        name: "3D Builder",
        category: "viewer",
        kind: "uwp",
        uwp_aumid: "Microsoft.3DBuilder_8wekyb3d8bbwe!App",
        uwp_reg_class: "com.microsoft.builder3d",
        dir_patterns: &[],
    },
    KnownAppPreset {
        id: "bambu_studio",
        name: "Bambu Studio",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("Bambu Studio", &["bambu-studio.exe"])],
    },
    KnownAppPreset {
        id: "orca_slicer",
        name: "OrcaSlicer",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("OrcaSlicer", &["orca-slicer.exe"])],
    },
    KnownAppPreset {
        id: "prusa_slicer",
        name: "PrusaSlicer",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("Prusa3D", &["PrusaSlicer\\prusa-slicer.exe", "prusa-slicer.exe"]),
            ("PrusaSlicer", &["prusa-slicer.exe", "PrusaSlicer.exe"]),
        ],
    },
    KnownAppPreset {
        id: "creality_print",
        name: "Creality Print",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("Creality", &["CrealityPrint.exe"]),
            ("Creality Print", &["CrealityPrint.exe"]),
        ],
    },
    KnownAppPreset {
        id: "qidi_studio",
        name: "QIDI Studio",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("QIDIStudio", &["qidi-studio.exe"])],
    },
    KnownAppPreset {
        id: "snapmaker_orca",
        name: "Snapmaker Orca",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("Snapmaker_Orca", &["snapmaker-orca.exe"])],
    },
    KnownAppPreset {
        id: "ultimaker_cura",
        name: "UltiMaker Cura",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("UltiMaker Cura", &["UltiMaker-Cura.exe", "Cura.exe"]),
            ("Ultimaker Cura", &["UltiMaker-Cura.exe", "Cura.exe"]),
        ],
    },
    KnownAppPreset {
        id: "elegoo_slicer",
        name: "Elegoo Slicer",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("ElegooSlicer", &["elegoo-slicer.exe", "ElegooSlicer.exe"]),
            ("ELEGOO Cura", &["ELEGOO-Cura.exe"]),
        ],
    },
    KnownAppPreset {
        id: "anycubic_slicer",
        name: "Anycubic Slicer",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("AnycubicSlicerNext", &["AnycubicSlicerNext.exe"]),
            ("AnycubicSlicer", &["AnycubicSlicer.exe"]),
        ],
    },
    KnownAppPreset {
        id: "chitubox",
        name: "CHITUBOX",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("CHITUBOX", &["CHITUBOX.exe"]),
            ("CBD-Tech", &["CHITUBOX.exe"]),
        ],
    },
    KnownAppPreset {
        id: "lychee_slicer",
        name: "Lychee Slicer",
        category: "slicer",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("LycheeSlicer", &["LycheeSlicer.exe"])],
    },
    KnownAppPreset {
        id: "blender",
        name: "Blender",
        category: "cad",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("Blender Foundation", &["blender.exe"]),
            ("Blender", &["blender.exe"]),
        ],
    },
    KnownAppPreset {
        id: "freecad",
        name: "FreeCAD",
        category: "cad",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("FreeCAD", &["bin\\freecad.exe", "freecad.exe"])],
    },
    KnownAppPreset {
        id: "meshmixer",
        name: "Meshmixer",
        category: "cad",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("Autodesk", &["Meshmixer\\meshmixer.exe"]),
            ("Meshmixer", &["meshmixer.exe"]),
        ],
    },
    KnownAppPreset {
        id: "tnbuilder",
        name: "TNBuilder",
        category: "cad",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("TNBuilder", &["TNBuilder.exe"])],
    },
    KnownAppPreset {
        id: "tnmesh",
        name: "TNMesh",
        category: "cad",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("TNMesh", &["TNMesh.exe"])],
    },
    KnownAppPreset {
        id: "lightburn",
        name: "LightBurn",
        category: "laser",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("LightBurn", &["LightBurn.exe"])],
    },
    KnownAppPreset {
        id: "xtool_creative_space",
        name: "xTool Creative Space",
        category: "laser",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            ("xTool Studio", &["xTool Studio.exe"]),
            ("xTool Creative Space", &["xTool Creative Space.exe"]),
            ("Makeblock", &["xTool Creative Space\\xTool Creative Space.exe"]),
        ],
    },
    KnownAppPreset {
        id: "lasergrbl",
        name: "LaserGRBL",
        category: "laser",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("LaserGRBL", &["LaserGRBL.exe"])],
    },
    KnownAppPreset {
        id: "inkscape",
        name: "Inkscape",
        category: "vector",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[("Inkscape", &["bin\\inkscape.exe", "inkscape.exe"])],
    },
    KnownAppPreset {
        id: "coreldraw",
        name: "CorelDRAW",
        category: "vector",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            (
                "Corel",
                &[
                    "Programs64\\CorelDRW.exe",
                    "Programs\\CorelDRW.exe",
                    "CorelDRW.exe",
                ],
            ),
            ("CorelDRAW", &["Programs64\\CorelDRW.exe", "CorelDRW.exe"]),
        ],
    },
    KnownAppPreset {
        id: "illustrator",
        name: "Adobe Illustrator",
        category: "vector",
        kind: "exe",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[
            (
                "Adobe",
                &["Support Files\\Contents\\Windows\\Illustrator.exe"],
            ),
            (
                "Adobe Illustrator",
                &[
                    "Support Files\\Contents\\Windows\\Illustrator.exe",
                    "Illustrator.exe",
                ],
            ),
        ],
    },
    KnownAppPreset {
        id: "system_default",
        name: "Application Windows par défaut",
        category: "system",
        kind: "system_default",
        uwp_aumid: "",
        uwp_reg_class: "",
        dir_patterns: &[],
    },
];

fn search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    let candidates = [
        std::env::var_os("ProgramFiles").map(PathBuf::from),
        std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        std::env::var_os("ProgramFiles(x86)")
            .map(|p| PathBuf::from(p).join(r"Steam\steamapps\common")),
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs")),
        Some(PathBuf::from(r"C:\App")),
    ];
    for c in candidates.into_iter().flatten() {
        let key = c.to_string_lossy().to_lowercase();
        if c.is_dir() && seen.insert(key) {
            roots.push(c);
        }
    }
    roots
}

fn find_exe_in_dir_shallow(dir: &Path, exe_candidates: &[&str]) -> Option<PathBuf> {
    for rel in exe_candidates {
        let direct = dir.join(rel);
        if direct.is_file() {
            return Some(direct);
        }
    }
    // Check 1 level deeper (e.g. `Blender Foundation\Blender 4.2\blender.exe` or `Creality\Creality Print 7.3\CrealityPrint.exe`)
    let mut subdirs: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    // Reverse sort so newer version folders (`Blender 4.3` before `Blender 3.6`) win!
    subdirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    for sub in subdirs {
        for rel in exe_candidates {
            let p = sub.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn detect_preset_target(preset: &KnownAppPreset, roots: &[PathBuf]) -> (String, bool) {
    match preset.kind {
        "system_default" => (String::new(), true),
        "uwp" => {
            let ok = is_uwp_class_registered(preset.uwp_reg_class);
            (preset.uwp_aumid.to_string(), ok)
        }
        "exe" => {
            for root in roots {
                let Ok(entries) = fs::read_dir(root) else {
                    continue;
                };
                let mut matching_dirs: Vec<PathBuf> = entries
                    .flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .filter_map(|e| {
                        let fname = e.file_name().to_string_lossy().to_lowercase();
                        let hit = preset.dir_patterns.iter().any(|(pref, _)| {
                            let pl = pref.to_lowercase();
                            fname == pl || fname.starts_with(&pl)
                        });
                        if hit { Some(e.path()) } else { None }
                    })
                    .collect();
                matching_dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

                for dir in matching_dirs {
                    let fname = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    for (pref, exes) in preset.dir_patterns {
                        let pl = pref.to_lowercase();
                        if fname == pl || fname.starts_with(&pl) {
                            if let Some(found) = find_exe_in_dir_shallow(&dir, exes) {
                                return (found.to_string_lossy().to_string(), true);
                            }
                        }
                    }
                }
            }
            (String::new(), false)
        }
        _ => (String::new(), false),
    }
}

pub fn check_app_detected(app: &ExternalAppConfig) -> bool {
    match app.kind.as_str() {
        "system_default" => true,
        "uwp" => {
            if app.id == "uwp_3d_builder" || app.target.contains("Microsoft.3DBuilder") {
                is_uwp_class_registered("com.microsoft.builder3d")
            } else {
                !app.target.is_empty()
            }
        }
        "exe" => !app.target.is_empty() && Path::new(&app.target).is_file(),
        _ => false,
    }
}

/// Synchronizes persisted user app list with live auto-discovery on this computer.
/// - First run: enables all detected 3D apps (3D Builder, installed Slicers, Blender, TNBuilder...),
///   and includes undetected presets disabled so the user can locate/configure them easily.
/// - Subsequent runs (`force_enable_new == false`): preserves user order, custom names, custom `.exe` apps, and checkboxes!
pub fn sync_and_discover_apps(
    existing: Vec<ExternalAppConfig>,
    force_enable_newly_detected: bool,
) -> Vec<ExternalAppConfig> {
    let roots = search_roots();
    let is_first_init = existing.is_empty();

    let mut result: Vec<ExternalAppConfig> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for mut app in existing {
        seen_ids.insert(app.id.clone());
        let mut is_det = check_app_detected(&app);

        // If a known preset wasn't found previously (or moved), try auto-detecting its new path
        if !is_det && app.kind == "exe" {
            if let Some(preset) = KNOWN_PRESETS.iter().find(|p| p.id == app.id) {
                let (det_target, det_ok) = detect_preset_target(preset, &roots);
                if det_ok {
                    app.target = det_target;
                    is_det = true;
                    if force_enable_newly_detected {
                        app.enabled = true;
                    }
                }
            }
        }
        app.detected = is_det;
        result.push(app);
    }

    for preset in KNOWN_PRESETS {
        if seen_ids.contains(preset.id) {
            continue;
        }
        let (target, detected) = detect_preset_target(preset, &roots);
        let enabled = if preset.kind == "system_default" {
            false
        } else if is_first_init || force_enable_newly_detected {
            detected
        } else {
            false
        };

        result.push(ExternalAppConfig {
            id: preset.id.to_string(),
            name: preset.name.to_string(),
            category: preset.category.to_string(),
            kind: preset.kind.to_string(),
            target,
            enabled,
            is_custom: false,
            detected,
        });
    }

    // Ensure at least `system_default` is enabled if zero specific 3D apps were detected on a bare PC
    if is_first_init && !result.iter().any(|a| a.enabled) {
        if let Some(sys) = result.iter_mut().find(|a| a.id == "system_default") {
            sys.enabled = true;
        }
    }

    // Put detected/enabled items ahead of undetected presets on very first initialization
    if is_first_init {
        result.sort_by_key(|a| {
            if a.enabled {
                0
            } else if a.detected {
                1
            } else {
                2
            }
        });
    }

    result
}

pub fn launch_external_app(app: &ExternalAppConfig, model_paths: &[String]) -> Result<(), String> {
    if model_paths.is_empty() {
        return Err("Aucun fichier sélectionné à ouvrir.".to_string());
    }
    let mut valid_paths = Vec::with_capacity(model_paths.len());
    for raw in model_paths {
        let p = Path::new(raw);
        if !p.exists() {
            return Err(format!("Fichier introuvable sur le disque / NAS : {}", raw));
        }
        valid_paths.push(raw.replace('/', "\\"));
    }

    match app.kind.as_str() {
        "uwp" => {
            #[cfg(target_os = "windows")]
            {
                win_uwp::activate_uwp_for_files(&app.target, &valid_paths)?;
            }
            Ok(())
        }
        "exe" => {
            let exe_path = Path::new(&app.target);
            if !exe_path.is_file() {
                return Err(format!(
                    "L'exécutable de « {} » est introuvable ({}). Configurez son chemin dans les paramètres.",
                    app.name, app.target
                ));
            }
            let exe_lower = exe_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            // Blender expects `.blend` project files on positional CLI args; import `.stl` meshes automatically via Python API!
            if exe_lower == "blender.exe" {
                let all_stl = valid_paths
                    .iter()
                    .all(|p| p.to_ascii_lowercase().ends_with(".stl"));
                if all_stl {
                    let py_expr = "import bpy,sys;\
argv=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else [];\
(bpy.data.objects.remove(bpy.data.objects['Cube'],do_unlink=True) if 'Cube' in bpy.data.objects else None);\
[(bpy.ops.wm.stl_import(filepath=p) if hasattr(bpy.ops.wm,'stl_import') else bpy.ops.import_mesh.stl(filepath=p)) for p in argv]";
                    let mut cmd = Command::new(exe_path);
                    cmd.arg("--python-expr").arg(py_expr).arg("--");
                    for vp in &valid_paths {
                        cmd.arg(vp);
                    }
                    cmd.spawn()
                        .map_err(|e| format!("Impossible de lancer Blender : {}", e))?;
                    return Ok(());
                }
            }

            Command::new(exe_path)
                .args(&valid_paths)
                .spawn()
                .map_err(|e| format!("Impossible de lancer « {} » : {}", app.name, e))?;
            Ok(())
        }
        "system_default" => {
            #[cfg(target_os = "windows")]
            {
                for vp in &valid_paths {
                    shell_open_path(vp)?;
                }
            }
            Ok(())
        }
        other => Err(format!("Type d'application inconnu : {}", other)),
    }
}

/// Ouvre un fichier avec son application associée, comme un double-clic dans l'Explorateur.
/// Passe par `ShellExecuteW` (et non `cmd /C start`) : le nom du fichier n'est jamais
/// interprété comme une commande (`&`, `^`, `%`… sont autorisés par Windows dans les noms).
#[cfg(target_os = "windows")]
pub fn shell_open_path(path: &str) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file = HSTRING::from(path);
    let verb = HSTRING::from("open");
    unsafe {
        // COM requis par certains gestionnaires d'ouverture ; S_FALSE / RPC_E_CHANGED_MODE = déjà initialisé.
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let res = ShellExecuteW(
            None,
            &verb,
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if hr.is_ok() {
            CoUninitialize();
        }
        // ShellExecuteW renvoie une valeur > 32 en cas de succès.
        let code = res.0 as isize;
        if code <= 32 {
            return Err(format!("Ouverture impossible (code Windows {}) : {}", code, path));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn shell_open_path(_path: &str) -> Result<(), String> {
    Err("Ouverture par l'application par défaut disponible uniquement sous Windows.".to_string())
}

#[cfg(target_os = "windows")]
fn is_uwp_class_registered(class_name: &str) -> bool {
    if class_name.is_empty() {
        return false;
    }
    win_uwp::reg_class_exists(class_name)
}

#[cfg(not(target_os = "windows"))]
fn is_uwp_class_registered(_class_name: &str) -> bool {
    false
}

#[cfg(target_os = "windows")]
mod win_uwp {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const HKEY_CLASSES_ROOT: isize = 0x80000000u32 as i32 as isize;
    const KEY_READ: u32 = 0x20019;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;
    const CLSCTX_ALL: u32 = 0x17;

    const CLSID_APPLICATION_ACTIVATION_MANAGER: GUID = GUID {
        data1: 0x45BA127D,
        data2: 0x10A8,
        data3: 0x46EA,
        data4: [0x8A, 0xB7, 0x56, 0xEA, 0x90, 0x78, 0x94, 0x3C],
    };

    const IID_IAPPLICATION_ACTIVATION_MANAGER: GUID = GUID {
        data1: 0x2E941141,
        data2: 0x7F97,
        data3: 0x4756,
        data4: [0xBA, 0x1D, 0x9D, 0xEC, 0xDE, 0x89, 0x4A, 0x3D],
    };

    const IID_ISHELL_ITEM: GUID = GUID {
        data1: 0x43826D1E,
        data2: 0xE718,
        data3: 0x42EE,
        data4: [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE],
    };

    const IID_ISHELL_ITEM_ARRAY: GUID = GUID {
        data1: 0xB63EA76D,
        data2: 0x1F85,
        data3: 0x456F,
        data4: [0xA1, 0x9C, 0x48, 0x15, 0x9E, 0xFA, 0x85, 0x8B],
    };

    #[repr(C)]
    struct IUnknownVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    #[repr(C)]
    struct IUnknownObj {
        vtbl: *const IUnknownVtbl,
    }

    #[repr(C)]
    struct IApplicationActivationManagerVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        activate_application: unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *const u16,
            u32,
            *mut u32,
        ) -> i32,
        activate_for_file: unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *mut c_void,
            *const u16,
            *mut u32,
        ) -> i32,
        activate_for_protocol:
            unsafe extern "system" fn(*mut c_void, *const u16, *mut c_void, *mut u32) -> i32,
    }

    #[repr(C)]
    struct IApplicationActivationManagerObj {
        vtbl: *const IApplicationActivationManagerVtbl,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hKey: isize,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut isize,
        ) -> i32;
        fn RegCloseKey(hKey: isize) -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const GUID,
            pUnkOuter: *mut c_void,
            dwClsContext: u32,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHCreateItemFromParsingName(
            pszPath: *const u16,
            pbc: *mut c_void,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn SHCreateShellItemArrayFromShellItem(
            psi: *mut c_void,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn release_com(ptr: *mut c_void) {
        if !ptr.is_null() {
            let obj = ptr as *mut IUnknownObj;
            ((*(*obj).vtbl).release)(ptr);
        }
    }

    pub fn reg_class_exists(subkey: &str) -> bool {
        unsafe {
            let wide = to_wide(subkey);
            let mut hkey: isize = 0;
            let status = RegOpenKeyExW(HKEY_CLASSES_ROOT, wide.as_ptr(), 0, KEY_READ, &mut hkey);
            if status == 0 {
                RegCloseKey(hkey);
                true
            } else {
                false
            }
        }
    }

    pub fn activate_uwp_for_files(aumid: &str, file_paths: &[String]) -> Result<(), String> {
        unsafe {
            let hr_init = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = hr_init >= 0;
            if hr_init < 0 && hr_init != RPC_E_CHANGED_MODE {
                return Err(format!("Initialisation COM impossible (0x{:08X})", hr_init as u32));
            }

            let res = (|| -> Result<(), String> {
                let mut act_mgr: *mut c_void = ptr::null_mut();
                let hr = CoCreateInstance(
                    &CLSID_APPLICATION_ACTIVATION_MANAGER,
                    ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_IAPPLICATION_ACTIVATION_MANAGER,
                    &mut act_mgr,
                );
                if hr < 0 || act_mgr.is_null() {
                    return Err(format!(
                        "Gestionnaire d'activation Windows Store indisponible (0x{:08X})",
                        hr as u32
                    ));
                }

                let aumid_w = to_wide(aumid);
                let verb_w = to_wide("Open");

                for path in file_paths {
                    let path_w = to_wide(path);
                    let mut shell_item: *mut c_void = ptr::null_mut();
                    let hr_item = SHCreateItemFromParsingName(
                        path_w.as_ptr(),
                        ptr::null_mut(),
                        &IID_ISHELL_ITEM,
                        &mut shell_item,
                    );
                    if hr_item < 0 || shell_item.is_null() {
                        release_com(act_mgr);
                        return Err(format!(
                            "Impossible de préparer le fichier pour 3D Builder (0x{:08X})",
                            hr_item as u32
                        ));
                    }

                    let mut item_array: *mut c_void = ptr::null_mut();
                    let hr_arr = SHCreateShellItemArrayFromShellItem(
                        shell_item,
                        &IID_ISHELL_ITEM_ARRAY,
                        &mut item_array,
                    );
                    release_com(shell_item);
                    if hr_arr < 0 || item_array.is_null() {
                        release_com(act_mgr);
                        return Err(format!(
                            "Erreur ShellItemArray Windows (0x{:08X})",
                            hr_arr as u32
                        ));
                    }

                    let mut pid: u32 = 0;
                    let mgr_obj = act_mgr as *mut IApplicationActivationManagerObj;
                    let hr_act = ((*(*mgr_obj).vtbl).activate_for_file)(
                        act_mgr,
                        aumid_w.as_ptr(),
                        item_array,
                        verb_w.as_ptr(),
                        &mut pid,
                    );
                    release_com(item_array);

                    if hr_act < 0 {
                        release_com(act_mgr);
                        return Err(format!(
                            "Lancement de l'application Windows Store refusé (0x{:08X})",
                            hr_act as u32
                        ));
                    }
                }

                release_com(act_mgr);
                Ok(())
            })();

            if should_uninit {
                CoUninitialize();
            }
            res
        }
    }
}
