//! Particles: sparks, smoke, rings, sparkles and the like (64 slots of 0x3C bytes at
//! 0x529E58), as the original spawns (0x40FDF0 / 0x40FAE0), moves (0x410F40), ends (0x410B80)
//! and draws them (0x445980).
//!
//! - A type (table 0x4EC160, 16 bytes) gives the sprite, frame period and count, life, size,
//!   flags, behaviour kind, the action on death and the colour; a spawn mode (0x4EC948, 0x18
//!   bytes) gives the starting velocity, each component either fixed or random in a range,
//!   gravity, angle and spin.
//! - Each tick: life −1, gravity, motion, frame steps, spin; flag 1 ends it on reaching the
//!   floor; then its kind's own step (grow, shrink, follow Buzz, bounce, leave a trail…) and a
//!   colour fade picked by the kind.
//! - Flags (+0x32): 1 dies on the floor, 0x10 lies flat (drawn horizontally), 0x60 blend
//!   (0 half-transparent, 0x20 additive, 0x40 subtractive, 0x60 opaque).
//!
//! Kinds that steer at creatures or run creature-specific code (homing shots 0x1D/0x26,
//! 0x34) aren't ported yet; they move as plain particles. Zurg shots 0x2F/0x30
//! include arena bounce/trails and Buzz-targeted homing.
//!
//! Units as the game: object units, 12-bit angles, ticks. Sizes are half extents in level
//! units.

use crate::formats::exe::Exe;
use crate::game::World;
use crate::pickups::SpriteDef;
use crate::scene::{self, Batch, Blend, GpuVertex};
use glam::Vec3;

const SLOTS: usize = 64;
const TYPES: u32 = 0x4EC160;
const TYPE_COUNT: usize = 126;
const MODES: u32 = 0x4EC948;
/// 0x4EC948 holds 29 spawn modes (0..0x1C); text follows them.
const MODE_COUNT: usize = 0x1D;

/// A particle type (0x4EC160).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Type {
    pub sprite: u8,
    /// Ticks per frame (negative: random, and the life covers the frames).
    pub period: i8,
    pub life: i16,
    pub frames: u8,
    pub death: u8,
    pub size: [i16; 2],
    pub flags: u16,
    pub kind: u8,
    pub rgb: [u8; 3],
}

/// A spawn mode (0x4EC948): per component of (vx, vy, vz, gravity) a randomisation nibble and
/// a value; the angle and spin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mode {
    pub random: u32,
    pub values: [i32; 4],
    pub angle: i16,
    pub spin: i16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Particle {
    pub pos: [i32; 3],
    pub vel: [i32; 3],
    pub gravity: i32,
    /// Homing pitch (+0x20); gravity holds yaw and vel[1] holds target -1 for Buzz.
    homing_pitch: i32,
    /// +0x1C: the floor under it, when known.
    pub floor: Option<i32>,
    /// +0x24 ticks to live (0 = free); +0x26 / +0x28 size.
    pub life: i32,
    pub size: [i32; 2],
    /// +0x2A frame period, +0x2B countdown, +0x30 frame count, +0x31 frame.
    period: i32,
    countdown: i32,
    frames: u8,
    pub frame: u8,
    pub sprite: u8,
    pub typ: u8,
    death: u8,
    kind: u8,
    pub flags: u16,
    /// +0x34 angle (12-bit), +0x36 spin per tick.
    pub angle: i32,
    pub spin: i32,
    pub rgb: [u8; 3],
    ended: bool,
    /// +0x10 when it homes on a creature (flag 8): that slot.
    pub target: Option<usize>,
}

/// Something particles did that the game around them handles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A sound at a position (object units).
    Sound(u16, [i32; 3]),
    /// A coin particle was picked up here (0x4100F0: the coin count, jingle −1).
    Coin([i32; 3]),
    /// Something hurtful touched player `who` (0: player 1), coming from `at`: HurtBuzz(angle, 3).
    Hurt { who: usize, at: [i32; 3] },
    /// A disc hit creature slot `slot` coming at `angle`: HitCreature(c, angle, 4) (0x408A60).
    HitCreature { slot: usize, angle: i32 },
    /// A flash on Buzz (0x49EE50).
    Light(crate::lights::Flash),
}

/// A creature a homing particle can steer at (0x410F40 with a creature at +0x10): where it
/// aims (position plus its animation's ellipsoid offset, unturned), whether it's still in play
/// (health, not dying) and whether hits bounce off it (record state 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub centre: [i32; 3],
    pub alive: bool,
    pub immune: bool,
}

#[derive(Debug, Clone)]
pub struct Particles {
    pub slots: Vec<Particle>,
    types: Vec<Type>,
    modes: Vec<Mode>,
    /// Round-robin slot (0x52AD90).
    next: usize,
    random: Vec<u8>,
    rpos: usize,
    /// Where the camera is (0x52ADC0): far particles aren't made and die.
    pub camera: [i32; 3],
    /// Co-op: the other players' cameras, and where those of them who are up stand. A particle
    /// near any camera lives on, and homing ones steer at the nearest player. Empty in
    /// single-player.
    pub other_cameras: Vec<[i32; 3]>,
    pub others: Vec<[i32; 3]>,
    /// Co-op: player 1 is down, so nothing homes on him.
    pub first_down: bool,
    /// Co-op: each other player's position, facing and velocity, for what rides on them (a
    /// rocket boot's flame with `target` set to their number).
    pub mates: Vec<([i32; 3], i32, [i32; 3])>,
    /// Buzz's velocity (0x52F368 / 0x52F370), for the rocket flames' exhaust.
    pub buzz_vel: [i32; 3],
    /// The creatures homing particles can steer at, by slot (set by the caller each tick).
    pub aims: Vec<Option<Aim>>,
    /// Ticks run (for the every-n-ticks effects).
    ticks: u32,
    /// The level (0x88278C), for the splat's sound.
    pub level: usize,
    pub events: Vec<Event>,
}

/// Velocity randomisation (0x40FDF0) by nibble.
fn randomise(kind: u32, v: i32, r: u8) -> i32 {
    let r = r as i32;
    match kind {
        1 => ((r & v) - (v >> 1)) * 8,
        2 => (r & v) << 3,
        3 => (r & v) * -8,
        4 => ((r & v) + ((v >> 4) & 0xFF0)) * 8,
        5 => ((r & v) - ((v >> 4) & 0xFF0)) * 8,
        6 => ((r & v) - (v >> 1)) * 16,
        _ => v,
    }
}

fn sin14(a: i32) -> i32 {
    ((a & 0xFFF) as f64 / 4096.0 * std::f64::consts::TAU).sin().mul_add(16384.0, 0.0).round() as i32
}

impl Particles {
    /// 0x410F40: the kinds that glow queue a lens flare (0x44F200, base size 0x30).
    pub fn flares(&self, out: &mut Vec<crate::flares::Flare>) {
        for p in self.slots.iter().filter(|p| p.life > 0) {
            let [r, g, b] = p.rgb.map(i32::from);
            let rgb = match p.kind {
                7 | 0xE | 0x27 => [r, g, b],
                0x1A => [g, g, b],
                0x1B => [b, b >> 1, 0],
                _ => continue,
            };
            out.push(crate::flares::Flare { pos: p.pos, rgb, size: 0x30 });
        }
    }

