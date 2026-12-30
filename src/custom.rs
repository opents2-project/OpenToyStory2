//! Deviation (mod): levels of a modder's own, beside the game's fifteen (docs/modding-levels.md).
//!
//! A mod's `levels/<folder>/level.toml` is one level:
//!
//! ```toml
//! name = "Sky Garden"
//! author = "someone"          # optional
//! description = "..."         # optional
//! base = 2                    # the launcher level whose sky, music, sounds, creatures and
//!                             # pickup models it borrows
//! blank = true                # without the base's scenery, creatures, pickups and script
//! geometry = "level.glb"      # the modder's own geometry, from Blender (`glb`)
//! scale = 256.0               # optional: level units to a metre
//! music = 5                   # optional: another launcher level's music
//! lives = 5                   # optional: what Buzz starts with
//! [goal]                      # what finishes it; both have to be met
//! reach = [0.0, 0.0, 0.0]     # standing within `radius` of this
//! radius = 300.0
//! coins = 20
//! ```
//!
//! The rest of the file is a scene file's tables (`scenefile`): `[start]`, `[[creature]]`,
//! `[[new_pickup]]`, `[course]`, `[[trigger]]` and the others.
//!
//! In the `.glb`, an object whose whole name is one of these words (then a number, if any)
//! stands for something: see [`Marker`]. The `[start]` and `[goal]` tables win over markers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::formats::leveldat::{self, Object, PickupPoint, Pole};
use crate::formats::ngn::{self, Ngn};
use crate::game::{Player, World};
use crate::glb::{self, Alpha, Glb};
use crate::pickups::Kind;
use crate::pieces::Solid;
use crate::scenefile::{NewCreature, Scene, Start};

/// The folder of a mod that holds its levels, and each one's file.
pub const FOLDER: &str = "levels";
pub const FILE: &str = "level.toml";
/// How to make a level.
pub const GUIDE: &str = "https://github.com/opents2-project/OpenToyStory2/blob/main/docs/modding-levels.md";
/// Level units to a metre: Buzz (460 units) is 1.8 m tall.
pub const SCALE: f32 = 256.0;
/// The widest a level can be, in level units.
const WIDEST: f32 = 300_000.0;
/// The most triangles a level can have.
const MOST_TRIANGLES: usize = 400_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelFile {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub base: usize,
    #[serde(default)]
    pub blank: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lives: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    #[serde(flatten)]
    pub scene: Scene,
}

/// What finishes a level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    /// Level units, +Y down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coins: Option<i32>,
}

/// How near a goal counts when nothing says.
const RADIUS: f32 = 300.0;

/// The tables that are the scene's, as they're named in the file.
const SCENE_KEYS: [&str; 9] = ["spawn", "pickup", "creature", "new_pickup", "piece", "new_piece", "start", "course", "trigger"];
const KEYS: [&str; 10] = ["name", "author", "description", "base", "blank", "geometry", "scale", "music", "lives", "goal"];

impl LevelFile {
    pub fn parse(text: &str) -> Result<LevelFile, String> {
        let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        for k in ["name", "base"] {
            if !table.contains_key(k) {
                return Err(format!("{k} is missing; the top of the file needs a line like {}", if k == "name" { "name = \"My Level\"" } else { "base = 2" }));
            }
        }
        if let Some(k) = table.keys().find(|k| !SCENE_KEYS.contains(&k.as_str()) && !KEYS.contains(&k.as_str())) {
            return Err(format!("{k} isn't a setting; they are {}, and the tables {}", KEYS.join(", "), SCENE_KEYS.join(", ")));
        }
        let l: LevelFile = toml::from_str(text).map_err(|e| e.to_string())?;
        if crate::campaign::level(l.base).is_none() {
            return Err(format!("base = {}: it has to be one of the game's levels, 1 to 15", l.base));
        }
        if let Some(m) = l.music.filter(|m| crate::campaign::level(*m).is_none()) {
            return Err(format!("music = {m}: it has to be one of the game's levels, 1 to 15"));
        }
        if l.scale.is_some_and(|s| !(1.0..=10_000.0).contains(&s)) {
            return Err("scale has to be between 1 and 10000 (256 makes Buzz 1.8 metres tall)".into());
        }
        if l.blank && l.geometry.is_none() && !l.scene.new_pieces.iter().any(|p| p.solid) {
            return Err("a blank level has nothing to stand on: give it a geometry file, or [[new_piece]] tables".into());
        }
        Ok(l)
    }

    /// The whole file.
    pub fn to_toml(&self) -> String {
        let mut l = self.clone();
        l.scene.tidy();
        toml::to_string(&l).unwrap_or_default()
    }

    /// The internal id of the base level.
    pub fn base_id(&self) -> usize {
        crate::campaign::level(self.base).map_or(1, |l| l.internal_id)
    }
}

/// `text` (a level file) with its scene tables replaced by `scene`'s, the modder's settings and
/// comments above them kept.
pub fn with_scene(text: &str, scene: &Scene) -> Result<String, String> {
    let mut want = LevelFile::parse(text)?;
    want.scene = scene.clone();
    want.scene.tidy();
    let mut keep = true;
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t.trim_start_matches('[').split([']', '.']).next().unwrap_or("").trim();
            keep = !SCENE_KEYS.contains(&name);
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    let body = toml::to_string(&want.scene).unwrap_or_default();
    let out = format!("{}\n\n{body}", out.trim_end());
    // Something odd in the file (a table's name inside a long text): write it plainly instead.
    Ok(if LevelFile::parse(&out).is_ok_and(|l| l == want) { out } else { want.to_toml() })
}

/// An installed level.
#[derive(Debug, Clone)]
pub struct Entry {
    /// `<mod id>/<folder>`: its name in the progress file and for `--custom`.
    pub id: String,
    pub dir: PathBuf,
    /// The mod's name.
    pub from: String,
    /// The file, or what is wrong with it.
    pub level: Result<LevelFile, String>,
}

impl Entry {
    pub fn name(&self) -> &str {
        match &self.level {
            Ok(l) => &l.name,
            Err(_) => self.id.rsplit('/').next().unwrap_or(&self.id),
        }
    }

    pub fn read(id: String, dir: PathBuf, from: String) -> Entry {
        let level = std::fs::read_to_string(dir.join(FILE)).map_err(|e| e.to_string()).and_then(|t| LevelFile::parse(&t));
        Entry { id, dir, from, level }
    }
}

/// Every level in `mod_dirs`, mod by mod, each mod's by folder name.
pub fn find(mod_dirs: &[PathBuf]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for dir in mod_dirs {
        let mut levels: Vec<PathBuf> = std::fs::read_dir(dir.join(FOLDER)).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.join(FILE).is_file()).collect()).unwrap_or_default();
        if levels.is_empty() {
            continue;
        }
        levels.sort();
        let folder = dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let (id, name) = match crate::modding::load_mod(dir) {
            Ok(m) => (m.manifest.id.clone(), if m.manifest.name.is_empty() { m.manifest.id } else { m.manifest.name }),
            Err(_) => (folder.clone(), folder),
        };
        for l in levels {
            let id = format!("{id}/{}", l.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
            // The same mod twice (installed, and given by `--mod`): once.
            if !out.iter().any(|e| e.id == id) {
                out.push(Entry::read(id, l, name.clone()));
            }
        }
    }
    out
}

/// What an object's name makes of it. Anything else is drawn and solid.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// Where Buzz starts, facing as the object's front does. Like all that just mark a place,
    /// not drawn.
    Start,
    /// Reaching it finishes the level. A mesh is drawn, can be walked through, and its size is
    /// how near counts.
    Goal,
    Pickup(Kind),
    /// `enemy REX`, or `enemy REX from 4` for one another level lends.
    Creature { name: String, from: Option<usize> },
    /// A point the grappling hook takes.
    Hook,
    /// Drawn, and climbed from its lowest point to its highest.
    Pole,
    /// Not drawn: its top, end to end, is an edge Buzz hangs from.
    Ledge,
    /// Drawn, and slid along from its higher end.
    Zip,
    /// Solid, not drawn.
    Invisible,
    /// Drawn, not solid.
    Ghost,
}

