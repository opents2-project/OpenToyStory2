//! Level 8 (start-up 0x423020, frame script 0x423200).
//!
//! - Specials 2–9 spin about Y, each at a speed that swings with its own phase.
//! - Hamm (slot 0, list 0xA), the hint character (0x29, list 5), the finder (slot 2, list
//!   0xB: five aliens, token 1).
//! - A race (slot 1, list 0xC): the racer flies along level.dat list 13, speeding up to 3000
//!   (1/65536 of a segment) a tick; Buzz wins by landing on the far ledge first (token 2),
//!   loses by landing anywhere else or when the racer gets there. Lost, it starts over once
//!   the racer is out of sight.
//! - Water in the pool (mode 3 at −0x8200).
//! - The boss (slot 40, list 0x11, in room 5; token 4) with its routine 0x422660.
//!
//! - The claw machine in room 4 (token 3): see [`Claw`].
//!
//! - Two electric arcs between lists 14 and 15 (0x422D20), striking Buzz when he's near and
//!   low enough. Room 2's lobbers (list 16, particle 0x60). Room 4's swaying specials
//!   0x14–0x17, with their creaks.
//!
//! Not ported: lights.

use crate::boxes::Boxes;
use crate::creatures::{Creatures, ParticleRequest};
use crate::formats::exe::Exe;
use crate::formats::leveldat::PointList;
use crate::game::{Player, World};
use crate::script::{near, near_sq, near_xz, sin_table, touched, Common, Crew, Script, Team};
use crate::specials::Specials;

const HINTS: u32 = 0x4F2F30;
const FINDER_ASK: u32 = 0x4F2AE4;
const FINDER_THANKS: u32 = 0x4F2B58;
const RACE_ASK: u32 = 0x4F2BA0;
const BOSS_TEXT: u32 = 0x4F2A68;

const HAMM: (usize, i16) = (0, 0xA);
const RACER: (usize, i16) = (1, 0xC);
const FINDER: (usize, i16) = (2, 0xB);
const HINT: (usize, i16) = (0x29, 5);
const BOSS: (usize, i16) = (40, 0x11);
/// The racer's path (level.dat list 13).
const TRACK: i16 = 13;

/// One electric arc (0x422D20): where it strikes, how long it lasts, the time left and its
/// place in the list.
#[derive(Default, Clone, Copy)]
struct Arc {
    at: [i32; 3],
    span: i32,
    left: i32,
    index: usize,
}

pub struct Level8 {
    /// The spinners' angle and phase (0x52FB20 pairs).
    spin: [(i32, i32); 8],
    /// The race: position along the track (16.16 segments, 0x52FAD8), speed (0x52FADC) and
    /// the racer's bob (0x52FA84).
    t: i32,
    speed: i32,
    bob: i32,
    claw: Option<Claw>,
    /// The two arcs (0x52FA60 / 0x52FAFC / 0x52FB90 / 0x52FBAC).
    arcs: [Arc; 2],
    /// 0x52FA90: the glowing texture's scroll.
    tex_roll: i32,
    /// Room 4's swaying specials: phases (0x52FB78, 0x52FB6C, 0x52FB68, 0x52FB70) and the time
    /// to the next creak (0x52FB80).
    sway: [i32; 4],
    creak: i32,
    /// Room 2's lobbers: the wait (0x52FB98) and the next point of list 16 (0x52FAF8).
    lob_wait: i32,
    lob_next: usize,
    /// 0x52FB7C: the boss's taunt timer (0x3C at the level's start, 0x4A1A50).
    taunt: i32,
    common: Common,
}

