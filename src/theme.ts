// Charte TN v2 « TN Bibliothèque » — palette de base et couleurs de contraste personnalisables.
// Calculs repris de l'implémentation de référence WPF (C:\Dev\TNComments\App.xaml.cs : ApplyTheme),
// avec deux écarts voulus : le texte auto se compare au noir réellement affiché (#16181D),
// et --accent-fg (accent employé comme couleur de texte) est rapproché du texte jusqu'à 4,5:1.

export type ThemeName = 'light' | 'dark';

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface ContrastSettings {
  /** Boutons principaux & sélection ; vide = couleur du thème. */
  accent: string;
  /** Texte et icônes sur l'accent ; vide = automatique (WCAG). */
  accentText: string;
  /** Bandeau d'état ; vide = bandeau discret du thème. */
  banner: string;
}

export const EMPTY_CONTRAST: ContrastSettings = { accent: '', accentText: '', banner: '' };

export const ACCENT_SWATCHES: ReadonlyArray<readonly [string, string]> = [
  ['#0F62FE', 'Bleu TN'],
  ['#2E8B7A', 'Sarcelle'],
  ['#EA670C', 'Orange TechNapa'],
  ['#6929C4', 'Violet'],
  ['#DA1E28', 'Rouge'],
  ['#262626', 'Graphite'],
];

export const ACCENT_TEXT_SWATCHES: ReadonlyArray<readonly [string, string]> = [
  ['#FFFFFF', 'Blanc'],
  ['#16181D', 'Noir'],
];

export const BANNER_SWATCHES: ReadonlyArray<readonly [string, string]> = [
  ['#16181D', 'Noir'],
  ['#0B1F3A', 'Bleu nuit'],
  ['#0E3B36', 'Sarcelle foncé'],
  ['#3A1F0B', 'Brun'],
  ['#0F62FE', 'Bleu TN'],
  ['#E3E7ED', 'Gris clair'],
];

/** Palette de base du tableau « Couleurs » de TN-STYLE.md. */
export const BASE_PALETTE: Record<ThemeName, Record<string, string>> = {
  light: {
    bg: '#EEF1F5',
    panel: '#FFFFFF',
    panelAlt: '#F5F7FA',
    text: '#1C2430',
    muted: '#5C6878',
    cardBorder: '#E3E8EF',
    pill: '#F0F2F5',
    pillHover: '#E3E7ED',
    accent: '#0F62FE',
    banner: '#F5F7FA',
    success: '#198038',
    warning: '#EA670C',
    danger: '#DA1E28',
  },
  dark: {
    bg: '#16191E',
    panel: '#20252D',
    panelAlt: '#1B1F26',
    text: '#E6ECF5',
    muted: '#94A3B8',
    cardBorder: '#2E3744',
    pill: '#2A303A',
    pillHover: '#353C48',
    accent: '#3B82F6',
    banner: '#1B1F26',
    success: '#22C55E',
    warning: '#F97316',
    danger: '#EF4444',
  },
};

const HEX_RE = /^#?([0-9a-fA-F]{6})$/;

