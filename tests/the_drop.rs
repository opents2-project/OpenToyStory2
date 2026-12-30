//! The Drop example level: whoever steps off the plank and lets go falls clear of everything and
//! lands on the podium, and the crowd goes back for another go. On the player's own game data
//! (TS2_GAME_DIR).
use std::path::Path;

use glam::Vec3;
use ts2::creatures::Creatures;
use ts2::custom;
use ts2::formats::packets;
use ts2::game::{Input, Player, World};

fn level() -> Option<(custom::Level, Vec<packets::Spawn>)> {
    let game = std::env::var_os("TS2_GAME_DIR").map(std::path::PathBuf::from)?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods/the-drop/levels/the-drop");
    let entry = custom::Entry::read("t".into(), dir, String::new());
    // (Only that it can't be finished.)
    assert_eq!(custom::check(&entry, &game).map(|p| p.len()), Ok(1));
    let base = ts2::campaign::level(10).unwrap().path(&game);
    let level = custom::load(&entry, &std::fs::read(base.with_extension("dat")).unwrap()).unwrap();
    let raw = std::fs::read(base.with_extension("raw")).unwrap();
    let spawns = packets::parse(&raw).unwrap().iter().flat_map(packets::spawns).collect();
    Some((level, spawns))
}

#[test]
fn he_falls_onto_the_podium() {
    let Some((level, _)) = level() else { return };
    let mut world = World::from_surfaces(&level.built.solids);
    // How long he holds forward: until he's off, or on into the fall.
    for held in [55, 60, 70] {
        let mut p = Player::new(Vec3::from(level.built.scene.start.unwrap().pos));
        let (mut ticks, mut flailed) = (0, false);
        while ticks < 60 || !p.on_floor {
            let move_xz = if ticks < held { [0.0, 1.0] } else { [0.0; 2] };
            p.run_ticks(&mut world, Input { move_xz, ..Default::default() }, 1, &mut |_, _| {});
            ticks += 1;
            flailed |= p.fall_timer == 0x50;
            assert!(ticks < 600, "still falling at {}", p.pos);
        }
        let metres = Vec3::new(p.pos.x, p.pos.z, -p.pos.y) / custom::SCALE;
        println!("held {held}: down in {ticks} ticks at {metres}");
        assert!((metres.z - 3.4).abs() < 0.1 && flailed && p.health == 14 && ticks > 300, "{held}: {metres} in {ticks}");
    }
}

#[test]
fn the_crowd_goes_back_where_it_was() {
    let Some((level, spawns)) = level() else { return };
    assert!(level.file.scene.creatures.len() >= 1000);
    let mut cr = Creatures::new(&spawns, None, vec![7; 0x1000]);
    let places = |cr: &Creatures| cr.slots.iter().map(|c| (c.pos, c.health)).collect::<Vec<_>>();
    let first = places(&cr);
    for c in &mut cr.slots {
        c.pos[0] += 5000;
        c.health = 0;
    }
    assert_ne!(places(&cr), first);
    cr.restart_all();
    assert_eq!(places(&cr), first);
}
