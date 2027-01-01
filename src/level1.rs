//! Level 1 (Andy's house): the level's start-up (0x4171D0) and per-frame script (0x417680),
//! the parts that don't need creatures yet. Rooms are the room-map numbers (`0x54DEA0`).
//!
//! - The basement door (special 4) is box 3 of the level's push list: once Buzz pushes it
//!   over its edge, it tips open (up to 0x200 about X, 0x10 per tick) and its collision swaps
//!   from mover 1 (closed) to mover 14 (open).
//! - Stepping onto the basement shelf (a box around x 8988–9822, z −11300 to −10058, y 0–576)
//!   unrolls a plank: special 0x15 grows along x (0x40 per tick) and drags 0x16 with it, and
//!   mover 8 starts colliding.
//! - Special 0xE (a fan) always turns, 0x20 per tick about Y.
//! - Room 2: three spinning tops (specials 9, 0x11, 0x12; 0x417510) and two pop-up platforms
//!   (specials 10, 0x10 with movers 12, 13; 0x417380) that sink and rise, losing their
//!   collision while down.
//! - Room 4: mover 3 is a trampoline: landing on it bounces Buzz (−0x980, −0xC00 from a stomp).
//!
//! - Room 1 (`tick_creatures`): the crib. Its two bars (COTBIT creatures in slots 0 and 2)
//!   can be shot only from the far side (Buzz past x 0x4C274: record state 5 instead of 4).
//!   A hit swings a bar down about Z with bounces (sound 0x32), and it can't be targeted any
//!   more; with both down, the crib's barrier (mover 9) goes and specials 0x13, 0x14 and 0x1A
//!   drop. Until then mover 9 holds, except under Buzz standing on surface 0xE.
//!
//! - Characters (`tick_characters`): Bo Peep and her sheep (room 4), Hamm's coins (room 3),
//!   Mr. Potato Head's ear (room 6), the RC race (room 2), the Tin Man (room 5).
//! - Room 5: a see-saw (mover and special 0xF, 0x49EC00) tipped by where Buzz stands on it.
//!
//! - Room 2: the lift (special 6 sinking with pole 8 once Buzz climbs it). Room 3: the spring
//!   (special 0x17, surface 8: stomp on it to be thrown). Room 4: the fountain, its steam vents
//!   and a hot spot that burns.
//!
//! - The hint Hamm (0x4A1E60) and Bo Peep's calls (0x4A26F0).
//!
//! - Info pickups (0x402610, table 0x4F0EE8) and the cosmic shield's cage (0x4A27A0).
//!
//! Not ported yet: the reward sparkles (0x49FB40), the camera-height limits while on pole 10
//! (0x53C5E4 = 0x3C) and the spring's camera lag.

use crate::boxes::Boxes;
use crate::creatures::Creatures;
use crate::formats::exe::Exe;
use crate::formats::leveldat::PointList;
use crate::game::{JumpPhase, Player, Sound, World};
use crate::script::{near, sin_table, Common, Script};
use crate::specials::Specials;
use glam::Vec3;

/// A player's laps in the RC race (see `race`).
#[derive(Clone, Copy)]
struct Run {
    quarter: u32,
    armed: bool,
    laps: i32,
}

pub struct Level1 {
    /// 0x52F5D0: the swelling texture's phase.
    tex_wave: i32,
    /// 0x52F500: door tilt.
    door: i32,
    /// 0x52F5A0: plank growth (0 = not started).
    plank: i32,
    /// 0x52F5CC: fan angle.
    fan: i32,
    /// 0x52F4F4 / 0x52F568: tops' angle and phase; 0x52F5A4 / 0x52F588: pop-ups'.
    tops: (i32, i32),
    pops: (i32, i32),
    /// Rest positions (object units) of the tops and pop-ups, read at start-up.
    home: Vec<(i32, [i32; 3])>,
    /// The crib bars' swing speeds (0x52F574 / 0x52F570), the crib's drop timer (0x52F56C)
    /// and speed (0x52F57C).
    bars: [i32; 2],
    crib: i32,
    crib_v: i32,
    /// The RC race: the car's waypoint and laps (0x52F528 / 0x52F4F8), Buzz's quarter of the room
    /// and the finish-line latch (0x52F584 / 0x52F580); its state and Buzz's laps are `race` /
    /// `laps` in [`Common`].
    waypoint: usize,
    rc_laps: i32,
    runs: Vec<Run>,
    /// Room 5's see-saw (mover / special 0xF): its swing speed (0x52F58C) and tilt about Z
    /// (mover table units, 0x4000 a turn).
    saw: crate::script::Tilt,
    /// Room 3's spring (0x52F4FC): 0 idle, counting up once stomped (throws Buzz at 7), then
    /// −0x20 counting back up to 0.
    spring: i32,
    /// Co-op: the spring was stomped by a partner, so its throw is theirs (`spring_throw`
    /// waits for their next step).
    spring_partner: bool,
    spring_throw: bool,
    /// Room 2's lift (special 6 carrying pole 8): speed (0x52F504: 0 waiting, −1 done), height
    /// and its lowest (0x52F5BC / 0x52F5B4), where it is across (0x52F5B8 / 0x52F5C0), and
    /// the pole's offset from it (0x52F530).
    lift_v: i32,
    lift: [i32; 3],
    lift_max: i32,
    pole_offset: Option<i32>,
    /// The drill bits' lift (level units, up).
    drill_lift: [f32; 3],
    /// Room 4's fountain: its next target point (0x52F52C), the steam timer and vent
    /// (0x52F5B0 / 0x52F598).
    fountain: usize,
    steam: i32,
    vent: usize,
    common: Common,
}

