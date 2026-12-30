"""Makes the Slide Race example mod's geometry, in Blender:

    blender -b --factory-startup -P examples/slide_race.py -- mods/slide-race/levels/slide-race/level.glb

It prints the hoops and triggers for level.toml, in the game's units. Everything here could be
made by hand in Blender too: see docs/modding-levels.md.
"""
import math
import random
import sys

import bpy

OUT = sys.argv[-1]
WIDTH = 8.0
WALL = 2.2
SLOPE = 0.38
TOP = 95.0
# How far the bends lean in (rise to a metre across)
BANK = 0.25
GROUND = -100.0
UNITS = 256
# The slide: straight (metres) or a bend (radius, degrees to the left).
PARTS = [22, (26, 90), 14, (26, -180), 14, (26, 90), 30, (22, -90), 16, (22, 180), 36, (22, -90), 30]
# Metres along, and to the right of the middle.
HOOPS = [(12, 0.0), (36, 1.0), (56, -1.0), (88, -1.0), (111, -2.2), (142, -1.0), (182, 1.0), (224, 0.6), (262, -2.5), (300, 1.0), (345, -0.4), (406, -1.4), (440, -1.6)]
# Speed strips: metres along, and how fast he slides from there (1 is the game's own).
BOOSTS = [(68, 1.7), (206, 1.9), (368, 2.1)]
# Blocks that cross the slide, over and over: metres along, and the frames they take to cross.
SWEEPERS = [(73, 40), (166, 34), (232, 30), (388, 26)]
DOOR = 125

random.seed(2)
bpy.ops.wm.read_factory_settings(use_empty=True)

# ---- Textures, drawn here: 64 x 64, from a function of x and y (0 to 1, y up) ----

PX = 64


def mix(a, b, t):
    return tuple(p + (q - p) * t for p, q in zip(a, b))


def texture(name, draw, grain=0.05):
    """A material with a picture on it. Its name can mean something: "slippery" makes a slide."""
    img = bpy.data.images.new(name, PX, PX)
    px = []
    for y in range(PX):
        for x in range(PX):
            c = draw((x + 0.5) / PX, (y + 0.5) / PX)
            n = random.uniform(-grain, grain)
            px += [min(max(v + n, 0), 1) for v in c] + [1]
    img.pixels = px
    img.pack()
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    node = m.node_tree.nodes.new("ShaderNodeTexImage")
    node.image = img
    m.node_tree.links.new(node.outputs["Color"], m.node_tree.nodes["Principled BSDF"].inputs["Base Color"])
    return m


WHITE, BLACK = (0.95, 0.95, 0.92), (0.1, 0.1, 0.12)
RED, YELLOW, GREEN, SKY = (0.85, 0.15, 0.12), (0.98, 0.78, 0.12), (0.2, 0.65, 0.25), (0.2, 0.5, 0.9)


def chevrons(back, front, thick):
    """Arrows pointing up the picture."""
    def draw(x, y):
        edge = 0.04 < x < 0.96
        return front if edge and (y + abs(x - 0.5)) % 0.5 < thick else back
    return draw


def ice(x, y):
    base = mix((0.25, 0.6, 0.95), (0.45, 0.8, 1.0), 0.5 + 0.5 * math.sin(math.tau * (2 * y + 0.12 * math.sin(math.tau * x * 2))))
    if x < 0.03 or x > 0.97:
        return WHITE
    return mix(base, WHITE, 0.55) if (y + abs(x - 0.5) * 0.6) % 1 < 0.09 else base


def stripes(a, b, n=2):
    return lambda x, y: a if ((x + y) * n) % 1 < 0.5 else b


def planks(x, y):
    row = int(y * 4)
    if (y * 4) % 1 < 0.06 or (x + row * 0.37) % 1 < 0.02:
        return (0.3, 0.17, 0.08)
    tone = 0.5 + 0.5 * math.sin(math.tau * (y * 9 + 0.3 * math.sin(math.tau * x) + row))
    return mix((0.62, 0.38, 0.18), (0.78, 0.52, 0.27), tone * 0.6 + (row % 2) * 0.3)