/// The claw machine in room 4 (in 0x423200). Each stomp on its button (surface 8) moves it
/// on a step: sweep across (x), sweep along (z), drop. At the bottom it closes; within 0xF of
/// the prize (token 3) it lifts it, carries it to the chute and lets go, and the prize falls
/// out where Buzz can take it. Otherwise it rises empty and waits again.
struct Claw {
    /// 0x52FAE8: the claw's base (special 0xA's place less 0x4000 across and along).
    base: [i32; 3],
    /// 0x52FB88: 0 waiting, 1–2 sweeping, 3 dropping, 4 closing, 5 rising, 6 to the chute,
    /// 7 done.
    state: i32,
    /// 0x52FBA0 / 0x52FBA4: the sweeps (0–0xFFFF, folded at 0x8000); 0x52FBA8: the drop.
    sweep: [i32; 2],
    drop: i32,
    /// 0x52FB84: ticks at the bottom.
    wait: i32,
    /// 0x52FB74: the prize 0 lying, 1 held, 2 falling, 3 out.
    held: i32,
    /// 0x52FB08: the prize, its fall speed (0x52FB1C), and whether Buzz has come near once
    /// (0x52FB18: it's then shuffled).
    prize: [i32; 3],
    fall: i32,
    met: bool,
    /// 0x52FAE4: the button's pressed time.
    button: i32,
    /// 0x52FB64 / 0x52FB60: the claw's swing.
    swing: (i32, i32),
}

impl Claw {
    fn new(specials: &Specials) -> Option<Claw> {
        let at = specials.pos_obj(0xA)?;
        Some(Claw {
            base: [at[0] - 0x4000, at[1], at[2] - 0x4000],
            state: 0,
            sweep: [0; 2],
            drop: 0,
            wait: 0,
            held: 0,
            prize: [at[0], at[1] + 0x6000, at[2]],
            fall: 0,
            met: false,
            button: 0,
            swing: (0, 0),
        })
    }

    /// Where the claw hangs now: each sweep folded back at 0x8000.
    fn at(&self) -> [i32; 3] {
        let fold = |s: i32| if s > 0x7FFF { 0x10000 - s } else { s };
        [fold(self.sweep[0]) + self.base[0], self.drop + self.base[1], fold(self.sweep[1]) + self.base[2]]
    }
}

fn in_box(p: [i32; 3], x: (i32, i32), z: (i32, i32)) -> bool {
    p[0] > x.0 && p[0] < x.1 && p[2] > z.0 && p[2] < z.1
}

impl Level8 {
    /// 0x422D20: arc `k` runs from a point of list 14 + k to the same place in the other list.
    /// Every 8–15 ticks it jumps on 0–7 points, or to Buzz if he's within 500 and above the
    /// floor limit. The bolt shrinks towards its far end as it dies; where it lands there are
    /// five sparks and sound 7, and Buzz within 25 is hurt.
    fn arc(&mut self, k: usize, crew: Crew, cr: &mut Creatures) {
        let lists = &self.common.story.lists;
        let (Some(from), Some(to)) = (lists.get(&(14 + k as i16)).cloned(), lists.get(&(15 - k as i16)).cloned()) else { return };
        if from.is_empty() || to.is_empty() {
            return;
        }
        let r = (self.common.rand(), self.common.rand());
        let a = &mut self.arcs[k];
        a.left -= 1;
        if a.left < 1 {
            a.left = (r.0 & 7) + 8;
            a.span = a.left;
            a.index = (a.index + (r.1 & 7) as usize) % from.len();
            a.at = from[a.index].map(|v| v << 5);
            let buzz = crew.near(a.at).pos_obj();
            let d = [0, 1, 2].map(|i| (a.at[i] - buzz[i]) >> 8);
            if buzz[1] > -0x150F && d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 250_000 {
                a.at = [buzz[0], buzz[1] - 0x800, buzz[2]];
            }
        }
        let a = self.arcs[k];
        let end = to[a.index % to.len()].map(|v| v << 5);
        let delta = [0, 1, 2].map(|i| a.left * (end[i] - a.at[i]) / a.span.max(1));
        let colour = if k == 0 { [0x80, 0, 0] } else { [0, 0x40, 0x80] };
        cr.ribbons.push((a.at, [a.at[0] + delta[0], a.at[1] + delta[1], a.at[2] + delta[2]], colour, 0x40));
        if a.left == a.span {
            for _ in 0..5 {
                let life = (self.common.rand() & 0xF) * 2 + 0x18;
                self.common.spawns.push((a.at, 4, 4, 0, Some(life)));
            }
            self.common.lights.push((a.at, if k == 0 { 0xF00000 } else { 0x78F0 }, 0x10, a.at[0] as i64));
            self.common.sounds.push((7, a.at));
            for (n, p) in crew.up() {
                let buzz = p.pos_obj();
                if near(buzz, a.at, 0x19) {
                    self.common.hurt(cr, n, crate::boxes::angle12((buzz[0] - a.at[0]) as f32, (buzz[2] - a.at[2]) as f32), 2);
                }
            }
        }
    }

