//! Level 5 (start-up 0x41E390, frame script 0x41E880).
//!
//! - Eight gliding platforms (0x41E150) in pairs along level.dat lists 0, 5, 2 and 3: each
//!   heads for the point a parameter t (0x1000 a segment) gives along its list, moving at
//!   speed × 4 object units a tick, t stepping on as it gets there and wrapping to the start;
//!   a pair stops while Buzz climbs onto either (standing on one, it carries him along).
//! - Two see-saws (movers 2 / 1, specials 4 / 6, mode 2, ±0x1C0, /1); specials 5 / 7 copy them.
//! - A trampoline (mover 3).
//! - Live zip wires (list 62): a spark runs along one every 0x14 ticks; see `Level5::sparks`.
//! - Water (mode 1) with its surface at 0x70000 past z 0xF329F, else 0x10000.
//! - The clown boss (slot 3, list 0xD, in room 2; token 4) with its routine 0x41DDB0.
//! - Hamm (0x14, list 0xF), the hint character (0x22, list 0x14), the finder (0x13, list 0x10:
//!   five baby ducks, token 1) and a timed challenge (0x12, list 0xE: five bones, token 2).
//!
//! - The gate (box 2: mover 0x12, specials 2 / 3) holds the crate (box 1) where it is until
//!   Buzz pushes the gate; it then falls flat (mover 0x13 takes over), with a crash and dust.
//!
//! - The balloons (specials 0xC / 0xD and 0x12 / 0x13, strings poles 0 / 1) and the fan that
//!   blows them along once its switch (mover 4) is stomped: see `Level5::fan` and `balloon`.
//!
//! Not ported: underwater fog and sounds.

use crate::boxes::Boxes;
use crate::creatures::{Creatures, ParticleRequest};
use crate::formats::exe::Exe;
use crate::formats::leveldat::PointList;
use crate::game::{JumpPhase, Player, Sound, World};
use crate::script::{touched, Common, Crew, Script, Team, Tilt};
use crate::specials::Specials;
use glam::Vec3;

const HINTS: u32 = 0x4F2184;
const CLOWN_TEXT: u32 = 0x4F1D10;
const FINDER_ASK: u32 = 0x4F1D5C;
const FINDER_THANKS: u32 = 0x4F1DEC;
const CHALLENGE_ASK: u32 = 0x4F1E3C;
const CHALLENGE_HURRY: u32 = 0x4F1EB0;
const CHALLENGE_DONE: u32 = 0x4F1ED4;

const CLOWN: (usize, i16) = (3, 0xD);
const HAMM: (usize, i16) = (0x14, 0xF);
const HINT: (usize, i16) = (0x22, 0x14);
const FINDER: (usize, i16) = (0x13, 0x10);
const CHALLENGE: (usize, i16) = (0x12, 0xE);

/// The gliding platforms: mover, list, specials, speed, starting t; pairs stop together.
const GLIDES: [(i32, i16, i32, i32, i32, i32); 8] = [
    (8, 0, 0x1D, 0x21, 0x60, 0),
    (5, 0, 0x1E, 0x22, 0x60, 0x3C000),
    (6, 5, 0x1F, 0x23, 0x60, 0),
    (7, 5, 0x20, 0x24, 0x60, 0x3C000),
    (9, 2, 0x15, 0, 0xC0, 0),
    (10, 2, 0x16, 0, 0xC0, 0x3C000),
    (11, 3, 0x17, 0, 0xC0, 0),
    (12, 3, 0x18, 0, 0xC0, 0x3C000),
];

/// Where a balloon grows (object units), and how far along (x) it bursts.
const BALLOON: [i32; 3] = [-0xE4433, -0xC5A4, -0xAB32D];
const BURST: i32 = -0x108D51;

/// A balloon (0x52F910 / 0x52F920): where it is and its speed, object units, and its age: 0
/// not there, below 0x1000 growing, −1 burst.
#[derive(Clone, Copy)]
struct Balloon {
    pos: [i32; 3],
    vel: [i32; 2],
    age: i32,
}

impl Balloon {
    fn new(age: i32) -> Balloon {
        Balloon { pos: BALLOON, vel: [0; 2], age }
    }
}

/// The fan: whether it's on (0x52F938 bit 0) and turning back (bit 1), the blades' speed
/// (0x52F8D0) and angle (0x52F904), the head's angle (0x52F8D4) and speed (0x52F90C), and the
/// clock it blows balloons by (0x52F8F8).
#[derive(Default)]
struct Fan {
    on: bool,
    back: bool,
    spin: i32,
    blades: i32,
    head: i32,
    swing: i32,
    clock: i32,
}

