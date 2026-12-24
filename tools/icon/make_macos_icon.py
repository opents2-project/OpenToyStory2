"""Makes the macOS app icon: the OpenToyStory2 token on a rounded-square tile, as macOS
apps since Big Sur have them.

    python tools/icon/make_macos_icon.py

Reads assets/icon/opents2-1024.png (made by make_icon.py) and writes
assets/icon/opents2-macos-1024.png, which tools/macos/build-app.sh turns into the app's
AppIcon.icns and the launcher shows in the Dock on macOS. Needs Pillow.

The tile follows Apple's icon grid: an 824-pixel rounded square centred on the 1024-pixel
canvas (100 pixels of margin for the drop shadow), corners about 22.5% of its side.
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ICONS = Path(__file__).resolve().parents[2] / "assets" / "icon"
CANVAS = 1024
TILE = 824
RADIUS = 185
# The token's share of the tile's side.
ART = 0.80
# Tile colours, top to bottom: a deep space blue, so the token's yellow and orange stand out.
TOP = (52, 64, 120)
BOTTOM = (14, 18, 44)
# Drawn this many times larger, then scaled down, for smooth edges.
SS = 4


def tile_mask(size, ss=SS):
    """The rounded square's alpha, antialiased."""
    big = Image.new("L", (size * ss, size * ss), 0)
    ImageDraw.Draw(big).rounded_rectangle((0, 0, size * ss - 1, size * ss - 1), RADIUS * ss, fill=255)
    return big.resize((size, size), Image.LANCZOS)


def gradient(size):
    g = Image.new("RGB", (1, size))
    for y in range(size):
        t = y / (size - 1)
        g.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)))
    return g.resize((size, size))


def main():
    token = Image.open(ICONS / "opents2-1024.png").convert("RGBA")
    mask = tile_mask(TILE)
    off = (CANVAS - TILE) // 2

    out = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    # Soft shadow under the tile, a little below it.
    shadow = Image.new("L", (CANVAS, CANVAS), 0)
    shadow.paste(mask, (off, off + 12))
    shadow = shadow.filter(ImageFilter.GaussianBlur(14)).point(lambda a: a * 50 // 100)
    out.paste((0, 0, 0, 255), (0, 0), shadow)

    tile = gradient(TILE).convert("RGBA")
    # A faint light rim at the top edge.
    rim = Image.new("L", (TILE, TILE), 0)
    ImageDraw.Draw(rim).rounded_rectangle((2, 2, TILE - 3, TILE - 3), RADIUS - 2, outline=40, width=4)
    rim = ImageChops.multiply(rim, gradient(TILE).convert("L").point(lambda v: 255 - v))
    tile.paste((255, 255, 255, 255), (0, 0), rim)

    art = round(TILE * ART)
    t = token.resize((art, art), Image.LANCZOS)
    tile.alpha_composite(t, ((TILE - art) // 2, (TILE - art) // 2))
    tile.putalpha(ImageChops.multiply(tile.getchannel("A"), mask))
    out.alpha_composite(tile, (off, off))

    out.save(ICONS / "opents2-macos-1024.png")
    print("wrote", ICONS / "opents2-macos-1024.png")


if __name__ == "__main__":
    main()
