//! What every level's script shares (0x4A1A50 starts a level's script, 0x4A1B00 runs it each
//! frame): conversations and info scenes, the HUD counters scripts drive, token reveals,
//! sounds and particles they ask for, and the game's random stream. Each level's own script
//! (`level1`, …) implements [`Script`] and derefs to its [`Common`].
//!
//! Co-op (deviation): a script is given player 1; the others are in [`Common::mates`] while it
//! runs (none in single-player). What acts on whoever touches it goes through [`each`], what only
//! looks through [`everyone`], [`who`] or [`nearest`]; with no mates those are player 1 alone,
//! down or not (rules in "Co-op progress", docs/developing.md).

use crate::boxes::Boxes;
use crate::creatures::{Creatures, ParticleRequest};
use crate::cutscene::Cutscene;
use crate::formats::exe::Exe;
use crate::formats::leveldat::PointList;
use crate::game::{Player, World};
use crate::specials::Specials;

/// Texts and camera lists of the level's conversations (from toy2.exe and level.dat).
#[derive(Debug, Clone, Default)]
pub struct Story {
    pub texts: std::collections::HashMap<u32, String>,
    pub lists: std::collections::HashMap<i16, Vec<[i32; 3]>>,
    /// Hint texts' addresses, by token.
    pub hints: Vec<u32>,
    /// The info pickups' scenes (0x4025C0's table): pickup id, camera list, text address,
    /// Buzz's facing.
    pub infos: Vec<(u8, i16, u32, i32)>,
}

/// State and requests every level script has.
#[derive(Default)]
pub struct Common {
    /// A conversation or info scene in progress.
    pub cutscene: Option<Cutscene>,
    /// Who stands where at its start: Buzz and the character's slot (positions, facings).
    pub staging: Option<([[i32; 3]; 2], [i32; 2], usize)>,
    pub story: Story,
    /// Sounds at positions (object units).
    pub sounds: Vec<(u16, [i32; 3])>,
    /// Voice lines on Buzz's channel (0x49EA60) and sample slots at a position (0x4A3C80:
    /// slot, volume).
    pub voices: Vec<u16>,
    pub slots: Vec<(u16, i32, [i32; 3])>,
    /// Tokens handed over or shown (0x830CD0 per token).
    pub given: [bool; 5],
    /// Tokens to show now (0x4A0DB0 outside a conversation).
    pub reveals: Vec<usize>,
    /// Tokens to move (level units) or hide again this tick.
    pub token_moves: Vec<(usize, [i32; 3])>,
    pub hides: Vec<usize>,
    /// Tokens made untouchable (false: radius byte +0xD cleared) or touchable again (+0x28).
    pub token_touch: Vec<(usize, bool)>,
    /// The tokens Buzz has collected (bits, `0x52F0D7[level]`), set by the caller.
    pub tokens: u8,
    /// 0x830D48: the level's missing item (from 0x503A22; negative once Buzz has it, 0 once
    /// returned), and the abilities (0x52F2D8) Buzz has.
    pub item: i32,
    pub abilities: u8,
    /// HUD counters: the race state and laps (element 6), whether a boss bar shows
    /// (element 7) and its value (0x52B7E0, −1 = the creatures' own).
    pub race: i32,
    pub laps: i32,
    pub boss_hud: bool,
    pub boss_bar: Option<i32>,
    /// Particles the script makes: by type and mode (0x40FDF0) with a spin and a life, and
    /// fully specified (0x40FAE0).
    pub spawns: Vec<([i32; 3], u8, usize, i32, Option<i32>)>,
    /// Particles that settle on a floor the script picked: where, type, mode, spin, floor
    /// (object units).
    pub drops: Vec<([i32; 3], u8, usize, i32, i32)>,
    /// Balls that bounce on the ground, at height 0: where, type, mode and angle.
    pub balls: Vec<([i32; 3], u8, usize, i32)>,
    /// Fully specified particles (0x40FAE0) given their own life (+0x24).
    pub lasting: Vec<(ParticleRequest, i32)>,
    /// Particles by type and mode (0x40FDF0) then given a velocity (+0x0C, stored as is)
    /// and spin (+0x36): where, type, mode, velocity, spin.
    pub kicked: Vec<([i32; 3], u8, usize, [i32; 3], i32)>,
    /// The level's colours (0x54DD6C and its pair, 0x80 = normal), when the script sets them.
    pub ambient: Option<i32>,
    /// The camera (object units) and its yaw (0x52ADC0, +0x22), set by the caller.
    pub view: ([i32; 3], i32),
    /// Texture blits for this tick (0x49B260).
    pub tex_blits: Vec<crate::texanim::Blit>,
    /// Shadows a script draws itself, replaced each tick (0x54F098).
    pub shadows: Vec<crate::shadows::Shadow>,
    /// Flashes on Buzz (0x49EE50).
    pub lights: Vec<crate::lights::Flash>,
    /// Level 4's lamps' colour, 0 when they're out (0x52F7C8).
    pub lamp_tint: Option<[i32; 3]>,
    /// Lightning (levels 3 and 14: 0x52FFA8 / 0x52F708): ticks to the flash (first 200), then
    /// to the thunder (0x70) and where it rolls.
    pub flash: i32,
    pub thunder: i32,
    pub thunder_at: [i32; 3],
    /// It rains here, drawn with this sprite (0x44ED90's third argument).
    pub rain: Option<u8>,
    pub particles: Vec<ParticleRequest>,
    /// Reward sparkles to put out (0x49FAB0: index, group).
    pub put_out: Vec<(usize, usize)>,
    /// Ticks run, behind the every-n-ticks flags (0x4A2960).
    pub clock: u32,
    /// A look-at scene (0x4020F0): the camera at `from` looking at `at` (object units) for
    /// `ticks` (0x50A1F4) while play stands still.
    pub look: Option<Look>,
    /// The script counted the look-at down itself this tick (else the caller does).
    pub look_ticked: bool,
    /// The level is over (0x830CC4 = 1: the token screen).
    pub done: bool,
    /// Pickups (by index in list 63) to hide (false) or bring back (true).
    pub pickups: Vec<(usize, bool)>,
    /// Particle types whose live particles end now (the game sets their life to 1).
    pub pop: Vec<u8>,
    /// The challenge collectables Buzz has (0x830D4C), set by the caller; a request to zero
    /// it, and to show or hide the challenge's collectables.
    pub collected: i32,
    pub collect_reset: bool,
    pub show_collectables: Option<bool>,
    /// The characters' call timers, as 0x4A2080 sets them at the start: Hamm (0x830C98),
    /// the hint character (0x830CA4) and its next hint (0x830D24, −1 until first in play),
    /// the finder (0x830D40), Mr Potato Head (0x830D34).
    pub timers: Timers,
    /// The game's random bytes (`rand.dat`) and read position.
    pub(crate) random: Vec<u8>,
    pub(crate) rpos: usize,
    /// Co-op (deviation): the other players, lent by the caller while the script runs; empty in
    /// single-player.
    pub mates: Vec<Player>,
    /// Co-op: the hurts for them (which, angle, mode), as `Creatures::hurts` are player 1's.
    pub mate_hurts: Vec<(usize, i32, u32)>,
    /// Co-op: who last touched each creature (0: player 1, 1: the first partner), set by the
    /// caller.
    pub touchers: Vec<usize>,
    /// Co-op: who set off what the script does now, if it knows (the caller clears it each tick):
    /// a look-at or a talk nobody touched for is shown to them.
    pub actor: Option<usize>,
    /// Co-op: who is in the conversation, and who the look-at is shown to.
    pub speaker: usize,
    pub looker: usize,
}

