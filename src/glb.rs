//! Deviation (mod): reads binary glTF files (`.glb`, what Blender's "glTF 2.0" export writes),
//! the geometry of modders' own levels (`custom`).
//!
//! Only what a level needs: named objects with triangles, base colours, PNG textures, vertex
//! colours, and whole objects moving, turning and changing size. Positions come out in level units, +Y down: glTF's y and z both turn round, which
//! is a rotation, so nothing is mirrored. Anything the reader can't use is an error that says
//! what to change in Blender, or a warning when the rest still works.

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use crate::bmp::Image;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    /// The object's painted colours (linear, 1.0 = full), if it has any.
    pub color: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alpha {
    #[default]
    Opaque,
    /// Cut out by the texture's alpha.
    Mask,
    Blend,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// Linear.
    pub color: [f32; 4],
    /// Index into [`Glb::images`].
    pub image: Option<usize>,
    pub alpha: Alpha,
    pub two_sided: bool,
}

impl Default for Material {
    fn default() -> Material {
        Material { name: String::new(), color: [1.0; 4], image: None, alpha: Alpha::Opaque, two_sided: true }
    }
}

/// Triangles of one material.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Index into [`Glb::materials`].
    pub material: usize,
    pub triangles: Vec<[Vertex; 3]>,
}

/// A named object: a mesh, or an empty (no parts).
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub name: String,
    pub origin: Vec3,
    /// Degrees about the vertical, 0 along +z, of the object's front (Blender's −Y, the side the
    /// Front view shows).
    pub facing: f32,
    pub parts: Vec<Part>,
    /// How it moves, if the file animates it or something it's attached to.
    pub motion: Option<Motion>,
}

/// One animated property of a node: glTF's keys, seconds from the animation's start.
#[derive(Debug, Clone, PartialEq)]
struct Track {
    times: Vec<f32>,
    /// With `Curve::Cubic`, three to a key: the slope in, the value, the slope out.
    values: Vec<[f32; 4]>,
    curve: Curve,
    /// The whole animation's length: it starts again then.
    length: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Curve {
    Step,
    Linear,
    Cubic,
}

impl Track {
    /// The value at `time`; `turn` for a rotation, which goes the short way round.
    fn at(&self, time: f32, turn: bool) -> [f32; 4] {
        let time = if self.length > 0.0 { time.rem_euclid(self.length) } else { 0.0 };
        let next = self.times.partition_point(|t| *t <= time);
        let value = |k: usize| glam::Vec4::from(self.values[if self.curve == Curve::Cubic { k * 3 + 1 } else { k }]);
        if next == 0 || next == self.times.len() || self.curve == Curve::Step {
            return value(next.saturating_sub(1)).to_array();
        }
        let (a, b) = (next - 1, next);
        let span = self.times[b] - self.times[a];
        let t = (time - self.times[a]) / span;
        if self.curve == Curve::Cubic {
            let (out, into) = (glam::Vec4::from(self.values[a * 3 + 2]) * span, glam::Vec4::from(self.values[b * 3]) * span);
            let (t2, t3) = (t * t, t * t * t);
            return (value(a) * (2.0 * t3 - 3.0 * t2 + 1.0) + out * (t3 - 2.0 * t2 + t) + value(b) * (3.0 * t2 - 2.0 * t3) + into * (t3 - t2)).to_array();
        }
        if turn {
            let (a, b) = (Quat::from_vec4(value(a)).normalize(), Quat::from_vec4(value(b)).normalize());
            return a.slerp(b, t).to_array();
        }
        value(a).lerp(value(b), t).to_array()
    }
}

/// A node on the way to an animated object: its own transform and what changes it.
#[derive(Debug, Clone, Default, PartialEq)]
struct Joint {
    rest: Mat4,
    /// Translation, rotation, scale.
    tracks: [Option<Track>; 3],
}

impl Joint {
    fn at(&self, time: f32) -> Mat4 {
        if self.tracks.iter().all(Option::is_none) {
            return self.rest;
        }
        let (mut s, mut r, mut t) = self.rest.to_scale_rotation_translation();
        if let Some(k) = &self.tracks[0] {
            t = glam::Vec4::from(k.at(time, false)).truncate();
        }
        if let Some(k) = &self.tracks[1] {
            let q = Quat::from_array(k.at(time, true));
            r = if q.length_squared() > 1e-12 { q.normalize() } else { r };
        }
        if let Some(k) = &self.tracks[2] {
            s = glam::Vec4::from(k.at(time, false)).truncate();
        }
        Mat4::from_scale_rotation_translation(s, r, t)
    }
}

/// How an object moves, over and over.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    /// From the outermost.
    joints: Vec<Joint>,
    /// Undoes the pose [`Object::parts`] are in.
    undo: Mat4,
    scale: f32,
}

