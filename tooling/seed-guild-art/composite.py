# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.6.0", "pillow==13.0.0"]
# ///
"""Bake Outdoors at the game's resolution. See README.md for layer credits."""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SOURCE = Path(__file__).resolve().parent
ART = SOURCE.parents[1] / "web/src/art"
SIZE = (800, 450)
Y, X = np.mgrid[:SIZE[1], :SIZE[0]]


def pixels(image):
    return np.asarray(image, dtype=float)


def image(array):
    return Image.fromarray(np.rint(array).clip(0, 255).astype(np.uint8))


def glow(cx, cy, rx, ry):
    return np.exp(-(((X - cx) / rx) ** 2 + ((Y - cy) / ry) ** 2))


def mask(points, feather):
    layer = Image.new("L", SIZE)
    ImageDraw.Draw(layer).polygon(points, fill=255)
    return pixels(layer.filter(ImageFilter.GaussianBlur(feather))) / 255


def overlay(scene, name):
    layer = pixels(Image.open(SOURCE / name).convert("RGBA"))
    opacity = layer[:, :, 3] / 255
    scene += (layer[:, :, :3] - scene) * opacity[:, :, None]
    return opacity


def bats(scene):
    # Each row is a separate wing pose from Caves. Fade silhouettes in
    # proportion to their distance, leaving the pale fog visible through them.
    strip = Image.open(SOURCE / "caves-bats.png")
    flock = [
        # source width and height, destination x and y, wingspan, opacity
        (40, 29, 253, 141, 32, 0.71),
        (22, 22, 285, 160, 17, 0.55),
        (21, 18, 228, 133, 17, 0.44),
        (28, 22, 250, 167, 18, 0.50),
        (22, 24, 296, 139, 12, 0.37),
    ]
    for i, (w, h, x, y, span, opacity) in enumerate(flock):
        bat = strip.crop((0, i * 29, w, i * 29 + h))
        height = round(span * h / w)
        wings = pixels(bat.resize((span, height), Image.Resampling.LANCZOS))
        patch = scene[y:y + height, x:x + span]
        patch += ([12, 23, 37] - patch) * (opacity * wings[:, :, None] / 255)


def stone(scene):
    # Use the workbench's granite grain on the arch, flagstones and boulders.
    grain = pixels(Image.open(ART / "granite.png").convert("L"))
    grain = (grain - grain.mean()) / grain.std()
    texture = np.tile(grain, (3, 3))[:SIZE[1], :SIZE[0]]
    areas = [
        [(413, 215), (523, 120), (613, 54), (703, 62), (759, 181),
         (686, 192), (684, 127), (636, 93), (598, 120), (585, 186)],
        [(515, 274), (583, 212), (679, 201), (649, 272)],
        [(304, 288), (416, 206), (545, 182), (474, 255)],
        [(0, 309), (136, 319), (235, 414), (0, 435)],
    ]
    surface = np.maximum.reduce([mask(area, 6) for area in areas])
    scene += (surface * texture)[:, :, None] * [3.9, 3.8, 3.7]


def campfire(scene):
    # Seat the Caves cooking tripod just behind the ring of stones. Keep the
    # rock shadows, not the surrounding cave floor and miners.
    fire = Image.open(SOURCE / "caves-fire.png").convert("RGB")
    fire = fire.resize((76, 76), Image.Resampling.BICUBIC)
    tripod = mask([(508, 317), (521, 271), (542, 271), (559, 317),
                   (546, 321), (524, 320)], 1.55)
    patch = scene[253:329, 493:569]
    patch += (pixels(fire) - patch) * tripod[253:329, 493:569, None]

    # Local bloom, a white-hot core, and light reflected on the ground.
    light = (0.31 * glow(532, 303, 35, 29) + 0.65 * glow(533, 308, 10, 9)
             + 0.23 * glow(533, 328, 25, 5) + 0.14 * glow(522, 344, 41, 7)
             + 0.095 * glow(530, 288, 77, 58))
    scene += (255 - scene) * light[:, :, None] * [1, 0.59, 0.21]
    scene += glow(533, 310, 8, 8)[:, :, None] * [45, 53, 86]


def atmosphere(scene, travelers):
    # Cool light through the pines, with softer edges in the shaded part
    # of the forest. Let the warm light pick out the grass by the camp.
    fog = (0.16 * glow(309, 193, 209, 143) + 0.12 * glow(430, 212, 187, 45)
           + 0.08 * glow(630, 101, 156, 82) + 0.09 * glow(268, 283, 127, 24))
    # The travelers sit on the near bank, in front of most of the mist.
    fog *= 1 - 0.82 * travelers
    scene += ([129, 162, 195] - scene) * fog[:, :, None]
    fire = glow(525, 327, 145, 70) * np.clip((Y - 310) / 34, 0, 1)
    scene += scene * fire[:, :, None] * [0.73, 0.24, -0.12]


def finish(scene):
    # Darken the near bank and pick out the cool highlights in the valley.
    scene *= (0.62 + 0.38 * glow(456, 193, 516, 261))[:, :, None]
    scene = np.interp(scene, [0, 13, 31, 67, 112, 167, 230, 255],
                      [0, 10, 29, 66, 115, 172, 240, 255])
    softened = pixels(image(scene).filter(ImageFilter.GaussianBlur(0.92)))
    focus = glow(524, 282, 181, 69) + 0.6 * glow(630, 139, 82, 81)
    scene += np.clip((scene - softened) * (0.46 * focus - 0.16)[:, :, None], -8, 17)

    # Ordered dithering on brightness alone avoids speckled color fringes.
    bayer = np.array([[0, 8, 2, 10], [12, 4, 14, 6],
                      [3, 11, 1, 9], [15, 7, 13, 5]])
    dither = (bayer[Y % 4, X % 4] - 7.5) / 16
    light = scene @ [0.24, 0.67, 0.09]
    shade = np.rint(light / 5 + 0.49 * dither) * 5
    return image(scene + (shade - light)[:, :, None])


def main():
    scene = pixels(Image.open(SOURCE / "forest.webp").convert("RGB"))
    bats(scene)
    stone(scene)
    travelers = overlay(scene, "travelers.webp")
    overlay(scene, "foreground.webp")
    atmosphere(scene, travelers)
    campfire(scene)
    result = finish(scene)
    result.save(ART / "splashes/outdoors.webp", quality=94, method=6)


if __name__ == "__main__":
    main()
