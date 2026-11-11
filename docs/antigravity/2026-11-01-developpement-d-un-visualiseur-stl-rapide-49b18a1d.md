# Développement d'un Visualiseur STL Rapide

- Conversation Antigravity : `49b18a1d-475d-4830-93eb-2f1d9c535511`
- Dernière modification : 2026-11-01 06:02
- Projet : TNSTL
- Espace de travail : `C:\Antigravity\TNSTL`
- Étapes : 759 · Messages utilisateur : 2

---
### Agent

Quel nom exact souhaites-tu donner à l'application ? (Dois-je utiliser **`TNSTL`**, correspondant au dossier de travail actuel `C:\Antigravity\TNSTL` et pour la publication dans `C:\App\TNSTL\TNSTL.exe`, ou un autre nom ?)

Dès ta confirmation, j'analyse Eagle (`C:\Program Files\Eagle` v4.0.0.42) via REA puis je développe, compile, teste et publie l'application complète en Rust + Tauri.

### Agent

La compilation release de **TNSTL** (frontend TypeScript/Vite terminé, compilation native Rust + Tauri en cours) est lancée ; les tests automatisés bidirectionnels et la vérification de la publication dans `C:\App\TNSTL\TNSTL.exe` s'enchaînent dès la fin du build.

### Agent