    /// 0x410F40's shadows, flat: those that land on a floor (flag 1, on the height they were
    /// given), and kinds 1 (under itself), 0x17 and 0x19 (on their floors).
    pub fn shadows(&self, out: &mut Vec<crate::shadows::Shadow>) {
        for p in self.slots.iter().filter(|p| p.life > 0) {
            if p.flags & 1 != 0
                && let Some(f) = p.floor
            {
                crate::shadows::flat(out, [p.pos[0], f, p.pos[2]], p.size[0]);
            }
            match (p.kind, p.floor) {
                (1, _) => crate::shadows::flat(out, [p.pos[0], p.pos[1] + p.size[1] * 0x20, p.pos[2]], p.size[0]),
                (0x17 | 0x19, Some(f)) => crate::shadows::flat(out, [p.pos[0], f, p.pos[2]], p.size[0]),
                // Zurg's lobbed shots over his arena (0x42B090).
                (0x2F, _) if (-0x256D6..0xE0AA).contains(&p.pos[0]) && (-0x1B3E9..0x1B297).contains(&p.pos[2]) && p.pos[1] < -0x12BD2 => {
                    crate::shadows::flat(out, [p.pos[0], -0x12BD3, p.pos[2]], p.size[0])
                }
                _ => {}
            }
        }
    }

    /// 0x40FAC0: every particle gone.
    pub fn clear(&mut self) {
        self.slots.fill(Particle::default());
        self.next = 0;
    }

    pub fn new(exe: Option<&Exe>, random: Vec<u8>) -> Particles {
        let types = (0..TYPE_COUNT as u32)
            .map(|t| {
                let Some(d) = exe.and_then(|e| e.at(TYPES + 16 * t, 16).ok()) else { return Type::default() };
                let s = |k: usize| i16::from_le_bytes([d[k], d[k + 1]]);
                Type {
                    sprite: d[0],
                    period: d[1] as i8,
                    life: s(2),
                    frames: d[4],
                    death: d[5],
                    size: [s(6), s(8)],
                    flags: s(10) as u16,
                    kind: d[12],
                    rgb: [d[13], d[14], d[15]],
                }
            })
            .collect();
        let modes = (0..MODE_COUNT as u32)
            .map(|m| {
                let Some(d) = exe.and_then(|e| e.at(MODES + 0x18 * m, 0x18).ok()) else { return Mode::default() };
                let i = |k: usize| i32::from_le_bytes(d[k..k + 4].try_into().unwrap());
                Mode { random: i(0) as u32, values: [i(4), i(8), i(12), i(16)], angle: i16::from_le_bytes([d[20], d[21]]), spin: i16::from_le_bytes([d[22], d[23]]) }
            })
            .collect();
        Particles {
            slots: vec![Particle::default(); SLOTS],
            types,
            modes,
            next: 0,
            random,
            rpos: 0,
            camera: [0; 3],
            other_cameras: Vec::new(),
            others: Vec::new(),
            first_down: false,
            mates: Vec::new(),
            buzz_vel: [0; 3],
            aims: Vec::new(),
            ticks: 0,
            level: 0,
            events: Vec::new(),
        }
    }

    /// The next byte of the game's random table (0x52ADAC).
    pub fn rand(&mut self) -> u8 {
        if self.random.is_empty() {
            return 0x80;
        }
        let b = self.random[self.rpos % self.random.len()];
        self.rpos = (self.rpos + 1) % 0x5DC.min(self.random.len());
        b
    }

    /// 0x40FDF0: a particle of `typ` with the velocity of spawn `mode`. The slot, if made.
    pub fn spawn(&mut self, pos: [i32; 3], typ: u8, mode: usize) -> Option<usize> {
        let m = self.modes.get(mode).copied().unwrap_or_default();
        let mut v = m.values;
        for (k, shift) in [12, 8, 4, 0].into_iter().enumerate() {
            let n = (m.random >> shift) & 0xF;
            if (1..=6).contains(&n) {
                let r = self.rand();
                v[k] = randomise(n, v[k], r);
            }
        }
        self.create(pos, [v[0], v[1], v[2]], v[3], m.angle as i32, m.spin as i32, typ)
    }

    /// 0x40FAE0: a particle with explicit velocity, gravity, angle and spin.
    pub fn create(&mut self, pos: [i32; 3], vel: [i32; 3], gravity: i32, angle: i32, spin: i32, typ: u8) -> Option<usize> {
        let far: i64 = if matches!(typ, 0x37 | 0x43 | 0x50) { 0x19_0000 } else { 640_000 };
        if self.far(pos, far - 1) {
            return None;
        }
        // The next slot round, else the one with the least life left.
        let mut k = (self.next + 1) % SLOTS;
        let mut best = (i32::MAX, k);
        for _ in 0..SLOTS {
            let p = &self.slots[k];
            if p.life == 0 || p.flags & 0x80 == 0 {
                best = (0, k);
                break;
            }
            if p.life < best.0 {
                best = (p.life, k);
            }
            k = (k + 1) % SLOTS;
        }
        let slot = best.1;
        self.next = slot;
        let t = self.types.get(typ as usize).copied().unwrap_or_default();
        let mut p = Particle {
            pos,
            vel: vel.map(|v| v / 2),
            gravity: gravity / 4,
            floor: None,
            life: t.life as i32 * 2,
            size: [t.size[0] as i32, t.size[1] as i32],
            frames: t.frames,
            frame: 0,
            sprite: t.sprite,
            typ,
            death: t.death,
            kind: t.kind,
            flags: t.flags | 0x200,
            angle: angle & 0xFFF,
            spin: spin / 2,
            rgb: t.rgb,
            // 0x42F310 sets +0x20 to -1 (flat) on the blacksmith's 0x66 shockwave, the only
            // spawner of it; the other homing shots steer their pitch from 0.
            homing_pitch: match typ {
                0x66 => -1,
                // 0x422660 sets +0x20 = 0x400 on the level-8 boss's missile, the only spawner.
                0x72 => 0x400,
                _ => 0,
            },
            ..Default::default()
        };
        if t.period < 0 {
            let r = self.rand() as i32;
            p.period = ((t.period as i32 * 0x7F + (r & 3)) * 2) as i8 as i32;
            p.life = p.frames as i32 * (p.period & 0xFF) * 2;
        } else {
            p.period = t.period as i32 * 2;
        }
        p.countdown = p.period;
        self.slots[slot] = p;
        Some(slot)
    }

    /// Whether `pos` is further than `limit` (squared, in 256ths) from every player's camera.
    fn far(&self, pos: [i32; 3], limit: i64) -> bool {
        std::iter::once(&self.camera).chain(&self.other_cameras).all(|c| {
            let d = [0, 1, 2].map(|k| ((c[k] - pos[k]) >> 8) as i64);
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > limit
        })
    }

