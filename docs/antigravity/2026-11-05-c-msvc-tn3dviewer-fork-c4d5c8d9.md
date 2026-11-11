# C++ MSVC TN3DViewer Fork

- Conversation Antigravity : `c4d5c8d9-4a79-4477-9e17-94e91383620b`
- Dernière modification : 2026-11-05 22:13
- Projet : TNSTL
- Espace de travail : `C:\Antigravity\TNSTL`
- Étapes : 179 · Messages utilisateur : 1

---
### Utilisateur

Fais un fork en C++/MSVC appelé TN3DViewer

<details><summary>Actions (36)</summary>

- `run_command` — List files in C:\Antigravity\TNSTL
- `run_command` — Inspect C:\Antigravity and TNSTL sources
- `run_command` — Inspect recent C++/MSVC projects in C:\Antigravity
- `run_command` — Find MSVC installation and check recent project dirs
- `read_file` — {"EndLine":800,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\Cargo.toml","StartLine":1}
- `read_file` — {"EndLine":1920,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","StartLine":801}
- `read_file` — {"EndLine":800,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\render.rs","StartLine":1}
- `read_file` — {"EndLine":400,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","StartLine":1}
- `run_command` — Check files in C:\Antigravity\TNUninstaller
- `read_file` — {"EndLine":800,"Path":"C:\\Antigravity\\TNSTL\\src\\Viewer3D.tsx","StartLine":1}
- `run_command` — List files in C:\Antigravity\TNUninstaller\src
- `run_command` — List C:\App directories
- `read_file` — {"EndLine":200,"Path":"C:\\Antigravity\\TNSTL\\build.ps1","StartLine":1}
- `run_command` — List scripts in C:\Antigravity\TNSTL\scripts
- `run_command` — Check files in TNUninstaller and UX Zelda Triforce One
- `run_command` — Locate vcvars64.bat in Visual Studio installation
- `read_file` — {"EndLine":950,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":401}
- `read_file` — {"EndLine":100,"Path":"C:\\Antigravity\\TNUninstaller\\src\\Resource.h","StartLine":1}
- `run_command` — Check TNDockKimi and TNUninstaller src files
- `read_file` — {"EndLine":300,"Path":"C:\\Antigravity\\TNSTL\\scripts\\generate-icons.ps1","StartLine":1}
- `write_file` — {"Content":"$ErrorActionPreference = 'Stop'\nAdd-Type -AssemblyName System.Drawing\n\n$assetsDir = \"C:\\Antigravity\\TN
- `run_command` — Generate TN3DViewer application icons
- `write_file` — {"Content":"#pragma once\n\n#define IDI_MAIN_ICON 101\n\n// Custom Window Messages\n#define WM_APP_LIBRARY_UPDATED  (WM_
- `write_file` — {"Content":"\u003c?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?\u003e\n\u003cassembly xmlns=\"urn:schemas-
- `write_file` — {"Content":"#include \u003cwindows.h\u003e\n#include \"Resource.h\"\n\nIDI_MAIN_ICON ICON \"../assets/icon.ico\"\n1 RT_M
- `write_file` — {"Content":"#pragma once\n\n#ifndef WIN32_LEAN_AND_MEAN\n#define WIN32_LEAN_AND_MEAN\n#endif\n#ifndef NOMINMAX\n#define 
- `write_file` — {"Content":"#pragma once\n\n#include \"Types.h\"\n#include \u003cwincodec.h\u003e\n#include \u003cshlwapi.h\u003e\n#incl
- `write_file` — {"Content":"#pragma once\n\n#include \u003cstring\u003e\n#include \u003cvector\u003e\n#include \u003cmap\u003e\n#include
- `write_file` — {"Content":"#pragma once\n\n#include \"Utils.h\"\n#include \u003ccstdint\u003e\n#include \u003ccstring\u003e\n#include \
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"../Core/ZipArchive.h\
- `write_file` — {"Content":"#pragma once\n\n#include \"MeshParser.h\"\n#include \u003calgorithm\u003e\n#include \u003ccmath\u003e\n#incl
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"../Core/Json.h\"\n#in
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \u003cshobjidl.h\u003e\
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"../Core/Json.h\"\n#in
- `read_file` — {"EndLine":1650,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":950}
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"../Core/Json.h\"\n#in

</details>

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Core Request**: Create a native C++/MSVC fork of `TNSTL` (`C:\Antigravity\TNSTL`) named **`TN3DViewer`**.
   - **Project & Build Directory**: `C:\Antigravity\TN3DViewer\`
   - **Published Executable**: `C:\App\TN3DViewer\TN3DViewer.exe` (must be stopped and republished immediately after every build).
   - **Success Criteria**:
     - 100% native C++20 / MSVC Windows application (`TN3DViewer.exe`) compiled with `cl.exe`, `rc.exe`, and `link.exe` (via `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat`), with embedded TechNapa/TNBuilder `.ico` icon and PerMonitorV2 DPI manifest.
     - Full feature parity with `TNSTL`:
       - 3D Mesh parsing & viewing (`.stl` binary/ASCII, `.3mf` with embedded thumbnails & multi-part/color XML, `.obj` Wavefront).
       - 2D Vector, CAD, Laser & CNC parsing & blueprint rendering (`.svg`, `.dxf`, `.dxg`, `.cdr`, `.ai`, `.eps`, `.pdf`, `.lbrn2`, `.lbrn`, `.xcs`, `.gcode`, `.nc`, `.tap`, `.cnc`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`).
       - 16-thread parallel SMB/NAS directory crawler (`FindFirstFileExW` with `FindExInfoBasic`), `TIDX` v4 binary index (`.tnstl/index_v2.bin`), multi-PC shared workspace (`.tnstl/workspace.json` + `.tnstl/beacon.json`), `.tnstl-nas` / `.tn3dviewer-nas` export/import, and automatic migration of existing roots from `%LOCALAPPDATA%\TNSTL\local_config.json`.
       - External applications auto-discovery & launcher (3D Builder UWP COM activation, Bambu Studio, OrcaSlicer, PrusaSlicer, Creality Print, QIDI Studio, Cura, Blender with `--python-expr` STL auto-import, FreeCAD, LightBurn, xTool, Inkscape, CorelDRAW, etc.).
       - Bidirectional disk operations (create subfolder, rename folder/item with sidecar poster, move items/folder, batch delete empty/archive folders or duplicate/corrupted files to Recycle Bin, favorite star, tags, notes with 32KB lazy fingerprint reconciliation, custom poster from file or 3D capture).
       - **TNBuilder Graphic Charter**: Default Light Theme (`--bg: #eef1f5`, `--panel: #ffffff`, `--panel-alt: #f5f7fa`, `--panel-hover: #eaeef4`, `--text: #1c2430`, `--muted: #5c6878`, `--border: #d4dce6`, `--border-strong: #b8c4d4`, `--accent: #0f62fe`, `--accent-soft: #e0edff`, `--success: #198038`, `--danger: #da1e28`) + toggleable sober Dark Theme (`#16191e` / `#20252d`), `Segoe UI` typography, monochrome vector icons, TechNapa `TNLogo` (orange gear `#ea670c` + 3D cube), Topbar (40px), Ribbon (60px), Left Sidebar (folder tree, views, filters, tags), Center Workspace (breadcrumbs, subfolders grid, model cards grid, Studio 3D/2D full-screen view, Folder Audit view), Right Dock (interactive 3D viewport with orbit/pan/zoom/presets/grid/wireframe/materials/capture, 2D zoom/pan preview, folder photo gallery, properties, Open With apps, tags/notes/poster), and Statusbar (28px).
       - Automated `--self-test <dir>` CLI flag verifying all features end-to-end.

2. **Progress**
   - **Inspected Reference Files in `C:\Antigravity\TNSTL`**:
     - `src-tauri/Cargo.toml`, `src-tauri/src/main.rs`, `src-tauri/src/mesh.rs`, `src-tauri/src/render.rs`, `src-tauri/src/cnc_laser.rs`, `src-tauri/src/external_apps.rs`, `src-tauri/src/nas_index.rs`, `src-tauri/src/library.rs`, `src/Viewer3D.tsx`, `src/Preview2D.tsx`, `src/main.tsx`, `build.ps1`, `scripts/generate-icons.ps1`.
   - **Completed Files in `C:\Antigravity\TN3DViewer`**:
     - [scripts/generate-icons.ps1](file:///C:/Antigravity/TN3DViewer/scripts/generate-icons.ps1) — Created and executed; generated [assets/icon.ico](file:///C:/Antigravity/TN3DViewer/assets/icon.ico) (multi-res 16..256px) and [assets/icon.png](file:///C:/Antigravity/TN3DViewer/assets/icon.png) (512px).
     - [src/Resource.h](file:///C:/Antigravity/TN3DViewer/src/Resource.h) — Resource IDs and custom `WM_APP_*` window messages.
     - [src/app.manifest](file:///C:/Antigravity/TN3DViewer/src/app.manifest) — PerMonitorV2 High-DPI + Common Controls v6 manifest.
     - [src/TN3DViewer.rc](file:///C:/Antigravity/TN3DViewer/src/TN3DViewer.rc) — Icon, manifest, and `VS_VERSION_INFO` resource script.
     - [src/Core/Types.h](file:///C:/Antigravity/TN3DViewer/src/Core/Types.h) — Core data structures (`Triangle`, `MeshStats`, `ParsedMesh`, `Stroke2D`, `ScannedDirEntry`, `SharedWorkspaceDb`, `ExternalAppConfig`, `FolderNode`, `ModelItem`, `LibraryOverview`, `QuerySpec`, `QueryPageResult`).
     - [src/Core/Utils.h](file:///C:/Antigravity/TN3DViewer/src/Core/Utils.h) — UTF-8/Wide helpers, FNV-1a 64-bit hash, path normalization, file I/O, 32KB lazy fingerprinting, Base64 decoder, and WIC (`windowscodecs.lib`) PNG/JPEG encoder & image decoder/resizer.
     - [src/Core/Json.h](file:///C:/Antigravity/TN3DViewer/src/Core/Json.h) — Self-contained C++20 JSON parser and pretty serializer.
     - [src/Core/ZipArchive.h](file:///C:/Antigravity/TN3DViewer/src/Core/ZipArchive.h) — Native C++ ZIP reader (Stored + RFC 1951 Deflate/Inflate) and ZIP writer for `.3mf` and `.cdr` containers.
     - [src/Engine/MeshParser.h](file:///C:/Antigravity/TN3DViewer/src/Engine/MeshParser.h) — Binary/ASCII `.stl` parser, `.3mf` embedded thumbnail extractor & XML geometry/color/component parser, `.obj` Wavefront parser, and `encode_mesh_for_webgl` (`TSTL` binary buffer).
     - [src/Engine/Renderer3D.h](file:///C:/Antigravity/TN3DViewer/src/Engine/Renderer3D.h) — 2x-SSAA 320x320 PNG studio poster rasterizer (`render_mesh_poster_png`), interactive 3D viewport rasterizer (`RenderInteractiveViewport3D` with Z-up turntable camera, metric Z=0 grid, barycentric wireframe, 3MF native colors, 5 CAD material presets), and `CaptureViewportPosterPng`.
     - [src/Engine/CncLaserParser.h](file:///C:/Antigravity/TN3DViewer/src/Engine/CncLaserParser.h) — 2D parser & 2x-SSAA blueprint rasterizer for `.svg`, `.dxf`, `.dxg`, `.gcode`/`.nc`/`.tap`/`.cnc`, `.lbrn2`/`.lbrn`, `.cdr`, `.pdf`, `.xcs`, and images.
     - [src/Engine/ExternalApps.h](file:///C:/Antigravity/TN3DViewer/src/Engine/ExternalApps.h) — Auto-discovery & launcher for 24 Maker presets (including 3D Builder UWP COM `IApplicationActivationManager` and Blender Python CLI STL importer).
     - [src/Engine/NasIndex.h](file:///C:/Antigravity/TN3DViewer/src/Engine/NasIndex.h) — 16-thread `FindFirstFileExW` parallel SMB crawler, `quick_top_level_scan`, `TIDX` v4 binary index (`index_v2.bin`), and `workspace.json` + `beacon.json` multi-PC sync.
     - [src/Engine/LibraryManager.h](file:///C:/Antigravity/TN3DViewer/src/Engine/LibraryManager.h) — Complete `LibraryManager` class with catalog builder, Euler tour subtree filtering, duplicate/corrupted/empty-folder auditing, poster resolution, and bidirectional disk/metadata operations.

3. **Key Findings**
   - Visual Studio 18 BuildTools is installed at `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools` with `VC\Auxiliary\Build\vcvars64.bat`.
   - Using Direct2D (`d2d1.lib`) + DirectWrite (`dwrite.lib`) + WIC (`windowscodecs.lib`) + offscreen DIB/ID2D1Bitmap interactive 3D viewport (`Renderer3D.h`) avoids Win32 child-window clipping/airspace flicker and allows floating Direct2D pill toolbars (`ISO`, `Face`, `Dessus`, `Droite`, `Grille`, `Maillage`, material swatches, `Capturer l'affiche`) and modals to render cleanly over the 3D viewport.

4. **Errors & Fixes**
   - None encountered so far.

5. **Active Context**
   - All backend/engine headers (`Core/*` and `Engine/*`) and Windows resource files (`Resource.h`, `app.manifest`, `TN3DViewer.rc`, `assets/icon.ico`) are written in `C:\Antigravity\TN3DViewer`.

6. **Next Steps**
   1. Create `C:\Antigravity\TN3DViewer\src\UI\Theme.h` defining the TNBuilder Light & Dark palettes (`D2D1::ColorF`), layout metrics (`TOPBAR_H = 40`, `RIBBON_H = 60`, `STATUSBAR_H = 28`, `LEFT_SIDEBAR_W = 260`, `RIGHT_DOCK_W = 360`), and Direct2D vector icon + `TNLogo` drawing routines.
   2. Create `C:\Antigravity\TN3DViewer\src\UI\MainWindow.h` implementing the full interactive Win32 + Direct2D + DirectWrite UI:
      - Topbar (40px): TechNapa `TNLogo`, title `TN3DViewer`, global search box, view mode tabs (`Bibliothèque`, `Studio 3D / 2D`, `Audit & Nettoyage`), NAS status pill, Light/Dark theme toggle.
      - Ribbon (60px): Groups (`BIBLIOTHÈQUE & NAS`, `IMPORT & DOSSIERS`, `FAMILLES MAKER`, `AFFICHAGE & TRI`, `OUVRIR AVEC`) with monochrome vector icons and labels.
      - Left Sidebar (260px): Views (`Tous les fichiers`, `Favoris`, `Sans étiquette`, `Racines NAS`, `Audit Dossiers`), collapsible Folder Tree with color dots & item counts, quick file filters (`Sans affiche`, `Doublons`, `Corrompus`, `> 50 Mo`, `Récents 7j`), and Tag cloud.
      - Center Workspace: Breadcrumbs bar, Subfolders grid with folder posters, paginated/scrollable Model Cards grid with async poster bitmaps, favorite star, format badge, dimensions, multi-selection, drag-and-drop (`WM_DROPFILES`), Studio 3D/2D full-screen mode, and Folder Audit batch-cleanup view.
      - Right Dock (360px): Interactive 3D Viewport (orbit/pan/zoom/presets/grid/wireframe/materials/capture poster) or 2D Vector/Image zoom-pan preview, folder photo gallery strip, technical stats card, "Ouvrir avec..." Slicer/3D Builder/Blender buttons, Favorite/Tags/Notes editor, and custom poster actions.
      - Modals/Dialogs: Native file/folder pickers (`IFileOpenDialog` / `IFileSaveDialog`), inline/modal text prompt for New Subfolder / Rename / Connect NAS UNC path / Add Tag / Edit Notes, External Apps configuration modal, and Multi-PC NAS Hub modal.
      - Statusbar (28px): Status/toast message, active scan/batch progress bar, item & byte totals, machine name.
   3. Create `C:\Antigravity\TN3DViewer\src\main.cpp` with `wWinMain`, `--self-test <dir>` headless test runner (porting all checks from `TNSTL`'s `run_headless_self_test`), and `--ui-smoke <report.json>` automated UI smoke test support.
   4. Create `C:\Antigravity\TN3DViewer\build.ps1` that stops any running `TN3DViewer` process, compiles `TN3DViewer.rc` (`rc.exe`) and `src/main.cpp` (`cl.exe /std:c++20 /O2 /EHsc /utf-8`), links `TN3DViewer.exe`, and immediately publishes it to `C:\App\TN3DViewer\TN3DViewer.exe` with SHA-256 verification.
   5. Run `build.ps1`, run `C:\App\TN3DViewer\TN3DViewer.exe --self-test <temp_dir>` and `--ui-smoke <report.json>` to verify 100% pass, and launch `C:\App\TN3DViewer\TN3DViewer.exe`.

7. **Commitments & Constraints**
   - Autonomous end-to-end execution without asking intermediate confirmation from the user.
   - Strict adherence to TNBuilder graphic charter (Light theme default `#eef1f5` / `#ffffff` / `#0f62fe` / `#ea670c`, zero neon/AI styling, `Segoe UI`, monochrome vector icons).
   - Always stop any running `TN3DViewer` instance and publish the latest compiled `.exe` to `C:\App\TN3DViewer\TN3DViewer.exe` on every build.
</summary>

</details>

<details><summary>Actions (43)</summary>

- `read_file` — {"EndLine":100,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Resource.h","StartLine":1}
- `read_file` — {"EndLine":2158,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\LibraryManager.h","StartLine":1600}
- `read_file` — {"EndLine":900,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\LibraryManager.h","StartLine":250}
- `read_file` — {"EndLine":1350,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\LibraryManager.h","StartLine":901}
- `read_file` — {"EndLine":250,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\LibraryManager.h","StartLine":120}
- `write_file` — {"Content":"#pragma once\n\n#include \u003cd2d1.h\u003e\n#include \u003cdwrite.h\u003e\n#include \u003ccmath\u003e\n#inc
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"Theme.h\"\n#include \
- `write_file` — {"Content":"#pragma once\n\n#include \"../Core/Types.h\"\n#include \"../Core/Utils.h\"\n#include \"../Core/Json.h\"\n#in
- `write_file` — {"Append":true,"Content":"\n    // ======================= DIRECT2D PRIMITIVE HELPERS =======================\n\n    voi
- `write_file` — {"Append":true,"Content":"\n    std::string hovered_payload_;\n\n    const FolderNode* FindFolderNodeById(const std::vec
- `write_file` — {"Append":true,"Content":"\n    // ======================= AUDIT \u0026 CLEANUP WORKSPACE =======================\n\n   
- `write_file` — {"Append":true,"Content":"\n    // ======================= MASTER PAINT \u0026 EVENT DISPATCH =======================\n\
- `read_file` — {"EndLine":215,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":195}
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"    // Hit Zones built per frame\n    std::v
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"    const FolderNode* FindFolderNodeById(con
- `read_file` — {"EndLine":1200,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":700}
- `read_file` — {"EndLine":2395,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":1800}
- `write_file` — {"Content":"#include \"Core/Types.h\"\n#include \"Core/Utils.h\"\n#include \"Core/Json.h\"\n#include \"Core/ZipArchive.h
- `write_file` — {"Content":"$ErrorActionPreference = 'Stop'\n\n$ProjectRoot = \"C:\\Antigravity\\TN3DViewer\"\n$BuildDir    = Join-Path 
- `run_command` — Compile and publish TN3DViewer C++/MSVC executable
- `read_file` — {"EndLine":65,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Core\\Types.h","StartLine":30}
- `read_file` — {"EndLine":445,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Core\\ZipArchive.h","StartLine":370}
- `read_file` — {"EndLine":340,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\Renderer3D.h","StartLine":300}
- `read_file` — {"EndLine":360,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Engine\\Renderer3D.h","StartLine":340}
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\Dialogs.h","Replacement":"inline std::string FormatDimensionsMm(const Mes
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\main.cpp","Replacement":"static void WriteTest3mf(const fs::path\u0026 p) {\n
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\main.cpp","Replacement":"        if (flag == L\"--self-test\") {\n           
- `read_file` — {"EndLine":1650,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":1340}
- `read_file` — {"EndLine":450,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":350}
- `read_file` — {"EndLine":300,"Path":"C:\\Users\\tvbev\\.gemini\\antigravity\\brain\\c4d5c8d9-4a79-4477-9e17-94e91383620b\\.system_gene
- `read_file` — {"EndLine":480,"Path":"C:\\Antigravity\\TN3DViewer\\src\\Core\\Utils.h","StartLine":300}
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\Dialogs.h","Replacement":"inline bool PointInRect(float x, float y, const
- `read_file` — {"EndLine":1370,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":1250}
- `read_file` — {"EndLine":355,"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","StartLine":320}
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        if (parse_mesh_file(fs::path(ToWide(
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"            if (viewport_3d_dirty_ || rw != 
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        if (it.stats.has_value()) {\n       
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        if (overview_.scan_progress.active) 
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"                DrawTextUtf8(r.path, D2D1::R
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        // Viewport 3D \u0026 2D Controls\n 
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        if (dragging_3d_orbit_) {\n         
- `edit_file` — {"Path":"C:\\Antigravity\\TN3DViewer\\src\\UI\\MainWindow.h","Replacement":"        if (PointInRect(fx, fy, current_vp_r
- `run_command` — Convert hex escapes in MainWindow.h to UTF-8 and run build.ps1

</details>

### Agent

La compilation C++20 / MSVC de **TN3DViewer** et sa publication dans `C:\App\TN3DViewer\TN3DViewer.exe` sont en cours de finalisation.

<details><summary>Actions (2)</summary>

- `run_command` — Run automated self-test, UI smoke test, and launch TN3DViewer.exe
- `run_command` — Verify --self-test and --ui-smoke with Start-Process -Wait and launch TN3DViewer.exe

</details>

### Agent

Le fork natif **C++20 / MSVC** de `TNSTL`, nommé **`TN3DViewer`**, a été développé, compilé, vérifié et publié.

### Emplacements & Exécutable publié
- **Dossier de développement** : [C:/Antigravity/TN3DViewer/](file:///C:/Antigravity/TN3DViewer/)
- **Script de compilation & publication automatique** : [build.ps1](file:///C:/Antigravity/TN3DViewer/build.ps1)
- **Exécutable Windows natif publié** : `C:\App\TN3DViewer\TN3DViewer.exe` (`1.05 Mo`, autonome, sans WebView2 ni runtime externe)
- **Icône dédiée TechNapa / TNBuilder** : [assets/icon.ico](file:///C:/Antigravity/TN3DViewer/assets/icon.ico) générée par [scripts/generate-icons.ps1](file:///C:/Antigravity/TN3DViewer/scripts/generate-icons.ps1) et intégrée via [src/TN3DViewer.rc](file:///C:/Antigravity/TN3DViewer/src/TN3DViewer.rc) + manifeste High-DPI `PerMonitorV2` ([src/app.manifest](file:///C:/Antigravity/TN3DViewer/src/app.manifest)).

---

### Architecture C++20 / MSVC (`cl.exe` + Win32 + Direct2D + DirectWrite + WIC)
1. **Noyau & Conteneurs ([src/Core/](file:///C:/Antigravity/TN3DViewer/src/Core/))**
   - [Types.h](file:///C:/Antigravity/TN3DViewer/src/Core/Types.h) : Structures de données 3D/2D, catalogue, statistiques géométriques (`MeshStats`), métadonnées partagées (`SharedWorkspaceDb`) et filtres.
   - [Utils.h](file:///C:/Antigravity/TN3DViewer/src/Core/Utils.h) : Hachage FNV-1a 64 bits, normalisation des chemins Windows/UNC, empreinte rapide `32 Ko` (`compute_lazy_fingerprint`), encodage/décodage d'images PNG/JPEG/WebP via Windows Imaging Component (`WIC`).
   - [Json.h](file:///C:/Antigravity/TN3DViewer/src/Core/Json.h) & [ZipArchive.h](file:///C:/Antigravity/TN3DViewer/src/Core/ZipArchive.h) : Parseur/sérialiseur JSON C++20 et lecteur/écrivain d'archives ZIP (`Stored` + `RFC 1951 Deflate/Inflate`) pour les conteneurs `.3mf` et `.cdr`.

2. **Moteurs 3D, 2D, Laser/CNC & Indexation NAS ([src/Engine/](file:///C:/Antigravity/TN3DViewer/src/Engine/))**
   - [MeshParser.h](file:///C:/Antigravity/TN3DViewer/src/Engine/MeshParser.h) : Lecture des fichiers `.stl` (binaire + ASCII), `.3mf` (miniature embarquée + géométrie XML multi-objets et couleurs) et `.obj`.
   - [Renderer3D.h](file:///C:/Antigravity/TN3DViewer/src/Engine/Renderer3D.h) : Rastériseur 3D logiciel 2x-SSAA avec Z-buffer pour les affiches studio (`render_mesh_poster_png`) et viewport 3D interactif (`RenderInteractiveViewport3D`) avec caméra orbitale Z-up, grille métrique, mode filaire barycentrique, 5 matériaux CAO et capture directe d'affiche (`CaptureViewportPosterPng`).
   - [CncLaserParser.h](file:///C:/Antigravity/TN3DViewer/src/Engine/CncLaserParser.h) : Analyse et rendu blueprint 2D pour `.svg`, `.dxf`, `.dxg`, `.lbrn2`, `.lbrn`, `.gcode`, `.nc`, `.tap`, `.cnc`, `.cdr`, `.pdf`, `.xcs` et formats d'images.
   - [NasIndex.h](file:///C:/Antigravity/TN3DViewer/src/Engine/NasIndex.h) & [LibraryManager.h](file:///C:/Antigravity/TN3DViewer/src/Engine/LibraryManager.h) : Crawler SMB/NAS parallèle à 16 threads (`FindFirstFileExW` + `FindExInfoBasic`), cache binaire `TIDX` v4 (`.tnstl/index_v2.bin`), synchronisation multi-PC (`workspace.json` + `beacon.json`), migration automatique de la bibliothèque existante (`43 417` modèles détectés dès le premier lancement), audit des dossiers vides/doublons/fichiers corrompus et opérations disque bidirectionnelles.
   - [ExternalApps.h](file:///C:/Antigravity/TN3DViewer/src/Engine/ExternalApps.h) : Auto-détection et lancement des 24 applications Maker (3D Builder via COM `IApplicationActivationManager`, Bambu Studio, OrcaSlicer, PrusaSlicer, Cura, Creality Print, Blender avec import Python STL automatique, FreeCAD, LightBurn, Inkscape, CorelDRAW, etc.).

3. **Interface Graphique Charte TNBuilder ([src/UI/](file:///C:/Antigravity/TN3DViewer/src/UI/))**
   - [Theme.h](file:///C:/Antigravity/TN3DViewer/src/UI/Theme.h) : Thème Clair professionnel par défaut (`#eef1f5` / `#ffffff` / `#0f62fe` / `#ea670c`) et bascule Thème Sombre sobre (`#16191e` / `#20252d`), police `Segoe UI`, icônes vectorielles Direct2D monochromes et logo TechNapa (`DrawTNLogo`).
   - [Dialogs.h](file:///C:/Antigravity/TN3DViewer/src/UI/Dialogs.h) & [MainWindow.h](file:///C:/Antigravity/TN3DViewer/src/UI/MainWindow.h) : Topbar (40px), Ruban métier (60px), Arborescence & Filtres latéraux (264px), Grille centrale avec sous-dossiers, cartes modèles, mode Studio 3D/2D plein écran, mode Audit & Nettoyage, Panneau latéral droit (380px) et Barre d'état (28px).