def checks(a, b):
    return lambda x, y: a if (x < 0.5) == (y < 0.5) else b


def carpet(x, y):
    a, b = (0.32, 0.24, 0.5), (0.24, 0.18, 0.4)
    c = a if (x < 0.5) == (y < 0.5) else b
    return mix(c, YELLOW, 0.6) if star((x * 2) % 1, (y * 2) % 1, 0.3) else c


def star(x, y, size):
    dx, dy = x - 0.5, y - 0.5
    a = (math.atan2(dx, dy) / math.tau * 5) % 1
    return math.hypot(dx, dy) < size * (1 - 0.55 * min(a, 1 - a) * 2)


def badge(back, front, ring):
    def draw(x, y):
        r = math.hypot(x - 0.5, y - 0.5)
        return front if star(x, y, 0.36) else ring if r > 0.42 else back
    return draw


def up_arrow(x, y):
    head = 0.5 < y < 0.88 and abs(x - 0.5) < (0.88 - y) * 0.85
    return WHITE if head or (0.12 < y <= 0.5 and abs(x - 0.5) < 0.12) else (0.1, 0.3, 0.9)


LETTERS = {
    "S": "01110 10001 10000 01110 00001 10001 01110",
    "L": "10000 10000 10000 10000 10000 10000 11111",
    "I": "11111 00100 00100 00100 00100 00100 11111",
    "D": "11110 10001 10001 10001 10001 10001 11110",
    "E": "11111 10000 10000 11110 10000 10000 11111",
}


def letter(ch, colour):
    rows = LETTERS[ch].split()

    def draw(x, y):
        if min(x, y, 1 - x, 1 - y) < 0.1:
            return colour
        col, row = int((x - 0.22) / 0.112), int((0.89 - y) / 0.112)
        ink = x > 0.22 and y < 0.89 and col < 5 and row < 7 and rows[row][col] == "1"
        return colour if ink else (0.93, 0.83, 0.62)
    return draw


ICE = texture("slippery", ice)
BOOST = texture("slippery", chevrons((0.95, 0.35, 0.05), YELLOW, 0.22))
RAIL = texture("rail", stripes(RED, WHITE))
WOOD = texture("planks", planks)
HAZARD = texture("hazard", stripes(YELLOW, BLACK))
FINISH = texture("finish", checks(WHITE, BLACK))
BUTTON = texture("button", badge(RED, YELLOW, WHITE))
PRIZE = texture("prize", badge((0.95, 0.6, 0.05), WHITE, YELLOW))
UP = texture("pad", up_arrow)
CARPET = texture("carpet", carpet)
POLE = texture("pole", stripes(SKY, WHITE, 1))
BALL = texture("ball", lambda x, y: WHITE if y > 0.93 or y < 0.07 else [RED, WHITE, SKY, WHITE, YELLOW, WHITE, GREEN, WHITE][int(x * 8)])
BLOCKS = [texture("block", letter(ch, c)) for ch, c in zip("SLIDE", (RED, SKY, GREEN, (0.9, 0.5, 0.1), (0.55, 0.25, 0.7)))]


# ---- Shapes ----