impl Common {
    /// Gives the script the game's random bytes for its effects.
    pub fn set_random(&mut self, random: Vec<u8>) {
        self.random = random;
    }

    pub fn rand(&mut self) -> i32 {
        if self.random.is_empty() {
            return 0x80;
        }
        let b = self.random[self.rpos % self.random.len()];
        self.rpos = (self.rpos + 1) % 0x5DC.min(self.random.len());
        b as i32
    }

    /// Every `n` ticks (the flags 0x52F1C2–0x52F1CB of 0x4A2960).
    /// 0x42E790 / 0x41AA10: every 32–542 ticks a flash fades over 32 ticks (the level's colours
    /// from 0xDD back to 0x80), and thunder rolls 0–255 ticks later ahead of the camera.
    pub fn lightning(&mut self) {
        let t = self.flash - 1;
        let mut next = t;
        if t < 0x20 {
            if self.flash >= 0x20 {
                let delay = self.rand();
                let (at, yaw) = self.view;
                let u = yaw - 0x80 + self.rand();
                self.thunder = delay;
                self.thunder_at = [at[0] + (sin_table(u) * delay >> 5), at[1], at[2] + (sin_table(u + 0x400) * delay >> 5)];
            }
            if t < 0 {
                next = self.rand() * 2 + 0x20;
                self.ambient = Some(0x80);
            } else {
                self.ambient = Some(t * 3 + 0x80);
            }
        }
        self.flash = next;
        self.thunder -= 1;
        if self.thunder < 1 {
            self.thunder = 20000;
            self.sounds.push((0x70, self.thunder_at));
        }
    }

    /// Every 8 ticks a splash (0x1B, mode 2) at a random spot 3 × 0x4000 ahead of the camera:
    /// on the floor under it (level 14; level 5 also stopping at the water, and never under
    /// it), or at height 0 (level 3).
    pub fn rain_splash(&mut self, world: &World, flat: bool, water: Option<i32>) {
        if !self.every(8) {
            return;
        }
        let (cam, yaw) = self.view;
        let (s, c) = (sin_table(yaw) * 3, sin_table(yaw + 0x400) * 3);
        if flat {
            let r = (self.rand() - 0x80) * 0x100;
            self.rand();
            self.spawns.push(([cam[0] + s + r, 0, cam[2] + c + r], 0x1B, 2, 0, None));
            return;
        }
        if water.is_some_and(|w| w - cam[1] < 0) {
            return;
        }
        let (x, z) = ((self.rand() - 0x80) * 0x100 + cam[0] + s, (self.rand() - 0x80) * 0x100 + cam[2] + c);
        let Some(y) = world.floor_below(x as f32 / 32.0, z as f32 / 32.0, (cam[1] - 0x8000) as f32 / 32.0) else { return };
        let y = water.map_or((y * 32.0) as i32, |w| ((y * 32.0) as i32).min(w));
        if cam[1] < y {
            self.spawns.push(([x, y, z], 0x1B, 2, 0, None));
        }
    }