impl Marker {
    pub fn of(name: &str) -> Option<Marker> {
        let lower = name.trim().to_ascii_lowercase().replace(['_', '-'], " ");
        // Blender's `.001`, and a number of one's own.
        let lower = lower.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches(['.', ' ']);
        Some(match lower {
            "start" => Marker::Start,
            "goal" => Marker::Goal,
            "coin" => Marker::Pickup(Kind::Coin),
            "battery" => Marker::Pickup(Kind::Battery),
            "life" => Marker::Pickup(Kind::Life),
            "laser" => Marker::Pickup(Kind::Timer),
            "discs" => Marker::Pickup(Kind::AmmoB),
            "grapple" => Marker::Pickup(Kind::AmmoA),
            "hover boots" => Marker::Pickup(Kind::HoverBoots),
            "rocket boots" => Marker::Pickup(Kind::Launch),
            "shield" => Marker::Pickup(Kind::Shield),
            "hook" => Marker::Hook,
            "pole" => Marker::Pole,
            "ledge" => Marker::Ledge,
            "zip" => Marker::Zip,
            _ => {
                let word = lower.split(' ').next().unwrap_or("");
                match word {
                    "invisible" => return Some(Marker::Invisible),
                    "ghost" => return Some(Marker::Ghost),
                    "enemy" => {}
                    _ => return None,
                }
                // `enemy <NAME> [from <level>]`, the name as the game writes it: it may hold
                // digits, spaces and underscores, so it's read from the name as given.
                let given = name.trim()[word.len()..].trim_start_matches([' ', '_', '-']);
                let given = match given.rsplit_once('.') {
                    Some((n, d)) if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) => n,
                    _ => given,
                };
                let (creature, from) = match given.to_ascii_lowercase().rfind(" from ") {
                    Some(at) => (&given[..at], given[at + 6..].trim().parse().ok()),
                    None => (given, None),
                };
                Marker::Creature { name: creature.trim().to_owned(), from }
            }
        })
    }

    fn drawn(m: &Option<Marker>) -> bool {
        matches!(m, None | Some(Marker::Goal | Marker::Pole | Marker::Zip | Marker::Ghost))
    }

    fn solid(m: &Option<Marker>) -> bool {
        matches!(m, None | Some(Marker::Invisible))
    }
}

/// What a level borrows its pickups from: the base's list 63 and special objects.
#[derive(Debug, Clone, Default)]
pub struct Base {
    pub points: Vec<PickupPoint>,
    pub objects: Vec<Option<Object>>,
}

impl Base {
    /// Reads a level's `.dat`; nothing if it can't.
    pub fn read(dat: &[u8]) -> Base {
        let points = leveldat::parse(dat).map(|l| leveldat::pickup_points(&l)).unwrap_or_default();
        Base { points, objects: leveldat::special_objects(dat).unwrap_or_default() }
    }

    /// The id of a pickup of this kind, if the level has the model.
    pub fn pickup(&self, kind: Kind) -> Option<u8> {
        if kind == Kind::Coin {
            // The commonest of its sprites: the plain coin.
            let mut count: BTreeMap<u8, usize> = BTreeMap::new();
            for p in self.points.iter().filter(|p| p.id < 0x30) {
                *count.entry(p.id).or_default() += 1;
            }
            return count.into_iter().max_by_key(|(_, n)| *n).map(|(id, _)| id).or(Some(16));
        }
        let first = 0x30..self.objects.len().min(0x100);
        first.into_iter().find(|&i| self.objects[i].is_some_and(|o| Kind::from_polys(o.polys) == kind)).map(|i| i as u8)
    }
}

/// An object of the `.glb` that moves.
#[derive(Debug, Clone)]
pub struct Mover {
    pub name: String,
    pub motion: glb::Motion,
    /// Its part of [`Built::meshes`], by index.
    pub meshes: std::ops::Range<usize>,
    /// As [`Built::solids`], where the file has it.
    pub solids: Vec<(Solid, Option<u8>)>,
}

/// A `.glb` made into a level.
#[derive(Debug, Clone, Default)]
pub struct Built {
    /// One to each drawn object (or part of a big one), in level units where they stand.
    pub meshes: Vec<ngn::Mesh>,
    pub moving: Vec<Mover>,
    pub textures: Vec<ngn::Texture>,
    /// What's solid, and the surface (the terrain's low flags byte) if it does anything.
    pub solids: Vec<(Solid, Option<u8>)>,
    /// The start and the things its markers add.
    pub scene: Scene,
    pub goal: Option<Goal>,
    pub poles: Vec<Pole>,
    /// Object units, as `leveldat::segments`.
    pub ledges: Vec<[[i32; 3]; 2]>,
    pub zips: Vec<[[i32; 3]; 2]>,
    /// Level units.
    pub hooks: Vec<[i32; 3]>,
    pub warnings: Vec<String>,
}

/// The surfaces a material's name gives: one hurts, one kills, one can't be stood still on if
/// it slopes.
fn surface(material: &str) -> Option<u8> {
    let word = material.trim().to_ascii_lowercase();
    let word = word.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches(['.', ' ', '_']);
    match word {
        "hurt" => Some(1),
        "deadly" => Some(16),
        "slippery" => Some(0xD),
        _ => None,
    }
}

/// The light of an object without painted colours: brighter from above and a little from one
/// side, so that edges show. Linear, 1.0 = the material's own colour.
fn light(n: Vec3) -> f32 {
    let sun = Vec3::new(0.35, -0.85, 0.4).normalize();
    0.45 + 0.55 * n.dot(sun).max(0.0) + 0.12 * n.dot(-sun).max(0.0)
}

/// How far in front of a wall Buzz stands against it, about (level units).
const LEDGE_REACH: f32 = 110.0;

/// The two ends of a long thin object: the middles of what it has at either end of its longest
/// line.
fn ends(o: &glb::Object) -> Option<[Vec3; 2]> {
    // Each corner once, however many triangles share it.
    let mut points: Vec<Vec3> = o.points().collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)).then(a.z.total_cmp(&b.z)));
    points.dedup_by(|a, b| a.distance_squared(*b) < 1e-4);
    let far = |from: Vec3| points.iter().copied().max_by(|a, b| from.distance_squared(*a).total_cmp(&from.distance_squared(*b)));
    let middle = points.iter().copied().reduce(|a, b| a + b)? / points.len() as f32;
    let a = far(middle)?;
    let b = far(a)?;
    let along = (b - a).normalize_or_zero();
    let length = a.distance(b);
    if length < 1.0 {
        return None;
    }
    let end = |want: f32| {
        let near: Vec<Vec3> = points.iter().copied().filter(|p| ((*p - a).dot(along) - want).abs() < length * 0.1).collect();
        near.iter().copied().sum::<Vec3>() / near.len().max(1) as f32
    };
    Some([end(0.0), end(length)])
}

fn object_units(p: Vec3) -> [i32; 3] {
    p.to_array().map(|v| (v * 32.0).round() as i32)
}

fn level_units(p: Vec3) -> [i32; 3] {
    p.to_array().map(|v| v.round() as i32)
}

/// Names a texture no level has.
fn texture_name(i: usize) -> String {
    format!("own:{i}")
}