impl Motion {
    /// The motion of what `joints` end in, if it has any.
    fn new(joints: &[Joint], scale: f32) -> Option<Motion> {
        let rest = joints.iter().fold(Mat4::IDENTITY, |m, j| m * j.rest);
        if rest.determinant().abs() < 1e-12 || joints.iter().all(|j| j.tracks.iter().all(Option::is_none)) {
            return None;
        }
        let out = Motion { joints: joints.to_vec(), undo: rest.inverse(), scale };
        // Blender writes keys for things that stay put too. Looked at on the way from key to key:
        // the last key is also where it starts again.
        let tracks = || out.joints.iter().flat_map(|j| j.tracks.iter().flatten());
        let between = tracks().flat_map(|t| t.times.windows(2)).flat_map(|w| [0.0, 0.5, 0.99].map(|k| w[0] + (w[1] - w[0]) * k));
        let still = tracks().map(|t| t.times[0]).chain(between).all(|t| out.at(t).abs_diff_eq(Mat4::IDENTITY, 1e-3));
        (!still).then_some(out)
    }

    /// For tests: along glTF's x, a metre a second for two seconds.
    #[cfg(test)]
    pub(crate) fn sliding(scale: f32) -> Motion {
        let track = Track { times: vec![0.0, 2.0], values: vec![[0.0; 4], [2.0, 0.0, 0.0, 0.0]], curve: Curve::Linear, length: 2.0 };
        Motion::new(&[Joint { rest: Mat4::IDENTITY, tracks: [Some(track), None, None] }], scale).unwrap()
    }

    /// For tests: a half turn about the vertical in four seconds.
    #[cfg(test)]
    pub(crate) fn turning(scale: f32) -> Motion {
        let track = Track { times: vec![0.0, 4.0], values: vec![[0.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 0.0]], curve: Curve::Linear, length: 4.0 };
        Motion::new(&[Joint { rest: Mat4::IDENTITY, tracks: [None, Some(track), None] }], scale).unwrap()
    }

    /// Seconds until it starts again.
    pub fn length(&self) -> f32 {
        self.joints.iter().flat_map(|j| j.tracks.iter().flatten()).map(|t| t.length).fold(0.0, f32::max)
    }

    /// What moves the object's points from where the file has them to where they are `time`
    /// seconds in, in level units.
    pub fn at(&self, time: f32) -> Mat4 {
        let now = self.joints.iter().fold(Mat4::IDENTITY, |m, j| m * j.at(time));
        // glTF's metres to the game's units and axes, and back.
        let axes = Mat4::from_scale(Vec3::new(self.scale, -self.scale, -self.scale));
        axes * now * self.undo * axes.inverse()
    }
}

impl Object {
    pub fn points(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.parts.iter().flat_map(|p| p.triangles.iter().flatten().map(|v| v.pos))
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.points().fold(None, |b, p| Some(b.map_or((p, p), |(lo, hi): (Vec3, Vec3)| (lo.min(p), hi.max(p)))))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Glb {
    pub objects: Vec<Object>,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub warnings: Vec<String>,
}

/// The widest a texture can be; bigger ones are refused, as some graphics cards can't hold them.
const MAX_TEXTURE: u32 = 4096;
/// Objects inside objects, at most.
const MAX_DEPTH: usize = 64;

struct Reader<'a> {
    json: Value,
    bin: &'a [u8],
}

fn uint(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, v) in out.iter_mut().zip(a) {
        *o = v.as_f64()? as f32;
    }
    Some(out)
}

