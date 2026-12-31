#!/usr/bin/env python3
"""Pack one idle sprite per SHPD v4.0.4 character into web/src/art/characters.png.

Reads character names from web/src/features/environments/profile-names.ts so
web/src/art/character-sprites.json stays in 1:1 order with CHARACTERS. Uses
local crates/seedfinder-core/assets/level-map/ sheets when available and fetches
the rest from pinned SHPD v4.0.4 (or --source-dir). Pure-stdlib PNG codec.
"""
import argparse, json, re, struct, sys, urllib.request, zlib
from pathlib import Path

REV = "2c0f83b57a248008c7db2c54f41c8f2a39c03475"
ROOT = Path(__file__).resolve().parents[1]
LOCAL = ROOT / "crates/seedfinder-core/assets/level-map"
BASE_URL = f"https://raw.githubusercontent.com/00-Evan/shattered-pixel-dungeon/{REV}/core/src/main/assets/sprites/"
NAMES_TS = ROOT / "web/src/features/environments/profile-names.ts"
OUT_PNG = ROOT / "web/src/art/characters.png"
OUT_JSON = ROOT / "web/src/art/character-sprites.json"

HERO = lambda sheet, tier, fx=None: (sheet, ("rect", 0, tier * 15, 12, 15), fx)
RECT = lambda sheet, x, y, w, h, fx=None: (sheet, ("rect", x, y, w, h), fx)
CELL = lambda sheet, w, h, idx=0, fx=None: (sheet, (w, h, idx), fx)

