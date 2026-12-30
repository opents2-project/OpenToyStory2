//! Level 7 (start-up 0x421090, frame script 0x421340).
//!
//! - Path movers 7–9 (specials 0xF–0x11, programs 0x4F294C / 0x4F2970 / 0x4F2994) and 0xD /
//!   0xC / 0xB (specials 0xC–0xE, 0x4F29B8 / 0x4F29DC / 0x4F2A00); the second three only run
//!   once the lock holding each (slots 7–9; only the disc launcher hurts them) is shot.
//! - A spring on surface 8 (thrown along 0x81E) and a trampoline on surface 9 (special 3
//!   squashes).
//! - The finder (slot 0xC, list 4: five chicks, token 1), the hatching egg challenge (slot
//!   0xD, list 8: reach the egg, slot 6, before it hatches; the second time quicker, token 2),
//!   Mr Potato Head (slot 0xE: rocket boots), Hamm (1, list 3), the hint character (0x1F,
//!   list 0xB).
//! - The dino boss (slot 0, list 5, in room 4; token 4) with its routine 0x420AF0.
//!
//! - The two skateboards (movers 10 / 0xE, specials 0xB / 0x18; their sound 0x7A is the sample
//!   "SkBoard"): Buzz landing on one starts it rolling; see `Level7::skateboards`.
//!
//! - "Ride the HayBale" (mover 0 / special 0, button mover 0xF / special 0x21): stomping the
//!   button starts a 45-second ride; see `Level7::hay_bale`.
//!
//! - The bicycles' wheels turn (movers 1-4 / specials 7, 6, 4, 5), and balls roll out in the
//!   toy shop and drop through the basketball hoops.
//!
//! Not ported: the sparks.

use crate::boxes::{angle12, Boxes};
use crate::creatures::Creatures;
use crate::formats::exe::Exe;
use crate::formats::leveldat::PointList;
use crate::game::{JumpPhase, Player, Sound, World};
use crate::script::{sin_table, touched, Common, Crew, PathRunner, Script, Team};
use crate::specials::Specials;
use glam::Vec3;

const INFO_TABLE: u32 = 0x4F2A54;
const HINTS: u32 = 0x4F2A34;
const FINDER_ASK: u32 = 0x4F23A4;
const FINDER_THANKS: u32 = 0x4F2418;
const EGG_FIRST: u32 = 0x4F2460;
const EGG_HURRY: u32 = 0x4F24F0;
const EGG_AGAIN: u32 = 0x4F2520;
const POTATO_TEXTS: [u32; 3] = [0x4F21B8, 0x4F223C, 0x4F22EC];
const DINO_TEXT: u32 = 0x4F2358;

const DINO: (usize, i16) = (0, 5);
const HAMM: (usize, i16) = (1, 3);
const FINDER: (usize, i16) = (0xC, 4);
const EGG_HEN: (usize, i16) = (0xD, 8);
const EGG: usize = 6;
const POTATO: usize = 0xE;
const HINT: (usize, i16) = (0x1F, 0xB);

/// Path movers: mover, special, program, and the lock slot that must be gone first.
const PATHS: [(i32, i32, u32, Option<usize>); 6] = [
    (7, 0xF, 0x4F294C, None),
    (8, 0x10, 0x4F2970, None),
    (9, 0x11, 0x4F2994, None),
    (0xD, 0xC, 0x4F29B8, Some(7)),
    (0xC, 0xD, 0x4F29DC, Some(8)),
    (0xB, 0xE, 0x4F2A00, Some(9)),
];

/// The far copies of what moves, and the special each goes with (0x421A2F, 0x421EBC): the
/// pushable boxes and the three that go up and down.
const FAR: [(i32, i32); 5] = [(0x15, 8), (0x16, 9), (0x12, 0xF), (0x13, 0x10), (0x14, 0x11)];

/// The hula hoops' creature slots.
const HOOPS: [usize; 2] = [10, 11];

/// The bicycle wheels: mover, special, and how far each turns a tick (0x4000 a turn).
const WHEELS: [(i32, i32, i32); 4] = [(1, 7, 0x24), (2, 6, 0x2C), (3, 4, 0x24), (4, 5, 0x2C)];

