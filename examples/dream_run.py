"""Makes the Dream Run example mod's geometry, in Blender, and its level.toml beside it:

    blender -b --factory-startup -P examples/dream_run.py -- mods/dream-run/levels/dream-run/level.glb

What Buzz stands on mostly never moves and isn't drawn ("invisible ..."); what's seen flies into
place just ahead of him ("ghost ..."), played by triggers. The toys are the game's own creatures,
from the player's copy.
"""
import math
import os
import random
import sys

import bpy
import numpy as np
from mathutils import Euler, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blender_kit import Shape, box, empty, mix, picture, texture  # noqa: E402

OUT = sys.argv[-1]
UNITS = 256
random.seed(7)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"

SEA = -120.0
RUN = 6.56  # metres a second
SPEED = 2.8  # the slide's

creatures, triggers = [], []


def units(at):
    return [round(at[0] * UNITS), round(-at[2] * UNITS), round(at[1] * UNITS)]


def creature(kind, level, at, heading, size, rides=None):
    """`heading`: degrees, 0 looks along +y (away from the start), 180 back at it."""
    extra = f'rides = "{rides}"\n' if rides else ""
    creatures.append(f'[[creature]]\ntype = "{kind}"\nfrom = {level}\npos = {units(at)}\nfacing = {float(heading % 360)}\nsize = {size:.2f}\nstill = true\n{extra}')


def trigger(at, radius, *run):
    lines = ", ".join(f'"{r}"' for r in run)
    triggers.append(f"[[trigger]]\npos = {[float(v) for v in units(at)]}\nradius = {radius * UNITS:.1f}\nrun = [{lines}]\n")


# ---- Pictures ----

WHITE, BLACK, CREAM = (0.97, 0.96, 0.93), (0.07, 0.05, 0.12), (0.98, 0.9, 0.78)
PINK, GOLD, TEAL, VIOLET = (0.98, 0.3, 0.55), (1.0, 0.76, 0.2), (0.1, 0.75, 0.75), (0.4, 0.15, 0.65)
HORIZON = (1.0, 0.62, 0.32)


def sky():
    w, h = 1536, 768
    u, v = np.meshgrid((np.arange(w) + 0.5) / w, (np.arange(h) + 0.5) / h)
    up = v * 2 - 1
    stops = [(-1, (0.1, 0.02, 0.2)), (-0.12, (0.55, 0.12, 0.42)), (0.0, HORIZON), (0.06, (1.0, 0.45, 0.4)), (0.2, (0.8, 0.2, 0.55)), (0.42, (0.35, 0.1, 0.55)), (0.75, (0.08, 0.05, 0.3)), (1, (0.03, 0.02, 0.14))]
    rgb = np.stack([np.interp(up, [s[0] for s in stops], [s[1][k] for s in stops]) for k in range(3)], -1)
    # Curling clouds: waves bent by waves. Whole numbers of turns, so that the ends meet.
    t = math.tau * u
    x, y = 6 * t, up * 26
    for k in range(1, 5):
        x, y = x + 0.9 * np.sin(y * 0.8 * k + 3 * t) / k, y + 1.1 * np.cos(2 * t * k + y * 0.3) / k
    cloud = np.clip((np.sin(y + np.sin(x)) - 0.35) * 1.8, 0, 1) * np.exp(-((up - 0.2) / 0.22) ** 2)
    lit = np.array([1.0, 0.78, 0.62])
    rgb += (lit - rgb) * (cloud * 0.75)[..., None]
    # Stars, thicker higher up.
    r = np.random.default_rng(3)
    for _ in range(1500):
        sx, sy = r.integers(0, w), int(h * (0.62 + 0.38 * r.random()))
        size = 2 if r.random() < 0.12 else 1
        rgb[sy:sy + size, sx:sx + size] = np.array([1, 0.95, 0.85]) * r.uniform(0.6, 1)
    rgb = np.round(np.clip(rgb, 0, 1) * 63) / 63
    img = bpy.data.images.new("sky", w, h)
    img.pixels = np.concatenate([rgb, np.ones((h, w, 1))], -1).astype(np.float32).ravel()
    return picture("sky", img)


