//! Level 7's script. Skipped unless TS2_GAME_DIR is set.

use glam::Vec3;
use std::{env, fs, path::PathBuf};
use ts2::creatures::Creatures;
use ts2::formats::{exe, leveldat, ngn, packets, terrain};
use ts2::game::{Input, Player, World};
use ts2::script::Script;

#[allow(dead_code)]
struct L2 {
    world: World,
    specials: ts2::specials::Specials,
    script: Box<dyn Script>,
    boxes: ts2::boxes::Boxes,
    cr: Creatures,
}

fn load() -> Option<L2> {
    let game = env::var_os("TS2_GAME_DIR").map(PathBuf::from)?;
    let dir = game.join("data/level07");
    let e = exe::Exe::parse(fs::read(game.join("toy2.exe")).unwrap()).unwrap();
    let n = ngn::parse(&fs::read(dir.join("level.ngn")).unwrap()).unwrap();
    let t = terrain::parse(&fs::read(dir.join("TERRAIN.ALL")).unwrap()).unwrap();
    let lists = leveldat::parse(&fs::read(dir.join("level.dat")).unwrap()).unwrap();
    let world = World::from_terrain(&t);
    let mut specials = ts2::specials::Specials::new(&n);
    let random = fs::read(game.join("data/rand.dat")).unwrap();
    let script = ts2::script::for_level(7, &world, &mut specials, Some(&e), &lists, Some(random.clone())).unwrap();
    let boxes = ts2::boxes::Boxes::new(7, &lists, Some(&e), &world, &mut specials);
    let pk = packets::parse(&fs::read(dir.join("level.raw")).unwrap()).unwrap();
    let spawns: Vec<_> = pk.iter().flat_map(packets::spawns).collect();
    let mut cr = Creatures::new(&spawns, Some(&e), random);
    cr.load_shapes(&game.join("data"));
    Some(L2 { world, specials, script, boxes, cr })
}

/// In room 4 the dino's challenge starts; beaten (below 10 health) its fight ends and token
/// 4 appears.
#[test]
fn dino_fight() {
    let Some(mut l) = load() else { return };
    assert_eq!(l.cr.slots[0].id, 0x1A);
    let d = l.cr.slots[0].pos;
    let at = Vec3::from(d.map(|v| v as f32 / 32.0));
    eprintln!("dino at {at:?} room {:?}", l.world.room_at(at));
    let mut p = Player::new(at);
    p.on_floor = true;
    let mut hits = 0;
    for tick in 0..6000 {
        l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
        l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
        l.cr.hurts.clear();
        if l.script.cutscene.is_some() {
            l.script.cutscene = None;
        }
        if l.cr.boss.state == 2 && tick % 20 == 0 && l.cr.slots[0].rec.state == 7 {
            l.cr.hit(0, 0, 3);
            hits += 1;
        }
        if l.script.reveals.contains(&4) {
            break;
        }
    }
    eprintln!("{hits} hits, state {}, health {}", l.cr.boss.state, l.cr.slots[0].health);
    assert!(l.script.reveals.contains(&4), "token 4");
}

/// The first three path movers run from the start.
#[test]
fn paths_run() {
    let Some(mut l) = load() else { return };
    let p = Player::new(Vec3::new(0.0, -100000.0, 0.0));
    let start: Vec<Vec3> = [7, 8, 9].iter().map(|&m| l.world.mover_pos(m).unwrap()).collect();
    let mut far = [0.0f32; 3];
    for _ in 0..1200 {
        l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
        l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
        for (k, m) in [7, 8, 9].into_iter().enumerate() {
            far[k] = far[k].max((l.world.mover_pos(m).unwrap() - start[k]).length());
            // What's drawn of it from far off comes along.
            let at = |id: i32| l.specials.pos_obj(id).unwrap().map(|v| v >> 5);
            assert_eq!(at(0x12 + k as i32), at(0xF + k as i32), "mover {m}'s far copy");
        }
    }
    eprintln!("furthest {far:?}");
    assert!(far.iter().all(|&d| d > 50.0));
}

