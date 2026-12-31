# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy==2.6.0", "pillow==13.0.0"]
# ///
"""Validate the poses and overlay projected joints and fabric on the finished drawing."""

import argparse
import json
from pathlib import Path

import numpy as np
from drape import measure, pattern, simulate
from PIL import Image, ImageDraw
from rig import FIRE, bodies, pose, project, skeleton, unit

SPLASH = Path(__file__).resolve().parents[3] / "web/src/art/splashes/outdoors.webp"
BOX = (272, 188, 720, 388)
SCALE = 4


def xy(p):
    return tuple(((project(p)[:2] - BOX[:2]) * SCALE).round().astype(int))


def angle(a, b, c):
    return float(np.degrees(np.arccos(np.clip(unit(a - b) @ unit(c - b), -1, 1))))


def verify(name, j):
    angles = {}
    for side in "NF":
        for joint, chain, lengths in [
            ("elbow", ["shoulder", "elbow", "wrist"], [1.33, 1.115]),
            ("knee", ["hip", "knee", "ankle"], [1.84, 1.72]),
        ]:
            a, b, c = (j[k + side] for k in chain)
            actual = [np.linalg.norm(a - b), np.linalg.norm(c - b)]
            np.testing.assert_allclose(actual, np.array(lengths) * bodies[name].head, atol=1e-9)
            angles[joint + side] = round(angle(a, b, c), 2)
        if name == "warrior":
            wrist = j["wrist" + side]
            np.testing.assert_allclose(
                unit(j["finger" + side] - wrist) @ unit(FIRE - wrist), 0, atol=1e-12
            )
    return angles


def overlay(target, p):
    draw = ImageDraw.Draw(target)
    for group, shade in [("F", "#95bfff"), ("", "#f8ead0"), ("N", "#ffbd54")]:
        for a, b in skeleton():
            suffix = b[-1] if b[-1] in "FN" else ""
            if suffix != group:
                continue
            x, y = xy(p[a]), xy(p[b])
            draw.line((x, y), fill="#14222a", width=9)
            draw.line((x, y), fill=shade, width=5)
            for u, v in [x, y]:
                draw.ellipse((u - 6, v - 6, u + 6, v + 6), fill="#16232b", outline=shade, width=3)


def cloth(pic, grid):
    draw = ImageDraw.Draw(pic, "RGBA")
    for sequence in (grid, grid.swapaxes(0, 1)):
        for i, row in enumerate(sequence):
            if i % 2 == 1:
                continue
            pts = [xy(v) for v in row]
            if i in (0, len(sequence) - 1):
                draw.line(pts, fill=(255, 211, 122, 244), width=4)
            else:
                draw.line(pts, fill=(128, 219, 237, 147), width=2)


def main(folder):
    folder.mkdir(parents=True, exist_ok=True)
    simulate(folder)
    base = Image.open(SPLASH).convert("RGB").crop(BOX)
    base = base.resize((base.width * SCALE, base.height * SCALE), Image.Resampling.NEAREST)
    dark = Image.blend(base, Image.new("RGB", base.size, "#06111b"), 0.48)
    bones = dark.copy()
    grid = dark.copy()
    data = {}
    for name in bodies:
        j = pose(name)
        mesh = np.load(folder / (name + "-cloak.npy"))
        flat = pattern(name, j)[0]
        strain = measure(mesh, flat)
        data[name] = dict(
            angles=verify(name, j),
            joints={k: v.tolist() for k, v in j.items()},
            strain_percent=dict(zip(("median", "p95", "p99", "max"), strain.round(3).tolist())),
        )
        overlay(bones, j)
        cloth(grid, mesh)
    bones.save(folder / "skeleton.png")
    grid.save(folder / "cloth.png")
    (folder / "poses.json").write_text(json.dumps(data, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "output", type=Path, help="Directory for the meshes, overlays and pose data"
    )
    main(parser.parse_args().output)