    pub fn every(&self, n: u32) -> bool {
        self.clock.is_multiple_of(n)
    }

    /// Loads conversation texts (exe addresses), the info-scene table (0x4025C0's argument)
    /// and every camera list.
    pub fn load_story(&mut self, exe: &Exe, lists: &[PointList], texts: &[u32], info_table: Option<u32>) {
        if let Some(table) = info_table {
            for k in 0..10 {
                let Ok(b) = exe.at(table + 16 * k, 16) else { break };
                let w = |i: usize| i32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
                if w(0) < 0 {
                    break;
                }
                self.story.infos.push((w(0) as u8, w(1) as i16, w(2) as u32, w(3)));
            }
        }
        let infos: Vec<u32> = self.story.infos.iter().map(|i| i.2).collect();
        let hints = self.story.hints.clone();
        for va in texts.iter().copied().chain(hints).chain(infos) {
            let mut s = Vec::new();
            while let Ok(b) = exe.at(va + s.len() as u32, 1) {
                if b[0] == 0 || s.len() > 400 {
                    break;
                }
                s.push(b[0]);
            }
            self.story.texts.insert(va, String::from_utf8_lossy(&s).into_owned());
        }
        for l in lists.iter().filter(|l| !l.points.is_empty()) {
            self.story.lists.insert(l.kind, l.points.clone());
        }
    }

    /// Starts a conversation (0x4027F0) on camera list `list` with `text` (an exe address).
    pub fn talk(&mut self, slot: usize, list: i16, text: u32, token: Option<usize>, facings: Option<[i32; 2]>) {
        // Only one at a time (0x4027F0 does nothing while 0x50A1F8 is set).
        if self.cutscene.is_some() {
            return;
        }
        let points = self.story.lists.get(&list).cloned().unwrap_or_default();
        let text = self.story.texts.get(&text).cloned().unwrap_or_default();
        let (c, at, f) = Cutscene::new(&points, &text, token);
        self.speaker = self.actor.or(self.touchers.get(slot).copied()).unwrap_or(0);
        self.staging = Some((at, facings.unwrap_or(f), slot));
        self.cutscene = Some(c);
    }

    /// 0x402610: touching an info pickup (id `id`) plays its scene: Buzz stands at the first
    /// point of its camera list facing the table's way while the text is shown. Nothing if
    /// the pickup has no scene or one is already running.
    pub fn info(&mut self, id: u8) -> bool {
        let Some(&(_, list, text, facing)) = self.story.infos.iter().find(|i| i.0 == id) else { return false };
        if self.cutscene.is_some() {
            return false;
        }
        self.talk(usize::MAX, list, text, None, Some([facing & 0xFFF, 0]));
        true
    }
}

/// Co-op: the players who are up, numbered (0: player 1); player 1 alone, up or down, in
/// single-player.
pub fn everyone<'a>(player: &'a Player, mates: &'a [Player]) -> impl Iterator<Item = (usize, &'a Player)> + Clone {
    std::iter::once((0, player)).chain(mates.iter().enumerate().map(|(n, p)| (n + 1, p))).filter(move |(_, p)| mates.is_empty() || p.health >= 0)
}

/// Co-op: the first player `f` holds for.
pub fn who(player: &Player, mates: &[Player], mut f: impl FnMut(&Player) -> bool) -> Option<usize> {
    everyone(player, mates).find(|(_, p)| f(p)).map(|(n, _)| n)
}

/// Co-op: player `n`.
pub fn nth<'a>(player: &'a Player, mates: &'a [Player], n: usize) -> &'a Player {
    n.checked_sub(1).and_then(|k| mates.get(k)).unwrap_or(player)
}

/// Co-op: the player nearest `at` (object units) who is up; player 1 in single-player.
pub fn nearest<'a>(player: &'a Player, mates: &'a [Player], at: [i32; 3]) -> (usize, &'a Player) {
    let d = |p: &Player| {
        let q = p.pos_obj();
        [0, 1, 2].map(|k| ((q[k] - at[k]) as i64).pow(2)).iter().sum::<i64>()
    };
    everyone(player, mates).min_by_key(|(_, p)| d(p)).unwrap_or((0, player))
}

/// Co-op: everyone in the level, for the parts of a script that act on one player: which one a
/// part is about is picked with [`Team::who`] or [`Team::near`], and is player 1 in single-player.
/// (A script takes `Common::mates` out for it, and puts them back.)
pub struct Team<'a> {
    pub player: &'a mut Player,
    pub mates: &'a mut [Player],
}

