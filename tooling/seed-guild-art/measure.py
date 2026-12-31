# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.6.0", "pillow==13.0.0"]
# ///
"""Compare the six Shattered Pixel Dungeon portraits with the finished Outdoors WebP."""

import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUTDOORS = Path(__file__).resolve().parents[2] / "web/src/art/splashes/outdoors.webp"

# Manually marked crown, eye, chin, belt (y), head width and projected hand
# length in pixels. Ignore topknots, hoods and beards. The covered chin on
# Rogue and the crown under Huntress's hood are estimates.
# fmt: off
LANDMARKS = {
    "warrior": (20, 50, 81, 175, 44, 38),
    "rogue": (23, 49, 79, 160, 43, 34),
    "cleric": (26, 55, 86, 183, 45, 33),
    "mage": (22, 49, 81, 193, 42, 33),
    "duelist": (21, 50, 80, 178, 43, 32),
    "huntress": (26, 54, 83, 187, 42, 32),
    "first scout": (230, 251, 262, 297, 33, 12),
    "first guard": (213, 239, 257, 301, 44, 18),
    "camp rogue": (214, 230, 243, 285, 24, 20),
    "camp warrior": (206, 228, 239, 291, 30, 21),
}

# Native x,y pairs around the same materials. Faces include eyes and brow.
# At camp the masks follow the rotated faces and the foreshortened garments.
SWATCHES = {
    "warrior": {
        "face": (381, 40, 393, 37, 402, 39, 414, 37, 418, 47, 415, 58, 405, 69, 396, 71, 383, 59),
        "hair": (379, 30, 389, 23, 394, 25, 398, 22, 414, 26, 418, 34, 404, 35, 382, 37),
        "metal": (328, 112, 336, 100, 359, 96, 369, 99, 380, 120, 357, 136, 352, 151, 340, 145, 331, 132),
        "leather": (348, 173, 365, 166, 386, 172, 380, 202, 354, 199),
    },
    "rogue": {
        "face": (411, 34, 421, 32, 427, 37, 429, 52, 421, 54, 408, 57, 399, 59, 400, 43),
        "hair": (390, 37, 399, 28, 409, 25, 423, 29, 410, 35, 402, 45, 392, 48),
        "leather": (384, 117, 419, 129, 445, 127, 457, 163, 448, 193, 412, 189, 385, 164),
        "cloth": (391, 62, 423, 54, 428, 61, 417, 85, 406, 79, 392, 69),
    },
    "cleric": {
        "face": (396, 48, 403, 41, 414, 43, 422, 55, 420, 69, 414, 79, 404, 82, 396, 74, 391, 61),
        "hair": (395, 39, 403, 29, 415, 30, 424, 36, 426, 50, 412, 38, 403, 38),
        "leather": (440, 183, 463, 193, 449, 222, 425, 214),
        "metal": (430, 103, 446, 91, 465, 93, 478, 110, 482, 141, 473, 150, 456, 150, 448, 127, 431, 119),
    },
    "mage": {
        "face": (381, 40, 398, 34, 408, 38, 411, 56, 403, 69, 393, 72, 384, 65, 378, 50),
        "hair": (375, 41, 379, 31, 392, 23, 403, 25, 410, 32, 412, 43, 402, 34, 390, 33),
        "cloth": (373, 129, 381, 113, 400, 110, 411, 116, 424, 158, 425, 181, 369, 180),
    },
    "duelist": {
        "face": (385, 43, 393, 38, 403, 38, 410, 47, 409, 64, 399, 76, 390, 75, 381, 64, 381, 47),
        "hair": (374, 45, 378, 31, 385, 24, 400, 22, 412, 29, 416, 46, 404, 35, 389, 34, 380, 46),
        "leather": (339, 104, 357, 90, 371, 94, 379, 110, 362, 130, 346, 136, 338, 120),
        "metal": (382, 109, 409, 112, 420, 118, 426, 141, 423, 162, 396, 170, 378, 157),
        "purple": (416, 87, 429, 93, 447, 115, 459, 144, 437, 148, 427, 128),
    },
    "huntress": {
        "face": (391, 46, 403, 40, 411, 44, 415, 55, 413, 70, 403, 81, 394, 79, 384, 66, 385, 55),
        "leather": (386, 190, 409, 184, 405, 214, 392, 242, 375, 224),
        "blue": (335, 242, 352, 251, 349, 314, 345, 356, 311, 350, 320, 298),
        "hood": (377, 46, 388, 27, 402, 23, 412, 25, 416, 32, 399, 30, 380, 57, 370, 70),
    },
    "first scout": {
        "face": (380, 243, 388, 248, 391, 254, 386, 261, 379, 258, 376, 253),
        "hair": (359, 243, 362, 237, 371, 232, 380, 233, 387, 239, 389, 244, 379, 241, 371, 249, 366, 252),
        "leather": (335, 291, 347, 267, 361, 259, 372, 263, 366, 281, 363, 302, 349, 307, 335, 302),
    },
    "first guard": {
        "face": (598, 235, 605, 231, 611, 241, 607, 248, 602, 250, 597, 244),
        "hair": (599, 227, 607, 219, 622, 216, 633, 224, 636, 233, 633, 242, 621, 244, 614, 235, 607, 230),
        "metal": (594, 268, 601, 257, 609, 254, 619, 260, 622, 274, 609, 273),
        "purple": (629, 254, 649, 258, 660, 278, 675, 308, 674, 321, 650, 318, 634, 303, 625, 273),
    },
    "first reader": {
        "hood": (419, 258, 419, 245, 427, 234, 439, 229, 450, 233, 458, 246, 453, 263, 438, 257),
        "blue": (410, 307, 424, 299, 442, 286, 437, 312, 430, 324, 407, 334, 394, 344, 403, 321),
    },
    "camp rogue": {
        "face": (358, 226, 363, 221, 368, 221, 369, 229, 366, 233, 359, 233),
        "hair": (347, 224, 351, 218, 356, 215, 363, 216, 367, 219, 358, 220, 354, 227, 348, 227),
        "cloth": (350, 236, 368, 234, 367, 240, 363, 247, 352, 242),
        "leather": (350, 278, 367, 269, 372, 277, 356, 286),
    },
    "camp huntress": {
        "hood": (414, 246, 426, 226, 436, 218, 448, 220, 455, 231, 450, 249, 445, 259, 424, 254),
        "blue": (374, 334, 392, 308, 402, 264, 431, 260, 453, 269, 463, 296, 459, 321, 438, 336, 393, 342),
        "leather": (466, 291, 475, 289, 478, 298, 469, 302),
    },
    "camp warrior": {
        "face": (599, 221, 606, 219, 613, 222, 614, 228, 610, 235, 604, 233, 600, 229),
        "hair": (597, 216, 603, 210, 613, 206, 621, 212, 624, 219, 615, 222, 607, 217, 600, 218),
        "metal": (619, 262, 628, 245, 642, 240, 651, 244, 655, 256, 644, 272, 634, 266),
    },
}
# fmt: on