def clock(x, y):
    dx, dy = x - 0.5, y - 0.5
    r, a = math.hypot(dx, dy), math.atan2(dx, dy) / math.tau
    hour = abs((a * 12 + 0.5) % 1 - 0.5) / 12 * math.tau * r
    minute = abs((a * 60 + 0.5) % 1 - 0.5) / 60 * math.tau * r
    if r > 0.485 or 0.44 < r < 0.45:
        return VIOLET
    if (0.33 < r < 0.42 and hour < 0.012) or (0.4 < r < 0.43 and minute < 0.004):
        return BLACK
    swirl = 0.5 + 0.5 * math.sin(math.tau * (a * 3 + r * 5))
    return mix((1.0, 0.93, 0.7), (1.0, 0.72, 0.42), swirl * 0.6) if r <= 0.44 else GOLD


def rainbow(x, y):
    bands = [(1.0, 0.2, 0.3), (1.0, 0.55, 0.15), (1.0, 0.88, 0.2), (0.25, 0.85, 0.4), (0.2, 0.6, 1.0), (0.55, 0.3, 0.95)]
    if x < 0.04 or x > 0.96:
        return WHITE
    c = bands[min(int((x - 0.04) / 0.92 * 6), 5)]
    return mix(c, WHITE, 0.6) if (y * 2 + abs(x - 0.5)) % 1 < 0.12 else c


def face(ch_colour, spots):
    """A die's face: `spots` at places in thirds."""
    def draw(x, y):
        if min(x, y, 1 - x, 1 - y) < 0.06:
            return mix(ch_colour, BLACK, 0.35)
        return WHITE if any(math.hypot(x - a, y - b) < 0.09 for a, b in spots) else ch_colour
    return draw


SPOTS = [[(0.5, 0.5)], [(0.28, 0.28), (0.72, 0.72)], [(0.25, 0.25), (0.5, 0.5), (0.75, 0.75)], [(0.28, 0.28), (0.72, 0.72), (0.28, 0.72), (0.72, 0.28)]]
SKY = sky()
CLOCK = texture("clock", clock, 0.02, 256)
CHECK = texture("check", lambda x, y: CREAM if (x < 0.5) == (y < 0.5) else (0.3, 0.1, 0.45), 0.03)
MARBLE = texture("marble", lambda x, y: CREAM if (x < 0.5) == (y < 0.5) else PINK, 0.03)
RAINBOW = texture("rainbow", rainbow, 0.03)
IVORY = texture("ivory", lambda x, y: mix(CREAM, (0.75, 0.68, 0.6), 1) if min(x, 1 - x) < 0.03 else CREAM, 0.02)
EBONY = texture("ebony", lambda x, y: (0.2, 0.16, 0.3) if min(x, y, 1 - x, 1 - y) < 0.08 else BLACK, 0.02)
STRIPE = texture("stripe", lambda x, y: PINK if (x + y) * 2 % 1 < 0.5 else CREAM, 0.03)
HAZARD = texture("hazard", lambda x, y: GOLD if (x + y) * 2 % 1 < 0.5 else BLACK, 0.03)
PLANET = texture("planet", lambda x, y: mix(TEAL, (0.95, 0.85, 0.7), 0.5 + 0.5 * math.sin(y * 40 + 2 * math.sin(x * math.tau * 2))), 0.02)
RING = texture("ring", lambda x, y: mix(GOLD, PINK, 0.5 + 0.5 * math.sin(y * 30)), 0.02)
ROCK = texture("rock", lambda x, y: mix((0.5, 0.25, 0.55), (0.25, 0.1, 0.4), 0.5 + 0.5 * math.sin(x * 19 + 4 * math.sin(y * 13))), 0.05)
DICE = [texture("dice", face(c, s)) for c, s in zip((PINK, TEAL, GOLD, VIOLET), SPOTS)]
# (What isn't drawn: only the name counts.)
SLIDE = texture("slippery", rainbow)
DEADLY = texture("deadly", lambda x, y: BLACK)