    /// 0x423200, room 4: specials 0x14–0x17 sway about their homes (in height for 0x14 / 0x17,
    /// sideways for 0x15 / 0x16), and one of them creaks (0x7B–0x7D) every 10–137 ticks.
    fn sway(&mut self, specials: &mut Specials) {
        for (ph, step) in self.sway.iter_mut().zip([8, 7, 6, 0xB]) {
            *ph = (*ph + step) & 0xFFF;
        }
        let homes = [0x14, 0x15, 0x16, 0x17].map(|id| specials.home_obj(id));
        for (k, (id, up)) in [(0x14, true), (0x15, false), (0x16, false), (0x17, true)].into_iter().enumerate() {
            let Some(h) = homes[k] else { continue };
            let off = sin_table(self.sway[k]) >> 6;
            let p = h.map(|v| v >> 5);
            specials.set_pos(id, if up { [p[0], p[1] + off, p[2]] } else { [p[0] + off, p[1], p[2]] });
        }
        self.creak -= 1;
        if self.creak < 1 {
            self.creak = (self.common.rand() & 0x7F) + 10;
            let sound = match self.common.rand() & 3 {
                3 => 0,
                n => n,
            };
            // 0x423200 picks by a third roll: 0x14, 0x15, 0x16, 0x17 in its own order.
            let who = [0x14, 0x15, 0x16, 0x17][(self.common.rand() & 3) as usize];
            if let Some(at) = specials.home_obj(who) {
                self.common.sounds.push(((sound + 0x7B) as u16, at));
            }
        }
    }

    /// 0x423200, room 2: after 200 ticks each point of list 16 in turn, one a tick, lobs a
    /// shot (0x60) at Buzz if he's within 0x300, timed to reach him under gravity 0x80.
    fn lobbers(&mut self, crew: Crew) {
        self.lob_wait += 1;
        if self.lob_wait <= 200 {
            return;
        }
        let Some(list) = self.common.story.lists.get(&16).cloned().filter(|l| !l.is_empty()) else { return };
        let at = list[self.lob_next.min(list.len() - 1)].map(|v| v << 5);
        self.lob_next += 1;
        if self.lob_next >= list.len() {
            self.lob_next = 0;
            self.lob_wait = 0;
        }
        let buzz = crew.near(at).pos_obj();
        let Some(d2) = near_sq(at, buzz, 0x300) else { return };
        let d = (d2 as f64).sqrt() as i32;
        let speed = (d * 2 / 3).max(1);
        let time = ((d << 12) / speed).max(1);
        let u = crate::boxes::angle12(((at[0] - buzz[0]) >> 5) as f32, ((at[2] - buzz[2]) >> 5) as f32);
        let vel = [
            sin_table(u - 0x800) * speed / 0x4000,
            time * -0x80 / 256 - (at[1] - buzz[1]) * 0x80 / time,
            sin_table(u - 0x400) * speed / 0x4000,
        ];
        self.common.particles.push(ParticleRequest { pos: at, vel, gravity: 0x80, angle: 0, spin: 0, typ: 0x60 });
        self.common.sounds.push((0xD, at));
    }