    /// 0x410F40 for one tick. `buzz` is Buzz's feet and facing (kinds that follow him).
    pub fn tick(&mut self, world: &World, buzz: ([i32; 3], i32)) {
        self.ticks = self.ticks.wrapping_add(1);
        for i in 0..SLOTS {
            if self.slots[i].life < 1 {
                continue;
            }
            let mut p = self.slots[i];
            p.life = (p.life - 1).max(0);
            // Flag 8 (any kind, 0x410F40 +0x32 & 8) repurposes vertical velocity as a
            // target and gravity as yaw; vel[1] == -1 (spawned as -2, halved) is Buzz. The
            // other target, a creature pointer, isn't ported: those move as plain particles.
            if p.flags & 8 != 0 && (p.vel[1] == -1 || p.target.is_some()) {
                // Turn rates: yaw turns by 1/local_8 of the error, pitch by 1/0x14. Particles
                // whose frame period byte is 0xC4 close in faster as they age; speed
                // divisor local_c is 8 for those, else 0x10. At a creature: its ellipsoid's
                // centre, turning by 1/((life & 15) + 2) (× 3 from 0x20 on), speed / 6; a
                // creature gone or dying ends it.
                let aim = p.target.map(|t| self.aims.get(t).copied().flatten());
                let (rate, speed_div) = if let Some(a) = aim {
                    if a.is_none_or(|a| !a.alive) {
                        p.life = p.life.min(1);
                    }
                    let l = p.life & 0xF;
                    (if p.life < 0x20 { l + 2 } else { l * 3 + 2 }, 6)
                } else if p.period & 0xFF == 0xC4 {
                    let l = p.life >> 4;
                    (l * l + 4, 8)
                } else {
                    (8, 0x10)
                };
                if p.life > 0 {
                    let goal = match aim {
                        Some(Some(a)) => a.centre,
                        Some(None) => p.pos,
                        None => {
                            let at = crate::creatures::nearest_up(buzz.0, self.first_down, &self.others, p.pos);
                            [at[0], at[1] - 0x2000, at[2]]
                        }
                    };
                    let dx = goal[0] - p.pos[0];
                    let dy = goal[1] - p.pos[1];
                    let dz = goal[2] - p.pos[2];
                    let yaw = crate::boxes::angle12((dx >> 5) as f32, (dz >> 5) as f32);
                    let turn = |to: i32, from: i32| ((to - from + 0x800) & 0xfff) - 0x800;
                    p.gravity = (p.gravity + turn(yaw, p.gravity) / rate) & 0xfff;
                    // Pitch -1 means flat: it never steers.
                    if p.homing_pitch != -1 {
                        let horizontal = ((dx as f64).hypot(dz as f64)) as f32;
                        let pitch = crate::boxes::angle12(-dy as f32, horizontal);
                        p.homing_pitch = (p.homing_pitch + turn(pitch, p.homing_pitch) / 20) & 0xfff;
                    }
                }
                let (vertical, horizontal_speed) = if p.homing_pitch == -1 {
                    (0, 0x4000)
                } else {
                    (sin14(p.homing_pitch), sin14(p.homing_pitch + 0x400))
                };
                p.vel[0] = ((sin14(p.gravity) * horizontal_speed) >> 14) / speed_div;
                p.vel[2] = ((sin14(p.gravity + 0x400) * horizontal_speed) >> 14) / speed_div;
                p.pos[1] -= vertical / speed_div;
            } else {
                p.pos[1] += p.vel[1];
                p.vel[1] += p.gravity;
            }
            p.pos[0] += p.vel[0];
            p.pos[2] += p.vel[2];
            if p.frames > 1 {
                p.countdown -= 1;
                while p.countdown < 1 {
                    p.countdown += p.period.max(1);
                    p.frame = (p.frame + 1) % p.frames;
                }
            }
            if p.spin != 0 {
                p.angle = (p.angle + p.spin) & 0xFFF;
            }
            if p.flags & 1 != 0 && p.life > 0 {
                if p.vel[0] != 0 || p.vel[2] != 0 || p.floor.is_none() {
                    p.floor = floor_at(world, p.pos);
                }
                if let Some(f) = p.floor
                    && f < p.size[1] * 0x20 + p.pos[1]
                {
                    p.life = 0;
                }
            }
            if self.far(p.pos, 0x19_0000) {
                p.life = 0;
                p.death = 0;
            }
            if p.flags & 0x300 == 0 {
                p.life = 0;
            }
            let fade = self.kind_step(&mut p, world, buzz);
            self.fade(&mut p, fade);
            if p.life == 0 {
                p.ended = true;
            }
            self.slots[i] = p;
        }
        for i in 0..SLOTS {
            if self.slots[i].ended {
                let p = self.slots[i];
                self.slots[i] = Particle::default();
                self.death(&p);
            }
        }
    }

