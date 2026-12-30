"""Makes The Drop example mod's geometry, in Blender, and its level.toml beside it:

    blender -b --factory-startup -P examples/the_drop.py -- mods/the-drop/levels/the-drop/level.glb

A shaft to fall down, with a crowd on its floor and on the balconies on the way. All of them are
the game's own creatures, from the player's copy, and all of them are awake.
"""
import math
import os
import random
import sys

import bpy
from mathutils import Euler

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blender_kit import Shape, empty, mix, texture  # noqa: E402

OUT = sys.argv[-1]
UNITS = 256
random.seed(11)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"

# Metres. The floor of the shaft is at 0.
TOP, SIDES = 84.0, 16
SHAFT, PIT = 17.0, 23.0
LIP = 11.5  # how far in the balconies come
TIERS = [18.0, 31.0, 44.0, 57.0, 70.0]
PODIUM = (0.0, 3.4, 4.2, 3.4)  # x, y, radius, height

creatures = []


def creature(kind, level, at, heading, size=1.0):
    """`heading`: degrees, 0 looks along +y."""
    pos = [round(at[0] * UNITS), round(-at[2] * UNITS), round(at[1] * UNITS)]
    creatures.append(f'[[creature]]\ntype = "{kind}"\nfrom = {level}\npos = {pos}\nfacing = {heading % 360:.1f}\n' + (f"size = {size:.2f}\n" if size != 1 else ""))


# ---- Pictures ----

STEEL, DARK, RUST = (0.38, 0.42, 0.5), (0.13, 0.14, 0.2), (0.5, 0.26, 0.14)
GOLD, BLACK, GLOW = (1.0, 0.75, 0.12), (0.06, 0.06, 0.09), (1.0, 0.5, 0.12)


def near(v, to, by):
    return abs((v - to + 0.5) % 1 - 0.5) < by


def plate(x, y):
    if near(x, 0, 0.02) or near(y, 0, 0.02):
        return DARK
    if any(math.hypot((x - a + 0.5) % 1 - 0.5, (y - b + 0.5) % 1 - 0.5) < 0.022 for a in (0.08, 0.92) for b in (0.08, 0.36, 0.64, 0.92)):
        return mix(STEEL, (1, 1, 1), 0.45)
    drip = max(0, 0.55 - y) * (0.5 + 0.5 * math.sin(x * 47) * math.sin(x * 23 + 1))
    return mix(STEEL, RUST, drip)


def vent(x, y):
    if x < 0.08 or x > 0.92 or y < 0.06 or y > 0.94:
        return STEEL
    return mix(GLOW, (1, 0.9, 0.5), 0.5) if y * 7 % 1 < 0.45 else BLACK


def grate(x, y):
    return mix(DARK, STEEL, 0.45) if near(x, 0, 0.03) or near(y, 0, 0.03) else mix(BLACK, DARK, 0.9 if (x + y) * 8 % 1 < 0.5 else 0.5)


def target(x, y):
    r = math.hypot(x - 0.5, y - 0.5) * 2
    return (0.95, 0.95, 0.92) if int(r * 4) % 2 else (0.9, 0.12, 0.12)


PLATE = texture("plate", plate, 0.06)
VENT = texture("vent", vent, 0.04)
GRATE = texture("grate", grate, 0.05)
TARGET = texture("target", target, 0.03)
HAZARD = texture("hazard", lambda x, y: GOLD if (x + y) * 2 % 1 < 0.5 else BLACK, 0.05)
BEAM = texture("beam", lambda x, y: DARK if abs(x - 0.5) > 0.42 else mix((0.62, 0.16, 0.12), BLACK, 0.8 * (near(x + y * 2, 0, 0.06) or near(x - y * 2, 0, 0.06))), 0.05)
LAMP = texture("lamp", lambda x, y: (1, 0.95, 0.75), 0.02)


def light(x, y, z):
    """Cold at the top, a furnace at the bottom, and a pool of light at every balcony."""
    glow = math.exp(-max(z, 0) / 17)
    pool = max(math.exp(-((z - t - 3) / 3.5) ** 2) for t in TIERS)
    cold = mix((0.16, 0.17, 0.34), (0.42, 0.55, 0.95), max(0, z / TOP) ** 2)
    return tuple(c + 0.6 * p + g * glow for c, p, g in zip(cold, (pool, pool * 0.75, pool * 0.45), (1.7, 0.66, 0.16)))