def disc(shape, at, r, mat, n=40, up="y", r0=0.0):
    """A round face: `up` "y" stands and looks back at the start, "z" lies flat."""
    def p(a, q):
        c, s = math.cos(a), math.sin(a)
        return (at[0] + c * q, at[1], at[2] + s * q) if up == "y" else (at[0] + c * q, at[1] + s * q, at[2])
    for i in range(n):
        a, b = math.tau * i / n, math.tau * (i + 1) / n
        if r0:
            shape.face([p(a, r0), p(a, r), p(b, r), p(b, r0)], [(i / n, 0), (i / n, 1), ((i + 1) / n, 1), ((i + 1) / n, 0)], mat)
        else:
            uv = lambda a: (0.5 + 0.5 * math.cos(a), 0.5 + 0.5 * math.sin(a))
            shape.face([p(0, 0), p(a, r), p(b, r)], [(0.5, 0.5), uv(a), uv(b)], mat)


def island(shape, at, r, top, flip=1, tall=1.6):
    """A round top with rock tapering away under it; `flip` -1 hangs it upside down."""
    x, y, z = at
    n = 14
    disc(shape, at, r, top, n, "z")
    rings = [(1.0, 0.0), (0.85, 0.3), (0.5, 0.75), (0.16, 1.15), (0.0, tall)]
    jag = [random.uniform(0.85, 1.1) for _ in range(n)]
    for (q0, d0), (q1, d1) in zip(rings, rings[1:]):
        for i in range(n):
            def p(k, q, d):
                a = math.tau * k / n
                j = 1 if q == 1 else jag[k % n]
                return (x + math.cos(a) * q * r * j, y + math.sin(a) * q * r * j, z - flip * d * r * j)
            shape.face([p(i, q1, d1), p(i + 1, q1, d1), p(i + 1, q0, d0), p(i, q0, d0)], [(i / 3, d1), ((i + 1) / 3, d1), ((i + 1) / 3, d0), (i / 3, d0)], ROCK)


# ---- Things that fly ----


def ease(t):
    """0 to 1, a little past it and back."""
    t = min(max(t, 0), 1) - 1
    return 1 + 2.2 * t ** 3 + 1.2 * t ** 2


def fly(o, there, spin, delay, seconds, fall=None):
    """From `there` (turned by `spin`) to where it is after `delay`; `fall`: when it drops away."""
    home = Vector(o.location)
    end = round(24 * (delay + seconds))
    frames = list(range(1 + round(24 * delay), end + 2))
    for f in [1, *frames]:
        k = ease((f - 1 - 24 * delay) / (24 * seconds))
        o.location = Vector(there).lerp(home, k)
        o.rotation_euler = Euler([a * (1 - k) for a in spin])
        o.keyframe_insert("location", frame=f)
        o.keyframe_insert("rotation_euler", frame=f)
    if fall:
        first = 1 + round(24 * fall)
        for f in range(0, 40, 2):
            t = f / 24
            o.location = home + Vector((0, 0, -12 * t * t))
            o.rotation_euler = Euler((0.5 * t * t, 0.35 * t * t, 0))
            o.keyframe_insert("location", frame=first + f)
            o.keyframe_insert("rotation_euler", frame=first + f)


def spin(o, axis, seconds, turns=1):
    n = 16
    for k in range(n + 1):
        turn = [0, 0, 0]
        turn[axis] = math.tau * turns * k / n
        o.rotation_euler = Euler(turn)
        o.keyframe_insert("rotation_euler", frame=1 + round(24 * seconds * k / n))


def scatter(near, far):
    a, d = random.uniform(0, math.tau), random.uniform(near, far)
    return Vector((math.cos(a) * d, random.uniform(-4, 14), math.sin(a) * d * 0.8))


def tumble(most=5):
    return [random.uniform(-most, most) for _ in range(3)]


# ---- The course ----

start = Shape()
island(start, (0, -5, 0), 5, MARBLE)
start.make("Island")
empty("start", (0, -3.0, 0.05), math.pi)