/// The office's drawers start shut with their locks in front of them, in sight from
/// the chair; a lock that's gone lets its drawer ride out.
#[test]
fn locked_drawers_start_shut() {
    let Some(mut l) = load() else { return };
    let mut p = Player::new(Vec3::new(3500.0, -2000.0, 12700.0));
    let tick = |l: &mut L2, p: &Player| {
        l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
        l.script.step_creatures(&l.world, &mut l.specials, p, &mut l.cr, 0);
    };
    tick(&mut l, &p);
    for (lock, mover, special) in [(7, 0xD, 0xC), (8, 0xC, 0xD), (9, 0xB, 0xE)] {
        let at = Vec3::from(l.cr.slots[lock].pos.map(|v| v as f32 / 32.0));
        let shut = l.world.mover_pos(mover).unwrap();
        assert_eq!(l.specials.pos_obj(special).unwrap().map(|v| (v >> 5) as f32), shut.to_array(), "drawer {mover:x} isn't drawn where it is");
        let from = at - Vec3::X * 2700.0;
        p.pos = from;
        assert!(l.world.sweep(from, at - from, 1.0).is_none(), "lock {lock} is behind something");
        for _ in 0..300 {
            tick(&mut l, &p);
        }
        assert_eq!(l.world.mover_pos(mover), Some(shut), "drawer {mover:x} moved with its lock on");
        // The laser bounces off; the disc launcher breaks it.
        let ray = |l: &mut L2| {
            let mut d = [2 * 2700 * 32, 0, 0];
            l.cr.laser_ray((from * 32.0).to_array().map(|v| v as i32), &mut d, 1, 0)
        };
        assert_eq!((ray(&mut l), l.cr.slots[lock].health), (4, 1), "the laser on lock {lock}");
        l.cr.discs_out = true;
        tick(&mut l, &p);
        assert_eq!(l.cr.slots[lock].rec.state, 5);
        l.cr.hit(lock, 0, 3);
        l.cr.discs_out = false;
        let mut out = shut;
        for _ in 0..600 {
            tick(&mut l, &p);
            out = out.min(l.world.mover_pos(mover).unwrap());
        }
        assert!(shut.x - out.x > 700.0, "drawer {mover:x} only came out to {out:?} from {shut:?}");
    }
}

/// The enemies' crate on the race track gives way to the pushable box that slides past it
/// (0x420F70).
#[test]
fn the_crate_gives_way_to_the_box() {
    let Some(mut l) = load() else { return };
    let mut p = Player::new(Vec3::from(l.cr.slots[0x13].pos.map(|v| v as f32 / 32.0)));
    let crate_at = l.cr.slots[0x13].pos;
    l.boxes.boxes[1].pos = [crate_at[0] + 0x20 * 100, crate_at[1], crate_at[2]];
    l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
    let (c, b) = (l.cr.slots[0x13].pos, l.boxes.boxes[1].pos);
    let apart = (((c[0] - b[0]) as f32).hypot((c[2] - b[2]) as f32) / 32.0).round();
    assert_eq!(apart, 700.0, "crate at {c:?}, box at {b:?}");
}

/// The hay bale throws him across the shop to the gumball machines, where a chick is: at a
/// seventh of the sine table's 16384, not of 4096.
#[test]
fn hay_bale_throws_him_to_the_gumball_machines() {
    let Some(mut l) = load() else { return };
    let mut p = Player::new(l.world.mover_pos(0xF).unwrap() - Vec3::Y * 40.0);
    p.on_floor = true;
    p.floor_mover = Some((0xF, Vec3::NEG_Y));
    p.stomp = -40;
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    let chick = Vec3::from(l.cr.slots[4].pos.map(|v| v as f32 / 32.0));
    let mut p = Player::new(l.world.mover_pos(0).unwrap() - Vec3::Y * 1500.0);
    let mut thrown = false;
    for _ in 0..600 {
        p.update_with(&l.world, ts2::game::Input::default(), 1.0 / 60.0, &mut |p, w| {
            l.script.step(w, &mut l.specials, p, &l.boxes);
        });
        thrown |= p.launched;
        if thrown && p.on_floor {
            break;
        }
    }
    eprintln!("thrown {thrown}, landed at {:?}, chick at {chick:?}", p.pos);
    assert!(thrown && p.pos.distance(chick) < 700.0, "landed at {:?}, the chick is at {chick:?}", p.pos);
}

/// Drops Buzz onto mover `m`'s top (above `at`, level units), running the script's pre-move
/// part each tick; returns him once he stands on it.
fn land_on(l: &mut L2, m: i32, at: Vec3) -> Player {
    let mut p = Player::new(at + Vec3::new(0.0, -300.0, 0.0));
    for _ in 0..240 {
        p.update_with(&l.world, ts2::game::Input::default(), 1.0 / 60.0, &mut |p, w| {
            l.script.step(w, &mut l.specials, p, &l.boxes);
        });
        if p.on_floor && p.floor_mover.is_some_and(|(id, _)| id == m) {
            return p;
        }
    }
    panic!("Buzz never stood on mover {m}: at {:?} on_floor {} {:?}", p.pos, p.on_floor, p.floor_mover);
}