/// Level 1's info-pickup table (registered by 0x4171D0 through 0x4025C0): 16-byte entries
/// up to a negative id.
const INFO_TABLE: u32 = 0x4F0EE8;

/// Conversation texts (exe addresses).
const BO_PEEP_THANKS: u32 = 0x4F03E0;
const BO_PEEP_ASK: u32 = 0x4F036C;
const POTATO_ASK: u32 = 0x4F0ADC;
const POTATO_THANKS: u32 = 0x4F0B60;
const POTATO_AFTER: u32 = 0x4F0C10;
const RC_ASK: u32 = 0x4F042C;
/// The hint Hamm's five hints (pointers at 0x4F0F7C, one per token) and his line once Buzz has
/// them all.
const HINTS: u32 = 0x4F0F7C;
const HINT_HAMM: (usize, i16) = (0x23, 0x27);
const TIN_MAN_TEXT: u32 = 0x4F0330;
/// Characters' slots and their camera lists.
const BO_PEEP: (usize, i16) = (1, 0x1C);
const HAMM: (usize, i16) = (0x1E, 0x1D);
const POTATO: (usize, i16) = (0x1F, 0x19);
const RC: (usize, i16) = (0x1D, 0x1B);
const TIN_MAN: (usize, i16) = (8, 0x1A);
/// The RC car's waypoints (level.dat list 30) and how many it laps.
const RC_TRACK: i16 = 0x1E;
const RC_LAPS: i32 = 3;
/// Room 4's fountain: level.dat list 22, squirting from its first point to the others.
const FOUNTAIN: i16 = 0x16;
/// The steam vents beside it (0x4F0EB8, object units).
const VENTS: [[i32; 3]; 3] = [[0xB81A8, 0x29283, -0x86785], [0xB31E8, 0x29283, -0x86785], [0xB81A8, 0x29283, -0x81685]];

/// The crib bars' creature slots and the health that means "at rest".
const BARS: [usize; 2] = [0, 2];
const BAR_REST: i32 = 0x50;



impl Level1 {
    /// 0x4171D0's part that sets up objects.
    pub fn new(world: &World, specials: &mut Specials) -> Level1 {
        let home = [9, 0x11, 0x12, 10, 0x10].iter().filter_map(|&id| specials.pos_obj(id).map(|p| (id, p))).collect();
        specials.set_scale(0x15, [0, 0x1000, 0x1000]);
        specials.scale_about(0x16, 0x15);
        world.set_mover(8, false);
        world.set_mover(14, false);
        let lift = specials.pos_obj(6).unwrap_or_default();
        Level1 {
            door: 0,
            plank: 0,
            fan: 0,
            tops: (0, 0),
            pops: (0, 0),
            home,
            bars: [0; 2],
            crib: 0,
            crib_v: 0,
            waypoint: 0,
            rc_laps: 0,
            runs: Vec::new(),
            saw: Default::default(),
            spring: 0,
            spring_partner: false,
            spring_throw: false,
            lift_v: 0,
            lift,
            lift_max: lift[1] + 0xB800,
            pole_offset: None,
            drill_lift: [0.0; 3],
            fountain: 0,
            steam: 0,
            vent: 0,
            tex_wave: 0,
            common: Common {
                given: [false, false, false, true, false],
                item: 8,
                // 0x4171D0: the trampoline's reward sparkle is out from the start.
                put_out: vec![(1, 1)],
                ..Default::default()
            },
        }
    }