impl Team<'_> {
    pub fn crew(&self) -> Crew<'_> {
        Crew { player: self.player, mates: self.mates }
    }

    pub fn nth(&mut self, n: usize) -> &mut Player {
        match n.checked_sub(1) {
            Some(k) if k < self.mates.len() => &mut self.mates[k],
            _ => self.player,
        }
    }

    /// The first who is up and for whom `f` holds, else player 1.
    pub fn who(&mut self, f: impl FnMut(&Player) -> bool) -> &mut Player {
        let n = self.crew().index(f).unwrap_or(0);
        self.nth(n)
    }

    /// The nearest to `at` (object units).
    pub fn near(&mut self, at: [i32; 3]) -> &mut Player {
        let n = nearest(self.player, self.mates, at).0;
        self.nth(n)
    }

    /// Everyone, up or down (what a level keeps on each player: poles, water).
    pub fn all(&mut self) -> impl Iterator<Item = &mut Player> {
        std::iter::once(&mut *self.player).chain(self.mates.iter_mut())
    }

    /// Everyone who is up, numbered.
    pub fn up(&mut self) -> impl Iterator<Item = (usize, &mut Player)> {
        let alone = self.mates.is_empty();
        self.all().enumerate().filter(move |(_, p)| alone || p.health >= 0)
    }
}

/// [`Team`], only to look at.
#[derive(Clone, Copy)]
pub struct Crew<'a> {
    pub player: &'a Player,
    pub mates: &'a [Player],
}

impl<'a> Crew<'a> {
    pub fn index(self, f: impl FnMut(&Player) -> bool) -> Option<usize> {
        who(self.player, self.mates, f)
    }

    pub fn any(self, f: impl FnMut(&Player) -> bool) -> bool {
        self.index(f).is_some()
    }

    pub fn nth(self, n: usize) -> &'a Player {
        nth(self.player, self.mates, n)
    }

    pub fn who(self, f: impl FnMut(&Player) -> bool) -> &'a Player {
        self.nth(self.index(f).unwrap_or(0))
    }

    pub fn near(self, at: [i32; 3]) -> &'a Player {
        nearest(self.player, self.mates, at).1
    }

    /// The nearest to `at` of those for whom `f` holds, else the nearest of all.
    pub fn pick(self, at: [i32; 3], mut f: impl FnMut(&Player) -> bool) -> &'a Player {
        let away = |p: &Player| {
            let b = p.pos_obj();
            (0..3).map(|k| (b[k] - at[k]) as i64).map(|d| d * d).sum::<i64>()
        };
        self.up().map(|(_, p)| p).filter(|p| f(p)).min_by_key(|p| away(p)).unwrap_or_else(|| self.near(at))
    }

    /// Someone else each tick, for effects that show near a player.
    pub fn turn(self, clock: u32) -> &'a Player {
        let all = everyone(self.player, self.mates);
        let n = all.clone().count().max(1);
        all.map(|(_, p)| p).nth(clock as usize % n).unwrap_or(self.player)
    }

    pub fn up(self) -> impl Iterator<Item = (usize, &'a Player)> + Clone {
        everyone(self.player, self.mates)
    }

    /// Which player `p` is.
    pub fn number(self, p: &Player) -> usize {
        self.mates.iter().position(|q| std::ptr::eq(p, q)).map_or(0, |k| k + 1)
    }
}

/// Co-op: does `f` for each player who is up ([`everyone`]); `s.mates` is empty meanwhile.
pub fn each<S: std::ops::DerefMut<Target = Common>>(s: &mut S, player: &mut Player, mut f: impl FnMut(&mut S, usize, &mut Player)) {
    let mut mates = std::mem::take(&mut s.mates);
    if mates.is_empty() || player.health >= 0 {
        f(s, 0, player);
    }
    for (n, p) in mates.iter_mut().enumerate().filter(|(_, p)| p.health >= 0) {
        f(s, n + 1, p);
    }
    s.mates = mates;
}

impl Common {
    /// Co-op: whether player `n` is in a conversation or a scene (their buttons go to it).
    pub fn busy(&self, n: usize) -> bool {
        self.cutscene.is_some() && self.speaker == n || self.look.is_some() && self.looker == n
    }

    /// Co-op: whether anyone is in room `k`.
    pub fn inside(&self, world: &World, player: &Player, k: u8) -> bool {
        who(player, &self.mates, |p| world.room_at(p.pos) == Some(k)).is_some()
    }

    /// Co-op: hurts player `n` from the creatures' part of a script (player 1 through
    /// `Creatures::hurts`, as ever).
    pub fn hurt(&mut self, cr: &mut Creatures, n: usize, angle: i32, mode: u32) {
        match n.checked_sub(1) {
            None => cr.hurts.push((angle, mode)),
            Some(k) => self.mate_hurts.push((k, angle, mode)),
        }
    }
}

/// See [`Common::look`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub from: [i32; 3],
    pub at: [i32; 3],
    pub ticks: i32,
}

