// Données de démonstration pour `npm run dev` dans un navigateur (sans moteur Tauri).
// Chargé uniquement en développement quand l'IPC Tauri est absent : jamais dans l'exe publié.
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';

type Fam = '3d' | 'vector' | 'cnc' | 'doc' | 'image';

const NOW = Date.now();
const DAY = 86_400_000;

const FOLDERS = [
  { id: 'r1', name: 'Bibliothèque 3D', parent_id: null, is_root: true },
  { id: 'f1', name: 'Atelier & rangement', parent_id: 'r1' },
  { id: 'f2', name: 'Pièces mécaniques', parent_id: 'r1' },
  { id: 'f3', name: 'Décoration', parent_id: 'r1' },
  { id: 'f4', name: 'Gravure laser', parent_id: 'r1' },
  { id: 'f5', name: 'Plaques CNC', parent_id: 'f4' },
];

const NAMES: Array<[string, string, Fam, string]> = [
  ['Support casque', 'stl', '3d', 'f1'],
  ['Boîte à vis modulaire', '3mf', '3d', 'f1'],
  ['Crochet mural 40 mm', 'stl', '3d', 'f1'],
  ['Engrenage droit Z24', 'stl', '3d', 'f2'],
  ['Palier 608ZZ', 'stl', '3d', 'f2'],
  ['Équerre renforcée', '3mf', '3d', 'f2'],
  ['Poulie GT2 20 dents', 'stl', '3d', 'f2'],
  ['Vase spirale', 'stl', '3d', 'f3'],
  ['Pot hexagonal', '3mf', '3d', 'f3'],
  ['Lampe voronoï', 'stl', '3d', 'f3'],
  ['Logo TechNapa', 'svg', 'vector', 'f4'],
  ['Plaque de porte', 'lbrn2', 'cnc', 'f4'],
  ['Dessous de verre', 'dxf', 'vector', 'f4'],
  ['Plaque aluminium 3 mm', 'gcode', 'cnc', 'f5'],
  ['Notice montage', 'pdf', 'doc', 'f1'],
  ['Photo impression', 'png', 'image', 'f3'],
  ['Support téléphone', 'stl', '3d', 'f1'],
  ['Clip câble', 'stl', '3d', 'f1'],
];

const SHAPES = ['box', 'cyl', 'gear', 'hex', 'stack', 'wedge'] as const;

function shade(hex: string, k: number) {
  const n = parseInt(hex.slice(1), 16);
  const f = (v: number) => Math.max(0, Math.min(255, Math.round(v * k)));
  const r = f((n >> 16) & 255), g = f((n >> 8) & 255), b = f(n & 255);
  return `rgb(${r},${g},${b})`;
}