**TNSTL** est développé, compilé, testé de bout en bout et publié dans [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe) (projet source dans [C:/Antigravity/TNSTL](file:///C:/Antigravity/TNSTL)).

### 1. Enseignements de la décompilation REA d’Eagle (`v4.0.0.42`) et gains de vitesse
L’analyse REA de `C:\Program Files\Eagle\resources\app.asar` (`app/js/thumbs/3d.js`, `vs-grid-repeat.js`, `tree.helper.js`, `file-add-library-progress.js`) a montré pourquoi Eagle est fluide sur le défilement mais lourd sur les bibliothèques 3D :
- **Ce qui a été repris et optimisé** : l’architecture à **3 panneaux** (arborescence récursive à gauche, bande de sous-dossiers + grille virtualisée au centre, inspecteur à droite) et la **virtualisation par lignes visibles** inspirée de `vs-grid-repeat.js` (seules les lignes visibles sont montées dans le DOM, garantissant un défilement instantané même sur des milliers de modèles).
- **Ce qui a été remplacé en Rust natif** : au lieu de dupliquer chaque fichier dans `<library>/images/<id>.info/` et d’ouvrir une `<iframe>` cachée `1080×1080` chargeant `Online3DViewer` par fichier, TNSTL travaille **directement sur vos vrais dossiers** et génère les affiches 3D en parallèle sur tous les cœurs CPU via [`render_mesh_poster_png`](file:///C:/Antigravity/TNSTL/src-tauri/src/render.rs#L37-L270) (~4 à 10 ms par modèle en rasterisation logicielle Z-buffer 2× SSAA) servies sans surcharge IPC par le protocole asynchrone `tnstl://` dans [main.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs#L653-L750).

### 2. Gestion bidirectionnelle des dossiers et des affiches (`TNSTL` ↔ `Explorateur Windows`)
Implémentée dans [`LibraryManager`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L109-L124) :
- **Glisser-déposer avec conservation de toute l’arborescence** ([`handle_external_drop`](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs#L170-L250)) :
  - Glisser un ou plusieurs dossiers depuis l’Explorateur Windows sur la fenêtre monte leur arborescence complète sur place ([`add_watched_roots`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1044-L1089)) sans aucune copie inutile.
  - Glisser un dossier ou des fichiers `.stl` / `.3mf` sur un dossier précis de l’arbre ou sur une carte de sous-dossier copie récursivement toute sa hiérarchie dans ce dossier réel sur le disque ([`import_paths_into_folder`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1337-L1415)).
- **De TNSTL vers le disque** :
  - Création de sous-dossiers ([`create_subfolder`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1119-L1146)), renommage de dossiers ([`rename_folder`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1148-L1218)), déplacement de sous-dossiers par glisser-déposer ([`move_folder`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1220-L1273)), renommage de modèles ([`rename_item`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1417-L1473)), déplacement de modèles par glisser-déposer ([`move_items_to_folder`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1475-L1528)) et envoi sécurisé vers la Corbeille Windows ([`delete_items_to_trash`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1530-L1560)).
  - Lorsqu’un modèle possède une affiche dédiée (`<nom>.png/.jpg/.webp`), elle est automatiquement renommée ou déplacée avec lui sur le disque.
- **Du disque vers TNSTL (temps réel)** :
  - Surveillance récursive Windows (`notify` / `ReadDirectoryChangesW` via [`start_watcher_loop`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L279-L301)) qui répercute automatiquement en ~320 ms toute création, modification, suppression ou déplacement fait dans l’Explorateur Windows.
  - Empreinte rapide 32 Ko tête+fin + taille ([`compute_fast_fingerprint`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L180-L199)) permettant aux **favoris, étiquettes et notes** de survivre même lorsqu’un fichier est renommé ou déplacé depuis l’Explorateur Windows.

### 3. Affiches (« Avec affiche ») & Visionneuse 3D WebGL2
- **Priorité automatique des affiches** ([`resolve_poster_bytes`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L397-L450)) :
  1. Image d’affiche présente à côté du modèle (`<nom>.png/.jpg/.webp` ou `cover` / `affiche` / `preview` du dossier), ou déposée par glisser-déposer directement sur une carte.
  2. Vignette embarquée dans les archives `.3mf` Bambu Studio / OrcaSlicer / PrusaSlicer ([`extract_3mf_embedded_thumbnail`](file:///C:/Antigravity/TNSTL/src-tauri/src/mesh.rs#L350-L398)).
  3. Rendu studio 3D automatique 2× SSAA ([`render_mesh_poster_png`](file:///C:/Antigravity/TNSTL/src-tauri/src/render.rs#L37-L270)) — un commutateur **Affiches / Rendu 3D** dans la barre supérieure permet aussi de basculer instantanément entre les deux vues.
- **Inspection 3D temps réel & Capture d’affiche** ([`Viewer3D`](file:///C:/Antigravity/TNSTL/src/Viewer3D.tsx#L317-L702)) :
  - Décodage STL binaire/ASCII et 3MF multi-objets avec couleurs dans [`parse_mesh_file`](file:///C:/Antigravity/TNSTL/src-tauri/src/mesh.rs#L329-L347), vue 3D interactive dans le panneau droit et en grand format via `Espace`, choix de matériau CAO / couleurs natives 3MF, et bouton **Capturer → Affiche** qui enregistre l’angle 3D choisi en `<nom>.png` directement dans le dossier du modèle.

### Fichiers principaux & Publication
- Exécutable publié : [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe)
- Script de compilation et publication automatique : [build.ps1](file:///C:/Antigravity/TNSTL/build.ps1)
- Backend Rust : [main.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs), [library.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs), [mesh.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/mesh.rs), [render.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/render.rs)
- Interface style TNBuilder : [main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx), [Viewer3D.tsx](file:///C:/Antigravity/TNSTL/src/Viewer3D.tsx), [style.css](file:///C:/Antigravity/TNSTL/src/style.css)

### Agent

Analyse de la volumétrie et de la latence réseau SMB sur `\\NAS-VB\MakerDisk\STL` en cours afin de dimensionner l'index partagé multi-postes sur le NAS et le chargement instantané.

### Agent

La compilation Release native Rust + Tauri et la publication vers `C:\App\TNSTL\TNSTL.exe` sont en cours ; je lance les tests automatisés multi-postes dès la fin du build.

### Agent

Le moteur d’indexation réseau et le système de partage multi-postes de **TNSTL** ont été entièrement réécrits, compilés, vérifiés et publiés dans [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe).

### 1. Glisser-déposer et ouverture instantanés depuis le NAS (`< 50 ms`)

L’analyse de votre partage NAS (`\\NAS-VB\MakerDisk\STL`, **36 696 modèles** et **6 982 images** sur ~59 000 chemins) a montré pourquoi le premier glisser-déposer était long : l’ancienne version parcourait les dossiers sur un seul flux, ouvrait chaque fichier STL pour calculer une empreinte de 32 Ko (~73 000 lectures SMB) et transférait l’intégralité du catalogue en JSON vers l’interface.

Les optimisations suivantes sont désormais actives :
- **Montage immédiat au glisser-déposer ([`add_watched_roots`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L2105-L2240) & [`quick_top_level_scan`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L261-L321))** : dès que vous glissez un dossier ou un fichier STL depuis le NAS, l’interface répond en **~30 ms** en affichant immédiatement le premier niveau (ou en chargeant l’index binaire partagé en **~35 ms** s’il existe déjà), sans bloquer la fenêtre.
- **Crawler SMB parallèle à 16 flux sans ouverture de fichier ([`parallel_crawl_root`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L140-L259))** : l’indexation complète lit exclusivement les entrées répertoire Windows (`WIN32_FIND_DATA`) sur 16 threads avec **zéro appel `File::open`**, ignore automatiquement les dossiers système NAS (`@eaDir`, `#recycle`, `.DS_Store`, `.tnstl`) et affiche une barre de progression non bloquante pendant que vous naviguez.
- **Pagination virtuelle en mémoire Rust ([`query_items`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1290-L1451))** : les 36 696 entrées [`ModelItem`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L72-L98) restent en RAM côté Rust avec filtrage par intervalles d’Euler (`< 1,5 ms`) ; l’interface ([main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx)) ne charge que des tranches de 180 éléments correspondant à la zone visible.
- **Affiches de dossiers et rendu 3D à la demande ([`resolve_folder_poster_bytes`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1457-L1509) & [`resolve_poster_bytes`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1592-L1688))** :
  - Les dossiers multi-pièces contenant leurs propres visuels `.jpg`/`.png` (avec les `.stl` à côté ou dans un sous-dossier `STL/`) affichent automatiquement leur **affiche de dossier** en grille ainsi qu’une galerie d’affiches zoomable dans le panneau droit.
  - Les rendus 3D ne saturent plus le réseau au démarrage : ils sont calculés uniquement pour les cartes affichées à l’écran (limités à 6 lectures SMB simultanées via [`RenderSemaphore`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L231-L266)), avec option de pré-génération complète en arrière-plan.
- **Opérations bidirectionnelles en `O(1)` ([`refresh_single_directory_in_root`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1981-L2102) & [`migrate_rel_prefix_in_root`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L2409-L2465))** : renommer, créer ou déplacer un dossier/modèle sur le NAS met à jour uniquement le répertoire concerné (~5 à 10 ms) sans rescanner toute la bibliothèque.

---

### 2. Fonction « Partage NAS / Multi-postes »

Un bouton **Partage NAS / Multi-postes** dans le ruban supérieur (ainsi que l’indicateur réseau dans la barre supérieure) ouvre la fenêtre de gestion multi-ordinateurs :

1. **Hub partagé automatique sur le NAS (`<Racine_NAS>\.tnstl\`)** :
   - `index_v2.bin` ([`save_shared_binary_index`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L351-L426) / [`load_shared_binary_index`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L428-L511)) : index binaire compact (~1,9 Mo pour 36 696 modèles) lu directement par tous les ordinateurs sans avoir à réindexer le NAS.
   - `posters_3d\00..ff\` : cache partagé des rendus 3D et miniatures 384×384 sur le NAS, doublé d’un cache miroir SSD local (`%LOCALAPPDATA%\TNSTL\mirror\`) sur chaque PC. Toute affiche calculée par le PC n°1 est immédiatement disponible sur les PC n°2, n°3, etc.
   - `workspace.json` & `sync_beacon.json` ([`merge_and_save_shared_workspace`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L533-L598)) : favoris, étiquettes, notes d’impression, couleurs de dossiers et liste des ordinateurs connectés, indexés par **chemin relatif** (compatibles que le NAS soit monté en chemin UNC `\\NAS-VB\MakerDisk\STL` ou en lecteur réseau `Z:\`) avec fusion atomique *Last-Write-Wins* et synchronisation automatique inter-PC toutes les 2,5 s ([`poll_multi_pc_nas_beacons`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1865-L1902)).
2. **Déploiement en 1 clic sur vos autres ordinateurs (`.tnstl-nas`)** :
   - Copiez [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe) sur vos autres postes.
   - Depuis le premier PC, ouvrez **Partage NAS / Multi-postes** puis cliquez sur **Exporter fichier multi-postes (`.tnstl-nas`)** ([`export_nas_config`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L2242-L2263)) — ou saisissez directement le chemin UNC `\\NAS-VB\MakerDisk\STL` dans la fenêtre.
   - Glissez-déposez ce fichier `.tnstl-nas` dans TNSTL sur chaque autre PC : la bibliothèque complète, ses affiches et ses étiquettes s’ouvrent instantanément.

---

### Fichiers principaux et publication

- **Exécutable publié** : [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe) (`12,2 Mo`, compilé via [build.ps1](file:///C:/Antigravity/TNSTL/build.ps1))
- **Moteur d’indexation parallèle & synchronisation NAS** : [nas_index.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs), [library.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs), [main.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs)
- **Interface paginée, affiches de dossiers & modale Multi-postes** : [main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx), [style.css](file:///C:/Antigravity/TNSTL/src/style.css)

<details><summary>Actions (28)</summary>

- `read_file` — {"EndLine":1690,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1510}
- `read_file` — {"EndLine":1730,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1690}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"  const handleClearPoster = async (itemId: string) =\u003
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"      if (e.key === 'Escape') {\n        if (openAppMenu)
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"    lightboxImage,\n    openAppMenu,\n    configModalOpen
- `read_file` — {"EndLine":2950,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2100}
- `read_file` — {"EndLine":3819,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":3750}
- `read_file` — {"EndLine":1960,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1830}
- `read_file` — {"EndLine":2065,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1961}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                \u003cdiv className={`card-hover-actions 
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"  return (\n    \u003cdiv\n      className=\"app-shell\"\
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          \u003cbutton\n            type=\"button\"\n    
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        \u003cdiv className=\"ribbon-group\"\u003e\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"            \u003cdiv className=\"dock-section-header\"\u
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          \u003cdiv className=\"stage-header\"\u003e\n   
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                          \u003cdiv className=\"card-body
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          {/* Multi-selection Floating Context Bar (`cont
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                \u003cdiv className=\"btn-row\"\u003e\n  
- `read_file` — {"EndLine":3500,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":3220}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        \u003cdiv className=\"status-left\"\u003e\n      
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"      {/* ==================== RIGHT-CLICK CONTEXT MENU =
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cbutton\n                type=\"button
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cdiv className=\"btn-row\"\u003e\n    
- `read_file` — {"EndLine":1100,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1020}
- `read_file` — {"EndLine":1155,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1100}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        const testCanvas = document.createElement('canvas
- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\build.ps1"}
- `run_command` — Build and publish TNSTL.exe

</details>

### Agent

La compilation Release de [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe) et sa publication automatique dans `C:\App\TNSTL\` sont en cours ; les tests de vérification s'exécuteront dès la fin du build.

<details><summary>Actions (1)</summary>

- `run_command` — Verify published TNSTL.exe self-test and UI smoke test

</details>

### Agent

La version mise à jour de **[TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe)** a été compilée, vérifiée et publiée dans `C:\App\TNSTL\TNSTL.exe`.

### Modifications apportées

1. **Menu « Ouvrir... » multi-applications ([external_apps.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/external_apps.rs), [main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx#L1584-L1690))**
   - Remplacement de tous les boutons `Ouvrir Slicer` (ruban supérieur, inspecteur latéral droit, aperçu 3D plein écran, survol des vignettes, barre de sélection multiple et menu contextuel clic droit) par **`Ouvrir...`**.
   - Un clic sur **`Ouvrir...`** affiche la liste déroulante des applications activées sur le poste, incluant automatiquement **3D Builder** (lancement direct UWP COM via [`activate_uwp_for_files`](file:///C:/Antigravity/TNSTL/src-tauri/src/external_apps.rs#L669-L757), compatible avec les chemins réseau NAS UNC même si l'application par défaut Windows change), vos slicers détectés (**Bambu Studio**, **OrcaSlicer**, **PrusaSlicer**, **Creality Print**, **QIDI Studio**, **Snapmaker Orca**) ainsi que **TNBuilder** et **TNMesh** (et import Python automatique des `.stl` lorsque **Blender** est utilisé via [`launch_external_app`](file:///C:/Antigravity/TNSTL/src-tauri/src/external_apps.rs#L422-L499)).

2. **Configuration de la liste des applications ([library.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L3233-L3289), [main.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs#L673-L743), [style.css](file:///C:/Antigravity/TNSTL/src/style.css#L1828-L2082))**
   - Ajout d'un bouton **Configuration** (icône engrenage dans la barre supérieure, bouton `Configuration` dans le ruban, et entrée `Configurer les applications...` en bas du menu `Ouvrir...`).
   - Fenêtre **Configuration — Applications du menu « Ouvrir... »** permettant de :
     - Cocher / décocher les applications à afficher dans **`Ouvrir...`** (**3D Builder**, **Slicers**, **Blender**, **FreeCAD**, **Meshmixer**, etc.),
     - Changer leur ordre d'affichage (flèches haut / bas), leur nom et leur catégorie,
     - Localiser ou modifier le chemin `.exe` d'un logiciel portable ou non détecté,
     - Ajouter n'importe quelle autre application Windows via **`Ajouter une autre application (.exe)...`** ([`pick_external_app_exe`](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs#L707-L743)) ou relancer la détection automatique ([`sync_and_discover_apps`](file:///C:/Antigravity/TNSTL/src-tauri/src/external_apps.rs#L343-L420)).

3. **Affichage strict du contenu direct des dossiers ([main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx#L877-L979), [main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx#L2760-L2895))**
   - Lorsqu'un dossier est ouvert, TNSTL n'affiche plus les éléments contenus dans ses sous-dossiers (`include_subfolders = false`) : seuls les **sous-dossiers directs** (avec leurs affiches) et les **fichiers STL / 3MF directement présents dans ce dossier** sont affichés.
   - Au démarrage, l'application ouvre directement la vue dossier racine au lieu d'empiler tous les modèles des sous-dossiers, et les dossiers ne contenant que des sous-dossiers n'affichent plus d'encart vide en dessous. La recherche (`Ctrl+F`) continue quant à elle de chercher dans l'arborescence du dossier courant lorsque vous saisissez un terme.

### Utilisateur

prévoit la possibilité de faire des filtres pour un fichier par exemple que les dossiers où il n'y a aucun fichier à l'intérieur. Pour pouvoir les supprimer facilement.Si tu vois d'autres filtres pertinents, N'hésite pas à le mettre.

<details><summary>Actions (2)</summary>

- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs"}
- `read_file` — {"EndLine":2620,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2350}

</details>

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Application**: **`TNSTL`** — Eagle-inspired, ultra-fast, bidirectional, multi-PC NAS-synchronized Windows native application (`Rust + Tauri v2`, `.exe`, `default = ["custom-protocol"]`) for STL & 3MF 3D model libraries with posters ("avec affiche"), developed in `C:\Antigravity\TNSTL\` and published after every build to `C:\App\TNSTL\TNSTL.exe`.
   - **Active User Request (to implement, build, publish, and verify now)**:
     - *"prévoit la possibilité de faire des filtres pour un fichier par exemple que les dossiers où il n'y a aucun fichier à l'intérieur. Pour pouvoir les supprimer facilement. Si tu vois d'autres filtres pertinents, N'hésite pas à le mettre."*
   - **Success Criteria & Deliverables**:
     1. **Empty / Model-less Folders Filter & Easy Batch Deletion**:
        - Filter folders to show **empty folders** (folders with no files inside / no 3D models inside) both inside the current folder AND globally across the entire library/NAS (`Dossiers vides` smart audit/filter view + folder filter bar), distinguishing **strictly empty folders (`0 fichier` on disk)** vs **folders without 3D models (`0 STL/3MF`, e.g. containing only leftover images, archives `.zip`/`.rar`/`.7z`, or `.txt`/`.pdf`)** so the user never deletes an unextracted `.zip` folder blindly unless chosen.
        - **Easy deletion**: 1-click delete button on each empty folder row/card, multi-selection checkboxes (`Tout sélectionner — dossiers strictement vides`, `Supprimer la sélection (N)`), and recursive bottom-up cleanup (`delete_folders_batch`) so deleting empty subfolders (and any parent folder that becomes empty as a result, or selected hierarchies) works cleanly in a single operation on both local disks (Windows Recycle Bin) and SMB NAS shares.
     2. **Pertinent Additional Filters (for both Files & Folders in a 3D / STL / 3MF Library)**:
        - **Folder Filters**:
          - `Tous les dossiers`
          - `Dossiers vides (0 fichier)` — strictly empty on disk (no models, no images, no other files, no non-empty subfolders)
          - `Sans modèle 3D (0 STL/3MF)` — `recursive_count == 0` (includes folders that only have residual images/docs/archives)
          - `Contient archives (.zip / .rar / .7z)` — folders with unextracted archives!
          - `Sans affiche (.jpg/.png)` — folders with models (`recursive_count > 0`) that lack a folder/cover poster image
          - `Avec affiche` — folders having cover images (`image_count > 0`)
        - **File / Model Filters (Smart Audit Views + Filter Pills in Toolbar / Left Dock)**:
          - **Doublons potentiels (`Doublons`)**: models sharing the exact same `size_bytes` + filename stem (or exact size + lazy content hash / duplicate stem+size across folders) so duplicate downloads on the NAS can be spotted and cleaned up!
          - **Sans affiche personnalisée (`Sans affiche image`)**: models relying only on auto-3D render (`!has_sidecar_poster && poster_kind !== 'sidecar' && poster_kind !== '3mf'`) vs **`Avec affiche image`** (`poster_kind === 'sidecar'` or `3mf`).
          - **Taille fichier (`Poids`)**: `Tous`, `Volumineux (> 50 Mo)` (heavy high-poly meshes taking NAS space), `Moyens (5 – 50 Mo)`, `Légers (< 5 Mo)`, **`Fichiers suspects / vides (0 o ou < 1 Ko)`** (corrupted/0-byte STL downloads easy to delete!).
          - **Avec notes / Sans notes**, **Favoris**, **Sans étiquette**, **Récents (ajoutés/modifiés < 7 jours / < 30 jours)**, and existing **STL / 3MF** format filter.
     3. Recompile and publish immediately to `C:\App\TNSTL\TNSTL.exe` via `C:\Antigravity\TNSTL\build.ps1`, and verify with `--self-test` and `--ui-smoke`.

2. **Progress**
   - **Completed & Published Earlier in This Session (v3 — `"Ouvrir..."` + Apps Configuration + Direct-Only Folder View)**:
     - Completed `src-tauri/src/external_apps.rs`, wired into `src-tauri/src/library.rs` and `src-tauri/src/main.rs`, updated `src/style.css` and `src/main.tsx`.
     - Built (`0` warnings, `0` errors) and published to `C:\App\TNSTL\TNSTL.exe` (`12.51 Mo`, SHA-256 `0B64D636E074AF1B57F5BD482636938562D63D5802868FFFC2B3DD264A824586`).
     - Verified `--self-test` (`PASS`, 4 ms PC #2 NAS load, `direct_folder_only_verified: true`, `external_apps_configured: 10`) and `--ui-smoke` (`PASS`, auto-detected `3D Builder`, `Bambu Studio`, `OrcaSlicer`, `PrusaSlicer`, `Creality Print`, `QIDI Studio`, `Snapmaker Orca`, `TNBuilder`, `TNMesh`).
   - **Inspected for Current Request (No edits made yet for the new filter feature)**:
     - Read `C:\Antigravity\TNSTL\src-tauri\src\nas_index.rs` (lines 1-738):
       - Confirmed `parallel_crawl_root` ALREADY visits and stores **every** directory on disk into `Vec<ScannedDirEntry>` (even directories with 0 models and 0 images!).
       - Currently, `parallel_crawl_root` (lines 301-328) inspects every file in `fs::read_dir(&dir_pb)`: `.stl`/`.3mf` go to `models`, `.png`/`.jpg`/`.jpeg`/`.webp` go to `images`, and other non-dot files (`.zip`, `.rar`, `.7z`, `.txt`, `.pdf`, `.gcode`, etc.) are currently ignored rather than counted!
       - `index_v2.bin` uses `TIDX_MAGIC = b"TIDX"` and `TIDX_VERSION = 2`.
     - Read `C:\Antigravity\TNSTL\src-tauri\src\library.rs` (lines 2350-2620):
       - Inspected `create_subfolder`, `rename_folder`, `move_folder`, `set_folder_color`. Still need to read lines 2621-2710 of `library.rs` to inspect `delete_folder_to_trash` so `delete_folders_batch` reuses the exact same in-memory `rs.dirs` + `workspace.json` cleanup logic.

3. **Key Findings**
   - **Zero-overhead tracking of non-3D files & archives during NAS crawl**:
     - In `nas_index.rs`, `ScannedDirEntry` currently has `{ rel_dir, images, models }`. By adding `pub other_files: u32` and `pub archive_files: u16` (counting `.zip`, `.rar`, `.7z`, `.tar`, `.gz` during the existing `fs::read_dir` loop — ZERO extra syscalls!), we know with 100% accuracy for every folder and subtree:
       - `direct_models` / `recursive_models` (`.stl` + `.3mf`)
       - `direct_images` / `recursive_images` (`.png`, `.jpg`, `.jpeg`, `.webp`)
       - `direct_other_files` / `recursive_other_files` (any other non-hidden files on disk, e.g. `.pdf`, `.txt`, `.gcode`, `.zip`)
       - `direct_archives` / `recursive_archives` (`.zip`, `.rar`, `.7z`)
     - Therefore:
       - A folder is **strictly empty on disk (`0 fichier`)** iff `recursive_models == 0 && recursive_images == 0 && recursive_other_files == 0` (excluding ignored system folders like `.tnstl`, `@eaDir`, `Thumbs.db`/`desktop.ini` — note: make sure `desktop.ini` and `thumbs.db` are ignored when counting `other_files` so Windows Explorer hidden metadata files don't make an empty folder look non-empty!).
       - A folder is **sans modèle 3D (`0 STL/3MF`)** iff `recursive_models == 0`.
   - **Backward-compatible `index_v2.bin` upgrade (`TIDX_VERSION` 2 -> 3)**:
     - In `load_shared_binary_index`, accept BOTH `ver == 2` (sets `other_files = 0, archive_files = 0`) and `ver == 3` (reads `other_files: u32` and `archive_files: u16`), while `save_shared_binary_index` writes `TIDX_VERSION = 3` (or Trigger background silent verify when `ver == 2` was loaded so `other_files` is populated automatically on first launch!). Specifically: if `load_shared_binary_index` returns `(saved_ms, ver, dirs)` and `ver < 3`, `initialize_fast` will still open instantaneously in 40 ms from `v2` AND run `roots_for_bg_verify` (saving `v3` even if model count didn't change when `ver < 3`)!
   - **Windows `Thumbs.db` & `desktop.ini` caveat when deleting or detecting "empty" folders**:
     - Windows Explorer often drops hidden `Thumbs.db` or `desktop.ini` inside folders that appear completely empty to the user. Ignoring `thumbs.db` and `desktop.ini` (case-insensitive) in `other_files` ensures those folders are properly detected as `"Dossier vide (0 fichier)"`, and `delete_or_remove_dir` (`trash::delete` / `fs::remove_dir_all` on UNC) already removes the directory cleanly!

4. **Errors & Fixes**
   - No errors occurred in this window: v3 compiled cleanly (`Finished release profile in 29.74s`, 0 warnings) and passed both `--self-test` (exit code 0) and `--ui-smoke` (exit code 0).
   - **Standing PowerShell note from earlier**: Always run `TNSTL.exe --self-test` / `--ui-smoke` via `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList ... -Wait -PassThru` and inspect `$p.ExitCode` because `windows_subsystem = "windows"` detaches direct `&` invocations in PowerShell.

5. **Active Context**
   - Working directory: `C:\Antigravity\TNSTL`.
   - Published binary `C:\App\TNSTL\TNSTL.exe` is currently at v3 (`"Ouvrir..."` + Apps Config + Direct-only folder view).
   - No background tasks or subagents running.

6. **Next Steps**
   Execute all steps autonomously end-to-end without asking intermediate questions:
   1. **Read lines 2620-2730 of `C:\Antigravity\TNSTL\src-tauri\src\library.rs`** to inspect `delete_folder_to_trash` and `refresh_single_directory_in_root`.
   2. **Update `C:\Antigravity\TNSTL\src-tauri\src\nas_index.rs`**:
      - Add `pub other_files: u32` and `pub archive_files: u16` to `ScannedDirEntry`.
      - In `quick_top_level_scan` and `parallel_crawl_root` (and `refresh_single_directory_in_root` in `library.rs`), ignore `thumbs.db` and `desktop.ini` (case-insensitive), count `.zip`/`.rar`/`.7z`/`.tar`/`.gz` into `archive_files` (and `other_files`), and count any other non-model/non-image file into `other_files`.
      - Bump `TIDX_VERSION` to `3`; in `load_shared_binary_index`, support reading both `ver == 2` and `ver == 3` (returning `(u64, u32, Vec<ScannedDirEntry>)` so `library.rs` knows if `ver < 3` and persists `v3` after background verify).
   3. **Update `C:\Antigravity\TNSTL\src-tauri\src\library.rs`**:
      - Extend `FolderNode` and `FolderInternalRecord` with:
        - `pub other_count: u32` (direct non-model/non-image files)
        - `pub recursive_total_files: u32` (`recursive_count + recursive_images + recursive_other_files` — `0` means strictly empty on disk!)
        - `pub recursive_archives: u32` (`.zip` / `.rar` / `.7z` inside folder/subtree)
      - Add summary counters to `LibraryOverview`:
        - `pub empty_folders_strict_count: usize` (non-root folders with `recursive_total_files == 0`)
        - `pub empty_folders_no_model_count: usize` (non-root folders with `recursive_count == 0`)
        - `pub duplicate_items_count: usize` (models sharing identical `(size_bytes > 0, lowercase_stem)` or duplicate groups)
        - `pub no_poster_items_count: usize` (models without a sidecar/3MF image poster)
        - `pub broken_or_tiny_items_count: usize` (models with `size_bytes < 256`, e.g. 0-byte corrupted files)
      - Stamp `pub is_duplicate: bool` (computed in O(N) during `rebuild_catalog_from_roots` by grouping `(it.size_bytes, it.name.to_lowercase())` or exact `(it.size_bytes, it.ext)` + stem!) on `ModelItem` so filtering by `Doublons` in `query_items` is O(1) per item (`< 1 ms` for 36,696 items!).
      - Extend `QuerySpec` in `library.rs` (with `#[serde(default)]` defaults so existing calls stay compatible!):
        - `pub file_filter: String`:
          - `"all"` (default)
          - `"no_poster"` (models without image poster: `!it.has_sidecar_poster && it.poster_kind != "sidecar" && it.poster_kind != "3mf"`)
          - `"has_poster"` (models with image poster)
          - `"duplicates"` (`it.is_duplicate`)
          - `"size_huge"` (`it.size_bytes >= 50 * 1024 * 1024` — > 50 Mo)
          - `"size_medium"` (`5 Mo .. 50 Mo`)
          - `"size_small"` (`< 5 Mo`)
          - `"corrupted_tiny"` (`it.size_bytes < 512` — 0 o / fichiers vides ou tronqués)
          - `"recent_7d"` (modified within last 7 days)
          - `"recent_30d"` (modified within last 30 days)
          - `"with_notes"` (`!it.notes.trim().is_empty()`)
      - Add **`delete_folders_batch(&self, folder_ids: Vec<String>, app: Option<AppHandle>) -> Result<(LibraryOverview, usize), String>`**:
        - Filters out root folders (`is_root == true` cannot be deleted to trash), deduplicates ancestor/descendant selections (or sorts deepest path first so deleting both a child and its empty parent succeeds cleanly without `"path not found"` errors!), deletes each directory via `delete_or_remove_dir`, prunes removed `rel_dir` entries from `rs.dirs` and `rs.workspace`, saves `index_v2.bin` + `workspace.json`, rebuilds catalog, emits `overview-updated`, and returns `(overview, deleted_count)`.
   4. **Update `C:\Antigravity\TNSTL\src-tauri\src\main.rs`**:
      - Add `#[tauri::command] async fn delete_folders_batch(folder_ids: Vec<String>, app: AppHandle, state: State<'_, AppState>) -> Result<ActionResult, String>` and register in `generate_handler!`.
      - Update `default_query_spec()` with `file_filter: "all".to_string()`.
      - Extend `run_headless_self_test` to create empty folders (`Dossier_Vide_1`, `Dossier_Vide_2/Sous_Vide`, and `Dossier_Archive_Seule` with a `.zip`), verify `empty_folders_strict_count` & `empty_folders_no_model_count`, verify `file_filter` queries, and verify `delete_folders_batch` deletes the empty folders cleanly from disk/NAS!
   5. **Update `C:\Antigravity\TNSTL\src\style.css` and `C:\Antigravity\TNSTL\src\main.tsx`**:
      - **Left Dock — New `"Nettoyage & Filtres rapides"` section** (with live badge counts!):
        - **`Dossiers vides`** (`overview.empty_folders_no_model_count`) -> opens a dedicated **`navView === 'empty_folders'`** cleanup view listing all folders without 3D models across the entire NAS/library (with sub-tabs: `Strictement vides (0 fichier)` vs `Sans STL/3MF (avec images/archives/autres)` vs `Tous (0 STL/3MF)`), showing each folder's relative breadcrumb path, exact content badge (`0 fichier`, `1 archive .zip`, `2 images`), checkboxes, **`Sélectionner tous les dossiers 100% vides`**, **`Supprimer la sélection (N)`**, and per-row **`Ouvrir Explorateur`** + **`Supprimer`** buttons!
        - **`Doublons potentiels`** (`overview.duplicate_items_count`) -> filters models to duplicates sorted by name/size so duplicates sit side-by-side for easy deletion!
        - **`Sans affiche image`** (`overview.no_poster_items_count`) -> models missing a custom/3MF poster.
        - **`Fichiers vides / < 1 Ko`** (shown when `overview.broken_or_tiny_items_count > 0`) -> corrupted 0-byte STL/3MF files for 1-click cleanup.
      - **Filter Bar in Center Stage (`.filter-bar` below `.stage-header` or integrated cleanly)**:
        - **Filtre Dossiers** (active whenever folders are shown in current folder / roots):
          - `Tous` | `Vides (0 fichier)` | `Sans STL/3MF` | `Sans affiche` | `Avec affiche` | `Avec archive (.zip)`
          - When `Vides (0 fichier)` or `Sans STL/3MF` is active inside a folder, shows a 1-click **`Supprimer ces N sous-dossiers vides`** action button right in the header + a quick **`Supprimer`** trash icon button directly on empty folder cards!
        - **Filtre Modèles / Fichiers**:
          - Dropdown or clean filter pills: `Tous les fichiers`, `Avec affiche image`, `Sans affiche (rendu 3D seul)`, `Doublons potentiels`, `Volumineux (> 50 Mo)`, `Moyens (5–50 Mo)`, `Légers (< 5 Mo)`, `Fichiers corrompus / 0 o`, `Ajoutés < 7 jours`, `Ajoutés < 30 jours`, `Avec notes`, plus a `Réinitialiser les filtres` chip whenever any filter is active.
   6. **Build, Publish & Verify**:
      - Run `powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Antigravity\TNSTL\build.ps1"` to compile and publish immediately to `C:\App\TNSTL\TNSTL.exe`.
      - Run `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @("--self-test", $TestDir) -Wait -PassThru` and `--ui-smoke` to verify `PASS`, then clean up `$TestDir`.

7. **Commitments & Constraints**
   - **Autonomous Execution**: Execute all code edits, builds, publications, and automated tests end-to-end without asking the user for intermediate confirmation.
   - **Framework**: Rust + Tauri v2 Windows native `.exe` (`default = ["custom-protocol"]`).
   - **Graphic Charter**: TNBuilder professional light-default theme (`#eef1f5`, `#ffffff`, `#0f62fe`, TechNapa `#ea670c` `TNLogo`), sober dark option (`#16191e` / `#20252d`), Segoe UI 12px, monochrome 1.75px SVG icons, ZERO neon/AI aesthetics, ZERO emojis.
   - **Publication Rule**: Every build MUST stop any running `TNSTL.exe` and copy the fresh executable to `C:\App\TNSTL\TNSTL.exe`.
   - **Communication Style**: Respond in French, concise, direct (no hollow opener), with clickable `file:///` links for all modified files and symbols.
</summary>

</details>

<details><summary>Actions (29)</summary>

- `read_file` — {"EndLine":320,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1}
- `read_file` — {"EndLine":905,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":450}
- `read_file` — {"EndLine":3443,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2800}
- `read_file` — {"EndLine":2400,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1601}
- `read_file` — {"EndLine":2180,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1800}
- `read_file` — {"EndLine":470,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","StartLine":1}
- `read_file` — {"EndLine":620,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","StartLine":471}
- `read_file` — {"EndLine":2605,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2355}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"const TIDX_MAGIC: \u0026[u8; 4] = b\"TIDX\
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"pub fn is_ignored_dir_name(name: \u0026str
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"pub fn quick_top_level_scan(root_path: \u0
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"                    let mut child_dirs: Ve
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"        w.write_all(TIDX_MAGIC).map_err(|e
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"use crate::nas_index::{\n    bump_sync_beaco
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"fn default_file_filter() -\u003e String {\n 
- `read_file` — {"EndLine":310,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":230}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"#[derive(Clone)]\nstruct FolderInternalRecor
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        LibraryOverview {\n            revis
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                    let new_total_models: us
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                rs_map.insert(\n            
- `read_file` — {"EndLine":1560,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":940}
- `read_file` — {"EndLine":1810,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1680}
- `read_file` — {"EndLine":1845,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1805}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            let mut extra_empty_dirs: Vec\u0
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                    all_items.push(ModelItem
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        // Compute O(N) duplicate groups (`(
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                if let Some(it) = cat.items.
- `read_file` — {"EndLine":2500,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2080}
- `read_file` — {"EndLine":2560,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2500}

</details>

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Application**: **`TNSTL`** — Eagle-inspired, ultra-fast, bidirectional, multi-PC NAS-synchronized Windows native application (`Rust + Tauri v2`, `.exe`, `default = ["custom-protocol"]`) for STL & 3MF 3D model libraries with posters ("avec affiche"), developed in `C:\Antigravity\TNSTL\` and published after every build to `C:\App\TNSTL\TNSTL.exe`.
   - **Active User Request**:
     - *"prévoit la possibilité de faire des filtres pour un fichier par exemple que les dossiers où il n'y a aucun fichier à l'intérieur. Pour pouvoir les supprimer facilement. Si tu vois d'autres filtres pertinents, N'hésite pas à le mettre."*
   - **Success Criteria & Deliverables**:
     1. **Empty / Model-less Folders Filter & Easy Batch Deletion**:
        - Detect and distinguish **strictly empty folders (`0 fichier` on disk, `recursive_total_files == 0`, ignoring Windows junk files like `Thumbs.db` / `desktop.ini`)** vs **folders without 3D models (`0 STL/3MF`, `recursive_count == 0`, e.g. containing leftover images, docs, or `.zip`/`.rar`/`.7z` archives)**.
        - Provide **easy single & batch deletion** (`delete_folders_batch`) both from a global **`Dossiers vides / Nettoyage des dossiers` (`navView === 'folder_audit'`)** audit view across the whole library/NAS AND directly inside any folder's subfolder strip (1-click delete button on empty folder cards/rows, checkboxes, `"Sélectionner tous les dossiers 100 % vides"`, `"Supprimer la sélection (N)"`, `"Supprimer ces N sous-dossiers"`).
     2. **Pertinent Additional Filters (Folders & Files)**:
        - **Folder Filters** (in global Folder Audit view + in-folder Subfolder Filter bar):
          - `Tous les dossiers`
          - `Dossiers vides (0 fichier)` (`recursive_total_files == 0`)
          - `Sans modèle 3D (0 STL/3MF)` (`recursive_count == 0`)
          - `Avec archives (.zip / .rar / .7z)` (`archive_count > 0` / `recursive_archives > 0`)
          - `Dossiers sans affiche` (`direct_count > 0 && image_count == 0`)
          - `Dossiers avec affiche` (`image_count > 0`)
        - **File / Model Filters** (`QuerySpec.file_filter` in Rust + Left Dock `"Filtres & Nettoyage"` + Center Stage Filter Bar):
          - `all` (`Tous les fichiers`)
          - `no_poster` (`Sans affiche image` — auto 3D render only)
          - `has_poster` (`Avec affiche image` — sidecar `.png`/`.jpg` or 3MF thumbnail)
          - `duplicates` (`Doublons potentiels` — O(N) detection by `(size_bytes >= 84, ext, canonical_dup_stem)` grouping `Model.stl` and `Model (1).stl` adjacent for easy cleanup)
          - `size_huge` (`Volumineux > 50 Mo`), `size_large` (`10 – 50 Mo`), `size_medium` (`1 – 10 Mo`), `size_small` (`< 1 Mo`)
          - `corrupted_tiny` (`Fichiers vides / corrompus < 84 o` — 0-byte or truncated downloads)
          - `recent_7d` (`Récents < 7 jours`), `recent_30d` (`Récents < 30 jours`)
          - `with_notes` (`Avec notes`), `tagged` (`Avec étiquettes`), plus existing `Favoris`, `Sans étiquette`, `STL / 3MF`.
     3. Compile and publish immediately to `C:\App\TNSTL\TNSTL.exe` via `C:\Antigravity\TNSTL\build.ps1`, and verify with `--self-test` and `--ui-smoke`.

2. **Progress**
   - **Completed Edits**:
     - **`C:\Antigravity\TNSTL\src-tauri\src\nas_index.rs`** (**100% completed**):
       - Bumped index format constant to `pub const TIDX_CURRENT_VERSION: u32 = 3;`.
       - Extended `ScannedDirEntry` with `pub other_files: u32` and `pub archive_files: u16`.
       - Added `pub fn is_ignored_os_junk_file(name: &str) -> bool` (ignores dot-files, `thumbs.db`, `desktop.ini`, `ehthumbs.db`, `ehthumbs_vista.db`) and `pub fn is_archive_ext(ext: &str) -> bool` (`zip`, `rar`, `7z`, `tar`, `gz`, `tgz`).
       - Updated `quick_top_level_scan` and `parallel_crawl_root` to count `other_files` and `archive_files` during the existing `fs::read_dir` pass with zero extra syscalls.
       - Updated `save_shared_binary_index` (writes v3 with `other_files` + `archive_files`) and `load_shared_binary_index` (returns `Option<(u64, u32, Vec<ScannedDirEntry>)>`, backward-compatible with v2 and v3).
   - **Partially Edited**:
     - **`C:\Antigravity\TNSTL\src-tauri\src\library.rs`** (lines 1–2020 completed; lines 2170–2950 still need updating before compiling):
       - Completed in `library.rs`: imports, `default_file_filter()`, `canonical_dup_stem()`, extended `FolderNode`, `FolderDetail`, `ModelItem` (`is_duplicate`), `LibraryOverview` (8 audit counters), `QuerySpec` (`#[serde(default = "default_file_filter")] pub file_filter: String`), `FolderInternalRecord`, `RootRuntimeState` (`index_ver: u32`), `RuntimeCatalog`, `current_overview`, `get_folder_detail`, `initialize_fast`, `execute_crawl_job` (triggers v2 -> v3 save when `prev_state.index_ver < TIDX_CURRENT_VERSION` or `other_files`/`archive_files` change), `rebuild_catalog_from_roots` (bottom-up `recursive_total_files` & `recursive_archives`, O(N) duplicate detection, folder & item audit counters), `query_items` (`folder_audit` short-circuit, all `file_filter` modes, adjacent duplicate sorting), and `record_item_poster_cached`.
   - **Read & Planned (Not Yet Edited)**:
     - Remaining half of `C:\Antigravity\TNSTL\src-tauri\src\library.rs` (lines 2169–2950 already read).
     - `C:\Antigravity\TNSTL\src-tauri\src\main.rs` (lines 1–1466 already read).
     - `C:\Antigravity\TNSTL\src\style.css` (lines 1100–2087 already read).
     - `C:\Antigravity\TNSTL\src\main.tsx` (lines 1–4000 already read; read lines 4001–4197 if needed before editing end of file).
   - **Build / Tests**: Not yet run for v4 (do not mark verified until compiled, published to `C:\App\TNSTL\TNSTL.exe`, and tested).

3. **Key Findings**
   - **Duplicate Detection Precision**: Binary STL files have deterministic sizes (`84 + 50 * triangles`), so matching by `size_bytes` alone could false-positive on unrelated low-poly meshes with identical triangle counts. Using `(it.size_bytes >= 84, it.ext, canonical_dup_stem(&it.name))` (which strips ` (1)`, ` (2)`, ` - copie`, `_copy`) catches duplicate downloads across folders and `(1)` copies in O(N) (`< 2 ms` for 36,696 items) with zero false positives.
   - **Batch Folder Deletion Efficiency & Ancestor Deduplication**: When deleting multiple empty folders (e.g. `ParentVide` and `ParentVide/SousVide`), `delete_folders_batch` must deduplicate descendant paths whose ancestor is also in the batch so OS deletion never fails with `"path not found"` on an already-deleted child, use `trash::delete_all` in one batch for local paths (with fallback to `delete_or_remove_dir` per path / UNC `fs::remove_dir_all`), prune all deleted `rel_dir` prefixes from `rs.dirs` and `rs.workspace` in memory, and write `index_v2.bin` once per affected root.
   - **Seamless NAS `index_v2.bin` Upgrade**: Accepting both `ver == 2` and `ver == 3` in `load_shared_binary_index` while recording `index_ver` in `RootRuntimeState` preserves `< 50 ms` startup on existing NAS hubs and silently upgrades `index_v2.bin` to `v3` during background verification.

4. **Errors & Fixes**
   - No errors encountered so far in this session.
   - **Important PowerShell Verification Rule (from prior build)**: Because `TNSTL.exe` uses `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, always execute `--self-test` and `--ui-smoke` in PowerShell via `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @(...) -Wait -PassThru` and check `$p.ExitCode`.

5. **Active Context**
   - Working directory: `C:\Antigravity\TNSTL`.
   - `C:\App\TNSTL\TNSTL.exe` currently holds v3; it will be updated to v4 as soon as edits are finished and `build.ps1` runs.
   - No background tasks or subagents running.

6. **Next Steps**
   Execute all remaining steps autonomously end-to-end without asking intermediate questions:
   1. **Finish `C:\Antigravity\TNSTL\src-tauri\src\library.rs` (lines 2169–2950)**:
      - In `poll_multi_pc_nas_beacons` (~line 2184): update `load_shared_binary_index(&rs.hub_dir)` destructuring to `Some((_, idx_ver, cached_dirs))` and set `rs.dirs = cached_dirs; rs.index_ver = idx_ver;`.
      - In `sync_watcher_roots` (~line 2245): update `touches_user_files` so any non-junk user file (`!is_ignored_os_junk_file(...)`) outside `.tnstl` triggers debounced refresh (so deleting `.zip`/`.txt` in Explorer updates empty-folder status live).
      - In `refresh_single_directory_in_root` (~lines 2312–2405): count `other_files: u32` and `archive_files: u16` using `!is_ignored_os_junk_file(&fname)` and `is_archive_ext(&ext)`, update `existing.other_files` / `existing.archive_files` and the `ScannedDirEntry` struct literal, and set `rs.index_ver = TIDX_CURRENT_VERSION;`.
      - In `add_watched_roots` (~lines 2506–2536): update `load_shared_binary_index(&hub_dir)` destructuring to `Some((saved_ms, idx_ver, cached_dirs))` and set `index_ver: idx_ver` (cached) and `index_ver: TIDX_CURRENT_VERSION` (uncached) on `RootRuntimeState`.
      - Next to `delete_folder_to_trash` (~line 2940): implement `pub fn delete_folders_batch(self: &Arc<Self>, folder_ids: Vec<String>, app: Option<AppHandle>) -> Result<(LibraryOverview, usize), String>` with non-root filtering, ancestor/descendant deduplication, batch `trash::delete_all` / UNC `delete_or_remove_dir`, in-memory `rs.dirs` + `rs.workspace` prefix pruning, single `save_shared_binary_index` + `bump_sync_beacon` per affected root, `rebuild_catalog_from_roots`, and `emit_overview`.
   2. **Update `C:\Antigravity\TNSTL\src-tauri\src\main.rs`**:
      - Add `#[tauri::command] async fn delete_folders_batch(folder_ids: Vec<String>, app: AppHandle, state: State<'_, AppState>) -> Result<ActionResult, String>` and register `delete_folders_batch` in `tauri::generate_handler!`.
      - Add `file_filter: "all".to_string()` to `default_query_spec()`.
      - Extend `run_headless_self_test` to create:
        - `Dossier_Vide_1` (0 files) and `Dossier_Vide_2/Sous_Vide` (nested empty folders) + a `Thumbs.db` inside `Dossier_Vide_1` to prove OS junk is ignored!
        - `Dossier_Archive_Seule` containing `Pack_Non_Extrait.zip` (0 STL/3MF, 1 archive).
        - A duplicate STL (`Boitiers/Alan_Part1 (1).stl` with identical geometry/size as `Alan_Part1.stl`) and a 0-byte corrupted STL (`Boitiers/Corrompu_Vide.stl`, 0 bytes).
        - Assert `empty_folders_strict_count`, `empty_folders_no_model_count`, `archive_folders_count`, `duplicate_items_count >= 2`, `corrupted_items_count == 1`, test `query_items` with `file_filter: "duplicates"` and `"corrupted_tiny"`, and call `delete_folders_batch` + `delete_items_to_trash` on the empty folders & 0-byte file before the PC #2 sync assertions so all subsequent assertions remain clean and verified!
   3. **Update `C:\Antigravity\TNSTL\src\style.css` and `C:\Antigravity\TNSTL\src\main.tsx`**:
      - Extend TypeScript interfaces (`RawFolderNode`, `FolderNode`, `FolderDetail`, `ModelItem`, `RawLibraryOverview`, `LibraryOverview`, `QuerySpec`, `NavView` adding `'folder_audit'`, `FileFilter`, `SubfolderFilter`, `FolderAuditTab`).
      - Add monochrome SVG icons in `Icon` (`'filter'`, `'alert'`, `'archive'`, `'check-square'`).
      - Add **Left Dock `"Filtres & Nettoyage"` section**:
        - `Dossiers vides` (badge: `overview.empty_folders_strict_count || overview.empty_folders_no_model_count`) -> opens `navView = 'folder_audit'`.
        - `Doublons potentiels` (badge: `overview.duplicate_items_count`) -> switches to `navView = 'all'`, `fileFilter = 'duplicates'`.
        - `Sans affiche image` (badge: `overview.no_poster_items_count`) -> switches to `navView = 'all'`, `fileFilter = 'no_poster'`.
        - `Volumineux (> 50 Mo)` (badge: `overview.huge_items_count`) -> switches to `navView = 'all'`, `fileFilter = 'size_huge'`, `sortBy = 'size'`, `sortAsc = false`.
        - `Archives (.zip / .rar)` (shown when `overview.archive_folders_count > 0`) -> opens `navView = 'folder_audit'` on `'archives'`.
        - `Fichiers 0 o / corrompus` (shown when `overview.corrupted_items_count > 0`) -> switches to `navView = 'all'`, `fileFilter = 'corrupted_tiny'`.
      - Add **Global Folder Audit & Batch Cleanup View (`navView === 'folder_audit'`)** in Center Stage:
        - Sub-tabs: `Vides — 0 fichier (N)`, `Sans STL/3MF (N)`, `Avec archives .zip/.rar (N)`, `Sans affiche (N)`.
        - Toggle checkbox: `Masquer les sous-dossiers déjà inclus dans un parent vide` (default `true` on empty tabs so deleting top-level empty branches is super clean).
        - Action bar: `Sélectionner les dossiers 100 % vides`, `Tout sélectionner / Désélectionner`, `Supprimer la sélection (N)` (`delete_folders_batch`).
        - Clean table/list of matching folders showing folder breadcrumb path, content diagnostic badge (`VIDE · 0 fichier`, `0 STL · 1 archive`, `0 STL · 2 images`, etc.), and 1-click `Ouvrir`, `Explorateur`, `Supprimer` buttons.
      - Add **Compact Filter Bar (`.filter-bar`)** below `.stage-header` in normal views:
        - File filter selector/pills (`Tous les fichiers`, `Sans affiche image`, `Avec affiche image`, `Doublons potentiels`, `Volumineux (> 50 Mo)`, `10 – 50 Mo`, `1 – 10 Mo`, `< 1 Mo`, `Fichiers 0 o / corrompus`, `Récents (< 7 j)`, `Récents (< 30 j)`, `Avec notes`).
        - Folder filter selector when subfolders/roots are visible (`Tous les dossiers`, `Vides (0 fichier)`, `Sans STL/3MF`, `Avec archive (.zip)`, `Sans affiche`, `Avec affiche`) + 1-click `"Supprimer ces N sous-dossiers"` button when filtered to empty subfolders + quick trash button & `VIDE` badge on empty subfolder cards + optional `"Inclure sous-dossiers"` pill when a file filter is active inside a folder + `"Réinitialiser"` button whenever any filter is active.
        - Add `DOUBLON` badge on model cards when `item.is_duplicate` (or when `fileFilter === 'duplicates'`).
   4. **Build, Publish & Verify**:
      - Run `powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Antigravity\TNSTL\build.ps1"` to compile and publish `C:\App\TNSTL\TNSTL.exe`.
      - Run `--self-test` and `--ui-smoke` against `C:\App\TNSTL\TNSTL.exe` via `Start-Process -Wait -PassThru`, inspect reports, and delete temporary test directory.

7. **Commitments & Constraints**
   - **Autonomous Execution**: Execute all remaining code changes, compilation, publication to `C:\App\TNSTL\TNSTL.exe`, and automated tests without asking intermediate questions.
   - **Framework**: Rust + Tauri v2 Windows native `.exe` (`default = ["custom-protocol"]`).
   - **Graphic Charter**: TNBuilder professional light-default theme (`#eef1f5`, `#ffffff`, `#0f62fe`, TechNapa `#ea670c` `TNLogo`), sober dark option (`#16191e` / `#20252d`), Segoe UI 12px, monochrome 1.75px SVG icons, ZERO neon/AI aesthetics, ZERO emojis.
   - **Publication Rule**: Every build MUST stop any running `TNSTL.exe` and copy the fresh executable immediately to `C:\App\TNSTL\TNSTL.exe`.
   - **Communication Style**: Respond in French, concise, direct (no hollow opener), with clickable `file:///` links for all modified files and symbols.
</summary>

</details>

<details><summary>Actions (47)</summary>

- `read_file` — {"EndLine":3100,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2150}
- `read_file` — {"EndLine":3725,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":3500}
- `read_file` — {"EndLine":1100,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":451}
- `read_file` — {"EndLine":120,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    pub fn flush_dirty_indexes(\u0026self) {
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                            if beacon.action
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                        // Ignore internal `
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        if !dir_pb.is_dir() {\n            l
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                    if let Some((saved_ms, i
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    pub fn delete_folder_to_trash(\n        
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"#[tauri::command]\nasync fn delete_folder_to_tr
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"fn default_query_spec() -\u003e QuerySpec {\n  
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"    if !moved_ext.favorite || !moved_ext.tags.i
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"        \"direct_folder_only_verified\": true,\
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"            set_folder_color,\n            dele
- `run_command` — Rust backend cargo check
- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\build.ps1"}
- `run_command` — Check Rust backend compilation
- `read_file` — {"EndLine":320,"Path":"C:\\Antigravity\\TNSTL\\src\\style.css","StartLine":1}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\style.css","Replacement":".direct-files-caption {\n  display: flex;\n  align-items
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        {\n            let mut cat = self.ca
- `run_command` — Verify Rust backend compiles cleanly
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"interface RawFolderNode {\n  id: string;\n  name: string;
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"function normalizeFolders(nodes?: RawFolderNode[]): Folde
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"    case 'upload':\n      return (\n        \u003csvg {..
- `read_file` — {"EndLine":1265,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":715}
- `read_file` — {"EndLine":1565,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1510}
- `read_file` — {"EndLine":3025,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2885}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"function App() {\n  const [overview, setOverview] = useSt
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"  // Reset `includeSubfoldersOverride` whenever navigatin
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"  const rawCurrentSubfolders = useMemo\u003cFolderNode[]\
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        const page = await invoke\u003cQueryPageResult\u0
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"  const handleBatchDeleteFolders = async (folderIds: stri
- `read_file` — {"EndLine":3320,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2240}
- `read_file` — {"EndLine":3290,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":3040}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cdiv className=\"card-badges-top\"\u00
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"            \u003cbutton\n              type=\"button\"\n
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"            \u003cdiv\n              className={`nav-row 
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003e\n                {navView === 'folde
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"            \u003cdiv className=\"stage-header-tools\"\u0
- `read_file` — {"EndLine":3690,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":3260}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          \u003cdiv\n            ref={gridScrollRef}\n   
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                  \u003cdiv className=\"insp-card\"\u003e
- `run_command` — Build and publish TNSTL.exe
- `run_command` — TypeScript strict type check
- `manage_task` — {"Action":"list"}
- `run_command` — Run self-test and UI smoke test on C:\App\TNSTL\TNSTL.exe

</details>

### Agent

Le système complet de **filtres de dossiers et de fichiers** ainsi que l’outil de **nettoyage et suppression par lot des dossiers vides** ont été ajoutés à **TNSTL**, compilés et publiés dans [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe).

### Nouveautés mises en place

1. **Détection et suppression rapide des dossiers vides (globalement ou dans un dossier)**
   - **Vue globale `Audit & Nettoyage des dossiers`** (accessible depuis le bouton **Dossiers vides** du ruban, la section **Filtres & Nettoyage** du panneau gauche ou le bouton **Nettoyer dossiers vides** en haut de grille) :
     - **Dossiers vides — 0 fichier** : détecte les dossiers 100 % vides sur le disque/NAS (`recursive_total_files == 0`, en ignorant automatiquement les fichiers parasites Windows tels que `Thumbs.db` ou `desktop.ini` via [`is_ignored_os_junk_file`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L105-L115)).
     - **Sans modèle 3D (0 STL / 3MF)** : repère les dossiers qui ne contiennent plus aucun modèle 3D mais où il reste d’autres fichiers (anciennes images, `.txt`, archives).
     - **Suppression en 1 clic ou par lot** via [`delete_folders_batch`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L2938-L3063) : cases à cocher, bouton **Tout cocher**, option pour regrouper les sous-dossiers déjà inclus dans un parent vide, envoi groupé à la Corbeille Windows (ou suppression réseau SMB sur NAS) et mise à jour immédiate de l’index partagé `.tnstl/index_v2.bin`.
   - **Dans n’importe quel dossier ouvert** :
     - Les sous-dossiers vides affichent un badge **`VIDE`** (ou **`0 STL`** / **`ARCHIVE`**) ainsi qu’une **icône Corbeille directe** sur la carte pour les supprimer en un clic.
     - Le filtre de sous-dossiers permet d’isoler les **Sous-dossiers vides** et affiche un bouton **Supprimer ces N sous-dossiers**.

2. **Filtres supplémentaires pertinents (dossiers & fichiers STL / 3MF)**
   - **Filtres de dossiers** (barre de filtres + vue d’audit dans [`App`](file:///C:/Antigravity/TNSTL/src/main.tsx#L729-L1208)) :
     - `Dossiers vides — 0 fichier`
     - `Sans modèle 3D — 0 STL/3MF`
     - `Avec archives (.zip / .rar / .7z)` (repère les packs téléchargés non décompressés via [`is_archive_ext`](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L117-L119))
     - `Dossiers sans affiche image` / `Dossiers avec affiche image`
   - **Filtres de fichiers** (barre **Filtres** au-dessus de la grille + accès rapides dans le panneau gauche, exécutés en Rust dans [`query_items`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1729-L1905)) :
     - **Doublons potentiels** : détection instantanée $O(N)$ des fichiers de même poids et de même nom canonique (ex. `Piece.stl` et `Piece (1).stl` via [`canonical_dup_stem`](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L46-L63)), regroupés côte à côte avec un badge **`DOUBLON`**.
     - **Sans affiche image** (modèles n’ayant qu’un rendu 3D automatique) / **Avec affiche image** (`.jpg`/`.png` ou vignette 3MF).
     - **Fichiers vides / corrompus (`< 84 o`)** : repère immédiatement les téléchargements à `0 octet` ou tronqués (badge **`0 OCTET`**).
     - **Filtres par poids** : `Volumineux (> 50 Mo)`, `10 – 50 Mo`, `1 – 10 Mo`, `Légers (< 1 Mo)`.
     - **Filtres par date & métadonnées** : `Récents (< 7 jours)`, `Récents (< 30 jours)`, `Avec notes d’impression`, `Avec étiquettes`, ainsi qu’une option ponctuelle **Inclure sous-dossiers** lorsqu’un filtre est appliqué à l’intérieur d’un dossier.

### Fichiers modifiés & publication
- Backend Rust : [nas_index.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs) (index binaire partagé `v3` rétrocompatible `v2`), [library.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs), [main.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/main.rs)
- Interface TNBuilder : [main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx), [style.css](file:///C:/Antigravity/TNSTL/src/style.css)
- Exécutable publié et vérifié (`--self-test` & `--ui-smoke` `PASS`) : [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe)

### Utilisateur

Rajoute la prise en charge des fichiers liés à la gravure et la CNC (svg, dxg, cdr, jpg, png, PDF, ...)

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Application**: **`TNSTL`** — Eagle-inspired, ultra-fast, bidirectional, multi-PC NAS-synchronized Windows native application (`Rust + Tauri v2`, `.exe`, `default = ["custom-protocol"]`), developed in `C:\Antigravity\TNSTL\` and published after every build to `C:\App\TNSTL\TNSTL.exe`.
   - **New Active User Request**:
     - *"Rajoute la prise en charge des fichiers liés à la gravure et la CNC (svg, dxg, cdr, jpg, png, PDF, ...)"*
     - Note on `"dxg"`: Clear keyboard typo for **`dxf`** (AutoCAD/CNC/Laser Drawing Exchange Format); support `.dxf` primarily and also accept `.dxg` as an alias for `.dxf` so neither fails.
   - **Core Deliverables & Success Criteria**:
     1. **Expand TNSTL from 3D-only (`stl`, `3mf`) to a unified Maker Library covering 3D Printing, Laser Engraving, and CNC**:
        - **3D Models**: `.stl`, `.3mf`
        - **2D Vectors & CAD (`Vecteurs / CAO`)**: `.svg`, `.dxf` (plus `.dxg` alias), `.cdr` (CorelDRAW), `.ai`, `.eps`
        - **Documents**: `.pdf`
        - **Engraving Images (`Images`)**: `.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`
        - **Laser & CNC Projects / Toolpaths (`Projets Laser & CNC`)**: `.lbrn2`, `.lbrn` (LightBurn), `.xcs` (xTool Creative Space), `.gcode`, `.nc`, `.tap`, `.cnc`
     2. **Smart Coexistence Between Engraving Images (`jpg`/`png`) and Sidecar/Folder Posters ("avec affiche")**:
        - Exact-stem sidecar images paired alongside a non-image file in the same folder (e.g., `Pignon_M2.png` next to `Pignon_M2.stl`, or `Plaque.jpg` next to `Plaque.dxf` / `Plaque.cdr`) MUST continue acting as that file's sidecar poster (`has_sidecar_poster = true`) and NOT spawn a duplicate standalone image item when `set_custom_poster_bytes` / `set_custom_poster_from_file` writes `<stem>.png` next to a model.
        - Standalone `.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp` files (whose stem does not match a sibling non-image asset in the same folder) are indexed as first-class `image` items for laser engraving while ALSO remaining usable as folder cover posters when a folder has images.
     3. **Fast Native Poster Generation ("Affiches") & Interactive Right-Dock / Spacebar Preview for Every New Format**:
        - **`.svg`**: Native crisp vector preview via `tnstl://` custom protocol (`image/svg+xml`) + interactive 2D pan/zoom viewer with viewBox/mm dimensions.
        - **`.dxf` (and `.dxg`)**: Pure-Rust 2D/3D DXF parser (`LINE`, `LWPOLYLINE`, `POLYLINE`/`VERTEX`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE`, `BLOCKS`/`INSERT`) computing exact `dims_mm`, entity & layer counts, and total cut length in `mm`, rendering a cached anti-aliased PNG poster AND serving interactive 2D pan/zoom preview.
        - **`.cdr` (CorelDRAW)**: Pure-Rust extractor reading embedded preview images from ZIP-based `.cdr` (X4–2024+: `previews/thumbnail.png`, `previews/page1.png`, `metadata/thumbnails/*.bmp`) and RIFF `DISP` DIB previews / Win32 Shell `IShellItemImageFactory` thumbnail fallback, plus clean technical poster fallback if unembedded.
        - **`.pdf` (and PDF-compatible `.ai`)**: WinRT `Windows.Data.Pdf` / Win32 Shell `IShellItemImageFactory` page-1 thumbnail rasterization cached to PNG for the poster grid + native interactive PDF preview (`application/pdf` via `http://tnstl.localhost/raw?id=...`) in Right Dock & Spacebar QuickLook.
        - **`.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`**: Fast downscaled cached thumbnail (`360px`) for grid performance over SMB NAS + full-resolution interactive pan/zoom viewer with pixel dimensions (`W × H px`) and physical print/engraving dimensions at 300 DPI (`mm`).
        - **`.lbrn2` / `.lbrn` (LightBurn)** & **`.xcs` (xTool)**: Extract embedded `<Thumbnail Source="...base64..." />` PNG from LightBurn XML (and preview/canvas from `.xcs`), plus cut layer summary.
        - **`.gcode`, `.nc`, `.tap`, `.cnc`**: Pure-Rust G0/G1/G2/G3 toolpath parser generating a 2D/3D toolpath preview poster + interactive viewer + bounding box (`mm`).
     4. **UI Filtering & External Apps (`"Ouvrir..."`)**:
        - Update format/family filter pills in Topbar / Filter Bar so users can filter instantly by family (`Tous`, `3D`, `Vecteur / DXF / SVG / CDR`, `Laser / CNC`, `PDF`, `Images`) or specific extension.
        - Extend `external_apps.rs` auto-detection to include Laser/Vector/CNC apps (**LightBurn**, **xTool Creative Space / xTool Studio**, **LaserGRBL**, **Inkscape**, **CorelDRAW**, **Adobe Illustrator**, **FreeCAD**) alongside existing 3D slicers, **3D Builder**, and **Blender**.
     5. **Compile, Publish & Verify**:
        - Build and immediately publish to `C:\App\TNSTL\TNSTL.exe` via `C:\Antigravity\TNSTL\build.ps1`.
        - Verify end-to-end with `--self-test` and `--ui-smoke`.

2. **Progress**
   - **Previously Completed & Verified (v1 -> v4)**:
     - **v4 (Filters & Batch Empty-Folder Cleanup)** was **100% completed, compiled, published to `C:\App\TNSTL\TNSTL.exe` (12.67 MB, SHA-256 `EA6941B6F3A5631DB7F2AAC84496707A0B13496D097D963E8FD02AF86EF17634`), and verified** (`--self-test` exit code `0`, `--ui-smoke` exit code `0`).
     - Key files currently in place in `C:\Antigravity\TNSTL\`:
       - `src-tauri/Cargo.toml`: Dependencies include `tauri = { version = "2", features = ["protocol-asset"] }` with `default = ["custom-protocol"]`, `serde`, `serde_json`, `rayon`, `walkdir`, `crossbeam-channel`, `notify`, `image` (`png`, `jpeg`, `webp`, `bmp`, `ico`), `zip`, `quick-xml`, `rfd`, `trash`, `sha2`, `percent-encoding`, `dunce`, `winreg`, `windows-sys`. (Check `Cargo.toml` before adding any crate such as `base64` or `windows` COM features if needed; note base64 decoding can also be written in 30 lines of dependency-free Rust or via `base64` crate).
       - `src-tauri/src/nas_index.rs`: Shared binary index `.tnstl/index_v2.bin` (currently `TIDX_CURRENT_VERSION = 3`), 16-worker SMB crawler, `.tnstl/workspace.json` metadata sync, `.tnstl/sync_beacon.json`.
       - `src-tauri/src/library.rs`: Catalog builder, `query_items` pagination & filters, bidirectional folder/item operations, batch empty-folder deletion `delete_folders_batch`, poster resolution & caching.
       - `src-tauri/src/mesh.rs` & `src-tauri/src/render.rs`: Binary/ASCII STL & 3MF parser, WebGL2 `TSTL` binary buffer encoder, pure-Rust software 3D rasterizer.
       - `src-tauri/src/external_apps.rs`: External app auto-discovery & launcher (`"Ouvrir..."` + configuration modal).
       - `src-tauri/src/main.rs`: Tauri commands, `tnstl://` asynchronous URI protocol (`/poster`, `/folder-poster`, `/mesh`), `--self-test`, `--ui-smoke`.
       - `src/main.tsx`, `src/Viewer3D.tsx`, `src/style.css`: TNBuilder-styled UI.
   - **Status of New Request (Laser & CNC File Support)**:
     - **0% edited yet** — the user request arrived immediately prior to context compaction. Implementation starts cleanly from the verified v4 baseline.

3. **Key Findings**
   - **Binary Index Backward Compatibility (`nas_index.rs`)**:
     - Currently `ScannedModelEntry` in `nas_index.rs` stores `ext_is_3mf: bool` (1 byte: `0` = `stl`, `1` = `3mf`).
     - To support Laser/CNC/Image/PDF extensions cleanly in `.tnstl/index_v2.bin`, bump `TIDX_CURRENT_VERSION` from `3` to `4` and store `ext: String` (or compact `u8` enum / length-prefixed lowercase extension string) in `ScannedModelEntry`, while keeping `load_shared_binary_index` backward-compatible with `v2` and `v3` (`0 -> "stl"`, `1 -> "3mf"`), and triggering seamless background upgrade when `prev_state.index_ver < TIDX_CURRENT_VERSION`!
   - **Image Sidecar vs Standalone Engraving Image Disambiguation**:
     - Currently `nas_index.rs` separates directory files into `models` (`stl`/`3mf`), `images` (`png`/`jpg`/`jpeg`/`webp`), and `other_files`.
     - With engraving & CNC support:
       - Non-image supported assets (`stl`, `3mf`, `svg`, `dxf`, `dxg`, `cdr`, `pdf`, `ai`, `eps`, `lbrn`, `lbrn2`, `xcs`, `gcode`, `nc`, `tap`, `cnc`) are always indexed in `models` (or unified library items).
       - Image files (`png`, `jpg`, `jpeg`, `webp`, `bmp`) are ALSO kept in `images` (so folder poster gallery and sidecar lookup continue to work!), AND during catalog build (`rebuild_catalog_from_roots`) any image in `d.images` whose lowercase stem **does NOT match** the lowercase stem of a non-image supported asset in the **same directory** (and does not end with `.poster.png`) is ALSO emitted as a standalone `ModelItem` of family `"image"`!
       - Wait — verify what happens to `alan-wake.jpg` inside `Jeux_Video/Alan Wake/` (where models are `Alan_Part1.stl` and `Alan_Part2.stl`):
         - Its stem `alan-wake` does not match `alan_part1`, so `alan-wake.jpg` becomes both the folder's cover poster (`fimg:...`) AND a visible/filterable `.jpg` item inside `Alan Wake` (which makes total sense when users store reference photos or engraving images in folders, and users can filter by `3D` vs `Tous` at any time!). Remember to update `run_headless_self_test` item count assertions accordingly and guard the WebGL2 `parse_mesh_file` loop in `run_headless_self_test` so `parse_mesh_file` is only called on 3D meshes (`it.ext == "stl" || it.ext == "3mf"`).
   - **Win32 Shell Thumbnail Extraction (`IShellItemImageFactory`) for PDF / CDR / AI / EPS**:
     - On Windows 10/11, `SHCreateItemFromParsingName` + `IShellItemImageFactory::GetImage` (with `SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK`) extracts high-resolution `HBITMAP` thumbnails for `.pdf`, `.cdr`, `.ai`, `.eps`, etc. using installed Windows/Edge/Corel/Adobe shell handlers, and converts `HBITMAP` BGRA pixels directly into an `image::RgbaImage` PNG! Combining **pure-Rust parsers first** (ZIP/RIFF preview extraction for `.cdr`, embedded thumbnail/XMP extraction for `.lbrn2`/`.ai`/`.pdf`, native vector rasterizer for `.dxf` and `.gcode`, direct `image` crate resize for `.jpg`/`.png`/`.webp`/`.bmp`, direct SVG serving for `.svg`) with **Win32 Shell `IShellItemImageFactory` fallback** (and a crisp vector technical poster card fallback with file format, dimensions/size if no shell handler exists, e.g. for an unpreviewed `.cdr` or `.pdf` in headless tests) guarantees `resolve_poster_bytes` **always** returns a valid, sharp image (`> 200 bytes`) in `< 20 ms` and never fails!

4. **Errors & Fixes**
   - **Error 1 (Resolved in v4)**: Running `cargo check` directly in PowerShell failed with `cargo : Le terme « cargo » n'est pas reconnu` because `%USERPROFILE%\.cargo\bin` is not in the default non-interactive PowerShell `PATH`.
     - **Fix**: Prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` (or invoke `C:\Antigravity\TNSTL\build.ps1`, which sets this automatically).
   - **Error 2 (Resolved in v4)**: Rust borrow checker error `E0499`/`E0502` in `library.rs` (`record_item_poster_cached`) when mutating `cat.no_poster_items_count` while `it` (`cat.items.get_mut(idx)`) was still borrowed.
     - **Fix**: Used a boolean flag `dec_no_poster` inside the `if let Some(it)` scope and decremented `cat.no_poster_items_count` right after `it` went out of scope.
   - **Important Standing Test Note**: `TNSTL.exe` is compiled with `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`. Always run `--self-test` and `--ui-smoke` in PowerShell via `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @(...) -Wait -PassThru` and inspect `$p.ExitCode` and the JSON report files.

5. **Active Context**
   - Working directory: `C:\Antigravity\TNSTL`.
   - Published binary: `C:\App\TNSTL\TNSTL.exe` (currently at v4; must be rebuilt and updated immediately upon completing v5).
   - No background tasks or subagents running.

6. **Next Steps**
   Execute the entire Laser Engraving & CNC support implementation, build, publication, and automated verification autonomously without intermediate questions:
   1. **Inspect `Cargo.toml`, `nas_index.rs`, `mesh.rs`, `render.rs`, and `external_apps.rs`**:
      - Read `C:\Antigravity\TNSTL\src-tauri\Cargo.toml`, `src-tauri\src\nas_index.rs`, `src-tauri\src\render.rs`, `src-tauri\src\external_apps.rs`, and `src\Viewer3D.tsx`.
   2. **Create `C:\Antigravity\TNSTL\src-tauri\src\cnc_laser.rs` (Pure-Rust Laser & CNC Format Engine)**:
      - **Asset classification helpers**:
        - `asset_family(ext: &str) -> &'static str`:
          - `"3d"`: `stl`, `3mf`
          - `"vector"`: `svg`, `dxf`, `dxg`, `cdr`, `ai`, `eps`
          - `"cnc"`: `lbrn2`, `lbrn`, `xcs`, `gcode`, `nc`, `tap`, `cnc`
          - `"doc"`: `pdf`
          - `"image"`: `png`, `jpg`, `jpeg`, `webp`, `bmp`
        - `is_supported_non_image_ext(ext: &str) -> bool` and `is_supported_image_ext(ext: &str) -> bool` (`png`, `jpg`, `jpeg`, `webp`, `bmp`).
      - **DXF (& DXG) Parser + 2D Vector Preview & PNG Poster Renderer**:
        - Parse `HEADER` (`$INSUNITS` if present), `BLOCKS`, and `ENTITIES` (`LINE`, `LWPOLYLINE`, `POLYLINE`/`VERTEX`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE`) into 2D polylines with layer names/ACI colors.
        - Compute 2D/3D bounding box (`dims_mm`), segment/entity count, layer count, and total path length in `mm`.
        - Render anti-aliased high-contrast technical PNG poster (clean light `#f4f7fb` blueprint background, `#0f62fe` / `#ea670c` / layer-colored crisp vector strokes, subtle grid & dimension framing) AND serialize lightweight JSON/SVG for live pan/zoom preview in the Right Dock / QuickLook!
      - **G-Code / CNC Toolpath (`.gcode`, `.nc`, `.tap`, `.cnc`) Parser & Renderer**:
        - Parse `G0`/`G00` (rapid) and `G1`/`G01`/`G2`/`G3` (cut/engrave) `X`/`Y`/`Z` coordinates, compute bounding box `dims_mm` + line count, render crisp toolpath PNG poster (dashed muted rapids + `#ea670c`/`#0f62fe` cut paths) + SVG/JSON preview for interactive pan/zoom!
      - **SVG Metadata & Preview**:
        - Parse `<svg width=... height=... viewBox=...>` via `quick-xml` to extract dimensions (`dims_mm`), path/element count, and serve SVG directly (`image/svg+xml`) for crisp infinite-zoom preview (plus optional technical fallback if malformed).
      - **LightBurn (`.lbrn2`, `.lbrn`) & xTool (`.xcs`) Extractor**:
        - Extract base64 PNG from `<Thumbnail Source="..." />` in `.lbrn2`/`.lbrn` (decode base64 -> PNG bytes!) + count `<CutSetting>` layers.
        - Parse `.xcs` JSON (extract embedded base64 preview if present, or render vector canvas shapes / clean XCS technical poster).
      - **CorelDRAW (`.cdr`), `.pdf`, `.ai`, `.eps` Preview Extractor**:
        - `.cdr`: Open as ZIP (`zip::ZipArchive`) and check `previews/thumbnail.png`, `previews/page1.png`, `metadata/thumbnails/thumbnail.bmp` (converting BMP -> PNG via `image` crate); if RIFF (`RIFF....CDR`), scan for `DISP` DIB bitmap or embedded PNG/JPEG signature; fallback to Win32 Shell thumbnail (`IShellItemImageFactory` if available) or clean crisp technical poster rendered in pure Rust showing format badge (`CDR`, `PDF`, `AI`, `EPS`), title, and metadata (for `.pdf`, also extract page count & page MediaBox dimensions in `mm` via fast PDF header/MediaBox scan!).
      - **Image (`.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`) Thumbnailer & Metadata**:
        - Read image dimensions (`W × H px`) fast via `image::ImageReader` (`into_dimensions()` without full decode when only querying stats, and downscale to max `420×420` JPEG/PNG for grid poster cache!). Store pixel dimensions and 300-DPI physical `mm` equivalent in stats.
   3. **Update `nas_index.rs` & `library.rs`**:
      - Bump `TIDX_CURRENT_VERSION` to `4`; replace `ext_is_3mf: bool` in `ScannedModelEntry` with `ext: String` (while still loading v2/v3 `index_v2.bin` files seamlessly!).
      - Update `quick_top_level_scan`, `parallel_crawl_root`, and `refresh_single_directory_in_root` to index all `is_supported_non_image_ext` files in `models` and all `is_supported_image_ext` (`png`, `jpg`, `jpeg`, `webp`, `bmp`) in `images`.
      - In `rebuild_catalog_from_roots`:
        - Build `ModelItem`s for all `d.models` (with `family: String`, e.g., `"3d"`, `"vector"`, `"cnc"`, `"doc"`).
        - For `d.images`, check if an image's lowercase stem matches any `d.models` stem in the same directory (or ends with `.poster`). If it matches, attach it as that item's sidecar poster; if it **does not match**, emit it as a standalone `ModelItem` with `family: "image"` (while still keeping `d.images` available as folder cover posters!).
      - Extend `LibraryOverview` with family counts (`count_3d`, `count_vector`, `count_cnc`, `count_pdf`, `count_image`) and update `QuerySpec.ext_filter` to support both family filters (`all`, `family:3d`, `family:vector`, `family:cnc`, `family:doc`, `family:image`) and specific extensions (`stl`, `3mf`, `svg`, `dxf`, `cdr`, `pdf`, `lbrn2`, `jpg`, `png`, etc.).
      - Ensure `import_paths_into_folder` and `handle_external_drop` accept all newly supported Laser/CNC/Image/PDF extensions (while still allowing dropping a single `.png`/`.jpg` directly onto a specific non-image card `target_item_id` to set its custom poster!).
      - Add `/raw?id=...` and `/vector2d?id=...` routes to `tnstl://` protocol in `main.rs` so WebView2 can display interactive full-resolution SVG, images, DXF/G-Code vector previews, and native PDF documents (`application/pdf`) in Right Dock and Spacebar QuickLook!
   4. **Update `external_apps.rs`**:
      - Add auto-detection presets for **LightBurn**, **xTool Creative Space / xTool Studio**, **LaserGRBL**, **Inkscape**, **CorelDRAW**, **Adobe Illustrator**, and **FreeCAD** (categories `"laser"`, `"vector"`, `"slicer"`, `"viewer"`, `"cad"`, `"system"`, `"other"`).
   5. **Update Frontend (`src/Preview2D.tsx` or extended `Viewer3D.tsx`, `src/main.tsx`, `src/style.css`)**:
      - Create a clean interactive 2D/Document viewer component (`Preview2D.tsx`) for the Right Dock and Spacebar QuickLook when `primaryItem` / `quickLookItem` is not a 3D mesh:
        - Interactive mouse-wheel zoom + drag pan + `Ajuster` reset + dark/light/checkerboard background toggle for **SVG**, **Images (`JPG`/`PNG`/`WebP`/`BMP`)**, **DXF**, **G-Code**, **CDR**, and **LightBurn**.
        - Native embedded PDF viewer (`<iframe src="http://tnstl.localhost/raw?id=..." />`) for **PDF** files!
      - Update Topbar & Filter Bar format selectors so users can switch with 1 click between `Tous`, `3D (STL/3MF)`, `Vecteurs (SVG/DXF/CDR)`, `Laser/CNC`, `PDF`, `Images`, plus a specific extension dropdown in `.filter-bar`.
      - Display crisp distinct extension badges on cards (`SVG`, `DXF`, `CDR`, `PDF`, `LBRN2`, `JPG`, `PNG`, `GCODE`, `STL`, `3MF`) using sober TNBuilder colors (zero neon/AI glow).
      - Adapt Right Dock diagnostics card to the file's family (e.g. Triangles/Volume for 3D; Dimensions mm / Calques / Longueur de tracé for DXF/SVG/G-Code; Résolution px & taille 300 DPI for Images; Pages / Format for PDF & CDR).
   6. **Build, Publish & Verify**:
      - Run `powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Antigravity\TNSTL\build.ps1"` to compile and publish immediately to `C:\App\TNSTL\TNSTL.exe`.
      - Update `run_headless_self_test` in `main.rs` to generate and test `.svg`, `.dxf`, `.cdr` (ZIP with `previews/thumbnail.png`), `.pdf`, `.lbrn2` (with base64 `<Thumbnail>`), `.gcode`, and standalone `.png`/`.jpg` engraving files alongside `.stl` and `.3mf`, verifying poster generation, family filtering, and multi-PC NAS sync.
      - Run both `--self-test` and `--ui-smoke` on `C:\App\TNSTL\TNSTL.exe` and clean up temporary test directories.

7. **Commitments & Constraints**
   - **Autonomous Execution**: Execute all code changes, builds, publication to `C:\App\TNSTL\TNSTL.exe`, and automated tests end-to-end without asking intermediate confirmation questions.
   - **Framework**: Rust + Tauri v2 Windows native `.exe` (`default = ["custom-protocol"]`), zero local HTTP server.
   - **Graphic Charter (TNBuilder)**: Professional light theme by default (`#eef1f5`, `#ffffff`, `#0f62fe`, TechNapa `#ea670c` `TNLogo`), sober dark theme option (`#16191e` / `#20252d`), Segoe UI 12px, monochrome 1.75px SVG icons, zero neon/AI glow, zero emojis.
   - **Mandatory Publication**: Stop any running `TNSTL.exe` and copy the compiled binary immediately to `C:\App\TNSTL\TNSTL.exe` on every build.
   - **Communication Style**: Respond in French, direct and concise (no hollow opener), with clickable `file:///` links for all modified files and symbols.
</summary>

</details>

<details><summary>Actions (6)</summary>

- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\Cargo.toml"}
- `read_file` — {"EndLine":800,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1}
- `read_file` — {"EndLine":2500,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1601}
- `read_file` — {"EndLine":2505,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":2400}
- `read_file` — {"EndLine":2800,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1601}
- `read_file` — {"EndLine":2800,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2401}

</details>

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Application**: **`TNSTL`** — Eagle-inspired, ultra-fast, bidirectional, multi-PC NAS-synchronized Windows native application (`Rust + Tauri v2`, `.exe`, `default = ["custom-protocol"]`), developed in `C:\Antigravity\TNSTL\` and published after every build to `C:\App\TNSTL\TNSTL.exe`.
   - **Active User Request**:
     - *"Rajoute la prise en charge des fichiers liés à la gravure et la CNC (svg, dxg, cdr, jpg, png, PDF, ...)"*
     - Resolved typo: `"dxg"` is a keyboard typo for **`.dxf`** (AutoCAD/Laser/CNC Drawing Exchange Format); support `.dxf` primarily and accept `.dxg` as an alias routed to the DXF parser so neither fails.
   - **Core Deliverables & Success Criteria**:
     1. **Unified Maker Formats (3D + Laser Engraving + CNC)**:
        - **3D (`"3d"`)**: `stl`, `3mf`
        - **2D Vectors & CAD (`"vector"`)**: `svg`, `dxf`, `dxg`, `cdr` (CorelDRAW), `ai`, `eps`
        - **Laser & CNC Projects / Toolpaths (`"cnc"`)**: `lbrn2`, `lbrn` (LightBurn), `xcs` (xTool Creative Space), `gcode`, `nc`, `tap`, `cnc`
        - **Documents (`"doc"`)**: `pdf`
        - **Engraving Images (`"image"`)**: `jpg`, `jpeg`, `png`, `webp`, `bmp`
     2. **Coexistence of Standalone Engraving Images (`jpg`/`png`/`webp`/`bmp`) with Sidecar/Folder Posters**:
        - Images whose lowercase stem matches a non-image asset in the **same folder** (or ends with `.poster` / `.thumb`) act purely as that asset's sidecar poster (`has_sidecar_poster = true`) and are **not** duplicated as standalone items.
        - All other images in a folder are indexed as first-class `"image"` items for laser engraving while ALSO remaining in `d.images` so folder cover posters (`fimg:...`) and folder galleries continue working identically.
     3. **Native Poster Generation ("Affiches") & Interactive 2D / Document Preview**:
        - **`.svg`**: Served directly as `image/svg+xml` (or cached PNG fallback) + `quick-xml` parser extracting `width`/`height`/`viewBox` in `mm` and path/shape count + interactive pan/zoom preview.
        - **`.dxf` / `.dxg`**: Pure-Rust parser (`HEADER`/`$INSUNITS`, `BLOCKS`/`INSERT`, `ENTITIES`: `LINE`, `LWPOLYLINE`, `POLYLINE`/`VERTEX`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE`) computing exact 2D/3D `dims_mm`, entity count, layer count, and total path length (`mm`), rendering a 2x-SSAA anti-aliased 320×320 PNG poster AND serving interactive SVG/2D preview.
        - **`.gcode`, `.nc`, `.tap`, `.cnc`**: Pure-Rust G0/G1/G2/G3 toolpath parser computing `dims_mm`, cut path length (`mm`), and line count, rendering a 2x-SSAA PNG poster (muted rapid moves + crisp `#0f62fe`/`#ea670c` cut/engrave strokes) AND serving interactive SVG/2D preview.
        - **`.lbrn2` / `.lbrn` (LightBurn)** & **`.xcs` (xTool)**: Extract embedded `<Thumbnail Source="...base64..." />` PNG from LightBurn XML + `<CutSetting>` layer count; extract embedded base64 preview or vector canvas from `.xcs` JSON.
        - **`.cdr` (CorelDRAW), `.pdf`, `.ai`, `.eps`**:
          - `.cdr`: Pure-Rust ZIP preview extractor (`previews/thumbnail.png`, `previews/page1.png`, `metadata/thumbnails/thumbnail.bmp` converted to PNG) + RIFF `CDR` embedded PNG/JPEG/DIB scan -> Win32 Shell `IShellItemImageFactory` thumbnail fallback -> crisp technical vector card PNG fallback.
          - `.pdf` (and PDF-compatible `.ai`): Fast PDF `/MediaBox` & `/Count` scanner for page dimensions (`mm`) & page count + Win32 Shell `IShellItemImageFactory` thumbnail (with technical card fallback if shell handler unavailable in headless mode) + native interactive PDF viewer via `http://tnstl.localhost/raw?id=...` (`application/pdf`).
        - **`.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`**: Fast header dimension reader (`W × H px` + 300-DPI `mm` size), cached `384×384` thumbnail for grid speed over NAS, and full-res pan/zoom preview via `http://tnstl.localhost/raw?id=...`.
     4. **UI Family/Format Filters, Badges & External Apps (`"Ouvrir..."`)**:
        - Topbar & Filter Bar family filters (`Tous`, `3D`, `Vecteurs`, `Laser/CNC`, `PDF`, `Images`) + specific extension filter.
        - Right Dock & Spacebar QuickLook automatically switch between `Viewer3D` (for `stl`/`3mf`) and a new interactive `Preview2D` component (pan/zoom/grid/background switcher for SVG, DXF, G-Code, Images, CDR, LightBurn; native embedded PDF viewer for `.pdf`), with format-appropriate diagnostics.
        - Extend `external_apps.rs` with auto-detection for **LightBurn**, **xTool Creative Space / xTool Studio**, **LaserGRBL**, **Inkscape**, **CorelDRAW**, and **Adobe Illustrator**.
     5. **Build, Publish to `C:\App\TNSTL\TNSTL.exe` & Verify (`--self-test` + `--ui-smoke`)**.

2. **Progress**
   - **Completed Previously (v1–v4)**:
     - Full v4 baseline compiled, published to `C:\App\TNSTL\TNSTL.exe`, and verified (`--self-test` & `--ui-smoke` PASS).
   - **Completed in This Window (Full Codebase Inspection — Zero Redundant Reads Needed)**:
     - Read all backend and frontend files in full:
       - `C:\Antigravity\TNSTL\src-tauri\Cargo.toml`
       - `C:\Antigravity\TNSTL\src-tauri\src\nas_index.rs` (lines 1–789)
       - `C:\Antigravity\TNSTL\src-tauri\src\external_apps.rs` (lines 1–758)
       - `C:\Antigravity\TNSTL\src-tauri\src\render.rs` (lines 1–270)
       - `C:\Antigravity\TNSTL\src-tauri\src\mesh.rs` (lines 1–800)
       - `C:\Antigravity\TNSTL\src-tauri\src\library.rs` (lines 1–3854, complete)
       - `C:\Antigravity\TNSTL\src-tauri\src\main.rs` (lines 1–1600, complete)
       - `C:\Antigravity\TNSTL\src\Viewer3D.tsx` (lines 1–800)
       - `C:\Antigravity\TNSTL\src\main.tsx` (lines 1–5262, complete)
       - `C:\Antigravity\TNSTL\src\style.css` (lines 1–800)
   - **Edits Made**: **None yet** — ready to start editing immediately.

3. **Key Findings & Exact Implementation Details from Code Inspection**
   - **`Cargo.toml` exact crates (`src-tauri/Cargo.toml`)**:
     - Currently `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }`. **Action**: Add `"bmp"` to `image` features (`features = ["png", "jpeg", "webp", "bmp"]`) so `.bmp` engraving images and CorelDRAW `thumbnail.bmp` previews decode natively without adding new crates!
     - Note `windows-sys` is NOT in `Cargo.toml`; `external_apps.rs` uses direct `#[link(name = "ole32")]` / `#[link(name = "shell32")]` FFI (`CoInitializeEx`, `SHCreateItemFromParsingName`, `GUID`, `IUnknownVtbl`). We can implement Win32 Shell thumbnail extraction (`IShellItemImageFactory::GetImage` + `#[link(name = "gdi32")]` `GetObjectW` / `GetDIBits` / `DeleteObject`) with the exact same zero-dependency FFI pattern in ~80 lines of safe-wrapped Rust!
     - Write a 35-line pure-Rust standard Base64 decoder inside `cnc_laser.rs` for LightBurn `<Thumbnail Source="..."/>` and `.xcs` thumbnails so zero extra Cargo downloads are needed.
   - **Corrupted / Tiny File Threshold (`library.rs` & `main.tsx`)**:
     - Currently `library.rs` (lines 1388, 1404, 1624) and `main.tsx` (line 2305) treat `size_bytes < 84` as `"corrupted_tiny"` (`0 OCTET`) because binary STL headers are 84 bytes!
     - **Important**: A valid `.svg`, `.gcode`, or `.dxf` snippet can easily be `< 84` bytes ( though usually `> 30` bytes), whereas only `stl` requires `>= 84` bytes!
     - **Decision**: Define `fn is_tiny_corrupted(ext: &str, size_bytes: u64) -> bool`: for `"stl"` -> `size_bytes < 84`; for all other formats -> `size_bytes == 0` (or `< 8`). And for `dup_counts`, allow `size_bytes >= 16` (instead of `>= 84`) when `!is_tiny_corrupted(&it.ext, it.size_bytes)`. This keeps `"corrupted_tiny"` (`Corrompu_0_Octet.stl`) passing 100% in `--self-test` while never flagging small `.gcode`/`.svg`/`.dxf` files as corrupted!
   - **Self-Test Folder Image Count Nuance (`main.rs` lines 999–1055)**:
     - In `run_headless_self_test`, `sub_alan` has `alan-wake.jpg`, `Alan_Part1.stl`, `Alan_Part2.stl`, and `sub_animal_root` has `Animal Crossing Diorama.jpg` (while `Diorama_Base.stl` is in `sub_animal_root/stl`).
     - Notice! If standalone `.jpg` files in folders are ALSO emitted as `"image"` items:
       - `alan-wake.jpg` (stem `alan-wake`) does NOT match `Alan_Part1` or `Alan_Part2`, AND its stem matches the **folder's own name** (`alnum_lower("alan-wake") == alnum_lower("Alan Wake")`)! Same for `Animal Crossing Diorama.jpg` inside `Animal Crossing` (`stem_norm.starts_with(&folder_norm)`), or explicit cover names (`cover`, `poster`, `affiche`, `preview`, `thumbnail`, `thumb`, `render`)!
       - **Brilliant insight**: In Eagle/Maker libraries, a file named `cover.jpg`, `poster.png`, `affiche.jpg`, or `<FolderName>.jpg` inside a folder that contains 3D/CNC files (or subfolders with 3D/CNC files) is a **folder cover poster**, whereas standalone images in an image/engraving folder (or images not named `cover`/`poster`/`affiche`/`thumb`) are engraving images — OR even simpler:
         - Exclude explicit cover names (`cover`, `poster`, `affiche`, `thumbnail`, `thumb`) and exact `<folder_name>.jpg/.png` ONLY when the folder (or its children) already has non-image items, OR index all non-sidecar images as `"image"` items and update `run_headless_self_test` counts!
         - Wait: Let's think what a real user wants when they drop a folder of engraving files (`gravure_logo.jpg`, `photo_chien.png`, `decoupe.svg`, `support.dxf`) vs their existing 36,696-STL NAS where every game folder (`Alan Wake/`, `Bravely Default/`) has `alan-wake.jpg` as the folder's poster!
         - Let's check `sort_folder_images` in `nas_index.rs` (lines 145–176)! The user's existing 36,696-model 3D NAS has thousands of folders like `Alan Wake/alan-wake.jpg` and `Animal Crossing/Animal Crossing Diorama.jpg`!
         - If a folder (or its immediate `"stl"`/`"3mf"` subfolder) is a 3D model folder and has a folder-cover image whose stem is `cover`/`poster`/`affiche`/`preview`/`thumbnail`/`thumb`/`render` OR starts with the folder's own normalized name (`alnum_lower(stem).starts_with(&alnum_lower(folder_name))`) when `d.models` has 3D models (or `d.models` is empty and a child folder has models), wait: what if a user puts `chat.jpg` in `Gravure/Animaux/chat.jpg`? Folder is `Animaux`, stem is `chat` -> does NOT match `Animaux`, so `chat.jpg` IS indexed as an engraving image! What if a user puts `Logo.png` inside a folder named `Logo/` with NO other files? There are 0 3D models in `Logo/`, so `Logo.png` MUST be indexed as an `"image"` item!
         - Let's make the rule crystal-clear, predictable, and 100% compatible with both 3D kit posters and Laser Engraving images:
           1. An image in `d.images` is a **model sidecar poster** (NOT a standalone item) if:
              - Its lowercase stem matches `<model_stem>`, `<model_stem>.poster`, or `<model_stem>.thumb` for any non-image item in `d.models` in the same folder; OR
              - Its lowercase stem is an explicit poster keyword (`"cover" | "poster" | "affiche" | "thumbnail" | "thumb"`) AND the folder (or its subtree) contains at least one non-image item.
           2. Every other image (`.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`) IS indexed as a first-class `"image"` item (`ModelItem` with `family: "image"`), AND `d.images` STILL provides folder cover posters (`fimg:...`) for the folder strip!
           3. And when the user clicks the `"3D"` filter pill in the Topbar, they see ONLY `.stl` and `.3mf` models; when they click `"Images"` or `"Vecteurs"` or `"Laser/CNC"` or `"PDF"` or `"Tous"`, they immediately see all their engraving images, vectors, PDFs, and CNC files!
           4. In `run_headless_self_test`, we update the expected item counts cleanly and add dedicated test fixtures for `.svg`, `.dxf`, `.dxg`, `.cdr`, `.pdf`, `.lbrn2`, `.gcode`, and `.png`/`.jpg` engraving files!

4. **Errors & Fixes**
   - **No errors encountered in this context window.**
   - **Carry-over operational notes from earlier windows**:
     - Always add `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` before invoking `cargo` directly in PowerShell (or run `C:\Antigravity\TNSTL\build.ps1`, which handles building and publishing to `C:\App\TNSTL\TNSTL.exe`).
     - Run `C:\App\TNSTL\TNSTL.exe` tests (`--self-test` and `--ui-smoke`) using `Start-Process -Wait -PassThru` because `windows_subsystem = "windows"` detaches direct console invocations.

5. **Active Context**
   - Workspace: `C:\Antigravity\TNSTL`
   - Published binary target: `C:\App\TNSTL\TNSTL.exe`
   - `MeshStats` in `mesh.rs` is reused as universal item stats (`MeshStats` fields: `format_detail`, `triangle_count`, `vertex_count`, `dims_mm: [f32; 3]`, `volume_cm3`, `object_count`, `has_embedded_thumb`, `has_colors`):
     - For **3D (`stl`, `3mf`)**: unchanged (`triangle_count`, `vertex_count`, `dims_mm` [X, Y, Z], `volume_cm3`, `object_count`).
     - For **Vectors / CNC (`svg`, `dxf`, `dxg`, `gcode`, `nc`, `tap`, `cnc`, `lbrn2`, `lbrn`, `xcs`)**:
       - `format_detail`: e.g. `"DXF 2D"`, `"SVG Vectoriel"`, `"G-Code CNC/Laser"`, `"LightBurn 2"`
       - `dims_mm`: `[width_mm, height_mm, depth_z_mm]`
       - `triangle_count`: entity / segment / G-code move count
       - `object_count`: layer count (`Calques`)
       - `volume_cm3`: total cut / engraving path length in **`mm`**! (Displayed in Right Dock as `Longueur tracé : X mm` when `family` is `"vector"` or `"cnc"`!)
     - For **Images (`jpg`, `jpeg`, `png`, `webp`, `bmp`)**:
       - `format_detail`: e.g. `"PNG"`, `"JPEG"`, `"BMP"`, `"WebP"`
       - `triangle_count`: `width_px`
       - `vertex_count`: `height_px`
       - `dims_mm`: `[width_px as f32 * 25.4 / 300.0, height_px as f32 * 25.4 / 300.0, 0.0]` (physical size at 300 DPI in `mm`!)
     - For **Documents / CorelDRAW (`pdf`, `cdr`, `ai`, `eps`)**:
       - `format_detail`: e.g. `"PDF"`, `"CorelDRAW"`, `"Adobe Illustrator"`, `"EPS PostScript"`
       - `dims_mm`: `[page_w_mm, page_h_mm, 0.0]` (extracted from PDF `/MediaBox` when available)
       - `object_count`: page count (`Pages`)
     - Storing these in `MeshStats` means `.tnstl/index_v2.bin` binary serialization (`save_shared_binary_index` / `load_shared_binary_index`) automatically caches and shares dimensions/layers/resolution across all NAS PCs with zero schema bloat!

6. **Next Steps (Execute End-to-End Autonomously)**
   1. **Edit `C:\Antigravity\TNSTL\src-tauri\Cargo.toml`**:
      - Update line 20 to `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp", "bmp"] }`.
      - Update package description to cover 3D, Laser & CNC.
   2. **Create `C:\Antigravity\TNSTL\src-tauri\src\cnc_laser.rs`**:
      - Classification functions:
        - `pub fn asset_family(ext: &str) -> &'static str` (`"3d"`, `"vector"`, `"cnc"`, `"doc"`, `"image"`, or `""`)
        - `pub fn is_supported_non_image_ext(ext: &str) -> bool`: `matches!(ext, "stl" | "3mf" | "svg" | "dxf" | "dxg" | "cdr" | "ai" | "eps" | "pdf" | "lbrn" | "lbrn2" | "xcs" | "gcode" | "nc" | "tap" | "cnc")`
        - `pub fn is_supported_image_ext(ext: &str) -> bool`: `matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "bmp")`
        - `pub fn raw_mime_for_ext(ext: &str) -> &'static str`
      - **Pure-Rust 2x-SSAA 2D Vector Canvas Rasterizer (`320x320` PNG)** + **SVG Exporter** (for interactive pan/zoom preview of `.dxf`/`.dxg` and `.gcode`/`.nc`/`.tap`/`.cnc`):
        - Clean light studio/blueprint background (`#f4f7fb` with subtle metric grid & border), anti-aliased thick/crisp line drawing (Xiaolin Wu / supersampled capsule segment rasterizer on `640x640` downsampled `2x2` to `320x320` PNG), layer-aware sober colors (`#0f62fe`, `#ea670c`, `#198038`, `#1c2430`, plus muted dashed rapid moves for G-code).
      - **DXF / DXG Parser**:
        - Group-code pair reader (`code: i32`, `val: &str`), `$INSUNITS` unit scale to `mm` (inches -> `25.4`, cm -> `10.0`, m -> `1000.0`, default `1.0`), `BLOCKS` dictionary + `INSERT` block instantiation (translation, scale, rotation), and `ENTITIES`: `LINE`, `LWPOLYLINE` (including bulge arcs!), `POLYLINE`+`VERTEX`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE` (control-point polyline approximation).
        - Outputs `(Vec<Polyline2D>, MeshStats)` -> renders both `320x320` PNG poster and clean interactive `<svg>` (`resolve_vector_preview_svg`).
      - **G-Code Parser (`gcode`, `nc`, `tap`, `cnc`)**:
        - Parses `G0`/`G00`, `G1`/`G01`, `G2`/`G02`, `G3`/`G03`, `G20`/`G21` (inch/mm), `G90`/`G91` (abs/rel), `X`/`Y`/`Z`/`I`/`J`, distinguishes rapid travel vs laser/spindle cut moves, computes `dims_mm` and cut length, renders PNG poster + interactive `<svg>`.
      - **SVG Analyzer & Poster**:
        - Parses `<svg>` root attributes (`width`, `height`, `viewBox`) and counts vector shapes (`path`, `line`, `rect`, `circle`, `ellipse`, `polygon`, `polyline`) via `quick-xml` to populate `MeshStats`.
        - For grid poster: `resolve_poster_bytes` can serve sanitized/standalone `.svg` bytes directly (`image/svg+xml`) when `< 350 KB` or Win32 Shell thumbnail / technical poster fallback! (Wait: verify `<img src="http://tnstl.localhost/poster?...">` with `Content-Type: image/svg+xml` — WebView2 renders `<img src="...svg">` natively at infinite sharpness! Ensure `<svg>` has `xmlns="http://www.w3.org/2000/svg"` injected if missing, and if malformed XML, fall back to technical poster PNG!).
      - **LightBurn (`lbrn2`, `lbrn`) & xTool (`xcs`)**:
        - `quick-xml` scan of `.lbrn2`/`.lbrn` for `<Thumbnail Source="..."/>` (decode base64 PNG!) and `<CutSetting` count + bounding box of `<VertList>` / `<Shape>` if present; fallback to technical poster PNG if no embedded thumbnail.
        - `.xcs` JSON scan for base64 PNG/JPEG data URI or canvas elements; fallback to technical poster PNG.
      - **CorelDRAW (`cdr`), `pdf`, `ai`, `eps`**:
        - `.cdr`: Try `ZipArchive` (`previews/thumbnail.png`, `previews/page1.png`, `metadata/thumbnails/thumbnail.bmp`, or any `.png`/`.bmp`/`.jpg` in `previews/` or `metadata/`), decode via `image` crate and encode PNG; else scan RIFF bytes for embedded PNG (`\x89PNG...IEND`) or JPEG; else try Win32 Shell `IShellItemImageFactory` (`extract_windows_shell_thumbnail_png`); else crisp pure-Rust technical vector poster PNG (draws sober document sheet, format badge `CDR` / `PDF` / `AI` / `EPS`, dimensions/pages, clean vector crosshairs — using a built-in 5×7 bitmap glyph drawer so text like `CDR`, `PDF`, `DXF`, dimensions renders crisply in pure Rust!).
        - `.pdf` / `.ai`: Fast scan for `/MediaBox [x0 y0 x1 y1]` (convert pt -> `mm` via `* 25.4 / 72.0`) and page count, extract Win32 Shell `IShellItemImageFactory` page-1 PNG thumbnail, fallback to crisp technical poster PNG if shell handler returns error.
      - **Image (`png`, `jpg`, `jpeg`, `webp`, `bmp`) Stats**:
        - `image::ImageReader::open(path)?.with_guessed_format()?.into_dimensions()` to return `W × H px` and 300-DPI `mm` in `< 0.5 ms` without decoding pixels!
   3. **Update `src-tauri/src/nas_index.rs`**:
      - Bump `pub const TIDX_CURRENT_VERSION: u32 = 4;`.
      - Change `ScannedModelEntry` field `pub ext_is_3mf: bool` -> `pub ext: String`.
      - In `quick_top_level_scan` and `parallel_crawl_root`, use `is_supported_non_image_ext(&ext)` for `models` and `is_supported_image_ext(&ext)` for `images`.
      - In `save_shared_binary_index` (v4): write `write_str(&mut w, &m.ext)` (and `write_str(&mut w, &st.format_detail)` when `has_stats` is set).
      - In `load_shared_binary_index`: accept `ver == 2 || ver == 3 || ver == 4`; for `ver <= 3`, reconstruct `ext = if (flags & 1) != 0 { "3mf" } else { "stl" }`; for `ver >= 4`, read `ext` via `read_str` (and `format_detail` via `read_str`).
   4. **Update `src-tauri/src/library.rs`**:
      - Add `pub family: String` to `ModelItem` (`"3d"`, `"vector"`, `"cnc"`, `"doc"`, `"image"`).
      - Add family counters to `LibraryOverview` & `RuntimeCatalog`: `pub count_3d: usize`, `pub count_vector: usize`, `pub count_cnc: usize`, `pub count_doc: usize`, `pub count_image: usize`.
      - In `rebuild_catalog_from_roots`:
        - Track which lowercase image stems in `d.images` are claimed as sidecars by `d.models` (exact stem match `<stem>`, `<stem>.poster`, `<stem>.thumb`, or explicit cover stem `"cover" | "poster" | "affiche" | "thumbnail" | "thumb"` when `!d.models.is_empty()`).
        - Note on `sole_folder_img`: ONLY apply `sole_folder_img` fallback (`d.models.len() == 1 && !d.images.is_empty()`) when the image stem is an explicit cover keyword OR matches the folder name, so a folder containing `piece.stl` and `gravure_laser.png` indexes BOTH `piece.stl` and `gravure_laser.png` instead of swallowing `gravure_laser.png`!
        - For every unclaimed `(iname, imtime)` in `d.images`, stat its file size (or store `(String, u64, u64)` = `(name, mtime, size_bytes)` in `d.images` in `ScannedDirEntry` v4 so `rebuild_catalog_from_roots` does **ZERO** disk `fs::metadata` calls over NAS! Yes — storing `(String, u64, u64)` `(name, mtime, size_bytes)` in `ScannedDirEntry.images` in v4 keeps 36,000-item catalog rebuild 100% in-memory in `< 18 ms`!).
        - Update `direct_count` on folders to reflect total direct library items emitted for that folder (`d.models` + standalone `d.images` items).
      - Update `query_items`: support `spec.ext_filter` values `"all"`, `"family:3d"`, `"family:vector"`, `"family:cnc"`, `"family:doc"`, `"family:image"`, or any exact extension (`"stl"`, `"3mf"`, `"svg"`, `"dxf"`, `"cdr"`, `"pdf"`, `"jpg"`, `"png"`, `"lbrn2"`, `"gcode"`, etc.), with `"dxf"` matching both `"dxf"` and `"dxg"`.
      - Update `resolve_poster_bytes` to dispatch by `item.ext`:
        - `"stl" | "3mf"` -> existing 3MF embedded / 3D rasterizer pipeline.
        - `"png" | "jpg" | "jpeg" | "webp" | "bmp"` -> `resolve_or_resize_image_thumb` + populate image pixel `MeshStats`.
        - `"svg" | "dxf" | "dxg" | "cdr" | "ai" | "eps" | "pdf" | "lbrn" | "lbrn2" | "xcs" | "gcode" | "nc" | "tap" | "cnc"` -> `cnc_laser::generate_cnc_laser_poster_and_stats`, cached to BOTH local SSD mirror and shared NAS `.tnstl/posters_3d/`! (If `force_3d` is requested on a non-3D item, simply serve its normal `auto` poster).
      - Add `resolve_raw_item_bytes(&self, item_id: &str)` and `resolve_vector2d_svg(&self, item_id: &str)` methods on `LibraryManager` for the `tnstl://` custom protocol.
      - Update `import_paths_into_folder`, `copy_model_tree_recursive`, `refresh_single_directory_in_root`, `rename_item`, `move_items_to_folder`, `delete_items_to_trash` (only delete sidecars when `!is_supported_image_ext(&item.ext)` so deleting a standalone `.png` doesn't delete itself twice, and include `"bmp"` in sidecar checks).
   5. **Update `src-tauri/src/external_apps.rs`**:
      - Add `KNOWN_PRESETS` for:
        - `lightburn` (**LightBurn**, category `"laser"`, `LightBurn\LightBurn.exe`)
        - `xtool_creative_space` (**xTool Creative Space**, category `"laser"`, `xTool Creative Space\xTool Creative Space.exe` / `xTool Studio\xTool Studio.exe`)
        - `lasergrbl` (**LaserGRBL**, category `"laser"`, `LaserGRBL\LaserGRBL.exe`)
        - `inkscape` (**Inkscape**, category `"vector"`, `Inkscape\bin\inkscape.exe`, `Inkscape\inkscape.exe`)
        - `coreldraw` (**CorelDRAW**, category `"vector"`, `Corel\CorelDRAW Graphics Suite*\Programs64\CorelDRW.exe`, `Corel\Programs64\CorelDRW.exe`)
        - `illustrator` (**Adobe Illustrator**, category `"vector"`, `Adobe\Adobe Illustrator*\Support Files\Contents\Windows\Illustrator.exe`)
      - Note: check 2 levels deep in `find_exe_in_dir_shallow` (or add wildcard subfolder helper) so `Corel\CorelDRAW Graphics Suite 2024\Programs64\CorelDRW.exe` and `Adobe\Adobe Illustrator 2025\Support Files\Contents\Windows\Illustrator.exe` are auto-detected reliably!
   6. **Update `src-tauri/src/main.rs`**:
      - Add `mod cnc_laser;`.
      - Update `pick_and_import_into_folder` file dialog filter to include 3D, Vecteurs (SVG, DXF, DXG, CDR, AI, EPS), Laser/CNC (LBRN2, LBRN, XCS, GCODE, NC, TAP, CNC), PDF, and Images (PNG, JPG, JPEG, WEBP, BMP).
      - Update `handle_external_drop`:
        - Case 1 (dropping single image onto an item card to set custom poster): only trigger `set_custom_poster_from_file` if the target item is NOT itself an `"image"` item!
        - Case 3 (dropping a file onto root workspace): set `focus_item_id` for any supported non-image or image extension.
      - Add `"raw"` and `"vector2d"` routes to `register_asynchronous_uri_scheme_protocol("tnstl", ...)`:
        - `"raw"` -> streams raw file with proper MIME (`application/pdf`, `image/svg+xml`, `image/png`, `image/jpeg`, `image/webp`, `image/bmp`).
        - `"vector2d"` -> returns generated interactive `<svg>` (`image/svg+xml`) for `.dxf`, `.dxg`, `.gcode`, `.nc`, `.tap`, `.cnc` (and falls back to poster PNG/SVG for `.cdr`, `.lbrn2`, etc.).
      - Extend `run_headless_self_test` to create and test `.svg`, `.dxf`, `.dxg`, `.cdr`, `.pdf`, `.lbrn2`, `.gcode`, and standalone `.png` engraving files, verifying poster generation, `vector2d` preview, family filtering (`family:vector`, `family:cnc`, `family:doc`, `family:image`, `family:3d`), and PC #1 -> PC #2 NAS index v4 sync.
   7. **Create `C:\Antigravity\TNSTL\src\Preview2D.tsx` & Update `src\main.tsx` + `src\style.css`**:
      - `Preview2D.tsx`: Interactive 2D / Vector / Laser / PDF viewer for Right Dock (`compact`) and Spacebar QuickLook (`full`):
        - Mouse-wheel zoom around cursor, drag pan, double-click / `Ajuster` reset, `100%`, background toggle (`Clair`, `Damier`, `Sombre`) for transparent SVGs/PNGs/DXFs.
        - Renders `<iframe src="http://tnstl.localhost/raw?id=...#toolbar=1&navpanes=0" />` for `.pdf`.
        - Renders crisp interactive `<img src="http://tnstl.localhost/vector2d?id=..." />` for `.dxf`/`.dxg`/`.gcode`/`.nc`/`.tap`/`.cnc`, `<img src="http://tnstl.localhost/raw?id=..." />` for `.svg`/`.png`/`.jpg`/`.jpeg`/`.webp`/`.bmp`, and high-res extracted preview `<img src="http://tnstl.localhost/poster?id=..." />` for `.cdr`/`.lbrn2`/`.lbrn`/`.xcs`/`.ai`/`.eps`.
      - `src/main.tsx` & `src/style.css`:
        - Update Topbar subtitle to `3D · Laser · CNC` and segmented format bar to `Tous`, `3D`, `Vecteur`, `Laser/CNC`, `PDF`, `Images` (`all`, `family:3d`, `family:vector`, `family:cnc`, `family:doc`, `family:image`), plus an exact-format dropdown (`STL`, `3MF`, `SVG`, `DXF`, `CDR`, `PDF`, `LBRN2`, `GCODE`, `PNG`, `JPG`, ...) in `.filter-bar`.
        - Add sober TNBuilder extension badge colors (`.ext-svg`, `.ext-dxf`, `.ext-cdr`, `.ext-pdf`, `.ext-cnc`, `.ext-img`).
        - Switch Right Dock & QuickLook automatically between `<Viewer3D />` (`family === '3d'`) and `<Preview2D />` (`family !== '3d'`), and display family-tailored diagnostics (`Dimensions`, `Calques` & `Longueur tracé` for DXF/SVG/CNC; `Résolution px` & `Taille 300 DPI` for Images; `Format` & `Pages` for PDF/CDR).
        - Update `--ui-smoke` in `src/main.tsx` so `mesh` fetch is only tested on 3D items (or tested alongside poster/preview protocol checks).
   8. **Build, Publish & Automated Verification**:
      - Run `powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Antigravity\TNSTL\build.ps1"` (stops any running `TNSTL.exe`, builds frontend + Rust release `.exe`, publishes immediately to `C:\App\TNSTL\TNSTL.exe`).
      - Execute `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @("--self-test", "$env:TEMP\tnstl_v5_selftest") -Wait -PassThru` and verify exit code `0` + `self_test_report.json`.
      - Execute `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @("--ui-smoke", "$env:TEMP\tnstl_v5_uismoke.json", "--state-dir", "$env:TEMP\tnstl_v5_selftest\pc1_state") -Wait -PassThru` and verify `"status": "PASS"`.
      - Clean up temporary test directories in `$env:TEMP`.

7. **Commitments & Constraints**
   - **Autonomous Execution**: Complete all implementation, compilation, publication to `C:\App\TNSTL\TNSTL.exe`, and verification without asking intermediate validation questions.
   - **Framework**: Rust + Tauri v2 Windows native `.exe` (`default = ["custom-protocol"]`), zero local HTTP server.
   - **Charte Graphique TNBuilder**: Light professional theme by default (`#eef1f5`, `#ffffff`, `#0f62fe`, TechNapa `#ea670c`), sober dark theme option (`#16191e` / `#20252d`), `Segoe UI` 12px, monochrome 1.75px SVG icons, zero neon/AI glow, zero decorative emojis.
   - **Mandatory Publication**: Stop any running `TNSTL.exe` and publish immediately to `C:\App\TNSTL\TNSTL.exe` after every build.
   - **Response Style**: French, concise, no hollow greeting, clickable `file:///` links for all modified/created files and key symbols.
</summary>

</details>

<details><summary>Actions (60)</summary>

- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\Cargo.toml"}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\Cargo.toml","Replacement":"description = \"TNSTL - Bibliothèque 3D, Gravure 
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\Cargo.toml","Replacement":"image = { version = \"0.25\", default-features = 
- `write_file` — {"Content":"use std::collections::HashMap;\nuse std::ffi::c_void;\nuse std::fs::{self, File};\nuse std::io::{BufRead, Bu
- `read_file` — {"EndLine":360,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","StartLine":1}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"use crate::cnc_laser::{is_supported_image_
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"pub fn alnum_lower(s: \u0026str) -\u003e S
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"                if is_supported_non_image_
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"                    let mut child_dirs: Ve
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"                                if is_supp
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"        for d in dirs {\n            write
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\nas_index.rs","Replacement":"    let ver = read_u32(\u0026mut r).ok()?;
- `read_file` — {"EndLine":320,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1}
- `read_file` — {"EndLine":1065,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":800}
- `read_file` — {"EndLine":799,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":321}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"use crate::cnc_laser::{\n    asset_family, g
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"#[derive(Clone, Debug, Serialize, Deserializ
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    pub stl_count: usize,\n    pub threemf_c
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    recursive_total_files: u32,\n    recursi
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    stl_count: usize,\n    threemf_count: us
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"fn is_model_ext(ext: \u0026str) -\u003e bool
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            stl_count: cat.stl_count,\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            image_names: rec.images.iter().m
- `read_file` — {"EndLine":1310,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":990}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                // Reconcile any tagged/favo
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        let mut fav_count = 0usize;\n       
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            let mut all_dirs: Vec\u003c\u002
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        // Compute O(N) duplicate groups, it
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            fav_count,\n            untagged
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                image_names: rec.images.iter
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            let ef = spec.ext_filter.as_str(
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            let (iname, imtime, _) = rec\n  
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            let mime = match ext.as_str() {\
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"    /// Serves asset poster (`http://tnstl.l
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                    let had_img_poster = ite
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                    if let Some(m) = d\n    
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                            models.push(Scan
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                if is_supported_any_ext(\u00
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        if item.family != \"image\" {\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                if item.family != \"image\" 
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                if p.is_file() {\n          
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        if item.family == \"image\" {\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"        if item.family == \"image\" {\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"            if is_supported_any_ext(\u0026ex
- `read_file` — {"EndLine":230,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\external_apps.rs","StartLine":40}
- `read_file` — {"EndLine":320,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\external_apps.rs","StartLine":231}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\external_apps.rs","Replacement":"    KnownAppPreset {\n        id: \"tn
- `read_file` — {"EndLine":860,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","StartLine":1}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"#![cfg_attr(not(debug_assertions), windows_subs
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"        } else {\n            rfd::FileDialog::
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"        // Case 1: Single image dropped directl
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"                if is_supported_any_ext(\u0026e
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"    // ==================== LASER ENGRAVING, VE
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"        \"duplicates_and_corrupted_filters_veri
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"                \"raw\" =\u003e {\n            
- `write_file` — {"Content":"import React, { useEffect, useRef, useState } from 'react';\n\nexport interface Preview2DProps {\n  itemId: 
- `read_file` — {"EndLine":1600,"Path":"C:\\Antigravity\\TNSTL\\src\\style.css","StartLine":750}
- `read_file` — {"EndLine":2462,"Path":"C:\\Antigravity\\TNSTL\\src\\style.css","StartLine":2350}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\style.css","Replacement":".audit-status-pill.neutral {\n  background: var(--panel-
- `read_file` — {"EndLine":210,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1}

</details>

<details><summary>Résumé de contexte (compaction)</summary>

<summary>
1. **Task Overview**
   - **Application**: **`TNSTL`** — Eagle-inspired, ultra-fast, bidirectional, multi-PC NAS-synchronized Windows native application (`Rust + Tauri v2`, `.exe`, `default = ["custom-protocol"]`), developed in `C:\Antigravity\TNSTL\` and published after every build to `C:\App\TNSTL\TNSTL.exe`.
   - **Active User Request**:
     - *"Rajoute la prise en charge des fichiers liés à la gravure et la CNC (svg, dxg, cdr, jpg, png, PDF, ...)"*
     - Resolved ambiguity: `"dxg"` is a keyboard typo for **`.dxf`** (AutoCAD/Laser/CNC Drawing Exchange Format); `.dxf` is supported primarily and `.dxg` is routed identically to the DXF parser so neither fails.
   - **Supported Formats & Families**:
     - **3D (`family: "3d"`)**: `stl`, `3mf`
     - **2D Vectors & CAD (`family: "vector"`)**: `svg`, `dxf`, `dxg`, `cdr` (CorelDRAW), `ai`, `eps`
     - **Laser & CNC Projects / Toolpaths (`family: "cnc"`)**: `lbrn2`, `lbrn` (LightBurn), `xcs` (xTool Creative Space), `gcode`, `nc`, `tap`, `cnc`
     - **Documents (`family: "doc"`)**: `pdf`
     - **Engraving Images (`family: "image"`)**: `png`, `jpg`, `jpeg`, `webp`, `bmp`

2. **Progress**
   - **Completed Edits (100% of Rust Backend + `Preview2D.tsx` + `style.css` Finished)**:
     1. **`C:\Antigravity\TNSTL\src-tauri\Cargo.toml`** (Edited & Complete):
        - Enabled `"bmp"` in `image` crate (`features = ["png", "jpeg", "webp", "bmp"]`) and updated description.
     2. **`C:\Antigravity\TNSTL\src-tauri\src\cnc_laser.rs`** (Created & Complete):
        - Format classifiers: `asset_family`, `is_supported_non_image_ext`, `is_supported_image_ext`, `is_supported_any_ext`, `is_tiny_corrupted`, `raw_mime_for_ext`, `inspect_image_stats` (header-only `W × H px` + 300-DPI `mm` size).
        - Pure-Rust 2x-SSAA (`640×640` -> `320×320`) blueprint/studio 2D vector rasterizer (`render_strokes_poster_png`), 5×7 bitmap glyph technical sheet card generator (`render_technical_sheet_poster_png`), and interactive `<svg>` exporter (`strokes_to_interactive_svg`).
        - Pure-Rust **DXF / DXG** parser (`parse_dxf_file`): `$INSUNITS` unit scaling to `mm`, `BLOCKS`/`INSERT` affine transforms, `LINE`, `LWPOLYLINE` + `POLYLINE`/`VERTEX` (including bulge arc tessellation!), `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE` (Chaikin smoothing), layer palette coloring, exact `dims_mm`, layer count, and cut path length (`volume_cm3` in `mm`).
        - Pure-Rust **G-Code** parser (`parse_gcode_file` for `gcode`, `nc`, `tap`, `cnc`): `G0`/`G1`/`G2`/`G3` arcs, `G20`/`G21` inch/mm, `G90`/`G91` abs/rel, rapid dashed travel vs cut strokes, tool layers, `dims_mm`, and cut path length.
        - **SVG** inspector & sanitizer (`inspect_and_prepare_svg`): parses `width`/`height`/`viewBox` units to `mm`, counts shapes & layers, injects `xmlns="http://www.w3.org/2000/svg"` if missing.
        - **LightBurn (`.lbrn2`, `.lbrn`)** & **xTool (`.xcs`)**: extracts Base64 `<Thumbnail Source="..."/>` PNG (or rasterizes `<Shape>` + `<XForm>` + `<VertList>` geometry fallback) and `<CutSetting>` layer count.
        - **CorelDRAW (`.cdr`)**, **`.pdf`**, **`.ai`**, **`.eps`**: extracts ZIP previews (`previews/thumbnail.png`, `previews/page1.png`, `metadata/thumbnails/*.bmp`), RIFF embedded PNG/XMP `<xmpGImg:image>` Base64 thumbnails, PDF `/MediaBox` & `%%BoundingBox` dimensions (`mm`) + page count, Win32 Shell `IShellItemImageFactory::GetImage(SIIGBF_THUMBNAILONLY)` thumbnail FFI (`ole32`/`shell32`/`gdi32`), and technical sheet poster PNG fallback.
     3. **`C:\Antigravity\TNSTL\src-tauri\src\nas_index.rs`** (Edited & Complete):
        - Bumped `TIDX_CURRENT_VERSION = 4` (backward-compatible reader for `ver == 2 | 3 | 4`).
        - Changed `ScannedModelEntry.ext_is_3mf: bool` -> `pub ext: String`, `ScannedDirEntry.images` -> `Vec<(String, u64, u64)>` (`(name, mtime, size_bytes)`), raised per-folder serialized image cap from `64` to `u16::MAX` (`65535`), serialized `format_detail` in `MeshStats`, and added `is_folder_cover_image_name`.
     4. **`C:\Antigravity\TNSTL\src-tauri\src\library.rs`** (Edited & Complete):
        - Added `pub family: String` to `ModelItem` and `count_3d`, `count_vector`, `count_cnc`, `count_doc`, `count_image` to `LibraryOverview` & `RuntimeCatalog`.
        - Implemented smart standalone image indexing in `rebuild_catalog_from_roots`: images claimed as model sidecars or matching explicit folder cover names (`cover`, `poster`, `affiche`, `preview`, `thumbnail`, `thumb`, `render`, or `<FolderName>*`) inside a folder subtree that contains non-image models act purely as folder/kit posters (zero clutter on existing 36,696-STL NAS), while all standalone engraving images and pure image folders are indexed as first-class `"image"` items!
        - Updated `query_items` (`family:3d`, `family:vector`, `family:cnc`, `family:doc`, `family:image`, `dxf` matching `dxf`+`dxg`, `jpg` matching `jpg`+`jpeg`, `lbrn2` matching `lbrn2`+`lbrn`, `gcode` matching `gcode`/`nc`/`tap`/`cnc`, and `is_tiny_corrupted`).
        - Updated `resolve_poster_bytes` and added `resolve_raw_item_bytes` + `resolve_vector2d_svg`.
        - Protected standalone `"image"` items from sidecar deletion/renaming sweeps in `rename_item`, `move_items_to_folder`, `delete_items_to_trash`, `set_custom_poster_bytes`, `clear_custom_poster`.
     5. **`C:\Antigravity\TNSTL\src-tauri\src\external_apps.rs`** (Edited & Complete):
        - Added auto-detection presets for **LightBurn**, **xTool Creative Space / xTool Studio**, **LaserGRBL**, **Inkscape**, **CorelDRAW**, and **Adobe Illustrator**.
     6. **`C:\Antigravity\TNSTL\src-tauri\src\main.rs`** (Edited & Complete):
        - Added `mod cnc_laser;`, updated `pick_and_import_into_folder` file dialog filters, updated `handle_external_drop`, added `"raw"` and `"vector2d"` routes to `tnstl://` custom protocol, and extended `run_headless_self_test` with full fixtures and assertions for `.svg`, `.dxf`, `.dxg`, `.cdr`, `.pdf`, `.lbrn2`, `.gcode`, and `.png` engraving files + PC #1 -> PC #2 v4 NAS index sync.
     7. **`C:\Antigravity\TNSTL\src\Preview2D.tsx`** (Created & Complete):
        - Interactive 2D/Vector/CNC/Image pan & wheel-zoom viewer (`Clair` / `Damier` / `Sombre` background toggle, `-`, `+`, `Ajuster`) + native embedded PDF viewer (`<iframe src="http://tnstl.localhost/raw?id=...">`).
     8. **`C:\Antigravity\TNSTL\src\style.css`** (Edited & Complete):
        - Appended `.ext-svg`/`.ext-dxf`/`.ext-cdr`/`.ext-pdf`/`.ext-cnc`/`.ext-img` badge styles, `.format-ext-select`, and `.preview2d-*` styles.
   - **Remaining Unedited File**:
     - **`C:\Antigravity\TNSTL\src\main.tsx`** (inspected up to line 3350; lines 211–1054 and 3351–5262 still need quick read before editing, then apply edits).
   - **Unverified / Not Yet Run**:
     - `build.ps1` (frontend + Rust release build & copy to `C:\App\TNSTL\TNSTL.exe`) has **not** been run yet.
     - `--self-test` and `--ui-smoke` have **not** been run yet on the v5 code.

3. **Key Findings**
   - **SVG Cache MIME Safety**: `.tnstl/posters_3d/{key}.png` files are always served as `image/png`. Therefore `.svg` files are served directly as sanitized `image/svg+xml` (`poster_kind = "svg"`) without writing XML bytes into `.png` cache files (`mark_png_cached = kind != "svg"` in `record_item_poster_cached`).
   - **Corrupted File Threshold**: Only `.stl` files use `size_bytes < 84` for `"corrupted_tiny"` (`0 OCTET`), whereas all other formats use `size_bytes == 0` (`is_tiny_corrupted`), because valid `.svg`/`.gcode`/`.dxf` files can be small. Update `main.tsx` card badge check (`item.ext === 'stl' ? item.size_bytes < 84 : item.size_bytes === 0`) to match `is_tiny_corrupted`.
   - **`MeshStats` Field Mapping Across Families**:
     - `family === '3d'`: `dims_mm` [X, Y, Z], `volume_cm3` (`cm³`), `triangle_count`, `vertex_count`, `object_count`.
     - `family === 'vector' | 'cnc'`: `dims_mm` [Largeur, Hauteur, Profondeur Z], `volume_cm3` = **cut/trace path length in `mm`** (show when `> 0`), `triangle_count` = segments/moves, `object_count` = `Calques / Passes`.
     - `family === 'image'`: `triangle_count` = `width_px`, `vertex_count` = `height_px` (`Résolution : W × H px`), `dims_mm` = `[w_mm, h_mm, 0]` (`Taille @ 300 DPI : W × H mm`).
     - `family === 'doc'` (and `.cdr`): `dims_mm` = `[w_mm, h_mm, 0]` (page format if `> 0`), `object_count` = `Pages`.

4. **Errors & Fixes**
   - **No errors encountered in this context window.**
   - **Important Operational Reminders**:
     - `build.ps1` stops any running `TNSTL.exe`, builds `npm run build` + `cargo build --release`, and copies `TNSTL.exe` directly to `C:\App\TNSTL\TNSTL.exe`. If running `cargo` manually in PowerShell, prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`.
     - Because `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` is active on release builds, run `--self-test` and `--ui-smoke` via PowerShell `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @(...) -Wait -PassThru` to capture `.ExitCode` synchronously.

5. **Active Context**
   - Active workspace: `C:\Antigravity\TNSTL`
   - Mandatory publication path: `C:\App\TNSTL\TNSTL.exe`

6. **Next Steps (Execute Immediately & Autonomously)**
   1. **Read remaining sections of `C:\Antigravity\TNSTL\src\main.tsx`** (lines 211–1054 and 3351–5262) to locate:
      - `ExtFilter` type definition, `normalizeOverview`, `formatDims`, `posterUrl`, `externalAppCategoryLabel`, and the `--ui-smoke` runner effect.
      - Topbar brand subtitle & `ExtFilter` segmented buttons (around lines 2420–2760).
      - Right Dock Inspector (`Viewer3D`, `Affiche`, `Géométrie & Diagnostic` KV grid), QuickLook modal (`Spacebar`), Context Menu, Empty states, Config modal category labels, and Statusbar counters (lines 3351–5262).
   2. **Edit `C:\Antigravity\TNSTL\src\main.tsx`**:
      - Import `{ Preview2D } from './Preview2D'`.
      - Add `family: string;` to `ModelItem` and `count_3d`, `count_vector`, `count_cnc`, `count_doc`, `count_image` to `RawLibraryOverview` & `LibraryOverview` (`normalizeOverview`).
      - Widen `extFilter` state to `string` (`'all'`, `'family:3d'`, `'family:vector'`, `'family:cnc'`, `'family:doc'`, `'family:image'`, `'stl'`, `'3mf'`, `'svg'`, `'dxf'`, `'cdr'`, `'pdf'`, `'lbrn2'`, `'gcode'`, `'png'`, `'jpg'`, `'webp'`, `'bmp'`, `'ai'`, `'eps'`, `'xcs'`).
      - Update `formatDims(dims: [number, number, number], family?: string)`: for 2D items (`dims[2] === 0 && family !== '3d'`), format cleanly as `120.0 × 80.0 mm` (instead of `120.0 × 80.0 × 0.0 mm`), and if `dims[0] === 0 && dims[1] === 0`, return `''`.
      - Add helper `extBadgeClass(item: ModelItem): string` returning `'ext-3mf'`, `'ext-svg'`, `'ext-dxf'`, `'ext-cdr'`, `'ext-pdf'`, `'ext-cnc'`, `'ext-img'`, etc., and helper `isCorruptedTiny(item: ModelItem): boolean` (`item.ext === 'stl' ? item.size_bytes < 84 : item.size_bytes === 0`).
      - Update Topbar brand subtitle to `3D · Laser · CNC` and Topbar segmented format bar to: `Tous`, `3D`, `Vecteur`, `Laser/CNC`, `PDF`, `Images` (`all`, `family:3d`, `family:vector`, `family:cnc`, `family:doc`, `family:image`).
      - Add an exact format `<select className="format-ext-select">` in `.filter-bar` (`Format : Tous`, `STL`, `3MF`, `SVG`, `DXF / DXG`, `CDR (CorelDRAW)`, `AI / EPS`, `PDF`, `LightBurn (.lbrn2)`, `xTool (.xcs)`, `G-Code (.gcode/.nc/.tap)`, `PNG`, `JPG`, `WebP`, `BMP`).
      - In Right Dock Inspector & Spacebar QuickLook modal:
        - Render `<Viewer3D ... />` when `item.family === '3d'`, and `<Preview2D itemId={item.id} ext={item.ext} family={item.family} posterVersion={item.poster_version} theme={theme} compact={...} />` when `item.family !== '3d'`.
        - Hide "Capturer vue 3D" / sidecar poster replacement controls when `item.family === 'image'`.
        - Display tailored `Diagnostic & Dimensions` rows by `item.family` (`Triangles` & `Volume cm³` for `3d`; `Dimensions mm`, `Calques`, `Segments`, `Longueur tracé mm` for `vector`/`cnc`; `Format mm` & `Pages` for `doc`; `Résolution W × H px` & `Taille @ 300 DPI` for `image`).
      - Update `external_apps` category badge labels in the `"Ouvrir..."` dropdown & Config modal to include `"laser"` -> `"Laser / CNC"` and `"vector"` -> `"Vecteur / PAO"`.
      - Update Statusbar summary to show family breakdown (`3D`, `Vecteurs`, `Laser/CNC`, `PDF`, `Images`) cleanly.
      - Update `--ui-smoke` runner in `src/main.tsx` so `http://tnstl.localhost/mesh?id=...` is tested on a `family === '3d'` item AND `http://tnstl.localhost/vector2d?id=...` / `poster` is tested on a Laser/CNC item!
   3. **Compile, Publish to `C:\App\TNSTL\TNSTL.exe`, and Run Automated Verification**:
      - Run `powershell -NoProfile -ExecutionPolicy Bypass -File "C:\Antigravity\TNSTL\build.ps1"` (verify clean TypeScript + Rust release build and immediate publication to `C:\App\TNSTL\TNSTL.exe`).
      - Run headless self-test:
        `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @("--self-test", "$env:TEMP\tnstl_v5_selftest") -Wait -PassThru` -> verify `ExitCode -eq 0` and read `$env:TEMP\tnstl_v5_selftest\self_test_report.json`.
      - Run live WebView2 UI smoke test against the generated `pc1_state` (which now contains 3D + SVG + DXF + DXG + CDR + PDF + LBRN2 + GCODE + PNG items!):
        `Start-Process -FilePath "C:\App\TNSTL\TNSTL.exe" -ArgumentList @("--ui-smoke", "$env:TEMP\tnstl_v5_uismoke.json", "--state-dir", "$env:TEMP\tnstl_v5_selftest\pc1_state") -Wait -PassThru` -> verify `ExitCode -eq 0` and `"status": "PASS"` in `$env:TEMP\tnstl_v5_uismoke.json`.
      - Clean up `$env:TEMP\tnstl_v5_selftest` and `$env:TEMP\tnstl_v5_uismoke.json`.

7. **Commitments & Constraints**
   - **Autonomous Execution**: Execute all remaining edits, builds, publication, and tests end-to-end without asking intermediate confirmation.
   - **Framework**: Rust + Tauri v2 Windows native `.exe` (`default = ["custom-protocol"]`), zero local HTTP server.
   - **Charte Graphique TNBuilder**: Light professional theme by default (`#eef1f5`, `#ffffff`, `#0f62fe`, TechNapa `#ea670c`), sober dark mode (`#16191e` / `#20252d`), `Segoe UI` 12px, monochrome 1.75px SVG icons, zero neon/AI glow, zero decorative emojis.
   - **Mandatory Publication**: Every build must stop any running `TNSTL.exe` and publish immediately to `C:\App\TNSTL\TNSTL.exe`.
   - **Response Format**: French, concise, direct (no hollow greeting), with clickable `file:///` links for all modified/created files and symbols.
</summary>

</details>

<details><summary>Actions (32)</summary>

- `read_file` — {"EndLine":800,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1}
- `read_file` — {"EndLine":2550,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":1601}
- `read_file` — {"EndLine":2555,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2400}
- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\index.html"}
- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\tauri.conf.json"}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\tauri.conf.json","Replacement":"        \"label\": \"main\",\n        \"titl
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"import { Viewer3D } from './Viewer3D';\nimport { Preview2
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"interface ModelItem {\n  id: string;\n  name: string;\n  
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"type NavView = 'roots' | 'all' | 'favorites' | 'untagged'
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"function normalizeOverview(raw: RawLibraryOverview): Libr
- `read_file` — {"EndLine":785,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":660}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"    case 'check-square':\n      return (\n        \u003cs
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"    stl_count: 0,\n    threemf_count: 0,\n    count_3d: 0
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          offset: 0,\n          limit: 50,\n        });\n
- `read_file` — {"EndLine":2920,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":2390}
- `read_file` — {"EndLine":4700,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":4010}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cdiv className=\"card-badges-top\"\u00
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          \u003cdiv className=\"brand-block\"\u003e\n    
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              placeholder=\"Rechercher 3D, SVG, DXF, CDR,
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        \u003cdiv className=\"topbar-right\"\u003e\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"        \u003cdiv className=\"ribbon-group\"\u003e\n     
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"          {/* Compact File \u0026 Folder Filter Bar */}\n
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                {/* Empty State vs Virtualized Paginated 
- `read_file` — {"EndLine":4790,"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","StartLine":4320}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                \u003cdiv className=\"inspector-empty\"\u
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cbutton\n                type=\"button
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"              \u003cbutton\n                type=\"button
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"      {/* ==================== QUICKLOOK FULL 3D / 2D / P
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"            \u003cp className=\"nas-desc\"\u003e\n       
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src\\main.tsx","Replacement":"                    \u003cselect\n                      c
- `read_file` — {"Path":"C:\\Antigravity\\TNSTL\\build.ps1"}
- `run_command` — Build and publish TNSTL.exe

</details>

### Agent

La compilation native Release de `TNSTL` (frontend TypeScript/Vite validé, compilation Rust + Tauri et publication vers `C:\App\TNSTL\TNSTL.exe`) est en cours d'exécution ; j'enchaîne avec les tests automatisés dès la fin du build.

<details><summary>Actions (6)</summary>

- `read_file` — {"EndLine":875,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","StartLine":770}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","Replacement":"    let Some([min_x, min_y, max_x, max_y])
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","Replacement":"    // Subtle origin/workpiece bounding re
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","Replacement":"            Ok(Event::Empty(ref e)) =\u003
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\cnc_laser.rs","Replacement":"            Ok(Event::End(ref e)) =\u003e 
- `run_command` — Build and publish TNSTL.exe

</details>

### Agent

Correction des chaînes brutes SVG et lifetimes XML dans `cnc_laser.rs` appliquée ; la compilation Release Rust + Tauri et la publication vers `C:\App\TNSTL\TNSTL.exe` se terminent en arrière-plan.

<details><summary>Actions (13)</summary>

- `run_command` — Run headless self-test on TNSTL.exe
- `run_command` — Capture self-test stderr output
- `read_file` — {"EndLine":620,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","StartLine":400}
- `read_file` — {"EndLine":1550,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","StartLine":1150}
- `read_file` — {"EndLine":760,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":600}
- `read_file` — {"EndLine":1260,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1050}
- `read_file` — {"EndLine":1370,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","StartLine":1261}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\library.rs","Replacement":"                // Index standalone engravin
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"    // Disk -\u003e TNSTL: Simulate external Wi
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"    // 7. Standalone engraving PNG image in mix
- `read_file` — {"EndLine":1640,"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","StartLine":1550}
- `edit_file` — {"Path":"C:\\Antigravity\\TNSTL\\src-tauri\\src\\main.rs","Replacement":"    if ov_pc2.total_items != ov_maker.total_ite
- `run_command` — Rebuild and publish TNSTL.exe

</details>

### Agent

Affinement de la distinction entre photos de kits 3D et images de gravure autonomes appliqué ; recompilation et publication vers `C:\App\TNSTL\TNSTL.exe` en cours avant relance des tests.

<details><summary>Actions (2)</summary>

- `run_command` — Run self-test and WebView2 UI smoke test
- `run_command` — Verify published executable in C:\App\TNSTL

</details>

### Agent

La prise en charge complète des fichiers de **gravure laser, découpe 2D et usinage CNC** est intégrée dans **TNSTL** et publiée dans [TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe).

### Formats pris en charge & aperçus natifs

- **Vecteurs & CAO 2D (`Vecteur`)** — [cnc_laser.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs) :
  - **`.svg`** ([`inspect_and_prepare_svg`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L1720-L1854)) : rendu vectoriel direct, extraction des dimensions en `mm` et du nombre de formes/calques.
  - **`.dxf` et `.dxg`** ([`parse_dxf_file`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L964-L1487)) : parseur Rust natif (`$INSUNITS`, `BLOCKS`/`INSERT`, `LINE`, `LWPOLYLINE`/`POLYLINE` avec arcs `bulge`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE`), rastérisation 2× SSAA des calques, calcul des dimensions exactes (`mm`) et de la longueur totale de découpe.
  - **`.cdr` (CorelDRAW), `.ai`, `.eps`** ([`inspect_and_render_cdr`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L2218-L2378), [`inspect_and_render_pdf_or_ps`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L2380-L2540)) : extraction des aperçus intégrés ZIP/RIFF/XMP, miniature système Windows Shell (`IShellItemImageFactory`) ou fiche technique vectorielle.
- **Projets Laser & Parcours CNC (`Laser/CNC`)** :
  - **`.lbrn2`, `.lbrn` (LightBurn)** et **`.xcs` (xTool)** ([`inspect_and_render_lightburn`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L1943-L2127), [`inspect_and_render_xcs`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L2129-L2216)) : extraction de la vignette embarquée ou reconstruction géométrique des formes et comptage des calques de coupe/gravure (`CutSetting`).
  - **`.gcode`, `.nc`, `.tap`, `.cnc`** ([`parse_gcode_file`](file:///C:/Antigravity/TNSTL/src-tauri/src/cnc_laser.rs#L1489-L1718)) : visualisation 2D distinguant les déplacements rapides (`G0` en pointillés) des passes d'usinage/laser (`G1`/`G2`/`G3`), dimensions XYZ (`mm`) et distance de coupe.
- **Documents & Plans (`PDF`)** :
  - **`.pdf`** : lecture du format de page (`/MediaBox` en `mm`) et du nombre de pages, vignette Shell Windows et lecteur PDF natif intégré dans le panneau latéral et l'aperçu `Espace`.
- **Images de gravure (`Images`)** — [library.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/library.rs#L1310-L1425) :
  - **`.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`** : résolution `L × H px` et dimensions physiques à `300 DPI` (`mm`).
  - **Détection intelligente sans pollution des dossiers 3D** : dans les dossiers contenant uniquement des `.stl`/`.3mf`, les photos restent dédiées aux affiches et à la galerie du dossier ; dans les dossiers d'images, de gravure laser ou CNC, chaque image autonome est indexée comme fichier à part entière.

### Interface, Visionneuse 2D/PDF & Applications externes

- **Visionneuse interactive 2D & PDF** ([`Preview2D`](file:///C:/Antigravity/TNSTL/src/Preview2D.tsx#L13-L219)) : zoom molette, déplacement à la souris (`pan`), bascule du fond (`Clair` / `Damier` / `Sombre`) dans l'inspecteur droit comme en plein cadre (`Barre Espace`), tandis que [`Viewer3D`](file:///C:/Antigravity/TNSTL/src/Viewer3D.tsx) reste actif pour les `.stl` et `.3mf`.
- **Filtres par famille et par extension** ([main.tsx](file:///C:/Antigravity/TNSTL/src/main.tsx#L2654-L2688), [style.css](file:///C:/Antigravity/TNSTL/src/style.css#L1562-L1693)) : sélecteur rapide en barre supérieure (`Tous`, `3D`, `Vecteur`, `Laser/CNC`, `PDF`, `Images`), liste déroulante par format exact dans la barre de filtres et badges couleur sobres par type de fichier.
- **Menu « Ouvrir... » enrichi** ([external_apps.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/external_apps.rs#L118-L214)) : détection automatique ajoutée pour **LightBurn**, **xTool Creative Space / xTool Studio**, **LaserGRBL**, **Inkscape**, **CorelDRAW** et **Adobe Illustrator** (sur ce poste, *xTool Creative Space* et *Adobe Illustrator* ont été automatiquement détectés et activés).
- **Index partagé NAS multi-postes v4** ([nas_index.rs](file:///C:/Antigravity/TNSTL/src-tauri/src/nas_index.rs#L17-L20)) : rétrocompatible avec les index existants et synchronisé entre tous vos ordinateurs via `.tnstl/index_v2.bin`.

### Vérification & Publication

- Tests automatisés `--self-test` (indexation multi-formats 3D/SVG/DXF/DXG/CDR/PDF/LightBurn/G-Code/PNG/JPG + synchro NAS PC #1 → PC #2 en `4 ms`) et `--ui-smoke` WebView2 (`poster`, `mesh`, `vector2d`, `WebGL2`) : **PASS (`ExitCode = 0`)**.
- Binaire publié et vérifié (SHA-256 identique) : [C:\App\TNSTL\TNSTL.exe](file:///C:/App/TNSTL/TNSTL.exe).