    /// The kind's own step (the switch in 0x410F40); returns the colour fade to use.
    fn kind_step(&mut self, p: &mut Particle, world: &World, buzz: ([i32; 3], i32)) -> u8 {
        let grow = p.period & 0xFF;
        match p.kind {
            2 | 7 => 1,
            3 => 2,
            4 => {
                if p.life > 0x10 {
                    self.spawn(p.pos, 3, 3);
                }
                1
            }
            5 => 3,
            6 => 4,
            8 => {
                let v = p.life & 0x1F;
                p.size = [(sin14(v * 0x80) >> 10) + 0x78, (sin14(v * 0x80 + 0x400) >> 10) + 0x78];
                if p.life > 5 && let Some(k) = self.spawn(p.pos, 0xF, 2) {
                    let r = self.rand() as i32;
                    self.slots[k].spin = (r - 0x80) >> 3;
                }
                0
            }
            9 => {
                p.size = [p.size[0] + 2, p.size[1] + 2];
                1
            }
            0xA => {
                p.size[0] = (p.size[0] - 4).max(0x10);
                p.size[1] = p.size[0];
                5
            }
            0xB => {
                p.size[0] += grow;
                p.size[1] = p.size[0];
                1
            }
            0xC => {
                p.pos = [buzz.0[0], buzz.0[1] - p.life * 0x22A, buzz.0[2]];
                p.size[0] -= 8;
                p.size[1] = p.size[0];
                1
            }
            0xD => {
                p.pos = [buzz.0[0], buzz.0[1] - (p.life + 0x10) * 400, buzz.0[2]];
                p.size[0] -= 5;
                p.size[1] = p.size[0];
                1
            }
            0xE => {
                p.angle = (self.rand() as i32) << 4;
                if p.life < 0x20 { 1 } else { 6 }
            }
            0xF => {
                p.size[0] = (p.size[0] - grow).max(1);
                p.size[1] = p.size[0];
                0
            }
            0x10 => {
                if p.life > 4 {
                    self.spawn(p.pos, 0x24, 0xF);
                }
                0
            }
            0x11 => {
                if p.life > 4 {
                    self.spawn(p.pos, 0x27, 2);
                }
                0
            }
            0x14 => {
                p.size[0] += grow;
                p.size[1] = p.size[0];
                3
            }
            0x16 => {
                if p.size[0] < 0x140 {
                    p.size[0] = (p.size[0] + 0x20).min(0x140);
                }
                p.size[1] = p.size[0];
                0
            }
            0x18 => {
                p.size[0] = (p.size[0] - grow).max(1);
                1
            }
            0x19 | 0x1C => {
                // Bouncing (coins, nuts and bolts): off the floor, slower each time.
                let f = floor_at(world, p.pos);
                if let Some(f) = f
                    && f < p.size[1] * 0x20 + p.pos[1]
                {
                    p.pos[1] = f - p.size[1] * 0x20;
                    if p.vel[1] > 0 {
                        p.vel[1] = if p.kind == 0x19 { -p.vel[1] * 6 / 8 } else { -p.vel[1] * 3 / 4 };
                    }
                    let stop = if p.kind == 0x19 { 0x100 } else { 0x400 };
                    if p.vel[1].abs() < stop {
                        p.life = 0;
                    }
                    self.events.push(Event::Sound(if p.kind == 0x19 { 0x1F } else { 0x68 }, p.pos));
                }
                0
            }
            0x1B => {
                p.size = [(p.size[0] - grow).max(1), (p.size[1] - grow).max(1)];
                0
            }
            0x1F => {
                p.size[0] = (p.size[0] - 4).max(0x10);
                p.size[1] = p.size[0];
                1
            }
            0x21 => {
                p.size[0] = (p.size[0] - grow / 2).max(1);
                p.size[1] = p.size[0];
                1
            }
            0x22 => {
                p.size[0] += grow;
                p.size[1] = p.size[0];
                7
            }
            0x23 => {
                // A basketball (level 7's hoops): longer the faster it falls, whichever way up
                // it's turned, and it bounces on the ground (height 0) with three quarters of
                // its speed (sound 0x71). Its shadow (0x54F098) isn't drawn.
                p.floor = Some(0);
                let v = p.vel[1] >> 6;
                p.size = if p.angle & 0x400 != 0 { [0xFA - v, 0xFA + v] } else { [0xFA + v, 0xFA - v] };
                self.bounce(p, 3, 4);
                0
            }
            0x24 => {
                // The hover boots' jets: one under each foot (which: its spin's sign), sinking
                // and spreading as they fade.
                let (b, f) = buzz;
                let side = if p.spin < 0 { -1 } else { 1 };
                p.pos = [
                    b[0] + side * (sin14(f + 0x400) / 10),
                    b[1] + (0x18 - p.life) * 0x120,
                    b[2] + side * (sin14(f - 0x800) / 10),
                ];
                p.size = [p.size[0] + 4; 2];
                1
            }
            0x26 => {
                // A ball rolled out across level 7's toy shop: high enough at the far side it
                // lands on the shelf there, else it bounces off its front, and back off the wall
                // it came from; bounces with half its speed (sound 0x71).
                if p.vel[0] > 0 {
                    if p.pos[0] > -0x36A57 {
                        p.floor = Some(1);
                    } else if p.pos[0] > -0x42754 && p.floor == Some(0) {
                        if p.pos[1] < -0xAAF7 {
                            p.floor = Some(-0xAAF7);
                        } else {
                            p.pos[0] = -0x42754;
                            p.vel[0] = -p.vel[0];
                        }
                    }
                } else if p.pos[0] < -0x5AA13 {
                    p.pos[0] = -0x5AA13;
                    p.vel[0] = -p.vel[0];
                }
                self.bounce(p, 1, 2);
                0
            }
            0x25 => {
                p.size[0] = (p.size[0] - grow).max(1);
                p.size[1] = p.size[0] / 2;
                1
            }
            0x27 => {
                if p.life > 4 && p.flags & 0x200 != 0 && let Some(k) = self.spawn(p.pos, 0x5A, 2) {
                    let r = self.rand() as i32;
                    self.slots[k].spin = r - 0x80;
                }
                3
            }
            0x28 => {
                p.size[0] -= grow;
                p.size[1] = p.size[0];
                3
            }
            0x29 => {
                if p.life > 4 && p.flags & 0x200 != 0 {
                    self.spawn(p.pos, 0x62, 2);
                }
                0
            }
            0x2A => {
                // Twinkling sparkle drifting down.
                if p.vel[1] > 0x180 {
                    p.vel[1] = 0x180;
                    let (a, b) = (self.rand() as i32, self.rand() as i32);
                    p.vel[0] = a * 2 - 0x100;
                    p.vel[2] = b * 2 - 0x100;
                }
                p.size[0] = (sin14((p.life & 0x3F) * 0x40) / grow.max(1)).abs();
                0
            }
            0x2B => {
                // Hugs the floor (0x410F40 case 0x2B): faces (0x7FF - yaw), and sits 0x800
                // above the floor under it when there is one. Its trail (0x6B) isn't ported.
                p.angle = (0x7FF - p.gravity) & 0xFFF;
                p.floor = floor_at(world, p.pos);
                if let Some(f) = p.floor {
                    p.pos[1] = f - 0x800;
                }
                0
            }
            0x2C => {
                // Dies once it is above floor - 0x1000 (case 0x2C). No floor reads as
                // 0x80000000, so the subtraction wraps and it dies then too. Trails aren't
                // ported.
                p.floor = floor_at(world, p.pos);
                if p.floor.is_none_or(|f| p.pos[1] < f - 0x1000) {
                    p.life = 0;
                }
                0
            }
            0x2D => {
                p.size[0] -= grow;
                p.size[1] = p.size[0] / 2;
                2
            }
            0x2E => {
                p.size[0] += grow;
                p.size[1] = p.size[0];
                1
            }
            0x31 => {
                // Level 8's missile: smoke (0x2E) behind it every second tick. Its model is a
                // special object (`missile_model`).
                if p.life > 4 && self.ticks.is_multiple_of(2) {
                    let spin = self.rand() as i32 - 0x80;
                    self.create(p.pos, [p.vel[0] / 2, 0, p.vel[2] / 2], 0, 0, spin, 0x2E);
                }
                0
            }
            0x2F | 0x30 => {
                // Zurg's arena projectiles, 0x42B090 / 0x42B250.
                if p.life > 4 && p.life % 4 == 0 {
                    self.spawn([p.pos[0] - p.vel[0], p.pos[1], p.pos[2] - p.vel[2]],
                        if p.kind == 0x2F { 0x6e } else { 0x6f }, 2);
                }
                if p.kind == 0x2F {
                    let mut bounced = false;
                    let inside = p.pos[0] > -0x256d6 && p.pos[0] < 0xe0aa
                        && p.pos[2] > -0x1b3e9 && p.pos[2] < 0x1b297;
                    if !inside {
                        p.floor = Some(400000);
                    } else {
                        if p.floor.is_none() { p.floor = Some(-0x12bd3); }
                        if p.pos[1] < -0x12bd2 {
                            p.floor = Some(-0x12bd3);
                        } else if p.floor == Some(-0x12bd3) {
                            p.pos[1] = -0x12bd3;
                            p.vel[1] = -((p.vel[1] * 7) >> 3).abs();
                            bounced = true;
                        } else {
                            p.vel[0] = -p.vel[0];
                            p.vel[2] = -p.vel[2];
                            bounced = true;
                        }
                    }
                    if p.pos[0] < -0x29b56 { p.vel[0] = p.vel[0].abs(); bounced = true; }
                    if p.pos[0] > 0x2a62a { p.vel[0] = -p.vel[0].abs(); bounced = true; }
                    if p.pos[2] < -0x230e9 { p.vel[2] = p.vel[2].abs(); bounced = true; }
                    if p.pos[2] > 0x22b97 { p.vel[2] = -p.vel[2].abs(); bounced = true; }
                    if bounced { self.events.push(Event::Sound(0x43, p.pos)); }
                }
                let dx = ((-0xbd7c - p.pos[0]) >> 5) as i64;
                let dz = ((0x99 - p.pos[2]) >> 5) as i64;
                if dx * dx + dz * dz < 0x100000 { p.life = 0; }
                0
            }
            0x32 => {
                if p.life > 0x3F {
                    let n = 0x52 - p.life;
                    let t = self.types.get(p.typ as usize).copied().unwrap_or_default();
                    p.rgb = t.rgb.map(|c| ((c as i32 * n) / 2 >> 3) as u8);
                }
                2
            }
            0x33 => {
                if p.life > 4 {
                    let t = (p.period & 0xFF) as u8 >> 1;
                    if let Some(k) = self.spawn(p.pos, t, 2) {
                        let r = self.rand() as i32;
                        self.slots[k].spin = r - 0x80;
                    }
                }
                if p.period & 0xFF == 0x76 { 2 } else { 0 }
            }
            0x35 => {
                p.size[0] = (sin14((p.life & 0x3F) * 0x40) / grow.max(1)).abs();
                0
            }
            0x17 => {
                // Falls onto the floor it was given and ends there (its death action then:
                // the conker's splat). Its shadow (0x54F098) isn't drawn.
                if let Some(f) = p.floor
                    && f < p.size[1] * 0x20 + p.pos[1]
                {
                    p.life = 0;
                    p.pos[1] = f - p.size[1] * 0x20;
                }
                0
            }
            0x1D | 0x1E => {
                // Discs (0x410F40). Homing (0x1D): a whirr (0x55) every 8 ticks; within 128 of
                // its creature's centre it hits it (0x408A60, kind 4) and goes, or bounces off
                // one that can't be hurt (record state 4: knocked up and away, sound 7). Both
                // leave a trail (0x2C) every 3 ticks while they last.
                if p.kind == 0x1D {
                    if self.clock_8() {
                        self.events.push(Event::Sound(0x55, p.pos));
                    }
                    if let Some(t) = p.target
                        && let Some(a) = self.aims.get(t).copied().flatten()
                    {
                        let d = [0, 1, 2].map(|k| ((a.centre[k] - p.pos[k]) >> 5) as i64);
                        if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 0x4000 {
                            let angle = crate::boxes::angle12(d[0] as f32, d[2] as f32);
                            if a.immune {
                                p.flags &= !0xA;
                                p.target = None;
                                p.vel =
                                    [sin14(angle + 0x800) >> 4, -0x400, sin14(angle + 0xC00) >> 4];
                                p.gravity = 0x30;
                                p.life = 0x32;
                                // +0x2F, its kind: now a plain disc (0x1E).
                                p.kind = 0x1E;
                                self.events.push(Event::Sound(7, p.pos));
                            } else {
                                self.events.push(Event::HitCreature { slot: t, angle });
                                p.life = 0;
                                p.death = 8;
                            }
                        }
                    }
                }
                if p.life > 4 && self.clock_3() {
                    let r = self.rand() as i32 - 0x80;
                    for _ in 0..3 {
                        self.rand();
                    }
                    self.create(
                        [p.pos[0] + r, p.pos[1] + r, p.pos[2] + r],
                        [p.vel[0] / 3, 0, p.vel[2] / 3],
                        0,
                        0,
                        r,
                        0x2C,
                    );
                }
                0
            }
            0x15 => {
                // A rocket boot's flame (type 0x2F, 0x410F40): on Buzz's heel, 128 units out at
                // his facing ± 0x680 (the one marked 0x65 on the left), 32 up, spraying
                // exhaust (0x2E) at half his speed while it has more than 4 ticks to live.
                // Not ported: 0x2D under water.
                let (b, f, v) = p.target.and_then(|n| self.mates.get(n).copied()).unwrap_or((buzz.0, buzz.1, self.buzz_vel));
                let a = if p.period & 0xFF == 0x65 {
                    f + 0x680
                } else {
                    f - 0x680
                };
                p.pos = [
                    b[0] + (sin14(a) >> 2),
                    b[1] - 0x400,
                    b[2] + (sin14(a + 0x400) >> 2),
                ];
                if p.life > 4 {
                    let spin = (self.rand() as i32) * 8 - 0x400;
                    self.create(p.pos, [v[0] / 2, 0, v[2] / 2], -16, 0, spin, 0x2E);
                }
                1
            }
            _ => 0,
        }
    }