impl Common {
    /// 0x4020F0(target, ticks, distance): leaves first person and holds the camera
    /// `distance` × 0x400 out from `target` on Buzz's side, looking at it.
    pub fn look_at(&mut self, target: [i32; 3], buzz: [i32; 3], ticks: i32, distance: i32) {
        let a = crate::boxes::angle12((target[0] - buzz[0]) as f32, (target[2] - buzz[2]) as f32);
        let from = [target[0] + (sin_table(a - 0x800) >> 4) * distance, target[1], target[2] + (sin_table(a - 0x400) >> 4) * distance];
        self.look = Some(Look { from, at: target, ticks });
        self.looker = self.actor.unwrap_or(0);
    }

    /// The scene's remaining ticks (0x50A1F4), 0 without one.
    pub fn look_ticks(&self) -> i32 {
        self.look.map_or(0, |l| l.ticks)
    }

    /// 0x402A10's countdown: one tick of the scene, ending it at 0.
    pub fn tick_look(&mut self) {
        self.look_ticked = true;
        if let Some(l) = self.look.as_mut() {
            l.ticks -= 1;
            if l.ticks < 1 {
                self.look = None;
            }
        }
    }
}

/// A mover following a path program (0x48ACC0): the program (i16 words from the exe), where
/// it is in it, a wait count and the speed ramp (0 still, ramping up to 0x40, negative while
/// slowing for the next point).
#[derive(Debug, Clone, Default)]
pub struct PathRunner {
    pub program: Vec<i16>,
    pub pc: usize,
    wait: i32,
    ramp: i32,
}

impl PathRunner {
    /// Reads a program from the exe (it loops with command 0, so 256 words are plenty).
    pub fn load(exe: &Exe, va: u32) -> PathRunner {
        let program = (0..256).map_while(|k| exe.at(va + 2 * k, 2).ok().map(|b| i16::from_le_bytes([b[0], b[1]]))).collect();
        PathRunner { program, ..Default::default() }
    }

    /// One tick for mover `mover` carrying special `special`. Commands: 0 n — back n words;
    /// 1 dx dy dz speed — to the special's home plus (dx, dy, dz), easing in and out; 2 n — wait
    /// n ticks; 3 mask base — wait (r & mask) + base; 4 list point speed — to a level.dat
    /// point, easing; 6 / 7 mask — wait until the shared flags have / lack it; 8 / 9 mask —
    /// set / clear flags; 10 list point speed — to a point at a steady speed. Speeds are in
    /// level units a tick. The special is put where the mover is.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, world: &World, specials: &mut Specials, mover: i32, special: i32, flags: &mut u16, lists: &std::collections::HashMap<i16, Vec<[i32; 3]>>, rand: &mut dyn FnMut() -> i32) {
        let w = |k: usize| self.program.get(k).copied().unwrap_or(0) as i32;
        let at = self.pc;
        let here = || world.mover_pos(mover).map(|p| [p.x as i32, p.y as i32, p.z as i32]);
        match w(at) {
            0 => {
                self.pc = at.saturating_sub(w(at + 1) as usize);
                self.wait = 0;
            }
            1 | 4 | 10 => {
                let Some(cur) = here() else { return };
                specials.set_pos(special, cur);
                let (target, speed, len) = match w(at) {
                    1 => {
                        let h = specials.home_obj(special).unwrap_or_default();
                        ([(h[0] >> 5) + w(at + 1), (h[1] >> 5) + w(at + 2), (h[2] >> 5) + w(at + 3)], w(at + 4), 5)
                    }
                    k => {
                        let p = lists.get(&(w(at + 1) as i16)).and_then(|l| l.get(w(at + 2) as usize)).copied().unwrap_or(cur);
                        (p, w(at + 3), if k == 4 { 4 } else { 4 })
                    }
                };
                let d = [0, 1, 2].map(|k| (cur[k] - target[k]).abs());
                let near = |r: i32| d.iter().all(|&v| v < r);
                let v = if w(at) == 10 {
                    if near(speed + 8) {
                        None
                    } else {
                        Some(speed)
                    }
                } else {
                    if near(speed * 4 + 0x30) && self.ramp > 0 {
                        self.ramp = -0x40;
                    }
                    if self.ramp < 0 {
                        self.ramp = (self.ramp + 2).min(0);
                    } else if self.ramp < 0x40 {
                        self.ramp += 2;
                    }
                    if self.ramp != 0 && !near(speed + 8) {
                        let s = if self.ramp < 0 {
                            (-self.ramp * speed) >> 6
                        } else if self.ramp < 0x40 {
                            (self.ramp * speed) >> 6
                        } else {
                            speed
                        };
                        Some(s.max(1))
                    } else {
                        None
                    }
                };
                match v {
                    Some(s) => {
                        let dir = glam::Vec3::new((target[0] - cur[0]) as f32, (target[1] - cur[1]) as f32, (target[2] - cur[2]) as f32).normalize_or_zero();
                        let step = dir * s as f32;
                        world.move_mover(mover, step);
                    }
                    None => {
                        self.ramp = 0;
                        self.wait = 0;
                        self.pc = at + len;
                    }
                }
            }
            2 => {
                if self.wait == 0 {
                    self.wait = w(at + 1);
                } else {
                    self.wait -= 1;
                    if self.wait < 1 {
                        self.wait = 0;
                        self.pc = at + 2;
                    }
                }
            }
            3 => {
                if self.wait == 0 {
                    self.wait = (w(at + 1) & rand()) + w(at + 2);
                } else {
                    self.wait -= 1;
                    if self.wait < 1 {
                        self.wait = 0;
                        self.pc = at + 3;
                    }
                }
            }
            6 if *flags & w(at + 1) as u16 != 0 => self.pc = at + 2,
            7 if *flags & w(at + 1) as u16 == 0 => self.pc = at + 2,
            8 => {
                *flags |= w(at + 1) as u16;
                self.pc = at + 2;
            }
            9 => {
                *flags &= !(w(at + 1) as u16);
                self.pc = at + 2;
            }
            _ => {}
        }
    }
}