/// Skateboard 1 (mover 10, special 0xB): Buzz landing on it starts it rolling towards −z; the
/// special follows it; from z = 0x42C60 it falls and bounces; below 0x104C0 it stops and
/// throws a rider.
#[test]
fn skateboard_one_rolls_when_landed_on() {
    let Some(mut l) = load() else { return };
    let home = l.world.mover_pos(10).unwrap();
    let mut p = land_on(&mut l, 10, home);
    let mut low = home;
    let mut thrown = false;
    for tick in 0..2400 {
        p.update_with(&l.world, ts2::game::Input::default(), 1.0 / 60.0, &mut |p, w| {
            l.script.step(w, &mut l.specials, p, &l.boxes);
        });
        let at = l.world.mover_pos(10).unwrap();
        low = low.max(at);
        if tick == 120 {
            assert!(at.z < home.z - 100.0, "the skateboard did not roll: {at:?}");
            let s = l.specials.pos_obj(0xB).unwrap().map(|v| v >> 5);
            assert!((s[2] as f32 - at.z).abs() < 80.0, "special 0xB did not follow: {s:?} vs {at:?}");
        }
        thrown |= !p.on_floor && p.vel[1] < -0x800 && at.z * 32.0 < 0x104C0 as f32 + 200.0;
    }
    let end = l.world.mover_pos(10).unwrap();
    eprintln!("skateboard 1: {home:?} -> {end:?}, thrown {thrown}");
    assert!(end.z * 32.0 < 0x104C0 as f32 + 0x6A4 as f32, "it did not reach its stop: {end:?}");
    assert!(end.y > home.y + 1000.0, "it did not fall: {end:?}");
    assert!(thrown, "Buzz was not thrown at the end");
}

/// Skateboard 2 (mover 0xE, special 0x18) rolls to z = 0x2300 (level units), turns round, rolls
/// back and rests again.
#[test]
fn skateboard_two_rolls_and_returns() {
    let Some(mut l) = load() else { return };
    let home = l.world.mover_pos(0xE).unwrap();
    let mut p = land_on(&mut l, 0xE, home);
    let mut far = home;
    for _ in 0..2400 {
        p.update_with(&l.world, ts2::game::Input::default(), 1.0 / 60.0, &mut |p, w| {
            l.script.step(w, &mut l.specials, p, &l.boxes);
        });
        let at = l.world.mover_pos(0xE).unwrap();
        far = far.min(at);
    }
    let end = l.world.mover_pos(0xE).unwrap();
    eprintln!("skateboard 2: {home:?} -> far {far:?} -> {end:?}");
    assert!(far.z < 0x2300 as f32 + 60.0, "it did not roll far enough: {far:?}");
    assert!(end.z > far.z + 1000.0, "it did not come back: {end:?}");
}

/// "Ride the HayBale" (0x421340): stomping the button tips it, starts the 45-second
/// countdown and sets the bale bobbing; standing on the bale throws Buzz towards 0xB90.
#[test]
fn hay_bale_ride() {
    let Some(mut l) = load() else { return };
    let button = l.world.mover_pos(0xF).unwrap();
    let bale0 = l.world.mover_pos(0).unwrap();
    let mut p = Player::new(button - Vec3::Y * 40.0);
    p.on_floor = true;
    p.floor_mover = Some((0xF, Vec3::NEG_Y));
    // Standing there does nothing.
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    assert_eq!(l.script.race, 0);
    p.stomp = -40;
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    p.stomp = 0;
    p.floor_mover = None;
    // The countdown shows from the next tick.
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    assert_eq!(l.script.race, 2, "the ride runs as a challenge");
    assert_eq!(l.script.laps, 0xA8C / 60 + 100);
    assert_eq!(
        l.world.mover_turn(0xF),
        [0, 0, -0x180],
        "the button tips down"
    );
    assert!(l.script.put_out.contains(&(0, 1)));
    p.stomp = 0;
    p.floor_mover = None;
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for _ in 0..600 {
        l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
        let y = l.world.mover_pos(0).unwrap().y;
        lo = lo.min(y);
        hi = hi.max(y);
    }
    eprintln!("bale y {} .. {} (rest {})", lo, hi, bale0.y);
    assert!(
        hi - lo > 200.0 && hi - lo < 600.0,
        "the bale bobs: {lo}..{hi}"
    );
    // On the bale: thrown.
    p.on_floor = true;
    p.floor_mover = Some((0, Vec3::NEG_Y));
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    assert!(!p.on_floor && p.vel[1] < 0, "thrown up");
    assert_eq!(p.facing, 0xB90);
    // The bale tips back to −0x708 (raw) to throw.
    p.floor_mover = None;
    let mut most = 0;
    for _ in 0..60 {
        l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
        most = most.min(l.world.mover_turn(0)[2]);
    }
    assert!(most <= -0x1B0, "tipped back: {most}");
    // Leaving the bale's end of the room ends the ride and lifts the button.
    p.pos.z = 0.0;
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    assert_eq!(l.script.race, 0);
    assert_eq!(l.world.mover_turn(0xF), [0; 3]);
}

