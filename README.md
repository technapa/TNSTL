<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" alt="TNSTL icon">
</p>

<h1 align="center">TNSTL</h1>

<p align="center">
  <b>Fast, two-way library for 3D printing, laser engraving and CNC files</b><br>
  <i>Bibliothèque rapide et bidirectionnelle pour fichiers d'impression 3D, de gravure laser et de CNC</i>
</p>

<p align="center">
  <a href="#english">English</a> · <a href="#français">Français</a>
</p>

<p align="center">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%2F11-0f62fe">
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24c8db">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-b7410e">
  <img alt="React" src="https://img.shields.io/badge/React-19-61dafb">
  <img alt="Version" src="https://img.shields.io/badge/version-1.0.0-555">
</p>

---

## English

### What is TNSTL?

TNSTL is a Windows desktop app that turns folders of maker files into a visual library. It indexes STL, 3MF, vector, laser and G-code files on local disks and on a NAS, shows a poster (thumbnail) for each file, and lets you preview, sort, tag and move them. You can then drag any file straight into your slicer or laser software.

"Two-way" means the library always matches the disk. Changes made in TNSTL (rename, move, new folder, delete) happen on the real files. Changes made outside TNSTL (in Explorer, from another PC on the NAS) show up in TNSTL through a file watcher.

### Features

**Library and indexing**
- Add several root folders: local drives, USB drives, network shares or NAS paths.
- Parallel indexing in Rust (`rayon`, multiple threads). Built for libraries of 10,000 to 100,000 files.
- Shared index stored in each root (`<root>/.tnstl/`). A second PC on the same NAS reuses the index and posters instead of rebuilding them. Startup reads the saved index in about 40 ms.
- Live sync with the disk (`notify` file watcher).
- Export and import a NAS configuration to set up another workstation quickly.
- Duplicate detection.

**Posters and previews**
- Poster grid with thousands of cards, virtualized for smooth scrolling.
- Posters come from the best available source: a sidecar image next to the file, the thumbnail embedded in a 3MF, a 3D render of the mesh, an SVG render, a 2D toolpath trace, an embedded image, or the image itself.
- Background poster generation, cached on the NAS and mirrored on the local SSD.
- Interactive 3D viewer written directly in WebGL2 (no three.js). Large meshes are decimated to stay fluid.
- 2D preview for SVG, DXF and G-code toolpaths. Built-in PDF viewer.
- Set a custom poster: pick an image, capture the current 3D view, or reset.

**Organization**
- Folder tree in the sidebar: create, rename, move (drag and drop or "Move to" menu), color, delete.
- Files: rename, move to another folder, delete. On a local disk, deleted items go to the Windows Recycle Bin. On a NAS share, they go to the NAS recycle bin (`#recycle`) when it is enabled; otherwise TNSTL asks before deleting permanently.
- Favorites, tags and notes for each file.
- Search and filter by family (3D, vector, CNC/laser, documents, images) with pill filters.
- Multi-selection with Ctrl+click and Shift+click, plus a selection bar.
- Import files into a folder, or drop files from Explorer onto the window.

**Windows integration**
- Drag files out of TNSTL into slicers and laser software (native OLE drag and drop).
- "Open with" menu that detects installed apps: Bambu Studio, OrcaSlicer, PrusaSlicer, Cura, Creality Print, Lychee, CHITUBOX, LightBurn, xTool Creative Space, LaserGRBL, Inkscape, Illustrator, CorelDRAW, Blender. You can add any other `.exe` by hand.
- Open in the default app, or show the file in Explorer.

**Interface**
- TN v2 "TN Bibliothèque" design: white top bar, dark status band, navigation sidebar, grey canvas with rounded white cards, `#0f62fe` accent.
- Light theme by default, dark theme available.
- Accent and band colors can be changed in Settings. Text color is picked automatically for readable contrast.
- The window reopens at its last size and position, including on multi-monitor setups.

### Supported formats

| Family | Extensions |
|---|---|
| 3D | `.stl`, `.3mf` |
| Vector | `.svg`, `.dxf`, `.ai`, `.eps`, `.cdr` |
| Laser / CNC | `.lbrn`, `.lbrn2` (LightBurn), `.xcs` (xTool), `.gcode`, `.nc`, `.tap` |
| Documents | `.pdf` |
| Images | `.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp` |

### Architecture