    /// The every-3 / every-8 tick flags of 0x4A2960 (0x52F1C3 / 0x52F1C8), on our own clock.
    fn clock_3(&self) -> bool {
        self.ticks.is_multiple_of(3)
    }

    fn clock_8(&self) -> bool {
        self.ticks.is_multiple_of(8)
    }

    /// Level 8: the boss's missile in flight (type 0x72).
    pub fn missile(&self) -> Option<&Particle> {
        self.slots.iter().find(|p| p.life > 0 && p.typ == 0x72 && self.level == 8)
    }

    /// Level 8: special object 0x19 is the missile's model. It flies with the missile, turned
    /// its way (0x410F40 kind 0x31); with none in flight it's kept out of sight high over the
    /// arena (0x423200).
    pub fn missile_model(&self, specials: &mut crate::specials::Specials) {
        if self.level != 8 {
            return;
        }
        if let Some(p) = self.missile() {
            specials.set_pos(0x19, p.pos.map(|v| v >> 5));
            specials.turn_from_own(0x19, [0, (p.gravity + 0x400) & 0xFFF, p.homing_pitch]);
        } else {
            specials.set_pos(0x19, [-0x2A6D, -0x4962, 0x25E1]);
        }
    }

    /// Discs of either kind (0x47 homing, 0x48 straight) in flight (0x4A4910).
    pub fn discs_in_flight(&self) -> usize {
        self.slots
            .iter()
            .filter(|p| p.life > 0 && matches!(p.typ, 0x47 | 0x48))
            .count()
    }

    /// 0x4A4D60: the rocket boots' two flames (type 0x2F), living as long as the boots
    /// (`life` ticks), turning opposite ways; the second (+0x2A = 0x65) on the left.
    pub fn rocket_flames(&mut self, at: [i32; 3], life: i32) {
        self.rocket_flames_on(None, at, life);
    }

    /// [`Particles::rocket_flames`]; co-op: on another player's boots (`mates[on]`).
    pub fn rocket_flames_on(&mut self, on: Option<usize>, at: [i32; 3], life: i32) {
        if let Some(k) = self.spawn(at, 0x2F, 2) {
            let p = &mut self.slots[k];
            (p.spin, p.angle, p.life, p.target) = (-0x20, 0x80, life, on);
        }
        if let Some(k) = self.spawn(at, 0x2F, 2) {
            let p = &mut self.slots[k];
            (p.period, p.spin, p.life, p.target) = (0x65, 0x20, life, on);
        }
    }

    /// 0x4A4EC0 / 0x4A4E60: the boots are off; their flames (type 0x2F) go.
    pub fn end_rocket_flames(&mut self) {
        self.end_rocket_flames_on(None);
    }