/// How far in from its place in the level file a shut drawer is (0x62C0, start-up 0x421090).
const DRAWER_SHUT: f32 = 790.0;

/// 0x420F70: keeps creature `slot`, on the ground, out of a pushable box at `b` (object units): up on its top if
/// it's nearly there, else 700 level units from its middle.
fn clear_of_box(slot: usize, b: [i32; 3], cr: &mut Creatures) {
    let Some(c) = cr.slots.get_mut(slot).filter(|c| c.id != 0 && c.standing) else { return };
    let (dx, dz) = ((b[0] - c.pos[0]) >> 5, (b[2] - c.pos[2]) >> 5);
    if c.pos[1] <= b[1] - 0x9000 || dx as i64 * dx as i64 + dz as i64 * dz as i64 >= 700 * 700 {
        return;
    }
    if c.pos[1] < b[1] - 0x8800 {
        c.pos[1] = b[1] - 0x9000;
        return;
    }
    let a = angle12(dx as f32, dz as f32);
    c.pos[0] = b[0] - (sin_table(a) * 700 >> 9);
    c.pos[2] = b[2] - (sin_table(a + 0x400) * 700 >> 9);
}

pub struct Level7 {
    paths: [PathRunner; 6],
    path_flags: u16,
    /// 0x52FA0C: the next of list 6's balls.
    ball_next: usize,
    /// The bicycle wheels' angles (mover +0x30, 0x4000 a turn).
    wheels: [i32; 4],
    /// Where pushable box 0 is (object units), for the hoops it stops; and whether each hoop has
    /// been near the camera since it set off (0x52F9DC / 0x52F9E0).
    hoop_box: Option<[i32; 3]>,
    hoop_seen: [bool; 2],
    /// Where pushable box 1 is (object units), for the crate in its way (0x420F70).
    crate_box: Option<[i32; 3]>,
    /// The spring (0x52F9C0) and the trampoline's squash (0x52F9EC).
    spring: i32,
    /// Co-op: who set off the spring (0: player 1).
    spring_who: usize,
    squash: i32,
    /// The skateboards' speeds: 0x52FA4C (mover 10; 0 at rest, −1 once it has stopped for
    /// good), its vertical speed 0x52F9BC, and 0x52F9E8 (mover 0xE; negative rolling back).
    pub board: [i32; 2],
    pub board_fall: i32,
    /// The egg: 0 first try, 1 second, 2 done (0x52FA1C); the gate lift's goal and height
    /// (0x52FA10 / 0x52FA08).
    egg: u8,
    gate_goal: i32,
    gate: i32,
    /// The hay-bale ride: ticks left (0x52FA24), the bob's speed (0x52FA28, to 0x200) and
    /// phase (0x52FA30), the tip state (0x52F9E4: 1 tipping back to throw, 2 settling) and
    /// the bale's tilt about Z (mover +0x30, 0x4000 a turn).
    ride: i32,
    bob_speed: i32,
    bob_phase: i32,
    tip_state: u8,
    tip: i32,
    common: Common,
}

impl Level7 {
    pub fn new(world: &World, specials: &mut Specials, exe: Option<&Exe>) -> Level7 {
        for id in [0x1E, 3] {
            specials.set_scale(id, [0x1000, 0, 0x1000]);
        }
        // The office's three drawers start shut, a lock on each front (they ride out from there).
        for (m, s, _, _) in PATHS.into_iter().filter(|p| p.3.is_some()) {
            world.move_mover(m, glam::Vec3::X * DRAWER_SHUT);
            if let Some(p) = world.mover_pos(m) {
                specials.set_pos(s, [p.x as i32, p.y as i32, p.z as i32]);
            }
        }
        let load = |va: u32| exe.map(|e| PathRunner::load(e, va)).unwrap_or_default();
        Level7 {
            paths: PATHS.map(|p| load(p.2)),
            path_flags: 0,
            spring: 0,
            spring_who: 0,
            squash: 0,
            board: [0; 2],
            board_fall: 0,
            egg: 0,
            gate_goal: 0,
            gate: 0,
            ride: 0,
            bob_speed: 0,
            bob_phase: 0,
            tip_state: 0,
            tip: 0,
            // 0x503A30: level 7's missing item (1) and gift (bit 2, the rocket boots).
            ball_next: 0,
            wheels: [0; 4],
            hoop_box: None,
            hoop_seen: [false; 2],
            crate_box: None,
            common: Common { given: [false, false, false, true, false], item: 1, ..Default::default() },
        }
    }