def differences(luma, mask, step):
    """Use only horizontal and vertical pairs with both endpoints in the swatch."""
    vertical = np.abs(luma[step:] - luma[:-step])
    horizontal = np.abs(luma[:, step:] - luma[:, :-step])
    return np.concatenate(
        (
            vertical[mask[step:] & mask[:-step]],
            horizontal[mask[:, step:] & mask[:, :-step]],
        )
    )


def measure(picture, points, scale):
    mask = Image.new("1", picture.size)
    ImageDraw.Draw(mask).polygon([round(n * scale) for n in points], 1)
    mask = np.asarray(mask)
    rgb = np.asarray(picture, dtype=float)
    luma = rgb @ [0.2126, 0.7152, 0.0722]
    colors = rgb[mask]
    value = colors.max(axis=1)
    saturation = (value - colors.min(axis=1)) / np.maximum(value, 1)
    adjacent = differences(luma, mask, 1)
    wider = differences(luma, mask, 4)
    return (
        *np.percentile(luma[mask], [10, 50, 90]),
        100 * np.median(saturation),
        *np.percentile(adjacent, [50, 90]),
        adjacent.mean() / wider.mean(),
        100 * np.mean(adjacent > 32),
        *np.median(colors, axis=0),
    )


def report(splashes, before, match_scale):
    rows = []
    print("Figure         Eye %    Head W/H   Heads to belt   Hand/head")
    for name, regions in SWATCHES.items():
        hero = False
        if name.startswith("first "):
            if before is None:
                continue
            source = before
        elif name.startswith("camp "):
            source = OUTDOORS
        else:
            hero = True
            source = splashes / f"{name}.jpg"

        scale = 1
        if name in LANDMARKS:
            crown, eye, chin, belt, width, hand = LANDMARKS[name]
            height = chin - crown
            print(
                f"{name:12} {100 * (eye - crown) / height:7.1f} {width / height:10.2f}"
                f" {(belt - crown) / height:15.2f} {hand / height:11.2f}"
            )
            if match_scale and hero:
                # Her hood hides the Huntress's head. Use the rig height,
                # with the median of all three for other reference heroes.
                camp = LANDMARKS.get(f"camp {name}")
                fallback = 28.4 if name == "huntress" else 29
                scale = (camp[2] - camp[0] if camp else fallback) / height

        with Image.open(source) as original:
            if original.size != (800, 450):
                raise ValueError(f"Expected an 800×450 splash at {source}")
            picture = original.convert("RGB")
        if scale != 1:
            size = tuple(round(n * scale) for n in picture.size)
            picture = picture.resize(size, Image.Resampling.LANCZOS)
        for kind, points in regions.items():
            rows.append((kind, name, measure(picture, points, scale)))

    print(
        "\nSample                  L10   L50   L90  Sat%   Δ50   Δ90  D1/D4  >32%     R     G     B"
    )
    for kind, name, stats in sorted(rows, key=lambda row: row[0]):
        values = " ".join(f"{v:5.2f}" if i == 6 else f"{v:5.1f}" for i, v in enumerate(stats))
        print(f"{name + ' ' + kind:22} {values}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("splashes", type=Path, help="Game directory containing the six hero JPEGs")
    parser.add_argument("--before", type=Path, help="Original Outdoors WebP from 02667e16")
    parser.add_argument(
        "--match-scale",
        action="store_true",
        help="Scale portraits to the seated heroes' head heights",
    )
    args = parser.parse_args()
    report(args.splashes, args.before, args.match_scale)