| Layer | Contents |
|---|---|
| Rust engine (`src-tauri/src`) | `library.rs` (indexing, watcher, shared index), `mesh.rs` (STL/3MF parsing and decimation), `cnc_laser.rs` (vector, laser and G-code parsing), `nas_index.rs` (NAS index), `render.rs` (posters), `external_apps.rs` (app detection, "Open with"), `win_drag_single.rs` (Win32 OLE drag out) |
| Custom `tnstl://` protocol | Streams posters, meshes and traces to the WebView without JSON, served from the `rayon` thread pool |
| React 19 UI (`src`) | `main.tsx` (app shell, grid, sidebar, dialogs), `Viewer3D.tsx` (WebGL2), `Preview2D.tsx`, `SettingsDialog.tsx`, `theme.ts` |
| Build | Vite 7 for the front end, Cargo for the native binary |

A detailed review of the technical choices (Tauri vs WPF vs Qt) is in [docs/analyse-framework.md](docs/analyse-framework.md) (French).

### Build from source

Requirements: Windows 10/11 with WebView2, [Node.js](https://nodejs.org/) 20 or later, [Rust](https://rustup.rs/) (stable, MSVC toolchain), Visual Studio Build Tools (C++).

```powershell
git clone https://github.com/technapa/TNSTL.git
cd TNSTL
npm install
```

Development mode (front end with hot reload):

```powershell
npm run dev
```

Release build. The script stops any running TNSTL, builds the front end and the Rust binary, then copies `TNSTL.exe` to `C:\App\TNSTL\` and checks the SHA-256 hash:

```powershell
.\build.ps1
```

Tests:

```powershell
npm test
```

### Project layout

```
TNSTL/
├── src/               React UI (TypeScript)
├── src-tauri/         Rust engine, Tauri config, icons
├── public/            boot-theme.js (theme applied before first paint)
├── tests/             theme and contrast tests
├── scripts/           icon generation
├── docs/              technical analysis, history
├── verify/            verification ledger
└── build.ps1          build and publish script
```

### Status

Version 1.0.0, in active development. Private project by TechNapa.

---

## Français

### Qu'est-ce que TNSTL ?

TNSTL est une application de bureau Windows qui transforme des dossiers de fichiers « maker » en bibliothèque visuelle. Elle indexe les fichiers STL, 3MF, vectoriels, laser et G-code sur les disques locaux et sur un NAS, affiche une affiche (miniature) pour chaque fichier, et permet de les prévisualiser, trier, étiqueter et déplacer. On peut ensuite glisser n'importe quel fichier directement dans son slicer ou son logiciel laser.

« Bidirectionnelle » veut dire que la bibliothèque reste toujours fidèle au disque. Ce qui est fait dans TNSTL (renommer, déplacer, créer un dossier, supprimer) s'applique aux vrais fichiers. Ce qui est fait en dehors (dans l'Explorateur, depuis un autre PC sur le NAS) apparaît dans TNSTL grâce à la surveillance du disque.

### Fonctionnalités

**Bibliothèque et indexation**
- Plusieurs dossiers racines : disques locaux, clés USB, partages réseau ou chemins NAS.
- Indexation parallèle en Rust (`rayon`, plusieurs fils). Prévue pour des bibliothèques de 10 000 à 100 000 fichiers.
- Index partagé enregistré dans chaque racine (`<racine>/.tnstl/`). Un second PC sur le même NAS réutilise l'index et les affiches au lieu de tout recalculer. Le démarrage relit l'index enregistré en environ 40 ms.
- Synchronisation en direct avec le disque (surveillance `notify`).
- Export et import de la configuration NAS pour préparer rapidement un autre poste.
- Détection des doublons.

**Affiches et aperçus**
- Grille d'affiches de plusieurs milliers de cartes, virtualisée pour un défilement fluide.
- Chaque affiche vient de la meilleure source disponible : image posée à côté du fichier, miniature intégrée au 3MF, rendu 3D du maillage, rendu SVG, tracé 2D du parcours d'outil, image intégrée ou l'image elle-même.
- Génération des affiches en arrière-plan, cache sur le NAS et copie sur le SSD local.
- Visionneuse 3D interactive écrite directement en WebGL2 (sans three.js). Les gros maillages sont décimés pour rester fluides.
- Aperçu 2D des SVG, DXF et parcours G-code. Visionneuse PDF intégrée.
- Affiche personnalisée : choisir une image, capturer la vue 3D en cours, ou revenir à l'affiche automatique.

**Organisation**
- Arborescence des dossiers dans la barre latérale : créer, renommer, déplacer (glisser-déposer ou menu « Déplacer vers »), colorer, supprimer.
- Fichiers : renommer, déplacer vers un autre dossier, supprimer. Sur un disque local, les suppressions vont dans la Corbeille de Windows. Sur un partage du NAS, elles vont dans la corbeille du NAS (`#recycle`) si elle est activée ; sinon TNSTL demande confirmation avant de supprimer définitivement.
- Favoris, étiquettes et notes par fichier.
- Recherche et filtres par famille (3D, vectoriel, CNC/laser, documents, images) en pilules.
- Sélection multiple au Ctrl+clic et Maj+clic, avec barre de sélection.
- Import de fichiers dans un dossier, ou dépôt de fichiers depuis l'Explorateur sur la fenêtre.

**Intégration Windows**
- Glisser des fichiers hors de TNSTL vers les slicers et logiciels laser (glisser-déposer OLE natif).
- Menu « Ouvrir avec » qui détecte les applis installées : Bambu Studio, OrcaSlicer, PrusaSlicer, Cura, Creality Print, Lychee, CHITUBOX, LightBurn, xTool Creative Space, LaserGRBL, Inkscape, Illustrator, CorelDRAW, Blender. On peut ajouter n'importe quel autre `.exe` à la main.
- Ouvrir dans l'appli par défaut, ou afficher le fichier dans l'Explorateur.

**Interface**
- Charte TN v2 « TN Bibliothèque » : barre supérieure blanche, bandeau d'état sombre, barre latérale de navigation, canevas gris à cartes blanches arrondies, accent `#0f62fe`.
- Thème clair par défaut, thème sombre disponible.
- Couleurs d'accent et de bandeau réglables dans les Paramètres. La couleur du texte est choisie automatiquement pour rester lisible.
- La fenêtre rouvre à sa dernière taille et position, y compris sur plusieurs écrans.

### Formats pris en charge

| Famille | Extensions |
|---|---|
| 3D | `.stl`, `.3mf` |
| Vectoriel | `.svg`, `.dxf`, `.ai`, `.eps`, `.cdr` |
| Laser / CNC | `.lbrn`, `.lbrn2` (LightBurn), `.xcs` (xTool), `.gcode`, `.nc`, `.tap` |
| Documents | `.pdf` |
| Images | `.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp` |

### Architecture

| Couche | Contenu |
|---|---|
| Moteur Rust (`src-tauri/src`) | `library.rs` (indexation, surveillance, index partagé), `mesh.rs` (lecture et décimation STL/3MF), `cnc_laser.rs` (lecture vectoriel, laser et G-code), `nas_index.rs` (index NAS), `render.rs` (affiches), `external_apps.rs` (détection des applis, « Ouvrir avec »), `win_drag_single.rs` (glisser sortant Win32 OLE) |
| Protocole `tnstl://` | Envoie affiches, maillages et tracés à la WebView sans JSON, servi par le pool de fils `rayon` |
| Interface React 19 (`src`) | `main.tsx` (coquille, grille, barre latérale, fenêtres), `Viewer3D.tsx` (WebGL2), `Preview2D.tsx`, `SettingsDialog.tsx`, `theme.ts` |
| Compilation | Vite 7 pour l'interface, Cargo pour le binaire natif |

L'analyse détaillée des choix techniques (Tauri, WPF ou Qt) est dans [docs/analyse-framework.md](docs/analyse-framework.md).

### Compiler depuis les sources

Prérequis : Windows 10/11 avec WebView2, [Node.js](https://nodejs.org/) 20 ou plus, [Rust](https://rustup.rs/) (stable, chaîne MSVC), Visual Studio Build Tools (C++).

```powershell
git clone https://github.com/technapa/TNSTL.git
cd TNSTL
npm install
```

Mode développement (interface avec rechargement à chaud) :

```powershell
npm run dev
```

Version finale. Le script arrête toute instance de TNSTL, compile l'interface et le binaire Rust, puis copie `TNSTL.exe` dans `C:\App\TNSTL\` et vérifie l'empreinte SHA-256 :

```powershell
.\build.ps1
```

Tests :

```powershell
npm test
```

### Organisation du dépôt

```
TNSTL/
├── src/               interface React (TypeScript)
├── src-tauri/         moteur Rust, config Tauri, icônes
├── public/            boot-theme.js (thème appliqué avant le premier affichage)
├── tests/             tests du thème et du contraste
├── scripts/           génération des icônes
├── docs/              analyse technique, historique
├── verify/            registre de vérification
└── build.ps1          script de compilation et de publication
```

### État du projet

Version 1.0.0, en développement actif. Projet privé de TechNapa.
