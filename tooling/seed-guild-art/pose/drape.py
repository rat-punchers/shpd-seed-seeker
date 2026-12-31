"""Cut a flared cloak for each seated hero and settle the free cloth."""

import os
import struct
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from rig import UP, bodies, pose, unit, vec

# Width at hem, length down the spine, bend stiffness and
# initial pleat count. Dimensions are expressed in head heights.
CUTS = {
    "rogue": (3.62, 3.87, 0.082, 4),
    "huntress": (5.75, 4.84, 0.070, 4),
    "warrior": (3.78, 4.04, 0.183, 4),
}
COLS, ROWS = 35, 49


def frame(j):
    down = unit(j["pelvis"] - j["chest"])
    side = unit(j["shoulderN"] - j["shoulderF"])
    back = unit(np.cross(side, down))
    if back @ (j["pelvis"] - j["head"]) < 0:
        back = -back
    return side, back


def obstacles(name, j):
    h = bodies[name].head
    # Capsule proxies for the dressed volumes. Several narrower lengths
    # across the back and shoulder blades give the ribcage its oval section.
    obs = []

    def capsule(a, b, r):
        obs.append([*a, *b, r * h + 0.65])

    capsule(j["pelvis"], j["waist"], 0.48)
    capsule(j["chest"], j["waist"], 0.565)
    capsule(j["chest"] * 0.77 + j["waist"] * 0.23, j["chest"] * 0.68 + j["waist"] * 0.32, 0.645)
    capsule(j["hipN"], j["hipF"], 0.585)
    for s in "NF":
        arm = j["shoulder" + s]
        capsule(j["chest"], arm, 0.425)
        capsule(arm, j["elbow" + s], 0.36 if name == "warrior" else 0.275)
        capsule(0.62 * arm + 0.38 * j["chest"], 0.74 * j["waist"] + 0.26 * arm, 0.524)
        capsule(j["hip" + s], j["knee" + s], 0.43)
        capsule(j["knee" + s], j["ankle" + s], 0.33)
    if name == "huntress":
        capsule(j["elbowN"], 0.48 * j["wristN"] + 0.52 * j["elbowN"], 0.28)
        capsule(j["elbowN"], j["shoulderN"], 0.317)
    # Uneven stones under the train and the ledge below the pelvis.
    capsule(j["hipN"] - UP * 0.91 * h, j["hipF"] - UP * 0.91 * h, 0.49)
    if name == "huntress":
        capsule(vec(374, -8, 146), vec(387, -8, 139), 0.58)
        capsule(vec(403, -9, 162), vec(411, -9, 156), 0.49)
        capsule(vec(360, -8, 162), vec(363, -8, 174), 0.43)
    return np.ascontiguousarray(obs, np.float64)


def pattern(name, j):
    h = bodies[name].head
    hem, length, bend, pleats = CUTS[name]
    side, back = frame(j)
    b = unit(back * vec(1, 0, 1))
    v, u = np.mgrid[0 : 1 : complex(ROWS), -1 : 1 : complex(COLS)]
    # Annular sector, cut on the bias at the sides. The top row is
    # gathered and sewn around the nape and the shoulder caps.
    dist = h * v * length
    angle = u * pleats * np.pi + 0.49 * np.cos(u * 7) + 1.9 * v
    shoulder = (j["shoulderN"] - j["shoulderF"]) / 2
    origin = j["chest"] + UP * h * 0.329 + back * h * 0.45
    y = origin[1] - dist * 0.86 - h * 0.14 * u**2
    # Start on the outside of the collision mesh. Slip the train onto
    # the floor before releasing it under gravity.
    x = (1.27 + 0.56 * v) * u + 0.195 * u**6
    ripple = (0.058 + 0.14 * v) * h * np.sin(angle)
    trail = (
        dist * 0.45
        + np.maximum(0, 1.4 - y) * 0.47
        + h * (0.16 - 0.197 * u**2 - (0.54 if name == "warrior" else 0.33) * np.maximum(u, 0) ** 5)
    )
    pt = origin + x[..., None] * shoulder + (ripple + trail)[..., None] * b
    pt[..., 1] = np.maximum(1.35 + 0.21 * ripple, y)
    if name == "huntress":
        # Add a full front panel. Wrap it around the near shoulder and
        # extend it over the elbow before letting it settle against the arm.
        near = np.maximum(0, u) ** 3
        pt += near[..., None] * vec(16, 1, 9)
        pt += (v * near)[..., None] * vec(40, 0, 6)
        pt += np.maximum(0, u + 0.05)[..., None] * v[..., None] * vec(5, 0, 15)
    # Distribute the stitches by arc length on the curved sewn seam.
    seam = pt[0].copy()
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(seam, axis=0), axis=1))]
    pt[0] = np.stack([np.interp(np.linspace(0, s[-1], COLS), s, d) for d in seam.T], axis=-1)
    # Match the pattern to the actual arc at the neck. Remeasure the cut
    # after gathering, keeping the hem width and centerline length fixed.
    width = np.linalg.norm(np.diff(pt[0], axis=0), axis=1).sum() / h
    r = width * length / (hem - width)
    a = u * width / (2 * r)
    radius = (r + v * length) * h
    flat = np.stack([radius * np.sin(a), radius * np.cos(a), u * 0], axis=-1)
    return flat, pt, bend


def run(solver, name, j, frames=215):
    flat, start, bend = pattern(name, j)
    capsules = obstacles(name, j)
    h = bodies[name].head
    # Convert acceleration at 96 Hz, taking crown-to-chin height as 23 cm.
    g = h / 0.23 * 9.81 / (96.0 * 96.0)
    args = struct.pack("=iiiiddd", COLS, ROWS, len(capsules), frames, bend, g, 1.4)
    catch = 14 * COLS - 1 if name == "huntress" else -1
    point = 0.46 * j["elbowN"] + 0.54 * j["wristN"] + vec(0, 4.7, 7.5)
    friction = struct.pack("=iddd", catch, *point)
    raw = subprocess.check_output(
        [solver], input=args + flat.tobytes() + start.tobytes() + capsules.tobytes() + friction
    )
    pts = np.frombuffer(raw, dtype=np.float64).reshape(start.shape)
    assert np.isfinite(pts).all() and np.array_equal(pts[0], start[0])
    if catch >= 0:
        np.testing.assert_equal(pts.reshape(-1, 3)[catch], point)
    assert pts[..., 1].min() >= 0.719
    return pts, flat


def measure(x, flat):
    def dist(a, ax):
        return np.linalg.norm(np.diff(a, axis=ax), axis=2)

    strain = np.concatenate([abs(dist(x, ax) / dist(flat, ax) - 1).ravel() for ax in (0, 1)])
    return np.percentile(strain, [50, 95, 99, 100]) * 100


def simulate(folder):
    with tempfile.TemporaryDirectory() as d:
        solver = Path(d) / "drape"
        subprocess.check_call(
            [
                os.environ.get("CXX", "c++"),
                "-std=c++17",
                "-O3",
                "-ffp-contract=off",
                Path(__file__).with_suffix(".cpp"),
                "-o",
                solver,
            ]
        )
        for name in bodies:
            x, flat = run(solver, name, pose(name))
            print(
                name,
                "median/p95/p99/max absolute strain %",
                measure(x, flat).round(2),
                "hem on ground",
                np.sum(x[-1, :, 1] < 2),
                flush=True,
            )
            np.save(folder / (name + "-cloak.npy"), x)