    /// 0x421340: every 0x40 ticks, in one area a ball rolls out at list 6's points in turn (0x56,
    /// sound 0x74), in another a basketball drops at a random point of list 7 (0x50); how they
    /// bounce is `Particles` kinds 0x26 and 0x23.
    fn balls(&mut self, crew: Crew) {
        if !self.common.every(0x40) {
            return;
        }
        let inside = |x0: i32, x1: i32, z0: i32, z1: i32| {
            crew.any(|p| {
                let b = p.pos_obj();
                x0 < b[0] && b[0] < x1 && z0 < b[2] && b[2] < z1
            })
        };
        if inside(-0x5CF57, -0x36A57, 0x6D7D, 0x5247D)
            && let Some(l) = self.common.story.lists.get(&6).cloned().filter(|l| !l.is_empty())
        {
            self.ball_next = (self.ball_next + 1) % l.len();
            let at = l[self.ball_next].map(|v| v << 5);
            self.common.balls.push((at, 0x56, 0x19, 0));
            self.common.sounds.push((0x74, at));
        }
        if inside(-0x3BB3A, -0x1B73A, -0xA7DD, 0x48FA3)
            && let Some(l) = self.common.story.lists.get(&7).cloned().filter(|l| !l.is_empty())
        {
            let r = (self.common.rand() & 7) as usize;
            let at = l[if r > 5 { r - 6 } else { r } % l.len()].map(|v| v << 5);
            let turned = (self.common.rand() as i32 & 3) << 10;
            self.common.balls.push((at, 0x50, 0x18, turned));
        }
    }

    pub fn set_story(&mut self, exe: &Exe, lists: &[PointList]) {
        self.story.hints = (0..5).filter_map(|k| exe.at(HINTS + 4 * k, 4).ok().map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect();
        let mut texts = vec![crate::script::HAMM_THANKS, crate::script::HAMM_ASK, crate::script::ALL_TOKENS, FINDER_ASK, FINDER_THANKS, EGG_FIRST, EGG_HURRY, EGG_AGAIN, DINO_TEXT];
        texts.extend(POTATO_TEXTS);
        self.load_story(exe, lists, &texts, Some(INFO_TABLE));
    }

    /// 0x4217E5: the bicycles' four wheels turn all the time, and their movers with them.
    fn wheels(&mut self, world: &World, specials: &mut Specials) {
        for (angle, (m, special, spin)) in self.wheels.iter_mut().zip(WHEELS) {
            *angle = (*angle + spin) & 0x3FFF;
            world.turn_mover(m, [0, 0, *angle >> 2]);
            specials.set_angles(special, [0, 0, *angle >> 2]);
        }
    }

    /// The spring (surface 8) and the trampoline (surface 9), as level 1's.
    fn springs(&mut self, specials: &mut Specials, team: &mut Team) {
        let n = self.spring.abs();
        specials.set_scale(0x1E, [0x1000, n * 0x80, 0x1000]);
        specials.turn_from_own(2, [0, 0, n * 0x20]);
        // (Co-op: whoever stomps it is who it throws.)
        if self.spring == 0 {
            self.spring_who = team.crew().index(|p| p.on_floor && p.surface == Some(8) && p.stomp != 0).unwrap_or(0);
        }
        let player = team.nth(self.spring_who);
        let on = player.on_floor && player.surface == Some(8);
        let mut count = false;
        if on && self.spring == 0 {
            if player.stomp != 0 {
                self.put_out.push((1, 1));
                self.spring = 2;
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
                    player.sounds.push(Sound { id: 0x1C, voice: false });
                    player.launch_at(-0xC00, 0x81E, 8);
                }
            } else {
                self.spring = -0x20;
            }
        }
        for (_, player) in team.up() {
            if !(player.on_floor && player.surface == Some(9)) {
                continue;
            }
            player.launched = false;
            self.squash = 1;
            let vy = if player.stomp != 0 {
                player.stomp = 0;
                -0xC00
            } else {
                -0x980
            };
            player.start_jump(vy, JumpPhase::Released);
            player.sounds.push(Sound { id: 0x1C, voice: false });
        }
        if self.squash != 0 {
            if self.squash < 0x3001 {
                let s = crate::script::sin_table(self.squash) >> (((self.squash >> 0xB) & 0xE) + 3);
                specials.set_scale(3, [0x1000, s, 0x1000]);
                self.squash += 0x100;
            } else {
                self.squash = 0;
                specials.set_scale(3, [0x1000, 0, 0x1000]);
            }
        }
    }

