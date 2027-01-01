//! Local co-op in the viewer (deviation; see "Co-op" in docs/developing.md): the players after
//! the first, and their devices. The game state of a player is `ts2::coop::Partner`; this only
//! turns their keys into its buttons.
//!
//! Player 2 plays on their own keys (by default the arrows to move, Numpad0 to jump, Numpad1 to
//! spin or stomp, Numpad2 to fire, Numpad3 held to warp to player 1, Numpad4 for first
//! person and Numpad6 to lock on in it; `coop-keys.txt` beside the saves rebinds them) or the controller they claimed. Level scripts are lent them
//! while they run (`with_mates`).

use std::collections::HashSet;
use ts2::coop::{Buttons, Partner};
use ts2::look::FirstPerson;
use winit::keyboard::KeyCode;

/// Player 2's keys (raw: player 1's bindings don't apply to them).
pub const P2_KEYS: [KeyCode; 10] =
    [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad6];

/// Player 2's key bindings: `coop-keys.txt` beside the saves, one key name a line in the order
/// of [`P2_KEYS`] (up, down, left, right, jump, spin, fire, warp, look, lock). Written with the
/// defaults the first time co-op starts, so it can be found and edited; an older, shorter file
/// keeps its rows, and the rest are on their default keys (or a free one, if a row has that).
pub fn load_binds() -> [KeyCode; 10] {
    let path = ts2::save::dir().join("coop-keys.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        let names: Vec<String> = P2_KEYS.iter().map(|k| format!("{k:?}")).collect();
        let _ = std::fs::create_dir_all(ts2::save::dir());
        let _ = std::fs::write(&path, names.join("\n") + "\n");
        return P2_KEYS;
    };
    read_binds(&text)
}

fn read_binds(text: &str) -> [KeyCode; 10] {
    let mut b = P2_KEYS;
    let mut rows = 0;
    for (k, line) in text.lines().enumerate().take(b.len()) {
        rows = k + 1;
        if let Some(code) = super::capture::key_code(line.trim()) {
            b[k] = code;
        }
    }
    for k in rows..b.len() {
        if b[..k].contains(&b[k]) {
            let spare = [KeyCode::Numpad5, KeyCode::Numpad7, KeyCode::Numpad8, KeyCode::Numpad9, KeyCode::Numpad4, KeyCode::Numpad6];
            b[k] = spare.into_iter().find(|s| !b.contains(s)).unwrap_or(b[k]);
        }
    }
    b
}

/// A key's name in the menu font's letters: "numpad 3", "g".
fn key_label(k: KeyCode) -> String {
    let s = format!("{k:?}");
    let s = s.strip_prefix("Key").or_else(|| s.strip_prefix("Digit")).unwrap_or(&s).to_string();
    let mut out = String::new();
    let mut last = ' ';
    for c in s.chars() {
        if !out.is_empty() && (c.is_uppercase() || (c.is_ascii_digit() && last.is_lowercase())) {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
        last = c;
    }
    out
}

pub struct Coop {
    pub partners: Vec<Partner>,
    /// Player 2's keys, as bound: row k acts as `P2_KEYS[k]`.
    pub binds: [KeyCode; 10],
    /// Player 2's controller (the second connected), after the last read.
    pub pad: super::gamepad::State,
    /// Player 2's keys held.
    pub keys: HashSet<KeyCode>,
    /// Each partner's HUD (its slides and clocks) and the lives, health and coins it last
    /// showed.
    pub huds: Vec<(ts2::hud::Hud, [i32; 3])>,
    /// Each partner's drawn camera before and after the last tick, blended as player 1's.
    pub views: Vec<(super::Camera, super::Camera)>,
    /// Player 2's controller (in the order they are read), as claimed at the character select;
    /// player 1 has the rest. None: player 2 is on keys only.
    pub p2_pad: Option<usize>,
    /// Their buttons after the last read, and what they have pressed since the last game tick,
    /// for a conversation or a menu of theirs.
    pub last: Buttons,
    pub pressed: Pressed,
    fresh: bool,
    /// Who the shield's ball rides with (0: player 1), and whose rocket boots burn.
    pub shield: usize,
    pub rockets: Vec<bool>,
    /// The warp reminder of each player (player 1 first), and who has used a controller.
    pub prompts: Vec<ts2::coop::WarpPrompt>,
    pub pad_used: [bool; 2],
    /// Each partner's first person, and their helmet and arms while they are in it: the level
    /// has one set of those objects, which is player 1's, so theirs are swapped in for their view.
    pub looks: Vec<FirstPerson>,
    pub arms: Vec<Vec<(u16, ts2::specials::Special)>>,
}

/// What [`Coop::look`] works on.
pub struct LookWorld<'a> {
    pub creatures: &'a mut ts2::creatures::Creatures,
    pub particles: &'a mut ts2::particles::Particles,
    pub specials: &'a mut ts2::specials::Specials,
    pub world: &'a ts2::game::World,
}

