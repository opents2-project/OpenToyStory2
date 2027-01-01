//! Co-op, in every level: whatever a level does for player 1 it does for player 2, with the
//! other player nowhere near.
use super::*;
use std::{collections::HashMap, sync::Mutex};

const TICK: f32 = 1.0 / 60.0;

/// Level `n` with two players, a little way in.
fn level(n: usize) -> Option<Viewer> {
    let game = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from)?;
    SILENT.store(true, std::sync::atomic::Ordering::Relaxed);
    let path = ts2::campaign::level(n)?.path(&game);
    let mut v = load(&path.to_string_lossy(), None).ok()?;
    v.players = 2;
    v.toggle_play();
    v.update(TICK);
    Some(v)
}

/// Runs `f` for every level, several at a time, and returns what they had to say.
fn each_level(f: impl Fn(usize) -> Vec<String> + Sync) -> Vec<String> {
    let (next, out) = (Mutex::new(1..=15), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..5 {
            s.spawn(|| {
                while let Some(n) = { let n = next.lock().unwrap().next(); n } {
                    let said = f(n);
                    out.lock().unwrap().extend(said.into_iter().map(|t| (n, t)));
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(n, t)| format!("level {n}: {t}")).collect()
}

fn who(v: &Viewer, two: bool) -> &game::Player {
    if two { &v.coop.as_ref().unwrap().partners[0].player } else { v.player.as_ref().unwrap() }
}

fn place(v: &mut Viewer, two: bool, at: Vec3, facing: i32) {
    if two {
        let q = &mut v.coop.as_mut().unwrap().partners[0];
        ts2::coop::put(&mut q.player, at, facing);
        q.placed();
    } else {
        let p = v.player.as_mut().unwrap();
        ts2::coop::put(p, at, facing);
        v.orig_cam = Some(ts2::camera::Camera::new(p));
    }
}

fn press(v: &mut Viewer, two: bool, jump: bool, down: bool) {
    let (one, other) = if jump { (KeyCode::Space, KeyCode::Numpad0) } else { (KeyCode::KeyE, KeyCode::Numpad1) };
    if two {
        v.coop_key(other, down);
    } else if down {
        v.keys.insert(one);
        if jump { v.jump_pressed = true } else { v.stomp_pressed = true }
    } else {
        v.keys.remove(&one);
    }
}

/// What came of player `two` standing at `at`, then jumping and stomping there: how high they
/// got, where they ended up, their health, and where every mover ended up.
fn try_spot(n: usize, two: bool, at: Vec3, act: bool) -> (f32, Vec3, i32, Vec<Option<Vec3>>, Vec<(u16, Vec3, Vec3)>) {
    let mut v = level(n).unwrap();
    v.creatures = None;
    place(&mut v, two, at - Vec3::Y * 6.0, 0);
    let mut top = at.y;
    for t in 0..260 {
        if act {
            match t {
                10 => press(&mut v, two, true, true),
                18 => press(&mut v, two, true, false),
                24 => press(&mut v, two, false, true),
                28 => press(&mut v, two, false, false),
                _ => {}
            }
        }
        v.update(TICK);
        top = top.min(who(&v, two).pos.y);
    }
    let p = who(&v, two);
    let mut things: Vec<_> = v.specials.objects.iter().map(|(id, s)| (*id, Vec3::from(s.pos), Vec3::from(s.scale))).collect();
    things.sort_by_key(|t| t.0);
    (at.y - top, p.pos, p.health, (0..64).map(|m| v.world.mover_pos(m)).collect(), things)
}

#[test]
fn moving_things_and_surfaces_work_the_same_for_player_two() {
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let mut seen: HashMap<(Option<i32>, Option<u8>), Vec<Vec3>> = HashMap::new();
        for (m, s, at) in v.world.marked_floors() {
            let l = seen.entry((m, s)).or_default();
            if l.is_empty() {
                l.push(at);
            }
        }
        let mut bad = Vec::new();
        let mut tried = 0;
        for ((m, s), spots) in seen {
            for at in spots {
                for act in [false, true] {
                    tried += 1;
                    let (one, two) = (try_spot(n, false, at, act), try_spot(n, true, at, act));
                    let moved = one.3.iter().zip(&two.3).enumerate().filter(|(_, (a, b))| a.zip(**b).is_some_and(|(a, b)| a.distance(b) > 60.0)).map(|(k, _)| k).collect::<Vec<_>>();
                    let things = one.4.iter().zip(&two.4).filter(|(a, b)| a.1.distance(b.1) > 60.0 || a.2.distance(b.2) > 0.2).map(|(a, _)| a.0).collect::<Vec<_>>();
                    // (Level 4's cranes and lifts pick their ways at random, by numbers other parts
                    // of the level use up too.)
                    let (moved, things) = if n == 4 { Default::default() } else { (moved, things) };
                    if (one.0 - two.0).abs() > 60.0 || one.1.distance(two.1) > 200.0 || one.2 != two.2 || !moved.is_empty() || !things.is_empty() {
                        bad.push(format!("mover {m:?} surface {s:?} act {act} at {at}: rise {} / {}, end {} / {}, health {} / {}, movers {moved:?}, things {things:?}", one.0, two.0, one.1, two.1, one.2, two.2));
                    }
                }
            }
        }
        println!("level {n}: {tried} tried");
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// What came of player `two` walking into creature `slot`: whether a conversation started, the
/// health they lost, the creature's health, the sheep found, and what went wrong for the other.
fn meet(n: usize, two: bool, slot: usize) -> (bool, i32, i32, i32, Vec<String>) {
    let mut v = level(n).unwrap();
    for _ in 0..20 {
        v.update(TICK);
    }
    let full = who(&v, two).health;
    let (mut talked, mut wrong) = (false, Vec::new());
    let mut moved: f32 = 0.0;
    for t in 0..12 {
        let was = who(&v, !two).pos;
        let c = v.creatures.as_ref().unwrap().slots[slot].clone();
        if t < 6 && !talked {
            place(&mut v, two, Vec3::from(c.pos.map(|k| k as f32 / 32.0)), 0);
        }
        v.update(TICK);
        moved = moved.max(who(&v, !two).pos.distance(was));
        talked |= v.script.as_ref().unwrap().cutscene.is_some();
    }
    let hurt = full - who(&v, two).health;
    let c = v.creatures.as_ref().unwrap();
    let (left, sheep) = (c.slots[slot].health, c.sheep);
    if talked {
        let l = v.script.as_ref().unwrap();
        if l.speaker != two as usize {
            wrong.push(format!("the talk is player {}'s", l.speaker + 1));
        }
        if l.busy(!two as usize) {
            wrong.push("it holds the other player too".into());
        }
        // (Level 13 starts on a conveyor belt, 32 a tick.)
        if moved > 40.0 {
            wrong.push(format!("the other was moved {moved}"));
        }
        // The other can jump meanwhile; the one in it reads it through.
        let floor = who(&v, !two).pos.y;
        press(&mut v, !two, true, true);
        let mut top = floor;
        for t in 0..1500 {
            if t == 10 {
                press(&mut v, !two, true, false);
            }
            if t > 60 && t % 20 == 0 {
                press(&mut v, two, true, true);
            }
            if t > 60 && t % 20 == 5 {
                press(&mut v, two, true, false);
            }
            v.update(TICK);
            top = top.min(who(&v, !two).pos.y);
            if t > 60 && v.script.as_ref().unwrap().cutscene.is_none() {
                break;
            }
        }
        if v.script.as_ref().unwrap().cutscene.is_some() {
            wrong.push("it couldn't be read through".into());
        }
        if floor - top < 100.0 {
            wrong.push("the other couldn't jump during it".into());
        }
    }
    (talked, hurt, left, sheep, wrong)
}

#[test]
fn characters_and_enemies_treat_player_two_as_player_one() {
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let (mut bad, mut talks) = (Vec::new(), 0);
        let slots: Vec<usize> = v.creatures.as_ref().unwrap().slots.iter().enumerate().filter(|(_, c)| c.id != 0).map(|(i, _)| i).collect();
        for &slot in &slots {
            let id = v.creatures.as_ref().unwrap().slots[slot].id;
            let (one, two) = (meet(n, false, slot), meet(n, true, slot));
            talks += two.0 as usize;
            if (one.0, one.1, one.2, one.3) != (two.0, two.1, two.2, two.3) || !one.4.is_empty() || !two.4.is_empty() {
                bad.push(format!("creature {slot} (type {id}): {one:?} / {two:?}"));
            }
        }
        println!("level {n}: {} met, {talks} talks", slots.len());
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

fn walk(v: &mut Viewer, two: bool, down: bool) {
    if two {
        v.coop_key(KeyCode::ArrowUp, down);
    } else if down {
        v.keys.insert(KeyCode::KeyW);
    } else {
        v.keys.remove(&KeyCode::KeyW);
    }
}

#[test]
fn boxes_and_poles_work_the_same_for_player_two() {
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let (mut bad, mut pushed, mut held) = (Vec::new(), 0, 0);
        let boxes: Vec<Vec3> = v.boxes.iter().flat_map(|b| &b.boxes).map(|b| Vec3::from(b.pos.map(|k| k as f32 / 32.0))).collect();
        for (k, at) in boxes.iter().enumerate() {
            for (dir, facing) in [(Vec3::Z, 0x800), (-Vec3::Z, 0), (Vec3::X, 0xC00), (-Vec3::X, 0x400)] {
                let run = |two: bool| {
                    let mut v = level(n).unwrap();
                    v.creatures = None;
                    let from = *at + dir * 1100.0;
                    let y = v.world.floor_below(from.x, from.z, at.y - 700.0)?;
                    place(&mut v, two, Vec3::new(from.x, y, from.z), facing);
                    walk(&mut v, two, true);
                    for _ in 0..200 {
                        v.update(TICK);
                    }
                    Some((v.boxes.as_ref().unwrap().boxes[k].pos, who(&v, two).pos))
                };
                if let (Some(one), Some(two)) = (run(false), run(true)) {
                    pushed += (two.0.map(|k| k as f32 / 32.0) != at.to_array()) as usize;
                    if (0..3).any(|i| (one.0[i] - two.0[i]).abs() > 0x800) || one.1.distance(two.1) > 100.0 {
                        bad.push(format!("box {k} from {dir}: {one:?} / {two:?}"));
                    }
                }
            }
        }
        for k in 0..v.player.as_ref().map_or(0, |_| 64) {
            let Some(p) = v.player.as_ref().unwrap().pole(k) else { continue };
            let run = |two: bool| {
                let mut v = level(n).unwrap();
                v.creatures = None;
                let foot = Vec3::from(p.pos.map(|k| k as f32 / 32.0));
                place(&mut v, two, foot - Vec3::Y * (p.length as f32 / 64.0) + Vec3::Z * 40.0, 0x800);
                walk(&mut v, two, true);
                let (mut long, mut top) = (0, f32::MAX);
                for _ in 0..200 {
                    v.update(TICK);
                    long += (who(&v, two).pole_held() == Some(k)) as i32;
                    top = top.min(who(&v, two).pos.y);
                }
                (long, top, who(&v, two).pos)
            };
            let (one, two) = (run(false), run(true));
            held += (two.0 > 0) as usize;
            if (one.0 - two.0).abs() > 3 || (one.1 - two.1).abs() > 60.0 || one.2.distance(two.2) > 100.0 {
                bad.push(format!("pole {k}: {one:?} / {two:?}"));
            }
        }
        println!("level {n}: {} boxes, {pushed} pushed; {held} poles held", boxes.len());
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn pickups_go_to_whoever_takes_them() {
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let mut bad = Vec::new();
        let mut kinds: HashMap<String, usize> = HashMap::new();
        let items: Vec<_> = v.pickups.as_ref().unwrap().items.iter().enumerate().map(|(i, p)| (i, format!("{:?}", p.kind), p.pos)).collect();
        for (i, kind, pos) in items {
            let c = kinds.entry(kind.clone()).or_default();
            *c += 1;
            if *c > if kind == "Token" { 5 } else { 1 } {
                continue;
            }
            let run = |two: bool| {
                let mut v = level(n).unwrap();
                v.creatures = None;
                for t in [false, true] {
                    let p = if t { &mut v.coop.as_mut().unwrap().partners[0].player } else { v.player.as_mut().unwrap() };
                    p.health = 7;
                }
                let k = kind.clone();
                if let Some(it) = v.pickups.as_mut().unwrap().items.get_mut(i) {
                    it.removed = false;
                }
                place(&mut v, two, Vec3::new(pos[0] as f32, pos[1] as f32 + 230.0, pos[2] as f32), 0);
                for _ in 0..6 {
                    v.update(TICK);
                }
                let sum = |v: &Viewer, t: bool| {
                    let p = who(v, t);
                    (p.health, p.power, p.disc_ammo, p.shield, p.rocket, p.hook_ammo)
                };
                let pk = v.pickups.as_ref().unwrap();
                (k, pk.coins, pk.tokens, pk.items[i].removed, sum(&v, two), sum(&v, !two), who(&v, two).lives)
            };
            let (one, two) = (run(false), run(true));
            if one != two {
                bad.push(format!("{i}: {one:?} / {two:?}"));
            }
        }
        println!("level {n}: {kinds:?}");
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// Each level's boss.
const BOSSES: [usize; 15] = [8, 0x1A, 0, 0x18, 3, 0, 0, 40, 0, 8, 11, 0, 0x20, 46, 0];

/// Player `two` alone goes round boss `slot`'s arena until its scene starts, sees it through and
/// stands near it: (started, reached the fight, the health they lost, the other lost, the
/// furthest the other was moved in a tick, scenes that were the other's).
fn fight(n: usize, slot: usize, two: bool) -> (bool, bool, i32, i32, f32, i32) {
    let mut v = level(n).unwrap();
    for _ in 0..20 {
        v.update(TICK);
    }
    let full = [false, true].map(|t| who(&v, t).health);
    let boss = |v: &Viewer| Vec3::from(v.creatures.as_ref().unwrap().slots[slot].pos.map(|k| k as f32 / 32.0));
    let at = boss(&v);
    let scene = |v: &Viewer| v.script.as_ref().unwrap().cutscene.is_some() || v.script.as_ref().unwrap().look.is_some();
    let (mut moved, mut wrong, mut started, mut spot) = (0.0f32, 0, false, at);
    let mut tick = |v: &mut Viewer| {
        let was = who(v, !two).pos;
        v.update(TICK);
        moved = moved.max(who(v, !two).pos.distance(was));
        let l = v.script.as_ref().unwrap();
        wrong += (scene(v) && l.busy(!two as usize)) as i32;
    };
    'search: for r in 1..32 {
        for a in 0..12 {
            let a = a as f32 / 12.0 * std::f32::consts::TAU;
            let (x, z) = (at.x + a.cos() * r as f32 * 400.0, at.z + a.sin() * r as f32 * 400.0);
            for up in [200.0, 4000.0, -3000.0] {
                let Some(y) = v.world.floor_below(x, z, at.y - up) else { continue };
                spot = Vec3::new(x, y, z);
                place(&mut v, two, spot, 0);
                for _ in 0..3 {
                    tick(&mut v);
                }
                started = scene(&v);
                if started {
                    break 'search;
                }
            }
        }
    }
    let mut fighting = false;
    for t in 0..2400 {
        if !started {
            break;
        }
        match t % 20 {
            0 => press(&mut v, two, true, true),
            5 => press(&mut v, two, true, false),
            _ => {}
        }
        fighting |= t > 60 && !scene(&v);
        if fighting && t % 60 == 0 {
            let b = boss(&v);
            let to = b + (spot - b).normalize_or_zero() * 400.0;
            let y = v.world.floor_below(to.x, to.z, spot.y - 600.0).unwrap_or(spot.y);
            place(&mut v, two, Vec3::new(to.x, y, to.z), 0);
        }
        tick(&mut v);
        if who(&v, two).health < 4 {
            break;
        }
    }
    let lost = [false, true].map(|t| full[t as usize] - who(&v, t).health);
    (started, fighting, lost[two as usize], lost[!two as usize], moved, wrong)
}

#[test]
fn every_boss_fights_player_two_and_leaves_player_one_be() {
    let bad = each_level(|n| {
        if level(n).is_none() {
            return Vec::new();
        }
        let slot = BOSSES[n - 1];
        let (one, two) = (fight(n, slot, false), fight(n, slot, true));
        println!("level {n}: boss {one:?} / {two:?}");
        let ok = two.0 && two.1 && two.2 > 0 && two.4 < 40.0 && two.5 == 0;
        if ok { Vec::new() } else { vec![format!("{one:?} / {two:?}")] }
    });
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// Player `two` with the laser out in front of creature `slot`, shooting: its health after.
fn shoot(n: usize, two: bool, slot: usize) -> Option<(i32, usize)> {
    let mut v = level(n).unwrap();
    v.creatures.as_mut()?.boss.state = 2;
    let at = Vec3::from(v.creatures.as_ref()?.slots[slot].pos.map(|k| k as f32 / 32.0));
    let y = v.world.floor_below(at.x, at.z + 900.0, at.y - 300.0).filter(|y| (y - at.y).abs() < 400.0)?;
    place(&mut v, two, Vec3::new(at.x, y, at.z + 900.0), 0x800);
    let mut beams = 0;
    for t in 0..150 {
        let down = t % 30 < 4;
        if two {
            v.coop_key(KeyCode::Numpad2, down);
        } else {
            v.fire_held = down;
            v.fire_pressed |= t % 30 == 0;
        }
        v.update(TICK);
        beams = beams.max(v.lasers.beams.iter().filter(|b| b.life > 0).count());
    }
    Some((v.creatures.as_ref()?.slots[slot].health, beams))
}

#[test]
fn player_twos_shots_hit_as_player_ones_do() {
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let (mut bad, mut hit, mut tried) = (Vec::new(), 0, 0);
        for (slot, c) in v.creatures.as_ref().unwrap().slots.iter().enumerate().filter(|(_, c)| c.id != 0) {
            let (Some(one), Some(two)) = (shoot(n, false, slot), shoot(n, true, slot)) else { continue };
            tried += 1;
            hit += (two.0 != c.health) as usize;
            if (one.0 < c.health) != (two.0 < c.health) || (one.1 > 0) != (two.1 > 0) {
                bad.push(format!("creature {slot} (type {}, health {}): {one:?} / {two:?}", c.id, c.health));
            }
        }
        println!("level {n}: {tried} shot at, {hit} hit");
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// Player 2 takes a token: the menu is theirs, player 1 plays on, and "keep on playing" gives
/// player 2 their controls back.
#[test]
fn the_token_menu_is_for_whoever_took_the_token() {
    let bad = each_level(|n| {
        let Some(mut v) = level(n) else { return Vec::new() };
        v.creatures = None;
        let Some((i, pos)) = v.pickups.as_ref().unwrap().items.iter().enumerate().find(|(_, p)| p.kind == ts2::pickups::Kind::Token).map(|(i, p)| (i, p.pos)) else { return Vec::new() };
        v.pickups.as_mut().unwrap().items[i].removed = false;
        place(&mut v, true, Vec3::new(pos[0] as f32, pos[1] as f32 + 230.0, pos[2] as f32), 0);
        let mut t = 0;
        while v.token_seq != 9 && t < 400 {
            v.update(TICK);
            t += 1;
        }
        let mut bad = Vec::new();
        if (v.token_seq, v.token_who) != (9, 1) {
            return vec![format!("the menu: {:?}", (v.token_seq, v.token_who))];
        }
        // Player 1 walks and jumps, which doesn't answer it.
        let from = who(&v, false).pos;
        press(&mut v, false, true, true);
        walk(&mut v, false, true);
        let mut far = 0.0f32;
        for _ in 0..40 {
            v.update(TICK);
            far = far.max(who(&v, false).pos.distance(from));
        }
        if v.token_seq != 9 || far < 60.0 {
            bad.push(format!("player 1 went {far}, menu {}", v.token_seq));
        }
        press(&mut v, false, true, false);
        walk(&mut v, false, false);
        press(&mut v, true, true, true);
        for _ in 0..4 {
            v.update(TICK);
        }
        press(&mut v, true, true, false);
        if v.token_seq != 0 {
            bad.push(format!("player 2's jump left the menu at {}", v.token_seq));
        }
        for _ in 0..90 {
            v.update(TICK);
        }
        let at = who(&v, true).pos;
        walk(&mut v, true, true);
        press(&mut v, true, true, true);
        let mut far = 0.0f32;
        for _ in 0..40 {
            v.update(TICK);
            far = far.max(who(&v, true).pos.distance(at));
        }
        if far < 60.0 {
            bad.push(format!("player 2 is stuck after it ({far})"));
        }
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Player `two` at the character who gives level `n`'s race or challenge, now it's won: nothing
/// starts again.
fn cant_start_again(v: &mut Viewer, n: usize, slot: usize, two: bool) {
    let who = two as i32 + 1;
    let state = v.script.as_ref().unwrap().race;
    // Whatever the win set off has to be over first.
    for _ in 0..600 {
        v.update(TICK);
    }
    for t in 0..240 {
        let c = Vec3::from(v.creatures.as_ref().unwrap().slots[slot].pos.map(|k| k as f32 / 32.0));
        place(v, two, c, 0);
        v.update(TICK);
        let race = v.script.as_ref().unwrap().race;
        assert!(race == state || !matches!(race, 1 | 2), "level {n}: player {who} started it again after {t} ticks ({race})");
    }
}

/// A race or challenge one player has won can't be started by the other, in every level that has
/// one (levels 1 and 2 are run for real in `either_player_wins_the_car_races`).
#[test]
fn a_won_challenge_cant_be_started_by_the_other_player() {
    // Level, the character, and whether the token's being taken is what ends it.
    for (n, slot, by_token) in [(4, 0x1A, false), (5, 0x12, false), (8, 1, false), (10, 0x16, true), (11, 2, false), (13, 5, false), (14, 38, true)] {
        for two in [false, true] {
            let Some(mut v) = level(n) else { return };
            // First that it does start, so the check means something.
            let begin = |v: &mut Viewer| {
                for _ in 0..60 {
                    let c = Vec3::from(v.creatures.as_ref().unwrap().slots[slot].pos.map(|k| k as f32 / 32.0));
                    place(v, two, c, 0);
                    v.update(TICK);
                    if v.script.as_ref().unwrap().race != 0 {
                        return true;
                    }
                }
                false
            };
            assert!(begin(&mut v), "level {n}: player {} can't start it at all", two as i32 + 1);
            let mut v = level(n).unwrap();
            let l = v.script.as_mut().unwrap();
            if by_token {
                l.tokens |= 4;
                v.pickups.as_mut().unwrap().tokens |= 4;
            } else {
                (l.race, l.collected) = (3, 5);
                l.given[2] = true;
            }
            cant_start_again(&mut v, n, slot, two);
        }
    }
}

/// Level 7's egg: one player reaches it twice for the token; the other can't have it start a
/// third time.
#[test]
fn the_egg_challenge_ends_for_both_players() {
    const HEN: usize = 0xD;
    const EGG: usize = 6;
    for two in [false, true] {
        let Some(mut v) = level(7) else { return };
        for round in 0..2 {
            for t in 0..1500 {
                let c = Vec3::from(v.creatures.as_ref().unwrap().slots[HEN].pos.map(|k| k as f32 / 32.0));
                if v.script.as_ref().unwrap().race == 0 {
                    place(&mut v, two, c, 0);
                }
                press(&mut v, two, true, t % 20 < 5);
                v.update(TICK);
                if v.script.as_ref().unwrap().race == 2 {
                    break;
                }
            }
            press(&mut v, two, true, false);
            assert_eq!(v.script.as_ref().unwrap().race, 2, "round {round} runs");
            // The egg reached (it goes), then the token taken.
            let egg = v.creatures.as_ref().unwrap().slots[EGG].id;
            if round == 0 {
                v.creatures.as_mut().unwrap().slots[EGG].id = 0;
            } else {
                v.pickups.as_mut().unwrap().tokens |= 4;
            }
            // Away from the hen, so it doesn't start over at once.
            let far = v.creatures.as_ref().unwrap().slots[HEN].pos.map(|k| k as f32 / 32.0);
            place(&mut v, two, Vec3::new(far[0] + 1500.0, far[1], far[2]), 0);
            for _ in 0..3 {
                v.update(TICK);
            }
            assert_eq!(v.script.as_ref().unwrap().race, 0, "round {round} is won");
            v.creatures.as_mut().unwrap().slots[EGG].id = egg;
        }
        cant_start_again(&mut v, 7, HEN, !two);
    }
}

/// Either player can win the car races of levels 1 and 2, with the other away at the start.
#[test]
fn either_player_wins_the_car_races() {
    for (n, slot, track, laps) in [(1, 0x1D, 0x1E, 3), (2, 0x1D, 1, 3)] {
        for two in [false, true] {
            let Some(mut v) = level(n) else { return };
            // Along the car's way, on the ground.
            let ground = v.creatures.as_ref().unwrap().slots[slot].pos[1] as f32 / 32.0 - 700.0;
            let route = v.script.as_ref().unwrap().story.lists[&track].clone();
            for _ in 0..4 {
                let c = Vec3::from(v.creatures.as_ref().unwrap().slots[slot].pos.map(|k| k as f32 / 32.0));
                place(&mut v, two, c, 0);
                v.update(TICK);
            }
            for t in 0..1500 {
                press(&mut v, two, true, t % 20 < 5);
                v.update(TICK);
                if v.script.as_ref().unwrap().race == 2 {
                    break;
                }
            }
            press(&mut v, two, true, false);
            assert_eq!(v.script.as_ref().unwrap().race, 2, "level {n}: player {} starts it", two as i32 + 1);
            let mut most = 0;
            'race: for _ in 0..6 {
                for p in &route {
                    let (x, z) = (p[0] as f32, p[2] as f32);
                    let Some(y) = v.world.floor_below(x, z, ground) else { continue };
                    for _ in 0..3 {
                        place(&mut v, two, Vec3::new(x, y, z), 0);
                        v.update(TICK);
                    }
                    most = most.max(v.script.as_ref().unwrap().laps);
                    if v.script.as_ref().unwrap().given[2] {
                        break 'race;
                    }
                }
            }
            let l = v.script.as_ref().unwrap();
            assert!(l.given[2], "level {n}: player {} did {most} laps of {laps}: no token", two as i32 + 1);
            assert!(l.look.is_none() || l.looker == two as usize, "level {n}: the token is shown to its winner");
            cant_start_again(&mut v, n, slot, !two);
        }
    }
}

/// A character player 2 walks up to while player 1 is in a conversation says nothing until it's
/// over, and nothing is lost by it (Bo Peep's token once would have been).
#[test]
fn a_second_conversation_waits_for_the_first() {
    let Some(mut v) = level(1) else { return };
    let slot = |v: &Viewer, id: u16| v.creatures.as_ref().unwrap().slots.iter().position(|c| c.id as u16 == id).unwrap();
    let at = |v: &Viewer, s: usize| Vec3::from(v.creatures.as_ref().unwrap().slots[s].pos.map(|k| k as f32 / 32.0));
    v.creatures.as_mut().unwrap().sheep = 5;
    let (hamm, peep) = (slot(&v, 10), BO_PEEP);
    let hamm_at = at(&v, hamm);
    for _ in 0..3 {
        place(&mut v, false, hamm_at, 0);
        v.update(TICK);
    }
    assert!(v.script.as_ref().unwrap().cutscene.is_some() && v.script.as_ref().unwrap().speaker == 0);
    let to = at(&v, peep);
    for _ in 0..60 {
        place(&mut v, true, to, 0);
        v.update(TICK);
    }
    assert_eq!((v.creatures.as_ref().unwrap().sheep, v.script.as_ref().unwrap().speaker), (5, 0), "she waits");
    for t in 0..1500 {
        press(&mut v, false, true, t % 20 < 5);
        place(&mut v, true, to, 0);
        v.update(TICK);
        if v.script.as_ref().unwrap().speaker == 1 {
            break;
        }
    }
    let l = v.script.as_ref().unwrap();
    assert!(l.cutscene.is_some() && l.speaker == 1, "then she thanks player 2");
    assert_eq!(v.creatures.as_ref().unwrap().sheep, -1);
}

/// Level 1's Bo Peep.
const BO_PEEP: usize = 1;

/// In a boss fight either player can warp in to help the other, and not out of it.
#[test]
fn warping_joins_a_boss_fight_and_doesnt_leave_it() {
    for two in [false, true] {
        let Some(mut v) = level(1) else { return };
        let slot = BOSSES[0];
        let cr = v.creatures.as_mut().unwrap();
        (cr.boss.state, cr.boss_slot) = (2, Some(slot));
        let b = Vec3::from(cr.slots[slot].pos.map(|k| k as f32 / 32.0));
        let away = who(&v, two).pos;
        let y = v.world.floor_below(b.x + 900.0, b.z, b.y - 600.0).unwrap();
        // `two` is away, the other at the boss.
        place(&mut v, !two, Vec3::new(b.x + 900.0, y, b.z), 0);
        let hold = |v: &mut Viewer, two: bool| {
            for t in 0..75 {
                if two {
                    v.coop_key(KeyCode::Numpad3, t < 70);
                } else if t < 70 {
                    v.keys.insert(KeyCode::KeyG);
                } else {
                    v.keys.remove(&KeyCode::KeyG);
                }
                v.update(TICK);
                let cr = v.creatures.as_mut().unwrap();
                (cr.boss.state, cr.boss_slot) = (2, Some(slot));
            }
        };
        hold(&mut v, !two);
        assert!(who(&v, !two).pos.distance(away) > 2000.0, "nobody leaves");
        hold(&mut v, two);
        assert!(who(&v, two).pos.distance(who(&v, !two).pos) < 600.0, "player {} joins", two as i32 + 1);
    }
}

/// Player `two` holds warp for a little over a second, then lets go.
fn hold_warp(v: &mut Viewer, two: bool) {
    for t in 0..75 {
        match (two, t < 70) {
            (true, down) => v.coop_key(KeyCode::Numpad3, down),
            (_, true) => drop(v.keys.insert(KeyCode::KeyG)),
            _ => drop(v.keys.remove(&KeyCode::KeyG)),
        }
        v.update(TICK);
    }
}

/// Every level's own boss fight, started by one player going up to the boss: the other, left at
/// the level's start, can warp in. With nobody at the fight any more, warping works both ways.
#[test]
fn warping_works_into_and_after_every_real_boss_fight() {
    let bad = each_level(|n| {
        let mut bad = Vec::new();
        for two in [false, true] {
            let Some(mut v) = level(n) else { return bad };
            for _ in 0..20 {
                v.update(TICK);
            }
            let start = who(&v, two).pos;
            let boss = |v: &Viewer| Vec3::from(v.creatures.as_ref().unwrap().slots[BOSSES[n - 1]].pos.map(|k| k as f32 / 32.0));
            let scene = |v: &Viewer| v.script.as_ref().unwrap().cutscene.is_some() || v.script.as_ref().unwrap().look.is_some();
            let hud = |v: &Viewer| v.script.as_ref().unwrap().boss_hud;
            let at = boss(&v);
            // `!two` starts the fight.
            'search: for r in 1..32 {
                for a in 0..12 {
                    let a = a as f32 / 12.0 * std::f32::consts::TAU;
                    let (x, z) = (at.x + a.cos() * r as f32 * 400.0, at.z + a.sin() * r as f32 * 400.0);
                    for up in [200.0, 4000.0, -3000.0] {
                        let Some(y) = v.world.floor_below(x, z, at.y - up) else { continue };
                        place(&mut v, !two, Vec3::new(x, y, z), 0);
                        for _ in 0..3 {
                            v.update(TICK);
                        }
                        if scene(&v) {
                            break 'search;
                        }
                    }
                }
            }
            for t in 0..2400 {
                match t % 20 {
                    0 => press(&mut v, !two, true, true),
                    5 => press(&mut v, !two, true, false),
                    _ => {}
                }
                v.update(TICK);
                if t > 60 && !scene(&v) && hud(&v) {
                    break;
                }
            }
            press(&mut v, !two, true, false);
            if !hud(&v) {
                bad.push(format!("{two}: no fight"));
                continue;
            }
            let state = v.creatures.as_ref().unwrap().boss.state;
            if who(&v, two).pos.distance(who(&v, !two).pos) > 1000.0 {
                hold_warp(&mut v, two);
                let apart = who(&v, two).pos.distance(who(&v, !two).pos);
                if apart > 1000.0 {
                    bad.push(format!("player {} can't join: {apart:.0} apart, state {state}", two as i32 + 1));
                }
            }
            // Both away from it: `two` at the start, the other further off from the boss.
            place(&mut v, two, start, 0);
            let b = boss(&v);
            let mut far = None;
            'far: for r in 6..40 {
                for a in 0..12 {
                    let a = a as f32 / 12.0 * std::f32::consts::TAU;
                    let (x, z) = (start.x + a.cos() * r as f32 * 400.0, start.z + a.sin() * r as f32 * 400.0);
                    let Some(y) = v.world.floor_below(x, z, start.y - 200.0) else { continue };
                    let spot = Vec3::new(x, y, z);
                    if b.distance(spot) < b.distance(start) + 200.0 {
                        continue;
                    }
                    place(&mut v, !two, spot, 0);
                    for _ in 0..3 {
                        v.update(TICK);
                    }
                    if ts2::coop::landing(who(&v, !two)).is_some() && !hud(&v) && who(&v, !two).pos.distance(spot) < 50.0 {
                        far = Some(spot);
                        break 'far;
                    }
                }
            }
            println!("level {n} player {}: boss state {state}, both away {far:?}", two as i32 + 1);
            if far.is_some() {
                hold_warp(&mut v, two);
                let apart = who(&v, two).pos.distance(who(&v, !two).pos);
                if apart > 1000.0 {
                    bad.push(format!("player {} can't warp with nobody at the boss: {apart:.0} apart, state {state}", two as i32 + 1));
                }
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// The warp reminder: both players when far apart; in a boss fight only whoever isn't at the boss.
#[test]
fn the_warp_prompt_tells_whoever_could_warp() {
    let Some(mut v) = level(1) else { return };
    let slot = BOSSES[0];
    let b = Vec3::from(v.creatures.as_ref().unwrap().slots[slot].pos.map(|k| k as f32 / 32.0));
    let y = v.world.floor_below(b.x + 900.0, b.z, b.y - 600.0).unwrap();
    v.update(TICK);
    let shown = |v: &Viewer| [0, 1].map(|n| v.coop.as_ref().unwrap().prompt(n).map(|l| l.join(" ")));
    assert_eq!(shown(&v), [None, None], "together, nothing");
    place(&mut v, false, Vec3::new(b.x + 900.0, y, b.z), 0);
    for _ in 0..3 {
        v.update(TICK);
    }
    let [one, two] = shown(&v);
    assert_eq!(one.as_deref(), Some("hold g to warp to player 2"));
    assert!(two.unwrap().ends_with("to warp to player 1"));
    for _ in 0..400 {
        let cr = v.creatures.as_mut().unwrap();
        (cr.boss.state, cr.boss_slot) = (2, Some(slot));
        v.update(TICK);
    }
    let [one, two] = shown(&v);
    assert_eq!(one, None, "at the boss");
    assert!(two.unwrap().ends_with("to join player 1!"));
    // Player 2 joins, and is the nearer one to the boss: neither is told to join any more.
    let y = v.world.floor_below(b.x + 500.0, b.z, b.y - 600.0).unwrap();
    place(&mut v, true, Vec3::new(b.x + 500.0, y, b.z), 0);
    for _ in 0..60 {
        let cr = v.creatures.as_mut().unwrap();
        (cr.boss.state, cr.boss_slot) = (2, Some(slot));
        v.update(TICK);
        assert_eq!(shown(&v), [None, None], "both are in the fight");
    }
}

/// First person's own buttons for player `two`: L1 (look), R1 (lock) or the laser.
fn sight(v: &mut Viewer, two: bool, b: char, down: bool) {
    if two {
        v.coop_key(match b { 'l' => KeyCode::Numpad4, 'r' => KeyCode::Numpad6, _ => KeyCode::Numpad2 }, down);
        return;
    }
    match b {
        'l' => v.look_pressed |= down,
        'r' => {
            v.r1_pressed |= down;
            if down { v.keys.insert(KeyCode::KeyX) } else { v.keys.remove(&KeyCode::KeyX) };
        }
        _ => {
            v.fire_held = down;
            v.fire_pressed |= down;
        }
    }
}

fn aim(v: &mut Viewer, two: bool, dir: usize, down: bool) {
    let k = [[KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD], [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight]][two as usize][dir];
    if two {
        v.coop_key(k, down);
    } else if down {
        v.keys.insert(k);
    } else {
        v.keys.remove(&k);
    }
}

fn ticks(v: &mut Viewer, n: usize) {
    (0..n).for_each(|_| v.update(TICK));
}

/// Into first person, looking about, locking on, shooting and out again: the same for either
/// player in every level, and nothing of the other's changes.
#[test]
fn first_person_is_the_same_for_player_two() {
    let bad = each_level(|n| {
        let run = |two: bool| -> Option<(Vec<String>, Vec<String>)> {
            let mut v = level(n)?;
            // The other one out of the way of nothing in particular: beside, as they started.
            let at = who(&v, false).pos;
            place(&mut v, two, at, 0x300);
            ticks(&mut v, 30);
            let (mut seen, mut bad) = (Vec::new(), Vec::new());
            let state = |v: &Viewer| {
                let p = who(v, two);
                let look = if two { &v.coop.as_ref().unwrap().looks[0] } else { &v.look };
                // (To the nearest few of 4096: level 13's belts carry them as they aim.)
                format!("fp {} at {:.0?} facing {} look {:?} target {:?} sights {:?}", p.first_person, p.pos, (p.facing + 4) >> 3, p.look.map(|a| (a + 4) >> 3), look.target, look.sights().map(|s| s.map(|k| v.particles.slots[k].typ)))
            };
            let other = who(&v, !two).pos;
            let arms = |v: &Viewer| v.specials.objects.get(&(ts2::look::MODEL[0] as u16)).map(|s| (s.hidden, s.scale, s.pos));
            let rest = arms(&v);
            sight(&mut v, two, 'l', true);
            ticks(&mut v, 2);
            sight(&mut v, two, 'l', false);
            seen.push(state(&v));
            if who(&v, two).first_person != 4 {
                bad.push(format!("not in first person: {}", state(&v)));
            }
            for (dir, len) in [(0, 40), (3, 30), (1, 25), (2, 50)] {
                aim(&mut v, two, dir, true);
                ticks(&mut v, len);
                aim(&mut v, two, dir, false);
                ticks(&mut v, 5);
                seen.push(state(&v));
            }
            if two && arms(&v) != rest {
                bad.push(format!("player 1 got the helmet: {:?}", arms(&v)));
            }
            if two && arms(&v).is_some() && v.coop.as_ref().unwrap().arms[0].len() != 3 {
                bad.push("player 2 has no helmet and arms".into());
            }
            sight(&mut v, two, 'r', true);
            ticks(&mut v, 12);
            sight(&mut v, two, 'r', false);
            seen.push(state(&v));
            sight(&mut v, two, 'f', true);
            ticks(&mut v, 3);
            sight(&mut v, two, 'f', false);
            seen.push(format!("beams {}", v.lasers.beams.iter().filter(|b| b.life > 0).count()));
            if who(&v, !two).first_person != 0 || (n != 13 && who(&v, !two).pos.distance(other) > 200.0) {
                bad.push("the other player was moved or sent into first person".into());
            }
            sight(&mut v, two, 'l', true);
            ticks(&mut v, 2);
            sight(&mut v, two, 'l', false);
            seen.push(state(&v));
            if who(&v, two).first_person != 0 {
                bad.push("can't get out".into());
            }
            Some((seen, bad))
        };
        let (Some(one), Some(two)) = (run(false), run(true)) else { return Vec::new() };
        let mut bad = one.1.iter().map(|b| format!("player 1: {b}")).chain(two.1).collect::<Vec<_>>();
        bad.extend(one.0.iter().zip(&two.0).filter(|(a, b)| a != b).map(|(a, b)| format!("{a}\n      / {b}")));
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
}

/// Every grappling hook point: locked on and thrown at by either player from the same place, it
/// takes them to the same place.
#[test]
fn the_grappling_hook_works_the_same_for_player_two() {
    let tried = std::sync::atomic::AtomicUsize::new(0);
    let bad = each_level(|n| {
        let Some(v) = level(n) else { return Vec::new() };
        let hooks = v.look.hooks.clone();
        let mut bad = Vec::new();
        for (k, h) in hooks.iter().enumerate() {
            let top = Vec3::from(h.map(|c| c as f32));
            // Somewhere below or level with it, in sight, facing it.
            let spot = (0..48).find_map(|i| {
                let a = (i % 16) as f32 / 16.0 * std::f32::consts::TAU;
                let r = 900.0 + 900.0 * (i / 16) as f32;
                let (x, z) = (top.x + a.sin() * r, top.z + a.cos() * r);
                let y = v.world.floor_below(x, z, top.y - 100.0)?;
                let eye = Vec3::new(x, y - 384.0, z);
                let to = top - Vec3::Y * 208.0 - eye;
                (to.length() < 5000.0 && v.world.sweep(eye, to * 0.9, 1.0).is_none()).then(|| (Vec3::new(x, y, z), ts2::boxes::angle12(top.x - x, top.z - z)))
            });
            let Some((from, facing)) = spot else { continue };
            let throw = |two: bool| {
                let mut v = level(n).unwrap();
                v.creatures.as_mut().unwrap().slots.iter_mut().for_each(|c| c.id = 0);
                place(&mut v, two, from, facing);
                ticks(&mut v, 20);
                if two { v.coop.as_mut().unwrap().partners[0].player.hook_ammo = 5 } else { v.player.as_mut().unwrap().hook_ammo = 5 }
                sight(&mut v, two, 'l', true);
                ticks(&mut v, 2);
                sight(&mut v, two, 'l', false);
                // Up to it, and lock.
                aim(&mut v, two, 0, true);
                ticks(&mut v, 10);
                aim(&mut v, two, 0, false);
                sight(&mut v, two, 'r', true);
                ticks(&mut v, 40);
                let locked = who(&v, two).hook_target;
                sight(&mut v, two, 'f', true);
                ticks(&mut v, 3);
                sight(&mut v, two, 'f', false);
                let rope = who(&v, two).rope.is_some();
                let mut roped = 0;
                for _ in 0..200 {
                    v.update(TICK);
                    roped += !v.lasers.ribbons.is_empty() as usize;
                }
                let p = who(&v, two);
                (locked, rope, p.hook_ammo, p.pos.round(), roped > 0)
            };
            let (one, two) = (throw(false), throw(true));
            tried.fetch_add((one.0.is_some() && one.2 == 4) as usize, std::sync::atomic::Ordering::Relaxed);
            println!("P level {n} hook {k}: {one:?} / {two:?}");
            if one.0 != two.0 || one.1 != two.1 || one.2 != two.2 || one.3.distance(two.3) > 2.0 || one.4 != two.4 {
                bad.push(format!("hook {k}: {one:?} / {two:?}"));
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.join("\n"));
    if std::env::var_os("TS2_GAME_DIR").is_some() {
        assert!(tried.into_inner() > 0, "a hook was thrown");
    }
}

/// Warping works however long the two have been apart, the reminder long gone, and from a hold
/// that reaches its second while the partner is in the air: it waits for them to land.
#[test]
fn warping_works_long_after_the_reminder_has_gone() {
    let bad = each_level(|n| {
        let mut bad = Vec::new();
        for two in [false, true] {
            for jumping in [false, true] {
                let Some(mut v) = level(n) else { return bad };
                v.creatures = None;
                for _ in 0..30 {
                    v.update(TICK);
                }
                let home = who(&v, !two).pos;
                // `two` far off, on any floor there is.
                let far = v.world.marked_floors().into_iter().map(|(_, _, at)| at).filter(|at| at.distance(home) > ts2::coop::APART).max_by(|a, b| b.distance(home).total_cmp(&a.distance(home)));
                let Some(far) = far else { continue };
                place(&mut v, two, far - Vec3::Y * 6.0, 0);
                for _ in 0..420 {
                    v.update(TICK);
                }
                let p = who(&v, two);
                if p.health < 0 || p.dying != 0 || p.pos.distance(home) < ts2::coop::TOGETHER {
                    continue;
                }
                assert_eq!(v.coop.as_ref().unwrap().prompt(two as usize), None, "level {n}: the reminder is over");
                let mut came = false;
                for t in 0..150 {
                    if jumping && t == 50 {
                        press(&mut v, !two, true, true);
                    }
                    if two {
                        v.coop_key(KeyCode::Numpad3, true);
                    } else {
                        v.keys.insert(KeyCode::KeyG);
                    }
                    v.update(TICK);
                    came |= who(&v, two).pos.distance(who(&v, !two).pos) < 600.0;
                }
                if !came {
                    bad.push(format!("player {} didn't warp, partner jumping: {jumping}, on floor {}, {:?}", two as i32 + 1, who(&v, !two).on_floor, who(&v, two).pos));
                }
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Level 8's boss: the rocket (special object 0x19) is his homing missile's model. It flies with
/// each missile, and is out of sight high over the arena the rest of the time.
#[test]
fn the_level_8_rocket_is_only_seen_on_a_missile() {
    let Some(mut v) = level(8) else { return };
    let rocket = |v: &Viewer| Vec3::from(v.specials.get(0x19).unwrap().pos);
    let arena = Vec3::from(v.creatures.as_ref().unwrap().slots[BOSSES[7]].pos.map(|k| k as f32 / 32.0));
    v.update(TICK);
    assert!(rocket(&v).y < arena.y - 15000.0, "before the fight it's at {:?}", rocket(&v));
    // The fight, without its introduction.
    let y = v.world.floor_below(arena.x + 1500.0, arena.z, arena.y - 600.0).unwrap();
    place(&mut v, false, Vec3::new(arena.x + 1500.0, y, arena.z), 0);
    let (mut flown, mut missiles, mut was) = (0, 0, false);
    for _ in 0..1700 {
        let cr = v.creatures.as_mut().unwrap();
        if cr.boss.state < 2 {
            cr.boss.state = 2;
            cr.slots[BOSSES[7]].timer = 400;
        }
        v.script.as_mut().unwrap().cutscene = None;
        v.player.as_mut().unwrap().health = 14;
        v.update(TICK);
        // (Made after the particles' step, one first moves the tick after.)
        let m = v.particles.slots.iter().find(|p| p.typ == 0x72 && p.life > 0 && p.life < 399).map(|p| Vec3::from(p.pos.map(|k| k as f32 / 32.0)));
        let fresh = m.is_some() && !was;
        missiles += fresh as i32;
        was = m.is_some();
        match m {
            Some(at) if !fresh => {
                assert!(rocket(&v).distance(at) < 2.0, "the missile's at {at:?}, the rocket at {:?}", rocket(&v));
                flown += 1;
            }
            None => assert!(rocket(&v).y < arena.y - 15000.0, "no missile, the rocket's at {:?}", rocket(&v)),
            _ => {}
        }
    }
    println!("{missiles} missiles, {flown} ticks");
    assert!(missiles >= 3 && flown > 300, "{missiles} missiles, {flown} ticks");
}
