//! Local co-op (deviation: not in the original; see "Co-op" in docs/developing.md).
//!
//! Player 1 is the viewer's own `Player`, run exactly as in single-player. Each further player
//! is a [`Partner`] here: its `Player`, the input it is driven by and its own follow camera. A
//! partner runs as many ticks as player 1's update ran, straight after it, so all players move
//! on the same game ticks. Game state stays apart from devices and drawing: the viewer turns
//! keys or a controller into [`Buttons`], and draws what is here.
//!
//! What the other players share is kept where it already was: pickups count in
//! `pickups::Pickups` whoever collects them (`Pickups::collect_at`), and creatures target the
//! nearest player who is up (`creatures::nearest_up`). Level scripts are lent the other players
//! while they run (`script::Common::mates`).

use crate::camera::Camera;
use crate::game::{self, Input, Player, World};
use glam::Vec3;

/// One player's buttons this update, from whichever device they use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// Cross.
    pub jump: bool,
    /// Circle: spin on the ground, stomp in the air (held: charge).
    pub attack: bool,
    /// Square: the laser (held: charge).
    pub fire: bool,
    /// A controller's left stick (−0x8000..0x7FFF, up positive); it wins over the directions
    /// past its dead zone, as for player 1.
    pub stick: [i32; 2],
    /// Held for [`WARP_TICKS`]: warp to the partner.
    pub warp: bool,
    /// L1: into first person and out of it.
    pub look: bool,
    /// R1: in first person, the next target, and held, locked on it.
    pub lock: bool,
}

impl Buttons {
    /// The d-pad bits (`game::pad`).
    pub fn dpad(&self) -> u8 {
        [(self.up, game::pad::UP), (self.down, game::pad::DOWN), (self.left, game::pad::LEFT), (self.right, game::pad::RIGHT)]
            .iter()
            .filter(|(on, _)| *on)
            .fold(0, |a, (_, b)| a | b)
    }
}

/// Turns a player's held buttons into their `Input`, with presses as edges (the viewer keeps
/// player 1's the same way).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seat {
    held: Buttons,
}

impl Seat {
    /// `camera_to_player`: the angle from that player's camera to them (12-bit), which the
    /// directions are relative to, as for player 1's keyboard (0x433F40).
    pub fn input(&mut self, b: Buttons, camera_to_player: i32) -> Input {
        let was = std::mem::replace(&mut self.held, b);
        let heading = game::stick_heading(b.stick, camera_to_player).or_else(|| game::dpad_heading(b.dpad(), camera_to_player).map(|a| (a, 0x4000)));
        let move_xz = heading.map_or([0.0; 2], |(a, strength)| {
            let r = a as f32 / 4096.0 * std::f32::consts::TAU;
            let m = strength as f32 / 16384.0;
            [r.sin() * m, r.cos() * m]
        });
        Input {
            move_xz,
            jump: b.jump && !was.jump,
            jump_held: b.jump,
            stomp: b.attack && !was.attack,
            stomp_held: b.attack,
            fire: b.fire && !was.fire,
            fire_held: b.fire,
            look: b.look && !was.look,
            dpad: b.dpad(),
        }
    }
}

/// A player after the first.
#[derive(Clone, Debug)]
pub struct Partner {
    pub player: Player,
    pub seat: Seat,
    pub camera: Camera,
    /// Where they were before the last update's final tick, for drawing between ticks.
    pub before: Vec3,
    pub facing_before: i32,
    /// Their character can't fire or go into first person (a play-as without the laser or a
    /// weapon), as for player 1.
    pub no_fire: bool,
    /// How long they have held warp.
    pub warp: WarpHold,
    /// Their speed after their last tick, to tell when something threw them since.
    vel: [i32; 3],
}

impl Partner {
    /// Stands a new player at `pos` (level units) facing `facing`.
    pub fn new(pos: Vec3, facing: i32) -> Partner {
        let mut player = Player::new(pos);
        player.set_facing(facing & 0xFFF);
        let camera = Camera::new(&player);
        let facing_before = player.facing;
        Partner { player, seat: Seat::default(), camera, before: pos, facing_before, no_fire: false, warp: WarpHold::default(), vel: [0; 3] }
    }

