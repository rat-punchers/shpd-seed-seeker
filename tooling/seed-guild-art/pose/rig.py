"""Lengths in projected pixels at the clearing, +Y up, +Z toward the viewer."""

from dataclasses import dataclass

import numpy as np


def vec(*xyz):
    return np.array(xyz, float)


X, UP, Z = np.eye(3)
ANGLE = np.radians(15)
VIEW = Z * np.cos(ANGLE) + UP * np.sin(ANGLE)
DOWN = Z * np.sin(ANGLE) - UP * np.cos(ANGLE)
CAMERA = np.stack([X, DOWN, VIEW])
FIRE = vec(533, 18, 0)


def project(p):
    return np.asarray(p) @ CAMERA.T + [0, 318, 0]


def unit(p):
    return p / np.maximum(np.linalg.norm(p, axis=-1, keepdims=True), 1.0e-10)


def heading(degrees):
    a = np.radians(degrees)
    return Z * np.cos(a) + X * np.sin(a)


def solve(a, b, pole, first, second):
    # Intersection circle of two spheres. The projected pole selects a
    # unique bend plane without stretching the forearm or shin.
    diff = b - a
    d = np.linalg.norm(diff)
    if not abs(first - second) < d < first + second:
        raise ValueError(f"Target out of reach: {d:.3f}, lengths {first:.3f} and {second:.3f}")
    axis = diff / d
    along = (first * first - second * second + d * d) / (2 * d)
    normal = pole - axis * (pole @ axis)
    if np.linalg.norm(normal) < 1.0e-10:
        raise ValueError("Bend pole cannot be parallel to the limb")
    return a + axis * along + unit(normal) * np.sqrt(first * first - along * along)


@dataclass
class Target:
    foot: tuple
    toe: float
    knee: tuple
    wrist: tuple
    elbow: tuple
    hand: tuple


@dataclass
class Body:
    head: float
    hip: tuple
    yaw: float
    lean: float
    pelvis: float
    breadth: float
    near: Target
    far: Target


bodies = {
    "rogue": Body(
        27.4,
        (337, 16, 2),
        58,
        13,
        66,
        0.82,
        Target((391, 8, 42), 49, (0, 1, 0.01), (375, 64, 53), (-0.3, -1, 0.92), (392, 67, 49)),
        Target((391, 8, -23), 117, (0, 1, -0.75), (392, 60, 24), (0, -1, -0.45), (399, 65, 42)),
    ),
    "huntress": Body(
        28.4,
        (416, 24, 104),
        124,
        15,
        107,
        0.72,
        Target((487, 8, 134), 105, (0, 1, -0.8), (478, 57, 119), (-0.28, -1, 1.35), (497, 61, 107)),
        Target((457, 8, 36), 119, (0, 1, 0.36), (457, 70, 72), (-0.15, -1, -1.9), (471, 74, 75)),
    ),
    "warrior": Body(
        30.4,
        (647, 28, 48),
        -62,
        20,
        -77,
        0.895,
        Target(
            (590, 9, 113), -71, (-0.3, 1, -0.23), (585, 61, 99), (0.55, -1, 1.25), (565, 69, 105)
        ),
        Target((582, 9, 12), -48, (-1, 1, -0.73), (573, 58, 23), (0.14, -1, 0.54), (558, 72, 23)),
    ),
}


def pose(name):
    spec = bodies[name]
    h = spec.head
    f = heading(spec.yaw)
    side = np.cross(UP, f) * np.sign(-f[0])
    up = UP * np.cos(np.radians(spec.lean)) + f * np.sin(np.radians(spec.lean))
    horiz = np.cross(UP, heading(spec.pelvis)) * np.sign(-f[0])
    hip = vec(*spec.hip)
    waist = hip + (0.69 * up - 0.08 * f) * h
    ribs = waist + h * (up * 1.42 + f * 0.05)
    nape = ribs + h * (up * 0.24 + f * 0.07)
    ear = nape + h * (up * 0.67 + f * 0.205)
    joints = dict(
        pelvis=hip, waist=waist, chest=ribs, neck=nape, head=ear, crown=ear + UP * 0.54 * h
    )
    for suffix, which, target in [("N", 1, spec.near), ("F", -1, spec.far)]:
        shoulder = ribs + h * spec.breadth * which * side
        socket = hip + h * (0.42 if name == "huntress" else 0.415) * which * horiz
        wrist = vec(*target.wrist)
        ankle = vec(*target.foot)
        hand = wrist + unit(vec(*target.hand) - wrist) * 0.76 * h
        if name == "warrior":
            # Choose the closest in-plane finger direction to the target.
            palm_normal = unit(FIRE - wrist)
            aim = hand - wrist
            hand = wrist + 0.76 * h * unit(aim - palm_normal * (aim @ palm_normal))
        toe = ankle + h * 0.81 * heading(target.toe) - (ankle[1] - h * 0.15) * UP
        knee = solve(socket, ankle, vec(*target.knee), h * 1.84, h * 1.72)
        elbow = solve(shoulder, wrist, vec(*target.elbow), h * 1.33, h * 1.115)
        for key, p in zip(
            ["shoulder", "elbow", "wrist", "finger", "hip", "knee", "ankle", "toe"],
            [shoulder, elbow, wrist, hand, socket, knee, ankle, toe],
        ):
            joints[key + suffix] = p
    return joints


def skeleton():
    edges = [
        ("pelvis", "waist"),
        ("waist", "chest"),
        ("chest", "neck"),
        ("neck", "head"),
        ("head", "crown"),
    ]
    for s in "NF":
        for root, chain in [
            ("chest", ["shoulder", "elbow", "wrist", "finger"]),
            ("pelvis", ["hip", "knee", "ankle", "toe"]),
        ]:
            keys = [root] + [key + s for key in chain]
            edges.extend(zip(keys, keys[1:]))
    return edges


if __name__ == "__main__":
    for name in bodies:
        print(name)
        for k, v in pose(name).items():
            xy = project(v)
            print(f"{k:11s} {v[0]:5.1f} {v[1]:5.1f} {v[2]:5.1f}   -> {xy[0]:4.0f} {xy[1]:4.0f}")