/// Makes a level of `g`, its pickups those of `base`.
pub fn build(g: &Glb, base: &Base) -> Result<Built, String> {
    let mut out = Built { warnings: g.warnings.clone(), ..Default::default() };
    let count: usize = g.objects.iter().flat_map(|o| &o.parts).map(|p| p.triangles.len()).sum();
    if count > MOST_TRIANGLES {
        return Err(format!("it has {count} triangles; the most is {MOST_TRIANGLES}"));
    }
    if let (Some(lo), Some(hi)) = (g.objects.iter().filter_map(|o| o.bounds()).map(|b| b.0).reduce(Vec3::min), g.objects.iter().filter_map(|o| o.bounds()).map(|b| b.1).reduce(Vec3::max)) {
        let wide = (hi - lo).max_element().max(hi.abs().max_element()).max(lo.abs().max_element());
        if wide > WIDEST {
            return Err(format!("it is {wide:.0} level units across or from the middle; the most is {WIDEST:.0} ({:.0} metres at the usual scale). Is the scale applied in Blender?", WIDEST / SCALE));
        }
    }
    out.textures = g.images.iter().enumerate().map(|(i, img)| ngn::Texture { name: texture_name(i), bmp: crate::bmp::encode_rgba32(img) }).collect();
    for o in &g.objects {
        let marker = Marker::of(&o.name);
        let shown = o.bounds();
        // The middle of a mesh, or the empty's own point.
        let at = shown.map_or(o.origin, |(lo, hi)| (lo + hi) / 2.0);
        let mut line = |what: &str| {
            let e = ends(o);
            if e.is_none() {
                out.warnings.push(format!("{}: a {what} has to be a mesh, long and thin", o.name));
            }
            e
        };
        match &marker {
            Some(Marker::Start) => {
                if out.scene.start.is_some() {
                    out.warnings.push(format!("{}: there is a start already; the first one counts", o.name));
                } else {
                    out.scene.start = Some(Start { pos: at.to_array(), facing: o.facing });
                }
            }
            Some(Marker::Goal) => {
                let radius = shown.map(|(lo, hi)| ((hi - lo).max_element() / 2.0).max(100.0));
                if out.goal.is_some() {
                    out.warnings.push(format!("{}: there is a goal already; the first one counts", o.name));
                } else {
                    out.goal = Some(Goal { reach: Some(at.to_array()), radius, coins: None });
                }
            }
            Some(Marker::Pickup(kind)) => match base.pickup(*kind) {
                Some(id) => out.scene.new_pickups.push(PickupPoint { pos: level_units(at), id }),
                None => out.warnings.push(format!("{}: the base level has none of these to borrow", o.name)),
            },
            Some(Marker::Creature { name, from }) => {
                // It stands on the marker: a mesh's foot, or the empty's point.
                let foot = shown.map_or(o.origin, |(lo, hi)| Vec3::new((lo.x + hi.x) / 2.0, hi.y, (lo.z + hi.z) / 2.0));
                out.scene.creatures.push(NewCreature { creature: name.clone(), pos: level_units(foot), facing: o.facing, like: None, from: *from, size: None, still: false, rides: None });
            }
            Some(Marker::Hook) => out.hooks.push(level_units(at)),
            Some(Marker::Pole) => match line("pole") {
                Some(_) => {
                    let (lo, hi) = shown.unwrap_or_default();
                    out.poles.push(Pole { pos: object_units(Vec3::new(at.x, hi.y, at.z)), kind: 0, length: ((hi.y - lo.y) * 32.0).round() as i32 });
                }
                None => {}
            },
            Some(Marker::Ledge) => {
                if let Some([a, b]) = line("ledge") {
                    let top = shown.unwrap_or_default().0.y;
                    // Buzz catches hold from 64 units away but his body stops twice as far from
                    // a wall: a line drawn on the wall's own edge works from either side.
                    let off = (b - a).cross(Vec3::Y).normalize_or_zero() * LEDGE_REACH;
                    for by in [Vec3::ZERO, off, -off] {
                        out.ledges.push([a, b].map(|p| object_units(Vec3::new(p.x, top, p.z) + by)));
                    }
                }
            }
            Some(Marker::Zip) => {
                if let Some([a, b]) = line("zip") {
                    // From the higher end (+Y is down).
                    let line = if a.y <= b.y { [a, b] } else { [b, a] };
                    out.zips.push(line.map(object_units));
                }
            }
            _ => {}
        }
        if o.motion.is_some() && !o.parts.is_empty() {
            match &marker {
                Some(Marker::Goal) => out.warnings.push(format!("{}: it's drawn moving, but has to be reached where it starts", o.name)),
                Some(Marker::Pole | Marker::Zip) => out.warnings.push(format!("{}: it's drawn moving, but Buzz takes hold of it where it starts", o.name)),
                _ => {}
            }
        }
        let first = out.meshes.len();
        let mut solids = Vec::new();
        for part in &o.parts {
            let m = &g.materials[part.material];
            if Marker::solid(&marker) {
                let s = surface(&m.name);
                solids.extend(part.triangles.iter().map(|t| (t.map(|v| v.pos), s)));
            }
            if !Marker::drawn(&marker) {
                continue;
            }
            // 2: see-through; 8: from both sides.
            let mode = if m.alpha == Alpha::Blend { 2 } else { 0 } | if m.two_sided { 8 } else { 0 };
            // (A mesh's corners are numbered in 16 bits.)
            for some in part.triangles.chunks(20_000) {
                let vertices = some
                    .iter()
                    .flatten()
                    .map(|v| {
                        let c = v.color.unwrap_or_else(|| {
                            let l = light(v.normal);
                            [l, l, l, 1.0]
                        });
                        // 0x80 is the texture's own brightness. Never pure black, which the
                        // level data uses to mean something else.
                        let shade = |k: usize| (c[k] * m.color[k] * 128.0).round().clamp(1.0, 255.0) as u8;
                        let alpha = if m.alpha == Alpha::Blend { (c[3] * m.color[3] * 255.0).round().clamp(0.0, 254.0) as u8 } else { 0xFF };
                        ngn::Vertex { pos: v.pos.to_array(), normal: [1.0, 0.0, 0.0], color: [alpha, shade(0), shade(1), shade(2)], uv: v.uv }
                    })
                    .collect::<Vec<_>>();
                let indices = (0..vertices.len() as u16).collect();
                out.meshes.push(ngn::Mesh {
                    name: o.name.clone(),
                    textures: m.image.map(texture_name).into_iter().collect(),
                    material_extra: Vec::new(),
                    materials: vec![ngn::Material { flags: 0xC1, color: [250; 3], mode: Some(mode), texture: m.image.map(|_| 0) }],
                    vertices,
                    groups: vec![ngn::Group { prim: ngn::Prim::Triangles, material: 0, indices }],
                });
            }
        }
        match &o.motion {
            Some(m) if !o.parts.is_empty() => out.moving.push(Mover { name: o.name.clone(), motion: m.clone(), meshes: first..out.meshes.len(), solids }),
            _ => out.solids.extend(solids),
        }
    }
    Ok(out)
}

impl Built {
    /// Puts the meshes and textures into `ngn`, in the detailed and the low-detail set (both are
    /// drawn, the second filling in beyond the first's reach).
    pub fn add_to(&self, ngn: &mut Ngn) {
        ngn.textures.extend(self.textures.iter().cloned());
        for layer in ngn.layers.iter_mut().take(2) {
            for m in &self.meshes {
                layer.meshes.push(m.clone());
                layer.instances.push(ngn::Instance { pos: [0.0; 3], rot: [0; 3], scale: [1.0; 3], mesh: layer.meshes.len() as u32 - 1, flags: 0 });
            }
        }
    }
}

/// When something moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Play {
    /// Over and over.
    Loop,
    /// Once, when a `play` command says so (`command`), and then it stays as it ended.
    Asked,
    Once,
}

