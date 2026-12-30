//! The launcher's "Level Editor" tab: the editor's mod, the level, the 3D view and the inspector.
//!
//! In the view: right-drag looks round, W/A/S/D fly, Q/E go down and up, the mouse
//! wheel zooms towards the cursor, Shift is faster, a left click selects what is under the cursor and Escape clears the selection. Ctrl+click adds to
//! the selection; dragging a box selects the creatures and pickups in it (or added pieces). Delete removes
//! the selection and Ctrl+D duplicates it; Ctrl+Z / Ctrl+Y undo and redo;
//! Ctrl+S saves. The palette adds creatures and pickups: pick one, then click the floor.

use std::path::{Path, PathBuf};

use eframe::egui;
use glam::{Vec2, Vec3};
use ts2::scenefile::Start;

use crate::camera::{Camera, game_to_world, world_to_game};
use crate::level::{self, EditorLevel, New};
use crate::pick::{Hit, Target};
use crate::render::Renderer;

/// World units a second.
const FLY_SPEED: f32 = 6.0;
/// World units per point of mouse wheel scroll (a notch is 40 points).
const ZOOM_SPEED: f32 = 0.05;
/// Radians a point of mouse drag.
const LOOK_SPEED: f32 = 0.005;

struct Open {
    level: EditorLevel,
    renderer: Option<Renderer>,
    texture: Option<egui::TextureId>,
    cam: Camera,
    selected: Option<Hit>,
    /// What else is selected, edited together with it.
    also: Vec<Target>,
    /// Where the box being dragged began.
    boxing: Option<egui::Pos2>,
    /// The next left click in the view places the selection there.
    placing: bool,
    /// The next left click in the view adds this.
    adding: Option<New>,
}

impl Open {
    fn select(&mut self, target: Target) {
        self.selected = Some(Hit { target, t: 0.0, point: Vec3::ZERO, triangle: None, texture: None });
        self.also.clear();
    }

    /// Selects all of `targets`, the first of them leading.
    fn select_all(&mut self, targets: Vec<Target>) {
        self.deselect();
        let mut targets = targets.into_iter();
        if let Some(t) = targets.next() {
            self.select(t);
            self.also = targets.collect();
        }
    }

    fn deselect(&mut self) {
        self.selected = None;
        self.also.clear();
    }

    /// Everything selected, the leading one first.
    fn targets(&self) -> Vec<Target> {
        self.selected.iter().map(|h| h.target).chain(self.also.iter().copied()).collect()
    }

    /// Adds `hit` to the selection, or takes it out.
    fn toggle(&mut self, hit: Hit) {
        let mut all = self.targets();
        match all.iter().position(|t| *t == hit.target) {
            Some(i) => drop(all.remove(i)),
            None => all.push(hit.target),
        }
        self.select_all(all);
    }

    fn duplicate(&mut self) {
        let made = self.level.duplicate_all(&self.targets());
        if !made.is_empty() {
            self.select_all(made);
        }
    }

    /// Deletes the selection, if it can be.
    fn delete(&mut self) {
        let before = self.level.doc.scene.clone();
        self.level.remove_all(&self.targets());
        if self.level.doc.scene != before {
            // The next added one takes its index: don't select that.
            self.deselect();
        }
    }

    /// Undoes or redoes. The selection is dropped if an added thing came or went, as the others
    /// may have changed index.
    fn step(&mut self, back: bool) {
        let before = self.level.added();
        if back {
            self.level.undo();
        } else {
            self.level.redo();
        }
        if before != self.level.added() {
            self.deselect();
        }
    }
}

/// What the launcher should do after the tab drew.
#[derive(Default)]
pub struct TabResponse {
    /// The chosen level changed (save the settings).
    pub level_changed: bool,
    /// A mod was made (rescan the mods).
    pub mods_changed: bool,
    /// Play this level from here, with the editor's mod (everything is saved).
    pub play: Option<PlayHere>,
    /// Show this folder.
    pub show: Option<PathBuf>,
}

/// A level being made.
struct NewLevel {
    name: String,
    base: usize,
    blank: bool,
}

pub struct PlayHere {
    pub level: usize,
    /// The folder of the mod's own level, if it's one of those.
    pub custom: Option<PathBuf>,
    pub mod_dir: Option<PathBuf>,
    pub start: Start,
}

#[derive(Default)]
pub struct EditorTab {
    open: Option<Open>,
    /// The editor's mod: where edits load from and save to.
    mod_dir: Option<PathBuf>,
    new_mod_name: String,
    /// The mod's own level chosen (its folder); None: one of the game's.
    own: Option<PathBuf>,
    new_level: Option<NewLevel>,
    message: Option<(bool, String)>,
}

/// Where the camera starts: at the player's start, a little above head height (stepping back
/// from it can put the camera behind a wall), else above the middle of the level, looking down.
pub fn start_camera(level: &EditorLevel) -> Camera {
    if let Some(s) = level.start {
        let mut cam = Camera::behind(Vec3::from(s.pos), s.facing.to_radians(), 0.0, 2.0);
        cam.pitch = -0.15;
        return cam;
    }
    let bounds = ts2::scene::bounds(&level.geometry);
    let centre = bounds.map_or(Vec3::ZERO, |(lo, hi)| (Vec3::from(lo) + Vec3::from(hi)) / 2.0);
    let mut cam = Camera::behind(centre, 0.0, 20.0, 20.0);
    cam.pitch = -0.6;
    cam
}

/// The editor's own mods in `mods_dir` (those with the `[editor]` mark), by folder name.
fn editor_mods(mods_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(mods_dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| level::is_editor_mod(p)).collect()).unwrap_or_default();
    out.sort();
    out
}

fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl EditorTab {
    /// Draws the tab. `game` is the checked game folder, `mods_dir` the launcher's mods folder,
    /// `level` the chosen level (kept in the launcher's settings). `playing`: the game is running.
    pub fn ui(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame, game: Option<&Path>, mods_dir: &Path, level: &mut usize, playing: bool) -> TabResponse {
        let mut resp = TabResponse::default();
        let dirty = self.open.as_ref().is_some_and(|o| o.level.dirty());
        self.shortcuts(ui);

        ui.horizontal(|ui| {
            ui.heading("Level Editor");
            if dirty {
                ui.colored_label(egui::Color32::from_rgb(230, 180, 60), "● unsaved changes");
            }
        });

        // The mod the edits go to.
        ui.horizontal(|ui| {
            ui.label("Mod:");
            let mods = editor_mods(mods_dir);
            let shown = self.mod_dir.as_deref().map_or_else(|| "(none: edits can't be saved)".to_owned(), folder_name);
            let mut picked = self.mod_dir.clone();
            ui.add_enabled_ui(!dirty, |ui| {
                egui::ComboBox::from_id_salt("editor mod").selected_text(shown).width(200.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, None, "(none)");
                    for m in &mods {
                        ui.selectable_value(&mut picked, Some(m.clone()), folder_name(m));
                    }
                });
            })
            .response
            .on_disabled_hover_text("Save or undo your changes before switching mods");
            if picked != self.mod_dir {
                self.mod_dir = picked;
                self.leave_own();
                self.reopen(game);
            }
            ui.add(egui::TextEdit::singleline(&mut self.new_mod_name).hint_text("new mod name").desired_width(140.0));
            if ui.add_enabled(!dirty && !self.new_mod_name.trim().is_empty(), egui::Button::new("New mod")).clicked() {
                match level::create_editor_mod(mods_dir, &self.new_mod_name) {
                    Ok(dir) => {
                        self.message = Some((true, format!("Made mod {}. Enable it on the Mods tab to play with it.", folder_name(&dir))));
                        self.mod_dir = Some(dir);
                        self.new_mod_name.clear();
                        self.leave_own();
                        resp.mods_changed = true;
                        self.reopen(game);
                    }
                    Err(e) => self.message = Some((false, e)),
                }
            }
        });

        // The level, and saving.
        ui.horizontal(|ui| {
            let name = |n: usize| ts2::campaign::level(n).map_or_else(String::new, |l| format!("{n}. {}", l.name));
            ui.label("Level:");
            let own = self.mod_dir.clone().map(|d| ts2::custom::find(&[d])).unwrap_or_default();
            let shown = match &self.own {
                Some(d) => own.iter().find(|e| e.dir == *d).map_or_else(|| folder_name(d), |e| e.name().to_owned()),
                None => name(*level),
            };
            ui.add_enabled_ui(!dirty, |ui| {
                egui::ComboBox::from_id_salt("editor level").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                    if !own.is_empty() {
                        ui.weak("This mod's own levels");
                        for e in &own {
                            ui.selectable_value(&mut self.own, Some(e.dir.clone()), e.name());
                        }
                        ui.separator();
                        ui.weak("The game's levels (changes replace them)");
                    }
                    for l in &ts2::campaign::LEVELS {
                        if ui.selectable_label(self.own.is_none() && *level == l.number, name(l.number)).clicked() {
                            resp.level_changed |= *level != l.number;
                            *level = l.number;
                            self.own = None;
                        }
                    }
                });
            });
            let can_make = !dirty && self.mod_dir.is_some();
            if ui.add_enabled(can_make, egui::Button::new("New level…")).on_hover_text("Makes a separate level in this mod; the game's own levels stay as they are").on_disabled_hover_text("Pick or make a mod first, and save or undo any changes").clicked() {
                self.new_level = match self.new_level {
                    Some(_) => None,
                    None => Some(NewLevel { name: String::new(), base: *level, blank: true }),
                };
            }
            let open_label = if self.open.as_ref().is_some_and(|o| o.level.custom == self.own && (self.own.is_some() || o.level.number == *level)) { "Reload" } else { "Open" };
            if ui.add_enabled(game.is_some() && !dirty, egui::Button::new(open_label)).on_disabled_hover_text("Choose the game folder on the Game Files tab, and save or undo any changes").clicked()
                && let Some(g) = game
            {
                self.open_level(g, *level);
            }
            if let Some(d) = &self.own
                && ui.button("Folder").on_hover_text("Shows the level's folder: level.toml, and level.glb to import in Blender").clicked()
            {
                resp.show = Some(d.clone());
            }
            ui.separator();
            let can_save = dirty && self.mod_dir.is_some();
            if ui.add_enabled(can_save, egui::Button::new("Save")).on_hover_text("Ctrl+S").clicked() {
                self.save();
            }
            if let Some(o) = self.open.as_mut() {
                if ui.add_enabled(o.level.can_undo(), egui::Button::new("Undo")).on_hover_text("Ctrl+Z").clicked() {
                    o.step(true);
                }
                if ui.add_enabled(o.level.can_redo(), egui::Button::new("Redo")).on_hover_text("Ctrl+Y").clicked() {
                    o.step(false);
                }
                ui.separator();
                let can_play = game.is_some() && !playing && (!dirty || self.mod_dir.is_some());
                let play = ui.add_enabled(can_play, egui::Button::new("▶ Play from here"));
                let play = play.on_hover_text("Saves, then starts the game with Buzz on the floor below the camera").on_disabled_hover_text("Close the game first; unsaved changes need a mod to save to");
                if play.clicked() {
                    resp.play = self.play_here();
                }
            }
        });
        self.new_level_form(ui, game, *level);
        if let Some((ok, m)) = &self.message {
            let colour = if *ok { egui::Color32::from_rgb(110, 190, 110) } else { egui::Color32::from_rgb(220, 80, 60) };
            ui.colored_label(colour, m);
        }
        for p in self.open.iter().flat_map(|o| &o.level.problems) {
            ui.colored_label(egui::Color32::from_rgb(230, 180, 60), format!("⚠ {p}"));
        }
        let Some(open) = self.open.as_mut() else {
            ui.add_space(12.0);
            ui.label("Pick a mod (or make one) and a level, then press Open. Without a mod you can look and select, but not save.");
            ui.label("In the view: right-drag looks round, W/A/S/D fly, Q/E go down and up, the mouse wheel zooms, Shift is faster, a left click selects (Ctrl: several, or drag a box), Escape clears.");
            return resp;
        };
        if let Some(h) = open.selected {
            let there = |t: &Target| !open.level.outline(*t).is_empty();
            open.also.retain(there);
            if !there(&h.target) {
                let rest = std::mem::take(&mut open.also);
                open.select_all(rest);
            }
        }

        egui::SidePanel::right("editor inspector").resizable(true).default_width(320.0).show_inside(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                palette(ui, open);
                inspector(ui, open);
            });
        });
        egui::CentralPanel::default().show_inside(ui, |ui| viewport(ui, frame, open));
        resp
    }

    /// Back to the game's levels (the mod's own go with the mod).
    fn leave_own(&mut self) {
        self.new_level = None;
        if self.own.take().is_some() {
            self.open = None;
        }
    }

    /// The questions a new level asks.
    fn new_level_form(&mut self, ui: &mut egui::Ui, game: Option<&Path>, level: usize) {
        let (Some(new), Some(mod_dir)) = (self.new_level.as_mut(), self.mod_dir.clone()) else { return };
        let (mut make, mut cancel) = (false, false);
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.add(egui::TextEdit::singleline(&mut new.name).hint_text("my level").desired_width(180.0));
                ui.label("Built on:");
                egui::ComboBox::from_id_salt("new level base").selected_text(level_name(new.base)).width(200.0).show_ui(ui, |ui| {
                    for l in &ts2::campaign::LEVELS {
                        ui.selectable_value(&mut new.base, l.number, format!("{}. {}", l.number, l.name));
                    }
                });
            });
            ui.radio_value(&mut new.blank, true, "Blank: your own geometry from Blender, with that level's sky, music, creatures and pickups to use");
            ui.radio_value(&mut new.blank, false, "A copy of that level to change here; no Blender needed");
            ui.horizontal(|ui| {
                make = ui.add_enabled(!new.name.trim().is_empty(), egui::Button::new("Make it")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if make {
            match ts2::custom::create(&mod_dir, &new.name, new.base, new.blank) {
                Ok(dir) => {
                    let blank = new.blank;
                    self.own = Some(dir);
                    self.new_level = None;
                    if let Some(g) = game {
                        self.open_level(g, level);
                    }
                    if self.message.is_none() {
                        let next = if blank { "In Blender, use File > Import > glTF 2.0 on its level.glb (see Folder), export over it, then press Reload." } else { "It ends at 20 coins; change [goal] in its level.toml (Folder)." };
                        self.message = Some((true, format!("Made the level. {next}")));
                    }
                }
                Err(e) => self.message = Some((false, e)),
            }
        } else if cancel {
            self.new_level = None;
        }
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().wants_keyboard_input() {
            return;
        }
        let (save, undo, redo, duplicate) = ui.input_mut(|i| {
            let save = i.consume_key(egui::Modifiers::COMMAND, egui::Key::S);
            let redo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y) || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z);
            let undo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            (save, undo, redo, i.consume_key(egui::Modifiers::COMMAND, egui::Key::D))
        });
        if save && self.mod_dir.is_some() && self.open.as_ref().is_some_and(|o| o.level.dirty()) {
            self.save();
        }
        if let Some(o) = self.open.as_mut() {
            if undo {
                o.step(true);
            }
            if redo {
                o.step(false);
            }
            if duplicate {
                o.duplicate();
            }
        }
    }

    /// Saves and says where to play from. None if saving failed.
    fn play_here(&mut self) -> Option<PlayHere> {
        if self.open.as_ref()?.level.dirty() {
            self.save();
        }
        let o = self.open.as_ref().filter(|o| !o.level.dirty())?;
        let start = Start { pos: world_to_game(o.cam.pos).to_array(), facing: o.cam.yaw.to_degrees().rem_euclid(360.0) };
        Some(PlayHere { level: o.level.number, custom: o.level.custom.clone(), mod_dir: self.mod_dir.clone(), start })
    }

    fn save(&mut self) {
        let (Some(o), Some(dir)) = (self.open.as_mut(), self.mod_dir.as_deref()) else { return };
        self.message = Some(match o.level.save(dir) {
            Ok(()) => (true, format!("Saved to {}.", folder_name(dir))),
            Err(e) => (false, e),
        });
    }

    /// Opens the current level again (after the mod changed), keeping the camera.
    fn reopen(&mut self, game: Option<&Path>) {
        if let (Some(o), Some(g)) = (&self.open, game) {
            let (n, cam) = (o.level.number, o.cam);
            self.open_level(g, n);
            if let Some(o) = self.open.as_mut() {
                o.cam = cam;
            }
        }
    }

    fn open_level(&mut self, game: &Path, number: usize) {
        let loaded = match &self.own {
            Some(dir) => EditorLevel::load_custom(game, dir),
            None => EditorLevel::load(game, number, self.mod_dir.as_deref()),
        };
        match loaded {
            Ok(level) => {
                let same = self.open.as_ref().is_some_and(|o| o.level.number == level.number && o.level.custom == level.custom);
                let cam = match &self.open {
                    Some(o) if same => o.cam,
                    _ => start_camera(&level),
                };
                self.open = Some(Open { level, renderer: None, texture: None, cam, selected: None, also: Vec::new(), boxing: None, placing: false, adding: None });
                self.message = None;
            }
            Err(e) => self.message = Some((false, e)),
        }
    }
}

