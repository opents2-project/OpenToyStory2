//! Level 13 (Airport Infiltration, data\level03\level1.*). Skipped unless TS2_GAME_DIR is set.

use glam::Vec3;
use std::{env, fs, path::PathBuf};
use ts2::formats::terrain;
use ts2::game::{Input, Player, World};

/// Runs forward for a second, lets go, and returns how far he slides and whether he was on a
/// slick floor.
fn run_and_stop(world: &World, at: Vec3) -> (f32, bool) {
    let mut p = Player::new(at);
    let dt = 1.0 / 60.0;
    for _ in 0..20 {
        p.update(world, Input::default(), dt);
    }
    for _ in 0..60 {
        p.update(
            world,
            Input {
                move_xz: [0.0, 1.0],
                ..Default::default()
            },
            dt,
        );
    }
    let slick = p.slick();
    let from = p.pos;
    for _ in 0..240 {
        p.update(world, Input::default(), dt);
    }
    (
        Vec3::new(p.pos.x - from.x, 0.0, p.pos.z - from.z).length(),
        slick,
    )
}

/// The oil (surface type 5) has little grip (0x436220, types 4–7): let go at a run and Buzz
/// slides on far further than on an ordinary floor.
#[test]
fn oil_is_slippery() {
    let Some(game) = env::var_os("TS2_GAME_DIR").map(PathBuf::from) else {
        return;
    };
    let t = terrain::parse(&fs::read(game.join("data/level03/TERR1.ALL")).unwrap()).unwrap();
    let world = World::from_terrain(&t);
    let (oil, slick) = run_and_stop(&world, Vec3::new(6000.0, -60.0, -21500.0));
    assert!(slick, "on the oil");
    let flat = World::from_triangles(vec![
        [
            Vec3::new(-1e5, 0.0, -1e5),
            Vec3::new(1e5, 0.0, 1e5),
            Vec3::new(1e5, 0.0, -1e5),
        ],
        [
            Vec3::new(-1e5, 0.0, -1e5),
            Vec3::new(-1e5, 0.0, 1e5),
            Vec3::new(1e5, 0.0, 1e5),
        ],
    ]);
    let (floor, _) = run_and_stop(&flat, Vec3::ZERO);
    eprintln!("slides {oil:.0} on oil, {floor:.0} on a floor");
    assert!(oil > floor * 3.0, "oil {oil}, floor {floor}");
}

/// The suitcases on the first belt leave through the invisible wall at its end. Buzz, riding one, is
/// stopped by the wall and it goes on without him.
#[test]
fn a_suitcase_doesnt_take_him_out_through_the_wall() {
    let Some(game) = env::var_os("TS2_GAME_DIR").map(PathBuf::from) else {
        return;
    };
    let t = terrain::parse(&fs::read(game.join("data/level03/TERR1.ALL")).unwrap()).unwrap();
    // (Where their paths take them along the belt.)
    for (case, z) in [(2, 6937.0), (5, 8087.0)] {
        let world = World::from_terrain(&t);
        let at = Vec3::new(11500.0, -2125.0, z);
        world.place_mover(case, at);
        world.clear_motion();
        // (It lies ahead of its own middle.)
        let x = at.x + 300.0;
        let top = world.floor_below(x, z, at.y - 400.0).expect("its top");
        let mut p = Player::new(Vec3::new(x, top - 6.0, z));
        let mut ridden = 0;
        for tick in 0..200 {
            p.update_with(&world, Input::default(), 1.0 / 60.0, &mut |_, w| w.move_mover(case, Vec3::X * 15.6));
            ridden += p.floor_mover.is_some_and(|m| m.0 == case) as i32;
            assert!(p.pos.x < 12949.0 - 125.0 + 0.05, "tick {tick}: suitcase {case} took him to {:?}", p.pos);
        }
        assert!(ridden > 60, "he rode suitcase {case} for {ridden} ticks");
        assert!(p.pos.x > 12700.0, "up to the wall: {:?}", p.pos);
    }
}

/// Two invisible walls meet in a corner beside the start of the third belt. Falling between it and
/// the belt's side, he isn't nudged in past the corner, from where he could walk out of the level.
#[test]
fn he_isnt_squeezed_out_past_a_corner() {
    let Some(game) = env::var_os("TS2_GAME_DIR").map(PathBuf::from) else {
        return;
    };
    let t = terrain::parse(&fs::read(game.join("data/level03/TERR1.ALL")).unwrap()).unwrap();
    let world = World::from_terrain(&t);
    let (corner, along) = (Vec3::new(12974.0, 0.0, 3050.0), Vec3::new(0.6427325, 0.0, 0.7660908));
    let front = Vec3::new(-along.z, 0.0, along.x);
    let mut least = f32::MAX;
    for (x, z, turn) in (0..8).flat_map(|i| (0..6).flat_map(move |k| (0..5).map(move |h| (i, k, h)))) {
        let mut p = Player::new(Vec3::new(12660.0 + 20.0 * x as f32, -5700.0, 2960.0 + 20.0 * z as f32));
        let r = (640.0 + 64.0 * turn as f32) / 4096.0 * std::f32::consts::TAU;
        for tick in 0..90 {
            p.update(&world, Input { move_xz: [r.sin(), r.cos()], ..Default::default() }, 1.0 / 60.0);
            let q = (p.pos - corner).with_y(0.0);
            let clear = if q.dot(along) > 0.0 && q.dot(front) > 0.0 { q.dot(front) } else { q.length() };
            least = least.min(clear);
            assert!(clear > 124.9 || q.dot(front) < -200.0, "tick {tick}: {clear} from the walls at {:?}", p.pos);
        }
    }
    eprintln!("nearest {least}");
}