    pub fn new() -> Level8 {
        Level8 { tex_roll: 0, spin: [(0, 0); 8], t: 0, speed: 0, bob: 0, claw: None, arcs: Default::default(), sway: [0; 4], creak: 0, lob_wait: 0, lob_next: 0, taunt: 0x3C, common: Common { given: [false, false, false, true, false], ..Default::default() } }
    }

    /// See [`Claw`].
    fn claw(&mut self, world: &World, specials: &mut Specials, crew: Crew) {
        if self.claw.is_none() {
            self.claw = Claw::new(specials);
            for id in [0xB, 0xE] {
                specials.set_scale(id, [0; 3]);
            }
            // The prize can't be taken inside the machine.
            self.common.token_touch.push((3, false));
        }
        let Some(c) = self.claw.as_mut() else { return };
        let common = &mut self.common;
        common.shadows.clear();
        if crew.any(|p| world.room_at(p.pos) == Some(4)) {
            // 0x423200: the claw's shadow on the machine's floor, half size 0x100.
            let fold = |v: i32| if v > 0x7FFF { 0x10000 - v } else { v };
            crate::shadows::flat(&mut common.shadows, [fold(c.sweep[0]) + c.base[0], -0xFA00, fold(c.sweep[1]) + c.base[2]], 0x100);
            // First time near: the prize and the sweeps start somewhere random.
            if !c.met && crew.any(|p| near_xz(c.prize, p.pos_obj(), 1000)) {
                let r: [i32; 4] = std::array::from_fn(|_| common.rand());
                c.prize[0] += (0x80 - r[0]) * 0x60;
                c.prize[2] += (0x80 - r[1]) * 0x60;
                c.sweep = [r[3] << 8, r[2] << 8];
                c.met = true;
            }
            let stomped = crew.any(|p| p.on_floor && p.stomp != 0 && p.surface == Some(8));
            if stomped && c.button == 0 {
                c.button = 0x3C;
                if c.state < 3 {
                    c.state += 1;
                }
                specials.set_scale(0xD, [0; 3]);
                specials.set_scale(0xE, [0x1000; 3]);
                common.put_out.push((0, 1));
            } else if c.button != 0 {
                c.button -= 1;
                if c.button < 1 {
                    c.button = 0;
                    specials.set_scale(0xD, [0x1000; 3]);
                    specials.set_scale(0xE, [0; 3]);
                }
            }
            let claw_at = c.at();
            let mut motor = None;
            match c.state {
                1 => {
                    c.sweep[0] = (c.sweep[0] + 0x80) & 0xFFFF;
                    motor = Some(0x1800);
                }
                2 => {
                    c.sweep[1] = (c.sweep[1] + 0x80) & 0xFFFF;
                    motor = Some(0x1A00);
                }
                3 => {
                    c.drop += 0x80;
                    if c.drop > 0x4FFF {
                        c.state = 4;
                        c.wait = 0;
                        c.drop = 0x5000;
                    }
                    motor = Some(0x1600);
                }
                4 => {
                    c.wait += 1;
                    if c.wait == 0x3C {
                        specials.set_scale(0xB, [0x1000; 3]);
                        specials.set_scale(0xA, [0; 3]);
                        common.sounds.push((0x81, claw_at));
                    }
                    if c.wait > 0x77 {
                        c.state = 5;
                        let grip = specials.pos_obj(0xA).unwrap_or(claw_at);
                        c.held = near_xz(grip, c.prize, 0xF) as i32;
                    }
                }
                5 => {
                    motor = Some(0x1600);
                    c.drop -= 0x80;
                    if c.drop < 0 {
                        c.drop = 0;
                        if c.held == 1 {
                            c.state = 6;
                            for s in &mut c.sweep {
                                if *s > 0x7FFF {
                                    *s = 0x10000 - *s;
                                }
                            }
                        } else {
                            c.state = 0;
                            specials.set_scale(0xA, [0x1000; 3]);
                            specials.set_scale(0xB, [0; 3]);
                            common.sounds.push((0x81, claw_at));
                        }
                    }
                }
                6 => {
                    c.sweep[0] = (c.sweep[0] - 0x80).max(0);
                    c.sweep[1] = (c.sweep[1] + 0x80).min(0x8000);
                    if c.sweep == [0, 0x8000] {
                        specials.set_scale(0xA, [0x1000; 3]);
                        specials.set_scale(0xB, [0; 3]);
                        c.state = 7;
                        c.held = 2;
                        c.fall = 0;
                        common.sounds.push((0x81, claw_at));
                    } else {
                        motor = Some(0x1600);
                    }
                }
                _ => {}
            }
            // The motor hums, pitched by what it's doing (0x830E3C).
            if motor.is_some() {
                common.sounds.push((0x82, claw_at));
            }
            let at = c.at();
            for id in [0xA, 0xB] {
                specials.set_pos(id, at.map(|v| v >> 5));
            }
            specials.set_pos(0xC, [at[0] >> 5, (at[1] >> 5) - 0x420, at[2] >> 5]);
            specials.set_pos(0x10, [at[0] >> 5, (c.base[1] >> 5) - 0x420, at[2] >> 5]);
            match c.held {
                1 => c.prize = [at[0], at[1] + 0x1000, at[2]],
                2 => {
                    c.fall += 0x20;
                    c.prize[1] += c.fall;
                    // Out of the chute: it can be taken, and slides out.
                    if c.prize[1] > -0x6D41 {
                        common.token_touch.push((3, true));
                        c.prize[0] -= 0x100;
                        c.prize[2] += 0x100;
                    }
                    if c.prize[1] > -0x1800 {
                        c.prize[1] = -0x1800;
                        c.fall = -c.fall / 2;
                        if c.fall.abs() < 0x100 {
                            c.held = 3;
                        }
                    }
                }
                _ => {}
            }
            c.swing.0 = (c.swing.0 + 8) & 0xFFF;
            c.swing.1 = (c.swing.1 + (sin_table(c.swing.0) >> 11)) & 0xFFF;
            for id in [0xA, 0xB] {
                specials.turn_from_own(id, [0, c.swing.1, 0]);
            }
            // The prize follows until Buzz has it (then its record is gone).
            if common.tokens & 8 == 0 {
                specials.set_pos(0x35, c.prize.map(|v| v >> 5));
                common.token_moves.push((3, c.prize.map(|v| v >> 5)));
            }
        }
    }