pub struct Level5 {
    fan: Fan,
    balloons: [Balloon; 2],
    glide: [i32; 8],
    placed: bool,
    saws: [Tilt; 2],
    /// The zip wires (`level.dat` list 62, object units), the one the next spark runs along
    /// (0x52F980) and the countdown to it (0x52F930).
    wires: Vec<[[i32; 3]; 2]>,
    wire: usize,
    spark_in: i32,
    /// The gate's fall (0x52F8EC: 0 standing, then its angle to 0x400) and speed (0x52F950).
    gate: i32,
    gate_speed: i32,
    common: Common,
}

/// 0x41E020: the point `t` (0x1000 a segment) along a list, level units.
fn along(list: &[[i32; 3]], t: i32) -> [i32; 3] {
    let i = (t >> 12).max(0) as usize;
    let f = t & 0xFFF;
    let a = list.get(i).copied().unwrap_or_default();
    let b = list.get(i + 1).copied().unwrap_or(a);
    [0, 1, 2].map(|k| ((b[k] - a[k]) * f >> 12) + a[k])
}

impl Level5 {
    pub fn new(specials: &mut Specials, world: &World) -> Level5 {
        world.set_mover(0x13, false);
        for id in [0xC, 0xD, 0x12, 0x13] {
            specials.set_scale(id, [0; 3]);
        }
        Level5 {
            fan: Fan::default(),
            // 0x41E390: one is on its way from the start.
            balloons: [Balloon::new(1), Balloon::new(0)],
            glide: GLIDES.map(|g| g.5),
            placed: false,
            saws: Default::default(),
            wires: Vec::new(),
            wire: 0,
            spark_in: 0,
            gate: 0,
            gate_speed: 0,
            // 0x41E300: the challenge's five things are hidden until it starts.
            // 0x41E880 calls 0x44ED90(0x100, 0x1000, 0x34) every tick: rain.
            common: Common {
                given: [false, false, false, true, false],
                show_collectables: Some(false),
                rain: Some(0x34),
                ..Default::default()
            },
        }
    }