/// See [`Common::timers`].
#[derive(Debug, Clone, Copy)]
pub struct Timers {
    pub hamm: i32,
    pub hint_call: i32,
    pub hint: i32,
    pub finder: i32,
    pub potato: i32,
}

impl Default for Timers {
    fn default() -> Timers {
        Timers { hamm: 200, hint_call: 100, hint: -1, finder: 0xFA, potato: 0x96 }
    }
}

/// Hamm's two lines (0x4A1CE0), the hint character's line once Buzz has every token.
pub const HAMM_THANKS: u32 = 0x502834;
pub const HAMM_ASK: u32 = 0x5027E0;
pub const ALL_TOKENS: u32 = 0x502868;

/// A slot's touch flag (0x200), taken. (Co-op: a character says nothing to a second player while
/// the first is in a conversation: the touch is dropped, and counts again once it's over.)
pub fn touched(cr: &mut Creatures, slot: usize) -> bool {
    let engaged = cr.engaged;
    cr.slots.get_mut(slot).filter(|c| c.id != 0 && c.flags & 0x200 != 0).map(|c| c.flags &= !0x200).is_some() && !engaged
}

impl Common {
    fn in_view(cr: &Creatures, slot: usize) -> Option<[i32; 3]> {
        cr.slots.get(slot).filter(|c| c.id != 0 && c.active && c.in_reach).map(|c| c.pos)
    }

    /// 0x4A1CE0(slot, list, Buzz's facing, Hamm's, token): until his token is given, Hamm
    /// calls (sample 72) every 2r + 0xF0 ticks in view; touched, with 50 coins or more he
    /// hands it over (sample 74, "well done buzz…"), else he asks for them (sample 73).
    pub fn hamm(&mut self, cr: &mut Creatures, slot: usize, list: i16, facings: Option<[i32; 2]>, token: usize, coins: i32) {
        let given = self.given.get(token).copied().unwrap_or(true);
        if !given && self.cutscene.is_none() && let Some(pos) = Self::in_view(cr, slot) {
            self.timers.hamm -= 1;
            if self.timers.hamm < 0 {
                self.timers.hamm = self.rand() * 2 + 0xF0;
                self.slots.push((72, 128, pos));
            }
        }
        let pos = cr.slots.get(slot).map_or([0; 3], |c| c.pos);
        if touched(cr, slot) && !given {
            if coins > 0x31 {
                self.slots.push((74, 128, pos));
                self.talk(slot, list, HAMM_THANKS, Some(token), facings.map(|f| f.map(|a| a & 0xFFF)));
            } else {
                self.slots.push((73, 128, pos));
                self.talk(slot, list, HAMM_ASK, None, facings.map(|f| f.map(|a| a & 0xFFF)));
            }
        }
    }

    /// 0x4A1E60(slot, list, hints): the hint character. In view, he calls now and then (slot
    /// 70); touched, he gives the hint for the next token Buzz hasn't got (slot 71), starting
    /// from a random one, or says Buzz has them all. Hints come from `story.hints`.
    pub fn hint_character(&mut self, cr: &mut Creatures, slot: usize, list: i16) {
        let talking = self.cutscene.is_some();
        let Some(pos) = Self::in_view(cr, slot) else { return };
        let touched = touched(cr, slot);
        if self.timers.hint == -1 {
            self.timers.hint = self.rand() & 3;
        }
        if !talking {
            self.timers.hint_call -= 1;
            if self.timers.hint_call < 0 {
                self.timers.hint_call = self.rand() * 2 + 0xF0;
                self.slots.push((70, 128, pos));
            }
        }
        if !touched || talking {
            return;
        }
        let text = if self.tokens & 0x1F != 0x1F {
            self.slots.push((71, 128, pos));
            let t = &mut self.timers.hint;
            while self.tokens >> *t & 1 != 0 {
                *t += 1;
                if *t > 4 {
                    *t = 0;
                }
            }
            *t += 1;
            let k = *t as usize - 1;
            if *t > 4 {
                *t = 0;
            }
            self.story.hints.get(k).copied().unwrap_or(ALL_TOKENS)
        } else {
            ALL_TOKENS
        };
        self.talk(slot, list, text, None, None);
    }

