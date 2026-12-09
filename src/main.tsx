import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { Viewer3D } from './Viewer3D';
import { Preview2D } from './Preview2D';
import {
  EMPTY_CONTRAST,
  applyThemeVars,
  loadContrast,
  normalizeHex,
  saveContrast,
  type ContrastSettings,
} from './theme';
import { SettingsDialog } from './SettingsDialog';
import './style.css';
import './tn-v2.css';

// ======================= DATA TYPES =======================

interface MeshStats {
  format_detail: string;
  triangle_count: number;
  vertex_count: number;
  dims_mm: [number, number, number];
  volume_cm3: number;
  object_count: number;
  has_embedded_thumb: boolean;
  has_colors: boolean;
}

interface ConnectedMachine {
  name: string;
  last_seen_ms: number;
}

interface RootShareStatus {
  root_id: string;
  path: string;
  unc_path: string;
  is_network: boolean;
  shared_hub_path: string;
  indexed_models: number;
  shared_posters_ready: number;
  connected_machines: ConnectedMachine[];
  last_sync_ms: number;
}

interface RawFolderNode {
  id: string;
  name: string;
  parent_id?: string | null;
  is_root?: boolean;
  color?: string;
  direct_count: number;
  recursive_count: number;
  poster_ref?: string | null;
  image_count?: number;
  other_count?: number;
  archive_count?: number;
  recursive_total_files?: number;
  recursive_archives?: number;
  children?: RawFolderNode[];
}

interface FolderNode {
  id: string;
  name: string;
  parent_id: string | null;
  is_root: boolean;
  color: string;
  direct_count: number;
  recursive_count: number;
  poster_ref: string | null;
  image_count: number;
  other_count: number;
  archive_count: number;
  recursive_total_files: number;
  recursive_archives: number;
  children: FolderNode[];
}

interface FolderDetail {
  id: string;
  name: string;
  path: string;
  rel_path: string;
  is_root: boolean;
  direct_count: number;
  recursive_count: number;
  other_count: number;
  archive_count: number;
  recursive_total_files: number;
  recursive_archives: number;
  image_names: string[];
  poster_version: number;
}

interface ModelItem {
  id: string;
  name: string;
  file_name: string;
  ext: string;
  family: string; // "3d" | "vector" | "cnc" | "doc" | "image"
  path: string;
  folder_id: string;
  root_path: string;
  rel_key: string;
  folder_rel: string;
  size_bytes: number;
  modified_ms: number;
  poster_kind: string; // "sidecar" | "3mf" | "svg" | "vector2d" | "embedded" | "doc" | "image" | "render3d" | "on_demand"
  poster_ready: boolean;
  poster_version: number;
  has_sidecar_poster: boolean;
  sidecar_poster_path: string | null;
  is_duplicate?: boolean;
  favorite: boolean;
  tags: string[];
  notes: string;
  stats: MeshStats | null;
}

interface ScanProgress {
  active: boolean;
  phase: string;
  scanned_dirs: number;
  found_models: number;
}

interface BatchPosterProgress {
  active: boolean;
  done: number;
  total: number;
}

interface ExternalAppConfig {
  id: string;
  name: string;
  category: string; // "slicer" | "laser" | "vector" | "viewer" | "cad" | "system" | "other"
  kind: string; // "exe" | "uwp" | "system_default"
  target: string;
  enabled: boolean;
  is_custom: boolean;
  detected: boolean;
}

interface RawLibraryOverview {
  revision: number;
  roots: RootShareStatus[];
  folders: RawFolderNode[];
  all_tags: string[];
  total_items: number;
  fav_count: number;
  untagged_count: number;
  stl_count: number;
  threemf_count: number;
  count_3d?: number;
  count_vector?: number;
  count_cnc?: number;
  count_doc?: number;
  count_image?: number;
  total_bytes: number;
  empty_folders_strict_count?: number;
  empty_folders_no_model_count?: number;
  archive_folders_count?: number;
  no_poster_folders_count?: number;
  no_poster_items_count?: number;
  duplicate_items_count?: number;
  huge_items_count?: number;
  corrupted_items_count?: number;
  scan_progress: ScanProgress;
  batch_poster_progress: BatchPosterProgress;
  machine_name: string;
  external_apps?: ExternalAppConfig[];
}

interface LibraryOverview {
  revision: number;
  roots: RootShareStatus[];
  folders: FolderNode[];
  all_tags: string[];
  total_items: number;
  fav_count: number;
  untagged_count: number;
  stl_count: number;
  threemf_count: number;
  count_3d: number;
  count_vector: number;
  count_cnc: number;
  count_doc: number;
  count_image: number;
  total_bytes: number;
  empty_folders_strict_count: number;
  empty_folders_no_model_count: number;
  archive_folders_count: number;
  no_poster_folders_count: number;
  no_poster_items_count: number;
  duplicate_items_count: number;
  huge_items_count: number;
  corrupted_items_count: number;
  scan_progress: ScanProgress;
  batch_poster_progress: BatchPosterProgress;
  machine_name: string;
  external_apps: ExternalAppConfig[];
}

interface QuerySpec {
  nav_view: string;
  folder_id: string | null;
  include_subfolders: boolean;
  ext_filter: string;
  file_filter: string;
  tag: string | null;
  search: string;
  sort_by: string;
  sort_asc: boolean;
}

interface QueryPageResult {
  revision: number;
  total_matching: number;
  folder_detail: FolderDetail | null;
  items: ModelItem[];
}

interface ItemPatchEvent {
  id: string;
  poster_kind: string;
  poster_ready: boolean;
  poster_version: number;
  stats: MeshStats | null;
}

interface RawActionResult {
  overview: RawLibraryOverview;
  focus_folder_id: string | null;
  focus_item_id: string | null;
  message: string;
}

type NavView = 'roots' | 'all' | 'favorites' | 'untagged' | 'folder' | 'folder_audit';
type ExtFilter = string;
type SortBy = 'name' | 'date' | 'size' | 'volume';
type FileFilter =
  | 'all'
  | 'no_poster'
  | 'has_poster'
  | 'duplicates'
  | 'corrupted_tiny'
  | 'size_huge'
  | 'size_large'
  | 'size_medium'
  | 'size_small'
  | 'recent_7d'
  | 'recent_30d'
  | 'with_notes'
  | 'tagged';
type SubfolderFilter =
  | 'all'
  | 'empty_strict'
  | 'no_models'
  | 'with_archives'
  | 'no_poster'
  | 'has_poster';
type FolderAuditTab = 'empty_strict' | 'no_models' | 'archives' | 'no_poster';

interface FlatFolderInfo {
  node: FolderNode;
  depth: number;
  ancestors: FolderNode[];
}

interface InternalDragState {
  kind: 'items' | 'folder';
  ids: string[];
  paths?: string[];
  label: string;
  startX: number;
  startY: number;
  x: number;
  y: number;
  active: boolean;
  hoverFolderId: string | null;
}

const PAGE_SIZE = 180;
// Doit rester identique à `library::NEED_PERMANENT_DELETE` côté Rust.
const NEED_PERMANENT_DELETE = 'TNSTL_NEED_PERMANENT_DELETE';
const FOLDER_COLORS = ['#0f62fe', '#ea670c', '#198038', '#b28600', '#8a3ffc', '#5c6878'];

function normalizeFolders(nodes?: RawFolderNode[]): FolderNode[] {
  if (!nodes || nodes.length === 0) return [];
  return nodes.map((n) => ({
    id: n.id,
    name: n.name,
    parent_id: n.parent_id ?? null,
    is_root: Boolean(n.is_root),
    color: n.color ?? '',
    direct_count: n.direct_count ?? 0,
    recursive_count: n.recursive_count ?? 0,
    poster_ref: n.poster_ref ?? null,
    image_count: n.image_count ?? 0,
    other_count: n.other_count ?? 0,
    archive_count: n.archive_count ?? 0,
    recursive_total_files:
      n.recursive_total_files ??
      (n.recursive_count ?? 0) + (n.image_count ?? 0) + (n.other_count ?? 0),
    recursive_archives: n.recursive_archives ?? n.archive_count ?? 0,
    children: normalizeFolders(n.children),
  }));
}

function normalizeOverview(raw: RawLibraryOverview): LibraryOverview {
  return {
    ...raw,
    folders: normalizeFolders(raw.folders),
    count_3d: raw.count_3d ?? (raw.stl_count ?? 0) + (raw.threemf_count ?? 0),
    count_vector: raw.count_vector ?? 0,
    count_cnc: raw.count_cnc ?? 0,
    count_doc: raw.count_doc ?? 0,
    count_image: raw.count_image ?? 0,
    empty_folders_strict_count: raw.empty_folders_strict_count ?? 0,
    empty_folders_no_model_count: raw.empty_folders_no_model_count ?? 0,
    archive_folders_count: raw.archive_folders_count ?? 0,
    no_poster_folders_count: raw.no_poster_folders_count ?? 0,
    no_poster_items_count: raw.no_poster_items_count ?? 0,
    duplicate_items_count: raw.duplicate_items_count ?? 0,
    huge_items_count: raw.huge_items_count ?? 0,
    corrupted_items_count: raw.corrupted_items_count ?? 0,
    external_apps: raw.external_apps ?? [],
  };
}

function appCategoryLabel(cat: string): string {
  switch (cat) {
    case 'slicer':
      return 'Slicer 3D';
    case 'laser':
      return 'Laser / CNC';
    case 'vector':
      return 'Vecteur / PAO';
    case 'viewer':
      return '3D Builder / Vue';
    case 'cad':
      return 'Blender / CAO';
    case 'system':
      return 'Système';
    default:
      return 'Autre';
  }
}

function appCategoryIcon(cat: string): string {
  switch (cat) {
    case 'slicer':
      return 'layers';
    case 'laser':
      return 'laser';
    case 'vector':
      return 'vector';
    case 'viewer':
      return 'cube';
    case 'cad':
      return 'tool';
    default:
      return 'external';
  }
}

// ======================= TECHNAPA BRAND & MONOCHROME SVG ICONS =======================

/** Tuile logo charte TN v2 : carré arrondi couleur d'accent + cube plein (arêtes découpées dans la tuile). */
function TNLogo({ size = 40 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" className="tn-logo">
      <rect x="0.75" y="0.75" width="62.5" height="62.5" rx="17" fill="var(--accent)" stroke="var(--accent-edge)" strokeWidth="1.5" />
      <polygon points="32,5 55.4,18.5 55.4,45.5 32,59 8.6,45.5 8.6,18.5" fill="var(--accent-text)" />
      <polyline
        points="5.8,16.9 32,32 58.2,16.9"
        fill="none"
        stroke="var(--accent)"
        strokeWidth="3.6"
        strokeLinejoin="round"
      />
      <line x1="32" y1="32" x2="32" y2="59" stroke="var(--accent)" strokeWidth="3.6" />
    </svg>
  );
}

function Icon({
  name,
  size = 15,
  color,
  filled = false,
}: {
  name: string;
  size?: number;
  color?: string;
  filled?: boolean;
}) {
  const props = {
    width: size,
    height: size,
    viewBox: '0 0 24 24',
    fill: filled ? color || 'currentColor' : 'none',
    stroke: color || 'currentColor',
    strokeWidth: 1.8,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
  };

  switch (name) {
    case 'folder':
      return (
        <svg {...props}>
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
        </svg>
      );
    case 'folder-plus':
      return (
        <svg {...props}>
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
          <line x1="12" y1="11" x2="12" y2="17" />
          <line x1="9" y1="14" x2="15" y2="14" />
        </svg>
      );
    case 'folder-sync':
      return (
        <svg {...props}>
          <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
          <polyline points="9 14 12 11 15 14" />
          <line x1="12" y1="11" x2="12" y2="17" />
        </svg>
      );
    case 'server':
      return (
        <svg {...props}>
          <rect x="2" y="3" width="20" height="7" rx="1.5" />
          <rect x="2" y="14" width="20" height="7" rx="1.5" />
          <line x1="6" y1="6.5" x2="6.01" y2="6.5" />
          <line x1="6" y1="17.5" x2="6.01" y2="17.5" />
        </svg>
      );
    case 'download':
      return (
        <svg {...props}>
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
          <polyline points="7 10 12 15 17 10" />
          <line x1="12" y1="15" x2="12" y2="3" />
        </svg>
      );
    case 'copy':
      return (
        <svg {...props}>
          <rect x="9" y="9" width="13" height="13" rx="2" />
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
        </svg>
      );
    case 'list':
      return (
        <svg {...props}>
          <line x1="8" y1="6" x2="21" y2="6" />
          <line x1="8" y1="12" x2="21" y2="12" />
          <line x1="8" y1="18" x2="21" y2="18" />
          <line x1="3" y1="6" x2="3.01" y2="6" />
          <line x1="3" y1="12" x2="3.01" y2="12" />
          <line x1="3" y1="18" x2="3.01" y2="18" />
        </svg>
      );
    case 'cube':
      return (
        <svg {...props}>
          <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" />
          <polyline points="3.27 6.96 12 12.01 20.73 6.96" />
          <line x1="12" y1="22.08" x2="12" y2="12" />
        </svg>
      );
    case 'grid':
      return (
        <svg {...props}>
          <rect x="3" y="3" width="7" height="7" rx="1" />
          <rect x="14" y="3" width="7" height="7" rx="1" />
          <rect x="14" y="14" width="7" height="7" rx="1" />
          <rect x="3" y="14" width="7" height="7" rx="1" />
        </svg>
      );
    case 'star':
      return (
        <svg {...props}>
          <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
        </svg>
      );
    case 'tag':
      return (
        <svg {...props}>
          <path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z" />
          <line x1="7" y1="7" x2="7.01" y2="7" />
        </svg>
      );
    case 'search':
      return (
        <svg {...props} className="search-icon">
          <circle cx="11" cy="11" r="8" />
          <line x1="21" y1="21" x2="16.65" y2="16.65" />
        </svg>
      );
    case 'refresh':
      return (
        <svg {...props}>
          <polyline points="23 4 23 10 17 10" />
          <polyline points="1 20 1 14 7 14" />
          <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
        </svg>
      );
    case 'edit':
      return (
        <svg {...props}>
          <path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" />
          <path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
        </svg>
      );
    case 'move':
      return (
        <svg {...props}>
          <path d="M15 3h6v6" />
          <path d="M10 14L21 3" />
          <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
        </svg>
      );
    case 'trash':
      return (
        <svg {...props}>
          <polyline points="3 6 5 6 21 6" />
          <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6m3 0V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2" />
        </svg>
      );
    case 'image':
      return (
        <svg {...props}>
          <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
          <circle cx="8.5" cy="8.5" r="1.5" />
          <polyline points="21 15 16 10 5 21" />
        </svg>
      );
    case 'eye':
      return (
        <svg {...props}>
          <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      );
    case 'external':
      return (
        <svg {...props}>
          <polygon points="5 3 19 12 5 21 5 3" />
        </svg>
      );
    case 'explorer':
      return (
        <svg {...props}>
          <path d="M3 7v10a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-6l-2-2H5a2 2 0 0 0-2 2z" />
          <polyline points="12 11 15 14 12 17" />
          <line x1="9" y1="14" x2="15" y2="14" />
        </svg>
      );
    case 'sun':
      return (
        <svg {...props}>
          <circle cx="12" cy="12" r="5" />
          <line x1="12" y1="1" x2="12" y2="3" />
          <line x1="12" y1="21" x2="12" y2="23" />
          <line x1="4.22" y1="4.22" x2="5.64" y2="5.64" />
          <line x1="18.36" y1="18.36" x2="19.78" y2="19.78" />
          <line x1="1" y1="12" x2="3" y2="12" />
          <line x1="21" y1="12" x2="23" y2="12" />
          <line x1="4.22" y1="19.78" x2="5.64" y2="18.36" />
          <line x1="18.36" y1="5.64" x2="19.78" y2="4.22" />
        </svg>
      );
    case 'moon':
      return (
        <svg {...props}>
          <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
        </svg>
      );
    case 'chevron-right':
      return (
        <svg {...props}>
          <polyline points="9 18 15 12 9 6" />
        </svg>
      );
    case 'chevron-down':
      return (
        <svg {...props}>
          <polyline points="6 9 12 15 18 9" />
        </svg>
      );
    case 'chevron-up':
      return (
        <svg {...props}>
          <polyline points="18 15 12 9 6 15" />
        </svg>
      );
    case 'plus':
      return (
        <svg {...props}>
          <line x1="12" y1="5" x2="12" y2="19" />
          <line x1="5" y1="12" x2="19" y2="12" />
        </svg>
      );
    case 'settings':
      return (
        <svg {...props}>
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
        </svg>
      );
    case 'layers':
      return (
        <svg {...props}>
          <polygon points="12 2 2 7 12 12 22 7 12 2" />
          <polyline points="2 17 12 22 22 17" />
          <polyline points="2 12 12 17 22 12" />
        </svg>
      );
    case 'tool':
      return (
        <svg {...props}>
          <path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z" />
        </svg>
      );
    case 'x':
      return (
        <svg {...props}>
          <line x1="18" y1="6" x2="6" y2="18" />
          <line x1="6" y1="6" x2="18" y2="18" />
        </svg>
      );
    case 'unlink':
      return (
        <svg {...props}>
          <line x1="18" y1="6" x2="6" y2="18" />
          <path d="M15 3h6v6" />
        </svg>
      );
    case 'upload':
      return (
        <svg {...props}>
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
          <polyline points="17 8 12 3 7 8" />
          <line x1="12" y1="3" x2="12" y2="15" />
        </svg>
      );
    case 'filter':
      return (
        <svg {...props}>
          <polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3" />
        </svg>
      );
    case 'archive':
      return (
        <svg {...props}>
          <polyline points="21 8 21 21 3 21 3 8" />
          <rect x="1" y="3" width="22" height="5" />
          <line x1="10" y1="12" x2="14" y2="12" />
        </svg>
      );
    case 'alert':
      return (
        <svg {...props}>
          <path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z" />
          <line x1="12" y1="9" x2="12" y2="13" />
          <line x1="12" y1="17" x2="12.01" y2="17" />
        </svg>
      );
    case 'check-square':
      return (
        <svg {...props}>
          <polyline points="9 11 12 14 22 4" />
          <path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11" />
        </svg>
      );
    case 'laser':
      return (
        <svg {...props}>
          <circle cx="12" cy="12" r="3" />
          <line x1="12" y1="2" x2="12" y2="6" />
          <line x1="12" y1="18" x2="12" y2="22" />
          <line x1="2" y1="12" x2="6" y2="12" />
          <line x1="18" y1="12" x2="22" y2="12" />
          <line x1="5" y1="5" x2="8" y2="8" />
        </svg>
      );
    case 'vector':
      return (
        <svg {...props}>
          <path d="M12 19l7-7 3 3-7 7-3-3z" />
          <path d="M18 13l-1.5-7.5L2 2l3.5 14.5L13 18l5-5z" />
          <path d="M2 2l7.586 7.586" />
          <circle cx="11" cy="11" r="2" />
        </svg>
      );
    case 'file-text':
      return (
        <svg {...props}>
          <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
          <polyline points="14 2 14 8 20 8" />
          <line x1="16" y1="13" x2="8" y2="13" />
          <line x1="16" y1="17" x2="8" y2="17" />
        </svg>
      );
    case 'drag-out':
      return (
        <svg {...props}>
          <path d="M14 3h7v7" />
          <line x1="10" y1="14" x2="21" y2="3" />
          <rect x="3" y="8" width="13" height="13" rx="2" />
        </svg>
      );
    default:
      return (
        <svg {...props}>
          <circle cx="12" cy="12" r="8" />
        </svg>
      );
  }
}

// ======================= FORMATTING & URL HELPERS =======================

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} Go`;
}

function itemFamily(item: Pick<ModelItem, 'ext' | 'family'>): string {
  if (item.family) return item.family;
  return item.ext === 'stl' || item.ext === '3mf' ? '3d' : 'vector';
}

function formatDims(dims?: [number, number, number], family?: string): string {
  if (!dims) return '';
  if (dims[0] <= 0 && dims[1] <= 0 && dims[2] <= 0) return '';
  const fmt = (n: number) => (n >= 100 ? Math.round(n).toString() : n.toFixed(1));
  if (family && family !== '3d' && Math.abs(dims[2]) < 0.01) {
    return `${fmt(dims[0])}×${fmt(dims[1])} mm`;
  }
  return `${fmt(dims[0])}×${fmt(dims[1])}×${fmt(dims[2])} mm`;
}

/** Âge court pour le pied de carte (charte v2 : « il y a 2 jours · … »). */
function formatRelativeAge(ms: number): string {
  if (!ms) return '';
  const diff = Math.max(0, Date.now() - ms);
  const day = 86_400_000;
  if (diff < 3_600_000) return 'il y a moins d’1 h';
  if (diff < day) return `il y a ${Math.floor(diff / 3_600_000)} h`;
  const d = Math.floor(diff / day);
  if (d === 1) return 'hier';
  if (d < 30) return `il y a ${d} jours`;
  if (d < 365) return `il y a ${Math.floor(d / 30)} mois`;
  const y = Math.floor(d / 365);
  return `il y a ${y} an${y > 1 ? 's' : ''}`;
}

function formatCardSubtitle(item: ModelItem): string {
  const age = formatRelativeAge(item.modified_ms);
  const fam = itemFamily(item);
  // Pied de carte : âge + dimensions (ou poids) ; le détail complet reste dans l'inspecteur
  const dims = item.stats && fam !== 'image' ? formatDims(item.stats.dims_mm, fam) : '';
  const detail = dims || formatCardDetail(item);
  return age ? `${age} · ${detail}` : detail;
}

function formatCardDetail(item: ModelItem): string {
  const fam = itemFamily(item);
  if (fam === 'image' && item.stats && item.stats.triangle_count > 0 && item.stats.vertex_count > 0) {
    return `${item.stats.triangle_count}×${item.stats.vertex_count} px · ${formatBytes(item.size_bytes)}`;
  }
  if (item.stats) {
    const d = formatDims(item.stats.dims_mm, fam);
    if (d) return `${d} · ${formatBytes(item.size_bytes)}`;
    if (fam === 'doc' && item.stats.object_count > 0) {
      return `${item.stats.object_count} page${item.stats.object_count > 1 ? 's' : ''} · ${formatBytes(item.size_bytes)}`;
    }
  }
  return formatBytes(item.size_bytes);
}

function extBadgeClass(item: Pick<ModelItem, 'ext'>): string {
  switch (item.ext) {
    case '3mf':
      return 'ext-3mf';
    case 'svg':
    case 'ai':
    case 'eps':
      return 'ext-svg';
    case 'dxf':
    case 'dxg':
      return 'ext-dxf';
    case 'cdr':
      return 'ext-cdr';
    case 'pdf':
      return 'ext-pdf';
    case 'lbrn2':
    case 'lbrn':
    case 'xcs':
    case 'gcode':
    case 'nc':
    case 'tap':
    case 'cnc':
      return 'ext-cnc';
    case 'png':
    case 'jpg':
    case 'jpeg':
    case 'webp':
    case 'bmp':
      return 'ext-img';
    default:
      return '';
  }
}

function isCorruptedTiny(item: Pick<ModelItem, 'ext' | 'size_bytes'>): boolean {
  return item.ext === 'stl' ? item.size_bytes < 84 : item.size_bytes === 0;
}

function posterKindLabel(item: ModelItem): string {
  const fam = itemFamily(item);
  if (fam === 'image') return 'Image directe';
  if (item.has_sidecar_poster) return 'Image disque';
  switch (item.poster_kind) {
    case 'sidecar':
      return 'Affiche dossier';
    case '3mf':
      return 'Vignette 3MF';
    case 'svg':
      return 'Vecteur SVG';
    case 'vector2d':
      return 'Tracé 2D / CNC';
    case 'embedded':
      return 'Aperçu intégré';
    case 'doc':
      return 'Aperçu document';
    default:
      return fam === '3d' ? 'Rendu 3D partagé' : 'Aperçu auto';
  }
}

function formatRelativeTime(tsMs: number): string {
  if (!tsMs) return '—';
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return 'en ligne';
  if (diffSec < 3600) return `il y a ${Math.floor(diffSec / 60)} min`;
  if (diffSec < 86400) return `il y a ${Math.floor(diffSec / 3600)} h`;
  return new Date(tsMs).toLocaleDateString('fr-FR');
}

const mockPosters = () =>
  (window as any).__TNSTL_MOCK__ as undefined | { poster: (id: string) => string };

function posterUrl(item: ModelItem, mode: 'auto' | '3d'): string {
  const m = mockPosters();
  if (m) return m.poster(item.id);
  return `http://tnstl.localhost/poster?id=${encodeURIComponent(item.id)}&mode=${mode}&v=${item.poster_version}`;
}

function folderImageUrl(folderId: string, idx: number, ver: number, full = false): string {
  const m = mockPosters();
  if (m) return m.poster(folderId);
  return `http://tnstl.localhost/folder-poster?id=${encodeURIComponent(folderId)}&idx=${idx}&mode=${
    full ? 'full' : 'thumb'
  }&v=${ver}`;
}

