//! The Training Yard example level: every part of it does what it's there to show, and a bot
//! finishes it. On the player's own game data (TS2_GAME_DIR), for the pickups it borrows.
use std::path::Path;

use glam::Vec3;
use ts2::custom::{self, Run, Step};
use ts2::game::{Player, World, pad};
use ts2::pickups::{Event, Kind, Pickups};
use ts2::scenefile;

struct Yard {
    level: custom::Level,
    world: World,
    pickups: Pickups,
}

/// Metres with Blender's axes, as the level is made in.
fn at(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, -z, y) * custom::SCALE
}

fn yard() -> Option<Yard> {
    let game = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from)?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods/training-yard/levels/training-yard");
    let entry = custom::Entry::read("t".into(), dir, String::new());
    assert_eq!(custom::check(&entry, &game), Ok(Vec::new()));
    let base = ts2::campaign::level(2).unwrap().path(&game);
    let read = |ext| std::fs::read(base.with_extension(ext)).unwrap();
    let (raw, dat) = (read("raw"), read("dat"));
    let level = custom::load(&entry, &dat).unwrap();
    let (mut pickups, listed) = scenefile::pickups(ts2::formats::exe::level_number(&base).unwrap(), &dat, None, &level.scenes(&raw, &dat)).unwrap();
    custom::blank_pickups(&mut pickups, listed);
    let world = World::from_surfaces(&level.built.solids);
    Some(Yard { level, world, pickups })
}

impl Yard {
    fn player(&self, pos: Vec3) -> Player {
        let mut p = Player::new(pos);
        p.set_poles(self.level.built.poles.clone());
        p.set_ledges(self.level.built.ledges.clone(), self.level.built.zips.clone());
        p
    }
}

/// Towards `to`, jumping or not.
fn step(p: &mut Player, w: &World, to: Vec3, jump: bool, held: bool) {
    let d = ((to - p.pos) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
    p.tick_pad(w, [d.x, d.z], 0, jump, held, false);
}

#[test]
fn a_bot_finishes_it() {
    let Some(mut y) = yard() else { return };
    let start = y.level.built.scene.start.unwrap();
    let mut p = y.player(Vec3::from(start.pos));
    let mut run = Run::new(y.level.goal());
    let way = [at(10.0, 1.5, 0.0), at(10.0, 10.5, 0.0), at(10.0, 20.0, 0.0), at(0.0, 13.0, 0.0), at(0.0, 5.0, 0.0), at(0.0, 24.0, 0.0), at(0.0, 27.0, 0.0), at(0.0, 30.0, 0.0), at(0.0, 35.5, 0.0)];
    let (mut k, mut coins, mut ticks) = (0, 0, 0);
    loop {
        ticks += 1;
        assert!(ticks < 60 * 60, "stuck at {} near {:?} with {coins} coins", k, p.pos / custom::SCALE);
        let to = way[k.min(way.len() - 1)];
        // A step up ahead: jump it.
        let d = ((to - p.pos) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
        let ahead = y.world.floor_below(p.pos.x + d.x * 150.0, p.pos.z + d.z * 150.0, p.pos.y - 300.0);
        let jump = p.on_floor && ahead.is_some_and(|f| f < p.pos.y - 110.0);
        let held = jump || !p.on_floor;
        step(&mut p, &y.world, to, jump, held);
        for e in y.pickups.tick(p.pos.to_array(), p.pos.to_array()) {
            coins += matches!(e, Event::Collected { kind: Kind::Coin, .. }) as i32;
        }
        assert!(p.health >= 0);
        if (to - p.pos).length_squared() - (to.y - p.pos.y).powi(2) < 60.0 * 60.0 {
            k += 1;
        }
        if run.tick(&mut p, coins, 1, false) == Step::Finished {
            break;
        }
    }
    println!("finished in {} with {coins} coins", custom::clock(ticks));
    assert!(coins >= 8);
}

#[test]
fn its_parts_work() {
    let Some(y) = yard() else { return };
    let metres = |p: &Player| Vec3::new(p.pos.x, p.pos.z, -p.pos.y) / custom::SCALE;
    // The pole, then a jump onto the tower.
    let mut p = y.player(at(-9.0, 15.5, 0.0));
    for _ in 0..300 {
        let up = if p.pole_held().is_some() { pad::UP } else { 0 };
        p.tick_pad(&y.world, [0.0, 1.0], up, false, false, false);
        if metres(&p).z > 4.1 {
            break;
        }
    }
    assert!(p.pole_held().is_some() && metres(&p).z > 4.1, "up the pole: {:?}", metres(&p));
    step(&mut p, &y.world, at(-9.0, 20.0, 0.0), true, true);
    for _ in 0..60 {
        step(&mut p, &y.world, at(-9.0, 20.0, 0.0), false, true);
    }
    for _ in 0..30 {
        p.tick_pad(&y.world, [0.0; 2], 0, false, false, false);
    }
    assert!(p.on_floor && (metres(&p).z - 4.0).abs() < 0.1, "on the tower: {:?}", metres(&p));
    // The wire, to the other side.
    let mut p = y.player(at(-8.2, 20.0, 4.1));
    for _ in 0..10 {
        p.tick_pad(&y.world, [0.0; 2], 0, false, false, false);
    }
    let mut far = metres(&p);
    for t in 0..400 {
        step(&mut p, &y.world, at(-6.0, 20.0, 0.0), t == 5, t < 40);
        if p.zip == 2 {
            far = metres(&p);
        }
    }
    assert!(far.x > 7.0, "along the wire: {far:?}");
    // The wall's edge.
    let mut p = y.player(at(10.0, 24.0, 0.1));
    let mut hung = false;
    for t in 0..200 {
        step(&mut p, &y.world, at(10.0, 27.0, 0.0), t == 12, t > 11);
        hung |= p.ledge > 0;
    }
    assert!(hung && p.on_floor && metres(&p).z > 2.5, "up the wall: {:?}, hung {hung}", metres(&p));
    // How far up the guide says he jumps.
    for (double, low, high) in [(false, 0.5, 0.8), (true, 2.8, 3.4)] {
        let mut p = y.player(at(0.0, 2.0, 0.0));
        let mut top = 0.0f32;
        for t in 0..90 {
            p.tick_pad(&y.world, [0.0; 2], 0, t == 5 || (double && t == 22), t > 4, false);
            top = top.max(metres(&p).z);
        }
        println!("jump (double: {double}): {top} m");
        assert!((low..high).contains(&top), "double {double}: {top} m");
    }
    // The floors to keep off.
    for (at, dead) in [(at(-9.0, 4.0, 0.2), false), (at(-9.0, 9.5, 0.2), true)] {
        let mut p = y.player(at);
        for _ in 0..40 {
            p.tick_pad(&y.world, [0.0; 2], 0, false, false, false);
        }
        assert!(p.health < 14 && (p.health < 0) == dead, "{}", p.health);
    }
}