    /// Runs `ticks` ticks (as many as player 1's update just ran) with `buttons`, the camera
    /// following after each tick.
    /// True if warp has been held for a second in these ticks (the caller warps them).
    pub fn step(&mut self, world: &World, buttons: Buttons, ticks: u32) -> bool {
        self.step_with(world, buttons, ticks, &mut |_| {})
    }

    /// [`Partner::step`], with `after` run on them after each tick (the level script's
    /// partner hook).
    pub fn step_with(&mut self, world: &World, buttons: Buttons, ticks: u32, after: &mut dyn FnMut(&mut Player)) -> bool {
        self.step_scene(world, buttons, ticks, false, &mut |_, _| {}, after)
    }

    /// [`Partner::step_with`], with `before` run in each tick just before they move (pushing
    /// boxes), and `busy` in a conversation or a scene of their own: their buttons do nothing.
    pub fn step_scene(&mut self, world: &World, buttons: Buttons, ticks: u32, busy: bool, before: &mut dyn FnMut(&mut Player, &World), after: &mut dyn FnMut(&mut Player)) -> bool {
        // (A press waits for a frame that runs a tick, so a fast frame can't swallow it.)
        if ticks == 0 {
            return false;
        }
        let to = self.camera.yaw & 0xFFF;
        let mut first = self.seat.input(buttons, to);
        if busy {
            first = Input::default();
        }
        if self.no_fire {
            (first.fire, first.fire_held, first.look) = (false, false, false);
        }
        first.look &= self.player.first_person == 0;
        // Presses count once: the ticks after the first see only what is held.
        let rest = Input { jump: false, stomp: false, fire: false, look: false, ..first };
        let mut warp = false;
        for t in 0..ticks {
            warp |= self.warp.tick(buttons.warp && !busy);
            // The movers move as they did in player 1's tick, and carry them.
            world.replay_motion(t as usize);
            self.before = self.player.pos;
            self.facing_before = self.player.facing;
            // Thrown (a spring, a trampoline) since their last tick: it moves them at that speed in
            // this one, as it does player 1, whose tick the script runs inside of.
            let mut thrown = (self.player.vel[1] < self.vel[1] - 0x200).then_some(self.player.vel);
            self.player.run_ticks(world, if t == 0 { first } else { rest }, 1, &mut |p, w| {
                before(p, w);
                w.ride(p);
                if let Some(v) = thrown.take() {
                    p.vel = v;
                }
            });
            self.vel = self.player.vel;
            after(&mut self.player);
            // In first person the view is their eyes' (`look`), as for player 1.
            if self.player.first_person != 0 {
                continue;
            }
            self.camera.tick(&self.player, world);
            let turn = std::mem::take(&mut self.camera.turn_buzz);
            if turn != 0 {
                self.player.set_facing((self.player.facing + turn) & 0xFFF);
            }
        }
        warp
    }
}

/// Where a new partner stands: beside player 1 (to their right, two body widths away).
pub fn beside(p1: &Player) -> (Vec3, i32) {
    let a = p1.facing as f32 / 4096.0 * std::f32::consts::TAU;
    let right = Vec3::new(a.cos(), 0.0, -a.sin());
    (p1.pos + right * 6.0, p1.facing)
}

/// Ticks warp is held before it works (1 s).
pub const WARP_TICKS: u32 = 60;

/// A player holding warp (the owner's rule: hold for 1 s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WarpHold {
    ticks: u32,
    done: bool,
}

impl WarpHold {
    /// One tick with warp `held`; true once it has been held for a second, until it is let go or
    /// has worked (`done`). So a hold that is up while the partner is in the air waits for them
    /// to land.
    pub fn tick(&mut self, held: bool) -> bool {
        if !held {
            *self = WarpHold::default();
            return false;
        }
        self.ticks = self.ticks.saturating_add(1);
        self.ticks >= WARP_TICKS && !self.done
    }

    /// This hold has warped them: no more until it is let go.
    pub fn done(&mut self) {
        self.done = true;
    }
}

/// Whether a player is down: dead, with the death countdown over, waiting to come back.
pub fn down(p: &Player) -> bool {
    p.health < 0 && p.dying == 0
}

/// The players this far apart (level units) are told they can warp; near again, they can be
/// told anew.
pub const APART: f32 = 6000.0;
pub const TOGETHER: f32 = 3000.0;
/// How long they are told (5 s).
pub const PROMPT_TICKS: u32 = 300;

