import React, { useEffect, useRef, useState } from 'react';

export interface Preview2DProps {
  itemId: string;
  ext: string;
  family: string;
  posterVersion: number;
  theme: 'light' | 'dark';
  compact?: boolean;
}

type BgMode = 'studio' | 'checker' | 'dark';

export const Preview2D: React.FC<Preview2DProps> = ({
  itemId,
  ext,
  posterVersion,
  theme,
  compact = false,
}) => {
  const stageRef = useRef<HTMLDivElement | null>(null);
  const [zoom, setZoom] = useState<number>(1);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [bgMode, setBgMode] = useState<BgMode>(theme === 'dark' ? 'dark' : 'studio');
  const [dragging, setDragging] = useState(false);
  const dragStartRef = useRef<{ x: number; y: number; px: number; py: number }>({
    x: 0,
    y: 0,
    px: 0,
    py: 0,
  });

  useEffect(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, [itemId, posterVersion]);

  useEffect(() => {
    setBgMode((prev) => (prev === 'checker' ? 'checker' : theme === 'dark' ? 'dark' : 'studio'));
  }, [theme]);

  const extLow = ext.toLowerCase();
  const isPdf = extLow === 'pdf';
  const isGeneratedVector = ['dxf', 'dxg', 'gcode', 'nc', 'tap', 'cnc'].includes(extLow);
  const isDirectRaw = ['svg', 'png', 'jpg', 'jpeg', 'webp', 'bmp'].includes(extLow);

  const srcUrl = isPdf
    ? `http://tnstl.localhost/raw?id=${encodeURIComponent(itemId)}&v=${posterVersion}#toolbar=1&navpanes=0&view=Fit`
    : isGeneratedVector
      ? `http://tnstl.localhost/vector2d?id=${encodeURIComponent(itemId)}&v=${posterVersion}`
      : isDirectRaw
        ? `http://tnstl.localhost/raw?id=${encodeURIComponent(itemId)}&v=${posterVersion}`
        : `http://tnstl.localhost/poster?id=${encodeURIComponent(itemId)}&v=${posterVersion}`;

  const resetView = () => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (isPdf) return;
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.16 : 1 / 1.16;
    setZoom((z) => Math.min(18, Math.max(0.25, Number((z * factor).toFixed(3)))));
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (isPdf || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    dragStartRef.current = {
      x: e.clientX,
      y: e.clientY,
      px: pan.x,
      py: pan.y,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    const dx = e.clientX - dragStartRef.current.x;
    const dy = e.clientY - dragStartRef.current.y;
    setPan({
      x: dragStartRef.current.px + dx,
      y: dragStartRef.current.py + dy,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    setDragging(false);
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
  };

  if (isPdf) {
    return (
      <div className={`viewer3d-wrap preview2d-wrap ${compact ? 'compact' : 'full'}`}>
        <iframe className="preview2d-pdf" src={srcUrl} title="Aperçu PDF" />
      </div>
    );
  }

  return (
    <div
      ref={stageRef}
      className={`viewer3d-wrap preview2d-wrap bg-${bgMode} ${compact ? 'compact' : 'full'} ${
        dragging ? 'is-panning' : ''
      }`}
      onWheel={handleWheel}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onDoubleClick={resetView}
    >
      <div
        className="preview2d-canvas"
        style={{
          transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})`,
        }}
      >
        <img
          src={srcUrl}
          alt=""
          draggable={false}
          className="preview2d-img"
        />
      </div>

      <div
        className="viewer3d-toolbar preview2d-toolbar"
        onPointerDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <button
          type="button"
          className="v3d-btn"
          title="Zoom arrière"
          onClick={() => setZoom((z) => Math.max(0.25, Number((z / 1.25).toFixed(2))))}
        >
          −
        </button>
        <span className="preview2d-zoom-lbl">{Math.round(zoom * 100)}%</span>
        <button
          type="button"
          className="v3d-btn"
          title="Zoom avant"
          onClick={() => setZoom((z) => Math.min(18, Number((z * 1.25).toFixed(2))))}
        >
          +
        </button>
        <button
          type="button"
          className="v3d-btn"
          title="Ajuster à la vue (double-clic)"
          onClick={resetView}
        >
          Ajuster
        </button>
        <button
          type="button"
          className={`v3d-btn ${bgMode === 'checker' ? 'active' : ''}`}
          title="Basculer le fond (Studio / Damier transparence / Sombre)"
          onClick={() =>
            setBgMode((m) => (m === 'studio' ? 'checker' : m === 'checker' ? 'dark' : 'studio'))
          }
        >
          {bgMode === 'checker' ? 'Damier' : bgMode === 'dark' ? 'Sombre' : 'Clair'}
        </button>
      </div>
    </div>
  );
};