/** Affiche SVG : rendu isométrique ombré (3 faces) sur fond d'aperçu, comme un rendu de slicer. */
function posterSvg(seed: number, fam: Fam): string {
  const palette = ['#9AA4B2', '#EA670C', '#2E8B7A', '#4B5563', '#0F62FE', '#C9CED6'];
  const col = palette[seed % palette.length];
  const shape = SHAPES[seed % SHAPES.length];
  const top = shade(col, 1.12), left = shade(col, 0.82), right = shade(col, 0.62);
  let body = '';
  if (fam === 'vector' || fam === 'cnc') {
    const stroke = fam === 'cnc' ? '#DA1E28' : '#1C2430';
    body = `<rect x="38" y="44" width="124" height="112" rx="10" fill="#fff" stroke="#CFD7E2"/>
      <path d="M60 130 C70 70 130 70 140 130" fill="none" stroke="${stroke}" stroke-width="3"/>
      <circle cx="100" cy="92" r="16" fill="none" stroke="${stroke}" stroke-width="3"/>
      <path d="M56 140 H144" stroke="${stroke}" stroke-width="2" stroke-dasharray="5 4"/>`;
  } else if (fam === 'doc') {
    body = `<rect x="58" y="34" width="84" height="120" rx="6" fill="#fff" stroke="#CFD7E2"/>
      ${[0, 1, 2, 3, 4, 5].map((i) => `<rect x="70" y="${52 + i * 14}" width="${i % 2 ? 46 : 60}" height="5" rx="2.5" fill="#C9CED6"/>`).join('')}
      <rect x="70" y="128" width="30" height="14" rx="3" fill="#DA1E28"/>`;
  } else if (fam === 'image') {
    body = `<rect x="34" y="44" width="132" height="104" rx="8" fill="#DDE3EA"/>
      <path d="M34 130 L80 92 L112 118 L136 100 L166 124 V140 a8 8 0 0 1 -8 8 H42 a8 8 0 0 1 -8 -8z" fill="#9AA4B2"/>
      <circle cx="136" cy="70" r="11" fill="#EA670C"/>`;
  } else if (shape === 'box' || shape === 'stack') {
    const h = shape === 'stack' ? 26 : 46;
    const layers = shape === 'stack' ? 3 : 1;
    for (let i = 0; i < layers; i++) {
      const y = 112 - i * (h + 4);
      body += `<polygon points="100,${y - 34} 156,${y - 6} 100,${y + 22} 44,${y - 6}" fill="${top}"/>
        <polygon points="44,${y - 6} 100,${y + 22} 100,${y + 22 + h} 44,${y - 6 + h}" fill="${left}"/>
        <polygon points="156,${y - 6} 100,${y + 22} 100,${y + 22 + h} 156,${y - 6 + h}" fill="${right}"/>`;
    }
  } else if (shape === 'cyl') {
    body = `<path d="M50 70 V136 A50 20 0 0 0 150 136 V70" fill="${left}"/>
      <path d="M100 70 H150 V136 A50 20 0 0 1 100 156z" fill="${right}"/>
      <ellipse cx="100" cy="70" rx="50" ry="20" fill="${top}"/>
      <ellipse cx="100" cy="70" rx="20" ry="8" fill="${right}"/>`;
  } else if (shape === 'gear') {
    let teeth = '';
    for (let i = 0; i < 12; i++) {
      const a = (i / 12) * Math.PI * 2;
      const x = 100 + Math.cos(a) * 58, y = 98 + Math.sin(a) * 30;
      teeth += `<rect x="${x - 7}" y="${y - 7}" width="14" height="14" rx="2" fill="${left}" transform="rotate(${(a * 180) / Math.PI} ${x} ${y})"/>`;
    }
    body = `${teeth}<ellipse cx="100" cy="106" rx="54" ry="27" fill="${right}"/>
      <ellipse cx="100" cy="98" rx="54" ry="27" fill="${top}"/>
      <ellipse cx="100" cy="98" rx="14" ry="7" fill="${right}"/>`;
  } else if (shape === 'hex') {
    body = `<polygon points="60,66 100,50 140,66 140,128 100,146 60,128" fill="${left}"/>
      <polygon points="100,82 140,66 140,128 100,146" fill="${right}"/>
      <polygon points="60,66 100,50 140,66 100,82" fill="${top}"/>`;
  } else {
    body = `<polygon points="44,120 156,120 156,70" fill="${right}"/>
      <polygon points="44,120 156,70 120,52 44,104" fill="${top}"/>
      <polygon points="44,104 44,120 156,120" fill="${left}"/>`;
  }
  const shadow = fam === '3d' ? `<ellipse cx="100" cy="166" rx="62" ry="10" fill="#000" opacity="0.07"/>` : '';
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200">${shadow}${body}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const ITEMS = NAMES.map(([name, ext, fam, folder], i) => ({
  id: `i${i}`,
  name,
  file_name: `${name}.${ext}`,
  ext,
  family: fam,
  path: `D:\\Bibliotheque\\${name}.${ext}`,
  folder_id: folder,
  root_path: 'D:\\Bibliotheque',
  rel_key: `${name}.${ext}`,
  folder_rel: FOLDERS.find((f) => f.id === folder)!.name,
  size_bytes: 180_000 + i * 913_337,
  modified_ms: NOW - (i * 1.7 + 0.4) * DAY,
  poster_kind: 'render3d',
  poster_ready: true,
  poster_version: 1,
  has_sidecar_poster: false,
  sidecar_poster_path: null,
  favorite: i % 5 === 1,
  tags: i % 3 === 0 ? ['Atelier'] : i % 4 === 0 ? ['PLA', 'Cadeau'] : [],
  notes: '',
  stats:
    fam === '3d'
      ? {
          format_detail: ext === '3mf' ? '3MF (Bambu)' : 'STL binaire',
          triangle_count: 12_000 + i * 4_321,
          vertex_count: 6_000 + i * 2_100,
          dims_mm: [40 + i * 3, 30 + i * 2, 12 + i] as [number, number, number],
          volume_cm3: 8 + i * 1.6,
          object_count: 1,
          has_embedded_thumb: ext === '3mf',
          has_colors: false,
        }
      : null,
}));

const POSTERS = new Map(ITEMS.map((it, i) => [it.id, posterSvg(i, it.family as Fam)]));

function tree(parent: string | null): any[] {
  return FOLDERS.filter((f) => f.parent_id === parent).map((f) => {
    const children = tree(f.id);
    const direct = ITEMS.filter((it) => it.folder_id === f.id).length;
    const rec = direct + children.reduce((s, c) => s + c.recursive_count, 0);
    const first = ITEMS.find((it) => it.folder_id === f.id);
    return {
      ...f,
      color: '',
      direct_count: direct,
      recursive_count: rec,
      poster_ref: first ? `item:${first.id}:1` : null,
      image_count: 0,
      other_count: 0,
      archive_count: 0,
      children,
    };
  });
}