impl<'a> Reader<'a> {
    fn list(&self, key: &str) -> &[Value] {
        self.json[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn view(&self, index: usize) -> Result<(&'a [u8], Option<usize>), String> {
        let v = self.list("bufferViews").get(index).ok_or("the file is damaged: a buffer view is missing")?;
        if v["buffer"].as_u64().unwrap_or(0) != 0 {
            return Err("the file keeps its data in another file; export as glTF Binary (.glb)".into());
        }
        let at = uint(&v["byteOffset"]).unwrap_or(0);
        let len = uint(&v["byteLength"]).unwrap_or(0);
        let bytes = at.checked_add(len).and_then(|end| self.bin.get(at..end)).ok_or("the file is cut short")?;
        Ok((bytes, uint(&v["byteStride"])))
    }

    /// An accessor's values, `N` to an item (colours may have 3 of 4: the last is then 1).
    /// Whole-number types are scaled to 0..1 when the file says so.
    fn accessor<const N: usize>(&self, index: usize) -> Result<Vec<[f32; N]>, String> {
        let a = self.list("accessors").get(index).ok_or("the file is damaged: an accessor is missing")?;
        if !a["sparse"].is_null() {
            return Err("the file uses sparse data, which isn't supported; apply the object's shape keys and export again".into());
        }
        let parts = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err("the file is damaged: an unknown accessor type".into()),
        };
        if parts > N || parts + 1 < N {
            return Err("the file is damaged: an accessor of the wrong size".into());
        }
        let kind = a["componentType"].as_u64().unwrap_or(0);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("the file is damaged: an unknown number type".into()),
        };
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let count = uint(&a["count"]).unwrap_or(0);
        let view = uint(&a["bufferView"]).ok_or("the file has an object with no data in it")?;
        let (bytes, stride) = self.view(view)?;
        let at = uint(&a["byteOffset"]).unwrap_or(0);
        let item = size * parts;
        let stride = stride.unwrap_or(item).max(1);
        let end = count.checked_sub(1).and_then(|n| n.checked_mul(stride)).and_then(|n| n.checked_add(at)).and_then(|n| n.checked_add(item));
        if count > 0 && end.is_none_or(|e| e > bytes.len()) {
            return Err("the file is cut short".into());
        }
        let number = |b: &[u8]| -> f32 {
            let scale = |v: f32, max: f32| if normalized { (v / max).max(-1.0) } else { v };
            match kind {
                5120 => scale(b[0] as i8 as f32, 127.0),
                5121 => scale(b[0] as f32, 255.0),
                5122 => scale(i16::from_le_bytes([b[0], b[1]]) as f32, 32767.0),
                5123 => scale(u16::from_le_bytes([b[0], b[1]]) as f32, 65535.0),
                5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            }
        };
        Ok((0..count)
            .map(|i| {
                let mut v = [1.0; N];
                for (k, v) in v.iter_mut().enumerate().take(parts) {
                    *v = number(&bytes[at + i * stride + k * size..]);
                }
                v
            })
            .collect())
    }

    /// An index list (kept whole: an f32 can't hold every u32).
    fn indices(&self, index: usize) -> Result<Vec<usize>, String> {
        let a = self.list("accessors").get(index).ok_or("the file is damaged: an accessor is missing")?;
        let (bytes, _) = self.view(uint(&a["bufferView"]).ok_or("the file has an object with no data in it")?)?;
        let at = uint(&a["byteOffset"]).unwrap_or(0);
        let count = uint(&a["count"]).unwrap_or(0);
        let size = match a["componentType"].as_u64() {
            Some(5121) => 1,
            Some(5123) => 2,
            Some(5125) => 4,
            _ => return Err("the file is damaged: an unknown index type".into()),
        };
        let data = count.checked_mul(size).and_then(|n| n.checked_add(at)).and_then(|end| bytes.get(at..end)).ok_or("the file is cut short")?;
        Ok(data.chunks_exact(size).map(|c| c.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize)).collect())
    }

    fn image(&self, index: usize) -> Result<Image, String> {
        let i = &self.list("images")[index];
        let name = i["name"].as_str().unwrap_or("an image");
        let view = uint(&i["bufferView"]).ok_or_else(|| format!("{name} isn't inside the file; export as glTF Binary (.glb) with images included"))?;
        let (bytes, _) = self.view(view)?;
        if !bytes.starts_with(b"\x89PNG") {
            return Err(format!("{name} isn't a PNG; save it as PNG in Blender's image editor and use that one"));
        }
        let img = crate::scenefile::decode_png(bytes).map_err(|e| format!("{name}: {e}"))?;
        if img.width > MAX_TEXTURE || img.height > MAX_TEXTURE {
            return Err(format!("{name} is {}x{}; the most is {MAX_TEXTURE}x{MAX_TEXTURE}", img.width, img.height));
        }
        Ok(img)
    }
}

/// Every node's tracks, from all the file's animations: they play together, as in Blender's
/// viewport. The first to move a thing wins.
fn tracks(r: &Reader, nodes: usize, warnings: &mut Vec<String>) -> Result<Vec<[Option<Track>; 3]>, String> {
    let mut out: Vec<[Option<Track>; 3]> = vec![Default::default(); nodes];
    for a in r.list("animations") {
        let name = a["name"].as_str().unwrap_or("an animation");
        let samplers = a["samplers"].as_array().map_or(&[][..], Vec::as_slice);
        let mut found = Vec::new();
        for c in a["channels"].as_array().into_iter().flatten() {
            let (Some(node), Some(s)) = (uint(&c["target"]["node"]).filter(|n| *n < nodes), uint(&c["sampler"]).and_then(|s| samplers.get(s))) else { continue };
            let which = match c["target"]["path"].as_str() {
                Some("translation") => 0,
                Some("rotation") => 1,
                Some("scale") => 2,
                _ => {
                    warnings.push(format!("{name}: shape keys don't move in the game, only whole objects do"));
                    continue;
                }
            };
            let curve = match s["interpolation"].as_str() {
                Some("STEP") => Curve::Step,
                Some("CUBICSPLINE") => Curve::Cubic,
                _ => Curve::Linear,
            };
            let (Some(input), Some(output)) = (uint(&s["input"]), uint(&s["output"])) else { continue };
            let damaged = || format!("{name}: the file is damaged: its keys don't match");
            let times: Vec<f32> = r.accessor::<1>(input)?.into_iter().map(|[t]| t).collect();
            let values = match which {
                1 => r.accessor::<4>(output)?,
                _ => r.accessor::<3>(output)?.into_iter().map(|[x, y, z]| [x, y, z, 0.0]).collect(),
            };
            let each = if curve == Curve::Cubic { 3 } else { 1 };
            let ordered = times.windows(2).all(|w| w[0] < w[1]);
            if times.is_empty() || values.len() != times.len() * each || !ordered || !times.iter().chain(values.iter().flatten()).all(|v| v.is_finite()) {
                return Err(damaged());
            }
            found.push((node, which, Track { times, values, curve, length: 0.0 }));
        }
        // Its things keep in step: all start at its first key and start again after its last.
        let start = found.iter().map(|f| f.2.times[0]).fold(f32::MAX, f32::min);
        let end = found.iter().filter_map(|f| f.2.times.last().copied()).fold(f32::MIN, f32::max);
        for (node, which, mut t) in found {
            t.times.iter_mut().for_each(|k| *k -= start);
            t.length = end - start;
            out[node][which].get_or_insert(t);
        }
    }
    Ok(out)
}