    pub fn set_story(&mut self, exe: &Exe, lists: &[PointList]) {
        self.story.hints = (0..5).filter_map(|k| exe.at(HINTS + 4 * k, 4).ok().map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect();
        let texts = [crate::script::HAMM_THANKS, crate::script::HAMM_ASK, crate::script::ALL_TOKENS, CLOWN_TEXT, FINDER_ASK, FINDER_THANKS, CHALLENGE_ASK, CHALLENGE_HURRY, CHALLENGE_DONE];
        self.load_story(exe, lists, &texts, None);
        self.wires = crate::formats::leveldat::segments(lists, crate::formats::leveldat::ZIP_LINES);
    }

    /// 0x41E880: the gate. Standing, it keeps the crate (box 1, 0x53C6C0) at the start of its
    /// path; once pushed (box 2's progress, 0x53C6E8) it can't be pushed again, its collision
    /// changes to the fallen one's and it tips over, gathering speed, to a quarter turn. Landing:
    /// 20 dust particles (type 0xD, mode 0xE), sounds 0x34 and 0x3A, specials 0x29 / 0x2A gone.
    fn gate(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes) {
        if self.gate == 0 {
            if boxes.progress(2) != 0 {
                self.gate = 1;
                world.set_mover(0x12, false);
                world.set_mover(0x13, true);
                player.vel[0] = 0;
                player.vel[2] = 0;
                boxes.release(player);
            }
            boxes.reset_progress(1);
            return;
        }
        if boxes.pushing_index() == 3 {
            boxes.release(player);
        }
        if self.gate >= 0x400 {
            return;
        }
        self.gate += self.gate_speed;
        if self.gate > 0x3FF {
            self.gate = 0x400;
            let at = [0x52334, -0xC56, 0x5A016];
            for k in 0..20u32 {
                // +0x2A (the frame period) is ((random & 3) + 3) × 2 and the life five times it.
                let period = (((self.clock.wrapping_mul(31).wrapping_add(k * 7)) & 3) as i32 + 3) * 2;
                self.spawns.push((at, 0xD, 0xE, 0, Some(period * 5)));
            }
            self.sounds.push((0x34, at));
            self.sounds.push((0x3A, at));
            specials.set_scale(0x29, [0; 3]);
            specials.set_scale(0x2A, [0; 3]);
        }
        specials.turn_from_own(2, [0, 0, self.gate]);
        specials.turn_from_own(3, [0, 0, self.gate]);
        self.gate_speed += 1;
    }

    /// 0x41E880: the fan. Its switch (mover 4) goes down 0xE10 when stomped, for good. The
    /// blades speed up to 0x80 a tick and the head swings to and fro; a balloon grows on
    /// either half of a 0x200-tick clock, if that one isn't out.
    fn fan(&mut self, world: &World, specials: &mut Specials, player: &mut Player) {
        if !self.fan.on {
            let down = player.on_floor && player.stomp != 0 && player.floor_mover.is_some_and(|(m, n)| m == 4 && n.y < -0.75);
            if !down {
                return;
            }
            self.fan.on = true;
            world.move_mover(4, Vec3::Y * (0xE10 as f32 / 32.0));
            for id in [0x10, 0x11] {
                specials.set_scale(id, [0x1000, 0x960, 0x1000]);
            }
            self.put_out.push((0, 1));
        }
        let f = &mut self.fan;
        f.spin = (f.spin + 1).min(0x80);
        f.blades = f.blades.wrapping_add(f.spin);
        // The head speeds up to 0x20 / 8 a tick, and slows down to turn past either end.
        let to_go = if f.back { f.head > 0x180 } else { f.head < 0x200 };
        f.swing = if to_go { (f.swing + 1).min(0x20) } else { f.swing - 1 };
        let way = if f.back { -1 } else { 1 };
        if f.swing < 0 {
            f.swing = 0;
            f.back = !f.back;
        }
        f.head += way * (f.swing / 8);
        for id in [0xA, 0xB] {
            specials.turn_from_own(id, [0, -f.head, 0]);
        }
        specials.turn_from_own(0x14, [0, -f.head, f.blades.wrapping_mul(-2)]);
        f.clock = (f.clock + 1) & 0x1FF;
        let due = match f.clock {
            0x21..0x28 => Some(0),
            0x121..0x128 => Some(1),
            _ => None,
        };
        if let Some(at) = specials.pos_obj(0xA) {
            self.sounds.push((0xA3, at));
        }
        if let Some(k) = due
            && self.balloons[k].age == 0
        {
            self.balloons[k].age = 1;
            let at = self.balloons[k].pos;
            self.sounds.push((0xA0, at));
        }
    }

    /// 0x41E880: balloon `k`. It grows, rises to bob about y −0x1D714, and with the fan on is
    /// blown along −x until it bursts, dropping Buzz if he's on its string. He can catch the
    /// string once it's up, if he has stood on something since he last did.
    fn balloon(&mut self, specials: &mut Specials, team: &mut Team, k: usize) {
        let blown = self.fan.on;
        let b = &mut self.balloons[k];
        let ids = [[0xC, 0xD], [0x12, 0x13]][k];
        // (Co-op: each has their own strings to catch, on the one balloon.)
        team.all().filter(|p| p.coyote != 0).for_each(|p| p.set_pole_kind(k, 0));
        if b.age == 0 {
            team.all().for_each(|p| p.set_pole_kind(k, 3));
            return;
        }
        if b.age < 0 {
            *b = Balloon::new(0);
            for id in ids {
                specials.set_scale(id, [0; 3]);
            }
            team.all().for_each(|p| {
                p.set_pole_kind(k, 3);
                p.drop_pole(k);
            });
            return;
        }
        let wide = 0x1000 + crate::script::sin_table(b.age * 3) / 0x100;
        b.age += 0x20;
        let tall = b.age.min(0x1000);
        let mut size = [tall * wide / 0x1000, tall, tall * wide / 0x1000];
        if b.age < 0x1000 || b.pos[1] > -0xECB4 {
            team.all().for_each(|p| p.set_pole_kind(k, 3));
        }
        if b.age >= 0x1000 {
            b.vel[1] = if b.pos[1] > -0x1D714 { (b.vel[1] - 0x10).max(-0x200) } else { (b.vel[1] + 0x10).min(0x200) };
            if blown && (b.pos[1] + 0x1CCF0).abs() < 0x4E20 {
                b.vel[0] = (b.vel[0] - 0x10).max(-0x2BC);
            }
            b.pos[0] += b.vel[0];
            b.pos[1] += b.vel[1];
        }
        let (at, turn) = (b.pos, crate::script::sin_table(b.age) / 0x80);
        if at[0] < BURST {
            size = [0x157C; 3];
            b.age = -1;
        }
        for id in ids {
            specials.set_scale(id, size);
            specials.turn_from_own(id, [0, turn, 0]);
            specials.set_pos(id, at.map(|v| v >> 5));
        }
        if b.age < 0 {
            self.sounds.push((0xB, at));
        }
        for player in team.all() {
            if player.climb > 0 && player.pole_held() == Some(k) {
                player.set_pole_kind(k, 3);
            }
            if let Some(p) = player.pole(k) {
                player.carry_pole(k, [at[0], at[1] + p.length, at[2]]);
            }
        }
    }

    /// 0x41E880: the zip wires are live. Every 0x14 ticks a spark (particle 0x4C, life 0x80,
    /// sound 0xA4) sets off along the next wire, crossing it in 128 ticks; touching one hurts
    /// unless Buzz is spinning (as any sprite-5 particle), so a ride has to go between them.
    fn sparks(&mut self) {
        if self.wires.is_empty() {
            return;
        }
        self.spark_in -= 1;
        if self.spark_in >= 0 {
            return;
        }
        self.wire = (self.wire + 1) % self.wires.len();
        let [a, b] = self.wires[self.wire];
        let vel = [0, 1, 2].map(|k| (b[k] - a[k]) >> 6);
        self.lasting.push((
            ParticleRequest {
                pos: a,
                vel,
                gravity: 0,
                angle: 0,
                spin: 0,
                typ: 0x4C,
            },
            0x80,
        ));
        self.sounds.push((0xA4, a));
        self.spark_in = 0x14;
    }

    /// 0x41E150 for platform `k`.
    fn glide(&mut self, world: &World, specials: &mut Specials, k: usize) {
        let (m, list, s1, s2, speed, _) = GLIDES[k];
        let Some(pts) = self.story.lists.get(&list).cloned() else { return };
        let Some(at) = world.mover_pos(m) else { return };
        let t = &mut self.glide[k];
        let cur = if *t > (pts.len() as i32 - 2) * 0x1000 {
            *t = 0;
            let p = Vec3::from(along(&pts, 0).map(|v| v as f32));
            world.move_mover(m, p - at);
            p
        } else {
            let p = along(&pts, *t);
            let d = Vec3::new(p[0] as f32 - at.x, p[1] as f32 - at.y, p[2] as f32 - at.z);
            if d.x * 32.0 < 4096.0 {
                *t += 0x1000;
            }
            // Speed × 4 object units a tick along the way.
            world.move_mover(m, d.normalize_or_zero() * (speed * 4) as f32 / 32.0);
            at
        };
        let c = [cur.x as i32, cur.y as i32, cur.z as i32];
        if s2 != 0 {
            specials.set_pos(s2, c);
        }
        specials.set_pos(s1, c);
    }

    /// The clown (0x52F8E8 = `cr.boss.state`): in room 2, Buzz on the ground starts it (list
    /// 0xD); after it the clown's fight script runs (behaviour + 0x1C, facing freed); its bar
    /// shows in room 2; once it's gone, token 4.
    fn clown(&mut self, world: &World, crew: Crew, cr: &mut Creatures) {
        let here = |p: &Player| world.room_at(p.pos) == Some(2);
        let alive = cr.slots.get(CLOWN.0).is_some_and(|c| c.id != 0 && c.health > 0);
        let near_by = cr.boss_in_reach(CLOWN.0);
        let b = &mut cr.boss;
        match b.state {
            0 => {
                let lead = crew.index(|p| p.on_floor && here(p));
                if lead.is_some() && self.cutscene.is_none() && alive {
                    self.actor = lead;
                    b.state = 1;
                    b.last = cr.slots[CLOWN.0].health;
                    self.talk(CLOWN.0, CLOWN.1, CLOWN_TEXT, None, None);
                }
            }
            1 => {
                if self.cutscene.is_none() {
                    b.state = 2;
                    let c = &mut cr.slots[CLOWN.0];
                    c.set_script(0x1C / 2);
                    c.rec.face = 0;
                }
            }
            2 => {
                if !alive {
                    b.state = 3;
                    self.boss_bar = Some(0);
                } else {
                    self.boss_bar = Some(cr.slots[CLOWN.0].health * 0x36 / 0x14);
                    self.boss_hud = near_by && crew.any(here);
                }
            }
            3..0x78 => b.state += 1,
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

    /// The timed challenge (as level 4's: clock from 0x82).
    fn challenge(&mut self, cr: &mut Creatures) {
        if touched(cr, CHALLENGE.0) {
            if self.race == 0 {
                self.voices.push(0xB6);
                self.talk(CHALLENGE.0, CHALLENGE.1, CHALLENGE_ASK, None, None);
                self.race = 1;
                self.collect_reset = true;
                self.show_collectables = Some(true);
            } else if self.collected < 5 {
                self.talk(CHALLENGE.0, CHALLENGE.1, CHALLENGE_HURRY, None, None);
            } else if self.race != 3 {
                self.voices.push(0xB7);
                self.talk(CHALLENGE.0, CHALLENGE.1, CHALLENGE_DONE, Some(2), None);
                self.race = 3;
            }
        }
        if self.race == 1 && self.cutscene.is_none() {
            self.race = 2;
            self.laps = 0x82;
        }
        if self.race == 2 {
            if self.every(64) {
                self.laps -= 1;
            }
            if self.laps < 100 {
                self.laps = 100;
                self.race = 0;
                self.show_collectables = Some(false);
            }
        }
    }
}

impl std::ops::Deref for Level5 {
    type Target = Common;
    fn deref(&self) -> &Common {
        &self.common
    }
}

impl std::ops::DerefMut for Level5 {
    fn deref_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl Script for Level5 {
    fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes) {
        self.clock = self.clock.wrapping_add(1);
        let mut mates = std::mem::take(&mut self.mates);
        let mut team = Team { player, mates: &mut mates };
        self.gate(world, specials, team.nth(boxes.pusher()), boxes);
        let player = &mut *team.player;
        self.common.rain_splash(world, false, (player.water.0 == 1).then_some(player.water.1));
        // 0x41E880: the river (texture 5).
        let oy = (self.common.clock & 0x3F) as i32;
        self.common.tex_blits.push(crate::texanim::Blit::new(5, 0xC0, 0x80, 0x40, 0x40, 0, oy, 0, 0x40));
        if !std::mem::replace(&mut self.placed, true) {
            for (k, g) in GLIDES.iter().enumerate() {
                if let (Some(pts), Some(at)) = (self.story.lists.get(&g.1), world.mover_pos(g.0)) {
                    world.move_mover(g.0, Vec3::from(along(pts, g.5).map(|v| v as f32)) - at);
                }
                let _ = k;
            }
            world.clear_motion();
        }
        // Only climbing onto one holds its pair still (0x559E80), as on level 4.
        for pair in [[0, 1], [2, 3], [4, 5], [6, 7]] {
            if pair.iter().any(|&k| team.crew().any(|p| p.mantle_mover == Some(GLIDES[k].0))) {
                continue;
            }
            for k in pair {
                self.glide(world, specials, k);
            }
        }
        self.saws[0].step(world, specials, team.player, team.mates, 2, 4, 0, 2, -0x1C0, 0x1C0, 1);
        self.saws[1].step(world, specials, team.player, team.mates, 1, 6, 0, 2, -0x1C0, 0x1C0, 1);
        if let Some(a) = specials.angles(4) {
            specials.turn_from_own(5, a);
        }
        if let Some(a) = specials.angles(6) {
            specials.turn_from_own(7, a);
        }
        self.fan(world, specials, team.who(|p| p.on_floor && p.stomp != 0 && p.floor_mover.is_some_and(|(m, n)| m == 4 && n.y < -0.75)));
        for k in 0..2 {
            self.balloon(specials, &mut team, k);
        }
        // The trampoline (mover 3), as level 1's.
        for (_, player) in team.up() {
            if !(player.on_floor && player.floor_mover.is_some_and(|(m, n)| m == 3 && n.y < -0.75)) {
                continue;
            }
            self.put_out.push((1, 1));
            let vy = if player.stomp != 0 {
                player.stomp = 0;
                -0xC00
            } else {
                -0x980
            };
            player.start_jump(vy, JumpPhase::Released);
            player.sounds.push(Sound { id: 0x1C, voice: false });
        }
        team.all().for_each(|p| p.water = (1, if p.pos_obj()[2] > 0xF329F { 0x70000 } else { 0x10000 }));
        self.mates = mates;
    }

    fn step_creatures(
        &mut self,
        world: &World,
        _specials: &mut Specials,
        player: &Player,
        cr: &mut Creatures,
        coins: i32,
    ) {
        self.sparks();
        self.boss_hud = false;
        let mates = std::mem::take(&mut self.mates);
        self.clown(world, Crew { player, mates: &mates }, cr);
        self.mates = mates;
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
        let open = self.race == 0;
        self.call(cr, CHALLENGE.0, 0xB5, open);
        self.challenge(cr);
    }
}
