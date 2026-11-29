# TNSTL — adéquation code ↔ fonction ↔ GUI / framework

*Analyse du 29/11/2026, branche `100x/charte-tn-v2`. Repères : **[mesuré]** = compté sur le dépôt ou le binaire ; **[déduit]** = raisonnement à partir du code ; **[estimé]** = ordre de grandeur non mesuré.*

## Verdict

**Tauri 2 + Rust + React reste le meilleur choix pour TNSTL.** Le moteur Rust est très bien adapté à la fonction. Le point faible n'est pas le framework : c'est l'organisation du code de l'interface, un seul composant React d'environ 5 000 lignes. La bonne étape suivante est de découper ce fichier, pas de changer de technologie.

## 1. Ce que l'appli doit faire

| Besoin | Exigence technique |
|---|---|
| Indexer des bibliothèques de 10 k à 100 k fichiers sur disque et NAS | E/S parallèles, surveillance du disque, index partagé `.tnstl` |
| Lire STL, 3MF, SVG, DXF, CDR, LightBurn, xTool, G-Code, PDF, images | analyseurs binaires et XML rapides, extraction des miniatures |
| Grille d'affiches avec des milliers de cartes | virtualisation, cache d'images, défilement fluide |
| Aperçu 3D interactif, tracé 2D, PDF | WebGL ou DirectX, rendu SVG, visionneuse PDF |
| Intégration Windows : glisser vers les slicers, Explorateur, « Ouvrir avec » | OLE `DoDragDrop`, ShellExecute, applis UWP |
| Charte TN v2, thème clair/sombre, couleurs de contraste | styles centralisés, variables recalculées en direct |

## 2. Ce qui est en place

| Couche | Contenu | Chiffres |
|---|---|---|
| Moteur Rust (`src-tauri/src`) | indexation, mesh, CNC/laser, NAS, rendu, applis externes, glisser OLE | 12 405 lignes, 8 modules, 37 commandes Tauri **[mesuré]** |
| Protocole `tnstl://` | affiches, maillages et tracés envoyés en flux à la WebView, sans passer par du JSON | traité sur le pool `rayon` **[mesuré]** |
| Interface React 19 | `main.tsx` + `Viewer3D.tsx` (WebGL2 écrit à la main, sans three.js) + `Preview2D.tsx` + Paramètres | `main.tsx` = 5 942 lignes, composant `App` ≈ 5 000 lignes, 53 `useState` **[mesuré]** |
| Binaire publié | `C:\App\TNSTL\TNSTL.exe` | 14,3 Mo (13,7 Mio) ; JS 381 Ko, CSS 52 Ko **[mesuré, build du 29/11]** |

## 3. Adéquation, couche par couche

**Moteur Rust : excellente.** **[déduit]**
- Lecture de STL/3MF binaires, décimation à 320 k / 550 k triangles et indexation sur 16 fils : c'est le terrain idéal de Rust (pas de ramasse-miettes, `std::thread::scope`, zéro copie).
- Le protocole `tnstl://` évite le goulot classique de Tauri (IPC JSON) pour les gros contenus. Bon choix.

**Interface web (WebView2) : bonne, avec deux frictions connues.** **[déduit]**
- Points forts : grille virtualisée et charte en CSS : la refonte v2 tient dans les styles, la coquille de `main.tsx` et deux petits fichiers (`theme.ts`, `SettingsDialog.tsx`), sans toucher au moteur ni aux visionneuses. Visionneuse PDF fournie par WebView2, SVG natif, WebGL2 suffisant pour un aperçu.
- Friction 1 : glisser des fichiers *hors* de la fenêtre. WebView2 ne le permet pas, d'où `win_drag_single.rs` (481 lignes de Win32/OLE, 15 blocs `unsafe`) **[mesuré]**. C'est le bon contournement ; il reste à finir et à tester (travail en cours du commit `e2bc671`).
- Friction 2 : mémoire. Une WebView2 coûte ≈ 150 à 250 Mo de RAM, contre ≈ 80 à 120 Mo pour une appli WPF **[estimé]**. C'est acceptable pour un poste d'atelier.

