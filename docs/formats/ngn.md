# `.ngn` — PC data containers

Files: `data/gfx/*.ngn` (load screens and UI textures), `data/level00/*.ngn` (front end), `data/levelNN/level*.ngn` (levels). They're written by TT's `pconv.exe` from the PS1 data (`level.dat`, `.raw`, `chars*/*.all`, `.anm`). See `data/mkdat.btm` and `Pconv.cfg`.
Parser: `src/formats/ngn.rs`. Tests: `tests/ngn_files.rs` (every `.ngn` in the install parses with no unread bytes).

## Chunks

```
repeat { u32 id, u32 len, u8[len] }     level files end with id 0, len 0
```

| id | Contents | Status |
|---|---|---|
| `0x104` | Textures | ✅ |
| `0x106` | Creatures: models, skeleton names, animations, patches | ✅ (animations: [anim.md](anim.md)) |
| `0x100` | Mesh set (level geometry); two per level: the first is detailed, the second a low-detail copy (positions rounded to 4, fewer triangles) for distant views | ✅ |
| `0x101` | Instance set (placements for the preceding `0x100`) | ✅ |
| `0x102`, `0x103` | Count 0x16 + floats/ints. Only in some levels. Paths, triggers or cameras? | ❌ |
| `0x105` | Special objects (below) | ✅ |

## 0x104 textures

```
u32 count
count × { u32 size, u32 name_len, char name[name_len], u8 bmp[size] }
```
Each `bmp` is a complete Windows BMP file. Level textures are 256×256 24-bit, named `texNN`. Load screens are 800×600 (24-bit or 8-bit palettised). `level06/level1t1..t3.ngn` are the same geometry with fewer textures and still reference the missing names (presumably reduced-VRAM variants).

## Mesh tags (shared by 0x100 and creature 0x203)

A mesh is a run of `{u32 tag, u32 len, body}` records ending with tag `0x00`.

| tag | body |
|---|---|
| `0x40` | name: u8 len + chars (e.g. "Shape0"). Levels only. |
| `0x41` | texture list: `u16 n, u16 n, u8[2]`, then n × (u8 len + name), then 26 × n bytes (unknown) |
| `0x42` | materials: `u32 n`, n × `{u32 flags, u32 len, data}`. Flags 0x81 → `rgb, u16 tex`. Flags 0xC1 → `rgb, u32 mode, u16 tex`. `tex` indexes the 0x41 list; 0xFFFF means untextured. |
| `0x43` | vertices: `u32 format (0x17), u32 stride (36), u32 count`, count × `{f32 pos[3], f32 normal[3], u8 color[4], f32 uv[2]}` |
| `0x44` | groups: `u32 n`, n × `{u32 prim, u16 material, u16 count, u16 idx[count]}` |

The primitive codes are the engine's own:
- `1`: triangle list
- `4`: quad list (perimeter order). Every count is divisible by 4 across all levels.
- `5` and `6`: billboards (rails, spindles, cobwebs, plants), always 5 indices. Index 0 is the pivot (z = 1, colour black, uv (0, 0)) and indices 1–4 are corner offsets (z = 0; x right, y down) in strip order. The loader maps them to engine types 5 and 4 (table 0x508A6C) and the renderer 0x4B70E0 places the pivot with the instance matrix, then turns the corners to the camera: code 5 by the camera matrix (fully facing), code 6 by a Y rotation of the camera's heading (upright, e.g. banister spindles). Mode bit 0x8 turns culling off. Drawing the pivot as a vertex (the first decode) produced spikes; drawing the corners as fixed geometry left spindles edge-on. The "normal" floats hold other data.

Level vertices have a placeholder normal of (1, 0, 0); their lighting is baked into `color`. Bytes 1–3 of `color` are the RGB light value (0x80 = 1.0) and byte 0 is 0x80/0xFF. The renderer reads RGB from bytes 1–3, and anything that tints vertex colours must offset by one. Culling follows the material: mode bit 8 means cull-none (0x4B6760).