/// Something of a level's own that moves, ready to draw and to stand on.
#[derive(Debug, Clone)]
pub struct Moving {
    pub name: String,
    batches: Vec<crate::scene::Batch>,
    motion: glb::Motion,
    solids: Vec<(Solid, Option<u8>)>,
    /// Its movers in the world: one to each surface it has.
    movers: Vec<i32>,
    play: Play,
    /// How far into its animation it is, in ticks, and was a tick ago.
    now: f32,
    before: f32,
}

impl Moving {
    /// Takes the pieces of `built` that move out of `ngn`, where `add_to` has just put them.
    pub fn take(built: &Built, ngn: &mut Ngn) -> Vec<Moving> {
        let first: Vec<usize> = sizes(ngn).iter().take(2).map(|n| n - built.meshes.len()).collect();
        let Some(&near) = first.first() else { return Vec::new() };
        let mut out = Vec::new();
        for m in &built.moving {
            let mut batches = Vec::new();
            for i in m.meshes.clone() {
                crate::scene::merge(&mut batches, crate::scene::instance_batches(ngn, 0, near + i, [0; 3], 1.0));
            }
            out.push(Moving { name: m.name.clone(), batches, motion: m.motion.clone(), solids: m.solids.clone(), movers: Vec::new(), play: Play::Loop, now: 0.0, before: 0.0 });
        }
        for (layer, first) in ngn.layers.iter_mut().zip(first) {
            for i in built.moving.iter().flat_map(|m| m.meshes.clone()) {
                layer.instances[first + i].mesh = u32::MAX;
            }
        }
        out
    }

    /// Draws `batches`, placed for where it starts, along with it.
    pub fn carry(&mut self, batches: Vec<crate::scene::Batch>) {
        crate::scene::merge(&mut self.batches, batches);
    }

    /// Back to its start, waiting again if it's one that's played.
    pub fn reset(&mut self) {
        if self.play == Play::Once {
            self.play = Play::Asked;
        }
        (self.now, self.before) = (0.0, 0.0);
    }

    /// Makes it solid, if it is.
    pub fn add_to(&mut self, world: &mut World) {
        let kinds: std::collections::BTreeSet<Option<u8>> = self.solids.iter().map(|s| s.1).collect();
        for kind in kinds {
            let some: Vec<Solid> = self.solids.iter().filter(|s| s.1 == kind).map(|s| s.0).collect();
            self.movers.push(world.add_mover(&some, kind));
        }
        // Buzz dies some way below the lowest thing in the level, wherever that goes.
        for k in 0..=32 {
            let m = self.motion.at(self.motion.length() * k as f32 / 32.0);
            world.lowest = self.solids.iter().flat_map(|s| s.0).map(|p| m.transform_point3(p).y).fold(world.lowest, f32::max);
        }
        self.movers.iter().for_each(|&id| world.pose_mover(id, self.at(self.now)));
        world.clear_motion();
    }

    /// Is this what a command calls `name`?
    pub fn called(&self, name: &str) -> bool {
        self.name.trim().eq_ignore_ascii_case(name.trim())
    }

    /// It stays as it starts until it's played.
    pub fn wait(&mut self) {
        self.play = Play::Asked;
    }

    /// Plays it once from the start, if it isn't on its way already.
    pub fn play(&mut self) {
        if self.play != Play::Once || self.now >= self.end() {
            (self.play, self.now, self.before) = (Play::Once, 0.0, 0.0);
        }
    }

    fn end(&self) -> f32 {
        self.motion.length() * 60.0
    }

    fn at(&self, ticks: f32) -> glam::Mat4 {
        let time = ticks / 60.0;
        // The end itself is the start again.
        self.motion.at(if self.play == Play::Loop { time } else { time.min(self.motion.length() - 1e-3).max(0.0) })
    }

    /// A game tick, before Buzz moves: `p` standing on it turns with it (its going along carries
    /// him in his own tick).
    pub fn tick(&mut self, world: &World, p: &mut Player) {
        // Still while he climbs onto it.
        if self.movers.iter().any(|&id| world.held(id)) {
            self.before = self.now;
            return;
        }
        self.before = self.now;
        match self.play {
            Play::Loop => self.now += 1.0,
            Play::Asked => {}
            Play::Once => self.now = (self.now + 1.0).min(self.end()),
        }
        let m = self.at(self.now);
        for &id in &self.movers {
            let (turn, pivot) = (world.mover_turn(id), world.mover_pivot(id));
            world.pose_mover(id, m);
            world.carries(id);
            let rides = p.on_floor && p.floor_mover.is_some_and(|(f, _)| f == id);
            if let Some(from) = pivot.filter(|_| rides && world.mover_turned(id)) {
                let by = world.mover_pivot(id).unwrap_or(from) - from;
                p.pos = world.ride_turn(id, turn, world.mover_turn(id), p.pos + by) - by;
            }
        }
    }

    /// Its triangles, `alpha` of the way from the last tick but one to the last.
    pub fn batches(&self, alpha: f32) -> Vec<crate::scene::Batch> {
        let m = self.at(self.before + (self.now - self.before) * alpha);
        let mut out = self.batches.clone();
        for v in out.iter_mut().flat_map(|b| &mut b.vertices) {
            v.pos = m.transform_point3(v.pos.into()).to_array();
        }
        out
    }
}

/// How many pieces each of a level's sets has.
pub fn sizes(ngn: &Ngn) -> Vec<usize> {
    ngn.layers.iter().map(|l| l.instances.len()).collect()
}

/// Hides the base level's own pieces, the first `sizes` of each set. Its special objects stay in
/// the sets (pickups are copies of them); they're drawn one by one, and only if asked for.
pub fn hide_base(ngn: &mut Ngn, sizes: &[usize]) {
    let special: std::collections::HashSet<(usize, usize)> = ngn.specials.iter().map(|s| (s.layer, s.instance)).collect();
    for (l, (layer, n)) in ngn.layers.iter_mut().zip(sizes).enumerate() {
        for (i, inst) in layer.instances.iter_mut().enumerate().take(*n) {
            if !special.contains(&(l, i)) {
                inst.mesh = u32::MAX;
            }
        }
    }
}

/// The edits that take everything out of a base with this many creatures and pickups.
pub fn blank_scene(spawns: usize, pickups: usize) -> Scene {
    let mut s = Scene::default();
    for i in 0..spawns {
        s.spawn_mut(i).remove = true;
    }
    for i in 0..pickups {
        s.pickup_mut(i).remove = true;
    }
    s
}

/// Takes out the pickups the engine adds to a level after its list: those that are special
/// objects. `listed` came from the list (`scenefile::pickups`).
pub fn blank_pickups(p: &mut crate::pickups::Pickups, listed: usize) {
    for i in p.items.iter_mut().skip(listed).filter(|i| i.copy.is_none() && !i.is_sprite()) {
        i.removed = true;
        i.scale = 0.0;
        i.pos[1] = crate::scenefile::REMOVED_Y;
    }
}

/// A level read and ready to be put into its base.
#[derive(Debug, Clone)]
pub struct Level {
    pub entry: Entry,
    pub file: LevelFile,
    pub built: Built,
}