function resolveFolderPosterRef(posterRef: string | null, posterMode: 'auto' | '3d'): {
  url: string | null;
  isOwnPoster: boolean;
} {
  if (!posterRef) return { url: null, isOwnPoster: false };
  const parts = posterRef.split(':');
  if (parts[0] === 'fimg' && parts.length >= 3) {
    return {
      url: folderImageUrl(parts[1], 0, Number(parts[2]) || 1, false),
      isOwnPoster: true,
    };
  }
  if (parts[0] === 'item' && parts.length >= 3) {
    return {
      url: mockPosters()
        ? mockPosters()!.poster(parts[1])
        : `http://tnstl.localhost/poster?id=${encodeURIComponent(parts[1])}&mode=${posterMode}&v=${parts[2]}`,
      isOwnPoster: false,
    };
  }
  return { url: null, isOwnPoster: false };
}

// ======================= MAIN APPLICATION =======================

function App() {
  const [overview, setOverview] = useState<LibraryOverview>({
    revision: 0,
    roots: [],
    folders: [],
    all_tags: [],
    total_items: 0,
    fav_count: 0,
    untagged_count: 0,
    stl_count: 0,
    threemf_count: 0,
    count_3d: 0,
    count_vector: 0,
    count_cnc: 0,
    count_doc: 0,
    count_image: 0,
    total_bytes: 0,
    empty_folders_strict_count: 0,
    empty_folders_no_model_count: 0,
    archive_folders_count: 0,
    no_poster_folders_count: 0,
    no_poster_items_count: 0,
    duplicate_items_count: 0,
    huge_items_count: 0,
    corrupted_items_count: 0,
    scan_progress: { active: false, phase: '', scanned_dirs: 0, found_models: 0 },
    batch_poster_progress: { active: false, done: 0, total: 0 },
    machine_name: '',
    external_apps: [],
  });

  const [theme, setTheme] = useState<'light' | 'dark'>(() => {
    const saved = localStorage.getItem('tnstl_theme');
    return saved === 'dark' ? 'dark' : 'light';
  });
  const [cardSize, setCardSize] = useState<number>(() => {
    const saved = Number(localStorage.getItem('tnstl_card_size'));
    return saved >= 120 && saved <= 300 ? saved : 178;
  });
  const [folderDisplayMode, setFolderDisplayMode] = useState<'posters' | 'compact'>(() => {
    const saved = localStorage.getItem('tnstl_folder_display');
    return saved === 'compact' ? 'compact' : 'posters';
  });
  const [posterMode, setPosterMode] = useState<'auto' | '3d'>('auto');
  const [navView, setNavView] = useState<NavView>('roots');
  const [selectedFolderId, setSelectedFolderId] = useState<string | null>(null);
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [extFilter, setExtFilter] = useState<ExtFilter>('all');
  const [fileFilter, setFileFilter] = useState<FileFilter>('all');
  const [subfolderFilter, setSubfolderFilter] = useState<SubfolderFilter>('all');
  const [includeSubfoldersOverride, setIncludeSubfoldersOverride] = useState<boolean>(false);
  const [auditTab, setAuditTab] = useState<FolderAuditTab>('empty_strict');
  const [auditCollapseNested, setAuditCollapseNested] = useState<boolean>(true);
  const [auditSelectedIds, setAuditSelectedIds] = useState<Set<string>>(new Set());
  const [sortBy, setSortBy] = useState<SortBy>('name');
  const [sortAsc, setSortAsc] = useState<boolean>(true);
  const [searchQuery, setSearchQuery] = useState<string>('');
  const [debouncedSearch, setDebouncedSearch] = useState<string>('');

  // Paginated viewport items state (handles 36,696+ models in < 2 ms per page)
  const [totalMatching, setTotalMatching] = useState<number>(0);
  const [activeFolderDetail, setActiveFolderDetail] = useState<FolderDetail | null>(null);
  const [itemsByIndex, setItemsByIndex] = useState<Map<number, ModelItem>>(new Map());
  const [itemsById, setItemsById] = useState<Map<string, ModelItem>>(new Map());
  const [fallbackPrimaryItem, setFallbackPrimaryItem] = useState<ModelItem | null>(null);

  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(new Set());
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [primaryId, setPrimaryId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string>(
    'Prêt — Synchronisation bidirectionnelle & partage NAS multi-postes actifs.'
  );

  // Modals & inline editors
  const [nasModalOpen, setNasModalOpen] = useState<boolean>(false);
  const [nasPathInput, setNasPathInput] = useState<string>('');
  const [configModalOpen, setConfigModalOpen] = useState<boolean>(false);
  const [configAppsDraft, setConfigAppsDraft] = useState<ExternalAppConfig[]>([]);
  const [openAppMenu, setOpenAppMenu] = useState<{
    paths: string[];
    x: number;
    y: number;
  } | null>(null);
  const [lightboxImage, setLightboxImage] = useState<{ title: string; url: string } | null>(null);
  const [quickLookItemId, setQuickLookItemId] = useState<string | null>(null);
  const [renamingFolderId, setRenamingFolderId] = useState<string | null>(null);
  const [renameFolderText, setRenameFolderText] = useState<string>('');
  const [newSubfolderModal, setNewSubfolderModal] = useState<{
    parentId: string;
    parentName: string;
  } | null>(null);
  const [newSubfolderName, setNewSubfolderName] = useState<string>('');
  // Corbeille refusée sur un dossier réseau : on demande avant de supprimer définitivement.
  const [permanentDeleteAsk, setPermanentDeleteAsk] = useState<{
    count: number;
    run: () => Promise<void>;
  } | null>(null);
  const [moveModalItemIds, setMoveModalItemIds] = useState<string[] | null>(null);
  const [moveFolderModal, setMoveFolderModal] = useState<FolderNode | null>(null);
  // Dernières destinations de « Déplacer vers » (ids de dossiers, plus récent en tête).
  // On en garde 8 pour pouvoir en proposer 4 même si certaines sont invalides pour le dossier visé.
  const [recentMoveTargets, setRecentMoveTargets] = useState<string[]>(() => {
    try {
      const v = JSON.parse(localStorage.getItem('tnstl_recent_move_targets') || '[]');
      return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').slice(0, 8) : [];
    } catch {
      return [];
    }
  });

  // Inspector editable fields
  const [inspNameInput, setInspNameInput] = useState<string>('');
  const [inspNotesInput, setInspNotesInput] = useState<string>('');
  const [newTagInput, setNewTagInput] = useState<string>('');

  // Right-click context menu
  const [ctxMenu, setCtxMenu] = useState<
    | { kind: 'folder'; folder: FolderNode; x: number; y: number }
    | { kind: 'item'; item: ModelItem; x: number; y: number }
    | null
  >(null);

  // Menu contextuel toujours entier à l'écran : mesuré avant affichage, remonté / décalé à gauche
  // s'il dépasse, et défilant seulement s'il est plus haut que la fenêtre.
  const ctxMenuRef = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    const el = ctxMenuRef.current;
    if (!ctxMenu || !el) return;
    const M = 8;
    el.style.maxHeight = '';
    el.style.overflowY = '';
    const { width, height } = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    el.style.left = `${Math.max(M, Math.min(ctxMenu.x, vw - width - M))}px`;
    if (height > vh - 2 * M) {
      el.style.top = `${M}px`;
      el.style.maxHeight = `${vh - 2 * M}px`;
      el.style.overflowY = 'auto';
    } else {
      el.style.top = `${Math.max(M, Math.min(ctxMenu.y, vh - height - M))}px`;
    }
  }, [ctxMenu]);
  // Sous-menu : remonté s'il dépasse le bas de la fenêtre.
  const fitCtxFlyout = (sub: HTMLElement) => {
    const fly = sub.querySelector<HTMLElement>('.ctx-flyout');
    if (!fly) return;
    fly.style.top = '';
    const r = fly.getBoundingClientRect();
    const overflow = r.bottom - (window.innerHeight - 8);
    if (overflow > 0) fly.style.top = `${-5 - Math.min(overflow, r.top - 8)}px`;
  };

  // Internal pointer drag-and-drop & external OS drag-and-drop state
  const [internalDrag, setInternalDrag] = useState<InternalDragState | null>(null);
  const [extDragTarget, setExtDragTarget] = useState<
    | { kind: 'root' }
    | { kind: 'folder'; id: string; name: string }
    | { kind: 'item'; id: string; name: string }
    | null
  >(null);

  // Virtualization scroll state & page cache refs
  const gridScrollRef = useRef<HTMLDivElement | null>(null);
  const subfolderBoxRef = useRef<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const [gridViewport, setGridViewport] = useState({ width: 900, height: 700, scrollTop: 0 });

  const loadedPagesRef = useRef<Set<number>>(new Set());
  const inflightPagesRef = useRef<Set<number>>(new Set());
  const cacheTokenRef = useRef<string>('');
  const initialNavDoneRef = useRef<boolean>(false);

  // Couleurs de contraste (charte TN v2) : enregistrées + brouillon d'aperçu pendant les Paramètres
  const [contrast, setContrast] = useState<ContrastSettings>(() => loadContrast());
  const [settingsOpen, setSettingsOpen] = useState<boolean>(false);
  const [settingsDraft, setSettingsDraft] = useState<ContrastSettings>(EMPTY_CONTRAST);
  const [settingsThemeBackup, setSettingsThemeBackup] = useState<'light' | 'dark'>('light');
  const [settingsRibbonBackup, setSettingsRibbonBackup] = useState<boolean>(false);
  // Ruban d'outils v1 : désactivé par défaut en charte v2, réactivable dans les Paramètres
  const [showRibbon, setShowRibbon] = useState<boolean>(
    () => localStorage.getItem('tnstl_show_ribbon') === '1'
  );

  React.useLayoutEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    document.documentElement.style.background = '';
    if (!settingsOpen) {
      try {
        localStorage.setItem('tnstl_theme', theme);
      } catch {
        /* stockage indisponible */
      }
    }
    applyThemeVars(theme, settingsOpen ? settingsDraft : contrast);
  }, [theme, contrast, settingsOpen, settingsDraft]);

  useEffect(() => {
    localStorage.setItem('tnstl_show_ribbon', showRibbon ? '1' : '0');
  }, [showRibbon]);

  useEffect(() => {
    if (!primaryId) return;
    const t = setTimeout(() => {
      const el = document.querySelector(`[data-drop-item-id="${CSS.escape(primaryId)}"]`);
      (el as HTMLElement | null)?.scrollIntoView({ block: 'nearest' });
    }, 30);
    return () => clearTimeout(t);
  }, [primaryId]);

  const focusInspectorRename = useCallback(() => {
    requestAnimationFrame(() => {
      const el = document.getElementById('inspector-rename-input') as HTMLInputElement | null;
      el?.focus();
      el?.select();
    });
  }, []);

  const openSettings = useCallback(() => {
    setSettingsDraft(contrast);
    setSettingsThemeBackup(theme);
    setSettingsRibbonBackup(showRibbon);
    setSettingsOpen(true);
  }, [contrast, theme, showRibbon]);

  const cancelSettings = useCallback(() => {
    setTheme(settingsThemeBackup);
    setShowRibbon(settingsRibbonBackup);
    setSettingsOpen(false);
  }, [settingsThemeBackup, settingsRibbonBackup]);

  const commitSettings = useCallback(() => {
    const clean: ContrastSettings = {
      accent: normalizeHex(settingsDraft.accent),
      accentText: normalizeHex(settingsDraft.accentText),
      banner: normalizeHex(settingsDraft.banner),
    };
    setContrast(clean);
    saveContrast(clean);
    setSettingsOpen(false);
  }, [settingsDraft]);

  useEffect(() => {
    localStorage.setItem('tnstl_card_size', String(cardSize));
  }, [cardSize]);

  useEffect(() => {
    localStorage.setItem('tnstl_folder_display', folderDisplayMode);
  }, [folderDisplayMode]);

  useEffect(() => {
    const t = setTimeout(() => setDebouncedSearch(searchQuery), 75);
    return () => clearTimeout(t);
  }, [searchQuery]);

  // Flat folder lookup (id -> node, depth, breadcrumb ancestors)
  const folderIndex = useMemo(() => {
    const map = new Map<string, FlatFolderInfo>();
    const list: FlatFolderInfo[] = [];

    const visit = (node: FolderNode, depth: number, ancestors: FolderNode[]) => {
      const info: FlatFolderInfo = { node, depth, ancestors };
      map.set(node.id, info);
      list.push(info);
      const nextAnc = [...ancestors, node];
      for (const child of node.children) {
        visit(child, depth + 1, nextAnc);
      }
    };

    for (const root of overview.folders) {
      visit(root, 0, []);
    }
    return { map, list };
  }, [overview.folders]);

  const folderIndexRef = useRef(folderIndex);
  folderIndexRef.current = folderIndex;
  const selectedFolderIdRef = useRef(selectedFolderId);
  selectedFolderIdRef.current = selectedFolderId;
  const itemsByIdRef = useRef(itemsById);
  itemsByIdRef.current = itemsById;

  const applyOverview = useCallback((rawOv: RawLibraryOverview, msg?: string) => {
    const ov = normalizeOverview(rawOv);
    setOverview(ov);
    setExpandedFolders((prev) => {
      const next = new Set(prev);
      for (const r of ov.folders) next.add(r.id);
      return next;
    });
    if (!initialNavDoneRef.current && ov.folders.length > 0) {
      initialNavDoneRef.current = true;
      if (ov.folders.length === 1) {
        setNavView('folder');
        setSelectedFolderId(ov.folders[0].id);
      } else {
        setNavView('roots');
      }
    }
    if (msg) setStatusMsg(msg);
  }, []);

  const rememberMoveTarget = useCallback((targetId: string) => {
    setRecentMoveTargets((prev) => {
      const next = [targetId, ...prev.filter((x) => x !== targetId)].slice(0, 8);
      localStorage.setItem('tnstl_recent_move_targets', JSON.stringify(next));
      return next;
    });
  }, []);

  /** Destination valide pour un dossier : existe, n'est ni lui-même, ni son parent actuel, ni l'un de ses descendants. */
  const canMoveFolderInto = useCallback(
    (folder: FolderNode, targetId: string): boolean => {
      const info = folderIndex.map.get(targetId);
      if (!info || folder.is_root) return false;
      if (targetId === folder.id || targetId === folder.parent_id) return false;
      return !info.ancestors.some((a) => a.id === folder.id);
    },
    [folderIndex]
  );

  const moveFolderTo = useCallback(
    async (folderId: string, targetParentId: string) => {
      // Le dossier déplacé change d'identifiant : si lui ou l'un de ses sous-dossiers était ouvert,
      // on suit le dossier déplacé ; sinon on reste où l'on est.
      const cur = selectedFolderIdRef.current;
      const curInfo = cur ? folderIndexRef.current.map.get(cur) : undefined;
      const followMoved =
        cur === folderId || Boolean(curInfo?.ancestors.some((a) => a.id === folderId));
      try {
        const res = await invoke<RawActionResult>('move_folder', {
          folderId,
          targetParentId,
        });
        applyOverview(res.overview, res.message);
        rememberMoveTarget(targetParentId);
        setExpandedFolders((prev) => new Set(prev).add(targetParentId));
        if (followMoved && res.focus_folder_id) {
          setNavView('folder');
          setSelectedFolderId(res.focus_folder_id);
        }
      } catch (err) {
        setStatusMsg(`Déplacement refusé : ${String(err)}`);
      }
    },
    [applyOverview, rememberMoveTarget]
  );

  // Initialize library + subscribe to `overview-updated` & `item-patched`
  useEffect(() => {
    let mounted = true;
    invoke<RawLibraryOverview>('init_library')
      .then((ov) => {
        if (!mounted) return;
        applyOverview(ov);
      })
      .catch((err) => setStatusMsg(`Erreur initialisation : ${String(err)}`));

    const unlistenOverview = listen<RawLibraryOverview>('overview-updated', (ev) => {
      if (!mounted) return;
      applyOverview(ev.payload);
    });

    const unlistenPatch = listen<ItemPatchEvent>('item-patched', (ev) => {
      if (!mounted) return;
      const p = ev.payload;
      setItemsById((prev) => {
        const existing = prev.get(p.id);
        if (!existing) return prev;
        const updated: ModelItem = {
          ...existing,
          poster_kind: p.poster_kind,
          poster_ready: p.poster_ready,
          poster_version: p.poster_version,
          stats: p.stats ?? existing.stats,
        };
        const next = new Map(prev);
        next.set(p.id, updated);
        return next;
      });
      setItemsByIndex((prev) => {
        let hitKey: number | null = null;
        for (const [idx, it] of prev.entries()) {
          if (it.id === p.id) {
            hitKey = idx;
            break;
          }
        }
        if (hitKey === null) return prev;
        const old = prev.get(hitKey)!;
        const next = new Map(prev);
        next.set(hitKey, {
          ...old,
          poster_kind: p.poster_kind,
          poster_ready: p.poster_ready,
          poster_version: p.poster_version,
          stats: p.stats ?? old.stats,
        });
        return next;
      });
      setFallbackPrimaryItem((prev) =>
        prev && prev.id === p.id
          ? {
              ...prev,
              poster_kind: p.poster_kind,
              poster_ready: p.poster_ready,
              poster_version: p.poster_version,
              stats: p.stats ?? prev.stats,
            }
          : prev
      );
    });

    return () => {
      mounted = false;
      unlistenOverview.then((f) => f());
      unlistenPatch.then((f) => f());
    };
  }, [applyOverview]);

  // Reset `includeSubfoldersOverride` whenever navigating to another folder so direct-only view stays clean by default
  useEffect(() => {
    setIncludeSubfoldersOverride(false);
  }, [selectedFolderId, navView]);

  const hasAnyActiveFilter =
    fileFilter !== 'all' ||
    subfolderFilter !== 'all' ||
    extFilter !== 'all' ||
    activeTag !== null ||
    Boolean(searchQuery.trim()) ||
    includeSubfoldersOverride;

  const resetAllFilters = useCallback(() => {
    setFileFilter('all');
    setSubfolderFilter('all');
    setExtFilter('all');
    setActiveTag(null);
    setSearchQuery('');
    setDebouncedSearch('');
    setIncludeSubfoldersOverride(false);
  }, []);

  // Query spec & paginated fetch engine
  // Strictly `include_subfolders: false` inside a folder unless user actively searches (Ctrl+F) or toggles subtree filter!
  const querySpec = useMemo<QuerySpec>(
    () => ({
      nav_view: navView,
      folder_id: navView === 'folder' ? selectedFolderId : null,
      include_subfolders:
        navView === 'folder'
          ? Boolean(debouncedSearch.trim()) || includeSubfoldersOverride
          : true,
      ext_filter: extFilter,
      file_filter: fileFilter,
      tag: activeTag,
      search: debouncedSearch,
      sort_by: sortBy,
      sort_asc: sortAsc,
    }),
    [
      navView,
      selectedFolderId,
      includeSubfoldersOverride,
      extFilter,
      fileFilter,
      activeTag,
      debouncedSearch,
      sortBy,
      sortAsc,
    ]
  );

  const queryKey = useMemo(() => JSON.stringify(querySpec), [querySpec]);

  // Scroll back to top only when user changes filter/folder/search/sort
  useEffect(() => {
    if (gridScrollRef.current) {
      gridScrollRef.current.scrollTop = 0;
    }
  }, [queryKey]);

  const fetchQueryPage = useCallback(
    async (page: number, spec: QuerySpec, token: string, replaceCache = false) => {
      if (inflightPagesRef.current.has(page) || loadedPagesRef.current.has(page)) return;
      inflightPagesRef.current.add(page);
      const offset = page * PAGE_SIZE;
      try {
        const res = await invoke<QueryPageResult>('query_items', {
          spec,
          offset,
          limit: PAGE_SIZE,
        });
        if (cacheTokenRef.current !== token) return;
        inflightPagesRef.current.delete(page);
        loadedPagesRef.current.add(page);

        setTotalMatching(res.total_matching);
        setActiveFolderDetail(res.folder_detail);

        setItemsByIndex((prev) => {
          const next = replaceCache ? new Map<number, ModelItem>() : new Map(prev);
          res.items.forEach((it, i) => next.set(offset + i, it));
          return next;
        });
        setItemsById((prev) => {
          const next = replaceCache ? new Map<string, ModelItem>() : new Map(prev);
          for (const it of res.items) next.set(it.id, it);
          return next;
        });
      } catch (err) {
        inflightPagesRef.current.delete(page);
        setStatusMsg(`Erreur requête bibliothèque : ${String(err)}`);
      }
    },
    []
  );

  const currentFolderInfo =
    navView === 'folder' && selectedFolderId
      ? folderIndex.map.get(selectedFolderId) ?? null
      : null;

  // Fallback gracefully if a selected folder was removed or renamed externally
  useEffect(() => {
    if (navView === 'folder' && selectedFolderId && overview.revision > 0 && !folderIndex.map.has(selectedFolderId)) {
      if (overview.folders.length === 1) {
        setSelectedFolderId(overview.folders[0].id);
      } else {
        setNavView('roots');
        setSelectedFolderId(null);
      }
    }
  }, [navView, selectedFolderId, overview.revision, overview.folders, folderIndex.map]);

  const rawCurrentSubfolders = useMemo<FolderNode[]>(() => {
    if (navView === 'folder' && currentFolderInfo) {
      return currentFolderInfo.node.children;
    }
    if (navView === 'roots') {
      return overview.folders;
    }
    return [];
  }, [navView, currentFolderInfo, overview.folders]);

  const emptySubfoldersInCurrentCount = useMemo(
    () => rawCurrentSubfolders.filter((f) => !f.is_root && f.recursive_total_files === 0).length,
    [rawCurrentSubfolders]
  );

  const noModelSubfoldersInCurrentCount = useMemo(
    () => rawCurrentSubfolders.filter((f) => !f.is_root && f.recursive_count === 0).length,
    [rawCurrentSubfolders]
  );

  const visibleSubfolders = useMemo<FolderNode[]>(() => {
    const qTokens = debouncedSearch
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);

    return rawCurrentSubfolders.filter((f) => {
      if (qTokens.length > 0) {
        const low = f.name.toLowerCase();
        if (!qTokens.every((tok) => low.includes(tok))) return false;
      }
      switch (subfolderFilter) {
        case 'empty_strict':
          return !f.is_root && f.recursive_total_files === 0;
        case 'no_models':
          return !f.is_root && f.recursive_count === 0;
        case 'with_archives':
          return f.recursive_archives > 0;
        case 'no_poster':
          return f.image_count === 0;
        case 'has_poster':
          return f.image_count > 0;
        default:
          return true;
      }
    });
  }, [rawCurrentSubfolders, debouncedSearch, subfolderFilter]);

  const deletableVisibleSubfolders = useMemo(
    () => visibleSubfolders.filter((f) => !f.is_root),
    [visibleSubfolders]
  );

  // Global Folder Audit & Cleanup list (`navView === 'folder_audit'`)
  const auditFolders = useMemo<FlatFolderInfo[]>(() => {
    if (navView !== 'folder_audit') return [];
    const qTokens = debouncedSearch
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);

    const matched = folderIndex.list.filter(({ node, ancestors }) => {
      if (node.is_root) return false;
      if (qTokens.length > 0) {
        const fullCrumbs = [...ancestors.map((a) => a.name), node.name]
          .join(' / ')
          .toLowerCase();
        if (!qTokens.every((tok) => fullCrumbs.includes(tok))) return false;
      }
      switch (auditTab) {
        case 'empty_strict':
          return node.recursive_total_files === 0;
        case 'no_models':
          return node.recursive_count === 0;
        case 'archives':
          return node.archive_count > 0;
        case 'no_poster':
          return node.direct_count > 0 && node.image_count === 0;
      }
    });

    if (
      auditCollapseNested &&
      (auditTab === 'empty_strict' || auditTab === 'no_models') &&
      matched.length > 1
    ) {
      const matchedIdSet = new Set(matched.map((m) => m.node.id));
      return matched.filter(
        ({ ancestors }) => !ancestors.some((anc) => !anc.is_root && matchedIdSet.has(anc.id))
      );
    }
    return matched;
  }, [navView, folderIndex.list, debouncedSearch, auditTab, auditCollapseNested]);

  // Keep `auditSelectedIds` synchronized with currently visible `auditFolders`
  useEffect(() => {
    if (navView !== 'folder_audit') return;
    const validIds = new Set(auditFolders.map((f) => f.node.id));
    setAuditSelectedIds((prev) => {
      let changed = false;
      const next = new Set<string>();
      for (const id of prev) {
        if (validIds.has(id)) next.add(id);
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, [navView, auditFolders]);

  const enabledExternalApps = useMemo<ExternalAppConfig[]>(
    () => overview.external_apps.filter((a) => a.enabled),
    [overview.external_apps]
  );

  // Grid viewport measurement for row virtualization
  useEffect(() => {
    const el = gridScrollRef.current;
    if (!el) return;
    const update = () => {
      setGridViewport({
        width: el.clientWidth,
        height: el.clientHeight,
        scrollTop: el.scrollTop,
      });
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const gridMetrics = useMemo(() => {
    const gap = 12;
    const padX = 28;
    const availW = Math.max(200, gridViewport.width - padX);
    const cols = Math.max(1, Math.floor((availW + gap) / (cardSize + gap)));
    const colW = (availW - gap * (cols - 1)) / cols;
    const cardH = Math.round(colW + 56);
    const rowH = cardH + gap;
    const totalRows = Math.ceil(totalMatching / cols);
    const totalHeight = Math.max(0, totalRows * rowH - gap);

    const subH = subfolderBoxRef.current?.offsetHeight ?? 0;
    const relScroll = Math.max(0, gridViewport.scrollTop - subH);
    const startRow = Math.max(0, Math.floor(relScroll / rowH) - 3);
    const endRow = Math.min(
      totalRows - 1,
      Math.ceil((relScroll + gridViewport.height) / rowH) + 3
    );

    return { gap, cols, colW, cardH, rowH, totalRows, totalHeight, startRow, endRow };
  }, [gridViewport, cardSize, totalMatching, visibleSubfolders.length, folderDisplayMode]);

  // Reset & fetch initial/current visible page whenever `overview.revision` or `queryKey` changes
  useEffect(() => {
    if (overview.revision === 0) return;
    const token = `${overview.revision}:${queryKey}`;
    cacheTokenRef.current = token;
    loadedPagesRef.current.clear();
    inflightPagesRef.current.clear();

    const curPage = Math.max(0, Math.floor((gridMetrics.startRow * gridMetrics.cols) / PAGE_SIZE));
    fetchQueryPage(curPage, querySpec, token, true);
    if (curPage !== 0) {
      fetchQueryPage(0, querySpec, token, false);
    }
  }, [overview.revision, queryKey]);

  // On scroll: fetch any visible pages not yet cached
  useEffect(() => {
    if (overview.revision === 0 || totalMatching === 0 || gridMetrics.endRow < gridMetrics.startRow) {
      return;
    }
    const token = cacheTokenRef.current;
    if (!token) return;
    const minIdx = Math.max(0, gridMetrics.startRow * gridMetrics.cols);
    const maxIdx = Math.min(totalMatching - 1, (gridMetrics.endRow + 1) * gridMetrics.cols - 1);
    const firstPage = Math.floor(minIdx / PAGE_SIZE);
    const lastPage = Math.floor(maxIdx / PAGE_SIZE);
    for (let p = firstPage; p <= lastPage; p++) {
      if (!loadedPagesRef.current.has(p) && !inflightPagesRef.current.has(p)) {
        fetchQueryPage(p, querySpec, token, false);
      }
    }
  }, [gridMetrics.startRow, gridMetrics.endRow, gridMetrics.cols, totalMatching, overview.revision, querySpec, fetchQueryPage]);

  // Ensure `primaryItem` is always available even if selected outside current page
  useEffect(() => {
    if (!primaryId) {
      setFallbackPrimaryItem(null);
      return;
    }
    if (itemsById.has(primaryId)) {
      setFallbackPrimaryItem(null);
      return;
    }
    invoke<ModelItem | null>('get_item_detail', { itemId: primaryId })
      .then((it) => setFallbackPrimaryItem(it))
      .catch(() => setFallbackPrimaryItem(null));
  }, [primaryId, itemsById, overview.revision]);

  const primaryItem = useMemo<ModelItem | null>(() => {
    if (primaryId && itemsById.has(primaryId)) return itemsById.get(primaryId)!;
    if (fallbackPrimaryItem && fallbackPrimaryItem.id === primaryId) return fallbackPrimaryItem;
    for (const id of selectedIds) {
      if (itemsById.has(id)) return itemsById.get(id)!;
    }
    return null;
  }, [primaryId, selectedIds, itemsById, fallbackPrimaryItem]);

  useEffect(() => {
    if (primaryItem) {
      setInspNameInput(primaryItem.name);
      setInspNotesInput(primaryItem.notes);
    } else {
      setInspNameInput('');
      setInspNotesInput('');
    }
  }, [primaryItem?.id, primaryItem?.name, primaryItem?.notes]);

  // Automated `--ui-smoke` hook for live WebView2 end-to-end verification
  useEffect(() => {
    let ran = false;
    invoke<string | null>('get_ui_smoke_config').then(async (reportPath) => {
      if (!reportPath || ran) return;
      ran = true;
      await new Promise((r) => setTimeout(r, 900));
      try {
        const rawOv = await invoke<RawLibraryOverview>('rescan_library');
        const ov = normalizeOverview(rawOv);
        const page = await invoke<QueryPageResult>('query_items', {
          spec: {
            nav_view: 'all',
            folder_id: null,
            include_subfolders: true,
            ext_filter: 'all',
            file_filter: 'all',
            tag: null,
            search: '',
            sort_by: 'name',
            sort_asc: true,
          },
          offset: 0,
          limit: 50,
        });
        let posterOk = true;
        let meshOk = true;
        let vector2dOk = true;
        if (page.items.length > 0) {
          const first3d = page.items.find((it) => itemFamily(it) === '3d') || null;
          const firstAny = first3d || page.items[0];
          const pRes = await fetch(posterUrl(firstAny, 'auto'));
          posterOk = pRes.ok && (await pRes.arrayBuffer()).byteLength > 64;
          if (first3d) {
            const mRes = await fetch(
              `http://tnstl.localhost/mesh?id=${encodeURIComponent(first3d.id)}&v=${first3d.poster_version}`
            );
            meshOk = mRes.ok && (await mRes.arrayBuffer()).byteLength > 32;
          }
          const firstVec = page.items.find(
            (it) => it.ext === 'dxf' || it.ext === 'dxg' || it.ext === 'gcode'
          );
          if (firstVec) {
            const vRes = await fetch(
              `http://tnstl.localhost/vector2d?id=${encodeURIComponent(firstVec.id)}&v=${firstVec.poster_version}`
            );
            const vpRes = await fetch(posterUrl(firstVec, 'auto'));
            vector2dOk =
              vRes.ok &&
              (await vRes.text()).includes('<svg') &&
              vpRes.ok &&
              (await vpRes.arrayBuffer()).byteLength > 100;
          }
        }
        const testCanvas = document.createElement('canvas');
        const webgl2Ok = Boolean(testCanvas.getContext('webgl2'));
        const extAppsOk = ov.external_apps.length > 0;
        await invoke('write_ui_smoke_report', {
          reportJson: JSON.stringify(
            {
              status: posterOk && meshOk && vector2dOk && webgl2Ok && extAppsOk ? 'PASS' : 'FAIL',
              roots: ov.roots.length,
              items: ov.total_items,
              count3d: ov.count_3d,
              countVector: ov.count_vector,
              countCnc: ov.count_cnc,
              countDoc: ov.count_doc,
              countImage: ov.count_image,
              paginatedItems: page.items.length,
              posterProtocolOk: posterOk,
              meshProtocolOk: meshOk,
              vector2dProtocolOk: vector2dOk,
              webgl2Ok,
              emptyFoldersStrictCount: ov.empty_folders_strict_count,
              emptyFoldersNoModelCount: ov.empty_folders_no_model_count,
              duplicateItemsCount: ov.duplicate_items_count,
              externalAppsCount: ov.external_apps.length,
              enabledExternalApps: ov.external_apps
                .filter((a) => a.enabled)
                .map((a) => a.name),
              domTitle: document.title,
            },
            null,
            2
          ),
        });
      } catch (e) {
        await invoke('write_ui_smoke_report', {
          reportJson: JSON.stringify({ status: 'FAIL', error: String(e) }),
        });
      }
    });
  }, []);

  const isSelfDraggingRef = useRef<boolean>(false);

  // External Windows Explorer Drag & Drop (`onDragDropEvent`)
  useEffect(() => {
    const unlistenPromise = getCurrentWebview().onDragDropEvent(async (event) => {
      const payload = event.payload;
      if (payload.type === 'enter' || payload.type === 'over') {
        const dpr = window.devicePixelRatio || 1;
        const cssX = payload.position.x / dpr;
        const cssY = payload.position.y / dpr;
        const el = document.elementFromPoint(cssX, cssY) as HTMLElement | null;

        if (!isSelfDraggingRef.current) {
          const itemEl = el?.closest('[data-drop-item-id]') as HTMLElement | null;
          if (itemEl) {
            const iid = itemEl.getAttribute('data-drop-item-id')!;
            const it = itemsByIdRef.current.get(iid);
            setExtDragTarget({ kind: 'item', id: iid, name: it?.name || 'Modèle' });
            return;
          }
        }

        const folderEl = el?.closest('[data-drop-folder-id]') as HTMLElement | null;
        if (folderEl) {
          const fid = folderEl.getAttribute('data-drop-folder-id')!;
          const fn = folderIndexRef.current.map.get(fid)?.node;
          setExtDragTarget({ kind: 'folder', id: fid, name: fn?.name || 'Dossier' });
          return;
        }

        if (isSelfDraggingRef.current) {
          setExtDragTarget(null);
          return;
        }

        setExtDragTarget({ kind: 'root' });
      } else if (payload.type === 'leave') {
        setExtDragTarget(null);
      } else if (payload.type === 'drop') {
        const dpr = window.devicePixelRatio || 1;
        const cssX = payload.position.x / dpr;
        const cssY = payload.position.y / dpr;
        const el = document.elementFromPoint(cssX, cssY) as HTMLElement | null;

        const itemEl = !isSelfDraggingRef.current
          ? (el?.closest('[data-drop-item-id]') as HTMLElement | null)
          : null;
        const folderEl = el?.closest('[data-drop-folder-id]') as HTMLElement | null;

        const targetItemId = itemEl ? itemEl.getAttribute('data-drop-item-id') : null;
        const targetFolderId = folderEl ? folderEl.getAttribute('data-drop-folder-id') : null;

        setExtDragTarget(null);
        if (!payload.paths || payload.paths.length === 0) return;
        if (isSelfDraggingRef.current && !targetFolderId) return;

        try {
          if (!isSelfDraggingRef.current) {
            setStatusMsg('Montage instantané du dossier / NAS...');
          }
          const res = await invoke<RawActionResult>('handle_external_drop', {
            paths: payload.paths,
            targetFolderId,
            targetItemId,
          });
          applyOverview(res.overview, res.message || undefined);
          if (res.focus_folder_id) {
            setNavView('folder');
            setSelectedFolderId(res.focus_folder_id);
          }
          if (res.focus_item_id) {
            setSelectedIds(new Set([res.focus_item_id]));
            setPrimaryId(res.focus_item_id);
          }
        } catch (err) {
          setStatusMsg(`Erreur glisser-déposer : ${String(err)}`);
        }
      }
    });

    return () => {
      unlistenPromise.then((f) => f());
    };
  }, [applyOverview]);

  // Launch native Windows OLE file drag (`CF_HDROP`) to external applications (PrusaSlicer, Bambu Studio, Explorer, LightBurn...)
  const startNativeExternalDrag = useCallback((paths: string[]) => {
    if (paths.length === 0) return;
    setInternalDrag(null);
    isSelfDraggingRef.current = true;
    invoke<string>('start_external_file_drag', { paths })
      .then((msg) => {
        isSelfDraggingRef.current = false;
        setExtDragTarget(null);
        if (msg) setStatusMsg(msg);
      })
      .catch((err) => {
        isSelfDraggingRef.current = false;
        setExtDragTarget(null);
        setStatusMsg(`Glisser-déposer externe impossible : ${String(err)}`);
      });
  }, []);

  // Pointer Drag-and-Drop:
  // - Dragging a model card starts a real Windows OLE file drag (`DoDragDrop` / `CF_HDROP`) immediately on 5px movement
  //   so you can drag the STL image straight into PrusaSlicer, Bambu Studio, OrcaSlicer, Windows Explorer, OR onto any folder inside TNSTL!
  // - Dragging a folder uses the internal folder move handler.
  useEffect(() => {
    if (!internalDrag) return;

    let promotedToExternal = false;

    const onMove = (e: PointerEvent) => {
      if (promotedToExternal) return;
      const dist = Math.hypot(e.clientX - internalDrag.startX, e.clientY - internalDrag.startY);

      if (
        internalDrag.kind === 'items' &&
        dist >= 5 &&
        internalDrag.paths &&
        internalDrag.paths.length > 0
      ) {
        promotedToExternal = true;
        startNativeExternalDrag(internalDrag.paths);
        return;
      }

      const active = internalDrag.active || dist >= 6;
      let hoverFolderId: string | null = null;
      if (active) {
        const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
        const folderEl = el?.closest('[data-drop-folder-id]') as HTMLElement | null;
        if (folderEl) {
          hoverFolderId = folderEl.getAttribute('data-drop-folder-id');
        }
      }
      setInternalDrag((prev) =>
        prev ? { ...prev, x: e.clientX, y: e.clientY, active, hoverFolderId } : null
      );
    };

    const onUp = async () => {
      if (promotedToExternal) return;
      const drag = internalDrag;
      setInternalDrag(null);
      if (!drag.active || !drag.hoverFolderId) return;

      if (drag.kind === 'folder' && drag.ids[0] !== drag.hoverFolderId) {
        const src = folderIndexRef.current.map.get(drag.ids[0])?.node;
        // Lâché sur son propre parent : rien à faire (pas d'aller-retour disque ni de message d'erreur).
        if (src && src.parent_id === drag.hoverFolderId) return;
        await moveFolderTo(drag.ids[0], drag.hoverFolderId);
      }
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
  }, [internalDrag, moveFolderTo, startNativeExternalDrag]);

  // ======================= ACTIONS =======================

  const handleAddWatchedRoots = async () => {
    try {
      const res = await invoke<RawActionResult | null>('pick_and_add_roots');
      if (res) {
        applyOverview(res.overview, res.message);
        if (res.focus_folder_id) {
          setNavView('folder');
          setSelectedFolderId(res.focus_folder_id);
        }
      }
    } catch (err) {
      setStatusMsg(`Erreur : ${String(err)}`);
    }
  };

  const handleConnectNasPath = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const p = nasPathInput.trim();
    if (!p) return;
    try {
      setStatusMsg(`Connexion au partage NAS « ${p} »...`);
      const res = await invoke<RawActionResult>('connect_nas_path', { path: p });
      setNasPathInput('');
      applyOverview(res.overview, res.message);
      if (res.focus_folder_id) {
        setNavView('folder');
        setSelectedFolderId(res.focus_folder_id);
      }
    } catch (err) {
      setStatusMsg(`Connexion NAS impossible : ${String(err)}`);
    }
  };

  const handleExportNasConfig = async () => {
    try {
      const saved = await invoke<string | null>('export_nas_config_dialog');
      if (saved) {
        setStatusMsg(`Fichier multi-postes exporté : ${saved}`);
      }
    } catch (err) {
      setStatusMsg(`Export impossible : ${String(err)}`);
    }
  };

  const handleImportNasConfig = async () => {
    try {
      const res = await invoke<RawActionResult | null>('import_nas_config_dialog');
      if (res) {
        applyOverview(res.overview, res.message);
        if (res.focus_folder_id) {
          setNavView('folder');
          setSelectedFolderId(res.focus_folder_id);
        }
      }
    } catch (err) {
      setStatusMsg(`Import impossible : ${String(err)}`);
    }
  };

  const handleToggleBatchPosters = async (active: boolean) => {
    try {
      const ov = await invoke<RawLibraryOverview>('set_batch_poster_worker', { active });
      applyOverview(
        ov,
        active
          ? 'Pré-génération arrière-plan des affiches 3D partagées sur le NAS démarrée.'
          : 'Pré-génération arrière-plan suspendue.'
      );
    } catch (err) {
      setStatusMsg(`Erreur cache affiches : ${String(err)}`);
    }
  };

  const handleRescan = async () => {
    try {
      setStatusMsg('Réindexation parallèle (16 flux SMB) lancée...');
      const ov = await invoke<RawLibraryOverview>('rescan_library');
      applyOverview(ov);
    } catch (err) {
      setStatusMsg(`Erreur actualisation : ${String(err)}`);
    }
  };

  const openNewSubfolderDialog = (folder?: FolderNode | null) => {
    const target =
      folder ||
      currentFolderInfo?.node ||
      (overview.folders.length > 0 ? overview.folders[0] : null);
    if (!target) {
      setStatusMsg('Synchronisez d’abord un dossier racine ou un NAS pour créer un sous-dossier.');
      return;
    }
    setNewSubfolderName('');
    setNewSubfolderModal({ parentId: target.id, parentName: target.name });
  };

  const submitCreateSubfolder = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newSubfolderModal || !newSubfolderName.trim()) return;
    try {
      const res = await invoke<RawActionResult>('create_subfolder', {
        parentFolderId: newSubfolderModal.parentId,
        name: newSubfolderName.trim(),
      });
      setExpandedFolders((prev) => new Set(prev).add(newSubfolderModal.parentId));
      setNewSubfolderModal(null);
      applyOverview(res.overview, res.message);
      if (res.focus_folder_id) {
        setNavView('folder');
        setSelectedFolderId(res.focus_folder_id);
      }
    } catch (err) {
      setStatusMsg(`Création refusée : ${String(err)}`);
    }
  };

  const commitFolderRename = async (folderId: string, newName: string) => {
    setRenamingFolderId(null);
    const trimmed = newName.trim();
    const existing = folderIndex.map.get(folderId)?.node;
    if (!trimmed || !existing || trimmed === existing.name) return;
    try {
      const res = await invoke<RawActionResult>('rename_folder', {
        folderId,
        newName: trimmed,
      });
      applyOverview(res.overview, res.message);
      if (selectedFolderId === folderId && res.focus_folder_id) {
        setSelectedFolderId(res.focus_folder_id);
      }
    } catch (err) {
      setStatusMsg(`Renommage dossier impossible : ${String(err)}`);
    }
  };

  /// Si la Corbeille a été refusée sur un dossier réseau, ouvre la confirmation et renvoie true.
  const askPermanentDeleteIfNeeded = (err: unknown, retry: () => Promise<void>): boolean => {
    const text = String(err);
    const idx = text.indexOf(NEED_PERMANENT_DELETE);
    if (idx < 0) return false;
    const count = parseInt(text.slice(idx + NEED_PERMANENT_DELETE.length + 1), 10);
    setPermanentDeleteAsk({ count: Number.isFinite(count) && count > 0 ? count : 1, run: retry });
    return true;
  };

  const handleDeleteFolder = async (folder: FolderNode, allowPermanent = false) => {
    try {
      if (folder.is_root) {
        const ov = await invoke<RawLibraryOverview>('remove_root', { folderId: folder.id });
        if (selectedFolderId === folder.id) {
          setNavView('all');
          setSelectedFolderId(null);
        }
        applyOverview(
          ov,
          `Dossier « ${folder.name} » retiré de ce poste (fichiers et index NAS conservés).`
        );
      } else {
        const ov = await invoke<RawLibraryOverview>('delete_folder_to_trash', {
          folderId: folder.id,
          allowPermanent,
        });
        if (selectedFolderId === folder.id) {
          setSelectedFolderId(folder.parent_id);
        }
        applyOverview(ov, `Sous-dossier « ${folder.name} » supprimé.`);
      }
    } catch (err) {
      if (askPermanentDeleteIfNeeded(err, () => handleDeleteFolder(folder, true))) return;
      setStatusMsg(`Erreur : ${String(err)}`);
    }
  };

  const handleBatchDeleteFolders = async (folderIds: string[], allowPermanent = false) => {
    if (folderIds.length === 0) return;
    try {
      const res = await invoke<RawActionResult>('delete_folders_batch', {
        folderIds,
        allowPermanent,
      });
      if (selectedFolderId && folderIds.includes(selectedFolderId)) {
        const curParent = folderIndex.map.get(selectedFolderId)?.node.parent_id ?? null;
        setSelectedFolderId(curParent);
      }
      setAuditSelectedIds((prev) => {
        const next = new Set(prev);
        for (const id of folderIds) next.delete(id);
        return next;
      });
      applyOverview(res.overview, res.message);
    } catch (err) {
      if (askPermanentDeleteIfNeeded(err, () => handleBatchDeleteFolders(folderIds, true))) return;
      setStatusMsg(`Suppression de dossiers impossible : ${String(err)}`);
    }
  };

  const openFolderAuditView = (preferredTab?: FolderAuditTab) => {
    const tab =
      preferredTab ||
      (overview.empty_folders_strict_count > 0
        ? 'empty_strict'
        : overview.empty_folders_no_model_count > 0
        ? 'no_models'
        : overview.archive_folders_count > 0
        ? 'archives'
        : 'empty_strict');
    setAuditTab(tab);
    setAuditSelectedIds(new Set());
    setNavView('folder_audit');
  };

  const handleImportIntoFolder = async (targetFolderId: string, pickFolders: boolean) => {
    try {
      const res = await invoke<RawActionResult | null>('pick_and_import_into_folder', {
        targetFolderId,
        pickFolders,
      });
      if (res) applyOverview(res.overview, res.message);
    } catch (err) {
      setStatusMsg(`Import impossible : ${String(err)}`);
    }
  };

  const commitItemRename = async () => {
    if (!primaryItem) return;
    const trimmed = inspNameInput.trim();
    if (!trimmed || trimmed === primaryItem.name) return;
    try {
      const res = await invoke<RawActionResult>('rename_item', {
        itemId: primaryItem.id,
        newStem: trimmed,
      });
      applyOverview(res.overview, res.message);
      if (res.focus_item_id) {
        setSelectedIds(new Set([res.focus_item_id]));
        setPrimaryId(res.focus_item_id);
      }
    } catch (err) {
      setStatusMsg(`Renommage impossible : ${String(err)}`);
      setInspNameInput(primaryItem.name);
    }
  };

  const handleToggleFavorite = async (ids: string[], nextFav: boolean) => {
    if (ids.length === 0) return;
    try {
      const ov = await invoke<RawLibraryOverview>('update_item_metadata', {
        itemIds: ids,
        favorite: nextFav,
        tags: null,
        addTag: null,
        removeTag: null,
        notes: null,
      });
      applyOverview(ov);
    } catch (err) {
      setStatusMsg(`Erreur métadonnées : ${String(err)}`);
    }
  };

  const handleAddTag = async (ids: string[], tag: string) => {
    const clean = tag.trim();
    if (!clean || ids.length === 0) return;
    try {
      const ov = await invoke<RawLibraryOverview>('update_item_metadata', {
        itemIds: ids,
        favorite: null,
        tags: null,
        addTag: clean,
        removeTag: null,
        notes: null,
      });
      applyOverview(ov);
      setNewTagInput('');
    } catch (err) {
      setStatusMsg(`Erreur ajout étiquette : ${String(err)}`);
    }
  };

  const handleRemoveTag = async (ids: string[], tag: string) => {
    if (ids.length === 0) return;
    try {
      const ov = await invoke<RawLibraryOverview>('update_item_metadata', {
        itemIds: ids,
        favorite: null,
        tags: null,
        addTag: null,
        removeTag: tag,
        notes: null,
      });
      applyOverview(ov);
    } catch (err) {
      setStatusMsg(`Erreur retrait étiquette : ${String(err)}`);
    }
  };

  const commitItemNotes = async () => {
    if (!primaryItem || inspNotesInput === primaryItem.notes) return;
    try {
      const ov = await invoke<RawLibraryOverview>('update_item_metadata', {
        itemIds: [primaryItem.id],
        favorite: null,
        tags: null,
        addTag: null,
        removeTag: null,
        notes: inspNotesInput,
      });
      applyOverview(ov);
    } catch (err) {
      setStatusMsg(`Erreur sauvegarde notes : ${String(err)}`);
    }
  };

  const handleDeleteItems = async (ids: string[], allowPermanent = false) => {
    if (ids.length === 0) return;
    try {
      const ov = await invoke<RawLibraryOverview>('delete_items_to_trash', {
        itemIds: ids,
        allowPermanent,
      });
      setSelectedIds(new Set());
      setPrimaryId(null);
      applyOverview(ov, `${ids.length} modèle(s) supprimé(s).`);
    } catch (err) {
      if (askPermanentDeleteIfNeeded(err, () => handleDeleteItems(ids, true))) return;
      setStatusMsg(`Suppression impossible : ${String(err)}`);
    }
  };

  const handlePickPoster = async (itemId: string) => {
    try {
      const ov = await invoke<RawLibraryOverview | null>('pick_item_poster', { itemId });
      if (ov) applyOverview(ov, 'Affiche enregistrée sur le disque/NAS à côté du modèle.');
    } catch (err) {
      setStatusMsg(`Erreur affiche : ${String(err)}`);
    }
  };

  const handleCapturePosterFrom3D = async (itemId: string, pngBytes: number[]) => {
    try {
      const ov = await invoke<RawLibraryOverview>('save_captured_poster', {
        itemId,
        pngBytes,
      });
      applyOverview(ov, 'Vue 3D capturée et enregistrée comme affiche PNG partagée.');
    } catch (err) {
      setStatusMsg(`Capture impossible : ${String(err)}`);
    }
  };

  const handleClearPoster = async (itemId: string) => {
    try {
      const ov = await invoke<RawLibraryOverview>('clear_item_poster', { itemId });
      applyOverview(ov, 'Affiche personnalisée retirée — retour au rendu 3D automatique.');
    } catch (err) {
      setStatusMsg(`Erreur : ${String(err)}`);
    }
  };

  // External Applications ("Ouvrir..." + Configuration Modal)
  const getTargetModelPaths = (explicitItem?: ModelItem | null): string[] => {
    if (explicitItem && !selectedIds.has(explicitItem.id)) {
      return [explicitItem.path];
    }
    if (selectedIds.size > 1) {
      const list: string[] = [];
      for (const id of selectedIds) {
        const hit = itemsById.get(id);
        if (hit) list.push(hit.path);
      }
      if (list.length > 0) return list;
    }
    if (explicitItem) return [explicitItem.path];
    if (primaryItem) return [primaryItem.path];
    return [];
  };

  const triggerOpenAppMenu = (e: React.MouseEvent<HTMLElement>, paths: string[]) => {
    e.stopPropagation();
    setCtxMenu(null);
    if (paths.length === 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const estHeight = Math.min(365, Math.max(115, enabledExternalApps.length * 34 + 78));
    const y =
      rect.bottom + estHeight + 12 > window.innerHeight
        ? Math.max(12, rect.top - estHeight - 6)
        : rect.bottom + 5;
    const x = Math.max(8, Math.min(rect.left, window.innerWidth - 285));
    setOpenAppMenu((prev) =>
      prev && Math.abs(prev.x - x) < 4 && Math.abs(prev.y - y) < 4 ? null : { paths, x, y }
    );
  };

  const handleLaunchExternalApp = async (appId: string, paths: string[]) => {
    setOpenAppMenu(null);
    setCtxMenu(null);
    if (paths.length === 0) return;
    try {
      const msg = await invoke<string>('open_with_app', { appId, paths });
      setStatusMsg(msg);
    } catch (err) {
      setStatusMsg(`Ouverture externe impossible : ${String(err)}`);
    }
  };

  const openConfigModal = () => {
    setOpenAppMenu(null);
    setCtxMenu(null);
    setConfigAppsDraft(overview.external_apps.map((a) => ({ ...a })));
    setConfigModalOpen(true);
  };

  const handleAddCustomExternalApp = async () => {
    try {
      const picked = await invoke<[string, string] | null>('pick_external_app_exe');
      if (!picked) return;
      const [suggestedName, exePath] = picked;
      const newApp: ExternalAppConfig = {
        id: `custom_${Date.now()}_${Math.floor(Math.random() * 1000)}`,
        name: suggestedName,
        category: 'other',
        kind: 'exe',
        target: exePath,
        enabled: true,
        is_custom: true,
        detected: true,
      };
      setConfigAppsDraft((prev) => [newApp, ...prev]);
    } catch (err) {
      setStatusMsg(`Sélection d'application impossible : ${String(err)}`);
    }
  };

  const handleBrowseAppExe = async (appId: string) => {
    try {
      const picked = await invoke<[string, string] | null>('pick_external_app_exe');
      if (!picked) return;
      const [, exePath] = picked;
      setConfigAppsDraft((prev) =>
        prev.map((a) =>
          a.id === appId ? { ...a, target: exePath, detected: true, enabled: true } : a
        )
      );
    } catch (err) {
      setStatusMsg(`Sélection d'exécutable impossible : ${String(err)}`);
    }
  };

  const handleRedetectApps = async () => {
    try {
      const rawOv = await invoke<RawLibraryOverview>('redetect_external_apps');
      const ov = normalizeOverview(rawOv);
      applyOverview(
        rawOv,
        'Détection automatique des applications (3D Builder, Slicers, Blender...) mise à jour.'
      );
      setConfigAppsDraft(ov.external_apps.map((a) => ({ ...a })));
    } catch (err) {
      setStatusMsg(`Détection impossible : ${String(err)}`);
    }
  };

  const handleSaveConfigApps = async () => {
    try {
      const rawOv = await invoke<RawLibraryOverview>('save_external_apps', {
        apps: configAppsDraft,
      });
      setConfigModalOpen(false);
      applyOverview(rawOv, 'Configuration de la liste « Ouvrir... » enregistrée.');
    } catch (err) {
      setStatusMsg(`Sauvegarde configuration impossible : ${String(err)}`);
    }
  };

  const handleCardSelect = (item: ModelItem, absIdx: number, e: React.MouseEvent) => {
    if (e.shiftKey && primaryId) {
      let anchorIdx = -1;
      for (const [k, v] of itemsByIndex.entries()) {
        if (v.id === primaryId) {
          anchorIdx = k;
          break;
        }
      }
      if (anchorIdx >= 0) {
        const lo = Math.min(anchorIdx, absIdx);
        const hi = Math.max(anchorIdx, absIdx);
        const next = new Set(e.ctrlKey || e.metaKey ? selectedIds : []);
        for (let k = lo; k <= hi; k++) {
          const hit = itemsByIndex.get(k);
          if (hit) next.add(hit.id);
        }
        setSelectedIds(next);
        return;
      }
    }
    if (e.ctrlKey || e.metaKey) {
      const next = new Set(selectedIds);
      if (next.has(item.id)) {
        next.delete(item.id);
        setSelectedIds(next);
        // l'élément principal (inspecteur, barre de sélection) doit rester un élément sélectionné
        setPrimaryId(next.size > 0 ? Array.from(next)[next.size - 1] : null);
      } else {
        next.add(item.id);
        setSelectedIds(next);
        setPrimaryId(item.id);
      }
    } else {
      setSelectedIds(new Set([item.id]));
      setPrimaryId(item.id);
    }
  };

  // Global Keyboard Shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      const inInput = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        if (settingsOpen) return;
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
        return;
      }

      if (e.key === 'Escape') {
        if (openAppMenu) setOpenAppMenu(null);
        else if (lightboxImage) setLightboxImage(null);
        else if (configModalOpen) setConfigModalOpen(false);
        else if (quickLookItemId) setQuickLookItemId(null);
        else if (nasModalOpen) setNasModalOpen(false);
        else if (ctxMenu) setCtxMenu(null);
        else if (newSubfolderModal) setNewSubfolderModal(null);
        else if (moveModalItemIds) setMoveModalItemIds(null);
        else if (moveFolderModal) setMoveFolderModal(null);
        else if (settingsOpen) cancelSettings();
        return;
      }

      // Paramètres ouverts : aucun raccourci de bibliothèque (Suppr, F2, flèches…) derrière la fenêtre
      if (inInput || settingsOpen) return;

      if (e.code === 'Space') {
        if (primaryItem) {
          e.preventDefault();
          setQuickLookItemId((cur) => (cur ? null : primaryItem.id));
        }
      } else if (e.key === 'F2') {
        e.preventDefault();
        if (primaryItem) {
          const el = document.getElementById('inspector-rename-input') as HTMLInputElement | null;
          el?.focus();
          el?.select();
        } else if (navView === 'folder' && currentFolderInfo) {
          setRenamingFolderId(currentFolderInfo.node.id);
          setRenameFolderText(currentFolderInfo.node.name);
        }
      } else if (e.key === 'Delete' && selectedIds.size > 0) {
        e.preventDefault();
        handleDeleteItems(Array.from(selectedIds));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
        e.preventDefault();
        const loaded = new Set<string>();
        for (const it of itemsByIndex.values()) loaded.add(it.id);
        setSelectedIds(loaded);
        if (!primaryId && itemsByIndex.has(0)) {
          setPrimaryId(itemsByIndex.get(0)!.id);
        }
      } else if (
        ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(e.key) &&
        totalMatching > 0
      ) {
        e.preventDefault();
        let curIdx = -1;
        if (primaryId) {
          for (const [k, v] of itemsByIndex.entries()) {
            if (v.id === primaryId) {
              curIdx = k;
              break;
            }
          }
        }
        let nextIdx = 0;
        if (curIdx >= 0) {
          const delta =
            e.key === 'ArrowRight'
              ? 1
              : e.key === 'ArrowLeft'
              ? -1
              : e.key === 'ArrowDown'
              ? gridMetrics.cols
              : -gridMetrics.cols;
          nextIdx = Math.max(0, Math.min(totalMatching - 1, curIdx + delta));
        }
        const target = itemsByIndex.get(nextIdx);
        if (target) {
          setSelectedIds(new Set([target.id]));
          setPrimaryId(target.id);
        }
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    primaryItem,
    primaryId,
    selectedIds,
    itemsByIndex,
    totalMatching,
    gridMetrics.cols,
    lightboxImage,
    openAppMenu,
    configModalOpen,
    quickLookItemId,
    nasModalOpen,
    ctxMenu,
    newSubfolderModal,
    moveModalItemIds,
    moveFolderModal,
    navView,
    currentFolderInfo,
    settingsOpen,
    cancelSettings,
  ]);

  // ======================= RECURSIVE FOLDER TREE RENDERER =======================

  // Glisser un dossier (arborescence ou carte de sous-dossier) vers un autre dossier de la liste de gauche.
  const startFolderDrag = (e: React.PointerEvent, node: FolderNode) => {
    if (e.button !== 0 || node.is_root) return;
    if ((e.target as HTMLElement).closest('button, input')) return;
    setInternalDrag({
      kind: 'folder',
      ids: [node.id],
      label: `Dossier : ${node.name}`,
      startX: e.clientX,
      startY: e.clientY,
      x: e.clientX,
      y: e.clientY,
      active: false,
      hoverFolderId: null,
    });
  };

  const renderFolderTree = (nodes: FolderNode[], depth = 0): React.ReactNode => {
    return nodes.map((node) => {
      const hasChildren = node.children.length > 0;
      const expanded = expandedFolders.has(node.id);
      const isSelected = navView === 'folder' && selectedFolderId === node.id;
      const isDropHover =
        (internalDrag?.active && internalDrag.hoverFolderId === node.id) ||
        (extDragTarget?.kind === 'folder' && extDragTarget.id === node.id);

      return (
        <React.Fragment key={node.id}>
          <div
            className={`nav-row ${isSelected ? 'active' : ''} ${isDropHover ? 'drop-target' : ''}`}
            style={{ paddingLeft: `${8 + depth * 14}px` }}
            data-drop-folder-id={node.id}
            onClick={() => {
              setNavView('folder');
              setSelectedFolderId(node.id);
            }}
            onDoubleClick={(e) => {
              e.stopPropagation();
              setRenamingFolderId(node.id);
              setRenameFolderText(node.name);
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              setCtxMenu({ kind: 'folder', folder: node, x: e.clientX, y: e.clientY });
            }}
            onPointerDown={(e) => {
              if (renamingFolderId === node.id) return;
              startFolderDrag(e, node);
            }}
            title={node.name}
          >
            <span
              className={`tree-chevron ${hasChildren ? '' : 'placeholder'}`}
              onClick={(e) => {
                e.stopPropagation();
                setExpandedFolders((prev) => {
                  const next = new Set(prev);
                  if (next.has(node.id)) next.delete(node.id);
                  else next.add(node.id);
                  return next;
                });
              }}
            >
              <Icon name={expanded ? 'chevron-down' : 'chevron-right'} size={12} />
            </span>

            <Icon
              name={node.is_root ? 'server' : 'folder'}
              size={14}
              color={node.color || (node.is_root ? 'var(--accent)' : 'var(--muted)')}
              filled={Boolean(node.color) && !node.is_root}
            />

            {renamingFolderId === node.id ? (
              <input
                className="inline-rename-input"
                autoFocus
                value={renameFolderText}
                onClick={(e) => e.stopPropagation()}
                onChange={(e) => setRenameFolderText(e.target.value)}
                onBlur={() => commitFolderRename(node.id, renameFolderText)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') commitFolderRename(node.id, renameFolderText);
                  if (e.key === 'Escape') setRenamingFolderId(null);
                }}
              />
            ) : (
              <span className="nav-row-label">{node.name}</span>
            )}

            <span className="nav-row-count">{node.recursive_count}</span>
          </div>

          {hasChildren && expanded && renderFolderTree(node.children, depth + 1)}
        </React.Fragment>
      );
    });
  };

  // Virtualized rows slice (paginated on-demand from Rust in < 2 ms)
  const virtualRows: React.ReactNode[] = [];
  if (totalMatching > 0 && gridMetrics.endRow >= gridMetrics.startRow) {
    for (let r = gridMetrics.startRow; r <= gridMetrics.endRow; r++) {
      const startIdx = r * gridMetrics.cols;
      const endIdx = Math.min(totalMatching, startIdx + gridMetrics.cols);
      const cells: React.ReactNode[] = [];

      for (let absIdx = startIdx; absIdx < endIdx; absIdx++) {
        const item = itemsByIndex.get(absIdx);
        if (!item) {
          cells.push(
            <div key={`sk_${absIdx}`} className="model-card">
              <div className="poster-frame">
                <div className="poster-placeholder">
                  <Icon name="cube" size={22} />
                </div>
              </div>
              <div className="card-body">
                <div className="card-title" style={{ opacity: 0.4 }}>
                  Chargement...
                </div>
              </div>
            </div>
          );
          continue;
        }

        const isSelected = selectedIds.has(item.id);
        const isItemDrop = extDragTarget?.kind === 'item' && extDragTarget.id === item.id;

        cells.push(
          <div
            key={item.id}
            data-drop-item-id={item.id}
            className={`model-card ${isSelected ? 'selected' : ''} ${
              isItemDrop ? 'drop-target' : ''
            }`}
            onClick={(e) => handleCardSelect(item, absIdx, e)}
            onDoubleClick={() => setQuickLookItemId(item.id)}
            onContextMenu={(e) => {
              e.preventDefault();
              if (!selectedIds.has(item.id)) {
                setSelectedIds(new Set([item.id]));
                setPrimaryId(item.id);
              }
              setCtxMenu({ kind: 'item', item, x: e.clientX, y: e.clientY });
            }}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              if ((e.target as HTMLElement).closest('button')) return;
              const dragIds = selectedIds.has(item.id)
                ? Array.from(selectedIds)
                : [item.id];
              const dragPaths = dragIds
                .map((id) => itemsById.get(id)?.path)
                .filter((p): p is string => Boolean(p));
              if (dragPaths.length === 0) dragPaths.push(item.path);
              setInternalDrag({
                kind: 'items',
                ids: dragIds,
                paths: dragPaths,
                label:
                  dragIds.length > 1
                    ? `${dragIds.length} modèles sélectionnés`
                    : item.file_name,
                startX: e.clientX,
                startY: e.clientY,
                x: e.clientX,
                y: e.clientY,
                active: false,
                hoverFolderId: null,
              });
            }}
          >
            <div className="poster-frame">
              <img
                className={`poster-img ${
                  posterMode === 'auto' && item.poster_kind === 'sidecar' ? 'cover-fit' : ''
                }`}
                src={posterUrl(item, posterMode)}
                alt={item.name}
                draggable={false}
                loading="lazy"
                decoding="async"
              />

              <div className="card-badges-top">
                <div className="badge-group">
                  <span className={`ext-badge ${extBadgeClass(item)}`}>
                    {item.ext}
                  </span>
                  {posterMode === 'auto' && item.poster_kind === 'sidecar' && (
                    <span
                      className="poster-kind-badge"
                      title="Affiche image associée dans le dossier"
                    >
                      AFFICHE
                    </span>
                  )}
                  {isCorruptedTiny(item) ? (
                    <span
                      className="corrupt-badge"
                      title="Fichier vide (0 octet) ou tronqué"
                    >
                      0 OCTET
                    </span>
                  ) : item.is_duplicate ? (
                    <span
                      className="dup-badge"
                      title="Doublon potentiel détecté (même poids et nom similaire)"
                    >
                      DOUBLON
                    </span>
                  ) : null}
                </div>

                <div className={`card-hover-actions ${item.favorite ? 'always-on' : ''}`}>
                  <button
                    type="button"
                    className="card-mini-btn"
                    title="Ouvrir... (LightBurn, Inkscape, 3D Builder, Slicer...)"
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!selectedIds.has(item.id)) {
                        setSelectedIds(new Set([item.id]));
                        setPrimaryId(item.id);
                      }
                      triggerOpenAppMenu(e, [item.path]);
                    }}
                  >
                    <Icon name="external" size={12} />
                  </button>
                  <button
                    type="button"
                    className="card-mini-btn"
                    title="Aperçu grand format (Espace)"
                    onClick={(e) => {
                      e.stopPropagation();
                      setSelectedIds(new Set([item.id]));
                      setPrimaryId(item.id);
                      setQuickLookItemId(item.id);
                    }}
                  >
                    <Icon name="eye" size={13} />
                  </button>
                  <button
                    type="button"
                    className={`card-mini-btn ${item.favorite ? 'fav-active' : ''}`}
                    title={item.favorite ? 'Retirer des favoris' : 'Ajouter aux favoris'}
                    onClick={(e) => {
                      e.stopPropagation();
                      handleToggleFavorite([item.id], !item.favorite);
                    }}
                  >
                    <Icon name="star" size={13} filled={item.favorite} />
                  </button>
                </div>
              </div>
            </div>

            <div className="card-body">
              <div className="card-title" title={item.file_name}>
                {item.name}
              </div>
              <div className="card-sub">
                {formatCardSubtitle(item)}
              </div>
            </div>
          </div>
        );
      }

      virtualRows.push(
        <div
          key={r}
          className="virtual-row"
          style={{
            top: `${r * gridMetrics.rowH}px`,
            height: `${gridMetrics.cardH}px`,
            gridTemplateColumns: `repeat(${gridMetrics.cols}, minmax(0, 1fr))`,
            gap: `${gridMetrics.gap}px`,
          }}
        >
          {cells}
        </div>
      );
    }
  }

  const selectedArray = useMemo(() => Array.from(selectedIds), [selectedIds]);
  const quickLookItem = useMemo(() => {
    if (!quickLookItemId) return null;
    return (
      itemsById.get(quickLookItemId) ||
      (primaryItem && primaryItem.id === quickLookItemId ? primaryItem : null)
    );
  }, [quickLookItemId, itemsById, primaryItem]);

  const totalConnectedMachines = useMemo(() => {
    const names = new Set<string>();
    if (overview.machine_name) names.add(overview.machine_name);
    for (const r of overview.roots) {
      for (const m of r.connected_machines) names.add(m.name);
    }
    return names.size;
  }, [overview.roots, overview.machine_name]);

  const networkRootsCount = useMemo(
    () => overview.roots.filter((r) => r.is_network).length,
    [overview.roots]
  );

  return (
    <div
      className="app-shell"
      onClick={() => {
        if (ctxMenu) setCtxMenu(null);
        if (openAppMenu) setOpenAppMenu(null);
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => e.preventDefault()}
    >
      {/* ==================== BARRE SUPÉRIEURE (charte TN v2, 64 px) ==================== */}
      <header className="topbar">
        <div className="topbar-left">
          <div className="brand-block" title="TNSTL — Bibliothèque 3D, Gravure Laser & CNC">
            <TNLogo size={40} />
            <div className="brand-text">
              <span className="brand-title">TNSTL</span>
              <span className="brand-subtitle">Bibliothèque 3D · Laser · CNC</span>
            </div>
          </div>

          <span className="topbar-sep" />

          <div className="segmented segmented-lg" title="Filtrer par famille (3D, Vecteur 2D, Laser/CNC, PDF, Images)">
            {(
              [
                ['all', 'Tous'],
                ['family:3d', '3D'],
                ['family:vector', 'Vecteur'],
                ['family:cnc', 'Laser / CNC'],
                ['family:doc', 'PDF'],
                ['family:image', 'Images'],
              ] as const
            ).map(([key, label]) => {
              const isAct =
                extFilter === key ||
                (key === 'family:3d' && (extFilter === 'stl' || extFilter === '3mf')) ||
                (key === 'family:vector' &&
                  ['svg', 'dxf', 'dxg', 'cdr', 'ai', 'eps'].includes(extFilter)) ||
                (key === 'family:cnc' &&
                  ['lbrn2', 'lbrn', 'xcs', 'gcode', 'nc', 'tap', 'cnc'].includes(extFilter)) ||
                (key === 'family:doc' && extFilter === 'pdf') ||
                (key === 'family:image' &&
                  ['png', 'jpg', 'jpeg', 'webp', 'bmp'].includes(extFilter));
              return (
                <button
                  key={key}
                  type="button"
                  className={`seg-btn ${isAct ? 'active' : ''}`}
                  onClick={() => setExtFilter(key)}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="topbar-right">
          <button
            type="button"
            className="pill-btn"
            onClick={() => setNasModalOpen(true)}
            title="Synchronisation bidirectionnelle & partage multi-postes sur NAS"
          >
            <Icon name="server" size={16} />
            <span>
              {networkRootsCount > 0
                ? `NAS · ${totalConnectedMachines} poste${totalConnectedMachines > 1 ? 's' : ''}`
                : 'Multi-postes NAS'}
            </span>
          </button>
          <button
            type="button"
            className="pill-btn"
            onClick={handleRescan}
            title="Réindexer immédiatement les dossiers synchronisés (16 flux parallèles)"
          >
            <Icon name="refresh" size={16} />
            <span>Actualiser</span>
          </button>
          <button
            type="button"
            className="pill-btn icon-only"
            onClick={() => setTheme((t) => (t === 'light' ? 'dark' : 'light'))}
            title={theme === 'light' ? 'Passer au thème sombre' : 'Passer au thème clair'}
          >
            <Icon name={theme === 'light' ? 'moon' : 'sun'} size={16} />
          </button>
          <button
            type="button"
            className="pill-btn icon-only"
            onClick={openSettings}
            title="Paramètres (apparence, couleurs de contraste, applications externes)"
          >
            <Icon name="settings" size={16} />
          </button>
          <button
            type="button"
            className="primary-btn"
            onClick={handleAddWatchedRoots}
            title="Synchroniser un dossier local ou NAS en conservant toute sa structure bidirectionnelle"
          >
            <Icon name="folder-sync" size={16} />
            <span>Synchroniser un dossier</span>
          </button>
        </div>
      </header>

      {/* ==================== RIBBON (60px) ==================== */}
      {showRibbon && (
      <div className="ribbon">
        <div className="ribbon-group">
          <div className="ribbon-actions">
            <button
              type="button"
              className="rib-btn primary"
              onClick={handleAddWatchedRoots}
              title="Synchroniser un dossier local ou NAS en conservant toute sa structure bidirectionnelle"
            >
              <Icon name="folder-sync" size={15} />
              <span>Synchroniser dossier</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              onClick={() => setNasModalOpen(true)}
              title="Connecter un partage NAS UNC et partager la bibliothèque entre plusieurs ordinateurs"
            >
              <Icon name="server" size={15} />
              <span>Partage NAS / Multi-postes</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={overview.folders.length === 0}
              onClick={() => openNewSubfolderDialog(null)}
              title="Créer un sous-dossier sur le disque / NAS"
            >
              <Icon name="folder-plus" size={15} />
              <span>Sous-dossier</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={!currentFolderInfo}
              onClick={() =>
                currentFolderInfo && handleImportIntoFolder(currentFolderInfo.node.id, true)
              }
              title="Copier une arborescence de dossiers externes dans le dossier ouvert"
            >
              <Icon name="upload" size={15} />
              <span>Importer ici</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              onClick={handleRescan}
              title="Réindexer immédiatement les dossiers synchronisés (16 flux parallèles)"
            >
              <Icon name="refresh" size={15} />
              <span>Actualiser</span>
            </button>
            <button
              type="button"
              className={`rib-btn ${navView === 'folder_audit' ? 'primary' : ''}`}
              disabled={overview.folders.length === 0}
              onClick={() => openFolderAuditView()}
              title="Filtrer et supprimer facilement les dossiers vides (0 fichier ou 0 STL/3MF) et repérer les archives .zip/.rar"
            >
              <Icon name="filter" size={14} />
              <span>
                Dossiers vides
                {overview.empty_folders_strict_count > 0
                  ? ` (${overview.empty_folders_strict_count})`
                  : overview.empty_folders_no_model_count > 0
                  ? ` (${overview.empty_folders_no_model_count})`
                  : ''}
              </span>
            </button>
          </div>
          <div className="ribbon-label">Dossiers & Partage NAS</div>
        </div>

        <div className="ribbon-group">
          <div className="ribbon-actions">
            <button
              type="button"
              className="rib-btn"
              disabled={!primaryItem}
              onClick={() => {
                const el = document.getElementById(
                  'inspector-rename-input'
                ) as HTMLInputElement | null;
                el?.focus();
                el?.select();
              }}
              title="Renommer le fichier et son affiche sur le disque / NAS (F2)"
            >
              <Icon name="edit" size={15} />
              <span>Renommer</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={selectedIds.size === 0 || folderIndex.list.length === 0}
              onClick={() => setMoveModalItemIds(selectedArray)}
              title="Déplacer physiquement les modèles sélectionnés vers un autre dossier"
            >
              <Icon name="move" size={15} />
              <span>Déplacer vers...</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={selectedIds.size === 0}
              onClick={() =>
                handleToggleFavorite(selectedArray, primaryItem ? !primaryItem.favorite : true)
              }
            >
              <Icon name="star" size={15} filled={Boolean(primaryItem?.favorite)} />
              <span>Favori</span>
            </button>
            <button
              type="button"
              className="rib-btn danger"
              disabled={selectedIds.size === 0}
              onClick={() => handleDeleteItems(selectedArray)}
              title="Supprimer (Suppr)"
            >
              <Icon name="trash" size={15} />
              <span>Supprimer</span>
            </button>
          </div>
          <div className="ribbon-label">Sélection</div>
        </div>

        <div className="ribbon-group">
          <div className="ribbon-actions">
            <button
              type="button"
              className="rib-btn"
              disabled={!primaryItem}
              onClick={() => primaryItem && setQuickLookItemId(primaryItem.id)}
              title="Ouvrir la visionneuse 3D / 2D / PDF plein cadre (Barre Espace)"
            >
              <Icon
                name={primaryItem && itemFamily(primaryItem) !== '3d' ? 'eye' : 'cube'}
                size={15}
              />
              <span>Aperçu</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={!primaryItem || itemFamily(primaryItem) === 'image'}
              onClick={() => primaryItem && handlePickPoster(primaryItem.id)}
              title="Associer une image d'affiche PNG/JPG enregistrée à côté du fichier sur le NAS"
            >
              <Icon name="image" size={15} />
              <span>Choisir affiche</span>
            </button>
          </div>
          <div className="ribbon-label">Affiches & Aperçu</div>
        </div>

        <div className="ribbon-group">
          <div className="ribbon-actions">
            <button
              type="button"
              className="rib-btn"
              disabled={!primaryItem && selectedIds.size === 0}
              onClick={(e) => triggerOpenAppMenu(e, getTargetModelPaths(primaryItem))}
              title="Ouvrir la sélection avec une application configurée (3D Builder, Slicer, Blender...)"
            >
              <Icon name="external" size={13} />
              <span>Ouvrir...</span>
              <span className="open-btn-caret">
                <Icon name="chevron-down" size={12} />
              </span>
            </button>
            <button
              type="button"
              className="rib-btn"
              onClick={openConfigModal}
              title="Configurer la liste des applications proposées dans « Ouvrir... »"
            >
              <Icon name="settings" size={14} />
              <span>Configuration</span>
            </button>
            <button
              type="button"
              className="rib-btn"
              disabled={!primaryItem && !currentFolderInfo}
              onClick={() => {
                if (primaryItem) {
                  invoke('reveal_in_explorer', { path: primaryItem.path });
                } else if (currentFolderInfo) {
                  invoke('reveal_folder_in_explorer', { folderId: currentFolderInfo.node.id });
                }
              }}
              title="Afficher directement dans l'Explorateur Windows"
            >
              <Icon name="explorer" size={15} />
              <span>Explorateur</span>
            </button>
          </div>
          <div className="ribbon-label">Applications & Explorateur</div>
        </div>
      </div>
      )}

      {/* ==================== BANDEAU D'ÉTAT DISCRET (charte TN v2, 34 px) ==================== */}
      <div className={`status-banner ${contrast.banner ? 'custom' : ''}`}>
        <div className="banner-meta">
          {navView === 'folder' && currentFolderInfo
            ? currentFolderInfo.node.name
            : navView === 'favorites'
            ? 'Favoris partagés'
            : navView === 'untagged'
            ? 'Sans étiquette'
            : navView === 'folder_audit'
            ? 'Nettoyage des dossiers'
            : navView === 'all'
            ? 'Tous les modèles'
            : 'Dossiers racines'}
          {' · '}
          {(() => {
            const n =
              navView === 'folder' && currentFolderInfo && !debouncedSearch.trim()
                ? currentFolderInfo.node.recursive_count
                : totalMatching;
            return `${n.toLocaleString('fr-FR')} fichier${n > 1 ? 's' : ''}`;
          })()}
          {selectedIds.size > 0 ? ` · ${selectedIds.size} sélectionné${selectedIds.size > 1 ? 's' : ''}` : ''}
        </div>
        <div className="banner-center">
          <span
            className={`banner-dot ${
              overview.scan_progress.active || overview.batch_poster_progress.active ? 'busy' : ''
            }`}
          />
          <span className="banner-msg">
            {overview.scan_progress.active
              ? `${overview.scan_progress.phase || 'Indexation parallèle NAS'} — ${overview.scan_progress.scanned_dirs.toLocaleString('fr-FR')} dossiers · ${overview.scan_progress.found_models.toLocaleString('fr-FR')} modèles`
              : overview.batch_poster_progress.active
              ? `Pré-génération des affiches : ${overview.batch_poster_progress.done.toLocaleString('fr-FR')} / ${overview.batch_poster_progress.total.toLocaleString('fr-FR')}`
              : statusMsg}
          </span>
          {(overview.scan_progress.active || overview.batch_poster_progress.active) && (
            <span className="banner-progress">
              <span
                className={`banner-progress-fill ${
                  overview.batch_poster_progress.active && overview.batch_poster_progress.total > 0
                    ? ''
                    : 'indeterminate'
                }`}
                style={
                  overview.batch_poster_progress.active && overview.batch_poster_progress.total > 0
                    ? {
                        width: `${Math.min(
                          100,
                          (overview.batch_poster_progress.done /
                            overview.batch_poster_progress.total) *
                            100
                        )}%`,
                      }
                    : undefined
                }
              />
            </span>
          )}
        </div>
        <div className="banner-actions">
          <button
            type="button"
            className="banner-btn"
            disabled={!currentFolderInfo}
            onClick={() =>
              currentFolderInfo && handleImportIntoFolder(currentFolderInfo.node.id, true)
            }
            title="Copier une arborescence de dossiers externes dans le dossier ouvert"
          >
            <Icon name="upload" size={14} />
            <span>Importer ici</span>
          </button>
          <button
            type="button"
            className="banner-btn"
            disabled={!primaryItem && !currentFolderInfo}
            onClick={() => {
              if (primaryItem) {
                invoke('reveal_in_explorer', { path: primaryItem.path });
              } else if (currentFolderInfo) {
                invoke('reveal_folder_in_explorer', { folderId: currentFolderInfo.node.id });
              }
            }}
            title="Afficher dans l'Explorateur Windows"
          >
            <Icon name="explorer" size={14} />
            <span>Explorateur</span>
          </button>
        </div>
      </div>

      {/* ==================== 3-PANE EAGLE WORKSPACE ==================== */}
      <div className="workspace">
        {/* ---------- LEFT DOCK: SMART VIEWS, BIDIRECTIONAL FOLDER TREE & TAGS ---------- */}
        <aside className="left-dock">
          <div className="dock-scroll">
            <div className="dock-section-header">
              <span>Bibliothèque partagée</span>
            </div>

            {overview.folders.length > 1 && (
              <div
                className={`nav-row ${navView === 'roots' ? 'active' : ''}`}
                onClick={() => {
                  setNavView('roots');
                  setSelectedFolderId(null);
                  setActiveTag(null);
                }}
              >
                <Icon name="folder" size={14} />
                <span className="nav-row-label">Dossiers racines</span>
                <span className="nav-row-count">{overview.folders.length}</span>
              </div>
            )}

            <div
              className={`nav-row ${
                navView === 'all' && !activeTag && fileFilter === 'all' ? 'active' : ''
              }`}
              onClick={() => {
                setNavView('all');
                setActiveTag(null);
                setFileFilter('all');
              }}
            >
              <Icon name="grid" size={14} />
              <span className="nav-row-label">Tous les modèles</span>
              <span className="nav-row-count">{overview.total_items.toLocaleString('fr-FR')}</span>
            </div>

            <div
              className={`nav-row ${navView === 'favorites' ? 'active' : ''}`}
              onClick={() => {
                setNavView('favorites');
                setFileFilter('all');
              }}
            >
              <Icon name="star" size={14} />
              <span className="nav-row-label">Favoris partagés</span>
              <span className="nav-row-count">{overview.fav_count.toLocaleString('fr-FR')}</span>
            </div>

            <div
              className={`nav-row ${navView === 'untagged' ? 'active' : ''}`}
              onClick={() => {
                setNavView('untagged');
                setFileFilter('all');
              }}
            >
              <Icon name="tag" size={14} />
              <span className="nav-row-label">Sans étiquette</span>
              <span className="nav-row-count">
                {overview.untagged_count.toLocaleString('fr-FR')}
              </span>
            </div>

            {/* ---------- SMART CLEANUP & FILE FILTERS SECTION ---------- */}
            <div className="dock-section-header" style={{ marginTop: 8 }}>
              <span>Filtres & Nettoyage</span>
              {hasAnyActiveFilter && (
                <button
                  type="button"
                  className="dock-mini-btn"
                  onClick={resetAllFilters}
                  title="Réinitialiser tous les filtres actifs"
                >
                  <Icon name="x" size={12} />
                </button>
              )}
            </div>

            <div
              className={`nav-row ${
                navView === 'folder_audit' &&
                (auditTab === 'empty_strict' || auditTab === 'no_models')
                  ? 'active'
                  : ''
              }`}
              onClick={() =>
                openFolderAuditView(
                  overview.empty_folders_strict_count > 0 ? 'empty_strict' : 'no_models'
                )
              }
              title="Afficher tous les dossiers vides (0 fichier) ou sans STL/3MF pour les supprimer en 1 clic"
            >
              <Icon name="trash" size={14} />
              <span className="nav-row-label">Dossiers vides</span>
              <span
                className={`nav-row-count ${
                  overview.empty_folders_strict_count > 0 ? 'warn' : ''
                }`}
              >
                {(overview.empty_folders_strict_count > 0
                  ? overview.empty_folders_strict_count
                  : overview.empty_folders_no_model_count
                ).toLocaleString('fr-FR')}
              </span>
            </div>

            {overview.archive_folders_count > 0 && (
              <div
                className={`nav-row ${
                  navView === 'folder_audit' && auditTab === 'archives' ? 'active' : ''
                }`}
                onClick={() => openFolderAuditView('archives')}
                title="Dossiers contenant des archives compressées (.zip, .rar, .7z) non extraites"
              >
                <Icon name="archive" size={14} />
                <span className="nav-row-label">Archives (.zip / .rar)</span>
                <span className="nav-row-count accent">
                  {overview.archive_folders_count.toLocaleString('fr-FR')}
                </span>
              </div>
            )}

            <div
              className={`nav-row ${
                navView === 'all' && fileFilter === 'duplicates' ? 'active' : ''
              }`}
              onClick={() => {
                setNavView('all');
                setActiveTag(null);
                setFileFilter('duplicates');
              }}
              title="Modèles ayant la même taille exacte et un nom identique ou suffixé (1)"
            >
              <Icon name="copy" size={14} />
              <span className="nav-row-label">Doublons potentiels</span>
              <span
                className={`nav-row-count ${
                  overview.duplicate_items_count > 0 ? 'accent' : ''
                }`}
              >
                {overview.duplicate_items_count.toLocaleString('fr-FR')}
              </span>
            </div>

            <div
              className={`nav-row ${
                navView === 'all' && fileFilter === 'no_poster' ? 'active' : ''
              }`}
              onClick={() => {
                setNavView('all');
                setActiveTag(null);
                setFileFilter('no_poster');
              }}
              title="Modèles utilisant uniquement le rendu 3D automatique (aucune image .png/.jpg ni vignette 3MF)"
            >
              <Icon name="image" size={14} />
              <span className="nav-row-label">Sans affiche image</span>
              <span className="nav-row-count">
                {overview.no_poster_items_count.toLocaleString('fr-FR')}
              </span>
            </div>

            <div
              className={`nav-row ${
                navView === 'all' && fileFilter === 'size_huge' ? 'active' : ''
              }`}
              onClick={() => {
                setNavView('all');
                setActiveTag(null);
                setFileFilter('size_huge');
                setSortBy('size');
                setSortAsc(false);
              }}
              title="Fichiers STL / 3MF très lourds (> 50 Mo)"
            >
              <Icon name="layers" size={14} />
              <span className="nav-row-label">Volumineux (&gt; 50 Mo)</span>
              <span className="nav-row-count">
                {overview.huge_items_count.toLocaleString('fr-FR')}
              </span>
            </div>

            {overview.corrupted_items_count > 0 && (
              <div
                className={`nav-row ${
                  navView === 'all' && fileFilter === 'corrupted_tiny' ? 'active' : ''
                }`}
                onClick={() => {
                  setNavView('all');
                  setActiveTag(null);
                  setFileFilter('corrupted_tiny');
                }}
                title="Fichiers de 0 octet ou tronqués (< 84 octets)"
              >
                <Icon name="alert" size={14} color="var(--danger)" />
                <span className="nav-row-label">Fichiers 0 o / corrompus</span>
                <span className="nav-row-count warn">
                  {overview.corrupted_items_count.toLocaleString('fr-FR')}
                </span>
              </div>
            )}

            <div className="dock-section-header" style={{ marginTop: 8 }}>
              <span>Dossiers & NAS</span>
              <div style={{ display: 'flex', gap: 2 }}>
                <button
                  type="button"
                  className="dock-mini-btn"
                  onClick={() => setNasModalOpen(true)}
                  title="Connecter un partage NAS / Multi-postes"
                >
                  <Icon name="server" size={13} />
                </button>
                <button
                  type="button"
                  className="dock-mini-btn"
                  onClick={handleAddWatchedRoots}
                  title="Ajouter un dossier racine synchronisé"
                >
                  <Icon name="folder-plus" size={14} />
                </button>
              </div>
            </div>

            {overview.folders.length === 0 ? (
              <div className="empty-roots-box">
                Glissez un dossier local ou un partage NAS depuis l’Explorateur Windows, ou cliquez
                sur <strong>Partage NAS / Multi-postes</strong>.
              </div>
            ) : (
              renderFolderTree(overview.folders)
            )}

            {overview.all_tags.length > 0 && (
              <>
                <div className="dock-section-header" style={{ marginTop: 10 }}>
                  <span>Étiquettes partagées</span>
                  {activeTag && (
                    <button
                      type="button"
                      className="dock-mini-btn"
                      onClick={() => setActiveTag(null)}
                      title="Réinitialiser le filtre d'étiquette"
                    >
                      <Icon name="x" size={12} />
                    </button>
                  )}
                </div>
                <div className="tag-cloud">
                  {overview.all_tags.map((t) => (
                    <button
                      key={t}
                      type="button"
                      className={`tag-filter-pill ${activeTag === t ? 'active' : ''}`}
                      onClick={() => setActiveTag((cur) => (cur === t ? null : t))}
                    >
                      <Icon name="tag" size={11} />
                      <span>{t}</span>
                    </button>
                  ))}
                </div>
              </>
            )}
          </div>
        </aside>

        {/* ---------- CENTER STAGE: BREADCRUMBS, NAS BANNER, SUBFOLDERS & VIRTUALIZED POSTER GRID ---------- */}
        <main className="viewport-stage">
          <div className="canvas-toolbar">
            <div className="search-box">
              <span className="search-icon">
                <Icon name="search" size={16} />
              </span>
              <input
                ref={searchInputRef}
                type="text"
                className="search-input"
                placeholder="Rechercher (Ctrl+F) — 3D, SVG, DXF, CDR, LightBurn, G-Code, PDF, images…"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
              {searchQuery && (
                <button
                  type="button"
                  className="search-clear"
                  onClick={() => setSearchQuery('')}
                  title="Effacer la recherche"
                >
                  <Icon name="x" size={14} />
                </button>
              )}
            </div>

            <select
              className="select-lg"
              value={`${sortBy}:${sortAsc ? 'asc' : 'desc'}`}
              onChange={(e) => {
                const [sb, dir] = e.target.value.split(':');
                setSortBy(sb as SortBy);
                setSortAsc(dir === 'asc');
              }}
              title="Ordre de tri"
            >
              <option value="name:asc">Nom (A → Z)</option>
              <option value="name:desc">Nom (Z → A)</option>
              <option value="date:desc">Récents d’abord</option>
              <option value="size:desc">Taille (décroissant)</option>
              <option value="volume:desc">Volume 3D (décroissant)</option>
            </select>

          </div>

          <div className="stage-header">
            <div className="breadcrumbs">
              <button
                type="button"
                className={`crumb-btn ${navView !== 'folder' ? 'current' : ''}`}
                onClick={() => {
                  if (overview.folders.length === 1) {
                    setNavView('folder');
                    setSelectedFolderId(overview.folders[0].id);
                  } else if (overview.folders.length > 1) {
                    setNavView('roots');
                    setSelectedFolderId(null);
                  } else {
                    setNavView('all');
                  }
                }}
              >
                {navView === 'folder_audit'
                  ? 'Audit & Nettoyage des dossiers'
                  : navView === 'favorites'
                  ? 'Favoris partagés'
                  : navView === 'untagged'
                  ? 'Sans étiquette'
                  : navView === 'all'
                  ? 'Tous les modèles'
                  : 'Dossiers'}
              </button>

              {navView === 'folder' &&
                currentFolderInfo &&
                [...currentFolderInfo.ancestors, currentFolderInfo.node].map((fn, i, arr) => {
                  const isLast = i === arr.length - 1;
                  const isDropHover =
                    (internalDrag?.active && internalDrag.hoverFolderId === fn.id) ||
                    (extDragTarget?.kind === 'folder' && extDragTarget.id === fn.id);
                  return (
                    <React.Fragment key={fn.id}>
                      <span className="crumb-sep">/</span>
                      <button
                        type="button"
                        data-drop-folder-id={fn.id}
                        className={`crumb-btn ${isLast ? 'current' : ''} ${
                          isDropHover ? 'drop-target' : ''
                        }`}
                        onClick={() => {
                          setNavView('folder');
                          setSelectedFolderId(fn.id);
                        }}
                      >
                        {fn.name}
                      </button>
                    </React.Fragment>
                  );
                })}
            </div>

            <div className="stage-header-tools">
              <div className="segmented" title="Afficher les affiches ou forcer le rendu géométrique 3D / tracé 2D">
                <button
                  type="button"
                  className={`seg-btn ${posterMode === 'auto' ? 'active' : ''}`}
                  onClick={() => setPosterMode('auto')}
                >
                  Affiches
                </button>
                <button
                  type="button"
                  className={`seg-btn ${posterMode === '3d' ? 'active' : ''}`}
                  onClick={() => setPosterMode('3d')}
                >
                  Tracé / 3D
                </button>
              </div>

              <div className="zoom-control" title={`Taille des vignettes : ${cardSize} px`}>
                <Icon name="grid" size={16} />
                <input
                  type="range"
                  className="zoom-slider"
                  min={128}
                  max={280}
                  step={4}
                  value={cardSize}
                  onChange={(e) => setCardSize(Number(e.target.value))}
                />
              </div>
              {navView === 'folder' && currentFolderInfo && (
                <button
                  type="button"
                  className="btn-sm"
                  onClick={() => openNewSubfolderDialog(currentFolderInfo.node)}
                >
                  <Icon name="folder-plus" size={13} />
                  <span>Sous-dossier</span>
                </button>
              )}
              {showRibbon && overview.folders.length > 0 && navView !== 'folder_audit' && (
                <button
                  type="button"
                  className="btn-sm"
                  onClick={() => openFolderAuditView()}
                  title="Ouvrir l'outil global de nettoyage des dossiers vides"
                >
                  <Icon name="trash" size={12} />
                  <span>
                    Nettoyer dossiers vides
                    {overview.empty_folders_strict_count > 0
                      ? ` (${overview.empty_folders_strict_count})`
                      : overview.empty_folders_no_model_count > 0
                      ? ` (${overview.empty_folders_no_model_count})`
                      : ''}
                  </span>
                </button>
              )}
            </div>
          </div>

          {/* Compact File & Folder Filter Bar */}
          {overview.folders.length > 0 && navView !== 'folder_audit' && (
            <div className="filter-bar">
              <div className="filter-bar-left">
                <span className="filter-label">
                  <Icon name="filter" size={12} />
                  <span>Filtres :</span>
                </span>

                <select
                  className={`format-ext-select ${extFilter !== 'all' ? 'active' : ''}`}
                  value={extFilter}
                  onChange={(e) => setExtFilter(e.target.value)}
                  title="Filtrer par famille ou extension (3D, SVG, DXF, CDR, LightBurn, G-Code, PDF, Images)"
                >
                  <option value="all">Format : Tous</option>
                  <optgroup label="Familles">
                    <option value="family:3d">Modèles 3D (STL, 3MF)</option>
                    <option value="family:vector">Vecteurs 2D (SVG, DXF, CDR, AI, EPS)</option>
                    <option value="family:cnc">Laser &amp; CNC (LightBurn, xTool, G-Code)</option>
                    <option value="family:doc">Documents PDF (.pdf)</option>
                    <option value="family:image">Images Gravure (PNG, JPG, WebP, BMP)</option>
                  </optgroup>
                  <optgroup label="Impression 3D">
                    <option value="stl">STL (.stl)</option>
                    <option value="3mf">3MF (.3mf)</option>
                  </optgroup>
                  <optgroup label="Vecteurs &amp; Découpe 2D">
                    <option value="svg">SVG (.svg)</option>
                    <option value="dxf">DXF / DXG (.dxf, .dxg)</option>
                    <option value="cdr">CorelDRAW (.cdr)</option>
                    <option value="ai">Adobe Illustrator (.ai)</option>
                    <option value="eps">PostScript (.eps)</option>
                  </optgroup>
                  <optgroup label="Laser &amp; Parcours CNC">
                    <option value="lbrn2">LightBurn (.lbrn2, .lbrn)</option>
                    <option value="xcs">xTool Creative Space (.xcs)</option>
                    <option value="gcode">G-Code CNC (.gcode, .nc, .tap, .cnc)</option>
                  </optgroup>
                  <optgroup label="Documents &amp; Images">
                    <option value="pdf">PDF (.pdf)</option>
                    <option value="png">PNG (.png)</option>
                    <option value="jpg">JPG / JPEG (.jpg)</option>
                    <option value="webp">WebP (.webp)</option>
                    <option value="bmp">Bitmap (.bmp)</option>
                  </optgroup>
                </select>

                <select
                  className={`filter-select ${fileFilter !== 'all' ? 'active' : ''}`}
                  value={fileFilter}
                  onChange={(e) => setFileFilter(e.target.value as FileFilter)}
                  title="Filtrer les fichiers affichés"
                >
                  <option value="all">Fichiers : Tous</option>
                  <option value="no_poster">Sans affiche image dédiée</option>
                  <option value="has_poster">Avec affiche image (.jpg / .png / 3MF)</option>
                  <option value="duplicates">Doublons potentiels (même taille &amp; nom)</option>
                  <option value="corrupted_tiny">Fichiers vides / corrompus (0 o)</option>
                  <option value="size_huge">Volumineux (&gt; 50 Mo)</option>
                  <option value="size_large">10 – 50 Mo</option>
                  <option value="size_medium">1 – 10 Mo</option>
                  <option value="size_small">Légers (&lt; 1 Mo)</option>
                  <option value="recent_7d">Récents (&lt; 7 jours)</option>
                  <option value="recent_30d">Récents (&lt; 30 jours)</option>
                  <option value="with_notes">Avec notes d’atelier</option>
                  <option value="tagged">Avec étiquettes</option>
                </select>

                {(navView === 'folder' || navView === 'roots') && rawCurrentSubfolders.length > 0 && (
                  <select
                    className={`filter-select ${subfolderFilter !== 'all' ? 'active' : ''}`}
                    value={subfolderFilter}
                    onChange={(e) => setSubfolderFilter(e.target.value as SubfolderFilter)}
                    title="Filtrer les sous-dossiers affichés dans ce dossier"
                  >
                    <option value="all">
                      Dossiers : Tous ({rawCurrentSubfolders.length})
                    </option>
                    <option value="empty_strict">
                      Dossiers vides — 0 fichier ({emptySubfoldersInCurrentCount})
                    </option>
                    <option value="no_models">
                      Sans fichier 3D/Laser/CNC ({noModelSubfoldersInCurrentCount})
                    </option>
                    <option value="with_archives">Avec archives (.zip / .rar / .7z)</option>
                    <option value="no_poster">Dossiers sans affiche image</option>
                    <option value="has_poster">Dossiers avec affiche image</option>
                  </select>
                )}

                {navView === 'folder' && emptySubfoldersInCurrentCount > 0 && (
                  <button
                    type="button"
                    className={`filter-pill ${
                      subfolderFilter === 'empty_strict' ? 'active' : ''
                    }`}
                    onClick={() =>
                      setSubfolderFilter((cur) =>
                        cur === 'empty_strict' ? 'all' : 'empty_strict'
                      )
                    }
                    title="Afficher uniquement les sous-dossiers ne contenant aucun fichier"
                  >
                    <Icon name="folder" size={12} />
                    <span>Sous-dossiers vides ({emptySubfoldersInCurrentCount})</span>
                  </button>
                )}

                {(showRibbon || fileFilter === 'duplicates') && (
                <button
                  type="button"
                  className={`filter-pill ${fileFilter === 'duplicates' ? 'active' : ''}`}
                  onClick={() =>
                    setFileFilter((cur) => (cur === 'duplicates' ? 'all' : 'duplicates'))
                  }
                  title="Filtrer les fichiers en doublon potentiel"
                >
                  <Icon name="copy" size={11} />
                  <span>Doublons</span>
                </button>
                )}

                {(showRibbon || fileFilter === 'no_poster') && (
                <button
                  type="button"
                  className={`filter-pill ${fileFilter === 'no_poster' ? 'active' : ''}`}
                  onClick={() =>
                    setFileFilter((cur) => (cur === 'no_poster' ? 'all' : 'no_poster'))
                  }
                  title="Filtrer les modèles sans image d'affiche"
                >
                  <Icon name="image" size={11} />
                  <span>Sans affiche</span>
                </button>
                )}

                {navView === 'folder' &&
                  currentFolderInfo &&
                  currentFolderInfo.node.children.length > 0 &&
                  (fileFilter !== 'all' || extFilter !== 'all' || activeTag !== null) && (
                    <button
                      type="button"
                      className={`filter-pill ${includeSubfoldersOverride ? 'active' : ''}`}
                      onClick={() => setIncludeSubfoldersOverride((v) => !v)}
                      title="Étendre ce filtre aux modèles contenus dans les sous-dossiers de ce dossier"
                    >
                      <Icon name="layers" size={11} />
                      <span>Inclure sous-dossiers</span>
                    </button>
                  )}
              </div>

              <div className="filter-bar-right">
                {(subfolderFilter === 'empty_strict' || subfolderFilter === 'no_models') &&
                  deletableVisibleSubfolders.length > 0 && (
                    <button
                      type="button"
                      className="filter-pill danger"
                      onClick={() =>
                        handleBatchDeleteFolders(deletableVisibleSubfolders.map((f) => f.id))
                      }
                      title="Supprimer tous les sous-dossiers filtrés ci-dessous"
                    >
                      <Icon name="trash" size={12} />
                      <span>
                        Supprimer ces {deletableVisibleSubfolders.length} sous-dossier
                        {deletableVisibleSubfolders.length > 1 ? 's' : ''}
                      </span>
                    </button>
                  )}

                {hasAnyActiveFilter && (
                  <button
                    type="button"
                    className="filter-pill"
                    onClick={resetAllFilters}
                    title="Effacer tous les filtres actifs"
                  >
                    <Icon name="x" size={11} />
                    <span>Réinitialiser</span>
                  </button>
                )}
              </div>
            </div>
          )}

          {showRibbon && overview.scan_progress.active && (
            <div className="scan-banner">
              <div className="scan-banner-left">
                <span className="scan-spinner" />
                <span>{overview.scan_progress.phase || 'Indexation parallèle NAS...'}</span>
              </div>
              <span>
                {overview.scan_progress.scanned_dirs.toLocaleString('fr-FR')} dossiers ·{' '}
                {overview.scan_progress.found_models.toLocaleString('fr-FR')} modèles trouvés
              </span>
            </div>
          )}

          <div
            ref={gridScrollRef}
            className={`grid-scroll ${
              selectedIds.size > 1 || (!showRibbon && selectedIds.size === 1) ? 'has-selection-bar' : ''
            }`}
            onScroll={(e) => {
              const target = e.currentTarget;
              setGridViewport((prev) => ({ ...prev, scrollTop: target.scrollTop }));
            }}
            onClick={(e) => {
              if (e.target === e.currentTarget) {
                setSelectedIds(new Set());
                setPrimaryId(null);
              }
            }}
          >
            {navView === 'folder_audit' ? (
              <div className="audit-container">
                <div className="audit-toolbar">
                  <div className="audit-tabs">
                    <button
                      type="button"
                      className={`audit-tab ${auditTab === 'empty_strict' ? 'active' : ''}`}
                      onClick={() => {
                        setAuditTab('empty_strict');
                        setAuditSelectedIds(new Set());
                      }}
                    >
                      <Icon name="trash" size={13} />
                      <span>Dossiers vides — 0 fichier</span>
                      <span className="audit-tab-count">
                        {overview.empty_folders_strict_count.toLocaleString('fr-FR')}
                      </span>
                    </button>

                    <button
                      type="button"
                      className={`audit-tab ${auditTab === 'no_models' ? 'active' : ''}`}
                      onClick={() => {
                        setAuditTab('no_models');
                        setAuditSelectedIds(new Set());
                      }}
                    >
                      <Icon name="folder" size={13} />
                      <span>Sans modèle 3D (0 STL / 3MF)</span>
                      <span className="audit-tab-count">
                        {overview.empty_folders_no_model_count.toLocaleString('fr-FR')}
                      </span>
                    </button>

                    <button
                      type="button"
                      className={`audit-tab ${auditTab === 'archives' ? 'active' : ''}`}
                      onClick={() => {
                        setAuditTab('archives');
                        setAuditSelectedIds(new Set());
                      }}
                    >
                      <Icon name="archive" size={13} />
                      <span>Avec archives (.zip / .rar / .7z)</span>
                      <span className="audit-tab-count">
                        {overview.archive_folders_count.toLocaleString('fr-FR')}
                      </span>
                    </button>

                    <button
                      type="button"
                      className={`audit-tab ${auditTab === 'no_poster' ? 'active' : ''}`}
                      onClick={() => {
                        setAuditTab('no_poster');
                        setAuditSelectedIds(new Set());
                      }}
                    >
                      <Icon name="image" size={13} />
                      <span>Dossiers sans affiche image</span>
                      <span className="audit-tab-count">
                        {overview.no_poster_folders_count.toLocaleString('fr-FR')}
                      </span>
                    </button>
                  </div>

                  {(auditTab === 'empty_strict' || auditTab === 'no_models') && (
                    <label className="audit-check-toggle">
                      <input
                        type="checkbox"
                        checked={auditCollapseNested}
                        onChange={(e) => setAuditCollapseNested(e.target.checked)}
                      />
                      <span>Masquer les sous-dossiers déjà inclus dans un parent vide</span>
                    </label>
                  )}
                </div>

                {auditFolders.length > 0 && (
                  <div className="audit-actions-bar">
                    <div className="btn-row">
                      <button
                        type="button"
                        className="btn-sm"
                        onClick={() => {
                          if (auditSelectedIds.size === auditFolders.length) {
                            setAuditSelectedIds(new Set());
                          } else {
                            setAuditSelectedIds(new Set(auditFolders.map((f) => f.node.id)));
                          }
                        }}
                      >
                        <Icon name="check-square" size={13} />
                        <span>
                          {auditSelectedIds.size === auditFolders.length
                            ? 'Tout décocher'
                            : `Tout cocher (${auditFolders.length.toLocaleString('fr-FR')})`}
                        </span>
                      </button>

                      {auditTab === 'no_models' && (
                        <button
                          type="button"
                          className="btn-sm"
                          onClick={() =>
                            setAuditSelectedIds(
                              new Set(
                                auditFolders
                                  .filter((f) => f.node.recursive_total_files === 0)
                                  .map((f) => f.node.id)
                              )
                            )
                          }
                          title="Ne sélectionner que les dossiers 100 % vides sans aucun fichier (ni image ni archive)"
                        >
                          <Icon name="filter" size={12} />
                          <span>Cocher uniquement 0 fichier</span>
                        </button>
                      )}
                    </div>

                    <div className="btn-row">
                      <span style={{ fontSize: 11.5, color: 'var(--muted)', fontWeight: 600 }}>
                        {auditFolders.length.toLocaleString('fr-FR')} dossier
                        {auditFolders.length > 1 ? 's' : ''} affiché
                        {auditFolders.length > 1 ? 's' : ''}
                      </span>

                      <button
                        type="button"
                        className="btn-sm danger"
                        disabled={auditSelectedIds.size === 0}
                        onClick={() => handleBatchDeleteFolders(Array.from(auditSelectedIds))}
                      >
                        <Icon name="trash" size={13} />
                        <span>
                          Supprimer la sélection ({auditSelectedIds.size.toLocaleString('fr-FR')})
                        </span>
                      </button>
                    </div>
                  </div>
                )}

                {auditFolders.length === 0 ? (
                  <div className="empty-stage">
                    <Icon name="check-square" size={32} color="var(--success)" />
                    <h2>
                      {auditTab === 'empty_strict'
                        ? 'Aucun dossier vide (0 fichier) détecté'
                        : auditTab === 'no_models'
                        ? 'Tous vos dossiers contiennent au moins un modèle STL ou 3MF'
                        : auditTab === 'archives'
                        ? 'Aucune archive .zip / .rar / .7z trouvée dans les dossiers'
                        : 'Tous vos dossiers de modèles disposent d’une affiche image'}
                    </h2>
                    <p>Votre arborescence synchronisée est propre pour ce critère.</p>
                  </div>
                ) : (
                  <div className="audit-list">
                    {auditFolders.slice(0, 500).map(({ node, ancestors }) => {
                      const checked = auditSelectedIds.has(node.id);
                      const crumbs = [...ancestors.map((a) => a.name), node.name].join(' / ');
                      const isStrictlyEmpty = node.recursive_total_files === 0;
                      const nonModelFiles = Math.max(
                        0,
                        node.recursive_total_files - node.recursive_count
                      );

                      let badgeClass = 'neutral';
                      let badgeText = `${node.direct_count} STL/3MF`;
                      if (isStrictlyEmpty) {
                        badgeClass = 'empty';
                        badgeText = 'VIDE · 0 fichier';
                      } else if (node.recursive_count === 0 && node.recursive_archives > 0) {
                        badgeClass = 'archive';
                        badgeText = `0 STL/3MF · ${node.recursive_archives} archive${
                          node.recursive_archives > 1 ? 's' : ''
                        } (.zip/.rar)`;
                      } else if (node.recursive_count === 0) {
                        badgeClass = 'nomodel';
                        badgeText = `0 STL/3MF · ${nonModelFiles} autre${
                          nonModelFiles > 1 ? 's' : ''
                        } fichier${nonModelFiles > 1 ? 's' : ''}`;
                      } else if (auditTab === 'archives') {
                        badgeClass = 'archive';
                        badgeText = `${node.direct_count} STL/3MF · ${node.archive_count} archive${
                          node.archive_count > 1 ? 's' : ''
                        }`;
                      } else if (auditTab === 'no_poster') {
                        badgeClass = 'neutral';
                        badgeText = `${node.direct_count} STL/3MF · 0 affiche`;
                      }

                      return (
                        <div
                          key={node.id}
                          className={`audit-row ${checked ? 'checked' : ''}`}
                        >
                          <div className="audit-row-left">
                            <input
                              type="checkbox"
                              className="app-cfg-check"
                              checked={checked}
                              onChange={(e) => {
                                const on = e.target.checked;
                                setAuditSelectedIds((prev) => {
                                  const next = new Set(prev);
                                  if (on) next.add(node.id);
                                  else next.delete(node.id);
                                  return next;
                                });
                              }}
                            />
                            <Icon
                              name="folder"
                              size={15}
                              color={
                                isStrictlyEmpty
                                  ? 'var(--danger)'
                                  : node.color || 'var(--accent)'
                              }
                            />
                            <div
                              className="audit-row-path"
                              onClick={() => {
                                setNavView('folder');
                                setSelectedFolderId(node.id);
                                setExpandedFolders((prev) => new Set(prev).add(node.id));
                              }}
                              title={`Ouvrir « ${crumbs} »`}
                            >
                              <span className="audit-row-name">{node.name}</span>
                              <span className="audit-row-crumbs">{crumbs}</span>
                            </div>
                          </div>

                          <div className="audit-row-right">
                            <span className={`audit-status-pill ${badgeClass}`}>
                              {badgeText}
                            </span>
                            <button
                              type="button"
                              className="btn-sm"
                              onClick={() => {
                                setNavView('folder');
                                setSelectedFolderId(node.id);
                                setExpandedFolders((prev) => new Set(prev).add(node.id));
                              }}
                              title="Ouvrir ce dossier dans TNSTL"
                            >
                              <span>Ouvrir</span>
                            </button>
                            <button
                              type="button"
                              className="btn-sm"
                              onClick={() =>
                                invoke('reveal_folder_in_explorer', { folderId: node.id })
                              }
                              title="Ouvrir dans l'Explorateur Windows"
                            >
                              <Icon name="explorer" size={13} />
                            </button>
                            <button
                              type="button"
                              className="btn-sm"
                              style={{ color: 'var(--danger)' }}
                              onClick={() => handleBatchDeleteFolders([node.id])}
                              title="Supprimer ce dossier"
                            >
                              <Icon name="trash" size={13} />
                              <span>Supprimer</span>
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            ) : (
              <>
                {/* Visual Subfolder Strip ("Dossiers avec affiche" OR compact list) */}
                {visibleSubfolders.length > 0 && (
                  <div
                    ref={subfolderBoxRef}
                    className="subfolder-section"
                    style={{ paddingLeft: 0, paddingRight: 0, paddingBottom: 14 }}
                  >
                    <div className="section-caption">
                      <span>
                        {navView === 'folder'
                          ? `Sous-dossiers (${visibleSubfolders.length})`
                          : `Partages & dossiers racines (${visibleSubfolders.length})`}
                      </span>
                      <div className="segmented" title="Mode d'affichage des sous-dossiers">
                        <button
                          type="button"
                          className={`seg-btn ${folderDisplayMode === 'posters' ? 'active' : ''}`}
                          onClick={() => setFolderDisplayMode('posters')}
                        >
                          Affiches
                        </button>
                        <button
                          type="button"
                          className={`seg-btn ${folderDisplayMode === 'compact' ? 'active' : ''}`}
                          onClick={() => setFolderDisplayMode('compact')}
                        >
                          Compact
                        </button>
                      </div>
                    </div>

                    {folderDisplayMode === 'posters' ? (
                      <div className="subfolder-poster-grid">
                        {visibleSubfolders.map((sf) => {
                          const { url: coverUrl, isOwnPoster } = resolveFolderPosterRef(
                            sf.poster_ref,
                            posterMode
                          );
                          const isDropHover =
                            (internalDrag?.active && internalDrag.hoverFolderId === sf.id) ||
                            (extDragTarget?.kind === 'folder' && extDragTarget.id === sf.id);
                          const isEmptyStrict = !sf.is_root && sf.recursive_total_files === 0;
                          const isNoModels = !sf.is_root && sf.recursive_count === 0;
                          return (
                            <div
                              key={sf.id}
                              data-drop-folder-id={sf.id}
                              className={`folder-poster-card ${isDropHover ? 'drop-target' : ''}`}
                              onClick={() => {
                                setNavView('folder');
                                setSelectedFolderId(sf.id);
                                setExpandedFolders((prev) => new Set(prev).add(sf.id));
                              }}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                setCtxMenu({
                                  kind: 'folder',
                                  folder: sf,
                                  x: e.clientX,
                                  y: e.clientY,
                                });
                              }}
                              onPointerDown={(e) => startFolderDrag(e, sf)}
                              title={sf.name}
                            >
                              <div className="folder-poster-frame">
                                {coverUrl ? (
                                  <img
                                    src={coverUrl}
                                    alt={sf.name}
                                    draggable={false}
                                    loading="lazy"
                                    decoding="async"
                                  />
                                ) : (
                                  <Icon
                                    name={sf.is_root ? 'server' : 'folder'}
                                    size={32}
                                    color={
                                      isEmptyStrict
                                        ? 'var(--danger)'
                                        : sf.color || 'var(--accent)'
                                    }
                                    filled={Boolean(sf.color) && !sf.is_root}
                                  />
                                )}
                                <span className="folder-badge-overlay">
                                  <Icon
                                    name={sf.is_root ? 'server' : 'folder'}
                                    size={11}
                                    color={sf.color || '#ffffff'}
                                  />
                                  <span>{isOwnPoster ? 'AFFICHE' : 'DOSSIER'}</span>
                                </span>
                                {isEmptyStrict ? (
                                  <span className="folder-empty-badge">VIDE</span>
                                ) : isNoModels ? (
                                  <span
                                    className="folder-empty-badge"
                                    style={{ background: '#c24e00' }}
                                  >
                                    {sf.recursive_archives > 0 ? 'ARCHIVE' : '0 STL'}
                                  </span>
                                ) : null}
                                <span className="folder-count-overlay">
                                  {sf.recursive_count.toLocaleString('fr-FR')}
                                </span>
                              </div>
                              <div className="card-body">
                                <div
                                  style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'space-between',
                                    gap: 6,
                                  }}
                                >
                                  <div className="card-title">{sf.name}</div>
                                  {isNoModels && (
                                    <button
                                      type="button"
                                      className="folder-quick-del-btn"
                                      title={`Supprimer le sous-dossier « ${sf.name} »`}
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        handleBatchDeleteFolders([sf.id]);
                                      }}
                                    >
                                      <Icon name="trash" size={12} />
                                    </button>
                                  )}
                                </div>
                                <div className="card-sub">
                                  {isEmptyStrict
                                    ? 'Aucun fichier (0 élément)'
                                    : isNoModels && sf.recursive_archives > 0
                                    ? `0 STL/3MF · ${sf.recursive_archives} archive${
                                        sf.recursive_archives > 1 ? 's' : ''
                                      } (.zip)`
                                    : isNoModels
                                    ? `0 STL/3MF · ${sf.recursive_total_files} autre${
                                        sf.recursive_total_files > 1 ? 's' : ''
                                      } fichier${sf.recursive_total_files > 1 ? 's' : ''}`
                                    : sf.children.length > 0 && sf.direct_count === 0
                                    ? `${sf.children.length} sous-dossier${
                                        sf.children.length > 1 ? 's' : ''
                                      } · ${sf.recursive_count.toLocaleString('fr-FR')} modèles`
                                    : sf.children.length > 0
                                    ? `${sf.direct_count.toLocaleString('fr-FR')} direct${
                                        sf.direct_count > 1 ? 's' : ''
                                      } · ${sf.children.length} dossier${
                                        sf.children.length > 1 ? 's' : ''
                                      }`
                                    : `${sf.direct_count.toLocaleString('fr-FR')} modèle${
                                        sf.direct_count > 1 ? 's' : ''
                                      }`}
                                </div>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    ) : (
                      <div className="subfolder-grid">
                        {visibleSubfolders.map((sf) => {
                          const { url: coverUrl } = resolveFolderPosterRef(
                            sf.poster_ref,
                            posterMode
                          );
                          const isDropHover =
                            (internalDrag?.active && internalDrag.hoverFolderId === sf.id) ||
                            (extDragTarget?.kind === 'folder' && extDragTarget.id === sf.id);
                          const isEmptyStrict = !sf.is_root && sf.recursive_total_files === 0;
                          const isNoModels = !sf.is_root && sf.recursive_count === 0;
                          return (
                            <div
                              key={sf.id}
                              data-drop-folder-id={sf.id}
                              className={`subfolder-card ${isDropHover ? 'drop-target' : ''}`}
                              onClick={() => {
                                setNavView('folder');
                                setSelectedFolderId(sf.id);
                                setExpandedFolders((prev) => new Set(prev).add(sf.id));
                              }}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                setCtxMenu({
                                  kind: 'folder',
                                  folder: sf,
                                  x: e.clientX,
                                  y: e.clientY,
                                });
                              }}
                              onPointerDown={(e) => startFolderDrag(e, sf)}
                              title={sf.name}
                            >
                              <div className="subfolder-thumb">
                                {coverUrl ? (
                                  <img
                                    src={coverUrl}
                                    alt={sf.name}
                                    draggable={false}
                                    loading="lazy"
                                    decoding="async"
                                  />
                                ) : (
                                  <Icon
                                    name={sf.is_root ? 'server' : 'folder'}
                                    size={17}
                                    color={
                                      isEmptyStrict
                                        ? 'var(--danger)'
                                        : sf.color || 'var(--accent)'
                                    }
                                    filled={Boolean(sf.color) && !sf.is_root}
                                  />
                                )}
                              </div>
                              <div className="subfolder-meta">
                                <div className="subfolder-name">{sf.name}</div>
                                <div className="subfolder-sub">
                                  {isEmptyStrict
                                    ? 'Dossier vide (0 fichier)'
                                    : isNoModels && sf.recursive_archives > 0
                                    ? `0 STL/3MF · ${sf.recursive_archives} archive (.zip)`
                                    : isNoModels
                                    ? `0 STL/3MF · ${sf.recursive_total_files} autre fichier`
                                    : sf.children.length > 0 && sf.direct_count === 0
                                    ? `${sf.children.length} sous-dossier${
                                        sf.children.length > 1 ? 's' : ''
                                      } · ${sf.recursive_count.toLocaleString('fr-FR')} modèles`
                                    : sf.children.length > 0
                                    ? `${sf.direct_count.toLocaleString('fr-FR')} direct${
                                        sf.direct_count > 1 ? 's' : ''
                                      } · ${sf.children.length} sous-dossier${
                                        sf.children.length > 1 ? 's' : ''
                                      }`
                                    : `${sf.direct_count.toLocaleString('fr-FR')} modèle${
                                        sf.direct_count > 1 ? 's' : ''
                                      }`}
                                </div>
                              </div>
                              {isNoModels && (
                                <button
                                  type="button"
                                  className="folder-quick-del-btn"
                                  title={`Supprimer le sous-dossier « ${sf.name} »`}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    handleBatchDeleteFolders([sf.id]);
                                  }}
                                >
                                  <Icon name="trash" size={12} />
                                </button>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}

                    {totalMatching > 0 && (
                      <div
                        className="direct-files-caption"
                        style={{ marginTop: 14, paddingBottom: 0 }}
                      >
                        <span>
                          {debouncedSearch.trim() || fileFilter !== 'all'
                            ? `Modèles filtrés (${totalMatching.toLocaleString('fr-FR')})`
                            : `Modèles dans ce dossier (${totalMatching.toLocaleString('fr-FR')})`}
                        </span>
                      </div>
                    )}
                  </div>
                )}

                {/* Empty State vs Virtualized Paginated Poster Grid */}
                {overview.folders.length === 0 ? (
                  <div className="empty-stage">
                    <TNLogo size={44} />
                    <h2>Glissez un dossier ou un partage NAS (3D, Gravure Laser &amp; CNC) ici</h2>
                    <p>
                      Montage instantané (<strong>&lt; 50 ms</strong>) pour vos bibliothèques{' '}
                      <strong>STL, 3MF, SVG, DXF, CDR, LightBurn, xTool, G-Code, PDF et Images</strong>.
                      L’index binaire, les affiches et vos favoris / étiquettes sont partagés
                      automatiquement entre tous vos ordinateurs via le dossier <code>.tnstl</code> sur
                      le NAS.
                    </p>
                    <div className="btn-row" style={{ justifyContent: 'center' }}>
                      <button
                        type="button"
                        className="rib-btn primary"
                        onClick={handleAddWatchedRoots}
                      >
                        <Icon name="folder-sync" size={15} />
                        <span>Synchroniser un dossier</span>
                      </button>
                      <button
                        type="button"
                        className="rib-btn"
                        style={{
                          border: '1px solid var(--border-strong)',
                          background: 'var(--panel)',
                        }}
                        onClick={() => setNasModalOpen(true)}
                      >
                        <Icon name="server" size={15} />
                        <span>Connecter un NAS / Multi-postes</span>
                      </button>
                    </div>
                  </div>
                ) : totalMatching === 0 && visibleSubfolders.length === 0 ? (
                  <div className="empty-stage">
                    <Icon name={hasAnyActiveFilter ? 'filter' : 'cube'} size={32} />
                    <h2>
                      {hasAnyActiveFilter
                        ? 'Aucun élément ne correspond aux filtres sélectionnés'
                        : 'Aucun fichier 3D, Laser ou CNC dans ce dossier'}
                    </h2>
                    <p>
                      {hasAnyActiveFilter
                        ? 'Modifiez ou réinitialisez vos filtres pour réafficher le contenu du dossier.'
                        : 'Glissez des dossiers ou des fichiers (STL, 3MF, SVG, DXF, CDR, PDF, LightBurn, G-Code, PNG/JPG...) directement ici, ou supprimez ce sous-dossier s’il est vide.'}
                    </p>
                    <div className="btn-row">
                      {hasAnyActiveFilter && (
                        <button type="button" className="btn-sm primary" onClick={resetAllFilters}>
                          <Icon name="x" size={13} />
                          <span>Réinitialiser les filtres</span>
                        </button>
                      )}
                      {currentFolderInfo && !hasAnyActiveFilter && (
                        <>
                          <button
                            type="button"
                            className="btn-sm primary"
                            onClick={() => handleImportIntoFolder(currentFolderInfo.node.id, false)}
                          >
                            <Icon name="upload" size={13} />
                            <span>Importer des fichiers ici</span>
                          </button>
                          <button
                            type="button"
                            className="btn-sm"
                            onClick={() => openNewSubfolderDialog(currentFolderInfo.node)}
                          >
                            <Icon name="folder-plus" size={13} />
                            <span>Créer un sous-dossier</span>
                          </button>
                          {!currentFolderInfo.node.is_root &&
                            currentFolderInfo.node.recursive_count === 0 && (
                              <button
                                type="button"
                                className="btn-sm danger"
                                onClick={() => handleBatchDeleteFolders([currentFolderInfo.node.id])}
                              >
                                <Icon name="trash" size={13} />
                                <span>Supprimer ce dossier vide</span>
                              </button>
                            )}
                        </>
                      )}
                    </div>
                  </div>
                ) : totalMatching > 0 ? (
                  <div
                    className="virtual-canvas"
                    style={{ height: `${gridMetrics.totalHeight}px` }}
                  >
                    {virtualRows}
                  </div>
                ) : null}
              </>
            )}
          </div>

          {/* Multi-selection Floating Context Bar (`context-popup`) */}
          {(selectedIds.size > 1 || (!showRibbon && selectedIds.size === 1)) && (
            <div className="context-popup">
              <span className="context-count">
                {selectedIds.size > 1 ? `${selectedIds.size} sélectionnés` : '1 sélectionné'}
              </span>
              {selectedIds.size === 1 && (
                <button
                  type="button"
                  className="btn-sm"
                  onClick={focusInspectorRename}
                  title="Renommer le fichier et son affiche sur le disque / NAS (F2)"
                >
                  <Icon name="edit" size={13} />
                  <span>Renommer</span>
                </button>
              )}
              {selectedIds.size > 1 && (
              <button
                type="button"
                className="btn-sm primary"
                onClick={(e) => triggerOpenAppMenu(e, getTargetModelPaths(primaryItem))}
              >
                <Icon name="external" size={12} />
                <span>Ouvrir...</span>
                <span className="open-btn-caret">
                  <Icon name="chevron-down" size={11} />
                </span>
              </button>
              )}
              <button
                type="button"
                className="btn-sm"
                onClick={() =>
                  handleToggleFavorite(
                    selectedArray,
                    selectedIds.size === 1 && primaryItem ? !primaryItem.favorite : true
                  )
                }
              >
                <Icon
                  name="star"
                  size={13}
                  filled={selectedIds.size > 1 || Boolean(primaryItem?.favorite)}
                />
                <span>
                  {selectedIds.size === 1 && primaryItem?.favorite ? 'Retirer des favoris' : 'Favori'}
                </span>
              </button>
              <button
                type="button"
                className="btn-sm"
                onClick={() => setMoveModalItemIds(selectedArray)}
              >
                <Icon name="move" size={13} />
                <span>Déplacer vers...</span>
              </button>
              <button
                type="button"
                className="btn-sm"
                style={{ color: 'var(--danger)' }}
                onClick={() => handleDeleteItems(selectedArray)}
              >
                <Icon name="trash" size={13} />
                <span>Supprimer</span>
              </button>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => {
                  setSelectedIds(new Set());
                  setPrimaryId(null);
                }}
                title="Désélectionner"
              >
                <Icon name="x" size={13} />
              </button>
            </div>
          )}
        </main>

        {/* ---------- RIGHT DOCK: LIVE 3D VIEWER, FOLDER POSTER GALLERY & FILE INSPECTOR ---------- */}
        <aside className="right-dock">
          {!primaryItem ? (
            <div className="inspector-scroll">
              {activeFolderDetail ? (
                <>
                  {activeFolderDetail.image_names.length > 0 && (
                    <div className="insp-card">
                      <div className="insp-card-title">
                        <span>Affiches du dossier</span>
                        <span>{activeFolderDetail.image_names.length}</span>
                      </div>
                      <div className="folder-gallery-grid">
                        {activeFolderDetail.image_names.slice(0, 8).map((imgName, idx) => (
                          <div
                            key={imgName}
                            className="folder-gallery-thumb"
                            title={`${imgName} (cliquer pour agrandir)`}
                            onClick={() =>
                              setLightboxImage({
                                title: `${activeFolderDetail.name} — ${imgName}`,
                                url: folderImageUrl(
                                  activeFolderDetail.id,
                                  idx,
                                  activeFolderDetail.poster_version,
                                  true
                                ),
                              })
                            }
                          >
                            <img
                              src={folderImageUrl(
                                activeFolderDetail.id,
                                idx,
                                activeFolderDetail.poster_version,
                                false
                              )}
                              alt={imgName}
                              loading="lazy"
                            />
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  <div className="insp-card">
                    <div className="insp-card-title">Dossier actif</div>
                    <div className="kv-grid">
                      <span className="kv-label">Nom</span>
                      <span className="kv-val">{activeFolderDetail.name}</span>
                      <span className="kv-label">Modèles</span>
                      <span className="kv-val">
                        {activeFolderDetail.direct_count.toLocaleString('fr-FR')} directs /{' '}
                        {activeFolderDetail.recursive_count.toLocaleString('fr-FR')} au total
                      </span>
                      <span className="kv-label">Fichiers</span>
                      <span className="kv-val">
                        {activeFolderDetail.recursive_total_files === 0
                          ? '0 fichier (dossier 100 % vide)'
                          : `${activeFolderDetail.recursive_total_files.toLocaleString('fr-FR')} fichier(s)${
                              activeFolderDetail.recursive_archives > 0
                                ? ` · ${activeFolderDetail.recursive_archives} archive(s)`
                                : ''
                            }`}
                      </span>
                      <span className="kv-label">Chemin</span>
                      <span className="kv-val">{activeFolderDetail.path}</span>
                    </div>
                    <div className="btn-row" style={{ marginTop: 4 }}>
                      <button
                        type="button"
                        className="btn-sm flex-1"
                        onClick={() =>
                          invoke('reveal_in_explorer', { path: activeFolderDetail.path })
                        }
                      >
                        <Icon name="explorer" size={13} />
                        <span>Ouvrir dans l’Explorateur</span>
                      </button>
                      {!activeFolderDetail.is_root &&
                        activeFolderDetail.recursive_count === 0 && (
                          <button
                            type="button"
                            className="btn-sm danger"
                            onClick={() => handleBatchDeleteFolders([activeFolderDetail.id])}
                            title="Supprimer ce sous-dossier vide"
                          >
                            <Icon name="trash" size={13} />
                            <span>Supprimer</span>
                          </button>
                        )}
                    </div>
                  </div>
                </>
              ) : (
                <div className="inspector-empty">
                  <Icon name="cube" size={30} />
                  <strong>Aucun fichier sélectionné</strong>
                  <span>
                    Sélectionnez une carte (STL, 3MF, SVG, DXF, CDR, LightBurn, G-Code, PDF ou
                    Image) pour prévisualiser le fichier, consulter ses dimensions / calques ou
                    gérer ses étiquettes partagées sur le NAS.
                  </span>
                </div>
              )}
            </div>
          ) : (
            <div className="inspector-scroll">
              {/* 1. Interactive WebGL2 3D Preview OR 2D Vector / CNC / PDF / Image Viewer */}
              {itemFamily(primaryItem) === '3d' ? (
                <Viewer3D
                  itemId={primaryItem.id}
                  version={primaryItem.modified_ms}
                  theme={theme}
                  compact
                  onCapturePoster={(bytes) => handleCapturePosterFrom3D(primaryItem.id, bytes)}
                />
              ) : (
                <Preview2D
                  itemId={primaryItem.id}
                  ext={primaryItem.ext}
                  family={itemFamily(primaryItem)}
                  posterVersion={primaryItem.poster_version}
                  theme={theme}
                  compact
                />
              )}

              {/* 2. File Rename & External App Launch */}
              <div className="insp-card">
                <div className="insp-card-title">
                  <span>Fichier sur le disque / NAS</span>
                  <span>{primaryItem.ext.toUpperCase()}</span>
                </div>
                <label className="insp-field-label" htmlFor="inspector-rename-input">
                  Nom du fichier (F2 pour renommer)
                </label>
                <div className="rename-row">
                  <input
                    id="inspector-rename-input"
                    type="text"
                    className="insp-input"
                    value={inspNameInput}
                    onChange={(e) => setInspNameInput(e.target.value)}
                    onBlur={commitItemRename}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                      if (e.key === 'Escape') setInspNameInput(primaryItem.name);
                    }}
                  />
                  <span className="ext-suffix">.{primaryItem.ext}</span>
                </div>
                <div className="btn-row">
                  <button
                    type="button"
                    className="btn-sm primary flex-1"
                    onClick={(e) => triggerOpenAppMenu(e, getTargetModelPaths(primaryItem))}
                    title="Choisir l'application pour ouvrir ce fichier (LightBurn, Inkscape, CorelDRAW, 3D Builder, Slicer...)"
                  >
                    <Icon name="external" size={12} />
                    <span>Ouvrir...</span>
                    <span className="open-btn-caret">
                      <Icon name="chevron-down" size={12} />
                    </span>
                  </button>
                  <button
                    type="button"
                    className="btn-sm"
                    onClick={() => invoke('reveal_in_explorer', { path: primaryItem.path })}
                    title="Sélectionner le fichier dans l'Explorateur Windows"
                  >
                    <Icon name="explorer" size={13} />
                    <span>Explorateur</span>
                  </button>
                  <button
                    type="button"
                    className="btn-sm"
                    onClick={() => setQuickLookItemId(primaryItem.id)}
                    title="Agrandir l'aperçu (Espace)"
                  >
                    <Icon name="eye" size={13} />
                  </button>
                </div>
              </div>

              {/* 3. Poster ("Affiche") Management (hidden for direct image assets) */}
              {itemFamily(primaryItem) !== 'image' && (
                <div className="insp-card">
                  <div className="insp-card-title">
                    <span>Affiche de bibliothèque</span>
                    <span>{posterKindLabel(primaryItem)}</span>
                  </div>
                  <div className="btn-row">
                    <button
                      type="button"
                      className="btn-sm flex-1"
                      onClick={() => handlePickPoster(primaryItem.id)}
                    >
                      <Icon name="image" size={13} />
                      <span>Choisir image...</span>
                    </button>
                    {primaryItem.has_sidecar_poster && (
                      <button
                        type="button"
                        className="btn-sm"
                        onClick={() => handleClearPoster(primaryItem.id)}
                        title="Retirer l'image d'affiche personnalisée et revenir à l'aperçu automatique"
                      >
                        <Icon name="trash" size={13} />
                        <span>
                          {itemFamily(primaryItem) === '3d' ? 'Rétablir 3D' : 'Rétablir auto'}
                        </span>
                      </button>
                    )}
                  </div>
                </div>
              )}

              {/* 4. Exact 3D / Vector / Laser / CNC / Document / Image Diagnostics */}
              <div className="insp-card">
                <div className="insp-card-title">Diagnostics &amp; Dimensions</div>
                <div className="kv-grid">
                  {primaryItem.stats?.format_detail && (
                    <>
                      <span className="kv-label">Format</span>
                      <span className="kv-val">{primaryItem.stats.format_detail}</span>
                    </>
                  )}

                  {itemFamily(primaryItem) === '3d' ? (
                    <>
                      <span className="kv-label">Dimensions</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? formatDims(primaryItem.stats.dims_mm, '3d') || 'À l’affichage'
                          : 'À l’affichage'}
                      </span>
                      <span className="kv-label">Volume 3D</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? `${primaryItem.stats.volume_cm3.toFixed(2)} cm³`
                          : 'À l’affichage'}
                      </span>
                      <span className="kv-label">Triangles</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? primaryItem.stats.triangle_count.toLocaleString('fr-FR')
                          : '—'}
                      </span>
                      {primaryItem.ext === '3mf' && primaryItem.stats && (
                        <>
                          <span className="kv-label">Objets 3MF</span>
                          <span className="kv-val">{primaryItem.stats.object_count}</span>
                        </>
                      )}
                    </>
                  ) : itemFamily(primaryItem) === 'image' ? (
                    <>
                      <span className="kv-label">Résolution</span>
                      <span className="kv-val">
                        {primaryItem.stats && primaryItem.stats.triangle_count > 0
                          ? `${primaryItem.stats.triangle_count} × ${primaryItem.stats.vertex_count} px`
                          : 'À l’affichage'}
                      </span>
                      <span className="kv-label">Gravure 300 DPI</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? formatDims(primaryItem.stats.dims_mm, 'image') || '—'
                          : '—'}
                      </span>
                    </>
                  ) : itemFamily(primaryItem) === 'doc' ? (
                    <>
                      <span className="kv-label">Format page</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? formatDims(primaryItem.stats.dims_mm, 'doc') || 'Document PDF'
                          : 'Document PDF'}
                      </span>
                      {primaryItem.stats && primaryItem.stats.object_count > 0 && (
                        <>
                          <span className="kv-label">Pages</span>
                          <span className="kv-val">{primaryItem.stats.object_count}</span>
                        </>
                      )}
                    </>
                  ) : (
                    <>
                      <span className="kv-label">Dimensions</span>
                      <span className="kv-val">
                        {primaryItem.stats
                          ? formatDims(primaryItem.stats.dims_mm, itemFamily(primaryItem)) || '—'
                          : 'À l’affichage'}
                      </span>
                      {primaryItem.stats && primaryItem.stats.volume_cm3 > 0 && (
                        <>
                          <span className="kv-label">Longueur tracé</span>
                          <span className="kv-val">
                            {primaryItem.stats.volume_cm3 >= 1000
                              ? `${(primaryItem.stats.volume_cm3 / 1000).toFixed(2)} m`
                              : `${primaryItem.stats.volume_cm3.toFixed(1)} mm`}
                          </span>
                        </>
                      )}
                      {primaryItem.stats && primaryItem.stats.object_count > 0 && (
                        <>
                          <span className="kv-label">Calques / Passes</span>
                          <span className="kv-val">{primaryItem.stats.object_count}</span>
                        </>
                      )}
                      {primaryItem.stats && primaryItem.stats.triangle_count > 0 && (
                        <>
                          <span className="kv-label">Segments</span>
                          <span className="kv-val">
                            {primaryItem.stats.triangle_count.toLocaleString('fr-FR')}
                          </span>
                        </>
                      )}
                    </>
                  )}

                  <span className="kv-label">Poids fichier</span>
                  <span className="kv-val">{formatBytes(primaryItem.size_bytes)}</span>
                  <span className="kv-label">Dossier</span>
                  <span
                    className="kv-val"
                    style={{ cursor: 'pointer', color: 'var(--accent)' }}
                    onClick={() => {
                      setNavView('folder');
                      setSelectedFolderId(primaryItem.folder_id);
                    }}
                  >
                    {primaryItem.folder_rel}
                  </span>
                </div>
              </div>

              {/* 5. Shared Multi-PC Tags & Notes */}
              <div className="insp-card">
                <div className="insp-card-title">
                  <span>
                    Étiquettes partagées{' '}
                    {selectedIds.size > 1 ? `(${selectedIds.size} éléments)` : ''}
                  </span>
                </div>
                <div className="tags-editor">
                  {primaryItem.tags.map((t) => (
                    <span key={t} className="tag-chip">
                      <span>{t}</span>
                      <button
                        type="button"
                        className="tag-remove"
                        onClick={() => handleRemoveTag(selectedArray, t)}
                      >
                        <Icon name="x" size={11} />
                      </button>
                    </span>
                  ))}
                </div>
                <form
                  className="rename-row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    handleAddTag(selectedArray, newTagInput);
                  }}
                >
                  <input
                    type="text"
                    className="insp-input"
                    list="existing-tags-datalist"
                    placeholder="Ajouter une étiquette partagée (Entrée)..."
                    value={newTagInput}
                    onChange={(e) => setNewTagInput(e.target.value)}
                  />
                  <datalist id="existing-tags-datalist">
                    {overview.all_tags.map((t) => (
                      <option key={t} value={t} />
                    ))}
                  </datalist>
                </form>

                <div className="insp-card-title" style={{ marginTop: 4 }}>
                  <span>Notes d’atelier (3D / Laser / CNC — sync NAS)</span>
                </div>
                <textarea
                  className="notes-area"
                  placeholder="Puissance/vitesse laser, fraise CNC, matériau, buse/filament 3D..."
                  value={inspNotesInput}
                  onChange={(e) => setInspNotesInput(e.target.value)}
                  onBlur={commitItemNotes}
                />
              </div>
            </div>
          )}
        </aside>
      </div>

      {/* ==================== STATUSBAR (28px) ==================== */}
      <footer className="statusbar">
        <div className="status-left">
          <span>
            {overview.roots.length} partage{overview.roots.length > 1 ? 's' : ''}
          </span>
          {visibleSubfolders.length > 0 && (
            <span>
              {visibleSubfolders.length.toLocaleString('fr-FR')} dossier
              {visibleSubfolders.length > 1 ? 's' : ''}
            </span>
          )}
          <span>
            {navView === 'folder' && !debouncedSearch.trim()
              ? `${totalMatching.toLocaleString('fr-FR')} fichier${totalMatching > 1 ? 's' : ''} direct${totalMatching > 1 ? 's' : ''}`
              : `${totalMatching.toLocaleString('fr-FR')} / ${overview.total_items.toLocaleString('fr-FR')} fichiers`}
          </span>
          <span>
            Total : {overview.total_items.toLocaleString('fr-FR')} ({formatBytes(overview.total_bytes)})
          </span>
          {(overview.count_vector > 0 ||
            overview.count_cnc > 0 ||
            overview.count_doc > 0 ||
            overview.count_image > 0) && (
            <span>
              {[
                overview.count_3d > 0 ? `3D: ${overview.count_3d.toLocaleString('fr-FR')}` : '',
                overview.count_vector > 0
                  ? `Vect: ${overview.count_vector.toLocaleString('fr-FR')}`
                  : '',
                overview.count_cnc > 0 ? `CNC: ${overview.count_cnc.toLocaleString('fr-FR')}` : '',
                overview.count_doc > 0 ? `PDF: ${overview.count_doc.toLocaleString('fr-FR')}` : '',
                overview.count_image > 0
                  ? `Img: ${overview.count_image.toLocaleString('fr-FR')}`
                  : '',
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
          )}
        </div>

        <div className="status-right">
          {selectedIds.size > 0 && <span>{selectedIds.size} sélectionné(s)</span>}
          <span>Poste : {overview.machine_name || 'Local'} · Espace : 3D · F2 : Renommer</span>
        </div>
      </footer>

      {/* ==================== RIGHT-CLICK CONTEXT MENU ==================== */}
      {ctxMenu && (
        <div
          ref={ctxMenuRef}
          className="ctx-menu"
          style={{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }}
          onClick={(e) => e.stopPropagation()}
        >
          {ctxMenu.kind === 'folder' ? (
            <>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const f = ctxMenu.folder;
                  setCtxMenu(null);
                  openNewSubfolderDialog(f);
                }}
              >
                <Icon name="folder-plus" size={14} />
                <span>Nouveau sous-dossier...</span>
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const fid = ctxMenu.folder.id;
                  setCtxMenu(null);
                  handleImportIntoFolder(fid, true);
                }}
              >
                <Icon name="upload" size={14} />
                <span>Importer un dossier ici...</span>
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const fid = ctxMenu.folder.id;
                  setCtxMenu(null);
                  handleImportIntoFolder(fid, false);
                }}
              >
                <Icon name="cube" size={14} />
                <span>Importer des fichiers (3D / Laser / CNC)...</span>
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const f = ctxMenu.folder;
                  setCtxMenu(null);
                  setRenamingFolderId(f.id);
                  setRenameFolderText(f.name);
                }}
              >
                <Icon name="edit" size={14} />
                <span>Renommer sur le disque / NAS</span>
              </button>
              {!ctxMenu.folder.is_root && (
                <div
                  className={`ctx-sub ${
                    ctxMenu.x > window.innerWidth - 255 - 270 ? 'flip' : ''
                  }`}
                  onMouseEnter={(e) => fitCtxFlyout(e.currentTarget)}
                  onFocus={(e) => fitCtxFlyout(e.currentTarget)}
                >
                  <button type="button" className="ctx-item">
                    <Icon name="move" size={14} />
                    <span>Déplacer vers</span>
                    <span className="ctx-sub-arrow">
                      <Icon name="chevron-right" size={12} />
                    </span>
                  </button>
                  <div className="ctx-menu ctx-flyout">
                    {(() => {
                      const f = ctxMenu.folder;
                      const recents = recentMoveTargets
                        .filter((id) => canMoveFolderInto(f, id))
                        .slice(0, 4)
                        .map((id) => folderIndex.map.get(id)!);
                      return (
                        <>
                          {recents.length > 0 && (
                            <div className="ctx-section-label">Destinations récentes</div>
                          )}
                          {recents.map(({ node, ancestors }) => (
                            <button
                              key={node.id}
                              type="button"
                              className="ctx-item"
                              title={[...ancestors.map((a) => a.name), node.name].join(' › ')}
                              onClick={() => {
                                setCtxMenu(null);
                                moveFolderTo(f.id, node.id);
                              }}
                            >
                              <Icon
                                name={node.is_root ? 'server' : 'folder'}
                                size={14}
                                color={node.color || (node.is_root ? 'var(--accent)' : 'var(--muted)')}
                                filled={Boolean(node.color) && !node.is_root}
                              />
                              <span className="ctx-item-label">{node.name}</span>
                              {ancestors.length > 0 && (
                                <span className="ctx-item-hint">
                                  {ancestors[ancestors.length - 1].name}
                                </span>
                              )}
                            </button>
                          ))}
                          {recents.length > 0 && <div className="ctx-sep" />}
                          <button
                            type="button"
                            className="ctx-item"
                            onClick={() => {
                              setCtxMenu(null);
                              setMoveFolderModal(f);
                            }}
                          >
                            <Icon name="folder" size={14} />
                            <span>Autre dossier...</span>
                          </button>
                        </>
                      );
                    })()}
                  </div>
                </div>
              )}
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const fid = ctxMenu.folder.id;
                  setCtxMenu(null);
                  invoke('reveal_folder_in_explorer', { folderId: fid });
                }}
              >
                <Icon name="explorer" size={14} />
                <span>Ouvrir dans l’Explorateur</span>
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={async () => {
                  const fid = ctxMenu.folder.id;
                  setCtxMenu(null);
                  try {
                    const detail = await invoke<FolderDetail | null>('get_folder_detail', {
                      folderId: fid,
                    });
                    if (!detail) throw new Error('Dossier introuvable.');
                    await navigator.clipboard.writeText(detail.path);
                    setStatusMsg(`Chemin copié : ${detail.path}`);
                  } catch (err) {
                    setStatusMsg(`Impossible de copier le chemin : ${err}`);
                  }
                }}
              >
                <Icon name="copy" size={14} />
                <span>Copier le chemin du dossier</span>
              </button>

              <div className="ctx-sep" />
              <div className="ctx-colors">
                {FOLDER_COLORS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    className="folder-color-dot"
                    style={{ backgroundColor: c }}
                    onClick={async () => {
                      const fid = ctxMenu.folder.id;
                      setCtxMenu(null);
                      const ov = await invoke<RawLibraryOverview>('set_folder_color', {
                        folderId: fid,
                        color: c,
                      });
                      applyOverview(ov);
                    }}
                  />
                ))}
                <button
                  type="button"
                  className="dock-mini-btn"
                  title="Couleur par défaut"
                  onClick={async () => {
                    const fid = ctxMenu.folder.id;
                    setCtxMenu(null);
                    const ov = await invoke<RawLibraryOverview>('set_folder_color', {
                      folderId: fid,
                      color: '',
                    });
                    applyOverview(ov);
                  }}
                >
                  <Icon name="x" size={11} />
                </button>
              </div>
              <div className="ctx-sep" />

              <button
                type="button"
                className="ctx-item danger"
                onClick={() => {
                  const f = ctxMenu.folder;
                  setCtxMenu(null);
                  handleDeleteFolder(f);
                }}
              >
                <Icon name={ctxMenu.folder.is_root ? 'unlink' : 'trash'} size={14} />
                <span>
                  {ctxMenu.folder.is_root
                    ? 'Retirer de ce poste'
                    : 'Supprimer le sous-dossier'}
                </span>
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const id = ctxMenu.item.id;
                  setCtxMenu(null);
                  setQuickLookItemId(id);
                }}
              >
                <Icon name="eye" size={14} />
                <span>Aperçu grand format (Espace)</span>
              </button>

              <div className="ctx-sep" />
              <div className="ctx-section-label">Ouvrir...</div>
              {enabledExternalApps.map((app) => (
                <button
                  key={app.id}
                  type="button"
                  className="ctx-item"
                  onClick={() => {
                    const paths = getTargetModelPaths(ctxMenu.item);
                    handleLaunchExternalApp(app.id, paths);
                  }}
                >
                  <Icon name={appCategoryIcon(app.category)} size={13} />
                  <span>{app.name}</span>
                </button>
              ))}
              <button
                type="button"
                className="ctx-item"
                onClick={openConfigModal}
              >
                <Icon name="settings" size={13} />
                <span>Configurer les applications...</span>
              </button>
              <div className="ctx-sep" />

              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const p = ctxMenu.item.path;
                  setCtxMenu(null);
                  invoke('reveal_in_explorer', { path: p });
                }}
              >
                <Icon name="explorer" size={14} />
                <span>Afficher dans l’Explorateur</span>
              </button>
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const id = ctxMenu.item.id;
                  setCtxMenu(null);
                  setSelectedIds(new Set([id]));
                  setPrimaryId(id);
                  focusInspectorRename();
                }}
              >
                <Icon name="edit" size={14} />
                <span>Renommer (F2)</span>
              </button>
              <div className="ctx-sep" />
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  const id = ctxMenu.item.id;
                  setCtxMenu(null);
                  handlePickPoster(id);
                }}
              >
                <Icon name="image" size={14} />
                <span>Choisir une affiche personnalisée...</span>
              </button>
              {ctxMenu.item.has_sidecar_poster && (
                <button
                  type="button"
                  className="ctx-item"
                  onClick={() => {
                    const id = ctxMenu.item.id;
                    setCtxMenu(null);
                    handleClearPoster(id);
                  }}
                >
                  <Icon name="refresh" size={14} />
                  <span>Rétablir le rendu 3D automatique</span>
                </button>
              )}
              <button
                type="button"
                className="ctx-item"
                onClick={() => {
                  setCtxMenu(null);
                  setMoveModalItemIds(
                    selectedArray.length > 0 ? selectedArray : [ctxMenu.item.id]
                  );
                }}
              >
                <Icon name="move" size={14} />
                <span>Déplacer vers un dossier...</span>
              </button>
              <div className="ctx-sep" />
              <button
                type="button"
                className="ctx-item danger"
                onClick={() => {
                  const ids = selectedArray.length > 0 ? selectedArray : [ctxMenu.item.id];
                  setCtxMenu(null);
                  handleDeleteItems(ids);
                }}
              >
                <Icon name="trash" size={14} />
                <span>Supprimer</span>
              </button>
            </>
          )}
        </div>
      )}

      {/* ==================== MULTI-PC NAS SHARING MODAL ("Partage NAS / Multi-postes") ==================== */}
      {nasModalOpen && (
        <div className="modal-backdrop" onClick={() => setNasModalOpen(false)}>
          <div className="modal-dialog nas-modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <Icon name="server" size={17} color="var(--accent)" />
                <span className="modal-title">Partage NAS & Synchronisation Multi-postes</span>
              </div>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setNasModalOpen(false)}
              >
                <Icon name="x" size={15} />
              </button>
            </div>

            {/* 1. Connect NAS UNC Share */}
            <div className="nas-section">
              <div className="nas-section-title">
                <span>1. Connecter un dossier partagé sur le NAS</span>
              </div>
              <p className="nas-desc">
                Saisissez directement le chemin réseau UNC de votre NAS (recommandé pour que le
                chemin soit identique sur tous vos ordinateurs) ou parcourez le réseau.
              </p>
              <form className="rename-row" onSubmit={handleConnectNasPath}>
                <input
                  type="text"
                  className="insp-input"
                  placeholder="Ex. \\NAS-VB\MakerDisk\STL"
                  value={nasPathInput}
                  onChange={(e) => setNasPathInput(e.target.value)}
                />
                <button type="submit" className="btn-sm primary" disabled={!nasPathInput.trim()}>
                  <Icon name="server" size={13} />
                  <span>Connecter NAS</span>
                </button>
                <button type="button" className="btn-sm" onClick={handleAddWatchedRoots}>
                  <Icon name="folder" size={13} />
                  <span>Parcourir...</span>
                </button>
              </form>
            </div>

            {/* 2. Export / Import `.tnstl-nas` for Other Computers */}
            <div className="nas-section">
              <div className="nas-section-title">
                <span>2. Installer et partager sur vos autres ordinateurs</span>
              </div>
              <p className="nas-desc">
                TNSTL crée automatiquement un hub partagé <code>.tnstl</code> à la racine de votre
                NAS contenant l’index binaire rapide (<code>index_v2.bin</code>), les affiches 3D
                pré-calculées (<code>posters_3d/</code>) ainsi que vos favoris, étiquettes, notes et
                couleurs (<code>workspace.json</code>). Exportez le fichier{' '}
                <code>.tnstl-nas</code> ci-dessous et glissez-le sur TNSTL sur vos autres PC :
                l’ouverture sera immédiate sans rescanner les fichiers.
              </p>
              <div className="btn-row">
                <button
                  type="button"
                  className="btn-sm primary"
                  disabled={overview.roots.length === 0}
                  onClick={handleExportNasConfig}
                >
                  <Icon name="download" size={13} />
                  <span>Exporter fichier multi-postes (.tnstl-nas)</span>
                </button>
                <button type="button" className="btn-sm" onClick={handleImportNasConfig}>
                  <Icon name="upload" size={13} />
                  <span>Importer (.tnstl-nas)</span>
                </button>
              </div>
            </div>

            {/* 3. Active Synchronized Shares & Connected PCs */}
            <div className="nas-section">
              <div className="nas-section-title">
                <span>3. Sources actives & ordinateurs connectés</span>
                <span>Poste actuel : {overview.machine_name}</span>
              </div>
              {overview.roots.length === 0 ? (
                <p className="nas-desc">Aucune source connectée pour le moment.</p>
              ) : (
                <div className="nas-root-list">
                  {overview.roots.map((r) => (
                    <div key={r.root_id} className="nas-root-card">
                      <div className="nas-root-top">
                        <span className="nas-root-path">{r.unc_path}</span>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <span className={`nas-type-tag ${r.is_network ? '' : 'local'}`}>
                            {r.is_network ? 'NAS Réseau (SMB)' : 'Disque local'}
                          </span>
                          <button
                            type="button"
                            className="btn-sm"
                            style={{ height: 22, padding: '0 7px', fontSize: 11 }}
                            onClick={() => {
                              navigator.clipboard?.writeText(r.unc_path);
                              setStatusMsg(`Chemin copié : ${r.unc_path}`);
                            }}
                            title="Copier le chemin pour un autre ordinateur"
                          >
                            <Icon name="copy" size={11} />
                            <span>Copier</span>
                          </button>
                        </div>
                      </div>

                      <div className="kv-grid" style={{ fontSize: 11 }}>
                        <span className="kv-label">Modèles indexés</span>
                        <span className="kv-val">
                          {r.indexed_models.toLocaleString('fr-FR')} modèles ·{' '}
                          {r.shared_posters_ready.toLocaleString('fr-FR')} affiches en cache NAS
                        </span>
                        <span className="kv-label">Hub partagé</span>
                        <span className="kv-val">{r.shared_hub_path}</span>
                      </div>

                      <div className="nas-machines-row">
                        <span style={{ fontSize: 11, color: 'var(--muted)' }}>
                          Postes synchronisés :
                        </span>
                        {r.connected_machines.map((m) => {
                          const isSelf = m.name === overview.machine_name;
                          return (
                            <span
                              key={m.name}
                              className={`machine-pill ${isSelf ? 'self' : ''}`}
                              title={`Dernière activité : ${new Date(
                                m.last_seen_ms
                              ).toLocaleString('fr-FR')}`}
                            >
                              <span>
                                {m.name} {isSelf ? '(ce PC)' : `· ${formatRelativeTime(m.last_seen_ms)}`}
                              </span>
                            </span>
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* 4. Shared NAS Poster Cache & Parallel Reindex Controls */}
            <div className="nas-section">
              <div className="nas-section-title">
                <span>4. Cache partagé d’affiches 3D & Indexation NAS</span>
              </div>
              <p className="nas-desc">
                Par défaut, les affiches 3D sont générées à la volée uniquement pour les cartes
                affichées à l’écran (puis partagées sur le NAS pour tous les autres PC) afin de ne
                jamais ralentir votre réseau. Vous pouvez aussi lancer une pré-génération complète
                en arrière-plan.
              </p>
              <div className="btn-row">
                {overview.batch_poster_progress.active ? (
                  <button
                    type="button"
                    className="btn-sm"
                    onClick={() => handleToggleBatchPosters(false)}
                  >
                    <Icon name="x" size={13} />
                    <span>
                      Suspendre la pré-génération (
                      {overview.batch_poster_progress.done.toLocaleString('fr-FR')} /{' '}
                      {overview.batch_poster_progress.total.toLocaleString('fr-FR')})
                    </span>
                  </button>
                ) : (
                  <button
                    type="button"
                    className="btn-sm"
                    disabled={overview.total_items === 0}
                    onClick={() => handleToggleBatchPosters(true)}
                  >
                    <Icon name="image" size={13} />
                    <span>Pré-générer toutes les affiches 3D sur le NAS</span>
                  </button>
                )}

                <button
                  type="button"
                  className="btn-sm"
                  disabled={overview.roots.length === 0 || overview.scan_progress.active}
                  onClick={handleRescan}
                >
                  <Icon name="refresh" size={13} />
                  <span>Réindexer complètement le NAS (16 flux)</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* ==================== PARAMÈTRES (charte TN v2) ==================== */}
      {settingsOpen && (
        <SettingsDialog
          theme={theme}
          onThemeChange={setTheme}
          draft={settingsDraft}
          onDraftChange={setSettingsDraft}
          showRibbon={showRibbon}
          onShowRibbonChange={setShowRibbon}
          onOpenExternalApps={openConfigModal}
          onCancel={cancelSettings}
          onSave={commitSettings}
        />
      )}

      {/* ==================== PERMANENT DELETE CONFIRMATION (NAS) ==================== */}
      {permanentDeleteAsk && (
        <div className="modal-backdrop" onClick={() => setPermanentDeleteAsk(null)}>
          <div
            className="modal-dialog"
            role="alertdialog"
            aria-labelledby="perm-del-title"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              if (e.key === 'Escape') setPermanentDeleteAsk(null);
            }}
          >
            <div className="modal-header">
              <span className="modal-title" id="perm-del-title">
                Supprimer définitivement ?
              </span>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setPermanentDeleteAsk(null)}
              >
                <Icon name="x" size={14} />
              </button>
            </div>
            <p style={{ margin: '4px 0 12px', lineHeight: 1.5 }}>
              La Corbeille Windows n'est pas disponible sur ce dossier réseau.{' '}
              {permanentDeleteAsk.count > 1
                ? `Les ${permanentDeleteAsk.count} éléments seront supprimés définitivement`
                : "L'élément sera supprimé définitivement"}
              , sauf si la corbeille du NAS (#recycle) est activée sur ce partage.
            </p>
            <div className="btn-row" style={{ justifyContent: 'flex-end' }}>
              <button
                type="button"
                className="btn-sm"
                autoFocus
                onClick={() => {
                  setPermanentDeleteAsk(null);
                  setStatusMsg('Suppression annulée.');
                }}
              >
                Annuler
              </button>
              <button
                type="button"
                className="btn-sm primary"
                onClick={() => {
                  const ask = permanentDeleteAsk;
                  setPermanentDeleteAsk(null);
                  void ask.run();
                }}
              >
                Supprimer définitivement
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ==================== NEW SUBFOLDER MODAL ==================== */}
      {newSubfolderModal && (
        <div className="modal-backdrop" onClick={() => setNewSubfolderModal(null)}>
          <form
            className="modal-dialog"
            onClick={(e) => e.stopPropagation()}
            onSubmit={submitCreateSubfolder}
          >
            <div className="modal-header">
              <span className="modal-title">
                Nouveau sous-dossier dans « {newSubfolderModal.parentName} »
              </span>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setNewSubfolderModal(null)}
              >
                <Icon name="x" size={14} />
              </button>
            </div>
            <input
              type="text"
              className="insp-input"
              autoFocus
              placeholder="Nom du dossier sur le disque / NAS..."
              value={newSubfolderName}
              onChange={(e) => setNewSubfolderName(e.target.value)}
            />
            <div className="btn-row" style={{ justifyContent: 'flex-end' }}>
              <button
                type="button"
                className="btn-sm"
                onClick={() => setNewSubfolderModal(null)}
              >
                Annuler
              </button>
              <button type="submit" className="btn-sm primary">
                Créer sur le disque
              </button>
            </div>
          </form>
        </div>
      )}

      {/* ==================== MOVE ITEMS TO FOLDER MODAL ==================== */}
      {moveModalItemIds && (
        <div className="modal-backdrop" onClick={() => setMoveModalItemIds(null)}>
          <div className="modal-dialog" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span className="modal-title">
                Déplacer {moveModalItemIds.length} modèle(s) vers un dossier
              </span>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setMoveModalItemIds(null)}
              >
                <Icon name="x" size={14} />
              </button>
            </div>
            <div className="folder-picker-list">
              {folderIndex.list.map(({ node, depth }) => (
                <div
                  key={node.id}
                  className="nav-row"
                  style={{ paddingLeft: `${8 + depth * 14}px` }}
                  onClick={async () => {
                    const ids = moveModalItemIds;
                    setMoveModalItemIds(null);
                    try {
                      const res = await invoke<RawActionResult>('move_items_to_folder', {
                        itemIds: ids,
                        targetFolderId: node.id,
                      });
                      applyOverview(res.overview, res.message);
                    } catch (err) {
                      setStatusMsg(`Déplacement impossible : ${String(err)}`);
                    }
                  }}
                >
                  <Icon
                    name={node.is_root ? 'server' : 'folder'}
                    size={14}
                    color={node.color || 'var(--accent)'}
                  />
                  <span className="nav-row-label">{node.name}</span>
                  <span className="nav-row-count">{node.direct_count}</span>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* ==================== MOVE FOLDER MODAL ==================== */}
      {moveFolderModal && (
        <div className="modal-backdrop" onClick={() => setMoveFolderModal(null)}>
          <div className="modal-dialog" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span className="modal-title">
                Déplacer « {moveFolderModal.name} » vers...
              </span>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setMoveFolderModal(null)}
              >
                <Icon name="x" size={14} />
              </button>
            </div>
            <div className="folder-picker-list">
              {folderIndex.list.map(({ node, depth }) => {
                const allowed = canMoveFolderInto(moveFolderModal, node.id);
                return (
                  <div
                    key={node.id}
                    className={`nav-row ${allowed ? '' : 'disabled'}`}
                    style={{ paddingLeft: `${8 + depth * 14}px` }}
                    title={
                      allowed
                        ? node.name
                        : node.id === moveFolderModal.parent_id
                        ? 'Dossier parent actuel'
                        : 'Impossible : le dossier lui-même ou l’un de ses sous-dossiers'
                    }
                    onClick={() => {
                      if (!allowed) return;
                      const f = moveFolderModal;
                      setMoveFolderModal(null);
                      moveFolderTo(f.id, node.id);
                    }}
                  >
                    <Icon
                      name={node.is_root ? 'server' : 'folder'}
                      size={14}
                      color={node.color || 'var(--accent)'}
                    />
                    <span className="nav-row-label">{node.name}</span>
                    <span className="nav-row-count">{node.recursive_count}</span>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* ==================== FOLDER POSTER FULL-RES LIGHTBOX ==================== */}
      {lightboxImage && (
        <div className="modal-backdrop" onClick={() => setLightboxImage(null)}>
          <div className="modal-dialog image-lightbox" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span className="modal-title">{lightboxImage.title}</span>
              <button
                type="button"
                className="btn-sm"
                onClick={() => setLightboxImage(null)}
              >
                Fermer (Échap)
              </button>
            </div>
            <div className="lightbox-img-wrap">
              <img src={lightboxImage.url} alt={lightboxImage.title} />
            </div>
          </div>
        </div>
      )}

      {/* ==================== QUICKLOOK FULL 3D / 2D / PDF MODAL (SPACEBAR) ==================== */}
      {quickLookItem && (
        <div className="modal-backdrop" onClick={() => setQuickLookItemId(null)}>
          <div className="modal-dialog quicklook" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <span className="modal-title">{quickLookItem.file_name}</span>
                {quickLookItem.stats && (
                  <span style={{ color: 'var(--muted)', fontSize: 12 }}>
                    {itemFamily(quickLookItem) === '3d'
                      ? `${formatDims(quickLookItem.stats.dims_mm, '3d')} · ${quickLookItem.stats.triangle_count.toLocaleString(
                          'fr-FR'
                        )} triangles · ${quickLookItem.stats.volume_cm3.toFixed(2)} cm³`
                      : itemFamily(quickLookItem) === 'image'
                      ? `${quickLookItem.stats.triangle_count}×${quickLookItem.stats.vertex_count} px · ${formatDims(
                          quickLookItem.stats.dims_mm,
                          'image'
                        )}`
                      : [
                          quickLookItem.stats.format_detail,
                          formatDims(quickLookItem.stats.dims_mm, itemFamily(quickLookItem)),
                          quickLookItem.stats.object_count > 0
                            ? itemFamily(quickLookItem) === 'doc'
                              ? `${quickLookItem.stats.object_count} page(s)`
                              : `${quickLookItem.stats.object_count} calque(s)`
                            : '',
                          quickLookItem.stats.volume_cm3 > 0
                            ? `Tracé ${quickLookItem.stats.volume_cm3.toFixed(1)} mm`
                            : '',
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                  </span>
                )}
              </div>
              <div className="btn-row">
                <button
                  type="button"
                  className="btn-sm primary"
                  onClick={(e) => triggerOpenAppMenu(e, [quickLookItem.path])}
                >
                  <Icon name="external" size={12} />
                  <span>Ouvrir...</span>
                  <span className="open-btn-caret">
                    <Icon name="chevron-down" size={12} />
                  </span>
                </button>
                <button
                  type="button"
                  className="btn-sm"
                  onClick={() => setQuickLookItemId(null)}
                >
                  Fermer (Échap)
                </button>
              </div>
            </div>
            <div style={{ flex: 1, minHeight: 0 }}>
              {itemFamily(quickLookItem) === '3d' ? (
                <Viewer3D
                  itemId={quickLookItem.id}
                  version={quickLookItem.modified_ms}
                  theme={theme}
                  onCapturePoster={(bytes) =>
                    handleCapturePosterFrom3D(quickLookItem.id, bytes)
                  }
                />
              ) : (
                <Preview2D
                  itemId={quickLookItem.id}
                  ext={quickLookItem.ext}
                  family={itemFamily(quickLookItem)}
                  posterVersion={quickLookItem.poster_version}
                  theme={theme}
                />
              )}
            </div>
          </div>
        </div>
      )}

      {/* ==================== "OUVRIR..." DROPDOWN POPOVER ==================== */}
      {openAppMenu && (
        <div
          className="open-app-popover"
          style={{ left: `${openAppMenu.x}px`, top: `${openAppMenu.y}px` }}
          onClick={(e) => e.stopPropagation()}
        >
          <div className="open-app-header">
            {openAppMenu.paths.length > 1
              ? `Ouvrir ${openAppMenu.paths.length} modèles avec`
              : 'Ouvrir avec'}
          </div>
          <div className="open-app-list">
            {enabledExternalApps.length === 0 ? (
              <div style={{ padding: '8px 10px', fontSize: 11.5, color: 'var(--muted)' }}>
                Aucune application activée dans la liste.
              </div>
            ) : (
              enabledExternalApps.map((app) => (
                <button
                  key={app.id}
                  type="button"
                  className="open-app-item"
                  onClick={() => handleLaunchExternalApp(app.id, openAppMenu.paths)}
                  title={app.kind === 'exe' && app.target ? app.target : app.name}
                >
                  <span className="open-app-item-left">
                    <Icon name={appCategoryIcon(app.category)} size={14} />
                    <span className="open-app-item-name">{app.name}</span>
                  </span>
                  <span className="open-app-cat">{appCategoryLabel(app.category)}</span>
                </button>
              ))
            )}
          </div>
          <div className="open-app-footer">
            <button type="button" className="open-app-item" onClick={openConfigModal}>
              <span className="open-app-item-left">
                <Icon name="settings" size={13} />
                <span>Configurer les applications...</span>
              </span>
            </button>
          </div>
        </div>
      )}

      {/* ==================== EXTERNAL APPLICATIONS CONFIGURATION MODAL ==================== */}
      {configModalOpen && (
        <div className="modal-backdrop" onClick={() => setConfigModalOpen(false)}>
          <div className="modal-dialog config-modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <Icon name="settings" size={16} color="var(--accent)" />
                <span className="modal-title">
                  Configuration — Applications du menu « Ouvrir... »
                </span>
              </div>
              <button
                type="button"
                className="dock-mini-btn"
                onClick={() => setConfigModalOpen(false)}
              >
                <Icon name="x" size={15} />
              </button>
            </div>

            <p className="nas-desc">
              Cochez et ordonnez les applications qui apparaissent lorsque vous cliquez sur{' '}
              <strong>Ouvrir...</strong> (<strong>LightBurn</strong>, <strong>xTool</strong>,{' '}
              <strong>LaserGRBL</strong>, <strong>Inkscape</strong>, <strong>CorelDRAW</strong>,{' '}
              Slicers 3D, <strong>3D Builder</strong>, <strong>Blender</strong> ou toute autre
              application <code>.exe</code>).
            </p>

            <div className="app-cfg-toolbar">
              <div className="btn-row">
                <button
                  type="button"
                  className="btn-sm primary"
                  onClick={handleAddCustomExternalApp}
                >
                  <Icon name="plus" size={13} />
                  <span>Ajouter une autre application (.exe)...</span>
                </button>
                <button type="button" className="btn-sm" onClick={handleRedetectApps}>
                  <Icon name="refresh" size={13} />
                  <span>Détecter les logiciels installés</span>
                </button>
              </div>
              <span style={{ fontSize: 11, color: 'var(--muted)', fontWeight: 600 }}>
                {configAppsDraft.filter((a) => a.enabled).length} application(s) active(s)
              </span>
            </div>

            <div className="app-cfg-list">
              {configAppsDraft.map((app, idx) => (
                <div
                  key={app.id}
                  className={`app-cfg-row ${app.enabled ? 'enabled' : ''}`}
                >
                  <div className="app-cfg-top">
                    <input
                      type="checkbox"
                      className="app-cfg-check"
                      checked={app.enabled}
                      onChange={async (e) => {
                        const checked = e.target.checked;
                        if (checked && app.kind === 'exe' && !app.target) {
                          await handleBrowseAppExe(app.id);
                          return;
                        }
                        setConfigAppsDraft((prev) =>
                          prev.map((a) => (a.id === app.id ? { ...a, enabled: checked } : a))
                        );
                      }}
                      title="Afficher cette application dans le menu « Ouvrir... »"
                    />

                    <Icon
                      name={appCategoryIcon(app.category)}
                      size={14}
                      color={app.enabled ? 'var(--accent)' : 'var(--muted)'}
                    />

                    <input
                      type="text"
                      className="app-cfg-name-input"
                      value={app.name}
                      onChange={(e) => {
                        const val = e.target.value;
                        setConfigAppsDraft((prev) =>
                          prev.map((a) => (a.id === app.id ? { ...a, name: val } : a))
                        );
                      }}
                      placeholder="Nom affiché..."
                    />

                    <select
                      className="app-cfg-cat-select"
                      value={app.category}
                      onChange={(e) => {
                        const val = e.target.value;
                        setConfigAppsDraft((prev) =>
                          prev.map((a) => (a.id === app.id ? { ...a, category: val } : a))
                        );
                      }}
                      title="Catégorie d'application"
                    >
                      <option value="slicer">Slicer 3D</option>
                      <option value="laser">Laser / Gravure / CNC (LightBurn, xTool...)</option>
                      <option value="vector">Vecteur / PAO (Inkscape, CorelDRAW...)</option>
                      <option value="viewer">3D Builder / Visionneuse</option>
                      <option value="cad">Blender / Modélisation / CAO</option>
                      <option value="other">Autre</option>
                      <option value="system">Système Windows</option>
                    </select>

                    <div className="app-cfg-order">
                      <button
                        type="button"
                        className="dock-mini-btn"
                        disabled={idx === 0}
                        title="Monter dans la liste"
                        onClick={() => {
                          if (idx === 0) return;
                          setConfigAppsDraft((prev) => {
                            const next = [...prev];
                            const tmp = next[idx - 1];
                            next[idx - 1] = next[idx];
                            next[idx] = tmp;
                            return next;
                          });
                        }}
                      >
                        <Icon name="chevron-up" size={13} />
                      </button>
                      <button
                        type="button"
                        className="dock-mini-btn"
                        disabled={idx === configAppsDraft.length - 1}
                        title="Descendre dans la liste"
                        onClick={() => {
                          if (idx === configAppsDraft.length - 1) return;
                          setConfigAppsDraft((prev) => {
                            const next = [...prev];
                            const tmp = next[idx + 1];
                            next[idx + 1] = next[idx];
                            next[idx] = tmp;
                            return next;
                          });
                        }}
                      >
                        <Icon name="chevron-down" size={13} />
                      </button>
                    </div>
                  </div>

                  <div className="app-cfg-bottom">
                    <span
                      className={`app-cfg-status ${app.detected ? 'ok' : 'missing'}`}
                    >
                      {app.kind === 'uwp'
                        ? app.detected
                          ? 'Application Windows détectée'
                          : 'Non installé sur ce PC'
                        : app.kind === 'system_default'
                        ? 'Association Windows (.stl / .3mf)'
                        : app.detected
                        ? 'Installé'
                        : 'Chemin .exe à définir'}
                    </span>

                    <span className="app-cfg-path" title={app.target}>
                      {app.kind === 'uwp'
                        ? 'Microsoft 3D Builder (Windows Store)'
                        : app.kind === 'system_default'
                        ? 'Ouvre avec le programme par défaut configuré dans Windows'
                        : app.target || 'Aucun exécutable configuré sur cet ordinateur'}
                    </span>

                    <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexShrink: 0 }}>
                      {app.kind === 'exe' && (
                        <button
                          type="button"
                          className="btn-sm"
                          style={{ height: 23, padding: '0 8px', fontSize: 11 }}
                          onClick={() => handleBrowseAppExe(app.id)}
                        >
                          <Icon name="folder" size={12} />
                          <span>{app.target ? 'Modifier .exe...' : 'Localiser .exe...'}</span>
                        </button>
                      )}
                      {app.is_custom && (
                        <button
                          type="button"
                          className="btn-sm"
                          style={{
                            height: 23,
                            padding: '0 7px',
                            fontSize: 11,
                            color: 'var(--danger)',
                          }}
                          onClick={() =>
                            setConfigAppsDraft((prev) => prev.filter((a) => a.id !== app.id))
                          }
                          title="Supprimer cette application personnalisée"
                        >
                          <Icon name="trash" size={12} />
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              ))}
            </div>

            <div className="app-cfg-footer">
              <span style={{ fontSize: 11, color: 'var(--muted)' }}>
                Configuration mémorisée localement sur cet ordinateur ({overview.machine_name || 'PC'}).
              </span>
              <div className="btn-row">
                <button
                  type="button"
                  className="btn-sm"
                  onClick={() => setConfigModalOpen(false)}
                >
                  Annuler
                </button>
                <button type="button" className="btn-sm primary" onClick={handleSaveConfigApps}>
                  Enregistrer la liste « Ouvrir... »
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* ==================== DRAG GHOST & EXTERNAL DROP BANNER ==================== */}
      {internalDrag?.active && (
        <div
          className="drag-ghost"
          style={{ left: `${internalDrag.x}px`, top: `${internalDrag.y}px` }}
        >
          <span>{internalDrag.label}</span>
          {internalDrag.kind === 'items' && !internalDrag.hoverFolderId && (
            <span className="drag-ghost-sub">
              Tirer vers un dossier ou hors de la fenêtre (Slicer / Explorateur)
            </span>
          )}
        </div>
      )}

      {extDragTarget && (
        <div className="external-drop-banner">
          {extDragTarget.kind === 'item'
            ? `Déposer l’image pour définir l’affiche de « ${extDragTarget.name} » sur le disque / NAS`
            : extDragTarget.kind === 'folder'
            ? isSelfDraggingRef.current
              ? `Déposer pour déplacer vers le dossier « ${extDragTarget.name} »`
              : `Déposer pour importer dans le dossier « ${extDragTarget.name} » (structure conservée)`
            : 'Déposer un dossier local, un partage NAS ou un fichier .tnstl-nas (montage instantané)'}
        </div>
      )}
    </div>
  );
}

async function boot() {
  // Démo navigateur (`npm run dev` hors Tauri) : moteur simulé, jamais présent dans l'exe publié.
  if (import.meta.env.DEV && !(window as any).__TAURI_INTERNALS__) {
    await import('./dev-mock');
  }
  createRoot(document.getElementById('root')!).render(<App />);
}

void boot();
