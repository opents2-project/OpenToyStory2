//! The Dream Run example level: a bot runs, hops and slides it to the end in about ten seconds,
//! and a fall puts it all back for another go. On the player's own game data (TS2_GAME_DIR).
use std::path::Path;

use glam::Vec3;
use ts2::command::{Console, Scope, Triggers};
use ts2::course;
use ts2::custom::{self, Moving, Run, Step};
use ts2::formats::ngn;
use ts2::game::{Input, Player, World};
use ts2::scenefile;

struct Dream {
    world: World,
    moving: Vec<Moving>,
    triggers: Triggers,
    console: Console,
    run: Run,
    course: course::Run,
    player: Player,
    ticks: u64,
}

fn dream() -> Option<Dream> {
    let game = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from)?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods/dream-run/levels/dream-run");
    let entry = custom::Entry::read("t".into(), dir, String::new());
    assert_eq!(custom::check(&entry, &game), Ok(Vec::new()));
    let base = ts2::campaign::level(7).unwrap().path(&game);
    let read = |ext| std::fs::read(base.with_extension(ext)).unwrap();
    let (raw, dat) = (read("raw"), read("dat"));
    let level = custom::load(&entry, &dat).unwrap();
    let mut scenes = level.scenes(&raw, &dat);
    let mut ngn = ngn::parse(&std::fs::read(&base).unwrap()).unwrap();
    level.built.add_to(&mut ngn);
    let mut world = World::from_surfaces(&level.built.solids);
    let triggers = Triggers::new(level.file.scene.triggers.clone());
    let mut moving = Moving::take(&level.built, &mut ngn);
    for m in &mut moving {
        m.add_to(&mut world);
        if triggers.plays(m) {
            m.wait();
        }
    }
    for c in scenefile::take_still(&mut scenes) {
        assert!(c.rides.as_ref().is_none_or(|r| moving.iter().any(|m| m.called(r))), "{} rides nothing", c.creature);
    }
    let start = Vec3::from(level.built.scene.start.unwrap().pos);
    let course = course::Run::new(level.file.scene.course.clone().unwrap());
    Some(Dream { world, moving, triggers, console: Console::default(), run: Run::new(level.goal()), course, player: Player::new(start), ticks: 0 })
}

impl Dream {
    fn step(&mut self, input: Input) -> Step {
        let Dream { world, moving, player, .. } = self;
        player.run_ticks(world, input, 1, &mut |p, w| moving.iter_mut().for_each(|m| m.tick(w, p)));
        self.ticks += 1;
        self.course.tick(&mut self.player, 1);
        let done = self.run.tick(&mut self.player, 0, 1, false);
        self.triggers.tick(&mut Scope { player: &mut self.player, moving: &mut self.moving, coins: 0, ticks: self.ticks }, &mut self.console);
        done
    }
}

/// Metres with Blender's axes.
fn metres(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y) / custom::SCALE
}

/// The hops: how far along each floor ends (metres), and the middle of the next one (x, y).
const HOPS: [(f32, f32, f32); 4] = [(9.0, 0.0, 15.6), (17.2, 0.9, 23.6), (25.2, -0.8, 31.6), (33.2, 0.0, 40.0)];

/// Runs it: he jumps `early` metres before each edge and again `second` ticks later. The ticks it
/// took, or where he fell.
fn play(d: &mut Dream, early: f32, second: u32) -> Result<u64, Vec3> {
    let from = d.ticks;
    let mut hop = 0;
    let mut air: Option<u32> = None;
    loop {
        let at = metres(d.player.pos);
        let to = match HOPS.get(hop) {
            Some(h) => (h.1, h.2),
            // Down the slide's middle: its triggers are along it. Then the far side of the dial.
            None => {
                let ahead = d.triggers.list.iter().map(|t| metres(Vec3::from(t.pos))).filter(|t| t.y > at.y + 6.0).min_by(|a, b| a.y.total_cmp(&b.y));
                let t = ahead.unwrap_or(metres(Vec3::from(d.run.goal.unwrap().reach.unwrap())));
                (t.x, t.y)
            }
        };
        let (x, y) = (to.0 - at.x, to.1 - at.y);
        let n = x.hypot(y).max(0.01);
        let mut input = Input { move_xz: [x / n, y / n], ..Default::default() };
        if let Some(h) = HOPS.get(hop) {
            match &mut air {
                None if d.player.on_floor && at.y > h.0 - early => {
                    air = Some(0);
                    (input.jump, input.jump_held) = (true, true);
                }
                Some(t) => {
                    *t += 1;
                    input.jump_held = *t + 3 < second || *t >= second;
                    input.jump = *t == second;
                    if *t > second && d.player.on_floor {
                        air = None;
                        hop += 1;
                    }
                }
                _ => {}
            }
        }
        if d.step(input) == Step::Finished {
            return Ok(d.ticks - from);
        }
        if d.player.health < 0 || d.ticks - from > 60 * 30 {
            return Err(metres(d.player.pos));
        }
    }
}

#[test]
fn good_jumps_finish_it_unhurt() {
    for early in [0.4, 0.8, 1.2] {
        for second in [18, 22] {
            let Some(mut d) = dream() else { return };
            let health = d.player.health;
            let took = play(&mut d, early, second).unwrap_or_else(|at| panic!("{early} {second}: fell at {at}"));
            println!("{early} {second}: {took} ticks");
            assert!(took < 60 * 14 && d.player.health == health, "{early} {second}: {took} ticks, health {}", d.player.health);
        }
    }
}

/// Late second jumps fall short: then it's all put back, as the game does, and goes as at first.
#[test]
fn after_a_fall_it_builds_itself_again() {
    let (Some(mut fresh), Some(mut d)) = (dream(), dream()) else { return };
    let took = play(&mut fresh, 0.8, 22).unwrap();
    let start = d.player.pos;
    assert!(play(&mut d, 0.4, 40).is_err());
    d.player.respawn(start, 0);
    d.course.restart(&mut d.player);
    d.player.slide_speed = 1.0;
    d.moving.iter_mut().for_each(|m| m.reset());
    d.triggers = Triggers::new(std::mem::take(&mut d.triggers.list));
    let again = play(&mut d, 0.8, 22).unwrap();
    assert!(again.abs_diff(took) < 20, "{took} ticks, then {again}");
}