**Organisation du code de l'interface : à revoir.** **[mesuré + déduit]**
- Tout l'état (bibliothèque, sélection, glisser, 7 fenêtres modales, filtres) vit dans un seul composant. Conséquences : chaque changement d'état re-rend tout l'arbre, un fichier très difficile à relire, et des risques de conflit quand plusieurs agents modifient le même fichier.
- Ce n'est pas une limite de React. Un découpage en composants (`Topbar`, `Sidebar`, `PosterGrid`, `Inspector`, `Modals/*`) et en hooks (`useLibrary`, `useSelection`, `useDragDrop`) règle le problème sans changer le comportement.

## 4. Trois solutions comparées

| | **A. Tauri 2 + Rust + React (actuel, découpé)** | **B. WPF / .NET 10 (comme TNComments)** | **C. Qt 6 / QML + moteur C++ ou Rust** |
|---|---|---|---|
| Performance d'indexation | Excellente (Rust) | Bonne (C# parallèle), réécriture des analyseurs | Excellente |
| Aperçu 3D | WebGL2 déjà écrit | HelixToolkit (DirectX), à intégrer | Qt Quick 3D, très bon |
| PDF / SVG / DXF | WebView2 + SVG natif | WebView2 pour le PDF quand même, bibliothèque SVG à ajouter | QtPdf, QtSvg ; DXF à écrire |
| Glisser vers les slicers | contournement OLE (fait) | natif, simple | natif, simple |
| Charte TN v2 | CSS + `theme.ts` (fait) | identique à la référence | à refaire en QML |
| Taille / mémoire | 14,3 Mo / ≈ 200 Mo | ≈ 1 Mo + .NET installé / ≈ 100 Mo | ≈ 40 Mo de DLL / ≈ 120 Mo |
| Coût de passage | **faible** : refactorisation de l'interface (≈ 2 à 3 jours) | **très élevé** : réécrire ≈ 20 000 lignes | **très élevé** + licence LGPL/commerciale à surveiller |
| Risque | faible | élevé | élevé |

*Electron est écarté : même modèle web que Tauri, sans gain fonctionnel, pour un binaire ≈ 10 fois plus gros et sans moteur Rust.*

**Recommandation : A.** B n'apporterait qu'un glisser-déposer plus simple, déjà contourné, au prix d'une réécriture complète. C serait techniquement solide mais coûte autant que B et sortirait TNSTL de la famille TN (WPF et web).

## 5. Plan conseillé (sans changer de framework)

1. Découper `main.tsx` en composants et hooks, à comportement identique. Les tests de captures de `npm run dev` (moteur simulé, `src/dev-mock.ts`) servent de filet de sécurité.
2. Finir et tester le glisser OLE vers PrusaSlicer, Bambu Studio et l'Explorateur (`win_drag_single.rs`). Attention : l'ajout du greffon de mémoire de fenêtre a fait monter Tauri de 2.12 à 2.13 (wry 0.58, tao 0.38) dans `Cargo.lock` ; ce glisser est à retester sur ces versions.
3. Mesurer la RAM et le temps d'indexation sur la vraie bibliothèque NAS, puis noter les chiffres ici.
4. Faire une seule pilule « Filtres ▾ » dans le canevas à la place des listes déroulantes.
5. Option : remplacer le `useState` géant par un petit store (Zustand ou `useSyncExternalStore`) pour ne re-rendre que la grille ou l'inspecteur.
6. Reporter dans TNComments la correction du contraste automatique (`readableOn` comparé au noir pur : sur `#777777`, le noir était choisi alors que le blanc est plus lisible ; corrigé dans `src/theme.ts`).