fn header(bytes: &[u8]) -> Result<Reader<'_>, String> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if !bytes.starts_with(b"glTF") {
        return Err("not a .glb file; in Blender use File > Export > glTF 2.0 with the format glTF Binary (.glb)".into());
    }
    if word(4) != Some(2) {
        return Err("not a glTF 2.0 file".into());
    }
    let (mut json, mut bin, mut at) = (None, &[][..], 12);
    while let (Some(len), Some(kind)) = (word(at), word(at + 4)) {
        let end = (at + 8).checked_add(len as usize).filter(|e| *e <= bytes.len()).ok_or("the file is cut short")?;
        match kind {
            0x4E4F_534A if json.is_none() => json = Some(&bytes[at + 8..end]),
            0x004E_4942 if bin.is_empty() => bin = &bytes[at + 8..end],
            _ => {}
        }
        at = end;
    }
    let json = serde_json::from_slice(json.ok_or("the file is cut short")?).map_err(|e| format!("the file is damaged: {e}"))?;
    Ok(Reader { json, bin })
}

/// A node's own transform.
fn local(node: &Value) -> Mat4 {
    if let Some(m) = floats::<16>(&node["matrix"]) {
        return Mat4::from_cols_array(&m);
    }
    let t = floats::<3>(&node["translation"]).unwrap_or([0.0; 3]);
    let r = floats::<4>(&node["rotation"]).map_or(Quat::IDENTITY, |q| Quat::from_array(q).normalize());
    let s = floats::<3>(&node["scale"]).unwrap_or([1.0; 3]);
    Mat4::from_scale_rotation_translation(s.into(), r, t.into())
}

/// glTF's axes to the game's: y and z turn round.
fn turn(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.y, -v.z)
}

/// KHR_texture_transform: where `uv` of a texture lands.
fn texture_transform(t: &Value) -> impl Fn([f32; 2]) -> [f32; 2] + use<> {
    let x = &t["extensions"]["KHR_texture_transform"];
    let offset = floats::<2>(&x["offset"]).unwrap_or([0.0; 2]);
    let scale = floats::<2>(&x["scale"]).unwrap_or([1.0; 2]);
    let (s, c) = (x["rotation"].as_f64().unwrap_or(0.0) as f32).sin_cos();
    move |[u, v]| {
        let (u, v) = (u * scale[0], v * scale[1]);
        [c * u + s * v + offset[0], -s * u + c * v + offset[1]]
    }
}

