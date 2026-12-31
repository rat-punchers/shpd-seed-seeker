# Seed Seeker workbench artwork

The green fire, arches and region splash art come from
[Shattered Pixel Dungeon v4.0.4](https://github.com/00-Evan/shattered-pixel-dungeon/tree/2c0f83b57a248008c7db2c54f41c8f2a39c03475/core/src/main/assets),
© 2012–2015 Oleg Dolya and © 2014–2026 Evan Debenham, distributed under
the GNU General Public License v3.0 or later.

- `fireball-tall.webp` and `fireball-short.webp` contain frames 0–23 from
  `effects/fireball-tall.png` and `effects/fireball-short.png`. The frames
  are arranged in single rows and losslessly encoded at their original
  sizes of 61×61 and 47×47 pixels.
- `arches.png` is a cropped, recolored tile from `splashes/title/archs.png`.
- `characters.png` packs one idle frame per hero, subclass, NPC, ally, mob,
  boss, and quest creature from `sprites/*.png` (reproducible via
  `scripts/generate-character-sprites.py`), with game-matching tinting for
  allies such as Shadow Rogue, Light Ally, Mirror/Prismatic Image, Summoned
  Guardian, and Necromancer's Skeleton.
- The five 432×243 WebPs in `splashes/` are [Aleksandar Komitov](https://www.alekskomitov.com/)'s
  region loading screens. They were resized from the game's 800×450 JPEGs
  in `splashes/` with their original names and proportions.
- `splashes/outdoors.webp` is a new 800×450 illustration for Seed Seeker.
  It combines original drawing with adapted portions of the game's Caves,
  Sewers, Duelist, Warrior, Rogue and Huntress splash screens, including the
  bats and cooking fire from Caves. The Rogue, Huntress, Warrior and
  Spirit Bow were drawn by hand using their splash portraits as color
  and design references. The posing and cloth studies informed the
  drawing. See `tooling/seed-guild-art/` for layers, measurements and
  the compositor.

The stone bowls, chipped frame, masonry and granite textures were created
for Seed Seeker. The switch and slider handle are original Blender Cycles
renders of a faceted gem in a stone setting.

The low-poly gold star is an original Blender Cycles model inspired by the
Amulet of Yendor's four gemstones. The `github-star` WebPs contain rendered
reflections from moving lights and a pulse from lights inside the stones.
The PNGs use the resting frame for reduced motion.