# A keyboard that plays itself under him.
KEYS = 9
box("invisible keys", (0, KEYS / 2 - 0.25, -0.5), (3.4, KEYS + 0.5, 1), IVORY)
for k in range(KEYS):
    for name, x, y, z, size, mat in [("white", 0, k + 0.5, -0.25, (3.6, 0.94, 0.5), IVORY)] + ([("black", -0.9, k + 1.0, 0.05, (1.8, 0.5, 0.2), EBONY)] if k % 7 not in (2, 6) and k < KEYS - 1 else []):
        o = box(f"ghost {name} {k}", (x, y, z), size, mat)
        fly(o, (random.choice((-1, 1)) * random.uniform(5, 12), y + random.uniform(0, 6), random.uniform(-9, 9)), tumble(), max(0, (k + 1.5) / RUN - 0.45), 0.45)
trigger((0, -1.6, 0.9), 1.0, *[f"play {o.name}" for o in bpy.data.objects if o.name.startswith(("ghost white", "ghost black"))])

# Dice that come up out of nowhere and don't stay.
STEPS = [(0.0, 15.6, 0.8), (0.9, 23.6, 1.8), (-0.8, 31.6, 2.8)]
FLY, STAY = 0.85, 3.6
before = [(0, 3.5, 0)] + STEPS[:-1]
for k, (at, last) in enumerate(zip(STEPS, before)):
    size = 2.8
    o = box(f"Die {k}", (at[0], at[1], at[2] - size / 2), (size,) * 3, (DICE[k], DICE[(k + 1) % 4]))
    side = -1 if k % 2 else 1
    fly(o, (side * 14, at[1] + 10, -16 + 8 * k), (4, 3 * side, 2), 0, FLY, STAY)
    ghosts = []
    for j in range(5):
        # Small change that comes along and hangs about it.
        g = box(f"ghost bit {k} {j}", (at[0] + random.uniform(-4, 4), at[1] + random.uniform(-3, 3), at[2] - random.uniform(2, 6)), (random.uniform(0.3, 0.9),) * 3, random.choice(DICE))
        fly(g, Vector(g.location) + scatter(12, 26), tumble(), 0.05 * j, 1.0, STAY)
        ghosts.append(f"play {g.name}")
    mid = (last[0], last[1] - (0 if k == 0 else 3.6), last[2] + 1.8)
    trigger(mid, 2.0 if k == 0 else 2.6, f"play Die {k}", *ghosts)

# Hammers that swing through the gaps.
for k, (y, x, z, phase) in enumerate([(19.6, 0.5, 4.6, 0.0), (27.6, 0.1, 5.6, 0.5)]):
    arm = 9.0
    for ghost in (True, False):
        s = Shape()
        if ghost:
            s.box((0, 0, -arm / 2), (0.25, 0.25, arm), STRIPE, tile=1)
            s.box((0, 0, -arm), (2.6, 1.1, 1.3), HAZARD)
            s.box((0, 0, 0), (0.8, 0.8, 0.8), DICE[2])
        else:
            s.box((0, 0, -arm), (2.6, 1.1, 1.3), HAZARD, ends=False)
        o = s.make(f"{'ghost' if ghost else 'invisible'} hammer {k}", (x, y, z + arm))
        for f in range(0, 24 * 5 + 1, 2):
            o.rotation_euler = Euler((0, 1.25 * math.cos(math.tau * (f / 24 / 1.9 + phase)), 0))
            o.keyframe_insert("rotation_euler", frame=1 + f)
trigger((0, 7.0, 1), 1.6, "play ghost hammer 0", "play invisible hammer 0")
trigger((0, 15.6, 1.7), 1.6, "play ghost hammer 1", "play invisible hammer 1")

# ---- The slide: a rainbow that puts itself together ----

WIDTH, WALL, DROP, BANK = 7.0, 1.4, 0.46, 0.22
path, leans = [(0.0, 36.6, 3.4, math.pi / 2)], [0.0]
for n, bend in [(9, 0), (11, -30), (18, 60), (11, -30), (5, 0)]:
    for _ in range(n):
        x, y, z, a = path[-1]
        b = math.radians(bend) / n
        path.append((x + math.cos(a + b / 2), y + math.sin(a + b / 2), z - DROP, a + b))
        leans.append(math.copysign(BANK, b) if b else 0.0)