/// Reads a `.glb`; `scale` is level units to a metre.
pub fn parse(bytes: &[u8], scale: f32) -> Result<Glb, String> {
    let r = header(bytes)?;
    for e in r.list("extensionsRequired").iter().filter_map(Value::as_str) {
        match e {
            "KHR_draco_mesh_compression" | "EXT_meshopt_compression" => return Err("the file is compressed; turn off Compression in Blender's export settings".into()),
            "KHR_texture_transform" | "KHR_materials_unlit" => {}
            _ => return Err(format!("the file needs {e}, which isn't supported")),
        }
    }
    let mut out = Glb::default();
    // Only the images materials use are read.
    let mut images: Vec<Option<usize>> = vec![None; r.list("images").len()];
    let mut transforms = Vec::new();
    for m in r.list("materials") {
        let pbr = &m["pbrMetallicRoughness"];
        let base = &pbr["baseColorTexture"];
        let source = uint(&base["index"]).and_then(|t| uint(&r.list("textures").get(t)?["source"])).filter(|&i| i < images.len());
        let image = match source {
            Some(i) => {
                if images[i].is_none() {
                    out.images.push(r.image(i)?);
                    images[i] = Some(out.images.len() - 1);
                }
                images[i]
            }
            None => None,
        };
        transforms.push((texture_transform(base), uint(&base["texCoord"]).unwrap_or(0)));
        out.materials.push(Material {
            name: m["name"].as_str().unwrap_or("").to_owned(),
            color: floats::<4>(&pbr["baseColorFactor"]).unwrap_or([1.0; 4]),
            image,
            alpha: match m["alphaMode"].as_str() {
                Some("MASK") => Alpha::Mask,
                Some("BLEND") => Alpha::Blend,
                _ => Alpha::Opaque,
            },
            two_sided: m["doubleSided"].as_bool().unwrap_or(false),
        });
    }
    // Objects with no material take a plain one, at the end.
    let plain = out.materials.len();
    out.materials.push(Material::default());

    let nodes = r.list("nodes");
    let scene = uint(&r.json["scene"]).unwrap_or(0);
    let roots: Vec<usize> = match r.list("scenes").get(scene) {
        Some(s) => s["nodes"].as_array().into_iter().flatten().filter_map(uint).collect(),
        None => return Err("the file has no scene in it".into()),
    };
    let tracks = tracks(&r, nodes.len(), &mut out.warnings)?;
    let mut seen = vec![false; nodes.len()];
    let mut todo: Vec<(usize, Mat4, usize)> = roots.into_iter().rev().map(|n| (n, Mat4::IDENTITY, 0)).collect();
    // The nodes on the way to the one being read.
    let mut joints: Vec<Joint> = Vec::new();
    while let Some((n, parent, depth)) = todo.pop() {
        let Some(node) = nodes.get(n) else { continue };
        if depth > MAX_DEPTH || std::mem::replace(&mut seen[n], true) {
            return Err("the file is damaged: its objects contain each other".into());
        }
        let own = local(node);
        let m = parent * own;
        joints.truncate(depth);
        joints.push(Joint { rest: own, tracks: tracks[n].clone() });
        todo.extend(node["children"].as_array().into_iter().flatten().rev().filter_map(uint).map(|c| (c, m, depth + 1)));
        // Cameras and lights are left out.
        if !node["camera"].is_null() || !node["extensions"]["KHR_lights_punctual"].is_null() {
            continue;
        }
        let name = node["name"].as_str().unwrap_or("object").to_owned();
        let front = turn(m.transform_vector3(Vec3::Z));
        let mut object = Object {
            origin: turn(m.transform_point3(Vec3::ZERO)) * scale,
            facing: if front.x.hypot(front.z) > 1e-6 { front.x.atan2(front.z).to_degrees().rem_euclid(360.0) } else { 0.0 },
            parts: Vec::new(),
            motion: Motion::new(&joints, scale),
            name,
        };
        if !node["skin"].is_null() {
            out.warnings.push(format!("{}: bones don't move in the game, only whole objects do", object.name));
        }
        if let Some(mesh) = uint(&node["mesh"]).and_then(|i| r.list("meshes").get(i)) {
            let normals = m.inverse().transpose();
            let flip = m.determinant() < 0.0;
            for p in mesh["primitives"].as_array().into_iter().flatten() {
                if p["mode"].as_u64().unwrap_or(4) != 4 {
                    out.warnings.push(format!("{}: loose edges or points were left out", object.name));
                    continue;
                }
                let attributes = &p["attributes"];
                let Some(at) = uint(&attributes["POSITION"]) else { continue };
                let pos = r.accessor::<3>(at).map_err(|e| format!("{}: {e}", object.name))?;
                let material = uint(&p["material"]).filter(|m| *m < plain).unwrap_or(plain);
                let set = transforms.get(material).map_or(0, |t| t.1);
                let read = |key: &str| uint(&attributes[key]);
                let uv = read(&format!("TEXCOORD_{set}")).map(|i| r.accessor::<2>(i)).transpose()?;
                let normal = read("NORMAL").map(|i| r.accessor::<3>(i)).transpose()?;
                let color = read("COLOR_0").map(|i| r.accessor::<4>(i)).transpose()?;
                if uv.is_none() && out.materials[material].image.is_some() {
                    out.warnings.push(format!("{}: has a texture but no UV map", object.name));
                }
                let order = match uint(&p["indices"]) {
                    Some(i) => r.indices(i)?,
                    None => (0..pos.len()).collect(),
                };
                let vertex = |i: usize| -> Option<Vertex> {
                    let p = turn(m.transform_point3((*pos.get(i)?).into())) * scale;
                    let n = normal.as_ref().and_then(|n| n.get(i)).map_or(Vec3::ZERO, |n| turn(normals.transform_vector3((*n).into())).normalize_or_zero());
                    let uv = uv.as_ref().and_then(|u| u.get(i)).map_or([0.0; 2], |u| transforms.get(material).map_or(*u, |t| (t.0)(*u)));
                    (p.is_finite() && uv.iter().all(|v| v.is_finite())).then_some(Vertex { pos: p, normal: n, uv, color: color.as_ref().and_then(|c| c.get(i)).copied() })
                };
                let mut triangles = Vec::with_capacity(order.len() / 3);
                for t in order.chunks_exact(3) {
                    let (Some(a), Some(b), Some(c)) = (vertex(t[0]), vertex(t[1]), vertex(t[2])) else {
                        return Err(format!("{}: the file is damaged: a corner is missing", object.name));
                    };
                    let mut t = if flip { [a, c, b] } else { [a, b, c] };
                    let flat = (t[1].pos - t[0].pos).cross(t[2].pos - t[0].pos).normalize_or_zero();
                    if flat == Vec3::ZERO {
                        continue;
                    }
                    for v in t.iter_mut().filter(|v| v.normal == Vec3::ZERO) {
                        v.normal = flat;
                    }
                    triangles.push(t);
                }
                if !triangles.is_empty() {
                    object.parts.push(Part { material, triangles });
                }
            }
        }
        out.objects.push(object);
    }
    Ok(out)
}