    /// 0x4A26F0(slot, sound): a character calling out every 2r + 0xF0 ticks in view, while
    /// its challenge is open (`open`).
    pub fn call(&mut self, cr: &Creatures, slot: usize, sound: u16, open: bool) {
        if !open || self.cutscene.is_some() {
            return;
        }
        let Some(pos) = Self::in_view(cr, slot) else { return };
        self.timers.finder -= 1;
        if self.timers.finder < 0 {
            self.timers.finder = self.rand() * 2 + 0xF0;
            self.sounds.push((sound, pos));
        }
    }

    /// A "find my five …" character (inline in the level scripts): touched while the count
    /// (0x52B7D8) is open, with all five found he thanks Buzz (voice 0xB4, `thanks`, the
    /// token) and the count closes (−1); otherwise he asks (voice 0xB3, `ask`).
    pub fn finder(&mut self, cr: &mut Creatures, slot: usize, list: i16, ask: u32, thanks: u32, facings: Option<[i32; 2]>, token: usize) {
        if !touched(cr, slot) || cr.sheep < 0 {
            return;
        }
        if cr.sheep == 5 {
            self.voices.push(0xB4);
            self.talk(slot, list, thanks, Some(token), facings);
            cr.sheep = -1;
        } else {
            self.voices.push(0xB3);
            self.talk(slot, list, ask, None, facings);
        }
    }

    /// 0x4A2480(slot, list, ask, thanks, after, facings): Mr Potato Head. He calls (slot 75)
    /// in view; touched: the item still lost → he asks (slot 76); found (`item` < 0) → he
    /// takes it (slot 77), thanks Buzz and gives the level's ability (`gift`, 0x503A23);
    /// after that, his last line.
    pub fn potato(&mut self, cr: &mut Creatures, slot: usize, list: i16, texts: [u32; 3], facings: [i32; 2], gift: u8) {
        if self.cutscene.is_none() && let Some(pos) = Self::in_view(cr, slot) {
            self.timers.potato -= 1;
            if self.timers.potato < 0 {
                self.timers.potato = self.rand() * 2 + 0xF0;
                self.slots.push((75, 128, pos));
            }
        }
        let pos = cr.slots.get(slot).map_or([0; 3], |c| c.pos);
        if !touched(cr, slot) {
            return;
        }
        let f = Some(facings);
        match self.item.signum() {
            0 => self.talk(slot, list, texts[2], None, f),
            1 => {
                self.talk(slot, list, texts[0], None, f);
                self.slots.push((76, 128, pos));
            }
            _ => {
                self.slots.push((77, 128, pos));
                self.talk(slot, list, texts[1], None, f);
                self.item = 0;
                self.abilities |= gift;
            }
        }
    }
}

/// 0x49EC00's state for one tilting mover: swing speed and tilt about Z (mover-table units,
/// 0x4000 a turn).
#[derive(Debug, Clone, Copy, Default)]
pub struct Tilt {
    pub v: i32,
    pub z: i32,
}

impl Tilt {
    /// 0x49EC00(mover, special, v, mode, lo, hi, div) for a mover turned `yaw` (12-bit, set
    /// at the start by 0x488AA0). Buzz standing on it pushes the side he's on down, harder
    /// the further out he is and the harder he lands; off it, mode 1 drifts towards the
    /// positive tilt and mode 2 back towards level; mode 0 just slows. The swing slows by 2 a
    /// tick, the tilt changes by speed / `div`, and it bounces back from `lo` / `hi` (× 4)
    /// with three quarters of its speed. The special follows; Buzz on it turns with it.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, mates: &[Player], mover: i32, special: i32, yaw: i32, mode: u8, lo: i32, hi: i32, div: i32) {
        // 0x49EC00 leaves the mover Buzz is climbing onto alone, its swing stopped.
        if player.mantle_mover == Some(mover) || mates.iter().any(|p| p.mantle_mover == Some(mover)) {
            self.v = 0;
            return;
        }
        let mut v = self.v;
        let on = |player: &Player| player.on_floor && player.floor_mover.is_some_and(|(m, _)| m == mover);
        let riding = on(player);
        let before = [0, yaw, self.z >> 2];
        // (Co-op: everyone on it pushes. Its turning carries the others in their own ticks.)
        let riders: Vec<&Player> = std::iter::once(&*player).chain(mates).filter(|p| on(p)).collect();
        for player in &riders {
            let Some(p) = specials.pos_obj(special) else { return };
            let b = player.pos_obj();
            // Along the plank (the mover's yaw), and the distance from its pivot.
            let (s, c) = (sin_table(yaw - 0x800) >> 2, sin_table(yaw + 0x400) >> 2);
            let along = (((b[2] - p[2]) >> 5) * s + ((b[0] - p[0]) >> 5) * c) / 0x1000;
            let dy = (b[1] - p[1]) >> 5;
            let d = (((dy * dy + along * along) as f64).sqrt() as i32) >> 5;
            let push = ((player.fall_speed * d >> 9) + d) / 2;
            v += if along > 0 { push } else { -push };
        }
        if !riders.is_empty() {
        } else if mode == 1 {
            v += 4;
        } else if mode == 2 && self.z.abs() > 8 {
            v += if self.z < 0 { 3 } else { -3 };
        }
        if v > 0 {
            v = (v - 2).max(0);
        } else if v < 0 {
            v = (v + 2).min(0);
        }
        self.z += v / div;
        if self.z < lo * 4 {
            v = (v * 3 / 4).abs();
            self.z = lo * 4;
        } else if self.z > hi * 4 {
            v = -(v * 3 / 4).abs();
            self.z = hi * 4;
        }
        self.v = v;
        // Was the plank at or below his feet, under him, before this turn?
        let under = {
            let p = player.pos;
            world.floor_below_obj(p.x, p.z, p.y - 400.0).is_some_and(|(y, m)| m == Some(mover) && y >= p.y - 30.0)
        };
        let a = [0, yaw, self.z >> 2];
        world.turn_mover(mover, a);
        world.carries(mover);
        specials.set_angles(special, a);
        if riding && a != before {
            player.pos = world.ride_turn(mover, before, a, player.pos);
        } else if a != before && under && !player.on_floor {
            // Not riding (say a moment off it as it bounced at its stop): if the plank came up
            // past his feet, lift him back on top rather than let it pass through him.
            let p = player.pos;
            if let Some((y, Some(m))) = world.floor_below_obj(p.x, p.z, p.y - 400.0)
                && m == mover
                && y < p.y - 30.0
            {
                player.pos.y = y;
                player.vel[1] = player.vel[1].min(0);
            }
        }
    }
}

