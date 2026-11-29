// Fenêtre « Paramètres » — charte TN v2 : thème, couleurs de contraste (aperçu immédiat), interface.
import React from 'react';
import {
  ACCENT_SWATCHES,
  ACCENT_TEXT_SWATCHES,
  BANNER_SWATCHES,
  EMPTY_CONTRAST,
  normalizeHex,
  parseHex,
  type ContrastSettings,
} from './theme';

interface Props {
  theme: 'light' | 'dark';
  onThemeChange: (t: 'light' | 'dark') => void;
  draft: ContrastSettings;
  onDraftChange: (d: ContrastSettings) => void;
  showRibbon: boolean;
  onShowRibbonChange: (v: boolean) => void;
  onOpenExternalApps: () => void;
  onCancel: () => void;
  onSave: () => void;
}

function ColorRow({
  label,
  hint,
  swatches,
  value,
  onChange,
  emptyLabel,
}: {
  label: string;
  hint: string;
  swatches: ReadonlyArray<readonly [string, string]>;
  value: string;
  onChange: (v: string) => void;
  emptyLabel: string;
}) {
  const [text, setText] = React.useState(value);
  React.useEffect(() => setText(value), [value]);
  const invalid = text.trim() !== '' && !parseHex(text);
  const current = normalizeHex(value);
  return (
    <div className="settings-color-row">
      <div className="settings-color-label">
        <span>{label}</span>
        <small>{hint}</small>
      </div>
      <div className="settings-swatches">
        <button
          type="button"
          className={`swatch swatch-auto ${current === '' ? 'active' : ''}`}
          title={emptyLabel}
          onClick={() => {
            setText('');
            onChange('');
          }}
        >
          Auto
        </button>
        {swatches.map(([hex, name]) => (
          <button
            key={hex}
            type="button"
            className={`swatch ${current === hex ? 'active' : ''} ${hex === '#FFFFFF' || hex === '#E3E7ED' ? 'light' : ''}`}
            style={{ background: hex }}
            title={`${name} (${hex})`}
            aria-label={name}
            onClick={() => {
              setText(hex);
              onChange(hex);
            }}
          />
        ))}
        <input
          type="text"
          className={`settings-hex ${invalid ? 'invalid' : ''}`}
          value={text}
          placeholder="#RRGGBB"
          maxLength={7}
          spellCheck={false}
          onChange={(e) => {
            const v = e.target.value;
            setText(v);
            if (v.trim() === '') onChange('');
            else if (parseHex(v)) onChange(normalizeHex(v));
          }}
          title={invalid ? 'Format attendu : #RRGGBB' : 'Couleur au format #RRGGBB ; vide = automatique'}
        />
      </div>
    </div>
  );
}

export function SettingsDialog(p: Props) {
  const downOnBackdrop = React.useRef(false);
  const set = (k: keyof ContrastSettings) => (v: string) => p.onDraftChange({ ...p.draft, [k]: v });

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(e) => {
        downOnBackdrop.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (downOnBackdrop.current && e.target === e.currentTarget) p.onCancel();
        downOnBackdrop.current = false;
      }}
    >
      <div className="modal-dialog settings-modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span className="modal-title">Paramètres</span>
          <button type="button" className="dock-mini-btn" onClick={p.onCancel} title="Fermer (Échap)">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        </div>

        <section className="settings-block">
          <div className="settings-block-head">
            <h3>Thème</h3>
          </div>
          <div className="segmented">
            <button
              type="button"
              className={`seg-btn ${p.theme === 'light' ? 'active' : ''}`}
              onClick={() => p.onThemeChange('light')}
            >
              Clair
            </button>
            <button
              type="button"
              className={`seg-btn ${p.theme === 'dark' ? 'active' : ''}`}
              onClick={() => p.onThemeChange('dark')}
            >
              Sombre
            </button>
          </div>
        </section>

        <section className="settings-block">
          <div className="settings-block-head">
            <h3>Apparence — couleurs de contraste</h3>
            <button type="button" className="btn-sm" onClick={() => p.onDraftChange({ ...EMPTY_CONTRAST })}>
              Couleurs par défaut
            </button>
          </div>
          <p className="settings-note">
            Aperçu immédiat. Format #RRGGBB ; vide = couleur du thème. Le texte passe automatiquement en blanc ou
            en noir pour rester lisible.
          </p>
          <ColorRow
            label="Boutons principaux & sélection"
            hint="Accent"
            swatches={ACCENT_SWATCHES}
            value={p.draft.accent}
            onChange={set('accent')}
            emptyLabel="Couleur du thème"
          />
          <ColorRow
            label="Texte et icônes sur l'accent"
            hint="Vide = automatique (contraste)"
            swatches={ACCENT_TEXT_SWATCHES}
            value={p.draft.accentText}
            onChange={set('accentText')}
            emptyLabel="Automatique selon le contraste"
          />
          <ColorRow
            label="Bandeau de contraste"
            hint="Vide = bandeau discret"
            swatches={BANNER_SWATCHES}
            value={p.draft.banner}
            onChange={set('banner')}
            emptyLabel="Bandeau discret du thème"
          />
          <div className="settings-preview" aria-hidden="true">
            <span className="settings-preview-banner">
              <span className="banner-dot" /> Bandeau d'état
            </span>
            <span className="primary-btn small">Bouton principal</span>
            <span className="settings-preview-sel">Élément sélectionné</span>
          </div>
        </section>

        <section className="settings-block">
          <div className="settings-block-head">
            <h3>Interface</h3>
          </div>
          <label className="settings-check">
            <input
              type="checkbox"
              checked={p.showRibbon}
              onChange={(e) => p.onShowRibbonChange(e.target.checked)}
            />
            <span>
              Afficher le ruban d'outils (ancienne mise en page)
              <small>Toutes ses actions restent disponibles sans lui : barre supérieure, bandeau, barre de sélection et clic droit.</small>
            </span>
          </label>
          <button type="button" className="btn-sm" onClick={p.onOpenExternalApps}>
            Applications externes (« Ouvrir… »)…
          </button>
        </section>

        <div className="modal-footer">
          <button type="button" className="btn-secondary" onClick={p.onCancel}>
            Annuler
          </button>
          <button type="button" className="primary-btn" onClick={p.onSave}>
            OK
          </button>
        </div>
      </div>
    </div>
  );
}