    /// Co-op: as `rocket_flames_on`.
    pub fn end_rocket_flames_on(&mut self, on: Option<usize>) {
        for p in self
            .slots
            .iter_mut()
            .filter(|p| p.life > 0 && p.typ == 0x2F && p.target == on)
        {
            p.life = 1;
        }
    }

    /// The colour fades of 0x410F40 (by the kind's mode), from the type's colour and the life.
    fn fade(&self, p: &mut Particle, mode: u8) {
        let base = self.types.get(p.typ as usize).map_or([0x80; 3], |t| t.rgb).map(|c| c as i32);
        let l = p.life;
        let scale = |c: i32, n: i32, sh: u32| ((c * n) / 2 >> sh) as u8;
        match mode {
            1 if l < 0x20 => p.rgb = base.map(|c| scale(c, l, 4)),
            2 if l < 0x40 => p.rgb = base.map(|c| scale(c, l, 5)),
            3 if l < 0x20 => {
                p.rgb[0] = scale(base[0], l, 4);
                if l > 0x10 {
                    p.rgb[1] = scale(base[1], l - 0x10, 3);
                    p.rgb[2] = scale(base[2], l - 0x10, 3);
                } else {
                    p.rgb[1] = 0;
                    p.rgb[2] = 0;
                }
            }
            4 if l < 0x100 => p.rgb = base.map(|c| scale(c, l, 7)),
            5 => {
                if l < 0x20 {
                    p.rgb[0] = if l < 0x10 { scale(base[0], l, 4) } else { 0 };
                    p.rgb[2] = if l < 0xD { 0 } else { scale(base[2], l - 0xC, 4) };
                    p.rgb[1] = if l < 0x19 { 0 } else { scale(base[1], l - 0x18, 3) };
                } else {
                    p.rgb[0] = 0;
                }
            }
            6 => {
                let r = (p.life & 0x7F) + 0x80;
                p.rgb = base.map(|c| (c * r >> 8) as u8);
            }
            7 => {
                if l < 0x20 {
                    p.rgb = base.map(|c| scale(c, l, 4));
                } else {
                    let n = 0x2A - l;
                    p.rgb = base.map(|c| scale(c, n, 2));
                }
            }
            _ => {}
        }
    }

    /// Back up off its floor with `num` / `den` of its speed.
    fn bounce(&mut self, p: &mut Particle, num: i32, den: i32) {
        let floor = p.floor.unwrap_or(0) - p.size[1] * 0x20;
        if p.pos[1] > floor {
            p.pos[1] = floor;
            if p.vel[1] > 0 {
                p.vel[1] = -p.vel[1] * num / den;
            }
            self.events.push(Event::Sound(0x71, p.pos));
        }
    }

    /// 0x410B80: what a particle leaves behind when it ends.
    /// 0x410B80: what a particle leaves when it ends (+0x2E). Negative: one particle of that
    /// type (mode 2).
    fn death(&mut self, p: &Particle) {
        let floor_y = p.size[1] * 0x20 + p.pos[1];
        let dust = |s: &mut Self, n: usize| {
            for _ in 0..n {
                if let Some(k) = s.spawn([p.pos[0], floor_y, p.pos[2]], 0x25, 0x11) {
                    let r = s.rand() as i32;
                    s.slots[k].life = (r & 7) * 2 + 0x20;
                }
            }
        };
        match p.death as i8 {
            1 => self.splat(p, 0),
            2 => self.splat(p, 1),
            4 => self.splat(p, 2),
            3 => {
                // Burst into dust on the floor, and a flash.
                dust(self, 5);
                self.spawn([p.pos[0], floor_y, p.pos[2]], 0x28, 2);
                self.events.push(Event::Light(([p.pos[0], floor_y, p.pos[2]], 0xA00000, 0x18, 0)));
                self.events.push(Event::Sound(0xB, p.pos));
            }
            5 => {
                for _ in 0..5 {
                    let r = self.rand() as i32;
                    self.rand();
                    self.rand();
                    let o = ((r & 0x3F) - 0x20) * 0x3C;
                    if let Some(k) = self.spawn([p.pos[0] + o, p.pos[1] + o, p.pos[2] + o], 0x29, 0xF) {
                        let (a, b) = (self.rand() as i32, self.rand() as i32);
                        self.slots[k].spin = a - 0x80;
                        self.slots[k].life = (b & 0xF) * 2 + 0x18;
                    }
                }
                self.events.push(Event::Light((p.pos, 0x604000, 0x10, 0)));
            }
            6 => self.droplets(p.pos, 0x3E),
            7 => {
                dust(self, 3);
                self.events.push(Event::Sound(0xB, p.pos));
            }
            8 => {
                dust(self, 5);
                self.events.push(Event::Light(([p.pos[0], floor_y, p.pos[2]], 0xA00000, 0x18, 0)));
                self.events.push(Event::Sound(0xB, p.pos));
            }
            9 => {
                for _ in 0..3 {
                    if let Some(k) = self.spawn(p.pos, 0x11, 4) {
                        let (a, b) = (self.rand() as i32, self.rand() as i32);
                        let q = &mut self.slots[k];
                        q.size = [0xFA, 0xFA];
                        q.spin = a - 0x40;
                        q.life = (b & 7) * 2 + 0x20;
                    }
                }
                self.events.push(Event::Sound(0xB, p.pos));
            }
            0xA => {
                self.spawn([p.pos[0], floor_y, p.pos[2]], 0x78, 2);
            }
            0xB => {
                if let Some(k) = self.spawn(p.pos, 0x75, 0x1C) {
                    let r = self.rand() as i32;
                    self.slots[k].spin = r - 0x80;
                }
            }
            d if d < 0 => {
                self.spawn(p.pos, (-(d as i32)) as u8, 2);
            }
            _ => {}
        }
    }

    /// 0x410850: a splat where it lies. Bit 1 of `how`: the green one (drops 0x1E, a 0x38
    /// puff, sound 0x4A), else drops 0xD and a 0xE puff (sound 0xC on level 1, 100 elsewhere);
    /// bit 2: no puff.
    fn splat(&mut self, p: &Particle, how: u8) {
        let y = p.size[1] * 0x20 + p.pos[1];
        let (puff, drop, sound) = if how & 1 != 0 { (0x38, 0x1E, 0x4A) } else { (0xE, 0xD, if self.level == 1 { 0xC } else { 100 }) };
        self.events.push(Event::Sound(sound, p.pos));
        self.droplets([p.pos[0], y, p.pos[2]], drop);
        if how & 2 == 0 {
            self.spawn([p.pos[0], y, p.pos[2]], puff, 2);
        }
    }

    /// Five drops of `typ` (mode 9), each living 5 frames of a random 6–12 tick period.
    fn droplets(&mut self, at: [i32; 3], typ: u8) {
        for _ in 0..5 {
            if let Some(k) = self.spawn(at, typ, 9) {
                let r = self.rand() as i32;
                let period = ((r & 3) + 3) * 2;
                let q = &mut self.slots[k];
                q.period = period;
                q.life = period * 5;
            }
        }
    }