/// See [`Coop::pressed`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Pressed {
    pub jump: bool,
    pub fire: bool,
    pub up: bool,
    pub down: bool,
    pub attack: bool,
    pub look: bool,
    pub lock: bool,
}

impl Coop {
    pub fn new(partners: Vec<Partner>) -> Coop {
        let views = partners.iter().map(|p| (super::follow_view(&p.camera), super::follow_view(&p.camera))).collect();
        let huds = partners
            .iter()
            .map(|p| {
                let mut h = ts2::hud::Hud::default();
                h.level_start();
                (h, [p.player.lives, p.player.health, 0])
            })
            .collect();
        let rockets = vec![false; partners.len()];
        let looks = vec![FirstPerson::default(); partners.len()];
        let arms = vec![Vec::new(); partners.len()];
        let prompts = vec![Default::default(); 1 + partners.len()];
        Coop { partners, binds: load_binds(), pad: Default::default(), keys: HashSet::new(), huds, views, p2_pad: Some(1), last: Default::default(), pressed: Default::default(), fresh: false, shield: 0, rockets, prompts, pad_used: [false; 2], looks, arms }
    }

    /// The warp reminder for player `n` (0: player 1), as two lines, if it's to show.
    pub fn prompt(&self, n: usize) -> Option<[String; 2]> {
        let fight = self.prompts.get(n)?.show()?;
        let key = if n == 0 { "g".to_string() } else { key_label(self.binds[7]) };
        let pad = if self.pad_used[n.min(1)] { " or view" } else { "" };
        let other = if n == 0 { 2 } else { 1 };
        Some([format!("hold {key}{pad}"), if fight { format!("to join player {other}!") } else { format!("to warp to player {other}") }])
    }

    /// Partner `n`'s drawn camera, `alpha` of the way from the last tick to this one.
    pub fn view(&self, n: usize, alpha: f32) -> Option<super::Camera> {
        let (prev, now) = self.views.get(n)?;
        Some(if prev.pos.distance(now.pos) < 256.0 * super::WORLD_SCALE { prev.lerp(now, alpha) } else { *now })
    }

    /// The key player 2's row acts as for physical key `raw` (recordings keep that, so they
    /// replay whatever the bindings), or None if it isn't one of player 2's.
    pub fn translate(&self, raw: KeyCode) -> Option<KeyCode> {
        self.binds.iter().position(|b| *b == raw).map(|i| P2_KEYS[i])
    }

    /// Player 2's buttons from their keys and controller.
    pub fn buttons(&self) -> Buttons {
        use super::gamepad::bit;
        let k = |c| self.keys.contains(&c);
        let p = |b: u16| self.pad.buttons & b != 0;
        Buttons {
            up: k(KeyCode::ArrowUp) || p(bit::UP),
            down: k(KeyCode::ArrowDown) || p(bit::DOWN),
            left: k(KeyCode::ArrowLeft) || p(bit::LEFT),
            right: k(KeyCode::ArrowRight) || p(bit::RIGHT),
            jump: k(KeyCode::Numpad0) || p(bit::CROSS),
            attack: k(KeyCode::Numpad1) || p(bit::CIRCLE),
            fire: k(KeyCode::Numpad2) || p(bit::SQUARE),
            stick: self.pad.left,
            warp: k(KeyCode::Numpad3) || p(bit::SELECT),
            look: k(KeyCode::Numpad4) || p(bit::L1),
            lock: k(KeyCode::Numpad6) || p(bit::R1),
        }
    }