/// Reads a level's files. `dat` is the base's `.dat`.
pub fn load(entry: &Entry, dat: &[u8]) -> Result<Level, String> {
    let file = entry.level.clone().map_err(|e| format!("{FILE}: {e}"))?;
    let mut built = match &file.geometry {
        Some(name) => {
            // A file of the level's own folder.
            if Path::new(name).file_name().is_none_or(|f| f != name.as_str()) {
                return Err(format!("geometry = \"{name}\": just the file's name, which has to be beside {FILE}"));
            }
            let bytes = std::fs::read(entry.dir.join(name)).map_err(|_| format!("{name} isn't in the level's folder"))?;
            let g = glb::parse(&bytes, file.scale.unwrap_or(SCALE)).map_err(|e| format!("{name}: {e}"))?;
            build(&g, &Base::read(dat)).map_err(|e| format!("{name}: {e}"))?
        }
        None => Built::default(),
    };
    if file.blank && built.solids.is_empty() && !file.scene.new_pieces.iter().any(|p| p.solid) {
        return Err("nothing in the level is solid, so there is nothing to stand on".into());
    }
    if file.blank && file.scene.start.is_none() && built.scene.start.is_none() {
        // On top of the middle of it.
        let points = || built.solids.iter().flat_map(|s| s.0).chain(file.scene.new_pieces.iter().map(|p| Vec3::from(p.pos)));
        let (lo, hi) = (points().reduce(Vec3::min).unwrap_or_default(), points().reduce(Vec3::max).unwrap_or_default());
        built.warnings.push("there is no start: put an empty named start where Buzz should begin".into());
        built.scene.start = Some(Start { pos: [(lo.x + hi.x) / 2.0, lo.y - 64.0, (lo.z + hi.z) / 2.0], facing: 0.0 });
    }
    let level = Level { entry: entry.clone(), file, built };
    Ok(level)
}

impl Level {
    /// What finishes it: the file's word, then the markers'.
    pub fn goal(&self) -> Option<Goal> {
        let (f, m) = (self.file.goal, self.built.goal);
        let g = Goal {
            reach: f.and_then(|f| f.reach).or(m.and_then(|m| m.reach)),
            radius: f.and_then(|f| f.radius).or(m.and_then(|m| m.radius)),
            coins: f.and_then(|f| f.coins),
        };
        (g.reach.is_some() || g.coins.is_some()).then_some(g)
    }

    /// Its scenes in order: with `blank`, one that empties the base (its `.raw` and `.dat`);
    /// the markers' things; the file's tables.
    pub fn scenes(&self, raw: &[u8], dat: &[u8]) -> Vec<Scene> {
        let mut out = self.own_scenes();
        if self.file.blank {
            let spawns = crate::formats::packets::parse(raw).map_or(0, |p| p.iter().flat_map(crate::formats::packets::spawns).count());
            out.insert(0, blank_scene(spawns, Base::read(dat).points.len()));
        }
        out
    }

    fn own_scenes(&self) -> Vec<Scene> {
        vec![self.built.scene.clone(), self.file.scene.clone()]
    }

    /// Things in the file that won't do what they say.
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.built.warnings.clone();
        let ends = self.goal().is_some() || self.file.scene.course.as_ref().is_some_and(|c| c.finish.is_some());
        if self.file.blank && !ends {
            out.push("there is no goal, so it can't be finished: add an object named goal, or a [goal] table".into());
        }
        let coins = self.built.scene.new_pickups.iter().chain(&self.file.scene.new_pickups).filter(|p| p.id < 0x30).count() as i32;
        if let Some(want) = self.goal().and_then(|g| g.coins).filter(|w| self.file.blank && *w > coins) {
            out.push(format!("the goal wants {want} coins but the level has {coins}"));
        }
        if self.goal().is_some_and(|g| g.coins.is_some_and(|c| c < 1)) {
            out.push("the goal's coins should be 1 or more".into());
        }
        let moving: Vec<&str> = self.built.moving.iter().map(|m| m.name.as_str()).collect();
        out.extend(crate::command::problems(&self.file.scene.triggers, &moving));
        out
    }
}

/// Reads level `entry` against the player's game and says everything wrong with it: an error if
/// it can't be played, else warnings.
pub fn check(entry: &Entry, game: &Path) -> Result<Vec<String>, String> {
    let file = entry.level.as_ref().map_err(|e| format!("{FILE}: {e}"))?;
    let base = crate::campaign::level(file.base).ok_or("no such base level")?.path(game);
    let dat = std::fs::read(base.with_extension("dat")).unwrap_or_default();
    let level = load(entry, &dat)?;
    let mut out = level.problems();
    // Creatures by name: the base's, or the level it's said to come from.
    let names = |n: usize| -> Vec<String> {
        crate::campaign::level(n).and_then(|l| std::fs::read(l.path(game)).ok()).and_then(|b| ngn::parse(&b).ok()).map(|g| g.creatures.into_iter().map(|c| c.name).collect()).unwrap_or_default()
    };
    let mut known: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for c in level.own_scenes().iter().flat_map(|s| &s.creatures) {
        let n = c.from.unwrap_or(file.base);
        let has = known.entry(n).or_insert_with(|| names(n));
        if !has.iter().any(|h| h.eq_ignore_ascii_case(&c.creature)) {
            out.push(format!("there is no creature called {} in level {n}; it has {}", c.creature, has.join(", ")));
        }
    }
    let Scene { new_pieces, .. } = &level.file.scene;
    if !new_pieces.is_empty()
        && let Ok(g) = std::fs::read(&base).map_err(|e| e.to_string()).and_then(|b| ngn::parse(&b).map_err(|e| e.to_string()))
    {
        let n = g.layers.first().map_or(0, |l| l.instances.len());
        out.extend(new_pieces.iter().filter(|p| p.copy >= n).map(|p| format!("there is no piece {} to copy in level {}, which has {n}", p.copy, file.base)));
    }
    Ok(out)
}

/// How long a finished level is still shown, in ticks.
const DONE_TICKS: i32 = 200;

/// A level being played.
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub goal: Option<Goal>,
    /// Ticks played, deaths included.
    pub time: i32,
    /// Ticks since it was finished.
    pub done: Option<i32>,
    pub coins: i32,
}

/// What a tick of a [`Run`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Playing,
    /// Finished this tick.
    Finished,
    /// Finished, and long enough ago to leave.
    Leave,
}

impl Run {
    pub fn new(goal: Option<Goal>) -> Run {
        Run { goal, ..Default::default() }
    }

    /// After Buzz's `ticks` game ticks with `coins` collected. `finished`: something else ended
    /// it (a course's finish).
    pub fn tick(&mut self, p: &mut Player, coins: i32, ticks: u32, finished: bool) -> Step {
        let ticks = ticks as i32;
        self.coins = coins;
        if let Some(d) = &mut self.done {
            *d += ticks;
            return if *d > DONE_TICKS { Step::Leave } else { Step::Playing };
        }
        self.time += ticks;
        let met = self.goal.is_some_and(|g| {
            let near = g.reach.is_none_or(|at| (p.pos - Vec3::Y * crate::game::PLAYER_HEIGHT / 2.0).distance(at.into()) < g.radius.unwrap_or(RADIUS).max(1.0) + crate::game::PLAYER_HEIGHT / 2.0);
            near && g.coins.is_none_or(|c| coins >= c)
        });
        if p.health < 0 || !(met || finished) {
            return Step::Playing;
        }
        self.done = Some(0);
        p.stop_moves();
        p.frozen = true;
        Step::Finished
    }

    /// What the screen says: lines from the top.
    pub fn text(&self) -> Vec<String> {
        if self.done.is_some() {
            return vec!["level complete".into(), clock(self.time)];
        }
        self.goal.and_then(|g| g.coins).map(|c| format!("coins {} of {c}", self.coins.min(c))).into_iter().collect()
    }
}

/// Ticks as minutes and seconds.
pub fn clock(ticks: i32) -> String {
    format!("{}:{:02}.{:02}", ticks / 3600, ticks / 60 % 60, ticks % 60 * 100 / 60)
}

/// What the player has done in these levels, in a file of its own: the game's saves know nothing
/// of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Records {
    #[serde(default)]
    pub levels: BTreeMap<String, Record>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Ticks, the best time.
    pub best: i32,
}