/** Lit « #RRGGBB » (dièse facultatif, espaces tolérés). Renvoie null si invalide ou vide. */
export function parseHex(hex: string | null | undefined): Rgb | null {
  if (!hex) return null;
  const m = HEX_RE.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

/** Normalise une saisie valide en « #RRGGBB » majuscules ; '' si invalide. */
export function normalizeHex(hex: string | null | undefined): string {
  const c = parseHex(hex);
  return c ? toHex(c) : '';
}

export function toHex(c: Rgb): string {
  const h = (v: number) => clampByte(v).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`.toUpperCase();
}

function clampByte(v: number): number {
  return Math.min(255, Math.max(0, Math.round(v)));
}

/** Mélange linéaire a → b de t (0..1), arrondi comme Math.Round de .NET sur des valeurs positives. */
export function mix(a: Rgb, b: Rgb, t: number): Rgb {
  return {
    r: clampByte(a.r + (b.r - a.r) * t),
    g: clampByte(a.g + (b.g - a.g) * t),
    b: clampByte(a.b + (b.b - a.b) * t),
  };
}

/** Luminance relative WCAG 2.x. */
export function luminance(c: Rgb): number {
  const lin = (v: number) => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}

export function contrastRatio(a: Rgb, b: Rgb): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

export const WHITE: Rgb = { r: 255, g: 255, b: 255 };
export const BLACK: Rgb = { r: 0, g: 0, b: 0 };
export const INK: Rgb = { r: 0x16, g: 0x18, b: 0x1d };

/**
 * Blanc ou noir (#16181D) selon le meilleur contraste WCAG sur la couleur donnée.
 * Compare avec le noir réellement affiché (#16181D) et non le noir pur : sinon, sur les gris
 * moyens (#777777…), le noir était choisi alors que le blanc est plus lisible.
 */
export function readableOn(bg: Rgb): Rgb {
  return contrastRatio(bg, WHITE) >= contrastRatio(bg, INK) ? WHITE : INK;
}

/**
 * Survol des boutons principaux : accent assombri de 18 % (12 % en sombre), comme la charte.
 * Si le texte posé dessus est foncé et que l'assombrissement le rend moins lisible que 4,5:1
 * (ex. Orange TechNapa avec texte noir automatique), on éclaircit l'accent du même taux à la place.
 */
export function accentHover(accent: Rgb, text: Rgb, isDark: boolean): Rgb {
  const t = isDark ? 0.12 : 0.18;
  const darker = mix(accent, BLACK, t);
  const textIsDark = luminance(text) < 0.2;
  if (!textIsDark || contrastRatio(darker, text) >= Math.min(MIN_TEXT_CONTRAST, contrastRatio(accent, text))) {
    return darker;
  }
  return mix(accent, WHITE, t);
}

/** En dessous de ce contraste avec le panneau, un aplat d'accent reçoit un filet. */
export const EDGE_MIN_CONTRAST = 1.6;

/** Seuil WCAG AA pour du texte courant. */
export const MIN_TEXT_CONTRAST = 4.5;

/**
 * Accent utilisé comme couleur de texte (élément actif, liens) : garde la teinte,
 * mais se rapproche de la couleur du texte du thème jusqu'à 4,5:1 sur chaque fond donné.
 * Ex. Graphite #262626 en thème sombre devient un gris clair lisible.
 */
export function readableAccent(accent: Rgb, backgrounds: Rgb[], text: Rgb): Rgb {
  const ok = (c: Rgb) => backgrounds.every((b) => contrastRatio(c, b) >= MIN_TEXT_CONTRAST);
  if (ok(accent)) return accent;
  for (let t = 0.05; t < 1; t += 0.05) {
    const c = mix(accent, text, t);
    if (ok(c)) return c;
  }
  return text;
}

/**
 * Variables CSS finales pour un thème et des couleurs de contraste.
 * Toutes les valeurs sont des « #RRGGBB », sauf --accent-edge qui peut valoir « transparent ».
 */
export function computeThemeVars(theme: ThemeName, s: ContrastSettings): Record<string, string> {
  const base = BASE_PALETTE[theme];
  const isDark = theme === 'dark';
  const panel = parseHex(base.panel)!;
  const accent = parseHex(s.accent) ?? parseHex(base.accent)!;
  const forcedAccentText = parseHex(s.accentText);
  const accentText = forcedAccentText ?? readableOn(accent);

  const soft = mix(panel, accent, isDark ? 0.28 : 0.13);
  const hover = accentHover(accent, accentText, isDark);
  const vars: Record<string, string> = {
    '--accent': toHex(accent),
    '--accent-hover': toHex(hover),
    '--accent-soft': toHex(soft),
    '--accent-text': toHex(accentText),
    '--accent-fg': toHex(readableAccent(accent, [panel, soft], parseHex(base.text)!)),
    // Filet des aplats d'accent (bouton principal, tuile logo) quand l'accent se confond avec le panneau
    '--accent-edge':
      contrastRatio(accent, panel) >= EDGE_MIN_CONTRAST ? 'transparent' : toHex(mix(accent, parseHex(base.text)!, 0.35)),
  };

  const banner = parseHex(s.banner);
  if (banner) {
    const lightBanner = readableOn(banner) !== WHITE;
    const text = lightBanner ? parseHex('#1C2430')! : WHITE;
    const shift = lightBanner ? BLACK : WHITE;
    vars['--banner'] = toHex(banner);
    vars['--banner-text'] = toHex(text);
    vars['--banner-muted'] = toHex(mix(text, banner, 0.3));
    vars['--banner-border'] = toHex(mix(banner, shift, 0.1));
    vars['--banner-btn-hover'] = toHex(mix(banner, shift, 0.12));
  } else {
    const def = parseHex(base.banner)!;
    vars['--banner'] = toHex(def);
    vars['--banner-text'] = base.text.toUpperCase();
    vars['--banner-muted'] = base.muted.toUpperCase();
    vars['--banner-border'] = base.cardBorder.toUpperCase();
    vars['--banner-btn-hover'] = toHex(mix(def, isDark ? WHITE : BLACK, 0.12));
  }
  return vars;
}

/** Applique les variables calculées sur <html>. */
export function applyThemeVars(theme: ThemeName, s: ContrastSettings, el: HTMLElement = document.documentElement) {
  const vars = computeThemeVars(theme, s);
  for (const [k, v] of Object.entries(vars)) el.style.setProperty(k, v);
}

const STORAGE_KEY = 'tnstl_contrast_v2';

export function loadContrast(): ContrastSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...EMPTY_CONTRAST };
    const o = JSON.parse(raw) as Partial<Record<'AccentColor' | 'AccentTextColor' | 'BannerColor', string>>;
    return {
      accent: normalizeHex(o.AccentColor),
      accentText: normalizeHex(o.AccentTextColor),
      banner: normalizeHex(o.BannerColor),
    };
  } catch {
    return { ...EMPTY_CONTRAST };
  }
}

export function saveContrast(s: ContrastSettings) {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        AccentColor: normalizeHex(s.accent),
        AccentTextColor: normalizeHex(s.accentText),
        BannerColor: normalizeHex(s.banner),
      })
    );
  } catch {
    /* stockage indisponible : réglage gardé pour la session */
  }
}
