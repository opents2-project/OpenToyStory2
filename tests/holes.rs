//! Places where Buzz used to go through a wall and out of the level, on the player's own game
//! data (TS2_GAME_DIR).
use glam::Vec3;
use ts2::formats::terrain;
use ts2::game::{Player, World};

/// One stretch of input: the stick's heading, jump held or not, and for how many ticks.
type Held = (i32, bool, usize);

/// Level 1, from a standstill at `at`. How far below the level's lowest floor he ends up, or
/// where he is.
fn play(at: Vec3, held: &[Held]) -> Option<Result<Vec3, Vec3>> {
    let Some(game) = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from) else {
        eprintln!("skipped: TS2_GAME_DIR not set");
        return None;
    };
    let t = terrain::parse(&std::fs::read(game.join("data/level01/TERRAIN.ALL")).unwrap()).unwrap();
    let w = World::from_terrain(&t);
    let mut p = Player::new(at);
    for _ in 0..30 {
        p.tick_pad(&w, [0.0; 2], 0, false, false, false);
    }
    let (mut was, mut over_nothing) = (false, 0);
    for &(h, jump, n) in held {
        let r = h as f32 / 4096.0 * std::f32::consts::TAU;
        for _ in 0..n {
            p.tick_pad(&w, [r.sin(), r.cos()], 0, jump, jump && !was, false);
            was = jump;
            over_nothing = if w.floor_below(p.pos.x, p.pos.z, p.pos.y - 200.0).is_none() { over_nothing + 1 } else { 0 };
            if over_nothing == 60 {
                return Some(Err(p.pos));
            }
        }
    }
    Some(Ok(p.pos))
}

/// The attic's wooden nook: he ran forward off its shelf, and through the front wall below.
#[test]
fn the_attic_nook_keeps_him_in() {
    let Some(end) = play(Vec3::new(19371.0, -6350.0, -102.0), &[(512, false, 300)]) else { return };
    assert!(end.is_ok(), "out of the house at {end:?}");
}

/// The living room's windowsill, in the corner behind the curtain: a double jump took him over
/// the ridge between two panes of the wall, and through it.
#[test]
fn the_windowsill_corner_keeps_him_in() {
    let jump = [(512, false, 4), (640, true, 24), (640, false, 11), (640, true, 24), (640, false, 60), (0, false, 150)];
    let Some(end) = play(Vec3::new(20320.0, 5370.0, 886.0), &jump) else { return };
    assert!(end.is_ok(), "out of the house at {end:?}");
}