def ring(k, r, z):
    a = math.tau * k / SIDES
    return (math.cos(a) * r, math.sin(a) * r, z)


def wall(shape, r0, z0, r1, z1, mat, wide=1, tall=1, out=False, flip=1):
    """A band round the shaft from (r0, z0) up to (r1, z1), facing in."""
    for k in range(SIDES):
        m = mat[k % len(mat)] if isinstance(mat, list) else mat
        q = [ring(k + 1, r0, z0), ring(k, r0, z0), ring(k, r1, z1), ring(k + 1, r1, z1)]
        shape.face(q[::-1] if out else q, [(0, 0), (wide, 0), (wide, tall), (0, tall)], m)


# ---- The shaft ----

shaft = Shape()
levels = [0.0, 10.0] + TIERS + [TOP + 14]
for n, (lo, hi) in enumerate(zip(levels, levels[1:])):
    r0, r1 = (PIT, PIT) if n == 0 else (SHAFT, SHAFT)
    if n == 1:
        r0 = r1 = SHAFT
    steps = max(1, round((hi - lo) / 6.5))
    for s in range(steps):
        a, b = lo + (hi - lo) * s / steps, lo + (hi - lo) * (s + 1) / steps
        wall(shaft, r0, a, r1, b, [PLATE, PLATE, VENT, PLATE] if s % 2 == 0 else PLATE, 2, 2)
# The pit is wider than the shaft: its ceiling.
wall(shaft, PIT, 10.0, SHAFT, 10.0, PLATE, 2, 2)
CELL = 3.0
n = math.ceil(PIT / CELL)
for i in range(-n, n):
    for j in range(-n, n):
        q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
        if min(math.hypot(a, b) for a, b in q) * CELL < PIT:
            shaft.face([(a * CELL, b * CELL, 0) for a, b in q], [(a - i, b - j) for a, b in q], GRATE)
for z in TIERS:
    wall(shaft, SHAFT, z, LIP, z, GRATE, 2, 2, out=True)  # top
    wall(shaft, LIP, z - 0.9, LIP, z, HAZARD, 4, 0.8, out=True)  # edge
    wall(shaft, SHAFT, z - 2.4, LIP, z - 0.9, PLATE, 2, 2)  # under it
for k in range(0, SIDES, 2):
    a = math.tau * k / SIDES
    shaft.box((math.cos(a) * (SHAFT - 0.3), math.sin(a) * (SHAFT - 0.3), TOP / 2 + 12), (1.0, 1.0, TOP + 4), BEAM, a, tile=2)
x, y, r, h = PODIUM
for k in range(24):
    a, b = math.tau * k / 24, math.tau * (k + 1) / 24
    p = lambda t, z, q=1: (x + math.cos(t) * r * q, y + math.sin(t) * r * q, z)
    shaft.face([p(0, h, 0), p(a, h), p(b, h)], [(0.5, 0.5)] + [(0.5 + 0.5 * math.cos(t), 0.5 + 0.5 * math.sin(t)) for t in (a, b)], TARGET)
    shaft.face([p(a, 0), p(b, 0), p(b, h), p(a, h)], [(k / 4, 0), ((k + 1) / 4, 0), ((k + 1) / 4, 1), (k / 4, 1)], HAZARD)
shaft.make("Shaft", paint=light)

# The plank he goes off.
plank = Shape()
plank.box((0, -SHAFT / 2 - 1.5, TOP - 0.3), (2.4, SHAFT - 3.0, 0.6), (GRATE, HAZARD), tile=2)
plank.make("Plank", paint=lambda *_: (0.8, 0.85, 1))
empty("start", (0, -5.5, TOP + 0.05), math.pi)