function overview() {
  const count = (f: Fam) => ITEMS.filter((i) => i.family === f).length;
  return {
    revision: 1,
    roots: [
      {
        root_id: 'r1',
        path: 'D:\\Bibliotheque',
        unc_path: '\\\\NAS\\Impression3D',
        is_network: true,
        shared_hub_path: '',
        indexed_models: ITEMS.length,
        shared_posters_ready: ITEMS.length,
        connected_machines: [
          { name: 'ATELIER-PC', last_seen_ms: NOW },
          { name: 'BUREAU', last_seen_ms: NOW - 3_600_000 },
        ],
        last_sync_ms: NOW,
      },
    ],
    folders: tree(null),
    all_tags: ['Atelier', 'PLA', 'Cadeau'],
    total_items: ITEMS.length,
    fav_count: ITEMS.filter((i) => i.favorite).length,
    untagged_count: ITEMS.filter((i) => i.tags.length === 0).length,
    stl_count: ITEMS.filter((i) => i.ext === 'stl').length,
    threemf_count: ITEMS.filter((i) => i.ext === '3mf').length,
    count_3d: count('3d'),
    count_vector: count('vector'),
    count_cnc: count('cnc'),
    count_doc: count('doc'),
    count_image: count('image'),
    total_bytes: ITEMS.reduce((s, i) => s + i.size_bytes, 0),
    empty_folders_strict_count: 0,
    empty_folders_no_model_count: 0,
    scan_progress: { active: false, phase: '', scanned_dirs: 0, found_models: 0 },
    batch_poster_progress: { active: false, done: 0, total: 0 },
    machine_name: 'ATELIER-PC',
    external_apps: [],
  };
}

function descendants(id: string): string[] {
  const kids = FOLDERS.filter((f) => f.parent_id === id).map((f) => f.id);
  return [id, ...kids.flatMap(descendants)];
}

function query(args: any) {
  const spec = args.spec;
  let list = ITEMS.slice();
  if (spec.nav_view === 'favorites') list = list.filter((i) => i.favorite);
  if (spec.nav_view === 'untagged') list = list.filter((i) => i.tags.length === 0);
  if (spec.nav_view === 'folder' && spec.folder_id) {
    const ids = spec.include_subfolders ? descendants(spec.folder_id) : [spec.folder_id];
    list = list.filter((i) => ids.includes(i.folder_id));
  }
  if (spec.ext_filter?.startsWith('family:')) {
    const fam = spec.ext_filter.slice(7);
    list = list.filter((i) => i.family === fam);
  }
  if (spec.search) {
    const q = spec.search.toLowerCase();
    list = list.filter((i) => i.name.toLowerCase().includes(q));
  }
  list.sort((a, b) => a.name.localeCompare(b.name, 'fr'));
  if (!spec.sort_asc) list.reverse();
  const f = spec.folder_id ? FOLDERS.find((x) => x.id === spec.folder_id) : null;
  const rec = f ? ITEMS.filter((i) => descendants(f.id).includes(i.folder_id)).length : 0;
  const direct = f ? ITEMS.filter((i) => i.folder_id === f.id).length : 0;
  return {
    revision: 1,
    total_matching: list.length,
    folder_detail: f
      ? {
          id: f.id,
          name: f.name,
          path: `D:\\Bibliotheque\\${f.name}`,
          rel_path: f.name,
          is_root: Boolean(f.is_root),
          direct_count: direct,
          recursive_count: rec,
          other_count: 0,
          archive_count: 0,
          recursive_total_files: rec,
          recursive_archives: 0,
          image_names: [],
          poster_version: 1,
        }
      : null,
    items: list.slice(args.offset, args.offset + args.limit),
  };
}

mockWindows('main');
mockIPC(
  (cmd, args) => {
    switch (cmd) {
      case 'init_library':
      case 'rescan_library':
        return overview();
      case 'query_items':
        return query(args);
      case 'get_ui_smoke_config':
        return null;
      case 'move_folder': {
        // Ids fixes dans la démo (le vrai moteur renvoie un nouvel id dérivé du nouveau chemin).
        const a = args as any;
        const f = FOLDERS.find((x) => x.id === a.folderId);
        if (!f || descendants(a.folderId).includes(a.targetParentId)) {
          throw new Error("Impossible de déplacer un dossier dans l'un de ses propres sous-dossiers.");
        }
        f.parent_id = a.targetParentId;
        return { overview: overview(), message: `Dossier « ${f.name} » déplacé.`, focus_folder_id: f.id };
      }
      case 'get_item_detail':
        return ITEMS.find((i) => i.id === (args as any)?.id) ?? null;
      default:
        return null;
    }
  },
  { shouldMockEvents: true }
);

(window as any).__TNSTL_MOCK__ = {
  poster: (id: string) => POSTERS.get(id) ?? posterSvg(0, '3d'),
};