fn xyz_editor(ui: &mut egui::Ui, v: &mut [i32; 3]) -> (bool, bool) {
    let (mut changed, mut done) = (false, false);
    ui.horizontal(|ui| {
        for (k, label) in ["x", "y", "z"].iter().enumerate() {
            let r = ui.add(egui::DragValue::new(&mut v[k]).speed(4.0).prefix(format!("{label} ")));
            changed |= r.changed();
            done |= r.drag_stopped() || r.lost_focus();
        }
    });
    (changed, done)
}

fn level_name(number: usize) -> &'static str {
    ts2::campaign::level(number).map_or("", |l| l.name)
}

/// What can be added to this level. Clicking one arms it; the next click in the view places it.
fn palette(ui: &mut egui::Ui, open: &mut Open) {
    let lvl = &open.level;
    let mut start = false;
    egui::CollapsingHeader::new("Add").default_open(true).show(ui, |ui| {
        ui.label("Creatures");
        ui.horizontal_wrapped(|ui| {
            for (id, name) in &lvl.creature_types {
                if ui.selectable_label(open.adding == Some(New::Creature(*id)), name).clicked() {
                    open.adding = (open.adding != Some(New::Creature(*id))).then_some(New::Creature(*id));
                    open.placing = false;
                }
            }
            if lvl.creature_types.is_empty() {
                ui.weak("None in this level.");
            }
        });
        if !lvl.offers.is_empty() {
            ui.collapsing("Creatures from other levels", |ui| {
                ui.horizontal_wrapped(|ui| {
                    for o in &lvl.offers {
                        let r = ui.selectable_label(open.adding == Some(New::Creature(o.id)), &o.name);
                        if r.on_hover_text(level_name(o.from)).clicked() {
                            open.adding = (open.adding != Some(New::Creature(o.id))).then_some(New::Creature(o.id));
                            open.placing = false;
                        }
                    }
                });
            });
        }
        ui.label("Pickups");
        ui.horizontal_wrapped(|ui| {
            for (id, name) in &lvl.pickup_types {
                if ui.selectable_label(open.adding == Some(New::Pickup(*id)), name).clicked() {
                    open.adding = (open.adding != Some(New::Pickup(*id))).then_some(New::Pickup(*id));
                    open.placing = false;
                }
            }
            if lvl.pickup_types.is_empty() {
                ui.weak("None in this level.");
            }
        });
        if ui.selectable_label(open.adding == Some(New::Trigger), "Trigger").on_hover_text("A place that runs commands when Buzz comes to it").clicked() {
            open.adding = (open.adding != Some(New::Trigger)).then_some(New::Trigger);
            open.placing = false;
        }
        start = lvl.start.is_some() && ui.button("Move Buzz's start").on_hover_text("Then left-click the floor in the view").clicked();
    });
    if start {
        open.select(Target::Start);
        open.adding = None;
        open.placing = true;
    }
    ui.add_space(6.0);
}