# Lifts going up and down past him, on their cables.
for k, (a, up, seconds, phase) in enumerate([(0.35, 1, 9, 0.2), (2.75, -1, 11, 0.6), (4.0, 1, 8, 0.5), (5.45, -1, 10, 0.05)]):
    px, py = math.cos(a) * 9.6, math.sin(a) * 9.6
    cable = Shape()
    cable.box((px, py, TOP / 2 + 12), (0.12, 0.12, TOP), BEAM)
    cable.make(f"ghost cable {k}")
    car = Shape()
    car.box((0, 0, 0), (2.2, 2.2, 0.3), HAZARD)
    car.box((0, 0, 2.8), (2.2, 2.2, 0.3), HAZARD)
    for u in (-1, 1):
        for v in (-1, 1):
            car.box((u, v, 1.4), (0.2, 0.2, 2.6), BEAM)
    car.box((0, 0, 2.55), (1.2, 1.2, 0.2), LAMP)
    o = car.make(f"ghost lift {k}", (px, py, 20))
    for f in range(0, 24 * seconds + 1, 4):
        t = f / (24 * seconds)
        o.location = (px, py, 44 + up * 30 * math.cos(math.tau * (t + phase)))
        o.keyframe_insert("location", frame=1 + f)

# ---- The crowd ----

WALK = [("ZURG1", 1), ("ZURG3", 1), ("SHINY", 5), ("RATTLE", 10), ("FATBLOKE", 11), ("ARMY", 2), ("MUM", 7), ("PILOT", 13)]
# (Not ZGCAR: those fly at him from anywhere, and hide his landing.)
FIGHT = WALK + [("BUZZARD", 11), ("ZPOD", 4), ("FSAUCE", 8)]
# (Nor buzzards on the balconies: they'd stop his fall.)
WATCH = WALK + [("ZPOD", 4), ("FSAUCE", 8), ("REX", 1), ("HAMM", 1), ("MRPOT", 1), ("SLINKY", 4), ("JESSIE", 11), ("WOODY", 15), ("BOPEEP", 1), ("FTYKE", 4), ("ROCKY", 13), ("DUCKS", 5), ("RC", 1), ("BULLSEYE", 11)]
SPACE = float(os.environ.get("SPACE", 1.5))


def inward(x, y):
    return math.degrees(math.atan2(-x, -y)) + random.uniform(-15, 15)


bag = []


def pick(kinds):
    """Each in turn, shuffled, so that none is missing and none is beside itself often."""
    global bag
    if not bag:
        bag = random.sample(kinds, len(kinds))
    return bag.pop()


floor = 0
r = PODIUM[2] + 1.8
while r < PIT + PODIUM[1]:
    n = int(math.tau * r / SPACE)
    for k in range(n):
        a = math.tau * (k + random.uniform(-0.2, 0.2)) / n + r
        q = r + random.uniform(-0.3, 0.3)
        px, py = PODIUM[0] + math.cos(a) * q, PODIUM[1] + math.sin(a) * q
        if math.hypot(px, py) > PIT - 1.2:
            continue
        # (What flies would be on the podium with him before he's landed.)
        creature(*pick(WALK if r < 9 else FIGHT), (px, py, 0), inward(px, py - PODIUM[1]))
        floor += 1
    r += SPACE
bag = []
for z in TIERS:
    n = 78
    for k in range(n):
        a = math.tau * (k + random.uniform(-0.2, 0.2)) / n
        q = LIP + (1.0 if k % 2 else 3.0) + random.uniform(-0.2, 0.2)
        px, py = math.cos(a) * q, math.sin(a) * q
        creature(*pick(WATCH), (px, py, z), inward(px, py))

bpy.context.scene.frame_set(1)
bpy.ops.export_scene.gltf(filepath=OUT, export_format="GLB", export_yup=True, export_vertex_color="ACTIVE", export_all_vertex_colors=True)

with open(os.path.join(os.path.dirname(OUT), "level.toml"), "w") as f:
    f.write(f"""# A long way down. Made by examples/the_drop.py, in Blender. How to make a level:
# https://github.com/opents2-project/OpenToyStory2/blob/main/docs/modding-levels.md
name = "The Drop"
author = "OpenToyStory2"
description = "{len(creatures)} creatures are waiting for you to step off the plank. Dying puts you back on it."

base = 10
blank = true
geometry = "level.glb"
lives = 9

# Dying puts him straight back on the plank.
[course]

""")
    f.write("\n".join(creatures))
print("DONE", len(creatures), "creatures,", floor, "of them on the floor")