    /// The conversations' texts (from the exe) and camera lists (from level.dat).
    pub fn set_story(&mut self, exe: &Exe, lists: &[PointList]) {
        self.story.hints = (0..5).filter_map(|k| exe.at(HINTS + 4 * k, 4).ok().map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect();
        let texts = [BO_PEEP_THANKS, BO_PEEP_ASK, crate::script::HAMM_THANKS, crate::script::HAMM_ASK, POTATO_ASK, POTATO_THANKS, POTATO_AFTER, RC_ASK, TIN_MAN_TEXT, crate::script::ALL_TOKENS];
        self.load_story(exe, lists, &texts, Some(INFO_TABLE));
    }

    /// Both crib bars are down and the crib has opened (0x52F56C set).
    pub fn crib_open(&self) -> bool {
        self.crib != 0
    }

    /// The characters of 0x417680 (Bo Peep in room 4, Hamm 0x4A1CE0 in room 3, Mr Potato
    /// Head 0x4A2480 in room 6), after the creatures' update. `coins` is Buzz's count.
    pub fn tick_characters(&mut self, world: &World, player: &Player, cr: &mut Creatures, coins: i32) {
        let room = world.room_at(player.pos);
        // (Co-op: a room is played while anyone is in it.)
        let inside = |s: &Self, k| s.inside(world, player, k);
        if inside(self, 4) {
            self.finder(cr, BO_PEEP.0, BO_PEEP.1, BO_PEEP_ASK, BO_PEEP_THANKS, None, 1);
        }
        if inside(self, 3) {
            self.hamm(cr, HAMM.0, HAMM.1, Some([0xE10, 0x6E0]), 0, coins);
        }
        let here = inside(self, 2);
        self.race(here, player, cr);
        // Co-op: the fight starts for whichever player reaches the arena (room 5); the others play
        // on. Single-player: player 1, as before.
        let lead = if room == Some(5) { Some(0) } else { crate::script::who(player, &self.mates, |p| world.room_at(p.pos) == Some(5)) };
        let on_floor = player.on_floor || self.mates.iter().any(|p| p.on_floor);
        let mut spots = vec![player.pos_obj()];
        spots.extend(self.mates.iter().map(|p| p.pos.to_array().map(|v| (v * 32.0) as i32)));
        self.tin_man(if lead.is_some() { Some(5) } else { room }, on_floor, lead, &spots, cr);
        self.hint_character(cr, HINT_HAMM.0, HINT_HAMM.1);
        // 0x4A26F0(1, 0xB2): Bo Peep calls out while she still wants her sheep.
        self.call(cr, BO_PEEP.0, 0xB2, cr.sheep >= 0);
        if inside(self, 6) {
            // Level 1's gift (0x503A23): the cosmic shield.
            self.potato(cr, POTATO.0, POTATO.1, [POTATO_ASK, POTATO_THANKS, POTATO_AFTER], [0x200, 0xA00], 1);
        }
    }

    /// Room 2's RC race (0x417680). Touching the car (before its token) starts a challenge
    /// conversation (list 0x1B); when it's over the car races 3 laps round its waypoints. Buzz's
    /// laps count when he crosses the finish line one way (his quarter of the room going from
    /// all four flags to three); three before the car finishes win token 2. Leaving the room
    /// calls it off.
    fn race(&mut self, here: bool, player: &Player, cr: &mut Creatures) {
        let Some(rc) = cr.slots.get(RC.0).filter(|c| c.id == 8).map(|c| c.pos) else { return };
        if !here {
            if self.race != 0 && !self.given[2] {
                self.race = 0;
                cr.racing = false;
                cr.restart(RC.0);
            }
            return;
        }
        let touched = crate::script::touched(cr, RC.0);
        if touched && !self.given[2] && self.race == 0 {
            self.talk(RC.0, RC.1, RC_ASK, None, Some([0, 0]));
            self.race = 1;
            self.waypoint = 0;
            self.rc_laps = 0;
            self.laps = 0;
            self.runs = vec![Run { quarter: 0, armed: true, laps: 0 }; 1 + self.mates.len()];
            cr.slots[RC.0].health = 0xCA;
        }
        if self.race == 1 && self.cutscene.is_none() {
            cr.slots[RC.0].flags |= 4;
            cr.racing = true;
            self.race = 2;
        }
        if self.race == 2 {
            // (Co-op: everyone runs their own laps; the most anyone has is what counts.)
            for (n, p) in crate::script::everyone(player, &self.common.mates) {
                let Some(run) = self.runs.get_mut(n) else { continue };
                let [x, _, z] = p.pos_obj();
                let mut q = (z < -0x1A000) as u32;
                q |= if x > 0x2900 { 2 } else { 0 };
                q |= if x < 0x21000 { 4 } else { 0 };
                q |= if z > -0x1E000 { 8 } else { 0 };
                if q == 0xE {
                    if run.quarter == 0xF {
                        if !run.armed {
                            run.laps += 1;
                            if run.laps > self.common.laps {
                                self.common.laps = run.laps;
                                self.common.actor = Some(n);
                            }
                        }
                        run.armed = false;
                    }
                } else if q == 0xF && run.quarter == 0xE {
                    run.armed = true;
                }
                run.quarter = q;
            }
        }
        if self.race == 0 {
            return;
        }
        let track = self.story.lists.get(&RC_TRACK).cloned().unwrap_or_default();
        if track.is_empty() {
            return;
        }
        let wp = track[self.waypoint.min(track.len() - 1)];
        let (dx, dz) = (wp[0] - (rc[0] >> 5), wp[2] - (rc[2] >> 5));
        let c = &mut cr.slots[RC.0];
        if dx * dx + dz * dz < 360_000 {
            c.home[0] = wp[0] << 5;
            c.home[2] = wp[2] << 5;
            if self.rc_laps < RC_LAPS {
                self.waypoint += 1;
                if self.waypoint > 0x2C || self.waypoint >= track.len() {
                    self.rc_laps += 1;
                    self.waypoint = 0;
                }
            } else if rc[2] > -0x1A000 {
                if self.race == 2 && self.laps < RC_LAPS {
                    self.race = 3;
                }
                c.health = 1;
                cr.racing = false;
            }
        }
        let wp = track[self.waypoint.min(track.len() - 1)];
        let c = &mut cr.slots[RC.0];
        c.target[0] = wp[0] << 5;
        c.target[2] = wp[2] << 5;
        if self.laps == RC_LAPS && self.race == 2 {
            self.reveals.push(2);
            self.given[2] = true;
            self.race = 3;
        }
    }

    /// Room 4 (0x417680): near the fountain (within 0x280 × 256 of it), every 64 ticks a
    /// squirt (particle 0xC) arcs from list 22's first point to one of the others, picked 1–16
    /// on; every 120 ticks the next of three vents puffs steam (0x22 mode 2) and every other
    /// tick it smokes (0x10 mode 10). Near the hot spot beside it: within 30 × 256 it burns
    /// Buzz (0x4071E0 mode 2) and it smokes every 8 ticks (0x11 mode 10).
    fn room4_effects(&mut self, player: &mut Player) {
        let buzz = player.pos_obj();
        if near([0xB3E1A, 0x26720, -0x814C1], buzz, 0x280) {
            let pts = self.story.lists.get(&FOUNTAIN).cloned().unwrap_or_default();
            if self.every(64) && pts.len() > 1 {
                let (p0, pk) = (pts[0], pts[self.fountain.min(pts.len() - 1)]);
                let (dx, dz) = ((p0[0] * 32 - pk[0] * 32) >> 8, (p0[2] * 32 - pk[2] * 32) >> 8);
                let u = (crate::boxes::angle12(dx as f32, dz as f32) - 0x800) & 0xFFF;
                let d = ((dx * dx + dz * dz) as f64).sqrt() as i32;
                let reach = (d * 7 / 2).max(1);
                let vy = ((d << 12) / reach) * -0x80 / 64;
                let spin = (self.rand() - 0x80) >> 2;
                self.particles.push(crate::creatures::ParticleRequest {
                    pos: p0.map(|v| v * 32),
                    vel: [sin_table(u) * reach >> 13, vy, sin_table(u + 0x400) * reach >> 13],
                    gravity: 0x80,
                    angle: 0,
                    spin,
                    typ: 0xC,
                });
                self.fountain += 1 + (self.rand() & 0xF) as usize;
                if self.fountain >= pts.len() {
                    self.fountain = self.fountain + 1 - pts.len();
                }
            }
            self.steam += 1;
            if self.steam > 0x78 {
                self.steam -= 0x78;
                self.vent = (self.vent + 1) % 3;
                let v = VENTS[self.vent];
                self.spawns.push(([v[0], v[1] - 0x800, v[2]], 0x22, 2, 0, None));
            }
            if self.every(2) {
                let life = (self.rand() & 0xF) + 0x20;
                let v = VENTS[self.vent];
                self.spawns.push((v, 0x10, 10, 0, Some(life)));
            }
        }
        if near(HOT_SPOT, buzz, 0x280) {
            burn(player);
            if self.every(8) {
                let spin = (self.rand() - 0x80) >> 3;
                self.spawns.push((HOT_SPOT, 0x11, 10, spin, None));
            }
        }
    }

    /// Room 2's lift (0x417680): climbing pole 8 sets it going (sound 0x21); special 6 and the
    /// pole sink together, speeding up by 0x20 a tick, down to 0xB800 below where it started.
    fn lift(&mut self, specials: &mut Specials, player: &mut Player) {
        const POLE: usize = 8;
        if self.lift_v == 0 && crate::script::who(player, &self.mates, |p| p.pole_held() == Some(POLE)).is_some() {
            self.lift_v = 2;
            player.sounds.push(Sound { id: 0x21, voice: false });
        }
        if self.lift_v <= 0 {
            return;
        }
        let Some(pole) = player.pole(POLE) else { return };
        let offset = *self.pole_offset.get_or_insert(pole.pos[1] - self.lift[1]);
        self.lift[1] += self.lift_v;
        if self.lift[1] > self.lift_max {
            self.lift_v = -1;
            self.lift[1] = self.lift_max;
        }
        player.move_pole(POLE, offset + self.lift[1]);
        let y = offset + self.lift[1];
        self.mates.iter_mut().for_each(|p| p.move_pole(POLE, y));
        specials.set_pos(6, self.lift.map(|v| v >> 5));
        if self.lift_v > 0 {
            self.lift_v += 0x20;
        }
    }

    /// Room 3's spring (special 0x17 on surface 8, 0x417680): it shows squashed by its count
    /// (y scale |n| × 0x80, turned |n| × 0x20). Stomping onto it starts the count; at 7 it
    /// throws Buzz (vy −0x1280, heading 0x11E at full speed, sound 0x1C); at 0x21 it rests for
    /// 32 ticks.
    fn spring(&mut self, specials: &mut Specials, player: &mut Player) {
        let n = self.spring.abs();
        specials.set_scale(0x17, [0x1000, n * 0x80, 0x1000]);
        specials.turn_from_own(0x17, [0, 0, n * 0x20]);
        let on = player.on_floor && player.surface == Some(8);
        let mut count = false;
        if on && self.spring == 0 {
            if player.stomp != 0 {
                self.spring = 2;
                self.spring_partner = false;
                count = true;
            }
        } else if self.spring < 0 {
            self.spring = (self.spring + 1).min(0);
        } else if self.spring > 0 {
            count = true;
        }
        if count {
            self.spring += 1;
            if self.spring < 0x21 {
                if self.spring == 7 {
                    self.put_out.push((0, 1));
                    if self.spring_partner {
                        self.spring_throw = true;
                    } else {
                        player.launch(-0x1280, 0x11E);
                        player.sounds.push(Sound { id: 0x1C, voice: false });
                    }
                }
            } else {
                self.spring = -0x20;
            }
        }
    }

    /// 0x49EC00 (mover 0xF, special 0xF, mode 1, limits ±0x1C0, divisor 8): room 5's see-saw.
    /// Buzz standing on it pushes the side he's on down, harder the further out he is and
    /// the harder he lands; off it, it drifts towards its positive tilt. The swing slows by 2
    /// a tick, the tilt changes by an eighth of it, and it bounces back at the limits with
    /// three quarters of its speed. The special follows the mover.
    fn see_saw(&mut self, world: &World, specials: &mut Specials, player: &mut Player) {
        self.saw.step(world, specials, player, &self.common.mates, 0xF, 0xF, 0, 1, -0x1C0, 0x1C0, 8);
    }

    /// Room 5's Tin Man (0x417680 with the boss's routine). Coming up to his level in his zone
    /// (standing) starts the challenge (list 0x1A, "ha ha ha ha…"); when it's over the fight
    /// script runs and he chases Buzz. He's kept up at his platform's height. His bar shows
    /// while Buzz is in the arena; his death gives token 4.
    /// `on_floor`: a player stands on the floor; `lead`: the player in room 5, if one is;
    /// `spots`: every player's position (object units), player 1's first.
    fn tin_man(&mut self, room: Option<u8>, on_floor: bool, lead: Option<usize>, spots: &[[i32; 3]], cr: &mut Creatures) {
        if cr.slots.get(TIN_MAN.0).is_none_or(|c| c.id != 5) {
            return;
        }
        let health = cr.slots[TIN_MAN.0].health;
        let b = &mut cr.boss;
        // 0x52F5A8: his health as the level starts, so his first opening isn't taken for a hit
        // (it made him flinch shut at once).
        if b.state == 0 {
            b.last = health;
        }
        if std::mem::take(&mut b.challenge) && b.state == 0 && on_floor && self.cutscene.is_none() {
            self.actor = lead;
            self.talk(TIN_MAN.0, TIN_MAN.1, TIN_MAN_TEXT, None, Some([0xE23, 0x700]));
            cr.boss.state = 1;
        }
        if cr.boss.token && !self.given[4] {
            self.given[4] = true;
            self.reveals.push(4);
        }
        if room == Some(5) {
            if cr.boss.state == 1 && self.cutscene.is_none() {
                (cr.boss.state, cr.boss.slot) = (2, Some(TIN_MAN.0));
                let c = &mut cr.slots[TIN_MAN.0];
                c.set_script(crate::creatures::TIN_MAN_FIGHT);
                c.flags |= 8;
            }
            let c = &mut cr.slots[TIN_MAN.0];
            c.pos[1] = c.pos[1].min(-0x2DE11);
        }
        self.boss_hud = cr.boss.state == 2 && spots.iter().any(|&[_, y, z]| y > -0x436DC && z > -0x4725B && y < -0x21A16);
    }

    /// Room 4's trampoline (mover 3): landing on it bounces whoever lands (−0x980, −0xC00 from
    /// a stomp).
    fn trampoline(&mut self, room: Option<u8>, player: &mut Player) {
        if room == Some(4)
            && player.on_floor
            && let Some((3, n)) = player.floor_mover
            && n.y < -0.75
        {
            let vy = if player.stomp != 0 {
                player.stomp = 0;
                -0xC00
            } else {
                -0x980
            };
            self.put_out.push((1, 1));
            player.start_jump(vy, JumpPhase::Released);
            player.sounds.push(Sound { id: 0x1C, voice: false });
        }
    }

    /// The creature parts of 0x417680, after the creatures' update.
    pub fn tick_creatures(&mut self, world: &World, specials: &mut Specials, player: &Player, cr: &mut Creatures) {
        if !self.inside(world, player, 1) || BARS.iter().any(|&s| cr.slots.get(s).is_none_or(|c| c.id != 11)) {
            return;
        }
        // A bar that was hit swings down and settles.
        for (k, &slot) in BARS.iter().enumerate() {
            let c = &mut cr.slots[slot];
            if c.health == BAR_REST {
                continue;
            }
            c.rec.state = 0;
            self.bars[k] += 4;
            if k == 0 {
                c.angles[2] += self.bars[k];
                if c.angles[2] > 0x700 {
                    self.bars[k] = -(self.bars[k] / 2);
                    c.angles[2] = 0x700;
                    self.sounds.push((0x32, c.pos));
                    if self.bars[k] > -8 {
                        c.health = BAR_REST;
                    }
                }
            } else {
                c.angles[2] = (c.angles[2] - self.bars[k]) & 0xFFF;
                if c.angles[2] < 0x900 {
                    self.bars[k] = -(self.bars[k] / 2);
                    c.angles[2] = 0x900;
                    self.sounds.push((0x32, c.pos));
                    if self.bars[k] > -8 {
                        c.health = BAR_REST;
                    }
                }
            }
        }
        let down = BARS.map(|s| cr.slots[s].rec.state == 0);
        if down[0] && down[1] {
            if self.crib == 0 {
                self.crib = 0x90;
                world.set_mover(9, false);
            }
        } else {
            // Shootable (bit 1) only from the far side.
            let far = |p: &Player| p.pos_obj()[0] >= 0x4C274;
            let state = if !far(player) && !self.mates.iter().any(|p| far(p) && world.room_at(p.pos) == Some(1)) { 4 } else { 5 };
            for (k, &s) in BARS.iter().enumerate() {
                if !down[k] {
                    cr.slots[s].rec.state = state;
                }
            }
            world.set_mover(9, crate::script::who(player, &self.mates, |p| p.on_floor && p.surface == Some(0xE)).is_none());
        }
        if self.crib > 0 {
            self.crib -= 1;
            self.crib_v += 0x10;
            if self.crib < 1 {
                self.crib = -1;
            }
            if let Some(p) = specials.pos_obj(0x13) {
                if p[1] > 0x11C00 && self.crib_v > 0 {
                    self.crib_v = -(self.crib_v / 2);
                }
                specials.set_pos(0x13, [p[0] >> 5, (p[1] + self.crib_v) >> 5, p[2] >> 5]);
            }
            if let Some(p) = specials.pos_obj(0x14) {
                specials.set_pos(0x14, [p[0] >> 5, (p[1] + self.crib_v) >> 5, p[2] >> 5]);
            }
            if let Some(p) = specials.pos_obj(0x1A) {
                specials.set_pos(0x1A, [p[0] >> 5, (self.crib_v + p[1] * 4) >> 7, p[2] >> 5]);
            }
        }
    }

    fn home(&self, id: i32) -> Option<[i32; 3]> {
        self.home.iter().find(|(i, _)| *i == id).map(|(_, p)| *p)
    }

    /// One tick of 0x417680.
    pub fn tick(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes) {
        let room = world.room_at(player.pos);
        // (Co-op: a room is played while anyone is in it.)
        let inside = |s: &Self, k| s.inside(world, player, k);
        let (two, three, five) = (inside(self, 2), inside(self, 3), inside(self, 5));

        self.clock = self.clock.wrapping_add(1);
        self.drills(specials, player);
        if five {
            self.see_saw(world, specials, player);
        }
        if room == Some(4) {
            self.room4_effects(player);
        } else if let Some(n) = crate::script::who(player, &self.mates, |p| world.room_at(p.pos) == Some(4)) {
            let mut mates = std::mem::take(&mut self.mates);
            self.room4_effects(&mut mates[n - 1]);
            self.mates = mates;
        }
        if two {
            self.lift(specials, player);
        }
        // (Co-op: a spring a partner stomped runs on wherever player 1 is.)
        if three || (self.spring_partner && self.spring != 0) {
            self.spring(specials, player);
        }

        // The basement door: box 3 going over its edge.
        if boxes.going_over(3) {
            if self.door == 0 {
                world.set_mover(14, true);
                world.set_mover(1, false);
            }
            self.door = (self.door + 0x10).min(0x200);
            specials.turn_from_own(4, [self.door, 0, 0]);
        }

        // The basement shelf's plank.
        if self.plank == 0 {
            let on = |p: &Player| {
                let [x, y, z] = p.pos_obj();
                (-0x58481..-0x4E942).contains(&z) && (0x46377..0x4CBB6).contains(&x) && (1..0x4800).contains(&y) && p.coyote != 0
            };
            if crate::script::who(player, &self.mates, on).is_some() {
                world.set_mover(8, true);
                self.plank = 8;
            }
        } else if self.plank < 0x1000 {
            self.plank = (self.plank + 0x40).min(0x1000);
            specials.set_scale(0x15, [self.plank, 0x1000, 0x1000]);
            specials.scale_about(0x16, 0x15);
        }

        // Room 4: the trampoline (mover 3).
        self.trampoline(room, player);

        // Room 2: tops and pop-ups.
        if two {
            self.tops.0 = (self.tops.0 + 0x100) & 0xFFF;
            self.tops.1 = (self.tops.1 + 0x40) & 0x1FFF;
            for (k, id) in [9, 0x11, 0x12].into_iter().enumerate() {
                self.top(specials, player, id, self.tops.1 + [0, 0xAAA, 0x1555][k], self.tops.0 + 0x200 * k as i32);
            }
            self.pops.0 = (self.pops.0 + 0x80) & 0xFFF;
            self.pops.1 = (self.pops.1 + 0x40) & 0x1FFF;
            for (k, (id, mover)) in [(10, 0xC), (0x10, 0xD)].into_iter().enumerate() {
                self.pop(world, specials, player, id, mover, self.pops.1 + 0x1000 * k as i32, self.pops.0 + 0x200 * k as i32);
            }
        }

        // The fan.
        self.fan = (self.fan + 0x20) & 0xFFF;
        specials.turn_from_own(0xE, [0, self.fan, 0]);
    }

    /// 0x417510: a top that spins and squashes in a cycle, near Buzz.
    fn top(&self, specials: &mut Specials, player: &mut Player, id: i32, phase: i32, angle: i32) {
        let Some(p) = self.home(id) else { return };
        if crate::script::who(player, &self.mates, |b| near(p, b.pos_obj(), 0x280)).is_none() {
            return;
        }
        let mut v = phase & 0x1FFF;
        if v >= 0x800 {
            if v < 0x1000 {
                v = 0x800;
            } else if v < 0x1800 {
                v = 0x1800 - v;
            } else {
                if v - 0x40 < 0x1800 {
                    player.sounds_at.push((Sound { id: 0x24, voice: false }, Vec3::from(p.map(|c| c as f32 / 32.0))));
                }
                v = 0;
            }
        }
        specials.turn_from_own(id, [0, angle & 0xFFF, 0]);
        specials.set_scale(id, [0x1000, (sin_table(v + 0x400) >> 3) + 0xC00, 0x1000]);
    }

    /// 0x417380: a platform that sinks 512 units and rises again, near Buzz; its collision goes
    /// off on the way down (phase 0x400) and back on on the way up (0x1400, sound 0x25).
    #[allow(clippy::too_many_arguments)]
    fn pop(&self, world: &World, specials: &mut Specials, player: &mut Player, id: i32, mover: i32, phase: i32, angle: i32) {
        let Some(p) = self.home(id) else { return };
        if crate::script::who(player, &self.mates, |b| near(p, b.pos_obj(), 0x280)).is_none() {
            return;
        }
        let v = phase & 0x1FFF;
        let h = if v < 0x800 {
            if v - 0x40 < 0x400 && v >= 0x400 {
                world.set_mover(mover, false);
            }
            v
        } else if v < 0x1000 {
            0x800
        } else if v < 0x1800 {
            if v - 0x40 < 0x1400 && v >= 0x1400 {
                world.set_mover(mover, true);
                player.sounds_at.push((Sound { id: 0x25, voice: false }, Vec3::from(p.map(|c| c as f32 / 32.0))));
            }
            0x1800 - v
        } else {
            0
        };
        specials.turn_from_own(id, [0, 0, angle & 0xFFF]);
        let y = (p[1] >> 5) - (sin_table(h + 0x400) >> 6) + 0x100;
        specials.set_pos(id, [p[0] >> 5, y, p[2] >> 5]);
    }
}

impl std::ops::Deref for Level1 {
    type Target = Common;
    fn deref(&self) -> &Common {
        &self.common
    }
}

impl std::ops::DerefMut for Level1 {
    fn deref_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl Script for Level1 {
    fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes) {
        // 0x417680, the camera in room 6: the tile swells (texture 8).
        if world.room_at(Vec3::from(self.common.view.0.map(|v| v as f32 / 32.0))) == Some(6) {
            let oy = (crate::script::sin_table(self.tex_wave) >> 0xB) & 0x3F;
            self.common.tex_blits.push(crate::texanim::Blit::new(8, 0x80, 0x80, 0x40, 0x40, 0, oy, 0x40, 0));
            self.tex_wave = (self.tex_wave + 0x20) & 0xFFF;
        }
        self.tick(world, specials, player, boxes);
    }