    /// After player 1's update ran `ticks` ticks: the others run as many. Returns the partners
    /// (by number) who held warp for a second. `busy`: who is in a scene of their own; `before`
    /// runs in each tick just before partner n moves.
    pub fn step(
        &mut self,
        world: &ts2::game::World,
        ticks: u32,
        busy: &dyn Fn(usize) -> bool,
        before: &mut dyn FnMut(usize, &mut ts2::game::Player, &ts2::game::World),
        after: &mut dyn FnMut(&mut ts2::game::Player),
    ) -> Vec<usize> {
        let mut b = self.buttons();
        if std::mem::take(&mut self.fresh) {
            self.pressed = Pressed::default();
        }
        let (was, up) = (std::mem::replace(&mut self.last, b), |b: &Buttons| (b.up || b.stick[1] > 0x4000, b.down || b.stick[1] < -0x4000));
        self.pressed.jump |= b.jump && !was.jump;
        self.pressed.fire |= b.fire && !was.fire;
        self.pressed.up |= up(&b).0 && !up(&was).0;
        self.pressed.down |= up(&b).1 && !up(&was).1;
        self.pressed.attack |= b.attack && !was.attack;
        self.pressed.look |= b.look && !was.look;
        self.pressed.lock |= b.lock && !was.lock;
        self.fresh = ticks > 0;
        // (A tap that was over before this tick still counts as one.)
        b.jump |= self.pressed.jump;
        b.fire |= self.pressed.fire;
        b.attack |= self.pressed.attack;
        b.look |= self.pressed.look;
        let mut warps = Vec::new();
        for (n, (p, v)) in self.partners.iter_mut().zip(&mut self.views).enumerate() {
            if p.step_scene(world, b, ticks, busy(n), &mut |p, w| before(n, p, w), after) {
                warps.push(n);
            }
            if ticks > 0 {
                *v = (v.1, super::follow_view(&p.camera));
            }
        }
        warps
    }

    /// First person for the others (0x4038E0), after `ticks` ticks of theirs, as the viewer runs it
    /// for player 1: either stick or the directions aim. `away(n)`: a scene has partner n's
    /// camera, which ends it; `busy(n)`: they are in a conversation; `helmet(n)`: they are Buzz.
    pub fn look(&mut self, ticks: u32, w: LookWorld, away: &dyn Fn(usize) -> bool, busy: &dyn Fn(usize) -> bool, helmet: &dyn Fn(usize) -> bool) {
        let b = self.last;
        let aim = [[self.pad.right[0], -self.pad.right[1]], self.pad.left].into_iter().find(|s| ts2::game::stick_bits(*s) != 0);
        for (n, q) in self.partners.iter_mut().enumerate() {
            let (look, arms) = (&mut self.looks[n], &mut self.arms[n]);
            if q.player.first_person == 0 {
                // Over some other way (coming back after a fall).
                if !arms.is_empty() || look.sights() != [None; 2] {
                    look.drop_sights(w.particles);
                    arms.clear();
                    q.placed();
                    self.views[n] = (super::follow_view(&q.camera), super::follow_view(&q.camera));
                }
                continue;
            }
            if ticks == 0 {
                continue;
            }
            let model = || ts2::look::MODEL.map(|id| id as u16);
            let own: Vec<_> = model().iter().filter_map(|id| Some((*id, w.specials.objects.get(id)?.clone()))).collect();
            let leaving = self.pressed.look && q.player.first_person == 4;
            for t in 0..ticks {
                let idle = busy(n);
                let pad = ts2::look::Pad {
                    dpad: if idle { 0 } else { b.dpad() | aim.map_or(0, ts2::game::stick_bits) },
                    stick: aim.filter(|_| !idle),
                    r1: b.lock && !idle,
                    r1_pressed: self.pressed.lock && t == 0 && !idle,
                    l1_pressed: leaving && t == 0 && !idle,
                    mouse: [0; 2],
                };
                if q.player.first_person != 0 {
                    look.no_breath = !helmet(n);
                    look.tick(&mut q.player, w.creatures, w.particles, w.specials, w.world, pad);
                }
            }
            if q.player.first_person != 0 && away(n) {
                look.cancel(&mut q.player, w.particles, w.specials);
            }
            *arms = if q.player.first_person != 0 && helmet(n) { model().iter().filter_map(|id| Some((*id, w.specials.objects.get(id)?.clone()))).collect() } else { Vec::new() };
            for (id, s) in own {
                w.specials.objects.insert(id, s);
            }
            self.views[n] = if q.player.first_person == 0 {
                // Back behind them.
                q.placed();
                (super::follow_view(&q.camera), super::follow_view(&q.camera))
            } else {
                let v = super::look_view(FirstPerson::eye(&q.player).map(|v| v as f32 / 32.0), look);
                (v, v)
            };
        }
    }