`0x100` body: `u32 mesh_count`, then the meshes.

## 0x101 instances

```
u32 count, u32 stride (44)
count × { f32 pos[3], u32 rot[3], f32 scale[3], u32 mesh_index, u32 flags }
```
`mesh_index == i` in all shipped files. Meshes are in the instance's local space: **rotation and scale must be applied** (scale, then rotate about Z, Y, X; angles are 16-bit, 0x4000 = 90°), then the translation. Evidence: the collision data (`TERRAIN.ALL`) is stored in world orientation, and applying rot + scale puts the vertices of about 110 rotated level-1 instances (136 in level 2) onto collision surfaces, against 2 (4) that fit better unrotated (`examples/rotfit.rs`). Level 1's instance 38 (rot 270° about X) matches its collision object's box exactly (tests/terrain.rs). An earlier note here said rotation was already baked in; that test read the angles as 12-bit, where 0x4000 is a whole number of turns. What `flags` mean is still open.

## 0x105 special objects

```
u32 count, u32 max_id
count × { i16 id, i16 instance }      instance < 0: (-instance & 0x3FFF) in the second instance set
```
Loaded by 0x4C3EB0 into a table of 0x74-byte entries (float position, angles, a pointer to the instance). Level scripts move, rotate and scale instances through these ids: 0x4CCE30 (position), 0x4CCC70 (rotation: the instance's own angles + argument × 16), 0x4CCB20 (scale), 0x4CCEF0 (read position). Level 1 has 55; e.g. special 4 is instance 38, which level 1's script tilts open by up to 0x200 (45°) about X while switching movers 14 on and 1 off.

## 0x106 creatures

```
u32 slots (63)
slots × (u8 len + name)       non-empty only for creatures used in this level; slot = creatures.cfg id
then, per present creature (in slot order), tagged records until tag 0:
  0x200  u32 node_count
  0x202  node_count × (u8 len + name)      "node00".."nodeNN"
  0x201  node_count × 64 bytes             all zero on disk: runtime matrix buffer
  0x203  node_count × { u16 flags, u16 0xFFFF, [mesh tags… 0] if flags & 1 }
  0x205  texture list (0x41 format)        ┐ smooth-joint geometry shared between nodes
  0x206  materials    (0x42 format)        │ (Buzz, Bo Peep, …): present on most
  0x207  vertices     (0x43 format)        │ creatures
  0x208  patches                            ┘ u32 count, then `ngn::Patch` records (below)
  0x204  animation (repeated; Buzz has 35). Same layout as PS1 .anm: see anim.md.
```
- Node meshes are in model space and assembled in rest pose. Hamm's legs sit mirrored at x = ±0.46, like the PS1 `.all` parts.
- Node counts match the PS1 `.all` part counts (Hamm 11, Woody 20, Buzz 23 with smooth joints).
- Flag bit 2 appears only on smooth-jointed characters.
- 146 creature records across all levels parse fully.
- **Patches (0x208, `hobjload.c`):** the geometry joining nodes. Each patch copies shared vertices (0x207), each following one node's transform: count 0 is a single quad (corner k = shared vertex `verts[k]` on `nodes[k]`); count n > 0 is a strip of two rows of n vertices (`verts[0]..` on `nodes[0]`, `verts[1]..` on `nodes[1]`). Material from 0x206. Drawn as one triangle strip (0x4B6C10): a quad's corners in stored order, the rows by turns (A0, B0, A1, B1, …; index table 0x50873C). Back faces are hidden unless the material is two-sided (mode bit 8), as for the nodes' meshes.

## Open questions
1. The meaning of vertex colour byte 0.
2. `0x41` 26-byte per-material tail, and the remaining `0x42` `mode` values (0x02, 0x06, 0x10, 0x18).
3. Instance `flags`; chunks `0x102`, `0x103`.