    pub fn set_story(&mut self, exe: &Exe, lists: &[PointList]) {
        self.story.hints = (0..5).filter_map(|k| exe.at(HINTS + 4 * k, 4).ok().map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect();
        let texts = [crate::script::HAMM_THANKS, crate::script::HAMM_ASK, crate::script::ALL_TOKENS, FINDER_ASK, FINDER_THANKS, RACE_ASK, BOSS_TEXT];
        self.load_story(exe, lists, &texts, None);
    }

    fn race(&mut self, crew: Crew, cr: &mut Creatures) {
        if cr.slots.get(RACER.0).is_none_or(|c| c.id == 0) {
            return;
        }
        if touched(cr, RACER.0) && self.race == 0 {
            self.race = 1;
            self.laps = 2;
            self.talk(RACER.0, RACER.1, RACE_ASK, None, None);
            cr.slots[RACER.0].flags &= !0x80;
            self.t = 0;
            self.speed = 0;
        }
        if self.race == 1 && self.cutscene.is_none() {
            self.race = 2;
            self.t = 1;
        }
        if self.race == 2 {
            // Landing at the finish wins it; landing anywhere but there or the start loses it
            // (co-op: once nobody is still racing).
            let up = |b: [i32; 3]| b[1] < -0x1419A;
            let won = crew.index(|p| p.on_floor && up(p.pos_obj()) && in_box(p.pos_obj(), (-0x7265C, -0x600DC), (0x129C8, 0x19148)));
            if won.is_some() {
                self.race = 3;
                self.laps = 3;
                if !self.given[2] {
                    self.given[2] = true;
                    self.actor = won;
                    self.reveals.push(2);
                }
            } else if !crew.any(|p| !p.on_floor || (up(p.pos_obj()) && in_box(p.pos_obj(), (-0x924C, -0x204C), (-0x5FD94, -0x3DB94)))) {
                self.race = 4;
            }
        }
        let pts = self.story.lists.get(&TRACK).cloned().unwrap_or_default();
        if pts.len() < 2 {
            return;
        }
        if self.t != 0 {
            self.speed = (self.speed + 0x10).min(3000);
            if self.race == 2 {
                let at = cr.slots[RACER.0].pos;
                cr.owned_sounds.push((0x7E, at, RACER.0));
            }
            self.t += self.speed;
            if (self.t >> 16) > pts.len() as i32 - 2 {
                cr.slots[RACER.0].flags |= 0x80;
                self.t = pts.len() as i32 * 0x10000 - 0x10001;
                if self.race != 3 {
                    self.race = 4;
                }
            }
        }
        let (i, f) = ((self.t >> 16).max(0) as usize, self.t & 0xFFFF);
        let (a, c) = (pts[i.min(pts.len() - 1)], pts[(i + 1).min(pts.len() - 1)]);
        let p = [0, 1, 2].map(|k| ((c[k] - a[k]) * f >> 11) + a[k] * 32);
        let bobbed = [p[0], p[1] + (sin_table(self.bob) >> 2), p[2]];
        self.bob = (self.bob + 0x20) & 0xFFF;
        let r = &mut cr.slots[RACER.0];
        r.pos = bobbed;
        r.home = bobbed;
        r.target = bobbed;
        // (Out of the original's reach: here every creature stays in play at any distance.)
        if self.race == 4 && !r.in_reach {
            self.t = 0;
            self.speed = 0;
            self.race = 0;
            r.flags |= 0x80;
        }
    }

    /// The boss (0x52FAE0 = `cr.boss.state`): in room 5, Buzz standing up on the stage
    /// starts it (list 0x11); after it the fight script runs (behaviour + 0x1C, facing freed,
    /// its timer 400) and its routine fights; 120 ticks after it's beaten, token 4.
    fn boss(&mut self, world: &World, crew: Crew, cr: &mut Creatures) {
        let here = |p: &Player| world.room_at(p.pos) == Some(5);
        let near_by = cr.boss_in_reach(BOSS.0);
        let b = &mut cr.boss;
        match b.state {
            0 => {
                let lead = crew.index(|p| p.on_floor && here(p) && p.pos_obj()[1] >= -0x27A7F);
                if lead.is_some() && self.cutscene.is_none() && cr.slots.get(BOSS.0).is_some_and(|c| c.id == 0x2F) {
                    self.actor = lead;
                    b.state = 1;
                    b.last = cr.slots[BOSS.0].health;
                    self.talk(BOSS.0, BOSS.1, BOSS_TEXT, None, None);
                }
            }
            1 => {
                if self.cutscene.is_none() {
                    b.state = 2;
                    b.spin = 600;
                    let c = &mut cr.slots[BOSS.0];
                    c.set_script(0x1C / 2);
                    c.rec.face = 0;
                    c.timer = 400;
                }
            }
            2 => {
                self.boss_bar = Some(((cr.slots[BOSS.0].health - 9) * 0x36 / 0x14).max(0));
                self.boss_hud = near_by && crew.any(here);
                // 0x422660 in its room: the camera turns to it; a taunt (0xD4) every r + 0x708.
                if self.boss_hud {
                    cr.focus_all(cr.slots[BOSS.0].pos);
                    self.taunt -= 1;
                    if self.taunt < 1 {
                        self.taunt = self.common.rand() + 0x708;
                        self.voices.push(0xD4);
                    }
                }
            }
            3..0x78 => {
                b.state += 1;
                self.boss_bar = Some(0);
            }
            0x78 => {
                if !self.given[4] {
                    self.given[4] = true;
                    self.reveals.push(4);
                }
                b.state = 200;
            }
            _ => {}
        }
    }
}

impl Default for Level8 {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Level8 {
    type Target = Common;
    fn deref(&self) -> &Common {
        &self.common
    }
}

impl std::ops::DerefMut for Level8 {
    fn deref_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl Script for Level8 {
    fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, _boxes: &Boxes) {
        self.clock = self.clock.wrapping_add(1);
        let mut mates = std::mem::take(&mut self.mates);
        let mut team = Team { player, mates: &mut mates };
        self.claw(world, specials, team.crew());
        // 0x423200: the glow (texture 5).
        self.common.tex_blits.push(crate::texanim::Blit::new(5, 0, 0, 0x40, 0x40, 0, self.tex_roll / 2, 0, 0x40));
        self.tex_roll = (self.tex_roll + 1) & 0x7F;
        // The spinners: phase + k a tick, angle + sin(phase) >> 10.
        for k in 0..8 {
            let (a, ph) = &mut self.spin[k];
            *ph = (*ph + k as i32 + 2) & 0xFFF;
            *a = (*a + (sin_table(*ph) >> 10)) & 0xFFF;
            specials.turn_from_own(k as i32 + 2, [0, *a, 0]);
        }
        if team.crew().any(|p| world.room_at(p.pos) == Some(4)) {
            self.sway(specials);
        }
        if team.crew().any(|p| world.room_at(p.pos) == Some(2) && p.pos_obj()[0] < 0x1B467) {
            self.lobbers(team.crew());
        }
        team.all().for_each(|p| p.water = if in_box(p.pos_obj(), (0x3320E, 0x5960E), (0x269CA, 0x49D8A)) { (3, -0x8200) } else { (0, 0) });
        self.mates = mates;
    }

