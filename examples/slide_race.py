"""Makes the Slide Race example mod's geometry, in Blender:

    blender -b --factory-startup -P examples/slide_race.py -- mods/slide-race/levels/slide-race/level.glb

It prints the hoops and triggers for level.toml, in the game's units. Everything here could be
made by hand in Blender too: see docs/modding-levels.md.
"""
import math
import sys

import bpy

OUT = sys.argv[-1]
WIDTH = 8.0
WALL = 1.6
SLOPE = 0.34
TOP = 84.0
# How far the bends lean in (rise to a metre across)
BANK = 0.14
UNITS = 256

bpy.ops.wm.read_factory_settings(use_empty=True)


def material(name, colour):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*colour, 1)
    return m


# The name makes it a slide; Blender's number after it doesn't matter.
ICE = [material("slippery", (0.12, 0.45, 0.85)), material("slippery", (0.35, 0.75, 1.0))]
RAIL = material("rail", (0.95, 0.75, 0.1))
PLAIN = material("platform", (0.25, 0.3, 0.45))
GATE = material("gate", (0.85, 0.12, 0.1))
GOLD = material("gold", (1.0, 0.7, 0.05))
BLUE = material("pad", (0.1, 0.3, 1.0))
STEEL = material("steel", (0.35, 0.38, 0.45))


def box(name, at, size, mat, turn=0.0):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=(0, 0, turn))
    o = bpy.context.object
    o.name = name
    o.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    o.data.materials.append(mat)
    return o


def empty(name, at, turn=0.0):
    bpy.ops.object.empty_add(location=at, rotation=(0, 0, turn))
    bpy.context.object.name = name


def keys(o, places):
    for frame, at in places:
        o.location = at
        o.keyframe_insert("location", frame=frame)


# The middle of the slide, a point a metre: straight (metres) or a bend (radius, degrees to the left).
path = [(0.0, 0.0, TOP, math.pi / 2)]
leans = [0.0]
for part in [22, (26, 90), 14, (26, -180), 14, (26, 90), 24]:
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


verts, faces, mats = [], [], []
half = WIDTH / 2
for s in range(len(path)):
    verts += [on(s, -half, WALL), on(s, -half), on(s, half), on(s, half, WALL)]
for s in range(END):
    a, b = 4 * s, 4 * s + 4
    for k, m in ((0, 2), (1, s // 3 % 2), (2, 2)):
        faces.append((a + k, a + k + 1, b + k + 1, b + k))
        mats.append(m)
mesh = bpy.data.meshes.new("Slide")
mesh.from_pydata(verts, [], faces)
for m in (*ICE, RAIL):
    mesh.materials.append(m)
for p, m in zip(mesh.polygons, mats):
    p.material_index = m
bpy.context.collection.objects.link(bpy.data.objects.new("Slide", mesh))
for s in range(12, END, 24):
    x, y, z = on(s)
    box("ghost pillar", (x, y, z / 2 - 8.3), (1, 1, z + 16), STEEL)

# The top: a button, and the gate it opens.
box("Top", (0, -7, TOP - 0.5), (WIDTH + 1, 14, 1), PLAIN)
for x in (-1, 1):
    box("Top rail", (x * (half + 0.25), -7, TOP + WALL / 2), (0.5, 14, WALL), RAIL)
box("Back rail", (0, -13.75, TOP + WALL / 2), (WIDTH + 1, 0.5, WALL), RAIL)
box("button", (0, -5, TOP + 0.05), (2, 2, 0.1), GOLD)
gate = box("Gate", (0, -0.6, TOP + 1.5), (WIDTH, 0.4, 3), GATE)
keys(gate, [(1, (0, -0.6, TOP + 1.5)), (24, (0, -0.6, TOP + 4.8))])
empty("start", (0, -11, TOP + 0.1), math.pi)

# Across the first straight after the bend: a block that never stops.
at = 22 + 41 + 7
block = box("Sweeper", on(at, 0, 0.6), (1.6, 1.0, 1.6), GATE, path[at][3] - math.pi / 2)
keys(block, [(1, on(at, -2.4, 0.6)), (49, on(at, 2.4, 0.6)), (97, on(at, -2.4, 0.6))])

# Half way round the long bend: a door that opens as he comes.
DOOR = 22 + 41 + 14 + 41
door = box("Door", on(DOOR, 0, 1.6), (WIDTH, 0.4, 6), GATE, path[DOOR][3] - math.pi / 2)
keys(door, [(1, on(DOOR, 0, 1.6)), (18, on(DOOR, 0, 7.5))])

# The bottom: the goal, and a pad back to the top.
x, y, z, _ = path[END]
box("Bottom", (x, y + 12, z - 0.5), (20, 24, 1), PLAIN)
for side in (-1, 1):
    box("Bottom rail", (x + side * 9.75, y + 12, z + WALL / 2), (0.5, 24, WALL), RAIL)
    box("Bottom rail", (x + side * (half + 10) / 2, y + 0.25, z + WALL / 2), (10 - half, 0.5, WALL), RAIL)
box("End rail", (x, y + 23.75, z + WALL / 2), (20, 0.5, WALL), RAIL)
box("goal", (x, y + 18, z + 1), (2, 2, 2), GOLD)
box("pad", (x + 6, y + 9, z + 0.05), (3, 3, 0.1), BLUE)

bpy.ops.export_scene.gltf(filepath=OUT, export_format="GLB", export_yup=True)


def game(at):
    return [round(at[0] * UNITS), round(-at[2] * UNITS), round(at[1] * UNITS)]


def trigger(at, radius, run):
    print(f"[[trigger]]\npos = {[float(v) for v in game((at[0], at[1], at[2] + 0.9))]}\nradius = {radius:.1f}\nrun = {run}\n".replace("'", '"'))


print("TOML")
# Metres along, and to the right of the middle: far enough apart to steer from one to the next.
HOOPS = [(12, 0.0), (36, 1.0), (56, -1.0), (86, -1.0), (111, -1.6), (142, -1.0), (190, 1.0), (226, -1.4)]
trigger((0, -5, TOP), 120, ["play Gate", "say Go! Take the coin in every hoop"])
trigger(on(DOOR - 13), 700, ["play Door"])
trigger((x, y + 4, z), 500, ["say Gold block to finish, blue pad for another go"])
trigger((x + 6, y + 9, z), 200, [f"tp {' '.join(map(str, game((0, -11, TOP + 0.1))))}", "say Back to the top for the ones you missed"])
for s, side in HOOPS:
    # Level 7's hula hoop stands across its facing. Small enough that whoever fits through gets the coin.
    turn = math.degrees(math.pi / 2 - path[s][3]) + 90
    print(f'[[creature]]\ntype = "HOOLA"\npos = {game(on(s, side, 1.35))}\nfacing = {round(turn) % 360}.0\nsize = 0.42\nstill = true\n')
for s, side in HOOPS:
    print(f"[[new_pickup]]\nid = COIN\npos = {game(on(s, side, 0.9))}\n")
for name, dx, turn in (("REX", -6, 160.0), ("HAMM", -3.5, 170.0)):
    print(f'[[creature]]\ntype = "{name}"\npos = {game((x + dx, y + 20, z))}\nfacing = {turn}\nstill = true\n')
print("ENDTOML", len(path))