/// A level's own script.
pub trait Script: std::ops::DerefMut<Target = Common> {
    /// The part of the frame script that runs just before Buzz moves (with the boxes).
    fn step(&mut self, world: &World, specials: &mut Specials, player: &mut Player, boxes: &Boxes);
    /// The part that runs after the creatures' update. `coins` is Buzz's count.
    fn step_creatures(&mut self, world: &World, specials: &mut Specials, player: &Player, cr: &mut Creatures, coins: i32);
    /// Co-op (deviation): what of the frame script acts on another player after each of their
    /// ticks (what `step` does to them it does through [`each`]).
    fn step_partner(&mut self, _world: &World, _specials: &mut Specials, _partner: &mut Player) {}
}

/// Sine table value (round(16384 · sin)) of a 12-bit angle, as 0x4FE788 holds it.
pub fn sin_table(a: i32) -> i32 {
    ((a & 0xFFF) as f64 / 4096.0 * std::f64::consts::TAU).sin().mul_add(16384.0, 0.0).round() as i32
}

/// Within `r` (in 256-object-unit steps) of `q` (0x49F400).
pub fn near(p: [i32; 3], q: [i32; 3], r: i32) -> bool {
    let d = [0, 1, 2].map(|k| (p[k] - q[k]) >> 8);
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < r * r
}

/// 0x49F400's own return: the squared distance in 256s plus one when within `r`, else None.
pub fn near_sq(p: [i32; 3], q: [i32; 3], r: i32) -> Option<i32> {
    let d = [0, 1, 2].map(|k| (p[k] - q[k]) >> 8);
    let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    (d2 < r * r).then_some(d2 + 1)
}

/// Within `r` of `q` across the ground, ignoring height (0x49F3C0).
pub fn near_xz(p: [i32; 3], q: [i32; 3], r: i32) -> bool {
    let (dx, dz) = ((p[0] - q[0]) >> 8, (p[2] - q[2]) >> 8);
    dx * dx + dz * dz < r * r
}

/// The script for level `level` (1-based), set up as its start-up function does.
pub fn for_level(level: usize, world: &World, specials: &mut Specials, exe: Option<&Exe>, lists: &[PointList], random: Option<Vec<u8>>) -> Option<Box<dyn Script>> {
    let mut s: Box<dyn Script> = match level {
        1 => {
            let mut l = crate::level1::Level1::new(world, specials);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        3 => Box::new(crate::level3::Level3::new(specials)),
        6 => Box::new(crate::level6::Level6::new()),
        9 => Box::new(crate::level9::Level9::new()),
        11 => Box::new(crate::level11::Level11::new(world, specials, lists, exe)),
        12 => Box::new(crate::level12::Level12::default()),
        14 => Box::new(crate::level14::Level14::new(specials, exe, lists)),
        15 => Box::new(crate::level15::Level15::new(specials)),
        13 => Box::new(crate::level13::Level13::new(world, specials, lists, exe)),
        10 => {
            // 0x488E10: on level 10 every mover stands still while Buzz climbs onto one.
            world.hold_all.set(true);
            let mut l = crate::level10::Level10::new(exe);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        8 => {
            let mut l = crate::level8::Level8::new();
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        7 => {
            let mut l = crate::level7::Level7::new(world, specials, exe);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        5 => {
            let mut l = crate::level5::Level5::new(specials, world);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        4 => {
            let mut l = crate::level4::Level4::new(world, specials, exe);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        2 => {
            let mut l = crate::level2::Level2::new(world, specials);
            if let Some(e) = exe {
                l.set_story(e, lists);
            }
            Box::new(l)
        }
        _ => return None,
    };
    if let Some(r) = random {
        s.set_random(r);
    }
    Some(s)
}