    /// 0x445980: every live particle as a quad of its sprite cell, camera-facing and turned by
    /// its angle, or lying flat (flag 0x10). `texture(slot)` gives a `texNN` slot's index and
    /// size; `right` / `up` are the camera's axes in game space.
    pub fn batches(&self, sprites: &[Option<SpriteDef>], texture: &dyn Fn(i16) -> Option<(usize, [f32; 2])>, right: Vec3, up: Vec3) -> Vec<Batch> {
        let mut out = Vec::new();
        for p in self.slots.iter().filter(|p| p.life > 0 && p.sprite != 0) {
            let Some(def) = sprites.get(p.sprite as usize).and_then(|d| d.as_ref()) else { continue };
            let Some((tex, [tw, th])) = texture(def.texture) else { continue };
            let [cu, cv] = def.cells.get(p.frame as usize).copied().unwrap_or([0, 0]);
            let (u0, v0) = (cu as f32 / tw, cv as f32 / th);
            let (u1, v1) = ((cu as f32 + def.size[0] as f32) / tw, (cv as f32 + def.size[1] as f32) / th);
            let (alpha, blend) = match p.flags & 0x60 {
                0 => (0x40, Blend::Alpha),
                0x20 => (0xFF, Blend::Additive),
                0x40 => (0xFF, Blend::Darken),
                _ => (0xFF, Blend::Alpha),
            };
            let color = [alpha, p.rgb[0], p.rgb[1], p.rgb[2]];
            let c = Vec3::from(p.pos.map(|v| v as f32 / 32.0));
            let a = p.angle as f32 / 4096.0 * std::f32::consts::TAU;
            let (w, h) = (p.size[0] as f32, p.size[1] as f32);
            let (ax, ay) = if p.flags & 0x10 == 0 {
                // Facing the camera, rolled by the angle.
                let (s, k) = a.sin_cos();
                (right * k + up * s, up * k - right * s)
            } else {
                // Flat, turned about the vertical the other way.
                let (s, k) = (-a).sin_cos();
                (Vec3::new(k, 0.0, -s), Vec3::new(s, 0.0, k))
            };
            let c = if p.flags & 0x10 != 0 { c - Vec3::Y * 10.0 } else { c };
            let v = |sx: f32, sy: f32, u: f32, vv: f32| GpuVertex { pos: (c + ax * (sx * w) + ay * (sy * h)).to_array(), uv: [u, vv], color };
            let (q0, q1, q2, q3) = (v(-1.0, 1.0, u0, v0), v(1.0, 1.0, u1, v0), v(1.0, -1.0, u1, v1), v(-1.0, -1.0, u0, v1));
            scene::push(&mut out, Some(tex), blend, [q0, q1, q2]);
            scene::push(&mut out, Some(tex), blend, [q0, q2, q3]);
        }
        out
    }

    /// 0x4100F0: particles that touch Buzz (flag 2), within their size + 100 of his centre
    /// (0x1CC0 above his feet; heights count half). By sprite: shots and the like hurt him and
    /// end (some with their death action); while he spins (or super spins) the ones marked
    /// deflectable fly back off him instead (sound 7); coins (sprite 16) are collected.
    /// Co-op runs it for each player, `who` counting from 0.
    pub fn touch(&mut self, who: usize, buzz: [i32; 3], spinning: bool) {
        let centre = [buzz[0], buzz[1] - 0x1CC0, buzz[2]];
        let mut hurt = None;
        for i in 0..SLOTS {
            let p = self.slots[i];
            if p.life < 1 || p.flags & 2 == 0 {
                continue;
            }
            let d = [((centre[0] - p.pos[0]) as i64 * 0x100) >> 13, ((centre[1] - p.pos[1]) as i64 * 0x80) >> 13, ((centre[2] - p.pos[2]) as i64 * 0x100) >> 13];
            let r = (p.size[0] + 100) as i64;
            if r * r <= d[0] * d[0] + d[1] * d[1] + d[2] * d[2] {
                continue;
            }
            // (how it hurts: 0 not, 1 always, 2 unless he spins; death action; sound)
            let (how, death, coin) = match p.sprite {
                0 | 1 | 0x13 => (1, 0i8, false),
                4 | 5 | 0x33 | 0x34 => (2, p.death as i8, false),
                0x10 => (0, 5, true),
                0x15 => (1, 4, false),
                0x35 | 0x36 => (1, p.death as i8, false),
                0x37 => (2, 0, false),
                _ => continue,
            };
            if how == 2 && spinning {
                // Batted away.
                let a = crate::boxes::angle12((buzz[0] - p.pos[0]) as f32, (buzz[2] - p.pos[2]) as f32);
                let q = &mut self.slots[i];
                q.flags &= !0xA;
                q.vel = [sin14(a + 0x800) >> 4, -0x400, sin14(a + 0xC00) >> 4];
                q.gravity = 0x30;
                q.life = 0x32;
                self.events.push(Event::Sound(7, q.pos));
                continue;
            }
            if how != 0 {
                hurt = Some(p.pos);
            }
            let q = &mut self.slots[i];
            if death > 0 {
                q.death = death as u8;
                q.life = 1;
            } else if death < 0 {
                q.life = 1;
            } else if coin || how != 0 {
                q.life = 1;
            }
            if coin {
                self.events.push(Event::Coin(q.pos));
            }
        }
        if let Some(at) = hurt {
            self.events.push(Event::Hurt { who, at });
        }
    }

    pub fn live(&self) -> usize {
        self.slots.iter().filter(|p| p.life > 0).count()
    }
}