class Shape:
    """Faces, each with its material and where its corners are on the picture."""

    def __init__(self):
        self.verts, self.faces, self.uvs, self.mats = [], [], [], []

    def face(self, corners, uvs, mat):
        self.faces.append(range(len(self.verts), len(self.verts) + len(corners)))
        self.verts += corners
        self.uvs += uvs
        self.mats.append(mat)

    def box(self, at, size, mat, turn=0.0, tile=None, ends=True):
        """`tile`: metres to a picture; None puts one on every side. `mat`: one, or (top, sides).
        `ends`: with a top and a bottom."""
        c, s = math.cos(turn), math.sin(turn)
        for axis in range(3 if ends else 2):
            # Each side's own right and up, seen from outside.
            for sign in (-1, 1):
                u, v = [(1, 2), (0, 2), (0, 1)][axis]
                flip = sign if axis != 1 else -sign
                corners, uvs = [], []
                for a, b in ((0, 0), (1, 0), (1, 1), (0, 1)):
                    p = [0.0, 0.0, 0.0]
                    p[axis] = sign * size[axis] / 2
                    p[u] = (a - 0.5) * flip * size[u]
                    p[v] = (b - 0.5) * size[v]
                    corners.append((at[0] + p[0] * c - p[1] * s, at[1] + p[0] * s + p[1] * c, at[2] + p[2]))
                    uvs.append((a * (size[u] / tile if tile else 1), b * (size[v] / tile if tile else 1)))
                m = mat if not isinstance(mat, tuple) else mat[0] if axis == 2 else mat[1]
                self.face(corners, uvs, m)

    def ball(self, at, r, mat):
        n, m = 16, 8
        p = lambda i, j: (at[0] + r * math.sin(math.pi * j / m) * math.cos(math.tau * i / n), at[1] + r * math.sin(math.pi * j / m) * math.sin(math.tau * i / n), at[2] - r * math.cos(math.pi * j / m))
        for i in range(n):
            for j in range(m):
                q = ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))
                self.face([p(*k) for k in q], [(a / n, b / m) for a, b in q], mat)

    def make(self, name, at=(0, 0, 0)):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.verts, [], [list(f) for f in self.faces])
        mats = list(dict.fromkeys(self.mats))
        for m in mats:
            mesh.materials.append(m)
        for p, m in zip(mesh.polygons, self.mats):
            p.material_index = mats.index(m)
        layer = mesh.uv_layers.new()
        for loop, uv in zip(layer.data, self.uvs):
            loop.uv = uv
        o = bpy.data.objects.new(name, mesh)
        o.location = at
        bpy.context.collection.objects.link(o)
        return o


def box(name, at, size, mat, turn=0.0, tile=None):
    s = Shape()
    s.box((0, 0, 0), size, mat, turn, tile)
    return s.make(name, at)


def empty(name, at, turn=0.0):
    bpy.ops.object.empty_add(location=at, rotation=(0, 0, turn))
    bpy.context.object.name = name


def keys(o, places):
    for frame, at in places:
        o.location = at
        o.keyframe_insert("location", frame=frame)


# ---- The slide ----

# Its middle, a point a metre.
path = [(0.0, 0.0, TOP, math.pi / 2)]
leans = [0.0]
for part in PARTS:
    n = part if isinstance(part, int) else round(part[0] * math.radians(abs(part[1])))
    for _ in range(n):
        x, y, z, a = path[-1]
        bend = 0.0 if isinstance(part, int) else math.radians(part[1]) / n
        a += bend / 2
        path.append((x + math.cos(a), y + math.sin(a), z - SLOPE, a + bend / 2))
        leans.append(math.copysign(BANK, bend) if bend else 0.0)
END = len(path) - 1
# Into and out of the lean over some metres.
leans = [sum(leans[max(0, s - 5):s + 6]) / len(leans[max(0, s - 5):s + 6]) for s in range(len(leans))]


def on(s, side=0.0, up=0.0):
    """`s` metres along the slide, `side` to the right of its middle."""
    x, y, z, a = path[s]
    return (x + math.sin(a) * side, y - math.cos(a) * side, z + up + leans[s] * side)


half = WIDTH / 2
slide = Shape()
for s in range(END):
    boost = any(b - 3 <= s < b + 3 for b, _ in BOOSTS)
    v0, v1 = (s % 6) / 6, (s % 6 + 1) / 6
    slide.face([on(s, -half), on(s, half), on(s + 1, half), on(s + 1, -half)], [(0, v0), (1, v0), (1, v1), (0, v1)], BOOST if boost else ICE)
    for side in (-half, half):
        slide.face([on(s, side), on(s + 1, side), on(s + 1, side, WALL), on(s, side, WALL)], [((s % 4) / 4, 0), ((s % 4 + 1) / 4, 0), ((s % 4 + 1) / 4, 0.5), ((s % 4) / 4, 0.5)], RAIL)