    /// The two skateboards (frame script 0x421340, from 0x421A9A; the movers' velocities are set
    /// with 0x487900 and applied by the collision code, so a later call in the tick wins).
    ///
    /// Both start when Buzz stands on top of one (0x52F38E, 0x488580 bit 2, and a contact
    /// normal above −0x3000: a flat top; landing from a stomp counts, nothing else is asked):
    /// a reward sparkle goes out (0x49FAB0 point 3 / 2 of group 1) and the speed starts at 0x20.
    /// While rolling a board plays sound 0x7A (pitched by its speed) at itself and its special
    /// (0xB / 0x18) is put where the mover is.
    ///
    /// - Mover 10 rolls towards −z, speeding up 0x20 a tick to 0x6A4. Past z = 0x42C60 it also
    ///   falls (0x52F9BC: +0x60 a tick to 0x1000), bouncing off the plane y = −0x1E00 at −3/8
    ///   of its speed (−0xC0 when slower than 0x4B1). Below z = 0x104C0 it stops for good (−1)
    ///   and throws Buzz, if he is on it, at −0xA00 along 0x81E (sines >> 5).
    /// - Mover 0xE rolls the same way (to 0x708), and below z = 0x2300 (level units) turns
    ///   round at −7/8 of its speed, throwing Buzz (sines >> 4); rolling back at that speed
    ///   it slows 0x20 a tick from z = 0x3A27 and rests again, ready for another ride.
    fn skateboards(&mut self, world: &World, specials: &mut Specials, team: &mut Team) {
        // Buzz on mover `m`: standing on it, and whether its top is flat.
        let on = |p: &Player, m: i32| if p.on_floor { p.floor_mover.filter(|&(id, _)| id == m) } else { None };
        let flat = |m: i32| team.crew().any(|p| on(p, m).is_some_and(|(_, n)| n.y < -0.75));
        let started = [self.board[0] == 0 && flat(10), self.board[1] == 0 && flat(0xE)];
        let obj = |m: i32| world.mover_pos(m).map(|p| [p.x, p.y, p.z].map(|v| (v * 32.0).round() as i32));
        let level = |o: [i32; 3]| o.map(|v| v >> 5);
        let per_tick = |dy: i32, dz: i32| Vec3::new(0.0, dy as f32 / 32.0, dz as f32 / 32.0);

        // Mover 10 (special 0xB).
        if started[0] {
            self.board[0] = 0x20;
            self.put_out.push((3, 1));
        }
        if self.board[0] > 0
            && let Some(at) = obj(10)
        {
            let v = self.board[0];
            self.sounds.push((0x7A, at));
            specials.set_pos(0xB, level(at));
            self.board[0] = if v < 0x6A4 { v + 0x20 } else { 0x6A4 };
            if at[2] < 0x42C60 {
                let w = self.board_fall;
                self.board_fall = if -0x1E00 - w < at[1] && w > 0 {
                    if w < 0x4B1 { -0xC0 } else { w * -3 / 8 }
                } else if w < 0x1000 {
                    w + 0x60
                } else {
                    0x1000
                };
            }
            if at[2] < 0x104C0 {
                // Arrived: no more rolling, and a throw for a rider.
                self.board[0] = -1;
                for (_, player) in team.up().filter(|(_, p)| on(p, 10).is_some()) {
                    player.sounds.push(Sound { id: 0x1C, voice: false });
                    player.launch_at(-0xA00, 0x81E, 32);
                }
            } else {
                // The fall speed the bounce just chose is the one that moves it.
                world.move_mover(10, per_tick(self.board_fall, -v));
            }
        }

        // Mover 0xE (special 0x18).
        if started[1] {
            self.board[1] = 0x20;
            self.put_out.push((2, 1));
        }
        let mut dz = None;
        if self.board[1] > 0
            && let Some(at) = obj(0xE)
        {
            let v = self.board[1];
            self.sounds.push((0x7A, at));
            specials.set_pos(0x18, level(at));
            dz = Some(-v);
            self.board[1] = if v < 0x708 { v + 0x20 } else { 0x708 };
            if at[2] >> 5 < 0x2300 {
                self.board[1] = self.board[1] * -7 / 8;
                for (_, player) in team.up().filter(|(_, p)| on(p, 0xE).is_some()) {
                    player.sounds.push(Sound { id: 0x1C, voice: false });
                    player.launch_at(-0xA00, 0x81E, 16);
                }
            }
        }
        if self.board[1] < 0
            && let Some(at) = obj(0xE)
        {
            specials.set_pos(0x18, level(at));
            if at[2] >> 5 < 0x3A27 {
                dz = Some(-self.board[1]);
            } else {
                self.board[1] += 0x20;
                dz = if self.board[1] < 0 { Some(-self.board[1]) } else { Some(0) };
                if self.board[1] >= 0 {
                    self.board[1] = 0;
                }
            }
        }
        if let Some(dz) = dz.filter(|&d| d != 0) {
            world.move_mover(0xE, per_tick(0, dz));
        }
    }

