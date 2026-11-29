// Test de ce qui ne doit pas casser : couleurs de contraste de la charte TN v2.
// Lancer : node --test tests/   (Node ≥ 23.6, types TypeScript retirés nativement)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  BASE_PALETTE,
  computeThemeVars,
  contrastRatio,
  mix,
  normalizeHex,
  parseHex,
  readableOn,
  toHex,
  WHITE,
  INK,
  BLACK,
  type Rgb,
} from '../src/theme.ts';

const SAMPLES = [
  '#0F62FE', '#2E8B7A', '#EA670C', '#6929C4', '#DA1E28', '#262626',
  '#16181D', '#0B1F3A', '#0E3B36', '#3A1F0B', '#E3E7ED', '#FFFFFF', '#000000',
  '#777777', '#808080', '#FFFF00', '#00FF00', '#3B82F6',
];

function rng(seed: number) {
  return () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
}

test('texte automatique : toujours blanc ou noir, et jamais le moins lisible des deux', () => {
  const r = rng(42);
  const colors: Rgb[] = SAMPLES.map((h) => parseHex(h)!);
  for (let i = 0; i < 2000; i++) {
    colors.push({ r: Math.floor(r() * 256), g: Math.floor(r() * 256), b: Math.floor(r() * 256) });
  }
  for (const c of colors) {
    const t = readableOn(c);
    assert.ok(t === WHITE || t === INK, `${toHex(c)} → ${toHex(t)}`);
    const other = t === WHITE ? INK : WHITE;
    assert.ok(contrastRatio(c, t) >= contrastRatio(c, other), `${toHex(c)} : choix moins lisible`);
  }
});

test('cas de la charte : Bleu TN → blanc, Orange TechNapa → noir (auto), gris clair → noir', () => {
  assert.equal(toHex(readableOn(parseHex('#0F62FE')!)), '#FFFFFF');
  assert.equal(toHex(readableOn(parseHex('#EA670C')!)), '#16181D');
  assert.equal(toHex(readableOn(parseHex('#E3E7ED')!)), '#16181D');
  assert.equal(toHex(readableOn(parseHex('#16181D')!)), '#FFFFFF');
});

test('texte forcé : orange + blanc reste blanc', () => {
  const v = computeThemeVars('light', { accent: '#EA670C', accentText: '#FFFFFF', banner: '' });
  assert.equal(v['--accent-text'], '#FFFFFF');
});

test('teintes dérivées : survol 18 % (clair) / 12 % (sombre), accent doux 13 % / 28 %', () => {
  for (const hex of SAMPLES) {
    const a = parseHex(hex)!;
    const light = computeThemeVars('light', { accent: hex, accentText: '', banner: '' });
    const dark = computeThemeVars('dark', { accent: hex, accentText: '', banner: '' });
    // Survol = assombri 18 % / 12 % ; éclairci du même taux seulement si le texte foncé y perdrait sa lisibilité
    assert.ok([toHex(mix(a, BLACK, 0.18)), toHex(mix(a, WHITE, 0.18))].includes(light['--accent-hover']));
    assert.ok([toHex(mix(a, BLACK, 0.12)), toHex(mix(a, WHITE, 0.12))].includes(dark['--accent-hover']));
    if (light['--accent-text'] === '#FFFFFF') assert.equal(light['--accent-hover'], toHex(mix(a, BLACK, 0.18)));
    assert.equal(light['--accent-soft'], toHex(mix(parseHex(BASE_PALETTE.light.panel)!, a, 0.13)));
    assert.equal(dark['--accent-soft'], toHex(mix(parseHex(BASE_PALETTE.dark.panel)!, a, 0.28)));
  }
  // Valeur de référence calculée à la main : #0F62FE assombri de 18 % = (12, 80, 208)
  assert.equal(computeThemeVars('light', { accent: '#0F62FE', accentText: '', banner: '' })['--accent-hover'], '#0C50D0');
});

test('bandeau : défaut discret = PanelAlt + texte du thème ; personnalisé = texte auto + filet décalé de 10 %', () => {
  const def = computeThemeVars('light', { accent: '', accentText: '', banner: '' });
  assert.equal(def['--banner'], '#F5F7FA');
  assert.equal(def['--banner-text'], '#1C2430');
  assert.equal(def['--banner-border'], '#E3E8EF');
  const night = computeThemeVars('light', { accent: '', accentText: '', banner: '#0B1F3A' });
  assert.equal(night['--banner-text'], '#FFFFFF');
  assert.equal(night['--banner-border'], toHex(mix(parseHex('#0B1F3A')!, WHITE, 0.1)));
  const grey = computeThemeVars('dark', { accent: '', accentText: '', banner: '#E3E7ED' });
  assert.equal(grey['--banner-text'], '#1C2430');
  assert.equal(grey['--banner-btn-hover'], toHex(mix(parseHex('#E3E7ED')!, BLACK, 0.12)));
});