/// Writes a `.glb` of plain boxes and empties: the starter template's level, and tests.
pub mod write {
    use serde_json::{Value, json};

    /// A material: its name and colour (linear).
    pub struct Paint {
        pub name: &'static str,
        pub color: [f32; 3],
    }

    /// What to put in the file. Positions and sizes are metres, with Blender's axes (Z up).
    pub enum Item {
        /// A box: its middle, its size, and its material.
        Block { name: String, middle: [f32; 3], size: [f32; 3], paint: usize },
        /// A box laid between two points: a ramp (they are on its top side) or a wire.
        Slab { name: String, from: [f32; 3], to: [f32; 3], width: f32, thick: f32, paint: usize },
        /// An empty, turned (degrees about the vertical, counter-clockwise from above).
        Empty { name: String, at: [f32; 3], turn: f32 },
    }

    /// The file's bytes. `png` is laid on every box, a tile to every two metres.
    pub fn glb(items: &[Item], paints: &[Paint], png: Option<&[u8]>) -> Vec<u8> {
        let mut bin: Vec<u8> = Vec::new();
        let (mut views, mut accessors, mut meshes, mut nodes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let up = |[x, y, z]: [f32; 3]| [x, z, -y];
        let mut add = |bytes: Vec<u8>| {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
            bin.extend(bytes);
            views.len() - 1
        };
        for i in items {
            match i {
                Item::Empty { name, at, turn } => {
                    let (s, c) = (turn.to_radians() / 2.0).sin_cos();
                    nodes.push(json!({"name": name, "translation": up(*at), "rotation": [0.0, s, 0.0, c]}));
                }
                Item::Block { .. } | Item::Slab { .. } => {
                    // The box's own axes, in the world's.
                    let (name, middle, size, paint, turned) = match i {
                        Item::Slab { name, from, to, width, thick, paint } => {
                            let (a, b) = (glam::Vec3::from(*from), glam::Vec3::from(*to));
                            let along = (b - a).normalize();
                            let across = along.cross(glam::Vec3::Z).normalize();
                            let out = across.cross(along);
                            (name, ((a + b) / 2.0 - out * (*thick / 2.0)).to_array(), [*width, a.distance(b), *thick], paint, glam::Mat3::from_cols(across, along, out))
                        }
                        Item::Block { name, middle, size, paint } => (name, *middle, *size, paint, glam::Mat3::IDENTITY),
                        Item::Empty { .. } => unreachable!("above"),
                    };
                    let (mut pos, mut normal, mut uv, mut index) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                    for axis in 0..3 {
                        for side in [1.0f32, -1.0] {
                            // Two axes along the face, so that u × v points out of the box.
                            let (u, v) = if side > 0.0 { ((axis + 1) % 3, (axis + 2) % 3) } else { ((axis + 2) % 3, (axis + 1) % 3) };
                            let first = pos.len() as u16;
                            for (a, b) in [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                                let mut p = [0.0f32; 3];
                                p[axis] = side * size[axis] / 2.0;
                                p[u] = a * size[u];
                                p[v] = b * size[v];
                                let mut n = [0.0f32; 3];
                                n[axis] = side;
                                pos.push(up((turned * glam::Vec3::from(p)).to_array()));
                                normal.push(up((turned * glam::Vec3::from(n)).to_array()));
                                uv.push([a * size[u] / 2.0, b * size[v] / 2.0]);
                            }
                            index.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
                        }
                    }
                    let f = |v: &[[f32; 3]]| v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
                    let lo: Vec<f32> = (0..3).map(|k| pos.iter().map(|p| p[k]).fold(f32::MAX, f32::min)).collect();
                    let hi: Vec<f32> = (0..3).map(|k| pos.iter().map(|p| p[k]).fold(f32::MIN, f32::max)).collect();
                    let first = accessors.len();
                    let (p, n) = (add(f(&pos)), add(f(&normal)));
                    let t = add(uv.iter().flatten().flat_map(|f| f.to_le_bytes()).collect());
                    let x = add(index.iter().flat_map(|i: &u16| i.to_le_bytes()).collect());
                    accessors.push(json!({"bufferView": p, "componentType": 5126, "count": pos.len(), "type": "VEC3", "min": lo, "max": hi}));
                    accessors.push(json!({"bufferView": n, "componentType": 5126, "count": pos.len(), "type": "VEC3"}));
                    accessors.push(json!({"bufferView": t, "componentType": 5126, "count": pos.len(), "type": "VEC2"}));
                    accessors.push(json!({"bufferView": x, "componentType": 5123, "count": index.len(), "type": "SCALAR"}));
                    meshes.push(json!({"name": name, "primitives": [{"attributes": {"POSITION": first, "NORMAL": first + 1, "TEXCOORD_0": first + 2}, "indices": first + 3, "material": paint}]}));
                    nodes.push(json!({"name": name, "mesh": meshes.len() - 1, "translation": up(middle)}));
                }
            }
        }
        let image = png.map(|p| add(p.to_vec()));
        let materials: Vec<Value> = paints
            .iter()
            .map(|p| {
                let mut pbr = json!({"baseColorFactor": [p.color[0], p.color[1], p.color[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0});
                if image.is_some() {
                    pbr["baseColorTexture"] = json!({"index": 0});
                }
                json!({"name": p.name, "pbrMetallicRoughness": pbr, "doubleSided": true})
            })
            .collect();
        let mut doc = json!({
            "asset": {"version": "2.0", "generator": "OpenToyStory2"},
            "scene": 0,
            "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
            "nodes": nodes, "meshes": meshes, "materials": materials,
            "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": bin.len()}],
        });
        if let Some(view) = image {
            doc["images"] = json!([{"name": "tile", "mimeType": "image/png", "bufferView": view}]);
            doc["textures"] = json!([{"source": 0}]);
        }
        let mut json = doc.to_string().into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut out = b"glTF".to_vec();
        for w in [2, 28 + json.len() as u32 + bin.len() as u32, json.len() as u32, 0x4E4F_534A] {
            out.extend(w.to_le_bytes());
        }
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E_4942u32.to_le_bytes());
        out.extend(bin);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::write::{Item, Paint, glb};
    use super::*;

    fn block() -> Vec<u8> {
        let items = [
            Item::Block { name: "Floor".into(), middle: [0.0, 10.0, -0.5], size: [4.0, 2.0, 1.0], paint: 0 },
            Item::Empty { name: "start".into(), at: [1.0, 2.0, 3.0], turn: 0.0 },
            Item::Empty { name: "turned".into(), at: [0.0; 3], turn: 90.0 },
        ];
        glb(&items, &[Paint { name: "stone", color: [0.5, 0.25, 0.125] }], None)
    }

    /// Blender's up is the game's up (−Y), its +Y the game's +Z, and nothing is mirrored.
    #[test]
    fn axes_units_and_winding() {
        let g = parse(&block(), 256.0).unwrap();
        let floor = &g.objects[0];
        let (lo, hi) = floor.bounds().unwrap();
        assert_eq!((lo, hi), (Vec3::new(-512.0, 0.0, 2304.0), Vec3::new(512.0, 256.0, 2816.0)));
        assert_eq!(g.objects[1].origin, Vec3::new(256.0, -768.0, 512.0));
        for t in floor.parts.iter().flat_map(|p| &p.triangles) {
            let n = (t[1].pos - t[0].pos).cross(t[2].pos - t[0].pos).normalize();
            assert!(n.dot(t[0].normal) > 0.99, "the winding agrees with the normal");
            assert!(n.dot(t[0].pos - (lo + hi) / 2.0) > 0.0, "and points out of the box");
        }
        assert_eq!(g.materials[0].color, [0.5, 0.25, 0.125, 1.0]);
        assert!(g.warnings.is_empty());
    }

    /// An untouched empty faces Blender's −Y, the game's −Z; turned 90° it faces +X.
    #[test]
    fn facing() {
        let g = parse(&block(), 256.0).unwrap();
        assert!((g.objects[1].facing - 180.0).abs() < 0.01, "{}", g.objects[1].facing);
        assert!((g.objects[2].facing - 90.0).abs() < 0.01, "{}", g.objects[2].facing);
    }

    #[test]
    fn bad_files_say_what_to_do() {
        assert!(parse(b"hello", 1.0).unwrap_err().contains("glTF Binary"));
        let whole = block();
        for n in (0..whole.len()).step_by(7) {
            // Cut anywhere: an error, never a panic.
            let _ = parse(&whole[..n], 1.0).map(|g| g.objects.len());
        }
        let text = String::from_utf8_lossy(&whole).into_owned();
        assert!(text.contains("\"scene\":0"));
    }

    /// `whole`, its nodes changed by `f`, which can add numbers to the file and gets the
    /// accessor's index back.
    fn changed(whole: &[u8], f: impl FnOnce(&mut Value, &mut dyn FnMut(&[f32], &str) -> usize)) -> Vec<u8> {
        let r = header(whole).unwrap();
        let (mut json, mut bin) = (r.json.clone(), r.bin.to_vec());
        let (mut views, mut accessors) = (json["bufferViews"].as_array().unwrap().clone(), json["accessors"].as_array().unwrap().clone());
        f(&mut json, &mut |v, kind| {
            let parts = match kind {
                "SCALAR" => 1,
                "VEC3" => 3,
                _ => 4,
            };
            views.push(serde_json::json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": v.len() * 4}));
            bin.extend(v.iter().flat_map(|f| f.to_le_bytes()));
            accessors.push(serde_json::json!({"bufferView": views.len() - 1, "componentType": 5126, "count": v.len() / parts, "type": kind}));
            accessors.len() - 1
        });
        (json["bufferViews"], json["accessors"]) = (views.into(), accessors.into());
        let mut text = json.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut out = b"glTF".to_vec();
        for w in [2, (28 + text.len() + bin.len()) as u32, text.len() as u32, 0x4E4F_534A] {
            out.extend(w.to_le_bytes());
        }
        out.extend(text);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E_4942u32.to_le_bytes());
        out.extend(bin);
        out
    }

    /// A planet on a turning pivot, as Blender writes it: a quarter turn a second, over and over.
    #[test]
    fn what_hangs_from_a_turning_pivot_goes_round() {
        let turning = |keys: Vec<f32>, values: Vec<f32>, curve: &'static str| {
            changed(&block(), move |json, add| {
                let child = json["nodes"].as_array().unwrap().iter().position(|n| !n["mesh"].is_null()).unwrap();
                json["nodes"][child]["translation"] = serde_json::json!([3.0, 1.0, 0.0]);
                json["nodes"].as_array_mut().unwrap().push(serde_json::json!({"name": "pivot", "children": [child]}));
                let pivot = json["nodes"].as_array().unwrap().len() - 1;
                json["scenes"][0]["nodes"] = serde_json::json!([pivot]);
                let (input, output) = (add(&keys, "SCALAR"), add(&values, "VEC4"));
                json["animations"] = serde_json::json!([{"channels": [{"sampler": 0, "target": {"node": pivot, "path": "rotation"}}], "samplers": [{"input": input, "output": output, "interpolation": curve}]}]);
            })
        };
        let about_up = |deg: f32| Quat::from_rotation_y(deg.to_radians()).to_array();
        let keys = [0.5, 1.5, 2.5, 3.5, 4.5];
        let values: Vec<f32> = [0.0, 90.0, 180.0, 270.0, 360.0].into_iter().flat_map(about_up).collect();
        let g = parse(&turning(keys.to_vec(), values.clone(), "LINEAR"), 10.0).unwrap();
        let o = g.objects.iter().find(|o| !o.parts.is_empty()).unwrap();
        let motion = o.motion.as_ref().expect("it moves");
        // glTF (3, 1, 0) goes to (0, 1, -3), then (-3, 1, 0): the game's y and z are turned round.
        for (time, want) in [(0.0, [30.0, -10.0, 0.0]), (1.0, [0.0, -10.0, 30.0]), (2.0, [-30.0, -10.0, 0.0]), (4.0, [30.0, -10.0, 0.0]), (5.0, [0.0, -10.0, 30.0])] {
            let at = motion.at(time).transform_point3(o.origin);
            assert!(at.distance(want.into()) < 0.01, "{time} s: {at}");
        }
        let half = motion.at(0.5).transform_point3(o.origin);
        assert!((half.x - half.z).abs() < 0.01 && (half.x.hypot(half.z) - 30.0).abs() < 0.01, "round, not across: {half}");
        // Held from key to key.
        let g = parse(&turning(keys.to_vec(), values, "STEP"), 10.0).unwrap();
        let o = g.objects.iter().find(|o| !o.parts.is_empty()).unwrap();
        assert!(o.motion.as_ref().unwrap().at(0.9).transform_point3(o.origin).distance(o.origin) < 0.01);
        // Keys that leave it where it is aren't motion, and broken ones are an error.
        let still = parse(&turning(vec![0.0, 1.0], [about_up(0.0), about_up(0.0)].concat(), "LINEAR"), 10.0).unwrap();
        assert!(still.objects.iter().all(|o| o.motion.is_none()));
        assert!(parse(&turning(vec![1.0, 0.0], [about_up(0.0), about_up(9.0)].concat(), "LINEAR"), 10.0).unwrap_err().contains("damaged"));
        assert!(parse(&turning(vec![0.0, 1.0], about_up(0.0).to_vec(), "LINEAR"), 10.0).unwrap_err().contains("damaged"));
    }
}