slide.make("Slide")

# ---- The world: a toy shop's floor a long way down, and towers of blocks beside the slide ----

world = Shape()
tile = 24
for i in range(-9, 10):
    for j in range(-6, 19):
        x, y = i * tile, j * tile
        world.face([(x, y, GROUND), (x + tile, y, GROUND), (x + tile, y + tile, GROUND), (x, y + tile, GROUND)], [(0, 0), (1, 0), (1, 1), (0, 1)], CARPET)


def room(x, y):
    """How far (x, y) is from the slide's middle, and how high the slide is there."""
    s = min(range(len(path)), key=lambda s: math.hypot(path[s][0] - x, path[s][1] - y))
    return math.hypot(path[s][0] - x, path[s][1] - y), path[s][2]


for s in range(12, END, 24):
    x, y, z = on(s)
    if room(x, y)[1] >= z - 1:
        world.box((x, y, (z + GROUND) / 2 - 0.5), (1.2, 1.2, z - GROUND - 1), POLE, tile=2.4)
placed = []
for _ in range(4000):
    x, y = random.uniform(-120, 110), random.uniform(-50, 330)
    size = random.choice((7, 9, 11))
    far, z = room(x, y)
    # Clear of the finish too.
    if abs(x - path[END][0]) < 14 + size * 1.2 and -5 < y - path[END][1] < 38 + size:
        continue
    if not half + size * 0.75 + 2 < far < 45 or any(math.hypot(x - a, y - b) < (size + c) * 0.9 + 6 for a, b, c in placed):
        continue
    placed.append((x, y, size))
    if random.random() < 0.15:
        world.ball((x, y, GROUND + size * 1.2), size * 1.2, BALL)
        continue
    # Some stop far below, some reach over the slide.
    top = GROUND + (z - GROUND) * random.uniform(0.3, 1.0) + random.choice((0, 0, 8))
    for k in range(max(1, round((top - GROUND) / size))):
        world.box((x + random.uniform(-0.5, 0.5), y + random.uniform(-0.5, 0.5), GROUND + (k + 0.5) * size), (size,) * 3, random.choice(BLOCKS), random.uniform(-0.35, 0.35))
world.make("ghost shop")

# ---- The top: a button, and the gate it opens ----

box("Top", (0, -7, TOP - 0.5), (WIDTH + 1, 14, 1), WOOD, tile=4)
for x in (-1, 1):
    box("Top rail", (x * (half + 0.25), -7, TOP + WALL / 2), (0.5, 14, WALL), RAIL, tile=4)
box("Back rail", (0, -13.75, TOP + WALL / 2), (WIDTH + 1, 0.5, WALL), RAIL, tile=4)
box("button", (0, -5, TOP + 0.05), (2, 2, 0.1), BUTTON)
gate = box("Gate", (0, -0.6, TOP + 1.5), (WIDTH, 0.4, 3), HAZARD, tile=3)
keys(gate, [(1, (0, -0.6, TOP + 1.5)), (24, (0, -0.6, TOP + 4.8))])
empty("start", (0, -11, TOP + 0.1), math.pi)

# ---- On the way ----