/// The on-screen reminder that a player can warp to their partner: the whole time the partner
/// is in a boss fight they could join, and for a while each time the two get far apart. Once
/// they've reached the boss or the partner they're in the fight, until they're far from both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WarpPrompt {
    left: u32,
    told: bool,
    fight: bool,
    joined: bool,
}

impl WarpPrompt {
    /// One tick: how far the partner is, whether warping to them would work now, and how far
    /// the boss is while a fight is on.
    pub fn tick(&mut self, distance: f32, can: bool, boss: Option<f32>) {
        self.joined = boss.is_some_and(|b| {
            let d = b.min(distance);
            d < TOGETHER || self.joined && d <= APART
        });
        self.fight = can && boss.is_some() && !self.joined;
        self.left = self.left.saturating_sub(1);
        if distance < TOGETHER {
            *self = WarpPrompt { fight: self.fight, joined: self.joined, ..WarpPrompt::default() };
        } else if can && !self.told && distance > APART {
            self.told = true;
            self.left = PROMPT_TICKS;
        }
        if !can || self.joined {
            self.left = 0;
        }
    }

    /// What to say: `Some(true)` to join a fight, `Some(false)` to warp over.
    pub fn show(&self) -> Option<bool> {
        if self.fight { Some(true) } else { (self.left > 0).then_some(false) }
    }
}

/// Where a player can come back or warp to: beside `partner` (as [`beside`]), if the partner
/// is alive and standing on solid ground.
pub fn landing(partner: &Player) -> Option<(Vec3, i32)> {
    (partner.health >= 0 && partner.dying == 0 && partner.on_floor).then(|| beside(partner))
}

/// A down player (`down`) comes back beside their partner if the shared pool `lives` has one
/// to give; else None: they stay out until the partner picks one up or lands.
pub fn revive(partner: &Player, lives: i32) -> Option<(Vec3, i32)> {
    if lives > 0 { landing(partner) } else { None }
}

impl Partner {
    /// After they were moved (a warp, coming back): no blend from where they
    /// were, and their camera starts again behind them at the same distance.
    pub fn placed(&mut self) {
        self.before = self.player.pos;
        self.facing_before = self.player.facing;
        let d = self.camera.target_distance;
        self.camera = Camera::new(&self.player);
        self.camera.target_distance = d;
    }
}

/// Where a player brought to `to` stands: on the ground beside them if they are on it, else
/// beside them in the air.
pub fn beside_somehow(to: &Player) -> (Vec3, i32) {
    landing(to).unwrap_or_else(|| beside(to))
}

/// Moves `p` to `at` facing `facing` (a warp): standing, still, nothing carried on.
pub fn put(p: &mut Player, at: Vec3, facing: i32) {
    p.pos = at;
    p.vel = [0; 3];
    p.set_facing(facing & 0xFFF);
}

/// A device that can claim a seat in the [`Lobby`]: player 1's keys, player 2's keys, or a
/// controller (`controller(n)`, in the order they are read).
pub type Device = u8;
pub const KEYS_1: Device = 0;
pub const KEYS_2: Device = 1;
pub fn controller(n: usize) -> Device {
    2 + n.min(250) as u8
}

/// The buttons the character select reads from each device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyButton {
    /// Cross: join, then ready.
    Join,
    Left,
    Right,
    /// Circle (spin): not ready, then leave the seat; with nobody seated, back to the menu.
    Back,
    /// Up or down: switch the split screen between stacked and side by side (the front end
    /// handles it; seats don't change).
    Split,
    /// Escape: back to the menu, whoever is seated.
    Quit,
}

/// One player's seat at the character select.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub device: Option<Device>,
    /// The character, an index into the viewer's list (0: Buzz).
    pub pick: usize,
    pub ready: bool,
}

/// What a press at the character select led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyOutcome {
    Wait,
    /// Both seats are taken and ready.
    Start,
    /// Back pressed with nobody seated, or Escape.
    Leave,
}

/// The character select (deviation, co-op): each player claims a seat with a device by
/// pressing jump on it, picks a character with left and right, and presses jump again when
/// ready. Keys join their own seat (player 1's keys seat 1, player 2's keys seat 2); a
/// controller takes the first free seat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lobby {
    pub places: [Place; 2],
    /// How many characters there are to pick from (at least Buzz).
    pub count: usize,
}

