//! Local co-op in the viewer (deviation; see "Co-op" in docs/developing.md): the players after
//! the first, and their devices. The game state of a player is `ts2::coop::Partner`; this only
//! turns their keys into its buttons.
//!
//! Player 2 plays on their own keys (by default the arrows to move, Numpad0 to jump, Numpad1 to
//! spin or stomp, Numpad2 to fire, Numpad3 held to warp to player 1; `coop-keys.txt` beside the
//! saves rebinds them) or the controller they claimed. Level scripts see player 1 only.

use std::collections::HashSet;
use ts2::coop::{Buttons, Partner};
use winit::keyboard::KeyCode;

/// Player 2's keys (raw: player 1's bindings don't apply to them).
pub const P2_KEYS: [KeyCode; 8] =
    [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3];

/// Player 2's key bindings: `coop-keys.txt` beside the saves, one key name a line in the order
/// of [`P2_KEYS`] (up, down, left, right, jump, spin, fire, warp). Written with the defaults the
/// first time co-op starts, so it can be found and edited; a file from before warp keeps its
/// seven rows and warp is on its default key.
pub fn load_binds() -> [KeyCode; 8] {
    let path = ts2::save::dir().join("coop-keys.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        let names: Vec<String> = P2_KEYS.iter().map(|k| format!("{k:?}")).collect();
        let _ = std::fs::create_dir_all(ts2::save::dir());
        let _ = std::fs::write(&path, names.join("\n") + "\n");
        return P2_KEYS;
    };
    let mut b = P2_KEYS;
    for (k, line) in text.lines().enumerate().take(b.len()) {
        if let Some(code) = super::capture::key_code(line.trim()) {
            b[k] = code;
        }
    }
    b
}

pub struct Coop {
    pub partners: Vec<Partner>,
    /// Player 2's keys, as bound: row k acts as `P2_KEYS[k]`.
    pub binds: [KeyCode; 8],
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
        Coop { partners, binds: load_binds(), pad: Default::default(), keys: HashSet::new(), huds, views, p2_pad: Some(1) }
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
        }
    }

    /// After player 1's update ran `ticks` ticks: the others run as many. Returns the partners
    /// (by number) who held warp for a second.
    pub fn step(&mut self, world: &ts2::game::World, ticks: u32, after: &mut dyn FnMut(&mut ts2::game::Player)) -> Vec<usize> {
        let b = self.buttons();
        let mut warps = Vec::new();
        for (n, (p, v)) in self.partners.iter_mut().zip(&mut self.views).enumerate() {
            if p.step_with(world, b, ticks, after) {
                warps.push(n);
            }
            if ticks > 0 {
                *v = (v.1, super::follow_view(&p.camera));
            }
        }
        warps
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
/// bound: left, right, jump, spin) are theirs; A, D, Space or Enter, and Backspace or Escape
/// are player 1's.
pub fn lobby_key(binds: &[KeyCode; 8], raw: KeyCode) -> Option<(ts2::coop::Device, ts2::coop::LobbyButton)> {
    use ts2::coop::{LobbyButton::*, KEYS_1, KEYS_2};
    if let Some(row) = binds.iter().position(|b| *b == raw) {
        return [Some(Split), Some(Split), Some(Left), Some(Right), Some(Join), Some(Back), None, None][row].map(|b| (KEYS_2, b));
    }
    let b = match raw {
        KeyCode::KeyA | KeyCode::ArrowLeft => Left,
        KeyCode::KeyD | KeyCode::ArrowRight => Right,
        KeyCode::Space | KeyCode::Enter | KeyCode::NumpadEnter => Join,
        KeyCode::Backspace | KeyCode::Escape => Back,
        KeyCode::KeyW | KeyCode::KeyS | KeyCode::ArrowUp | KeyCode::ArrowDown => Split,
        _ => return None,
    };
    Some((KEYS_1, b))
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
        Coop { partners: Vec::new(), binds: P2_KEYS, pad: Default::default(), keys: HashSet::new(), huds: Vec::new(), views: Vec::new(), p2_pad: Some(1) }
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
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::ArrowDown), Some((KEYS_2, Split)));
        assert_eq!(lobby_key(&P2_KEYS, KeyCode::KeyW), Some((KEYS_1, Split)));
        let held = State { buttons: bit::CROSS, left: [-0x7FFF, 0], right: [0; 2] };
        assert_eq!(lobby_buttons(&State::default(), &held), vec![Join, Left]);
        assert_eq!(lobby_buttons(&held, &held), vec![], "held is not pressed again");
    }
}
