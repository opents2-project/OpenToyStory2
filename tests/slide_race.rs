//! The Slide Race example level: a bot steps on the button, slides through every hoop and
//! finishes, by way of the gate and the door its triggers open. On the player's own game data
//! (TS2_GAME_DIR), for what it borrows.
use std::path::Path;

use glam::Vec3;
use ts2::command::{Console, Scope, Triggers};
use ts2::custom::{self, Moving, Run, Step};
use ts2::formats::ngn;
use ts2::game::{Input, Player, World};
use ts2::pickups::{Event, Kind, Pickups};
use ts2::scenefile;

struct Race {
    world: World,
    moving: Vec<Moving>,
    triggers: Triggers,
    pickups: Pickups,
    console: Console,
    run: Run,
    player: Player,
    coins: i32,
    ticks: u64,
}

fn race() -> Option<(Race, Vec<Vec3>)> {
    let game = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from)?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods/slide-race/levels/slide-race");
    let entry = custom::Entry::read("t".into(), dir, String::new());
    assert_eq!(custom::check(&entry, &game), Ok(Vec::new()));
    let base = ts2::campaign::level(7).unwrap().path(&game);
    let read = |ext| std::fs::read(base.with_extension(ext)).unwrap();
    let (raw, dat) = (read("raw"), read("dat"));
    let level = custom::load(&entry, &dat).unwrap();
    let mut scenes = level.scenes(&raw, &dat);
    assert_eq!(scenefile::take_still(&mut scenes).iter().filter(|c| c.creature == "HOOLA").count(), 13);
    let (mut pickups, listed) = scenefile::pickups(ts2::formats::exe::level_number(&base).unwrap(), &dat, None, &scenes).unwrap();
    custom::blank_pickups(&mut pickups, listed);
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
    let coins = level.file.scene.new_pickups.iter().map(|p| Vec3::from(p.pos.map(|v| v as f32))).collect();
    let start = Vec3::from(level.built.scene.start.unwrap().pos);
    let r = Race { world, moving, triggers, pickups, console: Console::default(), run: Run::new(level.goal()), player: Player::new(start), coins: 0, ticks: 0 };
    Some((r, coins))
}

impl Race {
    fn step(&mut self, move_xz: [f32; 2]) -> Step {
        let Race { world, moving, player, .. } = self;
        player.run_ticks(world, Input { move_xz, ..Default::default() }, 1, &mut |p, w| moving.iter_mut().for_each(|m| m.tick(w, p)));
        self.ticks += 1;
        for e in self.pickups.tick(self.player.pos.to_array(), self.player.pos.to_array()) {
            self.coins += matches!(e, Event::Collected { kind: Kind::Coin, .. }) as i32;
        }
        let done = self.run.tick(&mut self.player, self.coins, 1, false);
        self.triggers.tick(&mut Scope { player: &mut self.player, moving: &mut self.moving, coins: self.coins, ticks: self.ticks }, &mut self.console);
        done
    }

    fn towards(&mut self, to: Vec3) -> Step {
        let d = ((to - self.player.pos) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
        self.step([d.x, d.z])
    }
}

/// Metres with Blender's axes.
fn metres(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y) / custom::SCALE
}

/// The middle of the slide, metre by metre, as examples/slide_race.py lays it: the place and the
/// way down (radians, 0 along +z).
fn track() -> Vec<(Vec3, f32)> {
    let (mut at, mut heading, mut out) = (Vec3::ZERO, 0.0f32, Vec::new());
    for (metres, bend) in [(22, 0.0), (41, 90.0), (14, 0.0), (82, -180.0), (14, 0.0), (41, 90.0), (30, 0.0), (35, -90.0), (16, 0.0), (69, 180.0), (36, 0.0), (35, -90.0), (30, 0.0)] {
        for _ in 0..metres {
            heading -= f32::to_radians(bend) / metres as f32;
            at += Vec3::new(heading.sin(), 0.0, heading.cos()) * custom::SCALE;
            out.push((at, heading));
        }
    }
    out
}

/// How far along the track `p` is, how far to the right of its middle, and the way down there.
fn along(track: &[(Vec3, f32)], p: Vec3) -> (usize, f32, f32) {
    let flat = |a: Vec3| ((a - p) * Vec3::new(1.0, 0.0, 1.0)).length();
    let s = (0..track.len()).min_by(|&a, &b| flat(track[a].0).total_cmp(&flat(track[b].0))).unwrap();
    let (at, way) = track[s];
    (s, (p - at).dot(Vec3::new(way.cos(), 0.0, -way.sin())), way)
}