impl Lobby {
    /// `picks`: the characters chosen last time, kept if still in range.
    pub fn new(count: usize, picks: [usize; 2]) -> Lobby {
        let count = count.max(1);
        let places = picks.map(|p| Place { device: None, pick: if p < count { p } else { 0 }, ready: false });
        Lobby { places, count }
    }

    fn seat_of(&self, d: Device) -> Option<usize> {
        self.places.iter().position(|p| p.device == Some(d))
    }

    pub fn press(&mut self, d: Device, b: LobbyButton) -> LobbyOutcome {
        if b == LobbyButton::Quit {
            return LobbyOutcome::Leave;
        }
        let Some(k) = self.seat_of(d) else {
            match b {
                LobbyButton::Join => {
                    let free = match d {
                        KEYS_1 => (self.places[0].device.is_none()).then_some(0),
                        KEYS_2 => (self.places[1].device.is_none()).then_some(1),
                        _ => self.places.iter().position(|p| p.device.is_none()),
                    };
                    if let Some(k) = free {
                        self.places[k].device = Some(d);
                        self.places[k].ready = false;
                    }
                }
                LobbyButton::Back if self.places.iter().all(|p| p.device.is_none()) => return LobbyOutcome::Leave,
                _ => {}
            }
            return LobbyOutcome::Wait;
        };
        let n = self.count;
        let p = &mut self.places[k];
        match b {
            LobbyButton::Join => p.ready = true,
            LobbyButton::Left if !p.ready => p.pick = (p.pick + n - 1) % n,
            LobbyButton::Right if !p.ready => p.pick = (p.pick + 1) % n,
            LobbyButton::Back if p.ready => p.ready = false,
            LobbyButton::Back => *p = Place { device: None, ..*p },
            _ => {}
        }
        if self.places.iter().all(|p| p.device.is_some() && p.ready) { LobbyOutcome::Start } else { LobbyOutcome::Wait }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickups::{Kind, Pickup, Pickups};

    /// Two controllers join in turn, pick and ready up; the game starts only when both are.
    #[test]
    fn two_controllers_claim_seats_pick_and_start() {
        use LobbyButton::*;
        let mut l = Lobby::new(2, [0, 0]);
        let (a, b) = (controller(0), controller(1));
        assert_eq!(l.press(b, Join), LobbyOutcome::Wait);
        assert_eq!(l.places[0].device, Some(b), "the first to press takes seat 1");
        l.press(a, Join);
        assert_eq!(l.places[1].device, Some(a));
        l.press(a, Right);
        assert_eq!(l.places[1].pick, 1);
        l.press(a, Right);
        assert_eq!(l.places[1].pick, 0, "the list wraps");
        l.press(a, Left);
        assert_eq!(l.press(a, Join), LobbyOutcome::Wait, "seat 1 isn't ready");
        l.press(a, Right);
        assert_eq!(l.places[1].pick, 1, "a ready player's pick is fixed");
        assert_eq!(l.press(b, Join), LobbyOutcome::Start);
    }

    /// Keys join their own seat; back un-readies, then leaves, then (with nobody seated) quits.
    #[test]
    fn keys_join_their_own_seat_and_back_steps_out() {
        use LobbyButton::*;
        let mut l = Lobby::new(1, [3, 0]);
        assert_eq!(l.places[0].pick, 0, "a pick out of range goes back to Buzz");
        l.press(KEYS_2, Join);
        assert_eq!((l.places[0].device, l.places[1].device), (None, Some(KEYS_2)));
        l.press(controller(0), Join);
        assert_eq!(l.places[0].device, Some(controller(0)));
        l.press(KEYS_1, Join);
        assert_eq!(l.places[0].device, Some(controller(0)), "a taken seat stays taken");
        l.press(KEYS_2, Join);
        assert!(l.places[1].ready);
        l.press(KEYS_2, Back);
        assert!(!l.places[1].ready && l.places[1].device.is_some());
        l.press(KEYS_2, Back);
        assert_eq!(l.places[1].device, None);
        assert_eq!(l.press(KEYS_2, Back), LobbyOutcome::Wait, "someone is still seated");
        l.press(controller(0), Back);
        assert_eq!(l.press(controller(0), Back), LobbyOutcome::Leave);
    }

    fn floor() -> World {
        let (a, b, c, d) = (Vec3::new(-9000.0, 0.0, -9000.0), Vec3::new(9000.0, 0.0, -9000.0), Vec3::new(9000.0, 0.0, 9000.0), Vec3::new(-9000.0, 0.0, 9000.0));
        World::from_triangles(vec![[a, b, c], [a, c, d]])
    }

    fn settle(p: &mut Partner, w: &World) {
        p.step(w, Buttons::default(), 60);
        assert!(p.player.on_floor);
    }

    #[test]
    fn a_partner_runs_and_jumps_from_its_own_buttons() {
        let w = floor();
        let mut p2 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        let start = p2.player.pos;
        for _ in 0..40 {
            p2.step(&w, Buttons { up: true, ..Default::default() }, 1);
        }
        let ran = (p2.player.pos - start).length();
        assert!(ran > 5.0, "ran {ran}");
        p2.step(&w, Buttons { up: true, jump: true, ..Default::default() }, 1);
        for _ in 0..8 {
            p2.step(&w, Buttons { up: true, jump: true, ..Default::default() }, 1);
        }
        assert!(!p2.player.on_floor && p2.player.pos.y < start.y - 1.0, "jumped: {:?}", p2.player.pos);
    }

    /// A press is one press however many ticks the update runs, as for player 1.
    #[test]
    fn a_held_jump_is_one_jump() {
        let w = floor();
        let mut p2 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        let mut landed = 0;
        let mut was = true;
        for _ in 0..300 {
            p2.step(&w, Buttons { jump: true, ..Default::default() }, 1);
            if p2.player.on_floor && !was {
                landed += 1;
            }
            was = p2.player.on_floor;
        }
        assert_eq!(landed, 1, "held jump lands once and stays down");
    }

    /// Two players, each driven by their own buttons, move independently and on the same ticks.
    #[test]
    fn two_players_move_apart_on_their_own_input() {
        let w = floor();
        let mut p1 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        let (at, facing) = beside(&p1.player);
        let mut p2 = Partner::new(at, facing);
        settle(&mut p1, &w);
        settle(&mut p2, &w);
        let (a, b) = (p1.player.pos, p2.player.pos);
        for _ in 0..60 {
            p1.step(&w, Buttons { left: true, ..Default::default() }, 1);
            p2.step(&w, Buttons::default(), 1);
        }
        assert!((p1.player.pos - a).length() > 5.0);
        assert!((p2.player.pos - b).length() < 0.01, "player 2 stood still");
    }

    /// A coin one player runs through counts once, in the shared count.
    #[test]
    fn either_player_collects_into_the_shared_count() {
        let w = floor();
        let mut p2 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        let mut pk = Pickups::build(1, &[], &[], None);
        // Player 1's camera is far away: the coin is near player 2's only.
        let far = [90000.0, 0.0, 90000.0];
        let ahead = p2.player.pos_obj();
        let pos = [ahead[0], ahead[1] - 0xE6, ahead[2] + 32 * 12];
        pk.items.push(Pickup { id: 0, kind: Kind::Coin, pos, radius: 0x10, floor: None, removed: false, scale: 1.0, spin: [0; 3], visible: false, falling: None, copy: None });
        let before = pk.coins;
        let mut got = 0;
        for _ in 0..60 {
            p2.step(&w, Buttons { up: true, ..Default::default() }, 1);
            pk.set_other_cameras(vec![p2.camera.position().to_array()]);
            pk.tick([0.0; 3], far);
            got += pk.collect_at(p2.player.pos.to_array()).len();
        }
        assert!(got >= 1 && pk.coins == before + 1, "coins {} → {}", before, pk.coins);
    }

    /// A character without the laser doesn't fire, whatever is pressed.
    #[test]
    fn a_partner_without_the_laser_does_not_fire() {
        let w = floor();
        let mut p2 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        p2.no_fire = true;
        for _ in 0..30 {
            p2.step(&w, Buttons { fire: true, ..Default::default() }, 1);
            assert_eq!(p2.player.laser, 0);
        }
        let mut p3 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p3, &w);
        let fired = (0..30).any(|_| {
            p3.step(&w, Buttons { fire: true, ..Default::default() }, 1);
            p3.player.laser != 0
        });
        assert!(fired, "with the laser, the same press fires");
    }

