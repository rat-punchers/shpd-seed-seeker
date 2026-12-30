# Outdoors

This is the Seed Guild illustration for the Community page. Edit the source
layers here at 800×450, then run the compositor from the repository root.

```sh
uv run tooling/seed-guild-art/composite.py
```

The web app loads only `web/src/art/splashes/outdoors.webp`. The compositor
runs offline once its Python dependencies are installed. It uses the
workbench's `granite.png` and the following source layers.

- `forest.webp` contains the valley, firs, hillside, stone entrance and
  clearing. The sky, tree silhouettes, arch blocks, stairs and grass were
  drawn with custom brushes, paths, masks and textures. The peak and rock
  textures come from Duelist, the distant trees from Warrior, the bark and
  ground from Huntress, the torch from Rogue, step texture from Sewers,
  and cliff highlights and fungi from Caves.
- `travelers.webp` holds the Rogue, Huntress, Warrior and folded map.
  The three heroes were painted by hand over pose and cloth guides,
  including the two visible faces. The Huntress faces the map. Her
  hood hides her face and the cloak covers both shoulders and the
  bent elbow. Each outfit uses its hero's portrait as a color reference.
- `foreground.webp` contains the Spirit Bow, sword, pack, cup, fire ring,
  grass and foreground stones. The bow follows the curved wood, blue
  string, leaves and luminous tips in the Huntress splash. The layer uses
  vegetation from Sewers and Caves and rock texture from Duelist.
- `caves-fire.png` is a 44×44 crop at (263, 247) in Caves. The compositor
  masks the tripod, blends it into the fire ring and lights the ground.
- `caves-bats.png` contains five opacity masks, each in its own 40×29 cell.
  They were isolated from the Caves sky at (427, 125), (314, 93),
  (352, 89), (477, 187) and (328, 43), measuring from the top left.
  Change their placement and depth in `bats()`.

The final pass adjusts local contrast and applies a small ordered dither
to brightness at the original pixel size. Keep the layer origins aligned
when editing so the bats, stone grain and reflected light stay in place.

## Pose and cloth guides

To recreate the studies, run the following from the repository root.
This optional tool needs a C++17 compiler (`CXX` defaults to `c++`).

```sh
uv run tooling/seed-guild-art/pose/study.py /tmp/outdoors-study
```

- `rig.py` places each skeleton in the same three-dimensional space.
  A two-bone solve fixes the elbow and knee positions from limb lengths,
  target wrists and ankles, and bend directions. Both Warrior palms
  face the fire. An orthographic camera looks down at 15 degrees.
- `drape.py` cuts a flared cloth panel and places the collar pins.
  `drape.cpp` applies gravity, distance constraints for stretching,
  shearing and bending, contacts with capsules and the ground, and
  approximate self-contact between cloth particles. The Huntress's
  panel catches on the bracer. The hood and its neck folds are drawn
  separately, using the two sides of her portrait as references.
- `study.py` checks limb lengths and palm directions and produces
  `skeleton.png`, `cloth.png`, `poses.json` and one NumPy grid per hero.
  The bone guide uses amber for near limbs and blue for far ones.
  The cloth guide shows every second row and column. Each full grid
  has 49 rows of 35 three-dimensional points. The strain statistics
  report absolute changes in horizontal and vertical edge lengths.

The painted outlines can depart from the guides by a few pixels for
readability. Changes to the poses require updating the drawing. The
compositor and the web build have no dependency on the simulation.

## Comparing the seated heroes with their portraits

The optional report reads the finished WebP and the six original hero JPEGs.
It has no effect on the web build. Run it from the repository root.

```sh
uv run tooling/seed-guild-art/measure.py /path/to/core/src/main/assets/splashes
```

Use `--match-scale` to scale the Rogue, Huntress and Warrior portraits
to head heights of 29, 28.4 and 33 pixels respectively. The two
visible heads are estimates from the painting. The Huntress's height
comes from the pose guide. Only her hood, cloak and glove are sampled.
The report uses 29 pixels for the remaining reference heroes.
To include the initial drawing, export it with
`git show 02667e16:web/src/art/splashes/outdoors.webp > /tmp/first.webp`
and add `--before /tmp/first.webp`.

The landmarks are hand-marked estimates. Eye position is measured down
from the crown as a percentage of head height. A downward tilt moves the
eyes lower in projection. Hoods, masks and beards conceal some landmarks.
Seated poses and foreshortening also affect projected lengths.

The sample polygons cover visible features or materials. L10, L50 and L90
are percentiles of luma on a 0–255 scale. Sat% and RGB are medians. Δ50 and
Δ90 describe absolute luma changes between neighboring pixels. D1/D4 compares
the average change at one pixel with the average at four pixels. The >32%
column gives the share of adjacent pairs with a change greater than 32.
Update the coordinates if the drawing moves.

All game fragments come from the [Shattered Pixel Dungeon 4.0.4 splash
screens](https://github.com/00-Evan/shattered-pixel-dungeon/tree/2c0f83b57a248008c7db2c54f41c8f2a39c03475/core/src/main/assets/splashes).
See [the artwork credits](../../web/src/art/ATTRIBUTION.md) and
[GPL v3 or later](../../COPYING).