/// How a bot steers: how far ahead it looks (metres), and how hard it leans to a level unit off its
/// line and to an object unit a tick of drift.
#[derive(Debug, Clone, Copy)]
struct Style(usize, f32, f32);

/// Gets every hoop.
const GOOD: Style = Style(11, 0.004, 0.0015);

/// Rides down to the bottom; the coins it got, and the race.
fn ride(style: Style) -> Option<(i32, Race)> {
    let (mut r, coins) = race()?;
    let track = track();
    let hoops: Vec<(usize, f32)> = coins.iter().map(|c| along(&track, *c)).map(|(s, side, _)| (s, side)).collect();
    loop {
        let (s, side, way) = along(&track, r.player.pos);
        if s + 1 == track.len() {
            return Some((r.coins, r));
        }
        let ahead = track[(s + style.0).min(track.len() - 1)].1;
        let want = hoops.iter().find(|h| h.0 >= s).map_or(0.0, |h| h.1);
        let v = r.player.vel;
        let drift = v[0] as f32 * way.cos() - v[2] as f32 * way.sin();
        let lean = ((want - side) * style.1 - drift * style.2).clamp(-0.9, 0.9);
        r.step([(ahead + lean).sin(), (ahead + lean).cos()]);
        // (The slide drops 0.38 m to the metre from 95 m up.)
        let over = metres(r.player.pos).z - (95.0 - 0.38 * s as f32);
        assert!(over > -4.0 && r.player.health >= 0, "{style:?} fell off at {s} m");
        assert!(r.ticks < 60 * 60, "{style:?} stopped at {s} m");
    }
}

#[test]
fn a_bot_goes_through_every_hoop() {
    let Some((coins, mut r)) = ride(GOOD) else { return };
    assert_eq!(coins, 13);
    let goal = Vec3::from(r.run.goal.unwrap().reach.unwrap());
    while r.towards(goal) != Step::Finished {
        assert!(r.ticks < 60 * 60, "not finished");
    }
}

/// However he's steered, nothing on the way keeps him or takes him off the slide.
#[test]
fn every_way_down_gets_to_the_bottom() {
    for ahead in [6, 8, 10, 12, 14] {
        for lean in [0.0015, 0.003, 0.004] {
            for ease in [0.0005, 0.001, 0.002] {
                if ride(Style(ahead, lean, ease)).is_none() {
                    return;
                }
            }
        }
    }
}

#[test]
fn the_gate_waits_for_the_button_and_the_pad_goes_back_up() {
    let Some((mut r, _)) = race() else { return };
    let start = r.player.pos;
    // Past the button, along the side: the gate stays shut.
    for _ in 0..60 {
        r.towards(start + Vec3::new(3000.0, 0.0, 0.0));
    }
    for _ in 0..240 {
        r.step([0.0, 1.0]);
    }
    assert!(metres(r.player.pos).y < 0.0 && r.console.text().is_empty(), "{:?}", metres(r.player.pos));
    let pad = Vec3::from(r.triggers.list.last().unwrap().pos);
    r.player.teleport(pad + Vec3::Y * 200.0);
    for _ in 0..30 {
        r.step([0.0; 2]);
    }
    assert!(r.player.pos.distance(start) < 100.0 && r.console.text()[0].contains("back"), "{:?}", metres(r.player.pos));
}

/// Whoever only steps on the button and lets go gets to the bottom too: no bend stops him, since
/// downhill is followed round it (it was once left as it lay before the bend).
#[test]
fn letting_go_gets_him_down() {
    let Some((mut r, _)) = race() else { return };
    while r.player.pos.z < custom::SCALE * 2.0 {
        r.step([0.0, 1.0]);
    }
    let bottom = Vec3::from(r.run.goal.unwrap().reach.unwrap()).y;
    let (mut slow, from) = (0, r.ticks);
    while r.player.pos.y < bottom - 100.0 {
        r.step([0.0; 2]);
        let v = (r.player.vel[0] as f32).hypot(r.player.vel[2] as f32);
        slow += (v < 300.0) as i32;
        assert!(r.player.health >= 0 && r.ticks - from < 60 * 90, "stopped at {:?}", metres(r.player.pos));
    }
    assert!(slow == 0 && r.ticks - from < 60 * 38, "down in {} ticks, {slow} of them slow", r.ticks - from);
}