fn inspector(ui: &mut egui::Ui, open: &mut Open) {
    ui.heading("Selection");
    match open.selected {
        None => {
            ui.label("Nothing selected. Left-click a level piece, a creature or a pickup. Ctrl+click or drag a box for several.");
        }
        Some(_) if !open.also.is_empty() => several(ui, open),
        Some(hit) => {
            ui.label(egui::RichText::new(open.level.name(hit.target)).strong());
            egui::Grid::new("editor rows").num_columns(2).striped(true).show(ui, |ui| {
                for (k, v) in open.level.inspect(hit.target, hit.texture) {
                    ui.label(k);
                    ui.add(egui::Label::new(v).wrap());
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            edit_controls(ui, open, hit);
        }
    }
    ui.add_space(10.0);
    changes(ui, open);
    ui.add_space(8.0);
    let lvl = &open.level;
    let pieces = lvl.ngn.layers.first().map_or(0, |l| l.instances.len());
    let creatures = lvl.spawns.iter().filter(|s| !s.removed()).count();
    let pickups = lvl.pickups.iter().filter(|p| !p.removed).count();
    ui.weak(format!("{pieces} level pieces, {creatures} creatures, {pickups} pickups."));
}

fn edit_controls(ui: &mut egui::Ui, open: &mut Open, hit: Hit) {
    let lvl = &mut open.level;
    if lvl.from_geometry(hit.target) {
        ui.weak("This comes from the level's own geometry file. Change it in Blender, export over the file and press Reload.");
        return;
    }
    match hit.target {
        Target::Start => {
            let Some(mut s) = lvl.start else { return };
            ui.horizontal(|ui| {
                ui.label("Position");
                let mut pos = s.pos.map(|v| v.round() as i32);
                let (changed, done) = xyz_editor(ui, &mut pos);
                if changed {
                    s.pos = pos.map(|v| v as f32);
                    lvl.set_start(s, Some("start pos".into()));
                }
                if done {
                    lvl.end_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Facing");
                let r = ui.add(egui::DragValue::new(&mut s.facing).speed(1.0).range(0.0..=359.0).max_decimals(1).suffix("°"));
                if r.changed() {
                    lvl.set_start(s, Some("start facing".into()));
                }
                if r.drag_stopped() || r.lost_focus() {
                    lvl.end_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view");
                if open.level.doc.scene.start.is_some() && ui.button("Reset").on_hover_text("Back to the level's own start").clicked() {
                    open.level.reset_start();
                }
            });
        }
        Target::Spawn(i) => {
            let Some(s) = lvl.spawns.get(i).cloned() else { return };
            ui.label(egui::RichText::new("Edit").strong());
            ui.horizontal(|ui| {
                ui.label("Creature");
                let mut id = s.creature;
                egui::ComboBox::from_id_salt("spawn type").selected_text(lvl.creature_name(id)).show_ui(ui, |ui| {
                    for (cid, name) in &lvl.creature_types {
                        ui.selectable_value(&mut id, *cid, name);
                    }
                    if i >= lvl.original_spawns() {
                        for o in &lvl.offers {
                            ui.selectable_value(&mut id, o.id, &o.name).on_hover_text(level_name(o.from));
                        }
                    }
                });
                if id != s.creature {
                    let name = lvl.creature_name(id);
                    lvl.set_spawn_type(i, &name);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Position");
                let mut pos = s.pos;
                let (changed, done) = xyz_editor(ui, &mut pos);
                if changed {
                    lvl.set_spawn_pos(i, pos, Some(format!("spawn {i} pos")));
                }
                if done {
                    lvl.end_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Facing");
                let mut deg = s.facing_degrees();
                let r = ui.add(egui::DragValue::new(&mut deg).speed(1.4).range(0.0..=358.6).suffix("°"));
                if r.changed() {
                    lvl.set_spawn_facing(i, deg, Some(format!("spawn {i} facing")));
                }
                if r.drag_stopped() || r.lost_focus() {
                    lvl.end_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Size");
                let mut size = s.size;
                let (changed, done) = percent(ui, &mut size, "", ts2::scenefile::SIZES);
                if changed {
                    lvl.set_spawn_size(i, size, Some(format!("spawn {i} size")));
                }
                if done {
                    lvl.end_edit();
                }
            });
            if let Some(mut still) = lvl.spawn_still(i)
                && ui.checkbox(&mut still, "Only for show").on_hover_text("It stands still, does nothing and is walked through").changed()
            {
                lvl.set_spawn_still(i, still);
            }
            ui.horizontal(|ui| {
                ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view");
                duplicate_and_delete(ui, open, hit.target);
                if i < open.level.original_spawns() && open.level.spawn_edited(i) && ui.button("Reset").on_hover_text("Undo every change to this spawn").clicked() {
                    open.level.reset_spawn(i);
                }
            });
        }
        Target::Pickup(i) => {
            let Some(p) = lvl.pickups.get(i).cloned() else { return };
            if !p.editable() {
                ui.weak("The engine adds this pickup itself; it can't be edited.");
                if lvl.can_duplicate(hit.target) && ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                    open.duplicate();
                }
                return;
            }
            ui.label(egui::RichText::new("Edit").strong());
            ui.horizontal(|ui| {
                ui.label("Type");
                let mut id = p.id;
                let label = |id: u8, kind: &str| format!("{kind} (0x{id:02X})");
                egui::ComboBox::from_id_salt("pickup type").selected_text(label(p.id, &p.kind)).show_ui(ui, |ui| {
                    for (pid, kind) in &lvl.pickup_types {
                        ui.selectable_value(&mut id, *pid, label(*pid, kind));
                    }
                });
                if id != p.id {
                    lvl.set_pickup_id(i, id);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Position");
                let mut pos = p.pos;
                let (changed, done) = xyz_editor(ui, &mut pos);
                if changed {
                    lvl.set_pickup_pos(i, pos, Some(format!("pickup {i} pos")));
                }
                if done {
                    lvl.end_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view");
                duplicate_and_delete(ui, open, hit.target);
                if p.from_list && open.level.pickup_edited(i) && ui.button("Reset").clicked() {
                    open.level.reset_pickup(i);
                }
            });
        }
        Target::Trigger(i) => {
            let Some(mut t) = lvl.doc.scene.triggers.get(i).cloned() else { return };
            let was = t.clone();
            let (mut done, mut key) = (false, "pos");
            ui.horizontal(|ui| {
                ui.label("Position");
                let mut pos = t.pos.map(|v| v.round() as i32);
                let (changed, d) = xyz_editor(ui, &mut pos);
                if changed {
                    t.pos = pos.map(|v| v as f32);
                }
                done |= d;
            });
            ui.horizontal(|ui| {
                ui.label("Radius");
                let r = ui.add(egui::DragValue::new(&mut t.radius).speed(4.0).range(1.0..=10_000.0).max_decimals(0)).on_hover_text("How near Buzz has to come (256 is a metre)");
                if r.changed() {
                    key = "radius";
                }
                done |= r.drag_stopped() || r.lost_focus();
            });
            if ui.checkbox(&mut t.once, "Only the first time").changed() {
                key = "once";
                done = true;
            }
            ui.label("Commands, one to a line:");
            let mut text = t.run.join("\n");
            let r = ui.add(egui::TextEdit::multiline(&mut text).hint_text("play door\nsay The door is open!\ntp 0 -500 1200").desired_rows(3).desired_width(f32::INFINITY));
            if r.changed() {
                t.run = text.split('\n').map(str::to_owned).collect();
                key = "run";
            }
            done |= r.lost_focus();
            for line in t.run.iter().filter(|l| !l.trim().is_empty()) {
                if let Err(e) = ts2::command::Command::parse(line) {
                    ui.colored_label(egui::Color32::from_rgb(230, 120, 60), format!("{line}: {e}"));
                }
            }
            if t != was {
                lvl.set_trigger(i, t, Some(format!("trigger {i} {key}")));
            }
            if done {
                lvl.end_edit();
            }
            ui.horizontal(|ui| {
                ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view");
                duplicate_and_delete(ui, open, hit.target);
            });
        }
        Target::Instance { index, .. } => {
            piece_controls(ui, open, hit.target, index);
            let lvl = &mut open.level;
            let Some(t) = hit.texture else { return };
            let name = lvl.texture_name(t);
            ui.label(egui::RichText::new("Texture").strong());
            ui.weak(format!("Replacing {name} changes every surface that uses it."));
            ui.horizontal(|ui| {
                if ui.button("Replace texture…").clicked()
                    && let Some(path) = rfd::FileDialog::new().set_title(format!("Replace {name}")).add_filter("PNG image", &["png"]).pick_file()
                {
                    match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| ts2::scenefile::decode_png(&b)) {
                        Ok(img) => lvl.replace_texture(&name, img),
                        Err(e) => {
                            ui.colored_label(egui::Color32::RED, format!("{}: {e}", path.display()));
                        }
                    }
                }
                if lvl.doc.textures.contains_key(&name) && ui.button("Revert texture").clicked() {
                    lvl.revert_texture(&name);
                }
            });
        }
    }
}

/// A size as a percentage: (changed, finished changing).
fn percent(ui: &mut egui::Ui, size: &mut f32, prefix: &str, range: std::ops::RangeInclusive<f32>) -> (bool, bool) {
    let mut v = (*size * 100.0).round();
    let r = ui.add(egui::DragValue::new(&mut v).speed(1.0).range(range.start() * 100.0..=range.end() * 100.0).prefix(prefix).suffix("%"));
    if r.changed() {
        *size = v / 100.0;
    }
    (r.changed(), r.drag_stopped() || r.lost_focus())
}

fn piece_controls(ui: &mut egui::Ui, open: &mut Open, target: Target, i: usize) {
    let lvl = &mut open.level;
    let Some(now) = lvl.piece(i) else {
        ui.weak("The level's scripts move or use this one; it can't be edited.");
        return;
    };
    let (mut at, mut solid) = (now, lvl.piece_solid(i));
    let was_solid = solid;
    let original = i < lvl.original_pieces();
    let (mut changed, mut done) = (None, false);
    ui.label(egui::RichText::new("Edit").strong());
    ui.horizontal(|ui| {
        ui.label("Position");
        for (k, label) in ["x ", "y ", "z "].iter().enumerate() {
            let r = ui.add(egui::DragValue::new(&mut at.pos[k]).speed(4.0).max_decimals(1).prefix(*label));
            if r.changed() {
                at.pos[k] = (at.pos[k] * 2.0).round() / 2.0;
                changed = Some("pos");
            }
            done |= r.drag_stopped() || r.lost_focus();
        }
    });
    ui.horizontal(|ui| {
        ui.label("Turn");
        let r = ui.add(egui::DragValue::new(&mut at.turn).speed(1.0).range(0.0..=359.0).max_decimals(1).suffix("°"));
        if r.changed() {
            changed = Some("turn");
        }
        done |= r.drag_stopped() || r.lost_focus();
        if ui.button("+90°").clicked() {
            at.turn = (at.turn + 90.0) % 360.0;
            changed = Some("turn");
            done = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Size");
        for (k, label) in ["x ", "y ", "z "].iter().enumerate() {
            let (c, d) = percent(ui, &mut at.size[k], label, ts2::pieces::SIZES);
            if c {
                changed = Some("size");
            }
            done |= d;
        }
        let mut all = at.size[0];
        let (c, d) = percent(ui, &mut all, "all ", ts2::pieces::SIZES);
        if c {
            let by = all / at.size[0];
            at.size = at.size.map(|s| (s * by).clamp(*ts2::pieces::SIZES.start(), *ts2::pieces::SIZES.end()));
            changed = Some("size");
        }
        done |= d;
    });
    if lvl.piece_edited(i) {
        ui.checkbox(&mut solid, "Solid").on_hover_text("Buzz and creatures bump into it and can stand on it");
    }
    if changed.is_some() || solid != was_solid {
        lvl.set_piece(i, at, solid, changed.map(|what| format!("piece {i} {what}")));
    }
    if done {
        lvl.end_edit();
    }
    if original && lvl.piece_collides(i) {
        ui.weak("The level's own collision stays where this piece was: moved or deleted, it leaves something invisible to bump into or stand on. Copies don't.");
    }
    ui.horizontal(|ui| {
        ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view");
        duplicate_and_delete(ui, open, target);
        if original && open.level.piece_edited(i) && ui.button("Reset").on_hover_text("Undo every change to this piece").clicked() {
            open.level.reset_piece(i);
        }
    });
    ui.add_space(6.0);
}

/// The panel for more than one thing selected.
fn several(ui: &mut egui::Ui, open: &mut Open) {
    let targets = open.targets();
    let count = |f: fn(&Target) -> bool| targets.iter().filter(|t| f(t)).count();
    let kinds = [
        (count(|t| matches!(t, Target::Instance { .. })), "level pieces"),
        (count(|t| matches!(t, Target::Spawn(_))), "creatures"),
        (count(|t| matches!(t, Target::Pickup(_))), "pickups"),
        (count(|t| matches!(t, Target::Start)), "Buzz's start"),
        (count(|t| matches!(t, Target::Trigger(_))), "triggers"),
    ];
    ui.label(egui::RichText::new(format!("{} selected", targets.len())).strong());
    ui.label(kinds.iter().filter(|k| k.0 > 0).map(|(n, what)| format!("{what}: {n}")).collect::<Vec<_>>().join(", "));
    ui.add_space(6.0);
    // The numbers are those of the first one that moves; the rest keep their places round it.
    if let Some(at) = targets.iter().find_map(|t| open.level.position(*t)) {
        ui.horizontal(|ui| {
            ui.label("Position");
            let was = at.to_array().map(|v| v.round() as i32);
            let mut pos = was;
            let (changed, done) = xyz_editor(ui, &mut pos);
            if changed {
                let by = Vec3::from([0, 1, 2].map(|k| (pos[k] - was[k]) as f32));
                open.level.move_all(&targets, by, Some("several pos".into()));
            }
            if done {
                open.level.end_edit();
            }
        });
    }
    ui.horizontal(|ui| {
        ui.toggle_value(&mut open.placing, "Place at click").on_hover_text("Then left-click the floor in the view; they keep their places round the first");
        if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
            open.duplicate();
        }
        if ui.button("Delete").on_hover_text("Delete key").clicked() {
            open.delete();
        }
    });
}

fn duplicate_and_delete(ui: &mut egui::Ui, open: &mut Open, target: Target) {
    let can = open.level.can_duplicate(target);
    if ui.add_enabled(can, egui::Button::new("Duplicate")).on_hover_text("Ctrl+D").on_disabled_hover_text("The level's scripts depend on this one").clicked() {
        open.duplicate();
    }
    if ui.button("Delete").on_hover_text("Delete key").clicked() {
        open.delete();
    }
}

/// Every edit, each with a way back: the only way to get a deleted object back besides undo.
fn changes(ui: &mut egui::Ui, open: &mut Open) {
    let scene = open.level.doc.scene.clone();
    let textures: Vec<String> = open.level.doc.textures.keys().cloned().collect();
    let n = scene.spawns.len() + scene.pickups.len() + scene.creatures.len() + scene.new_pickups.len() + scene.pieces.len() + scene.new_pieces.len() + scene.triggers.len() + textures.len() + scene.start.is_some() as usize;
    egui::CollapsingHeader::new(format!("Changes ({n})")).default_open(true).show(ui, |ui| {
        if n == 0 {
            ui.weak("None yet.");
        }
        if scene.start.is_some() {
            ui.horizontal(|ui| {
                if ui.small_button("Revert").clicked() {
                    open.level.reset_start();
                }
                if ui.link("Buzz's start: moved").clicked() {
                    open.select(Target::Start);
                }
            });
        }
        for s in &scene.spawns {
            let mut what = Vec::new();
            if s.remove {
                what.push("deleted".to_owned());
            }
            if let Some(t) = &s.creature {
                what.push(format!("now {t}"));
            }
            if s.pos.is_some() {
                what.push("moved".into());
            }
            if s.facing.is_some() {
                what.push("turned".into());
            }
            if s.size.is_some() {
                what.push("resized".into());
            }
            ui.horizontal(|ui| {
                if ui.small_button("Revert").clicked() {
                    open.level.reset_spawn(s.index);
                }
                let r = ui.link(format!("Spawn {}: {}", s.index, what.join(", ")));
                if r.clicked() && !s.remove {
                    open.select(Target::Spawn(s.index));
                }
            });
        }
        for p in &scene.pickups {
            let mut what = Vec::new();
            if p.remove {
                what.push("deleted".to_owned());
            }
            if let Some(id) = p.id {
                what.push(format!("now 0x{id:02X}"));
            }
            if p.pos.is_some() {
                what.push("moved".into());
            }
            ui.horizontal(|ui| {
                if ui.small_button("Revert").clicked() {
                    open.level.reset_pickup(p.index);
                }
                let r = ui.link(format!("Pickup {}: {}", p.index, what.join(", ")));
                if r.clicked() && !p.remove {
                    open.select(Target::Pickup(p.index));
                }
            });
        }
        for p in &scene.pieces {
            let what: Vec<_> = [(p.remove, "deleted"), (p.pos.is_some(), "moved"), (p.turn.is_some(), "turned"), (p.size.is_some(), "resized")].iter().filter(|w| w.0).map(|w| w.1).collect();
            ui.horizontal(|ui| {
                if ui.small_button("Revert").clicked() {
                    open.level.reset_piece(p.index);
                }
                let r = ui.link(format!("Piece {}: {}", p.index, what.join(", ")));
                if r.clicked() && !p.remove {
                    open.select(Target::Instance { layer: 0, index: p.index });
                }
            });
        }
        // Added things: Delete takes them away again.
        let first = open.level.original_spawns();
        let mut added: Vec<Target> = (first..open.level.spawns.len()).map(Target::Spawn).collect();
        added.extend(open.level.pickups.iter().filter(|p| p.added.is_some()).map(|p| Target::Pickup(p.index)));
        let first = open.level.original_pieces();
        added.extend((0..scene.new_pieces.len()).map(|k| Target::Instance { layer: 0, index: first + k }));
        added.extend((0..scene.triggers.len()).map(Target::Trigger));
        for t in added {
            ui.horizontal(|ui| {
                let delete = ui.small_button("Delete").clicked();
                let link = ui.link(format!("{} (added)", open.level.name(t))).clicked();
                if delete || link {
                    open.select(t);
                }
                if delete {
                    open.delete();
                }
            });
        }
        for name in &textures {
            ui.horizontal(|ui| {
                if ui.small_button("Revert").clicked() {
                    open.level.revert_texture(name);
                }
                ui.label(format!("Texture {name}: replaced"));
            });
        }
    });
}

/// The mouse wheel moves the camera towards whatever is under the cursor, or away from it.
fn zoom(ui: &egui::Ui, response: &egui::Response, cam: &mut Camera) {
    let Some(at) = response.hover_pos() else { return };
    // Shift turns the wheel's scroll sideways.
    let (scroll, fast) = ui.input(|i| (i.smooth_scroll_delta.x + i.smooth_scroll_delta.y, if i.modifiers.shift { 4.0 } else { 1.0 }));
    if scroll != 0.0 {
        let (at, size) = (at - response.rect.min, response.rect.size());
        let ray = cam.ray(Vec2::new(at.x, at.y), Vec2::new(size.x, size.y));
        cam.pos += game_to_world(ray.dir).normalize() * scroll * ZOOM_SPEED * fast;
    }
}

fn viewport(ui: &mut egui::Ui, frame: &eframe::Frame, open: &mut Open) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let Some(rs) = frame.wgpu_render_state() else {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "The 3D view needs the wgpu renderer.", egui::FontId::proportional(16.0), egui::Color32::GRAY);
        return;
    };
    let ppp = ui.ctx().pixels_per_point();
    let px = [(rect.width() * ppp).round() as u32, (rect.height() * ppp).round() as u32];

    // Looking and flying.
    if response.dragged_by(egui::PointerButton::Secondary) {
        let d = response.drag_delta();
        open.cam.look(d.x * LOOK_SPEED, -d.y * LOOK_SPEED);
    }
    zoom(ui, &response, &mut open.cam);
    let mut moving = false;
    if response.hovered() && !ui.ctx().wants_keyboard_input() {
        let (dt, step, escape, delete) = ui.input(|i| {
            let k = |key| if i.key_down(key) && !i.modifiers.command { 1.0 } else { 0.0 };
            let fast = if i.modifiers.shift { 4.0 } else { 1.0 };
            let step = Vec3::new(k(egui::Key::D) - k(egui::Key::A), k(egui::Key::E) - k(egui::Key::Q), k(egui::Key::W) - k(egui::Key::S)) * fast;
            (i.stable_dt.min(0.1), step, i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Delete))
        });
        if step != Vec3::ZERO {
            open.cam.fly(step * FLY_SPEED * dt);
            moving = true;
        }
        if escape {
            open.deselect();
            open.placing = false;
            open.adding = None;
        }
        if delete {
            open.delete();
        }
    }

    // Selecting, or placing the selection or a new thing (whichever was chosen last).
    if open.placing {
        open.adding = None;
    }
    let adds = ui.input(|i| i.modifiers.command);
    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let at = Vec2::new((pos.x - rect.min.x) * ppp, (pos.y - rect.min.y) * ppp);
        let ray = open.cam.ray(at, Vec2::new(px[0] as f32, px[1] as f32));
        match (open.placing, open.selected.map(|h| h.target)) {
            _ if open.adding.is_some() => {
                // A click on the sky adds nothing and leaves it armed.
                if let Some(t) = open.adding.and_then(|new| open.level.add(new, &ray)) {
                    open.select(t);
                    open.adding = None;
                }
            }
            (true, Some(target)) => {
                if let (Some(p), Some(now)) = (open.level.drop_point(target, &ray), open.level.position(target)) {
                    let by = Vec3::from(p.map(|v| v as f32)) - now;
                    open.level.move_all(&open.targets(), by, None);
                }
                open.placing = false;
            }
            _ => {
                let hit = open.level.picks.pick(&ray);
                open.placing = false;
                match hit {
                    Some(h) if adds => open.toggle(h),
                    None if adds => {}
                    _ => {
                        open.deselect();
                        open.selected = hit;
                    }
                }
            }
        }
    }

    // A box dragged round several things.
    if response.drag_started_by(egui::PointerButton::Primary) {
        open.boxing = ui.input(|i| i.pointer.press_origin());
    }
    let dragged = open.boxing.zip(ui.input(|i| i.pointer.latest_pos())).map(|(a, b)| egui::Rect::from_two_pos(a, b));
    if let Some(area) = dragged.filter(|_| response.drag_stopped_by(egui::PointerButton::Primary)) {
        let view = open.cam.view_proj(rect.width() / rect.height());
        let inside = |p: Vec3| {
            let c = view * game_to_world(p).extend(1.0);
            let at = rect.min + egui::vec2((c.x / c.w + 1.0) / 2.0 * rect.width(), (1.0 - c.y / c.w) / 2.0 * rect.height());
            c.w > 0.0 && area.contains(at)
        };
        let mut all = if adds { open.targets() } else { Vec::new() };
        for t in open.level.seen(world_to_game(open.cam.pos), inside) {
            if !all.contains(&t) {
                all.push(t);
            }
        }
        open.select_all(all);
    }
    if !response.dragged_by(egui::PointerButton::Primary) {
        open.boxing = None;
    }

    let renderer = open.renderer.get_or_insert_with(|| Renderer::new(&rs.device, &rs.queue, &open.level));
    renderer.sync(&rs.device, &rs.queue, &open.level);
    // The highlight follows the selection as it's edited.
    let tris: Vec<[Vec3; 3]> = open.selected.iter().map(|h| h.target).chain(open.also.iter().copied()).flat_map(|t| open.level.outline(t)).copied().collect();
    renderer.set_highlight(&rs.device, &tris);

    if renderer.resize(&rs.device, px) {
        let target = renderer.target.as_ref().expect("resized");
        let mut egui_renderer = rs.renderer.write();
        match open.texture {
            Some(id) => egui_renderer.update_egui_texture_from_wgpu_texture(&rs.device, &target.view, wgpu::FilterMode::Linear, id),
            None => open.texture = Some(egui_renderer.register_native_texture(&rs.device, &target.view, wgpu::FilterMode::Linear)),
        }
    }
    renderer.render(&rs.device, &rs.queue, &open.cam);
    if let Some(id) = open.texture {
        ui.painter().image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
    if let Some(area) = dragged.filter(|_| open.boxing.is_some()) {
        let colour = egui::Color32::from_rgb(255, 220, 120);
        ui.painter().rect(area.intersect(rect), 0.0, colour.gamma_multiply(0.1), egui::Stroke::new(1.0_f32, colour), egui::StrokeKind::Inside);
    }
    let hint = if open.adding.is_some() {
        "Click the floor to add it there (Escape cancels)"
    } else if open.placing { "Click the floor to place the selection (Escape cancels)" } else { "" };
    ui.painter().text(rect.left_top() + egui::vec2(6.0, 6.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(14.0), egui::Color32::from_rgb(255, 220, 120));
    ui.painter().text(rect.left_bottom() + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, open.cam.to_fix(), egui::FontId::monospace(11.0), egui::Color32::from_gray(200));
    if open.placing || open.adding.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if moving || response.dragged() {
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws the side panel, after `events`; the middle of each text drawn.
    fn panel(ctx: &egui::Context, open: &mut Open, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 3000.0));
        let out = ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| inspector(ui, open));
        });
        fn texts(s: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
        found
    }

    fn click(ctx: &egui::Context, open: &mut Open, label: &str) {
        // The first frame measures the rows.
        panel(ctx, open, Vec::new());
        let pos = panel(ctx, open, Vec::new()).into_iter().find(|(t, _)| t == label).unwrap_or_else(|| panic!("no {label}")).1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        panel(ctx, open, vec![egui::Event::PointerMoved(pos)]);
        panel(ctx, open, vec![button(true)]);
        panel(ctx, open, vec![button(false)]);
    }

    /// With the user's game: New level's questions make a level in the mod and open it.
    #[test]
    fn a_new_level_is_made_and_opened() {
        let Some(game) = std::env::var_os("TS2_GAME_DIR").map(PathBuf::from) else {
            eprintln!("skipped: TS2_GAME_DIR not set");
            return;
        };
        let mods = std::env::temp_dir().join(format!("opents2-new-level-{}", std::process::id()));
        let dir = level::create_editor_mod(&mods, "own").unwrap();
        let mut tab = EditorTab { mod_dir: Some(dir.clone()), new_level: Some(NewLevel { name: "Sky Walk".into(), base: 2, blank: true }), ..Default::default() };
        let ctx = egui::Context::default();
        let mut frame = |events: Vec<egui::Event>| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 400.0));
            let out = ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.new_level_form(ui, Some(&game), 5));
            });
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        frame(Vec::new());
        let pos = frame(Vec::new()).into_iter().find(|(t, _)| t == "Make it").expect("the button").1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        let open = tab.open.as_ref().unwrap_or_else(|| panic!("not opened: {:?}", tab.message));
        assert_eq!((open.level.custom.clone(), open.level.number), (Some(dir.join("levels/sky-walk")), 2));
        let play = tab.play_here().expect("can be played from here");
        assert_eq!(play.custom, tab.own);
        std::fs::remove_dir_all(&mods).unwrap();
    }

    /// Scrolling up over the view goes forwards, and down goes back to the same place.
    #[test]
    fn wheel_zooms() {
        let ctx = egui::Context::default();
        let mut cam = Camera { pos: Vec3::ZERO, yaw: 0.7, pitch: -0.2 };
        let mut notch = |pos: egui::Pos2, y: f32| {
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), modifiers: Default::default() };
            let mut events = vec![egui::Event::PointerMoved(pos), wheel];
            // The first frame places the view, and egui spreads a notch over several more.
            for _ in 0..60 {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
                let _ = ctx.run(egui::RawInput { screen_rect: Some(screen), events: std::mem::take(&mut events), ..Default::default() }, |ctx| {
                    egui::SidePanel::left("side").exact_width(100.0).show(ctx, |_| {});
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                        let (_, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                        zoom(ui, &response, &mut cam);
                    });
                });
            }
            cam
        };
        let centre = egui::pos2(250.0, 150.0);
        notch(centre, 0.0);
        let near = notch(centre, 1.0);
        assert!((near.pos.length() - 40.0 * ZOOM_SPEED).abs() < 0.1, "{near:?}");
        assert!(near.pos.normalize().dot(near.forward()) > 0.99, "{near:?}");
        assert!(notch(centre, -1.0).pos.length() < 0.1);
        // Over the side panel, the wheel isn't the view's.
        let before = notch(egui::pos2(20.0, 150.0), 0.0).pos;
        assert_eq!(notch(egui::pos2(20.0, 150.0), 1.0).pos, before);
    }

    /// A trigger's panel: its tick box works, and a command that makes no sense is pointed out.
    #[test]
    fn trigger_controls_work() {
        let ngn = ts2::formats::ngn::Ngn { chunks: Vec::new(), specials: Vec::new(), textures: Vec::new(), creatures: Vec::new(), layers: Vec::new() };
        let mut level = EditorLevel::from_lists(1, ngn, Vec::new(), Vec::new(), Vec::new(), Default::default());
        let t = ts2::scenefile::Trigger { run: vec!["say hi".into(), "jump".into(), String::new()], ..ts2::scenefile::Trigger::at([0.0; 3]) };
        level.edit(None, |d| d.scene.triggers.push(t));
        let cam = start_camera(&level);
        let mut open = Open { level, renderer: None, texture: None, cam, selected: None, also: Vec::new(), boxing: None, placing: false, adding: None };
        open.select(Target::Trigger(0));
        let ctx = egui::Context::default();
        click(&ctx, &mut open, "Only the first time");
        assert!(open.level.doc.scene.triggers[0].once);
        let shown: Vec<String> = panel(&ctx, &mut open, Vec::new()).into_iter().map(|t| t.0).collect();
        assert!(shown.iter().any(|t| t.contains("no command jump")) && !shown.iter().any(|t| t.contains("no command say")), "{shown:?}");
        click(&ctx, &mut open, "Delete");
        assert!(open.level.doc.scene.triggers.is_empty());
    }

    /// With the user's game: a piece is copied, turned, made unsolid and deleted with the mouse.
    #[test]
    fn piece_controls_work() {
        let Some(game) = std::env::var_os("TS2_GAME_DIR").map(PathBuf::from) else {
            eprintln!("skipped: TS2_GAME_DIR not set");
            return;
        };
        let level = EditorLevel::load(&game, 14, None).unwrap();
        let cam = start_camera(&level);
        let mut open = Open { level, renderer: None, texture: None, cam, selected: None, also: Vec::new(), boxing: None, placing: false, adding: None };
        let ctx = egui::Context::default();
        let i = (0..open.level.original_pieces()).find(|&i| open.level.piece(i).is_some() && open.level.piece_collides(i)).unwrap();
        open.select(Target::Instance { layer: 0, index: i });
        click(&ctx, &mut open, "Duplicate");
        let copy = open.level.original_pieces();
        assert_eq!(open.selected.map(|h| h.target), Some(Target::Instance { layer: 0, index: copy }));
        click(&ctx, &mut open, "+90°");
        assert_eq!(open.level.piece(copy).unwrap().turn, 90.0);
        assert!(open.level.piece_solid(copy));
        click(&ctx, &mut open, "Solid");
        assert!(!open.level.piece_solid(copy));
        let t = std::time::Instant::now();
        click(&ctx, &mut open, "+90°");
        println!("an edit and four panels: {:?}", t.elapsed());
        click(&ctx, &mut open, "Delete");
        assert!(open.level.doc.scene.is_empty() && open.selected.is_none());
    }
}