impl Records {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("custom-levels.toml")
    }

    /// Nothing if there is no file, or it can't be read.
    pub fn read(dir: &Path) -> Records {
        std::fs::read_to_string(Records::path(dir)).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    /// Level `id` finished in `time` ticks. True if that's the first or the best.
    pub fn finished(&mut self, id: &str, time: i32) -> bool {
        let best = self.levels.get(id).is_none_or(|r| time < r.best);
        if best {
            self.levels.insert(id.to_owned(), Record { best: time });
        }
        best
    }

    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(Records::path(dir), toml::to_string(self).unwrap_or_default())
    }
}

/// `name` as a folder: lower case, letters, digits and dashes.
pub fn folder_name(name: &str) -> String {
    let id: String = name.trim().to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    id.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-")
}

/// Makes level `name` in `mod_dir`, from launcher level `base`: blank, with a small `.glb` to
/// start from, or with everything the base has. Returns its folder.
pub fn create(mod_dir: &Path, name: &str, base: usize, blank: bool) -> Result<PathBuf, String> {
    let folder = folder_name(name);
    if folder.is_empty() {
        return Err("give the level a name with some letters or digits".into());
    }
    let dir = mod_dir.join(FOLDER).join(&folder);
    if dir.exists() {
        return Err(format!("the mod already has a level in a folder named {folder}"));
    }
    let name = toml::Value::String(name.trim().to_owned()).to_string();
    let base_name = crate::campaign::level(base).ok_or("no such base level")?.name;
    let text = if blank {
        format!(
            "# A level for OpenToyStory2. How to make one:\n# {GUIDE}\nname = {name}\nauthor = \"\"\ndescription = \"\"\n\n# The game's level (1 to 15) whose sky, music, sounds, creatures and pickups this one borrows:\n# {base_name}.\nbase = {base}\n# Leave out that level's own scenery, creatures, pickups and missions.\nblank = true\n\n# The level itself. In Blender: File > Import > glTF 2.0 (not File > Open), then export over this\n# file (File > Export > glTF 2.0).\n# Objects named start, goal, coin, battery, pole, ledge, zip and so on mark places.\ngeometry = \"level.glb\"\n"
        )
    } else {
        format!("# A level for OpenToyStory2. How to make one:\n# {GUIDE}\nname = {name}\nauthor = \"\"\ndescription = \"\"\n\n# The game's level (1 to 15) this one is built on: {base_name}.\nbase = {base}\n\n# What finishes it.\n[goal]\ncoins = 20\n")
    };
    LevelFile::parse(&text)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(dir.join(FILE), text).map_err(|e| e.to_string())?;
    if blank {
        std::fs::write(dir.join("level.glb"), starter()).map_err(|e| e.to_string())?;
    }
    Ok(dir)
}

/// A one-metre check for the starter level, so sizes can be read off it.
pub fn check_tile() -> Vec<u8> {
    let n = 64u32;
    let rgba = (0..n * n)
        .flat_map(|i| {
            let (x, y) = (i % n, i / n);
            let line = x < 2 || y < 2 || x % 32 == 0 || y % 32 == 0;
            let v = if line { 150 } else if (x / 32 + y / 32).is_multiple_of(2) { 235 } else { 215 };
            [v, v, v, 255]
        })
        .collect();
    crate::scenefile::encode_png_rgba(&crate::bmp::Image { width: n, height: n, rgba })
}