SPECS = {
    "Warrior": HERO("warrior.png", 1), "Mage": HERO("mage.png", 1),
    "Rogue": HERO("rogue.png", 1), "Huntress": HERO("huntress.png", 1),
    "Duelist": HERO("duelist.png", 1), "Cleric": HERO("cleric.png", 1),
    "Berserker": HERO("warrior.png", 4), "Gladiator": HERO("warrior.png", 6),
    "Battlemage": HERO("mage.png", 4), "Warlock": HERO("mage.png", 6),
    "Assassin": HERO("rogue.png", 6), "Freerunner": HERO("rogue.png", 4),
    "Sniper": HERO("huntress.png", 4), "Warden": HERO("huntress.png", 6),
    "Champion": HERO("duelist.png", 6), "Monk": HERO("duelist.png", 4),
    "Priest": HERO("cleric.png", 4), "Paladin": HERO("cleric.png", 6),
    "Troll Blacksmith": CELL("blacksmith.png", 13, 16), "Sad Ghost": CELL("ghost.png", 14, 15),
    "Ambitious Imp": CELL("imp.png", 12, 14), "Old Wandmaker": CELL("wandmaker.png", 12, 14),
    "Rat King": CELL("ratking.png", 16, 16), "Shopkeeper": CELL("shopkeeper.png", 14, 14, 1),
    "Sheep": CELL("sheep.png", 16, 15), "Golden Bee": CELL("bee.png", 16, 16),
    "Mirror Image": HERO("warrior.png", 2, "mirror"),
    "Prismatic Image": HERO("mage.png", 3, "prismatic"),
    "Earthen Guardian": CELL("guardian.png", 12, 15),
    "Lesser Ward": RECT("wards.png", 0, 0, 9, 10), "Ward": RECT("wards.png", 10, 0, 11, 12),
    "Greater Ward": RECT("wards.png", 22, 0, 15, 16),
    "Lesser Sentry": RECT("wards.png", 38, 0, 6, 13), "Sentry": RECT("wards.png", 45, 0, 6, 15),
    "Greater Sentry": RECT("wards.png", 52, 0, 8, 15),
    "Shadow Rogue": HERO("rogue.png", 6, "shadow"), "Wooden Decoy": CELL("ninja_log.png", 11, 12),
    "Spirit Hawk": CELL("spirit_hawk.png", 15, 15), "Light Ally": HERO("cleric.png", 6, "light"),
    "Golden Lotus": CELL("lotus.png", 19, 16),
    "Marsupial Rat": CELL("rat.png", 16, 15), "Sewer Snake": CELL("snake.png", 12, 11),
    "Gnoll Scout": CELL("gnoll.png", 12, 15), "Swarm of Flies": CELL("swarm.png", 16, 16),
    "Sewer Crab": CELL("crab.png", 16, 16), "Slime": CELL("slime.png", 14, 12),
    "Skeleton": CELL("skeleton.png", 12, 15), "Crazy Thief": CELL("thief.png", 12, 13),
    "DM-100": CELL("dm100.png", 16, 14), "Prison Guard": CELL("guard.png", 12, 16),
    "Necromancer": CELL("necromancer.png", 16, 16), "Vampire Bat": CELL("bat.png", 15, 15),
    "Gnoll Brute": CELL("brute.png", 12, 16), "Gnoll Shaman": CELL("shaman.png", 12, 15),
    "Cave Spinner": CELL("spinner.png", 16, 16), "DM-200": CELL("dm200.png", 21, 18),
    "Dwarven Ghoul": CELL("ghoul.png", 12, 14), "Fire Elemental": CELL("elemental.png", 12, 14, 0),
    "Frost Elemental": CELL("elemental.png", 12, 14, 28),
    "Shock Elemental": CELL("elemental.png", 12, 14, 42),
    "Dwarf Warlock": CELL("warlock.png", 12, 15), "Dwarf Monk": CELL("monk.png", 15, 14, 1),
    "Golem": CELL("golem.png", 17, 19), "Ripper Demon": CELL("ripper.png", 15, 14, 1),
    "Demon Spawner": CELL("spawner.png", 16, 16), "Succubus": CELL("succubus.png", 12, 15),
    "Evil Eye": CELL("eye.png", 16, 18), "Scorpio": CELL("scorpio.png", 17, 17),
    "Wraith": CELL("wraith.png", 14, 15), "Giant Piranha": CELL("piranha.png", 12, 16),
    "Mimic": CELL("mimic.png", 16, 16, 3), "Golden Mimic": CELL("mimic.png", 16, 16, 19),
    "Ebony Mimic": CELL("mimic.png", 16, 16, 51), "Animated Statue": CELL("statue.png", 12, 15),
    "Summoned Guardian": CELL("statue.png", 12, 15, 0, "guardian"),
    "Red Sentry": CELL("sentry.png", 8, 15), "Albino Rat": CELL("rat.png", 16, 15, 16),
    "Gnoll Exile": CELL("gnoll.png", 12, 15, 21), "Hermit Crab": CELL("crab.png", 16, 16, 16),
    "Caustic Slime": CELL("slime.png", 14, 12, 9), "Crazy Bandit": CELL("thief.png", 12, 13, 21),
    "Spectral Necromancer": CELL("necromancer.png", 16, 16, 16),
    "Armored Brute": CELL("brute.png", 12, 16, 21), "DM-201": CELL("dm200.png", 21, 18, 12),
    "Chaos Elemental": CELL("elemental.png", 12, 14, 56),
    "Senior Monk": CELL("monk.png", 15, 14, 18), "Acidic Scorpio": CELL("scorpio.png", 17, 17, 15),
    "Tormented Spirit": CELL("wraith.png", 14, 15, 9),
    "Phantom Piranha": CELL("piranha.png", 12, 16, 21),
    "Crystal Mimic": CELL("mimic.png", 16, 16, 35), "Armored Statue": CELL("statue.png", 12, 15, 54),
    "Goo": CELL("goo.png", 20, 14, 2), "Tengu": CELL("tengu.png", 14, 16),
    "DM-300": CELL("dm300.png", 25, 22), "King of Dwarves": CELL("king.png", 16, 16),
    "Yog-Dzewa": CELL("yog.png", 20, 19), "Burning Fist": CELL("yog_fists.png", 24, 17, 0),
    "Soiled Fist": CELL("yog_fists.png", 24, 17, 10),
    "Rotting Fist": CELL("yog_fists.png", 24, 17, 20),
    "Rusted Fist": CELL("yog_fists.png", 24, 17, 30),
    "Bright Fist": CELL("yog_fists.png", 24, 17, 40),
    "Dark Fist": CELL("yog_fists.png", 24, 17, 50),
    "Necromancer's Skeleton": CELL("skeleton.png", 12, 15, 0, "necro"),
    "Power Pylon": CELL("pylon.png", 10, 20), "God's Larva": CELL("larva.png", 12, 8, 4),
    "Fetid Rat": CELL("rat.png", 16, 15, 32), "Gnoll Trickster": CELL("gnoll.png", 12, 15, 42),
    "Great Crab": CELL("crab.png", 16, 16, 32),
    "Newborn Fire Elemental": CELL("elemental.png", 12, 14, 14),
    "Rot Lasher": CELL("rot_lasher.png", 12, 16), "Rot Heart": CELL("rot_heart.png", 16, 16),
    "Crystal Wisp": CELL("crystal_wisp.png", 12, 14),
    "Crystal Guardian": CELL("crystal_guardian.png", 12, 15),
    "Crystal Spire": CELL("crystal_spire.png", 29, 40),
    "Gnoll Guard": CELL("gnoll_guard.png", 12, 16),
    "Gnoll Sapper": CELL("gnoll_sapper.png", 12, 15),
    "Gnoll Geomancer": CELL("gnoll_geomancer.png", 12, 16, 21),
    "Fungal Spinner": CELL("fungal_spinner.png", 16, 16),
    "Fungal Sentry": CELL("fungal_sentry.png", 18, 18),
    "Fungal Core": CELL("fungal_core.png", 27, 27),
    "Dwarven Skeleton": CELL("skeleton.png", 12, 16, 21),
    "Modified DM-100": CELL("dm100.png", 16, 14, 16),
    "Captured Shaman": CELL("shaman.png", 12, 15, 63),
    "Modified DM-200": CELL("dm200.png", 21, 18, 24),
    "Scanning Sentry": CELL("sentry.png", 8, 15, 1),
    "Disintegration Sentry": CELL("sentry.png", 8, 15, 2),
    "Greater Elemental": CELL("vault_boss_elemental.png", 31, 30),
}