END = len(path) - 1
leans = [sum(leans[max(0, s - 4):s + 5]) / len(leans[max(0, s - 4):s + 5]) for s in range(len(leans))]


def on(s, side=0.0, up=0.0):
    x, y, z, a = path[s]
    return (x + math.sin(a) * side, y - math.cos(a) * side, z + up + leans[s] * side)


half = WIDTH / 2
hold = Shape()
for s in range(END):
    hold.face([on(s, -half), on(s, half), on(s + 1, half), on(s + 1, -half)], [(0, 0), (1, 0), (1, 1), (0, 1)], SLIDE)
    for side in (-half, half):
        hold.face([on(s, side), on(s + 1, side), on(s + 1, side, 5), on(s, side, 5)], [(0, 0), (1, 0), (1, 1), (0, 1)], STRIPE)
hold.make("invisible slide")
x, y, z, _ = path[0]
box("invisible pad", (x, y - 0.5, z - 0.5), (WIDTH, 1.2, 1), MARBLE)
o = box("ghost pad", (x, y - 0.5, z - 0.5), (WIDTH, 1, 1), MARBLE, tile=2)
fly(o, (0, y + 25, z - 25), (2, 0, 3), 0, 0.9)
PIECE = 3
pieces = []
for n, first in enumerate(range(0, END, PIECE)):
    last = min(first + PIECE, END)
    c = Vector(on((first + last) // 2))
    s = Shape()
    rel = lambda *a: tuple(Vector(on(*a)) - c)
    for k in range(first, last):
        v0, v1 = (k % 6) / 6, (k % 6 + 1) / 6
        s.face([rel(k, -half), rel(k, half), rel(k + 1, half), rel(k + 1, -half)], [(0, v0), (1, v0), (1, v1), (0, v1)], RAINBOW)
        for side in (-half, half):
            s.face([rel(k, side), rel(k + 1, side), rel(k + 1, side, WALL), rel(k, side, WALL)], [(v0, 0), (v1, 0), (v1, 0.5), (v0, 0.5)], STRIPE)
    o = s.make(f"ghost slide {n}", c)
    fly(o, c + scatter(9, 30), tumble(4), 0, 0.8)
    pieces.append((first, o.name))
AHEAD, EVERY = 30, 6
trigger((STEPS[1][0], STEPS[1][1] + 1, STEPS[1][2] + 1), 2.2, "play ghost pad", *[f"play {name}" for first, name in pieces if first < 12])
trigger((x, y - 1, z + 1.5), 3.4, f"set slide speed {SPEED}", "play ghost Colossus", *[f"play {name}" for first, name in pieces if 12 <= first < AHEAD])
for s in range(EVERY, END, EVERY):
    names = [f"play {name}" for first, name in pieces if s + AHEAD - EVERY <= first < s + AHEAD]
    if names:
        trigger(on(s, 0, 1), half, *names)
for s, size in ((16, 2.6), (30, 2.8), (44, 3.0)):
    creature("HOOLA", 7, on(s, 0, 2.2), 90 - math.degrees(path[s][3]) + 90, size)

# ---- The leap, and the clock he lands on ----

x, y, z, _ = path[END]
LAND = (x, y + 25.0, z - 11.0)
creature("HOOLA", 7, (x, y + 11, z - 1.5), 90, 4.2)
dial = Shape()
island(dial, LAND, 11, CLOCK, tall=1.3)
dial.make("Dial")
trigger((LAND[0], LAND[1], LAND[2] + 1), 9, "set slide speed 1")

# Under the hops: no long wait for another go.
box("invisible drop", (0, 26, -15), (120, 34, 0.5), DEADLY)

# ---- The dream ----

dome = Shape()
# (A level can be 1172 m across.)
N, M, R = 48, 24, 580.0
for i in range(N):
    for j in range(M):
        def p(i, j):
            a, b = math.tau * i / N, math.pi * (j / M - 0.5)
            return (R * math.cos(b) * math.sin(a), 100 + R * math.cos(b) * math.cos(a), R * math.sin(b))
        q = ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))
        # (Up the picture is the sine of how high it looks, so that the horizon is stretched.)
        dome.face([p(*k) for k in q], [(a / N + 0.5, 0.5 + 0.5 * math.sin(math.pi * (b / M - 0.5))) for a, b in q], SKY)