/// All the way down the rope in the dinosaur's room (0x436B49): the slide is no fall, so he keeps
/// his grip, can climb again at any time, and lands on his feet at the bottom.
#[test]
fn a_long_slide_down_a_rope_is_no_fall() {
    use ts2::game::pad;
    let Some(l) = load() else { return };
    let lists = leveldat::parse(&fs::read(PathBuf::from(env::var_os("TS2_GAME_DIR").unwrap()).join("data/level07/level.dat")).unwrap()).unwrap();
    let rope = leveldat::poles(&lists)[1];
    assert!(rope.length > 4000 * 32);
    let top = Vec3::from(rope.pos.map(|v| v as f32 / 32.0)) - Vec3::Y * (rope.length as f32 / 32.0 - 500.0);
    for back_up in [false, true] {
        let mut p = Player::new(top);
        p.set_poles(leveldat::poles(&lists));
        p.tick_pad(&l.world, [0.0; 2], 0, false, false, false);
        assert!(p.climb > 0, "on the rope");
        for t in 0..400 {
            p.tick_pad(&l.world, [0.0; 2], pad::DOWN, false, false, false);
            if p.climb <= 0 || back_up && t == 100 {
                break;
            }
            assert!((0..2).contains(&p.fall_timer), "falling at tick {t}, y {}", p.pos.y);
        }
        if back_up {
            let y = p.pos.y;
            for _ in 0..60 {
                p.tick_pad(&l.world, [0.0; 2], pad::UP, false, false, false);
            }
            assert!(p.climb > 0 && p.pos.y < y - 400.0, "climbs again: {y} to {}", p.pos.y);
        } else {
            assert!(p.climb <= 0 && p.pos.y > top.y + 3500.0, "down: {}", p.pos.y);
        }
    }
}

/// The Rooster's second round (from 0x422338): the token shows, and goes again if the clock runs
/// out (0x42248F); taken in time, the gate stays up.
#[test]
fn the_eggs_token_goes_when_time_is_up() {
    let Some(mut l) = load() else { return };
    let p = Player::new(Vec3::new(0.0, 0.0, -9000.0));
    let step = |l: &mut L2, ticks: usize| {
        let mut seen = (Vec::new(), Vec::new());
        for _ in 0..ticks {
            l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
            if let Some(c) = l.script.cutscene.take() {
                seen.0.extend(c.token);
            }
            seen.0.append(&mut l.script.reveals);
            seen.1.append(&mut l.script.hides);
        }
        seen
    };
    l.cr.slots[13].flags |= 0x200;
    step(&mut l, 5);
    assert_eq!(l.script.race, 2);
    l.cr.slots[6].id = 0;
    step(&mut l, 2);
    assert_eq!(l.script.race, 0, "the egg reached");
    for in_time in [false, true] {
        l.cr.slots[13].flags |= 0x200;
        assert_eq!(step(&mut l, 5), (vec![2], vec![]));
        assert_eq!(l.script.race, 2);
        if in_time {
            l.script.tokens |= 4;
        }
        assert_eq!(step(&mut l, 64 * 40), (vec![], if in_time { vec![] } else { vec![2] }));
        assert_eq!(l.script.race, 0);
    }
}

/// The boxes in the stockroom that go up and down start a unit off their paths, so the first rise
/// drifts sideways. Standing against the level's boundary wall on one, he stays in front of it: from
/// a unit behind he could walk out of the level.
#[test]
fn a_rising_box_doesnt_carry_him_behind_the_wall() {
    let Some(mut l) = load() else { return };
    let limit = -14989.0 + 125.0;
    let top = l.world.floor_below(-14700.0, 22096.0, -9000.0).expect("the box");
    let mut p = Player::new(Vec3::new(limit + 0.75, top - 6.0, 22096.0));
    let mut high = f32::MAX;
    for t in 0..700 {
        // Still for the ride, then up against the wall.
        let input = Input { move_xz: if t < 500 { [0.0; 2] } else { [-1.0, 0.0] }, ..Default::default() };
        p.update_with(&l.world, input, 1.0 / 60.0, &mut |p, w| {
            l.script.step(w, &mut l.specials, p, &l.boxes);
        });
        l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
        high = high.min(p.pos.y);
        assert!(p.pos.x > limit - 0.05, "tick {t}: {} behind the wall's limit at {:?}", limit - p.pos.x, p.pos);
    }
    assert!(high < top - 2000.0, "the box took him up: {top} to {high}");
}