def decode_png(data: bytes):
    pos, idat, plte, trns = 8, bytearray(), None, None
    width = height = bitdepth = colortype = 0
    while pos < len(data):
        length, ctype = struct.unpack(">I4s", data[pos : pos + 8])
        chunk = data[pos + 8 : pos + 8 + length]
        if ctype == b"IHDR":
            width, height, bitdepth, colortype = struct.unpack(">IIBB", chunk[:10])
            if bitdepth not in (1, 2, 4, 8):
                sys.exit(f"unsupported bit depth {bitdepth}")
        elif ctype == b"PLTE": plte = chunk
        elif ctype == b"tRNS": trns = chunk
        elif ctype == b"IDAT": idat.extend(chunk)
        pos += 12 + length
    raw = zlib.decompress(bytes(idat))
    ch = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colortype]
    bpp = max(1, (ch * bitdepth + 7) // 8)
    stride = (width * ch * bitdepth + 7) // 8
    rgba = bytearray(width * height * 4)
    prev = bytearray(stride)
    i = 0
    for y in range(height):
        ft = raw[i]; i += 1
        line = bytearray(raw[i : i + stride]); i += stride
        if ft == 1:
            for x in range(bpp, stride): line[x] = (line[x] + line[x - bpp]) & 255
        elif ft == 2:
            for x in range(stride): line[x] = (line[x] + prev[x]) & 255
        elif ft == 3:
            for x in range(stride):
                line[x] = (line[x] + ((line[x - bpp] if x >= bpp else 0) + prev[x]) // 2) & 255
        elif ft == 4:
            for x in range(stride):
                a = line[x - bpp] if x >= bpp else 0
                b, c = prev[x], prev[x - bpp] if x >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        off = y * width * 4
        if colortype == 6:
            rgba[off : off + width * 4] = line
        elif colortype == 2:
            for x in range(width): rgba[off + x * 4 : off + x * 4 + 4] = bytes((*line[x * 3 : x * 3 + 3], 255))
        elif colortype == 3:
            ppb, mask = 8 // bitdepth, (1 << bitdepth) - 1
            for x in range(width):
                idx = (line[x // ppb] >> ((ppb - 1 - (x % ppb)) * bitdepth)) & mask
                a = trns[idx] if trns and idx < len(trns) else 255
                rgba[off + x * 4 : off + x * 4 + 4] = bytes((*plte[idx * 3 : idx * 3 + 3], a))
        elif colortype == 4:
            for x in range(width):
                g, a = line[x * 2], line[x * 2 + 1]
                rgba[off + x * 4 : off + x * 4 + 4] = bytes((g, g, g, a))
        elif colortype == 0:
            for x in range(width):
                g = line[x]
                rgba[off + x * 4 : off + x * 4 + 4] = bytes((g, g, g, 255))
    return width, height, rgba


def encode_png(width: int, height: int, rgba: bytearray) -> bytes:
    def chunk(ctype: bytes, payload: bytes) -> bytes:
        return struct.pack(">I", len(payload)) + ctype + payload + struct.pack(">I", zlib.crc32(ctype + payload) & 0xFFFFFFFF)
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * width * 4 : (y + 1) * width * 4])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def tint_pixel(r: int, g: int, b: int, a: int, effect: str | None):
    if a == 0 or not effect:
        return r, g, b, a
    cl = lambda v: max(0, min(255, int(round(v))))
    if effect == "shadow": return cl(r * 0.22 + 12), cl(g * 0.22 + 12), cl(b * 0.28 + 20), cl(a * 0.88)
    if effect == "light": return cl(r * 0.4 + 153), cl(g * 0.4 + 153), cl(b * 0.4 + 122), cl(a * 0.85)
    if effect == "mirror": return cl(r * 0.78 + 45), cl(g * 0.82 + 45), cl(b * 0.92 + 45), cl(a * 0.75)
    if effect == "prismatic": return cl(r * 0.65 + 75), cl(g * 0.75 + 90), cl(b * 0.85 + 95), cl(a * 0.85)
    if effect == "guardian": return cl(r * 0.8), cl(g * 0.8), cl(b * 0.8 + 51), a
    if effect == "necro": return cl(r * 0.75), cl(g * 0.75), cl(b * 0.75), a
    return r, g, b, a


def load_characters():
    block = re.search(r"export const CHARACTERS = \[(.*?)\] as const", NAMES_TS.read_text(), re.S).group(1)
    return [m.group(1) or m.group(2) for m in re.finditer(r"'([^']+)'|\"([^\"]+)\"", block)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", type=Path)
    args = parser.parse_args()
    names = load_characters()
    missing = [n for n in names if n not in SPECS]
    if missing:
        sys.exit(f"Missing sprite specs for: {missing}")

    sheets = {}
    def get_sheet(fn: str):
        if fn not in sheets:
            src = args.source_dir / fn if args.source_dir and (args.source_dir / fn).exists() else LOCAL / fn
            sheets[fn] = decode_png(src.read_bytes() if src.exists() else urllib.request.urlopen(BASE_URL + fn).read())
        return sheets[fn]

    crops = []
    for name in names:
        sheet_name, spec, effect = SPECS[name]
        sw, sh, rgba = get_sheet(sheet_name)
        if spec[0] == "rect":
            _, fx, fy, fw, fh = spec
        else:
            fw, fh, idx = spec
            cols = sw // fw
            fx, fy = (idx % cols) * fw, (idx // cols) * fh
        x0, y0, x1, y1 = fw, fh, -1, -1
        for yy in range(fh):
            for xx in range(fw):
                if rgba[((fy + yy) * sw + (fx + xx)) * 4 + 3] > 8:
                    x0, y0, x1, y1 = min(x0, xx), min(y0, yy), max(x1, xx), max(y1, yy)
        if x1 < 0:
            sys.exit(f"Empty frame for {name} ({sheet_name} {spec})")
        tw, th = x1 - x0 + 1, y1 - y0 + 1
        pix = bytearray(tw * th * 4)
        for yy in range(th):
            for xx in range(tw):
                off = ((fy + y0 + yy) * sw + (fx + x0 + xx)) * 4
                po = (yy * tw + xx) * 4
                pix[po : po + 4] = bytes(tint_pixel(*rgba[off : off + 4], effect))
        crops.append((name, tw, th, pix))

    atlas_w, placed = 256, [None] * len(crops)
    x = y = shelf_h = 0
    for i in sorted(range(len(crops)), key=lambda i: (-crops[i][2], -crops[i][1])):
        _, tw, th, _ = crops[i]
        if x + tw + 1 > atlas_w:
            x, y, shelf_h = 0, y + shelf_h + 1, 0
        placed[i] = (x, y, tw, th)
        x, shelf_h = x + tw + 1, max(shelf_h, th)
    atlas_h = y + shelf_h
    atlas = bytearray(atlas_w * atlas_h * 4)
    for i, (px, py, tw, th) in enumerate(placed):
        for yy in range(th):
            dst = ((py + yy) * atlas_w + px) * 4
            atlas[dst : dst + tw * 4] = crops[i][3][yy * tw * 4 : (yy + 1) * tw * 4]

    png = encode_png(atlas_w, atlas_h, atlas)
    OUT_PNG.write_bytes(png)
    rows = ",\n".join(f"    [{x}, {y}, {w}, {h}]" for x, y, w, h in placed)
    OUT_JSON.write_text(f'{{\n  "width": {atlas_w},\n  "height": {atlas_h},\n  "sprites": [\n{rows}\n  ]\n}}\n')
    print(f"Packed {len(crops)} character sprites into {OUT_PNG.name} ({atlas_w}x{atlas_h}, {len(png)} bytes)")


if __name__ == "__main__":
    main()
