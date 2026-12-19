# Selected trinket regression fixtures

`selected_trinkets_v4.0.4.json` contains 21 official-JAR equipment cases across
seven trinkets, each equipped at +3 after the first brewing opportunity.
Every case was regenerated for 4.0.4 with Eclipse Adoptium JDK 21.0.13.1.
Loot includes the main floors through 24 and the Imp's vault, including Rat
Skull statue equipment and Mossy Clump feeling rolls.

The official JAR is pinned by `tooling/oracle-4.0/build.sh` (SHA-256
`1e98d7d7b15034c1853f83a177bb92fb2244810686fbfb259cc2f1197e0a8d7f`),
matching source commit `2c0f83b57a248008c7db2c54f41c8f2a39c03475`.
After building the oracle, regenerate all cases with:

```sh
python3 tooling/oracle-4.0/generate-selected-trinkets.py
```

The oracle receives `-Dseedfinder.trinket=<JavaClass>` through `JAVA_TOOL_OPTIONS`.
The generator compares equipment as sorted multisets of depth, stable item ID,
search upgrade, curse status and enchantment/glyph. It excludes artifacts, plain
darts and `imp_quest` records (the vault already contains those rewards), and
preserves duplicates. The official debug journal leaves the Halls `attrition`
page unfound, matching the engine's canonical profile.