    fn step_creatures(&mut self, world: &World, specials: &mut Specials, player: &Player, cr: &mut Creatures, coins: i32) {
        self.tick_creatures(world, specials, player, cr);
        self.tick_characters(world, player, cr, coins);
    }

    /// Co-op (level 1, the owner's request): the trampoline bounces any player.
    fn step_partner(&mut self, world: &World, specials: &mut Specials, partner: &mut Player) {
        self.trampoline(world.room_at(partner.pos), partner);
        // The hazards that hurt whoever touches them.
        burn(partner);
        drill_touch(specials, partner);
        // Room 3's spring: a partner stomping onto it starts the count (player 1's step runs
        // it on), and at 7 it throws them.
        if self.spring_throw {
            self.spring_throw = false;
            partner.launch(-0x1280, 0x11E);
            partner.sounds.push(Sound { id: 0x1C, voice: false });
        } else if self.spring == 0 && partner.on_floor && partner.surface == Some(8) && partner.stomp != 0 {
            self.spring = 3;
            self.spring_partner = true;
        }
    }
}

/// The three drill bits on the shelf (specials 9, 0x12, 0x11), each hanging 626 level units
/// below its point.
const DRILLS: [i32; 3] = [0x11, 9, 0x12];
const DRILL_LENGTH: f32 = 626.0;

impl Level1 {
    /// Deviation: the drill bits go up and down, each out of step with the next, and hurt Buzz
    /// when he touches one (knocked back, a battery). Nothing found in the exe moves or arms
    /// them, so the motion is made up (the user's pick): up to 700 units over a 3-second
    /// cycle. They have no collision; touching means within 200 across and overlapping
    /// Buzz's height (450).
    fn drills(&mut self, specials: &mut Specials, player: &mut Player) {
        for (k, &special) in DRILLS.iter().enumerate() {
            let Some(home) = specials.home_obj(special) else { continue };
            let phase = (self.clock as f32 / 180.0 + k as f32 / 3.0) * std::f32::consts::TAU;
            let lift = (1.0 - phase.cos()) * 350.0;
            self.drill_lift[k] = lift;
            let at = [home[0] as f32 / 32.0, home[1] as f32 / 32.0 - lift, home[2] as f32 / 32.0];
            specials.set_pos(special, at.map(|v| v as i32));
            touch_drill(at, player);
        }
    }
}

/// Hurts a player touching the drill bit at `at` (level units).
fn touch_drill(at: [f32; 3], player: &mut Player) {
    let b = player.pos;
    let (dx, dz) = (b.x - at[0], b.z - at[2]);
    if dx * dx + dz * dz < 200.0 * 200.0 && b.y > at[1] && b.y - 450.0 < at[1] + DRILL_LENGTH && player.hurt_timer == 0 {
        player.hurt(crate::boxes::angle12(dx, dz), 3);
    }
}

/// Co-op: the drill bits where player 1's tick left them, on another player.
fn drill_touch(specials: &Specials, partner: &mut Player) {
    for special in DRILLS {
        if let Some(at) = specials.pos_obj(special) {
            touch_drill(at.map(|v| v as f32 / 32.0), partner);
        }
    }
}

/// The hot spot by room 4's fountain (object units).
const HOT_SPOT: [i32; 3] = [0xB74DC, 0x23F3E, -0x6634A];

/// Within 30 × 256 of it a player is burnt (0x4071E0 mode 2).
fn burn(player: &mut Player) {
    if near(HOT_SPOT, player.pos_obj(), 30) {
        player.hurt(0, 2);
    }
}
