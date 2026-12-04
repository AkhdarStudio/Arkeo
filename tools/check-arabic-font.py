"""Validate the bundled font and render a real HarfBuzz/FreeType specimen (not an app screenshot).

Developer-only dependencies: fonttools, uharfbuzz, freetype-py, Pillow, PyYAML.
Run from the repository root: python tools/check-arabic-font.py
Output is scratch data under .arena/, never a shipped asset.
"""
from pathlib import Path
import unicodedata

import freetype
import uharfbuzz as hb
import yaml
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
FONTS = ROOT / "crates/ui/assets/fonts"
OUT = ROOT / ".arena/arabic-font-preview.png"
SAMPLES = ["الإعدادات", "الملفات والمجلدات", "نسخ ونقل وحذف", "اللغة العربية", "١٢٣٤٥٦٧٨٩٠"]


def shape(data, text, scale):
    font = hb.Font(hb.Face(data))
    font.scale = (scale, scale)
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(font, buf)
    assert all(g.codepoint for g in buf.glyph_infos), f"Missing shaped glyph: {text}"
    return buf.glyph_infos, buf.glyph_positions


def render(image, path, text, size, right, baseline):
    data = path.read_bytes()
    infos, positions = shape(data, text, size * 64)
    face = freetype.Face(str(path))
    face.set_pixel_sizes(0, size)
    x = right - sum(p.x_advance for p in positions) / 64
    for info, pos in zip(infos, positions):
        face.load_glyph(info.codepoint, freetype.FT_LOAD_RENDER)
        glyph = face.glyph
        bitmap = glyph.bitmap
        if bitmap.width and bitmap.rows:
            # Respect FreeType's row stride, even if it differs from bitmap width.
            pixels = bytes(bitmap.buffer)
            rows = b"".join(pixels[y * bitmap.pitch:y * bitmap.pitch + bitmap.width]
                            for y in range(bitmap.rows))
            mask = Image.frombytes("L", (bitmap.width, bitmap.rows), rows)
            at = (round(x + pos.x_offset / 64 + glyph.bitmap_left),
                  round(baseline - pos.y_offset / 64 - glyph.bitmap_top))
            image.paste((28, 38, 34), at, mask)
        x += pos.x_advance / 64


def main():
    chars = set()
    for path in (ROOT / "crates").glob("*/locales/*.yml"):
        for message in yaml.safe_load(path.read_text()).values():
            if isinstance(message, dict):
                chars.update(c for c in message.get("ar", "")
                             if "ARABIC" in unicodedata.name(c, ""))
    image = Image.new("RGB", (1100, 690), (246, 248, 246))
    draw = ImageDraw.Draw(image)
    draw.text((35, 25), "Noto Sans Arabic | real HarfBuzz + FreeType rendering | NOT an app screenshot", fill="black")
    y = 75
    for style, weight in [("Regular", 400), ("SemiBold", 600)]:
        path = FONTS / f"NotoSansArabic-{style}.ttf"
        font = TTFont(path)
        assert font["OS/2"].usWeightClass == weight
        assert font["name"].getDebugName(1) == "Noto Sans Arabic"
        assert not chars.difference(map(chr, font.getBestCmap())), "Arabic coverage missing"
        for text in SAMPLES:
            shape(path.read_bytes(), text, font["head"].unitsPerEm)
        # Connected Arabic must use contextual glyphs, not isolated letter outlines.
        alone, _ = shape(path.read_bytes(), "س", 1000)
        joined, _ = shape(path.read_bytes(), "سسس", 1000)
        assert any(g.codepoint != alone[0].codepoint for g in joined), "Joining did not occur"
        draw.text((35, y), f"{style} ({weight}) | sizes shown at 2x for inspection", fill="black")
        for size in [12, 14, 16]:
            y += 72
            draw.text((35, y - 20), f"UI {size}px", fill="black")
            # Match GPUI's centered ascent/descent baseline in a 1.5em line box.
            metrics = font["hhea"]
            upm = font["head"].unitsPerEm
            offset = (size * 1.5 - size * (metrics.ascent - metrics.descent) / upm) / 2
            baseline = y - size + 2 * (offset + size * metrics.ascent / upm)
            render(image, path, "الإعدادات والملفات والمجلدات", size * 2, 1030, baseline)
        y += 60
        print(f"PASS {style}: Arabic translation coverage ({len(chars)} characters), shaping and joining")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    image.save(OUT)
    print(f"Font specimen: {OUT}")


if __name__ == "__main__":
    main()