test('saisie : seul #RRGGBB est accepté, vide = couleur du thème', () => {
  assert.equal(normalizeHex(' 0f62fe '), '#0F62FE');
  assert.equal(normalizeHex('#0F62F'), '');
  assert.equal(normalizeHex('#GGGGGG'), '');
  assert.equal(normalizeHex('red'), '');
  const v = computeThemeVars('light', { accent: 'pas une couleur', accentText: '#12', banner: 'x' });
  assert.equal(v['--accent'], '#0F62FE');
  assert.equal(v['--accent-text'], '#FFFFFF');
  assert.equal(v['--banner'], '#F5F7FA');
});

test('toutes les valeurs produites sont des #RRGGBB valides', () => {
  const r = rng(7);
  for (let i = 0; i < 300; i++) {
    const h = () => toHex({ r: Math.floor(r() * 256), g: Math.floor(r() * 256), b: Math.floor(r() * 256) });
    for (const theme of ['light', 'dark'] as const) {
      const v = computeThemeVars(theme, { accent: h(), accentText: i % 3 ? '' : h(), banner: i % 2 ? h() : '' });
      for (const [k, val] of Object.entries(v)) {
        if (k === '--accent-edge' && val === 'transparent') continue;
        assert.match(val, /^#[0-9A-F]{6}$/, `${k}=${val}`);
      }
    }
  }
});

test("accent employé comme texte : au moins 4,5:1 sur le panneau et l'accent doux, dans les deux thèmes", () => {
  const r = rng(99);
  const accents = [...SAMPLES];
  for (let i = 0; i < 400; i++) {
    accents.push(toHex({ r: Math.floor(r() * 256), g: Math.floor(r() * 256), b: Math.floor(r() * 256) }));
  }
  for (const theme of ['light', 'dark'] as const) {
    const panel = parseHex(BASE_PALETTE[theme].panel)!;
    for (const a of accents) {
      const v = computeThemeVars(theme, { accent: a, accentText: '', banner: '' });
      const fg = parseHex(v['--accent-fg'])!;
      assert.ok(contrastRatio(fg, panel) >= 4.5, `${theme} ${a} → ${v['--accent-fg']} sur panneau`);
      assert.ok(contrastRatio(fg, parseHex(v['--accent-soft'])!) >= 4.5, `${theme} ${a} → ${v['--accent-fg']} sur accent doux`);
    }
  }
  // Graphite en sombre (cas signalé) : devient clair
  const g = computeThemeVars('dark', { accent: '#262626', accentText: '', banner: '' });
  assert.ok(luminanceOf(g['--accent-fg']) > 0.2, 'graphite en sombre doit devenir clair');
});

function luminanceOf(hex: string) {
  const c = parseHex(hex)!;
  const lin = (v: number) => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}

test("filet d'accent : transparent si l'accent se détache du panneau, visible sinon", () => {
  assert.equal(computeThemeVars('light', { accent: '#0F62FE', accentText: '', banner: '' })['--accent-edge'], 'transparent');
  const g = computeThemeVars('dark', { accent: '#262626', accentText: '', banner: '' });
  assert.notEqual(g['--accent-edge'], 'transparent');
  const panel = parseHex(BASE_PALETTE.dark.panel)!;
  assert.ok(contrastRatio(parseHex(g['--accent-edge'])!, panel) > contrastRatio(parseHex('#262626')!, panel));
});

test("survol du bouton principal : le texte garde au moins 4,5:1 (ou ce qu'il avait déjà sur l'accent)", () => {
  const r = rng(5);
  const accents = [...SAMPLES];
  for (let i = 0; i < 400; i++) {
    accents.push(toHex({ r: Math.floor(r() * 256), g: Math.floor(r() * 256), b: Math.floor(r() * 256) }));
  }
  for (const theme of ['light', 'dark'] as const) {
    for (const a of accents) {
      const v = computeThemeVars(theme, { accent: a, accentText: '', banner: '' });
      const text = parseHex(v['--accent-text'])!;
      const onHover = contrastRatio(parseHex(v['--accent-hover'])!, text);
      const onAccent = contrastRatio(parseHex(a)!, text);
      assert.ok(onHover >= Math.min(4.5, onAccent) - 1e-9, `${theme} ${a} : ${onHover.toFixed(2)}:1 au survol`);
    }
  }
  // Cas signalé : Orange TechNapa, texte noir automatique
  const o = computeThemeVars('light', { accent: '#EA670C', accentText: '', banner: '' });
  assert.ok(contrastRatio(parseHex(o['--accent-hover'])!, INK) >= 4.5);
});