dome.make("ghost sky", paint=lambda *_: (1, 1, 1))


def swell(x, y):
    return SEA + 9 * math.sin(x / 47) * math.cos(y / 61) + 5 * math.sin((x + y) / 29)


sea = Shape()
CELL = 20
for i in range(-29, 29):
    for j in range(-24, 34):
        c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
        if math.hypot(i * CELL, j * CELL - 100) > R - 15:
            continue
        sea.face([(a * CELL, b * CELL, swell(a * CELL, b * CELL)) for a, b in c], [(a - i, b - j) for a, b in c], CHECK)


def haze(x, y, z):
    far = min(1, math.hypot(x, y - 60) / 520)
    lift = 0.75 + (z - SEA) / 45
    return tuple(max(0, lift * v) for v in mix((1, 0.85, 1), (1.5, 0.75, 0.6), far))


sea.make("ghost sea", paint=haze)

# The clock behind it all, its hands racing.
CX, CY, CZ, CR = 0, 460, 60, 150
o = Shape()
disc(o, (0, 0, 0), CR, CLOCK, 64)
o.make("ghost clock", (CX, CY, CZ), paint=lambda *_: (1, 1, 1))
for name, long, wide, seconds in (("minute", 0.8, 5, 6), ("hour", 0.52, 8, 40)):
    s = Shape()
    q = CR * long
    s.face([(-wide, -2, -q * 0.15), (wide, -2, -q * 0.15), (wide * 0.7, -2, q * 0.8), (0, -2, q), (-wide * 0.7, -2, q * 0.8)], [(0, 0), (1, 0), (1, 0.8), (0.5, 1), (0, 0.8)], EBONY)
    o = s.make(f"ghost {name} hand", (CX, CY - 3, CZ), paint=lambda *_: (0.8, 0.5, 1))
    spin(o, 1, seconds, -1)

# Zurg, who comes up out of the sea in front of it.
ZY = 330
o = box("ghost Colossus", (0, ZY, SEA - 60), (4, 4, 4), ROCK)
RISE = 205
# His face first, low enough to see from the slide, and all of him for the landing.
for f in range(0, 24 * 9 + 1):
    t = f / 24
    k = 0.55 * (1 - (1 - min(t / 2, 1)) ** 3)
    u = min(max((t - 4.2) / 3.4, 0), 1)
    k += 0.24 * u * u * (3 - 2 * u)
    shake = 1.2 * math.sin(f * 2.1) * (t < 2 or 0 < u < 1)
    o.location = (shake, ZY, SEA - 60 - RISE * (1 - k))
    o.keyframe_insert("location", frame=1 + f)
creature("ZEMP", 12, (0, ZY, SEA - 25 - RISE), 180, 62, "ghost Colossus")

# Toys going round and round it all, clear of both ends of the way.
o = box("ghost carousel", (0, 70, 10), (0.2, 0.2, 0.2), HAZARD)
spin(o, 2, 36)
ROUND = [("SHEEP", 1, 7), ("RC", 1, 4), ("MRPOT", 1, 6), ("SLINKY", 4, 6), ("HAMM", 1, 6), ("ROCKY", 13, 6), ("DUCKS", 5, 3), ("FTYKE", 4, 6), ("SHEEP", 1, 7), ("BPLANE", 5, 5)]
for k, (kind, level, size) in enumerate(ROUND):
    a = math.tau * k / len(ROUND)
    at = (92 * math.sin(a), 70 + 92 * math.cos(a), 10 + 12 * math.sin(a * 3))
    creature(kind, level, at, math.degrees(a) + 90, size * 1.45, "ghost carousel")

world = Shape()