    /// The warp reminder: once each time they get far apart, for 5 s; all through a boss fight.
    #[test]
    fn the_warp_prompt_shows_when_apart_and_in_a_fight() {
        let mut w = WarpPrompt::default();
        w.tick(100.0, true, None);
        assert_eq!(w.show(), None);
        w.tick(APART + 1.0, true, None);
        assert_eq!(w.show(), Some(false));
        (0..PROMPT_TICKS).for_each(|_| w.tick(APART + 1.0, true, None));
        assert_eq!(w.show(), None, "not for ever");
        w.tick(APART - 500.0, true, None);
        w.tick(APART + 1.0, true, None);
        assert_eq!(w.show(), None, "nor again for going back and forth");
        w.tick(100.0, true, None);
        w.tick(APART + 1.0, true, None);
        assert_eq!(w.show(), Some(false));
        (0..1000).for_each(|_| w.tick(APART + 1.0, true, Some(APART + 1.0)));
        assert_eq!(w.show(), Some(true), "all through a fight");
        w.tick(APART + 1.0, false, Some(APART + 1.0));
        assert_eq!(w.show(), None, "not when it wouldn't work");
        for (to_partner, to_boss) in [(100.0, APART), (APART - 500.0, 100.0)] {
            w.tick(to_partner, true, Some(to_boss));
            assert_eq!(w.show(), None, "already in the fight");
            w.tick(APART - 500.0, true, Some(APART - 500.0));
            assert_eq!(w.show(), None, "still in it across the arena");
            w.tick(APART + 1.0, true, Some(APART + 1.0));
            assert_eq!(w.show(), Some(true), "far from it again");
        }
    }

