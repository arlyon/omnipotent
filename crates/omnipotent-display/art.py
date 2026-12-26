"""Repack the existing Field Archive illustrations and Red Hat Display for firmware.
Run with Python + Pillow only when changing artwork, not during Cargo builds.
"""

from itertools import groupby
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

here = Path(__file__).resolve().parent
root = here.parents[1]
icons = bytearray()
for path in sorted((root / 'docs/assets/field-archive/screens').glob('??-*/screen.png')):
    with Image.open(path) as image:
        icon = image.crop((7, 29, 98, 107)).resize((72, 64), Image.Resampling.NEAREST)
        pixels = icon.tobytes()
        for y in range(64):
            row = bytearray()
            for ink, run in groupby(pixels[y * 72:(y + 1) * 72]):
                length = len(list(run))
                while length:
                    n = min(length, 64)
                    row.append(ink << 6 | (n - 1))
                    length -= n
            icons.append(len(row))
            icons.extend(row)
(here / 'src/icons.bin').write_bytes(icons)

# Uppercase and punctuation through underscore. Two bytes per row, no antialiasing.
font = ImageFont.truetype(str(root / 'assets/fonts/RedHatDisplay-SemiBold.otf'), 14)
glyphs = bytearray()
for code in range(32, 96):
    image = Image.new('L', (16, 14))
    ImageDraw.Draw(image).text((0, 11), chr(code), font=font, anchor='ls', fill=255)
    bounds = image.getbbox()
    if bounds and bounds[2] >= 16:
        raise ValueError(chr(code))
    glyphs.append(round(font.getlength(chr(code))) + 1)
    glyphs.extend(image.point([0] * 100 + [255] * 156, mode='1').tobytes())
(here / 'src/glyphs.bin').write_bytes(glyphs)