def stilts(kind, level, x, y, size, body, length, width, heading):
    """A creature a long way up on four thin legs."""
    z = 5 + random.uniform(-12, 12)
    creature(kind, level, (x, y, z), heading, size)
    a = math.radians(-heading)
    for u in (-1, 1):
        for v in (-1, 1):
            px, py = u * width * size / 2, v * length * size / 2
            fx, fy = x + px * math.cos(a) - py * math.sin(a), y + px * math.sin(a) + py * math.cos(a)
            low = SEA - 12
            knee = (low + z) / 2
            for lo, hi, w in ((low, knee, 0.8), (knee, z, 1.2)):
                world.box((fx, fy, (lo + hi) / 2), (w, w, hi - lo), STRIPE, tile=6)
            world.box((fx, fy, knee), (3, 3, 3), DICE[1])


stilts("BULLSEYE", 11, -75, 150, 15, 0, 1.4, 0.45, 125)
stilts("BULLSEYE", 11, 95, 235, 17, 0, 1.4, 0.45, 230)
stilts("REX", 1, 80, 95, 9, 0, 1.6, 1.4, 215)
stilts("SHEEP", 1, -130, 250, 24, 0, 0.7, 0.5, 150)

# Islands: some the right way up, some not, with towers of dice.
for x, y, z, r, flip in [(-52, 45, 34, 12, -1), (48, 62, 42, 14, -1), (-85, 105, 62, 20, -1), (90, 150, 75, 24, -1), (-34, 20, -20, 7, 1), (36, 34, -14, 6, 1), (-48, 88, -34, 9, 1), (50, 112, -46, 10, 1), (-150, 190, 95, 30, -1), (160, 260, 110, 34, -1)]:
    island(world, (x, y, z), r, CHECK if flip < 0 else MARBLE, flip)
    for _ in range(4):
        a, d, h = random.uniform(0, math.tau), random.uniform(0, r * 0.6), 0
        for _ in range(random.randint(1, 5)):
            e = r * random.uniform(0.16, 0.3)
            world.box((x + math.cos(a) * d, y + math.sin(a) * d, z + flip * (h + e / 2)), (e,) * 3, random.choice(DICE), random.uniform(0, 1.5))
            h += e
# Loose dice, everywhere but on the way.
for _ in range(150):
    x, y, z = random.uniform(-140, 140), random.uniform(-20, 300), random.uniform(-70, 90)
    if abs(x) < 22 + max(0, 12 - z) * 0.3 or (abs(x) < 60 and y > 150):
        continue
    o = random.uniform(0.6, 3.5)
    world.box((x, y, z), (o,) * 3, random.choice(DICE), random.uniform(0, 1.5))
world.make("ghost dream")

o = Shape()
o.ball((0, 0, 0), 48, PLANET)
o.make("ghost planet", (-230, 420, 170))
o = Shape()
disc(o, (0, 0, 0), 92, RING, 48, "z", 62)
o = o.make("ghost ring", (-230, 420, 170))
o.rotation_euler = Euler((0.45, 0.3, 0))
o = Shape()
o.ball((0, 0, 0), 26, MARBLE)
o.make("ghost moon", (215, 400, 190))

bpy.context.scene.frame_set(1)
bpy.ops.export_scene.gltf(filepath=OUT, export_format="GLB", export_yup=True, export_vertex_color="ACTIVE", export_all_vertex_colors=True)

with open(os.path.join(os.path.dirname(OUT), "level.toml"), "w") as f:
    f.write(f"""# Ten seconds of a dream. Made by examples/dream_run.py, in Blender. How to make a level:
# https://github.com/opents2-project/OpenToyStory2/blob/main/docs/modding-levels.md
name = "Dream Run"
author = "OpenToyStory2"
description = "Run, and don't stop: it builds itself ahead of you and falls away behind. Fall and you start again."

base = 7
blank = true
music = 12
geometry = "level.glb"
lives = 9

[goal]
reach = {[float(v) for v in units((LAND[0], LAND[1] + 6, LAND[2] + 0.9))]}
radius = 1000.0

# Falling puts him straight back at the start.
[course]
fall = {-(LAND[2] - 14) * UNITS:.1f}

""")
    f.write("\n".join(triggers + creatures))
print("DONE", END, "m of slide; lands at", [round(v, 1) for v in LAND], len(triggers), "triggers", len(creatures), "creatures")