    /// Partner `n`'s eyes (level units), `alpha` of the way through the tick, while they are in
    /// first person.
    pub fn eyes(&self, n: usize, alpha: f32) -> Option<[f32; 3]> {
        let q = self.partners.get(n).filter(|q| q.player.first_person != 0)?;
        let at = if q.before.distance(q.player.pos) < 256.0 { q.before.lerp(q.player.pos, alpha) } else { q.player.pos };
        Some([at.x, at.y - ts2::look::EYE as f32 / 32.0, at.z])
    }

    /// After player 1's HUD ticked with `status`: each partner's, with their own numbers.
    pub fn tick_huds(&mut self, status: &ts2::hud::Status) {
        for (p, (hud, last)) in self.partners.iter().zip(&mut self.huds) {
            let pl = &p.player;
            let now = [pl.lives, pl.health, status.coins];
            for (k, el) in [ts2::hud::LIVES, ts2::hud::HEALTH, ts2::hud::COINS].into_iter().enumerate() {
                if now[k] != last[k] {
                    hud.show(el, ts2::hud::SHOW_TICKS);
                }
            }
            *last = now;
            hud.tick(&partner_status(pl, status));
        }
    }
}

/// The HUD numbers for a partner: their own lives, health, charges and ammunition, the level's
/// for the rest.
pub fn partner_status(p: &ts2::game::Player, level: &ts2::hud::Status) -> ts2::hud::Status {
    ts2::hud::Status {
        lives: p.lives,
        health: p.health,
        spin_charge: p.charge,
        laser: p.laser,
        laser_charge: p.laser_charge,
        power: p.power,
        discs: p.disc_ammo,
        hooks: p.hook_ammo,
        ..*level
    }
}

/// Player 2's controller from those connected, and player 1's: all the others together (their
/// buttons, and the first stick of theirs that is off centre).
pub fn split_pads(states: &[super::gamepad::State], p2: usize) -> (super::gamepad::State, super::gamepad::State) {
    let mut one = super::gamepad::State::default();
    for (_, st) in states.iter().enumerate().filter(|(i, _)| *i != p2) {
        one.buttons |= st.buttons;
        if one.left == [0; 2] {
            one.left = st.left;
        }
        if one.right == [0; 2] {
            one.right = st.right;
        }
    }
    (one, states.get(p2).copied().unwrap_or_default())
}

