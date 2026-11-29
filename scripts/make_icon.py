"""Icône TNSTL — charte TN v2.

Tuile Bleu TN (#0F62FE) arrondie (rayon 22 %) + cube isométrique blanc plein (≈ 78 % de la tuile).
Les arêtes du cube sont découpées dans la couleur de la tuile (pas de trait fin) : lisible à 16 px.
Sorties : src-tauri/icons/icon.png (512), 32x32.png, 128x128.png, 128x128@2x.png, icon.ico (16 → 256).
Même dessin que la tuile logo de la barre supérieure (TNLogo dans src/main.tsx).
"""
from pathlib import Path

from PIL import Image, ImageDraw

TILE = (15, 98, 254, 255)  # Bleu TN #0F62FE
WHITE = (255, 255, 255, 255)
SS = 8
ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "src-tauri" / "icons"


def draw(size: int) -> Image.Image:
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    margin = round(s * (0.02 if size <= 48 else 0.0))
    d.rounded_rectangle([margin, margin, s - 1 - margin, s - 1 - margin], radius=s * 0.22, fill=TILE)

    # Cube : hexagone régulier de 84 % de haut × 73 % de large (même géométrie que le SVG 64 px)
    u = s / 64.0
    top, bot, lx, rx = 5 * u, 59 * u, 8.6 * u, 55.4 * u
    cx, cy = s / 2, s / 2
    q = (bot - top) / 4  # quart de hauteur
    hexa = [(cx, top), (rx, top + q), (rx, bot - q), (cx, bot), (lx, bot - q), (lx, top + q)]
    d.polygon(hexa, fill=WHITE)

    # Arêtes découpées : plus épaisses aux petites tailles pour rester visibles
    w = (3.6 if size >= 64 else 4.6 if size >= 32 else 5.6) * u
    center = (cx, top + 2 * q)
    # prolongées au-delà des coins : la partie hors du cube est de la couleur de la tuile (pas d'encoche)
    ext = 0.12
    left_end = (lx + (lx - center[0]) * ext, top + q + (top + q - center[1]) * ext)
    right_end = (rx + (rx - center[0]) * ext, top + q + (top + q - center[1]) * ext)
    d.line([left_end, center, right_end], fill=TILE, width=round(w), joint="curve")
    d.line([center, (cx, bot)], fill=TILE, width=round(w))
    r = w / 2
    d.ellipse([center[0] - r, center[1] - r, center[0] + r, center[1] + r], fill=TILE)
    return img.resize((size, size), Image.LANCZOS)


def main(preview_path: str | None = None):
    ICONS.mkdir(parents=True, exist_ok=True)
    draw(512).save(ICONS / "icon.png")
    draw(32).save(ICONS / "32x32.png")
    draw(128).save(ICONS / "128x128.png")
    draw(256).save(ICONS / "128x128@2x.png")
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [draw(n) for n in sizes]
    frames[-1].save(ICONS / "icon.ico", sizes=[(n, n) for n in sizes], append_images=frames[:-1])
    if preview_path:
        pv = Image.new("RGBA", (sum(sizes) + 10 * len(sizes), 256), (238, 241, 245, 255))
        x = 0
        for f in frames:
            pv.paste(f, (x, 256 - f.height), f)
            x += f.width + 10
        pv.save(preview_path)


if __name__ == "__main__":
    import sys

    main(sys.argv[1] if len(sys.argv) > 1 else None)