/// The level a new one starts from: a floor, some steps up to a goal, coins, a pole and a drop.
pub fn starter() -> Vec<u8> {
    use glb::write::{Item, Paint};
    let block = |name: &str, middle: [f32; 3], size: [f32; 3], paint: usize| Item::Block { name: name.into(), middle, size, paint };
    let empty = |name: &str, at: [f32; 3]| Item::Empty { name: name.into(), at, turn: 180.0 };
    let mut items = vec![
        block("Floor", [0.0, 4.0, -0.5], [16.0, 16.0, 1.0], 0),
        block("Step 1", [0.0, 14.0, -0.25], [4.0, 3.0, 1.5], 1),
        block("Step 2", [0.0, 18.5, 0.0], [4.0, 3.0, 2.0], 1),
        block("Step 3", [0.0, 23.0, 0.25], [4.0, 3.0, 2.5], 1),
        block("Top", [0.0, 30.0, 0.5], [10.0, 8.0, 3.0], 0),
        block("pole", [-3.0, 30.0, 3.5], [0.15, 0.15, 3.0], 2),
        block("goal", [0.0, 32.0, 2.9], [1.0, 1.0, 1.8], 3),
        empty("start", [0.0, -1.0, 0.1]),
    ];
    for (k, at) in [[0.0, 14.0, 1.2], [0.0, 18.5, 1.7], [0.0, 23.0, 2.2], [-3.0, 6.0, 0.7], [3.0, 6.0, 0.7]].into_iter().enumerate() {
        items.push(empty(&format!("coin.{k:03}"), at));
    }
    let paints = [
        Paint { name: "ground", color: [0.35, 0.6, 0.3] },
        Paint { name: "steps", color: [0.75, 0.55, 0.3] },
        Paint { name: "metal", color: [0.6, 0.65, 0.75] },
        Paint { name: "goal", color: [1.0, 0.8, 0.15] },
    ];
    glb::write::glb(&items, &paints, Some(&check_tile()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(polys: u16) -> Option<Object> {
        Some(Object { pos: [0; 3], size: 100, flags: 0, polys })
    }

    fn base() -> Base {
        let mut objects = vec![None; 0x40];
        objects[0x31] = object(0x20);
        Base { points: vec![PickupPoint { pos: [0; 3], id: 16 }, PickupPoint { pos: [0; 3], id: 16 }, PickupPoint { pos: [0; 3], id: 3 }], objects }
    }

    #[test]
    fn names_make_markers() {
        use Marker::*;
        for (name, want) in [
            ("start", Some(Start)),
            ("Coin.012", Some(Pickup(Kind::Coin))),
            ("coin 7", Some(Pickup(Kind::Coin))),
            ("Hover_Boots", Some(Pickup(Kind::HoverBoots))),
            ("pole_2", Some(Pole)),
            ("Pole stand", None),
            ("Coin shelf", None),
            ("Ledger", None),
            ("invisible wall.003", Some(Invisible)),
            ("ghost leaves", Some(Ghost)),
            ("enemy REX.001", Some(Creature { name: "REX".into(), from: None })),
            ("enemy ROBOT_2 from 8.004", Some(Creature { name: "ROBOT_2".into(), from: Some(8) })),
            ("Cube.004", None),
        ] {
            assert_eq!(Marker::of(name), want, "{name}");
        }
    }

    #[test]
    fn the_file_says_what_is_wrong() {
        let err = |t: &str| LevelFile::parse(t).unwrap_err();
        assert!(err("base = 2").contains("name"));
        assert!(err("name = \"a\"").contains("base = 2"));
        assert!(err("name = \"a\"\nbase = 16").contains("1 to 15"));
        assert!(err("name = \"a\"\nbase = 2\nblnak = true").contains("blnak"));
        assert!(err("name = \"a\"\nbase = 2\nblank = true").contains("stand on"));
        assert!(err("name = \"a\"\nbase = 2\n[goal]\ncoin = 3").contains("coin"));
        let l = LevelFile::parse("name = \"a\"\nbase = 3\n[goal]\ncoins = 3\n[start]\npos = [1.0, 2.0, 3.0]\n[[new_pickup]]\nid = 16\npos = [1, 2, 3]").unwrap();
        assert_eq!((l.base_id(), l.goal.unwrap().coins, l.scene.new_pickups.len()), (6, Some(3), 1));
        assert_eq!(LevelFile::parse(&l.to_toml()).unwrap(), l);
    }

    /// The editor's save keeps the modder's settings and comments.
    #[test]
    fn saving_the_scene_keeps_the_rest() {
        let text = "# mine\nname = \"a\"\nbase = 3 # Bombs Away\n\n[start]\npos = [1.0, 2.0, 3.0]\n\n[goal]\n# not too many\ncoins = 3\n\n[[new_pickup]]\nid = 16\npos = [1, 2, 3]\n";
        let mut scene = Scene::default();
        scene.new_pickups.push(PickupPoint { pos: [9, 9, 9], id: 16 });
        let out = with_scene(text, &scene).unwrap();
        for kept in ["# mine", "# Bombs Away", "# not too many"] {
            assert!(out.contains(kept), "{out}");
        }
        let l = LevelFile::parse(&out).unwrap();
        assert_eq!((l.scene, l.goal.unwrap().coins), (scene, Some(3)));
        // A table's name inside a text: still right, if plain.
        let odd = "name = \"a\"\nbase = 3\ndescription = \"\"\"\n[start]\nhere\"\"\"\n";
        let l = LevelFile::parse(&with_scene(odd, &Scene::default()).unwrap()).unwrap();
        assert!(l.description.contains("here"));
    }

    #[test]
    fn the_starter_level_builds() {
        let g = glb::parse(&starter(), SCALE).unwrap();
        let b = build(&g, &base()).unwrap();
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!((b.poles.len(), b.scene.new_pickups.len(), b.textures.len()), (1, 5, 1));
        assert!(b.scene.new_pickups.iter().all(|p| p.id == 16), "the commonest sprite");
        assert!(b.scene.start.is_some() && b.goal.is_some());
        // Five boxes are solid; the pole and the goal aren't.
        assert_eq!(b.solids.len(), 5 * 12);
        assert_eq!(b.meshes.len(), 7);
    }

    fn empty_ngn() -> Ngn {
        Ngn { chunks: Vec::new(), specials: Vec::new(), textures: Vec::new(), creatures: Vec::new(), layers: vec![ngn::Layer { meshes: Vec::new(), instances: Vec::new() }; 2] }
    }

    #[test]
    fn moving_things_are_drawn_and_solid_where_they_are() {
        use glb::write::{Item, Paint, glb};
        let block = |name: &str| Item::Block { name: name.into(), middle: [0.0; 3], size: [1.0; 3], paint: 0 };
        let mut g = glb::parse(&glb(&[block("floor"), block("lift"), block("ghost fan")], &[Paint { name: "plain", color: [1.0; 3] }], None), 100.0).unwrap();
        for o in &mut g.objects[1..] {
            o.motion = Some(glb::Motion::sliding(100.0));
        }
        let b = build(&g, &base()).unwrap();
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!((b.solids.len(), b.moving[0].solids.len(), b.moving[1].solids.len()), (12, 12, 0));
        // Taken out of the still scenery of both sets, and drawn along its way, over and over.
        let mut ngn = empty_ngn();
        b.add_to(&mut ngn);
        let mut moving = Moving::take(&b, &mut ngn);
        assert_eq!(moving.len(), 2);
        for l in &ngn.layers {
            assert_eq!(l.instances.iter().filter(|i| l.meshes.get(i.mesh as usize).is_some()).count(), 1);
        }
        let mut w = World::from_surfaces(&[]);
        moving.iter_mut().for_each(|m| m.add_to(&mut w));
        let mut p = Player::new(Vec3::new(9000.0, 0.0, 0.0));
        for (ticks, x) in [(0, -50.0), (60, 50.0), (30, 100.0), (30, -50.0), (60, 50.0)] {
            (0..ticks).for_each(|_| moving.iter_mut().for_each(|m| m.tick(&w, &mut p)));
            let left = crate::scene::bounds(&moving[0].batches(1.0)).unwrap().0[0];
            assert!((left - x).abs() < 0.01, "{ticks}: {left}");
            let on = |x: f32| w.floor_below(x, 0.0, -80.0) == Some(-50.0);
            assert!(on(x + 5.0) && on(x + 95.0) && !on(x - 5.0) && !on(x + 105.0), "solid there too");
        }
        // Between two ticks.
        let half = crate::scene::bounds(&moving[0].batches(0.5)).unwrap().0[0];
        assert!((half - 49.17).abs() < 0.01, "{half}");
    }

    /// One moving block, `size` metres, under Buzz, and what a second of it does to him.
    fn riding(motion: glb::Motion, size: [f32; 3], at: Vec3, ask: bool) -> (Player, World, Vec<Moving>) {
        use glb::write::{Item, Paint, glb};
        let block = Item::Block { name: "Lift".into(), middle: [0.0; 3], size, paint: 0 };
        let mut g = glb::parse(&glb(&[block], &[Paint { name: "plain", color: [1.0; 3] }], None), SCALE).unwrap();
        g.objects[0].motion = Some(motion);
        let b = build(&g, &base()).unwrap();
        let mut ngn = empty_ngn();
        b.add_to(&mut ngn);
        let mut moving = Moving::take(&b, &mut ngn);
        let mut w = World::from_surfaces(&[]);
        moving[0].add_to(&mut w);
        if ask {
            moving[0].wait();
        }
        (Player::new(at), w, moving)
    }

    fn ride(p: &mut Player, w: &World, moving: &mut [Moving], ticks: usize) {
        for _ in 0..ticks {
            p.run_ticks(w, crate::game::Input::default(), 1, &mut |p, w| moving.iter_mut().for_each(|m| m.tick(w, p)));
        }
    }

    #[test]
    fn a_moving_platform_carries_buzz() {
        let (mut p, w, mut m) = riding(glb::Motion::sliding(SCALE), [4.0, 4.0, 1.0], Vec3::new(0.0, -SCALE * 0.5 - 8.0, 0.0), false);
        ride(&mut p, &w, &mut m, 10);
        let from = p.pos;
        ride(&mut p, &w, &mut m, 60);
        assert!(p.on_floor && (p.pos.x - from.x - SCALE).abs() < 8.0 && (p.pos.y - from.y).abs() < 8.0, "{from:?} to {:?}", p.pos);
    }

    #[test]
    fn a_turning_platform_turns_buzz_with_it() {
        let at = Vec3::new(SCALE * 2.0, -SCALE * 0.5 - 8.0, 0.0);
        let (mut p, w, mut m) = riding(glb::Motion::turning(SCALE), [8.0, 8.0, 1.0], at, false);
        ride(&mut p, &w, &mut m, 10);
        // A quarter turn in two seconds, and what is drawn turns the same way.
        let want = m[0].at(130.0).transform_point3(m[0].at(10.0).inverse().transform_point3(p.pos));
        ride(&mut p, &w, &mut m, 120);
        assert!(p.on_floor && p.pos.distance(want) < 8.0, "{:?} against {want:?}", p.pos);
        assert!(p.pos.x.abs() < SCALE * 0.5 && p.pos.z.abs() > SCALE * 1.5, "{:?}", p.pos);
    }

    #[test]
    fn a_played_thing_waits_goes_once_and_stays() {
        let (mut p, w, mut m) = riding(glb::Motion::sliding(SCALE), [4.0, 4.0, 1.0], Vec3::new(0.0, -SCALE * 0.5 - 8.0, 0.0), true);
        ride(&mut p, &w, &mut m, 60);
        assert!(p.pos.x.abs() < 1.0);
        assert!(m[0].called("lift") && !m[0].called("door"));
        m[0].play();
        ride(&mut p, &w, &mut m, 60);
        m[0].play();
        ride(&mut p, &w, &mut m, 200);
        assert!((p.pos.x - 2.0 * SCALE).abs() < 8.0, "{:?}", p.pos);
    }

    #[test]
    fn lines_surfaces_and_hidden_things() {
        use glb::write::{Item, Paint, glb};
        let block = |name: &str, middle: [f32; 3], size: [f32; 3], paint: usize| Item::Block { name: name.into(), middle, size, paint };
        let items = [
            block("zip", [0.0, 5.0, 4.0], [0.1, 10.0, 0.1], 0),
            block("ledge", [0.0, 5.0, 2.0], [4.0, 0.2, 0.2], 0),
            block("invisible wall", [0.0; 3], [1.0; 3], 0),
            block("ghost bush", [0.0; 3], [1.0; 3], 0),
            block("lava", [0.0; 3], [1.0; 3], 1),
            block("battery", [1.0, 0.0, 0.0], [0.5; 3], 0),
            block("life", [1.0, 0.0, 0.0], [0.5; 3], 0),
        ];
        let paints = [Paint { name: "plain", color: [1.0; 3] }, Paint { name: "Deadly.001", color: [1.0, 0.0, 0.0] }];
        let b = build(&glb::parse(&glb(&items, &paints, None), 100.0).unwrap(), &base()).unwrap();
        // The ends' middles; game y is −Blender z, z is Blender y.
        let mut zip = b.zips[0];
        zip.sort();
        assert_eq!(zip, [[0, -400 * 32, 0], [0, -400 * 32, 1000 * 32]]);
        let mut ledge = b.ledges[0];
        ledge.sort();
        assert_eq!(ledge, [[-200 * 32, -210 * 32, 500 * 32], [200 * 32, -210 * 32, 500 * 32]]);
        // Drawn: the zip line, the bush and the lava. Solid: the wall and the lava, which kills.
        assert_eq!(b.meshes.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["zip", "ghost bush", "lava"]);
        assert_eq!((b.solids.len(), b.solids.iter().filter(|s| s.1 == Some(16)).count()), (24, 12));
        assert_eq!(b.scene.new_pickups, [PickupPoint { pos: [100, 0, 0], id: 0x31 }]);
        assert!(b.warnings.len() == 1 && b.warnings[0].contains("life"), "the base has no life to lend: {:?}", b.warnings);
    }

    fn player_on(b: &Built) -> (Player, World) {
        let w = World::from_surfaces(&b.solids);
        let s = b.scene.start.unwrap();
        (Player::new(s.feet(&w)), w)
    }

    #[test]
    fn a_goal_needs_its_coins_and_then_its_place() {
        let b = build(&glb::parse(&starter(), SCALE).unwrap(), &base()).unwrap();
        let (mut p, w) = player_on(&b);
        for _ in 0..60 {
            p.tick_pad(&w, [0.0; 2], 0, false, false, false);
        }
        assert!(p.on_floor, "he stands on the starter level's floor");
        let goal = Goal { coins: Some(2), ..b.goal.unwrap() };
        let mut run = Run::new(Some(goal));
        assert_eq!(run.tick(&mut p, 2, 1, false), Step::Playing, "not there yet");
        p.pos = Vec3::from(goal.reach.unwrap());
        assert_eq!(run.tick(&mut p, 1, 1, false), Step::Playing, "a coin short");
        assert_eq!(run.text(), ["coins 1 of 2"]);
        assert_eq!(run.tick(&mut p, 2, 1, false), Step::Finished);
        assert_eq!(run.time, 3);
        let mut left = 0;
        while run.tick(&mut p, 2, 1, false) != Step::Leave {
            left += 1;
        }
        assert_eq!((left, run.time), (DONE_TICKS, 3), "the clock stops");
    }

    /// What the markers make works on the player: a pole is climbed, a ledge hung from, a zip
    /// line slid along, and the two surfaces hurt and kill.
    #[test]
    fn markers_and_surfaces_work_on_buzz() {
        use glb::write::{Item, Paint, glb};
        let block = |name: &str, middle: [f32; 3], size: [f32; 3], paint: usize| Item::Block { name: name.into(), middle, size, paint };
        let items = [
            block("floor", [0.0, 0.0, -0.5], [80.0, 80.0, 1.0], 0),
            block("pole", [0.0, 3.0, 2.5], [0.1, 0.1, 5.0], 0),
            block("ledge", [10.0, 0.0, 4.0], [4.0, 0.1, 0.1], 0),
            block("zip", [-10.0, 5.0, 4.0], [0.1, 10.0, 0.1], 0),
            block("spikes", [20.0, 0.0, 0.1], [4.0, 4.0, 0.2], 1),
            block("pit", [20.0, 20.0, 0.1], [4.0, 4.0, 0.2], 2),
        ];
        let paints = [Paint { name: "plain", color: [1.0; 3] }, Paint { name: "hurt", color: [1.0; 3] }, Paint { name: "deadly", color: [1.0; 3] }];
        let b = build(&glb::parse(&glb(&items, &paints, None), SCALE).unwrap(), &base()).unwrap();
        let w = World::from_surfaces(&b.solids);
        // Metres, Blender's axes.
        let at = |x: f32, y: f32, z: f32| {
            let mut p = Player::new(Vec3::new(x, -z, y) * SCALE);
            p.set_poles(b.poles.clone());
            p.set_ledges(b.ledges.clone(), b.zips.clone());
            p
        };
        let run = |p: &mut Player, ticks: usize, dir: [f32; 2], jump: bool| (0..ticks).for_each(|k| p.tick_pad(&w, dir, 0, jump && k == 0, jump, false));
        let mut p = at(0.0, 1.0, 0.0);
        run(&mut p, 10, [0.0; 2], false);
        run(&mut p, 45, [0.0, 1.0], false);
        assert!(p.pole_held().is_some(), "on the pole: {:?}", p.pos / SCALE);
        let mut p = at(10.0, 0.0, 3.0);
        run(&mut p, 90, [0.0; 2], false);
        assert!(!p.on_floor && p.pos.y < -1.5 * SCALE, "hanging from the ledge: {:?}", p.pos / SCALE);
        let mut p = at(-10.0, 1.0, 2.2);
        run(&mut p, 45, [0.0; 2], false);
        assert!(!p.on_floor && (p.pos.z - SCALE).abs() > SCALE, "sliding along the line: {:?}", p.pos / SCALE);
        let mut p = at(20.0, 0.0, 0.5);
        run(&mut p, 40, [0.0; 2], false);
        assert!((0..14).contains(&p.health), "hurt: {}", p.health);
        let mut p = at(20.0, 20.0, 0.5);
        run(&mut p, 40, [0.0; 2], false);
        assert!(p.health < 0, "killed: {}", p.health);
    }

    #[test]
    fn records_keep_the_best_time() {
        let dir = std::env::temp_dir().join(format!("ots2-records-{}", std::process::id()));
        let mut r = Records::read(&dir);
        assert!(r.finished("a/b", 500) && !r.finished("a/b", 600) && r.finished("a/b", 400));
        r.write(&dir).unwrap();
        assert_eq!(Records::read(&dir).levels["a/b"].best, 400);
        assert_eq!(clock(400), "0:06.66");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_level_is_made_found_and_loads() {
        let dir = std::env::temp_dir().join(format!("ots2-new-level-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mod.toml"), "id = \"mine\"\nname = \"Mine\"").unwrap();
        create(&dir, "My \"First\" Level!", 2, true).unwrap();
        create(&dir, "Busy", 3, false).unwrap();
        assert!(create(&dir, "busy", 3, false).unwrap_err().contains("already"));
        std::fs::create_dir_all(dir.join("levels/broken")).unwrap();
        std::fs::write(dir.join("levels/broken/level.toml"), "name = 3").unwrap();
        let found = find(&[dir.clone(), dir.clone()]);
        assert_eq!(found.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["mine/broken", "mine/busy", "mine/my-first-level"]);
        assert!(found[0].level.is_err());
        assert_eq!((found[2].name(), found[2].from.as_str()), ("My \"First\" Level!", "Mine"));
        let l = load(&found[2], &[]).unwrap();
        assert!(l.goal().is_some() && l.problems().is_empty(), "{:?}", l.problems());
        std::fs::remove_file(found[2].dir.join("level.glb")).unwrap();
        assert!(load(&found[2], &[]).unwrap_err().contains("isn't in the level's folder"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