for at, frames in SWEEPERS:
    block = Shape()
    turn = path[at][3] - math.pi / 2
    # Four sides and a steep roof he can't stand on, and no floor: hitting a corner at speed can
    # put him inside one, and this way it lifts off him.
    block.box((0, 0, 0), (1.8, 1.0, 1.8), HAZARD, turn, ends=False)
    c, s = math.cos(turn), math.sin(turn)
    p = lambda x, y, z: (x * c - y * s, x * s + y * c, z)
    for k in (-1, 1):
        block.face([p(-0.9 * k, -0.5 * k, 0.9), p(0.9 * k, -0.5 * k, 0.9), p(0.9 * k, 0, 1.9), p(-0.9 * k, 0, 1.9)], [(0, 0), (1, 0), (1, 0.6), (0, 0.6)], HAZARD)
        block.face([p(0.9 * k, -0.5, 0.9), p(0.9 * k, 0.5, 0.9), p(0.9 * k, 0, 1.9)], [(0, 0), (0.6, 0), (0.3, 0.6)], HAZARD)
    block = block.make("Sweeper")
    # In from beside the slide, across, up out of the way, back and down outside again: nobody
    # stays stuck behind it, and it never comes down on him.
    out, far, high = -half - 1.6, 2.4, 5.0
    keys(block, [(1, on(at, out, 0.7)), (1 + frames, on(at, far, 0.7)), (11 + frames, on(at, far, high)), (11 + frames * 3 // 2, on(at, out, high)), (21 + frames * 3 // 2, on(at, out, 0.7))])

# A door that opens as he comes.
door = box("Door", on(DOOR, 0, 1.6), (WIDTH, 0.4, 6), HAZARD, path[DOOR][3] - math.pi / 2, tile=3)
keys(door, [(1, on(DOOR, 0, 1.6)), (14, on(DOOR, 0, 8.0))])

# ---- The bottom: the goal, and a pad back to the top ----

x, y, z, _ = path[END]
box("Bottom", (x, y + 15, z - 0.5), (20, 30, 1), (FINISH, WOOD), tile=4)
for side in (-1, 1):
    box("Bottom rail", (x + side * 9.75, y + 15, z + WALL / 2), (0.5, 30, WALL), RAIL, tile=4)
    box("Bottom rail", (x + side * (half + 10) / 2, y + 0.25, z + WALL / 2), (10 - half, 0.5, WALL), RAIL, tile=4)
box("End rail", (x, y + 29.75, z + WALL / 2), (20, 0.5, WALL), RAIL, tile=4)
box("goal", (x, y + 23, z + 1), (2, 2, 2), PRIZE)
box("pad", (x + 6, y + 12, z + 0.05), (3, 3, 0.1), UP)

near = min(math.hypot(path[a][0] - path[b][0], path[a][1] - path[b][1]) for a in range(len(path)) for b in range(a + 60, len(path)))
print(f"{END} m, {len(placed)} towers, nearest two parts of the slide {near:.0f} m, bottom {z:.0f}")

bpy.ops.export_scene.gltf(filepath=OUT, export_format="GLB", export_yup=True)


def game(at):
    return [round(at[0] * UNITS), round(-at[2] * UNITS), round(at[1] * UNITS)]


def trigger(at, radius, run):
    print(f"[[trigger]]\npos = {[float(v) for v in game((at[0], at[1], at[2] + 0.9))]}\nradius = {radius:.1f}\nrun = {run}\n".replace("'", '"'))


print("TOML")
trigger((0, -5, TOP), 120, ["play Gate", "set slide speed 1.5", "say Go! Take the coin in every hoop"])
trigger(on(DOOR - 22), 700, ["play Door"])
for s, speed in BOOSTS:
    trigger(on(s), WIDTH / 2 * UNITS, [f"set slide speed {speed}"])
trigger((x, y + 4, z), 500, ["say Gold block to finish, blue pad for another go"])
trigger((x + 6, y + 12, z), 200, [f"tp {' '.join(map(str, game((0, -11, TOP + 0.1))))}", "say Back to the top for the ones you missed"])
for s, side in HOOPS:
    # Level 7's hula hoop stands across its facing. Small enough that whoever fits through gets the coin.
    turn = math.degrees(math.pi / 2 - path[s][3]) + 90
    print(f'[[creature]]\ntype = "HOOLA"\npos = {game(on(s, side, 1.35))}\nfacing = {round(turn) % 360}.0\nsize = 0.42\nstill = true\n')
for s, side in HOOPS:
    print(f"[[new_pickup]]\nid = COIN\npos = {game(on(s, side, 0.9))}\n")
for name, dx, turn in (("REX", -6, 160.0), ("HAMM", -3.5, 170.0)):
    print(f'[[creature]]\ntype = "{name}"\npos = {game((x + dx, y + 25, z))}\nfacing = {turn}\nstill = true\n')
print("ENDTOML", len(path))