    /// "Ride the HayBale" (frame script 0x421340, its first block).
    ///
    /// - Stomping the button (mover 0xF, any contact, 0x48B640) with no challenge running
    ///   tips it and its special 0x21 down 0x180 about Z (0x488AA0 / 0x4CCC70), puts out
    ///   reward sparkle 0 of group 1 and starts the ride: 0xA8C ticks, shown as the
    ///   challenge countdown (race 2, laps = ticks / 60 + 100). Buzz leaving the bale's end of
    ///   the room (z ≥ −0x11202) cuts it to its last tick; at the end the button comes back up.
    /// - The bob speeds up 1 a tick to 0x200 during the ride and runs down after it; its phase
    ///   advances by speed / 16. While it moves, sound 0x75 plays at the button.
    /// - The bale (mover 0) is held at its special's placed height plus sin(phase · 7/6) / 2
    ///   (object units, by velocity 0x487900), and rocks about Z towards sin(phase) / 32
    ///   (raw angle, a quarter of the way a tick by its spin 0x487970).
    /// - Buzz standing on it during the ride is thrown: 0x434090(−0xC00), sound 0x1C, heading
    ///   0xB90 at a seventh of full speed, flags 0x44; the bale tips back to −0x708, then
    ///   settles (to within 8) before rocking again.
    /// - Special 0 follows the mover (position and angles), special 1 (its far copy) too.
    ///   The bob holds the bale at its special's height, which is 251 units above the
    ///   collision object's stored one: from the first tick, as in the original.
    fn hay_bale(&mut self, world: &World, specials: &mut Specials, team: &mut Team) {
        if self.ride >= 2 && !team.crew().any(|p| p.pos_obj()[2] < -0x11202) {
            self.ride = 1;
        }
        if self.ride > 0 {
            self.race = 2;
            self.laps = self.ride / 60 + 100;
            self.bob_speed = (self.bob_speed + 1).min(0x200);
            self.ride -= 1;
            if self.ride < 1 {
                self.ride = 0;
                world.turn_mover(0xF, [0; 3]);
                specials.turn_from_own(0x21, [0; 3]);
                self.race = 0;
                self.laps = 100;
            }
        } else {
            if self.bob_speed > 0 {
                self.bob_speed -= 1;
            }
            if team.crew().any(|p| p.stomp != 0 && p.touching_mover(0xF)) && self.race == 0 {
                world.turn_mover(0xF, [0, 0, -0x180]);
                specials.turn_from_own(0x21, [0, 0, -0x180]);
                self.ride = 0xA8C;
                self.put_out.push((0, 1));
            }
        }
        if self.bob_speed != 0
            && let Some(at) = specials.pos_obj(0x21)
        {
            self.sounds.push((0x75, at));
        }
        self.bob_phase += self.bob_speed >> 4;

        let riding = self.ride > 0;
        for (_, player) in team.up().filter(|(_, p)| riding && p.on_floor && p.floor_mover.is_some_and(|(m, _)| m == 0)) {
            self.tip_state = 1;
            player.launch_at(-0xC00, 0xB90, 7);
            player.sounds.push(Sound {
                id: 0x1C,
                voice: false,
            });
        }

        // The bob: a velocity that puts the mover on its target height this tick.
        if let (Some(home), Some(now)) = (specials.home_obj(0), world.mover_pos(0)) {
            let target = home[1] + crate::script::sin_table(self.bob_phase * 7 / 6) / 2;
            let dy = target - (now.y * 32.0).round() as i32;
            world.move_mover(0, Vec3::new(0.0, dy as f32 / 32.0, 0.0));
        }
        let rock = crate::script::sin_table(self.bob_phase) / 32;
        let spin = match self.tip_state {
            1 => {
                let d = (-0x708 - self.tip) >> 2;
                if d.abs() < 8 {
                    self.tip_state = 2;
                }
                d
            }
            2 => {
                let d = (rock - self.tip) >> 3;
                if d.abs() < 8 {
                    self.tip_state = 0;
                }
                d
            }
            _ => (rock - self.tip) >> 2,
        };
        self.tip += spin;
        world.turn_mover(0, [0, 0, self.tip >> 2]);
        if let Some(p) = world.mover_pos(0) {
            let o = [p.x, p.y, p.z].map(|v| (v * 32.0).round() as i32);
            specials.set_angles(0, [0, 0, self.tip >> 2]);
            specials.set_pos(0, o.map(|v| v >> 5));
            // The exe passes >> 7 and 0x4CCE30 multiplies far-set specials by 4; here the far
            // set is in level units too.
            specials.set_pos(1, o.map(|v| v >> 5));
            specials.turn_from_own(1, [0, 0, self.tip >> 2]);
        }
    }