/// Standing on an office drawer as it slides shut, he's stopped by the front of the cabinet, not
/// taken inside it.
#[test]
fn a_closing_drawer_doesnt_take_him_into_the_cabinet() {
    for (mover, top, z) in [(13, -2449.0, 12749.0), (12, -2449.0, 14749.0), (11, -3199.0, 16749.0)] {
        let Some(mut l) = load() else { return };
        for s in 7..=9 {
            (l.cr.slots[s].health, l.cr.slots[s].respawn) = (0, i32::MAX);
        }
        let mut p = Player::new(Vec3::new(4300.0, -40.0, 14000.0));
        let (mut x, mut ridden) = (l.world.mover_pos(mover).unwrap().x, 0);
        // Put on it, by the cabinet, each time it's all the way out, and left alone.
        let mut out = false;
        for t in 0..6000 {
            p.update_with(&l.world, Input::default(), 1.0 / 60.0, &mut |p, w| l.script.step(w, &mut l.specials, p, &l.boxes));
            l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
            l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
            let now = l.world.mover_pos(mover).unwrap().x;
            let closing = now > x + 1.0;
            if closing && !out {
                p = Player::new(Vec3::new(6050.0, top - 20.0, z));
            }
            out = closing;
            x = now;
            if closing && p.on_floor && p.floor_mover.is_some_and(|m| m.0 == mover) {
                ridden += 1;
            }
            assert!(p.pos.x < 6126.0 || p.pos.y < -3990.0, "drawer {mover} took him into the cabinet: {:?} at tick {t}", p.pos);
        }
        eprintln!("drawer {mover}: rode it shut for {ridden} ticks, ended at {:?}", p.pos);
        assert!(ridden > 20, "he never rode drawer {mover}");
    }
}

/// The bicycles' wheels turn, drawn and solid alike.
#[test]
fn the_bicycle_wheels_turn() {
    let Some(mut l) = load() else { return };
    let mut p = Player::new(Vec3::new(-4001.0, -8.0, -10388.0));
    for _ in 0..100 {
        l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
    }
    for (special, spin) in [(7, 0x24), (6, 0x2C), (4, 0x24), (5, 0x2C)] {
        assert_eq!(l.specials.angles(special), Some([0, 0, (spin * 100 & 0x3FFF) >> 2]), "wheel {special}");
    }
}

/// The two hula hoops roll down the aisle again and again: at the far end each goes, and sets
/// off again a little later. The big box pushed into the aisle turns them back.
#[test]
fn the_hula_hoops_keep_rolling() {
    let Some(mut l) = load() else { return };
    l.cr.always_active = true;
    let mut p = Player::new(Vec3::new(-14600.0, -8.0, 4500.0));
    let (mut starts, mut last) = ([0; 2], [0; 2]);
    for _ in 0..2400 {
        l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
        l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
        l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
        for k in 0..2 {
            let z = l.cr.slots[10 + k].pos[2] / 32;
            starts[k] += (z < last[k] - 3000) as i32;
            last[k] = z;
            assert!(z < 9200, "hoop {k} at {z}");
        }
    }
    eprintln!("the hoops started again {starts:?} times");
    assert!(starts.iter().all(|&n| n >= 3), "they stop rolling: {starts:?}");
    l.boxes.boxes[0].pos = [-14200 * 32, 0, 5000 * 32];
    let mut back = false;
    for _ in 0..1200 {
        l.script.step(&l.world, &mut l.specials, &mut p, &l.boxes);
        l.cr.tick(&l.world, p.pos_obj(), p.pos_obj());
        l.script.step_creatures(&l.world, &mut l.specials, &p, &mut l.cr, 0);
        let c = &l.cr.slots[10];
        back |= c.vel[2] < 0;
        assert!(c.health == 0 || c.pos[2] <= (5000 - 1216) * 32, "through the box: {:?}", c.pos);
    }
    assert!(back, "the box doesn't turn them back");
}