/// The character select's buttons pressed on a controller since `before` (the stick counts as
/// left and right past half way).
pub fn lobby_buttons(before: &super::gamepad::State, now: &super::gamepad::State) -> Vec<ts2::coop::LobbyButton> {
    use super::gamepad::bit;
    use ts2::coop::LobbyButton;
    let held = |s: &super::gamepad::State| {
        let mut b = s.buttons;
        if s.left[0] < -0x4000 {
            b |= bit::LEFT;
        }
        if s.left[0] > 0x4000 {
            b |= bit::RIGHT;
        }
        if s.left[1].abs() > 0x4000 {
            b |= bit::UP;
        }
        b
    };
    let pressed = held(now) & !held(before);
    let pressed = if pressed & bit::DOWN != 0 { pressed | bit::UP } else { pressed };
    [(bit::CROSS, LobbyButton::Join), (bit::CIRCLE, LobbyButton::Back), (bit::LEFT, LobbyButton::Left), (bit::RIGHT, LobbyButton::Right), (bit::UP, LobbyButton::Split)]
        .into_iter()
        .filter(|(b, _)| pressed & b != 0)
        .map(|(_, l)| l)
        .collect()
}

/// The character select's device and button for physical key `raw`: player 2's keys (as
/// bound: left, right, jump, spin) are theirs; A, D, Space or Enter, and Backspace are player
/// 1's. Escape leaves for the menu, whoever has joined.
pub fn lobby_key(binds: &[KeyCode; 10], raw: KeyCode) -> Option<(ts2::coop::Device, ts2::coop::LobbyButton)> {
    use ts2::coop::{LobbyButton::*, KEYS_1, KEYS_2};
    if let Some(row) = binds.iter().position(|b| *b == raw) {
        return [Some(Split), Some(Split), Some(Left), Some(Right), Some(Join), Some(Back), None, None, None, None][row].map(|b| (KEYS_2, b));
    }
    let b = match raw {
        KeyCode::KeyA | KeyCode::ArrowLeft => Left,
        KeyCode::KeyD | KeyCode::ArrowRight => Right,
        KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => Join,
        KeyCode::Backspace => Back,
        KeyCode::Escape => Quit,
        KeyCode::KeyW | KeyCode::KeyS | KeyCode::ArrowUp | KeyCode::ArrowDown => Split,
        _ => return None,
    };
    Some((KEYS_1, b))
}

/// Runs `f` with the other players lent to the level script (`script::Common::mates`).
pub fn with_mates<R>(coop: &mut Option<Coop>, l: &mut dyn ts2::script::Script, f: impl FnOnce(&mut dyn ts2::script::Script) -> R) -> R {
    let Some(c) = coop.as_mut() else { return f(l) };
    let away = || ts2::game::Player::new(glam::Vec3::ZERO);
    l.mates = c.partners.iter_mut().map(|q| std::mem::replace(&mut q.player, away())).collect();
    let r = f(l);
    for (q, p) in c.partners.iter_mut().zip(std::mem::take(&mut l.mates)) {
        q.player = p;
    }
    r
}

/// Player `n` of those in the level (0: player 1).
pub fn nth<'a>(player: &'a mut ts2::game::Player, coop: &'a mut Option<Coop>, n: usize) -> &'a mut ts2::game::Player {
    match n.checked_sub(1).and_then(|k| coop.as_mut()?.partners.get_mut(k)) {
        Some(q) => &mut q.player,
        None => player,
    }
}