    /// The hatching egg (0x52F2F8 = `race`, its clock `laps`).
    fn egg_challenge(&mut self, world: &World, crew: Crew, cr: &mut Creatures) {
        let pos = cr.slots.get(EGG_HEN.0).map_or([0; 3], |c| c.pos);
        if touched(cr, EGG_HEN.0) {
            if self.race != 0 {
                self.sounds.push((0x72, pos));
                self.talk(EGG_HEN.0, EGG_HEN.1, EGG_HURRY, None, None);
            } else if self.egg != 2 {
                self.sounds.push((0x72, pos));
                self.race = 1;
                self.gate_goal = 0x4000;
                if self.egg == 0 {
                    self.laps = 0x96;
                    self.talk(EGG_HEN.0, EGG_HEN.1, EGG_FIRST, None, None);
                } else {
                    self.laps = 0x7E;
                    self.talk(EGG_HEN.0, EGG_HEN.1, EGG_AGAIN, Some(2), None);
                }
            }
        }
        if self.race == 1 && self.cutscene.is_none() {
            self.race = 2;
        }
        // 0x4223F7: the egg's clock runs only while no hay-bale ride does.
        if self.race == 2 && self.ride == 0 {
            if self.egg == 0 && cr.slots.get(EGG).is_none_or(|c| c.id == 0 || c.health <= 0) {
                // Reached in time: the egg's done; again, quicker, for the token.
                self.egg = 1;
                self.race = 0;
                self.gate_goal = 0;
            } else if self.egg == 1 && self.tokens & 4 != 0 {
                self.egg = 2;
                self.race = 0;
            } else {
                if !crew.any(|p| world.room_at(p.pos) != Some(4)) {
                    self.laps = 99;
                }
                if self.every(64) {
                    self.laps -= 1;
                }
                if self.laps < 100 {
                    self.laps = 100;
                    self.race = 0;
                    self.gate_goal = 0;
                    if self.egg == 1 {
                        // 0x42248F: too late, the token goes again.
                        self.hides.push(2);
                        self.given[2] = false;
                    }
                }
            }
        }
        if let Some(e) = cr.slots.get_mut(EGG) {
            if self.race != 0 && self.ride == 0 {
                e.flags |= 0x81;
            } else {
                e.flags &= 0x7E | 0xFF00;
            }
        }
    }

