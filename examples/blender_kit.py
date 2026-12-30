"""What the example levels' Blender scripts share: drawn textures, plain shapes and keyframes."""
import math
import random

import bpy

# ---- Textures, drawn here: 64 x 64, from a function of x and y (0 to 1, y up) ----

PX = 64


def mix(a, b, t):
    return tuple(p + (q - p) * t for p, q in zip(a, b))


def texture(name, draw, grain=0.05, px=PX):
    """A material with a picture on it. Its name can mean something: "slippery" makes a slide."""
    img = bpy.data.images.new(name, px, px)
    out = []
    for y in range(px):
        for x in range(px):
            c = draw((x + 0.5) / px, (y + 0.5) / px)
            n = random.uniform(-grain, grain)
            out += [min(max(v + n, 0), 1) for v in c] + [1]
    img.pixels = out
    return picture(name, img)


def picture(name, img):
    img.pack()
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    node = m.node_tree.nodes.new("ShaderNodeTexImage")
    node.image = img
    m.node_tree.links.new(node.outputs["Color"], m.node_tree.nodes["Principled BSDF"].inputs["Base Color"])
    return m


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

    def make(self, name, at=(0, 0, 0), paint=None):
        """`paint`: a colour for each place, in place of the game's own shading."""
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
        if paint:
            colours = mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
            for loop, c in zip(mesh.loops, colours.data):
                c.color = (*paint(*mesh.vertices[loop.vertex_index].co), 1)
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