impl Coop {
    /// Where the other players who are up are, object units (creatures leave a down one alone).
    pub fn positions(&self) -> Vec<[i32; 3]> {
        self.partners.iter().filter(|p| p.player.health >= 0).map(|p| p.player.pos_obj()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coop() -> Coop {
        Coop { partners: Vec::new(), binds: P2_KEYS, pad: Default::default(), keys: HashSet::new(), huds: Vec::new(), views: Vec::new(), p2_pad: Some(1), last: Default::default(), pressed: Default::default(), fresh: false, shield: 0, rockets: Vec::new(), prompts: Vec::new(), pad_used: [false; 2], looks: Vec::new(), arms: Vec::new() }
    }

    /// An older key file keeps its keys; the new rows take their defaults, or a free key.
    #[test]
    fn an_older_key_file_gets_the_new_rows() {
        let old = "KeyI\nKeyK\nKeyJ\nKeyL\nNumpad4\nKeyO\nKeyP\n";
        let b = read_binds(old);
        assert_eq!((b[0], b[4], b[7]), (KeyCode::KeyI, KeyCode::Numpad4, KeyCode::Numpad3));
        assert_eq!((b[8], b[9]), (KeyCode::Numpad5, KeyCode::Numpad6), "Numpad4 is taken");
        assert_eq!(read_binds(""), P2_KEYS);
    }

    /// Keys are named in letters the menu font has.
    #[test]
    fn keys_have_readable_names() {
        for (k, name) in [(KeyCode::Numpad3, "numpad 3"), (KeyCode::KeyG, "g"), (KeyCode::Digit1, "1"), (KeyCode::ShiftRight, "shift right"), (KeyCode::F10, "f10")] {
            assert_eq!(key_label(k), name);
        }
    }

    #[test]
    fn player_twos_keys_make_their_buttons() {
        let mut c = coop();
        c.keys.extend([KeyCode::ArrowUp, KeyCode::Numpad0, KeyCode::KeyW]);
        assert_eq!(c.buttons(), Buttons { up: true, jump: true, ..Default::default() });
    }

    #[test]
    fn rebound_keys_act_as_their_row_and_a_controller_adds_in() {
        let mut c = coop();
        c.binds[4] = KeyCode::KeyK;
        assert_eq!(c.translate(KeyCode::KeyK), Some(KeyCode::Numpad0), "K jumps");
        assert_eq!(c.translate(KeyCode::Numpad0), None, "Numpad0 no longer does");
        assert_eq!(c.translate(KeyCode::KeyW), None, "player 1's keys stay player 1's");
        c.pad = super::super::gamepad::State { buttons: super::super::gamepad::bit::SQUARE, left: [0, 0x7FFF], right: [0; 2] };
        let b = c.buttons();
        assert!(b.fire && b.stick == [0, 0x7FFF] && !b.jump);
    }

    /// Player 2's claimed controller is theirs alone; player 1 has every other one.
    #[test]
    fn the_claimed_controller_is_player_twos_and_the_rest_player_ones() {
        use super::super::gamepad::{bit, State};
        let pads = [State { buttons: bit::CROSS, left: [0; 2], right: [0; 2] }, State { buttons: bit::SQUARE, left: [0x7FFF, 0], right: [0; 2] }, State { buttons: bit::CIRCLE, left: [0; 2], right: [0; 2] }];
        let (one, two) = split_pads(&pads, 0);
        assert_eq!(two.buttons, bit::CROSS);
        assert_eq!((one.buttons, one.left), (bit::SQUARE | bit::CIRCLE, [0x7FFF, 0]));
        let (one, two) = split_pads(&pads[..1], 1);
        assert_eq!((one.buttons, two), (bit::CROSS, State::default()), "player 2's controller isn't connected");
    }

    /// At the character select each keyboard side is its own device, and a controller's
    /// presses (not holds) are read as its buttons.
    #[test]
    fn the_character_select_tells_the_devices_apart() {
        use super::super::gamepad::{bit, State};
        use ts2::coop::{LobbyButton::*, KEYS_1, KEYS_2};
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::Numpad0), Some((KEYS_2, Join)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::ArrowLeft), Some((KEYS_2, Left)), "the arrows are player 2's");
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::Space), Some((KEYS_1, Join)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::KeyD), Some((KEYS_1, Right)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::KeyQ), None);
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::Backspace), Some((KEYS_1, Back)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::Escape), Some((KEYS_1, Quit)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::ArrowDown), Some((KEYS_2, Split)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::KeyW), Some((KEYS_1, Split)));
        let held = State { buttons: bit::CROSS, left: [-0x7FFF, 0], right: [0; 2] };
        assert_eq!(lobby_buttons(&State::default(), &held), vec![Join, Left]);
        assert_eq!(lobby_buttons(&held, &held), vec![], "held is not pressed again");
    }
}