    /// The gate lift (special 0x1F, mover 0x12) the egg challenge raises.
    fn gate(&mut self, world: &World, specials: &mut Specials) {
        if self.gate < self.gate_goal {
            self.gate = (self.gate + 0x200).min(self.gate_goal);
        } else if self.gate > self.gate_goal {
            self.gate = (self.gate - 0x200).max(self.gate_goal);
        }
        world.set_mover(0x12, self.gate == 0);
        if let Some(h) = specials.home_obj(0x1F) {
            specials.set_pos(0x1F, [h[0] >> 5, (h[1] - self.gate) >> 5, h[2] >> 5]);
        }
    }

    /// 0x422112: the two hula hoops (slots 10 and 11) that roll down the toy shop's aisle. They stay
    /// off its near corner and the big pushable box, which in the aisle sends them back the way
    /// they came; at the far end, or once left behind, each goes and sets off again later.
    fn hoops(&mut self, cr: &mut Creatures) {
        for (slot, seen) in HOOPS.into_iter().zip(&mut self.hoop_seen) {
            let Some(c) = cr.slots.get_mut(slot).filter(|c| c.id == 29) else { continue };
            c.pos[0] = c.pos[0].max(-0x79D8F);
            c.pos[2] = c.pos[2].max(-0x38C8);
            if let Some(b) = self.hoop_box {
                let beside = b[0] - 0x4800;
                if b[2] < 0xAE00 {
                    c.pos[0] = c.pos[0].min(beside);
                } else if c.pos[2] > b[2] - 0x9800 && c.pos[0] > beside {
                    c.pos[2] = b[2] - 0x9800;
                    c.vel[2] = -0x900;
                }
            }
            *seen |= c.in_reach;
            if c.health > 0 && *seen && (c.pos[2] > 0x47000 || !c.in_reach) {
                *seen = false;
                cr.remove_slot(slot);
            }
        }
    }