    /// Warp works once a second of holding, and only to a partner standing on solid ground.
    #[test]
    fn warp_needs_a_second_and_a_partner_on_the_ground() {
        let mut h = WarpHold::default();
        let fired: Vec<bool> = (0..130).map(|_| h.tick(true)).collect();
        assert_eq!(fired.iter().position(|f| *f), Some(WARP_TICKS as usize - 1));
        assert!(fired[WARP_TICKS as usize..].iter().all(|f| *f), "it waits while held");
        h.done();
        assert!(!h.tick(true), "once a hold");
        assert!(!h.tick(false) && !(0..59).any(|_| h.tick(true)), "letting go starts again");
        let w = floor();
        let mut p1 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        assert!(landing(&p1.player).is_none(), "in the air");
        settle(&mut p1, &w);
        let (at, _) = landing(&p1.player).expect("on the ground");
        assert!((at - p1.player.pos).length() > 3.0, "beside, not on top");
        p1.player.health = -1;
        assert!(landing(&p1.player).is_none(), "not to a dead partner");
    }

    /// A down player comes back beside their partner while the shared pool has a life; with
    /// none, they stay out.
    #[test]
    fn a_down_player_comes_back_from_the_shared_pool() {
        let w = floor();
        let mut p1 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p1, &w);
        let mut p2 = Partner::new(Vec3::new(50.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        p2.player.health = -1;
        p2.player.dying = 0;
        assert!(down(&p2.player));
        assert!(revive(&p1.player, 0).is_none(), "the pool is empty");
        let (at, facing) = revive(&p1.player, 2).unwrap();
        p2.player.respawn(at, facing);
        assert!(!down(&p2.player) && (p2.player.pos - p1.player.pos).length() < 10.0);
    }

    /// A controller's stick moves a partner as the arrows do.
    #[test]
    fn a_partners_stick_moves_them() {
        let w = floor();
        let mut p2 = Partner::new(Vec3::new(0.0, -2.0, 0.0), 0);
        settle(&mut p2, &w);
        let start = p2.player.pos;
        for _ in 0..40 {
            p2.step(&w, Buttons { stick: [0, 0x7FFF], ..Default::default() }, 1);
        }
        assert!((p2.player.pos - start).length() > 5.0);
    }

    #[test]
    fn creatures_go_for_the_nearest_player() {
        use crate::creatures::nearest;
        let p1 = [0, 0, 0];
        assert_eq!(nearest(p1, &[], [500, 0, 0]), p1);
        assert_eq!(nearest(p1, &[[1000, 0, 0]], [800, 0, 0]), [1000, 0, 0]);
        assert_eq!(nearest(p1, &[[1000, 0, 0]], [500, 0, 0]), p1, "a tie goes to player 1");
    }
}