/// 0x486280 at a particle: the nearest floor above it (within 2048) else below, object units.
fn floor_at(world: &World, pos: [i32; 3]) -> Option<i32> {
    world.floor_near(pos[0] as f32 / 32.0, pos[2] as f32 / 32.0, pos[1] as f32 / 32.0).map(|(f, _)| (f * 32.0) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x410F40 kind 0x1D: a homing disc steers onto its creature and hits it (0x408A60);
    /// one that can't be hurt (record state 4) knocks it away instead.
    #[test]
    fn homing_discs_hit_or_bounce() {
        let w = world(false);
        for immune in [false, true] {
            let mut p = with_types(&[(0x47, 0x1D, 0x1E8), (0x2C, 0, 0)]);
            p.aims = vec![Some(Aim { centre: [0x20000, -0x2000, 0], alive: true, immune })];
            // Fired facing +z; the target is off to +x.
            let k = p.create([0, -0x2000, 0], [0, -2, 0], 0, 0, 0, 0x47).unwrap();
            p.slots[k].target = Some(0);
            let mut hit = false;
            for _ in 0..200 {
                p.tick(&w, ([0, 0, 0x40000], 0));
                hit |= p.events.drain(..).any(|e| matches!(e, Event::HitCreature { slot: 0, .. }));
            }
            assert_eq!(hit, !immune, "immune {immune}");
            if immune {
                assert!(p.slots[k].target.is_none() && p.slots[k].flags & 8 == 0, "bounced off");
            }
        }
    }

    /// 0x4A4D60 / kind 0x15: the rocket boots' flames sit on Buzz's heels, follow him, spray
    /// exhaust (0x2E) and go when the boots stop.
    #[test]
    fn rocket_flames_ride_on_the_boots() {
        let w = world(false);
        let mut p = with_types(&[(0x2F, 0x15, 0), (0x2E, 0, 0)]);
        for t in &mut p.types {
            t.life = 0x64;
        }
        p.rocket_flames([0, 0, 0], 0xFA);
        let flames = |p: &Particles| {
            p.slots
                .iter()
                .filter(|q| q.life > 0 && q.typ == 0x2F)
                .map(|q| q.pos)
                .collect::<Vec<_>>()
        };
        for _ in 0..120 {
            p.tick(&w, ([0x1000, 0, 0], 0));
        }
        let f = flames(&p);
        assert_eq!(f.len(), 2, "both flames still lit after 120 ticks");
        for q in &f {
            let d = ((q[0] - 0x1000) as f32).hypot(q[2] as f32);
            assert!(
                (d - 4096.0).abs() < 64.0 && q[1] == -0x400,
                "on a heel: {q:?}"
            );
        }
        assert_ne!(f[0], f[1]);
        assert!(
            p.slots.iter().any(|q| q.life > 0 && q.typ == 0x2E),
            "exhaust"
        );
        p.end_rocket_flames();
        p.tick(&w, ([0x1000, 0, 0], 0));
        assert!(flames(&p).is_empty());
    }

    #[test]
    fn randomisation_matches_the_spawner() {
        assert_eq!(randomise(1, 0x3F, 0xFF), (0x3F - 0x1F) * 8);
        assert_eq!(randomise(2, 0x1F, 0x0F), 0x0F << 3);
        assert_eq!(randomise(3, 0x7F, 0x10), -0x80);
        assert_eq!(randomise(0, 0x123, 0x55), 0x123);
    }

    /// A world with a floor at object y = 0 (level units, 4000 square), or none.
    fn world(floor: bool) -> World {
        let q = 4000.0;
        let tris = if floor {
            vec![[Vec3::new(-q, 0.0, -q), Vec3::new(q, 0.0, -q), Vec3::new(-q, 0.0, q)], [Vec3::new(q, 0.0, -q), Vec3::new(q, 0.0, q), Vec3::new(-q, 0.0, q)]]
        } else {
            Vec::new()
        };
        World::from_triangles(tris)
    }

    /// Particles with one made-up type per (index, kind, flags).
    fn with_types(set: &[(u8, u8, u16)]) -> Particles {
        let mut p = Particles::new(None, Vec::new());
        for &(i, kind, flags) in set {
            p.types[i as usize] = Type { life: 400, frames: 1, kind, flags, size: [8, 8], ..Default::default() };
        }
        p
    }

    fn dist(a: [i32; 3], b: [i32; 3]) -> f64 {
        (0..3).map(|k| ((a[k] - b[k]) as f64).powi(2)).sum::<f64>().sqrt()
    }

    /// 0x410F40 flag 8 with vel[1] == -1 steers on Buzz for any kind, not just Zurg's 0x30.
    #[test]
    fn flag_8_particles_of_any_kind_home_on_buzz() {
        let w = world(false);
        let buzz = [0x20000, 0, 0];
        for typ in [5u8, 0x66] {
            let mut p = with_types(&[(typ, 0, 0x208)]);
            // Made as the blacksmith's shot is: vy -2 (halved to -1), facing +z as yaw.
            let k = p.create([0, -0x2000, 0], [0, -2, 0], 0x400 << 2, 0, 0, typ).unwrap();
            assert_eq!(p.slots[k].vel[1], -1);
            let start = dist(p.slots[k].pos, buzz);
            for _ in 0..60 {
                p.tick(&w, (buzz, 0));
            }
            let q = p.slots[k];
            assert!(q.life > 0 && q.vel[1] == -1);
            assert!(dist(q.pos, buzz) < start * 0.6, "type {typ:#x} should close in: {start} -> {}", dist(q.pos, buzz));
            if typ == 0x66 {
                // Pitch -1 is flat: the height never changes (0x42F310).
                assert_eq!(q.pos[1], -0x2000);
            }
        }
    }

    /// Co-op: a homing shot goes for the nearer player who is up, and one near any player's
    /// camera lives on.
    #[test]
    fn shots_home_on_the_nearer_player_and_live_near_any_camera() {
        let w = world(false);
        let (one, two) = ([0x20000, 0, 0], [-0x10000, 0, 0]);
        let run = |others: Vec<[i32; 3]>, first_down: bool| {
            let mut p = with_types(&[(5, 0, 0x208)]);
            (p.others, p.first_down) = (others, first_down);
            let k = p.create([0, -0x2000, 0], [0, -2, 0], 0x400 << 2, 0, 0, 5).unwrap();
            for _ in 0..60 {
                p.tick(&w, (one, 0));
            }
            p.slots[k].pos[0]
        };
        assert!(run(Vec::new(), false) > 0x1000, "alone, at player 1");
        assert!(run(vec![two], false) < -0x1000, "at player 2, who is nearer");
        assert!(run(vec![[-0x40000, 0, 0]], false) > 0x1000, "at player 1, who is nearer");
        assert!(run(vec![[-0x40000, 0, 0]], true) < -0x1000, "at player 2 while player 1 is down");
        let far = [0x100_0000, 0, 0];
        let lives = |cameras: Vec<[i32; 3]>| {
            let mut p = with_types(&[(7, 0, 0x200)]);
            (p.camera, p.other_cameras) = (far, cameras);
            p.create([0; 3], [0; 3], 0, 0, 0, 7).is_some_and(|k| {
                p.tick(&w, (far, 0));
                p.slots[k].life > 0
            })
        };
        assert!(!lives(Vec::new()) && lives(vec![[0; 3]]));
    }

    /// Kind 0x2B hugs the floor at floor - 0x800 and faces 0x7FF - yaw.
    #[test]
    fn kind_2b_hugs_the_floor() {
        let w = world(true);
        let mut p = with_types(&[(7, 0x2B, 0x200)]);
        let k = p.create([0x1000, -0x3000, 0x1000], [0, 0, 0], 0x100, 0, 0, 7).unwrap();
        for _ in 0..3 {
            p.tick(&w, ([0; 3], 0));
            assert_eq!(p.slots[k].pos[1], -0x800);
        }
        assert_eq!(p.slots[k].angle, (0x7FF - p.slots[k].gravity) & 0xFFF);
    }

    /// Kind 0x2C dies once above floor - 0x1000 (and with no floor at all).
    #[test]
    fn kind_2c_dies_high_above_the_floor() {
        let w = world(true);
        let mut p = with_types(&[(8, 0x2C, 0x200)]);
        let low = p.create([0, -0xE00, 0], [0, 0, 0], 0, 0, 0, 8).unwrap();
        p.tick(&w, ([0; 3], 0));
        assert!(p.slots[low].life > 0, "within 0x1000 of the floor it lives");
        let high = p.create([0, -0x2000, 0], [0, 0, 0], 0, 0, 0, 8).unwrap();
        p.tick(&w, ([0; 3], 0));
        assert_eq!(p.slots[high].life, 0, "above floor - 0x1000 it dies");
        let k = p.create([0, -0xE00, 0], [0, 0, 0], 0, 0, 0, 8).unwrap();
        p.tick(&world(false), ([0; 3], 0));
        assert_eq!(p.slots[k].life, 0, "no floor reads as 0x80000000, so it dies");
    }
}