    /// The dino (0x52FA14 = `cr.boss.state`): in room 4, Buzz standing low enough starts it
    /// (list 5); after it the fight script runs (behaviour + 0x1C, facing freed); its routine
    /// ends the fight; 120 ticks later, token 4.
    fn dino(&mut self, world: &World, crew: Crew, cr: &mut Creatures) {
        let here = |p: &Player| world.room_at(p.pos) == Some(4);
        let near_by = cr.boss_in_reach(DINO.0);
        let b = &mut cr.boss;
        match b.state {
            0 => {
                let lead = crew.index(|p| p.on_floor && p.pos_obj()[1] >= -0x63B && here(p));
                if lead.is_some() && self.cutscene.is_none() && cr.slots.get(DINO.0).is_some_and(|c| c.id == 0x1A) {
                    self.actor = lead;
                    b.state = 1;
                    b.last = cr.slots[DINO.0].health;
                    self.talk(DINO.0, DINO.1, DINO_TEXT, None, None);
                }
            }
            1 => {
                if self.cutscene.is_none() {
                    b.state = 2;
                    let c = &mut cr.slots[DINO.0];
                    c.set_script(0x1C / 2);
                    c.rec.face = 0;
                }
            }
            2 => {
                self.boss_bar = Some(((cr.slots[DINO.0].health - 9) * 0x36 / 0x14).max(0));
                self.boss_hud = near_by && crew.any(here);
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

impl std::ops::Deref for Level7 {
    type Target = Common;
    fn deref(&self) -> &Common {
        &self.common
    }
}

impl std::ops::DerefMut for Level7 {
    fn deref_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl Script for Level7 {
    fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes) {
        self.hoop_box = boxes.boxes.first().map(|b| b.pos);
        self.crate_box = boxes.boxes.get(1).map(|b| b.pos);
        self.clock = self.clock.wrapping_add(1);
        let mut mates = std::mem::take(&mut self.mates);
        let mut team = Team { player, mates: &mut mates };
        self.balls(team.crew());
        self.wheels(world, specials);
        self.springs(specials, &mut team);
        self.hay_bale(world, specials, &mut team);
        self.skateboards(world, specials, &mut team);
        // 0x42261D: on the rocket boots he hops off whatever is at this height (the tops of the
        // ramps).
        for (_, player) in team.up() {
            if player.rocket > 0 && player.on_floor && (-0xCFFF..-0xC400).contains(&player.pos_obj()[1]) {
                player.start_jump(-0x780, JumpPhase::None);
            }
        }
        self.mates = mates;
        self.gate(world, specials);
    }

    fn step_creatures(&mut self, world: &World, specials: &mut Specials, player: &Player, cr: &mut Creatures, coins: i32) {
        self.boss_hud = false;
        // The paths, the second three held by their locks.
        let lists = std::mem::take(&mut self.common.story.lists);
        for (k, &(m, s, _, lock)) in PATHS.iter().enumerate() {
            if lock.is_some_and(|l| cr.slots.get(l).is_some_and(|c| c.health > 0)) {
                continue;
            }
            let mut flags = self.path_flags;
            let mut rand = || self.common.rand();
            self.paths[k].step(world, specials, m, s, &mut flags, &lists, &mut rand);
            self.path_flags = flags;
        }
        self.common.story.lists = lists;
        for (far, near) in FAR {
            if let Some(p) = specials.pos_obj(near) {
                specials.set_pos(far, p.map(|v| v >> 5));
            }
        }
        // The locks (from 0x421F39): only while his discs are out can they be hit; the laser
        // bounces off.
        let state = if cr.discs_out { 5 } else { 4 };
        for l in 7..=9 {
            if let Some(c) = cr.slots.get_mut(l).filter(|c| c.id == 30) {
                c.rec.state = state;
            }
        }
        let mates = std::mem::take(&mut self.mates);
        let crew = Crew { player, mates: &mates };
        // The dino's routine (0x420AF0) acts on 0x54DEA0 == 4: Buzz in its room.
        cr.boss.hud = crew.any(|p| world.room_at(p.pos) == Some(4));
        self.dino(world, crew, cr);
        if touched(cr, FINDER.0) && cr.sheep >= 0 {
            let at = cr.slots[FINDER.0].pos;
            self.sounds.push((0x76, at));
            if cr.sheep == 5 {
                self.talk(FINDER.0, FINDER.1, FINDER_THANKS, Some(1), None);
                cr.sheep = -1;
            } else {
                self.talk(FINDER.0, FINDER.1, FINDER_ASK, None, None);
            }
        }
        self.egg_challenge(world, crew, cr);
        self.mates = mates;
        self.hoops(cr);
        // 0x422604: this flying enemy stays no higher than where it started.
        if let Some(c) = cr.slots.get_mut(27).filter(|c| c.id != 0) {
            c.pos[1] = c.pos[1].max(c.home[1]);
        }
        if let Some(b) = self.crate_box {
            for slot in 0x13..=0x15 {
                clear_of_box(slot, b, cr);
            }
        }
        let list = if self.item < 1 { 2 } else { 10 };
        // Level 7's gift (0x503A31): the rocket boots.
        self.potato(cr, POTATO, list, POTATO_TEXTS, [0x600, 0xE00], 2);
        self.hamm(cr, HAMM.0, HAMM.1, Some([0xE10, 0x6E0]), 0, coins);
        self.hint_character(cr, HINT.0, HINT.1);
    }
}