    fn step_creatures(&mut self, world: &World, _specials: &mut Specials, player: &Player, cr: &mut Creatures, coins: i32) {
        // 0x423200: while slot 2 is out, texture 0x12 scrolls.
        if cr.slots.get(2).is_some_and(|c| c.flags & 1 != 0) {
            let oy = (self.common.clock & 0x3F) as i32;
            self.common.tex_blits.push(crate::texanim::Blit::new(0x12, 0x40, 0, 0x14, 0x40, 0, oy, 0x14, 0));
        }
        self.boss_hud = false;
        let mates = std::mem::take(&mut self.mates);
        let crew = Crew { player, mates: &mates };
        if crew.any(|p| in_box(p.pos_obj(), (0x29EA3, 0x9AB23), (-0x6F3F3, -0x6273))) {
            self.arc(0, crew, cr);
            self.arc(1, crew, cr);
        }
        self.hamm(cr, HAMM.0, HAMM.1, None, 0, coins);
        self.hint_character(cr, HINT.0, HINT.1);
        if touched(cr, FINDER.0) && cr.sheep >= 0 {
            if cr.sheep == 5 {
                self.talk(FINDER.0, FINDER.1, FINDER_THANKS, Some(1), None);
                cr.sheep = -1;
            } else {
                self.talk(FINDER.0, FINDER.1, FINDER_ASK, None, None);
            }
        }
        self.race(crew, cr);
        cr.boss.hud = crew.any(|p| world.room_at(p.pos) == Some(5));
        self.boss(world, crew, cr);
        self.mates = mates;
    }
}
