//! Writes the Training Yard example mod's geometry: `training_yard [level.glb]`. Everything in it
//! is plain blocks and named markers; see docs/modding-levels.md.
use ts2::glb::write::{Item, Paint, glb};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "mods/training-yard/levels/training-yard/level.glb".into());
    let block = |name: &str, middle: [f32; 3], size: [f32; 3], paint: usize| Item::Block { name: name.into(), middle, size, paint };
    let slab = |name: &str, from: [f32; 3], to: [f32; 3], width: f32, thick: f32, paint: usize| Item::Slab { name: name.into(), from, to, width, thick, paint };
    let empty = |name: &str, at: [f32; 3]| Item::Empty { name: name.into(), at, turn: 180.0 };
    let (ground, steps, metal, gold, slippery, hurt, deadly, blue) = (0, 1, 2, 3, 4, 5, 6, 7);
    let mut items = vec![
        empty("start", [0.0, -1.0, 0.1]),
        block("Yard", [0.0, 16.0, -0.5], [28.0, 40.0, 1.0], ground),
        // Straight on: steps to the goal.
        block("Step 1", [0.0, 24.0, 0.3], [5.0, 3.0, 0.6], steps),
        block("Step 2", [0.0, 27.0, 0.6], [5.0, 3.0, 1.2], steps),
        block("Step 3", [0.0, 30.0, 0.9], [5.0, 3.0, 1.8], steps),
        block("Top", [0.0, 35.0, 1.2], [10.0, 7.0, 2.4], blue),
        block("goal", [0.0, 36.0, 3.3], [1.0, 1.0, 1.8], gold),
        // Right: up a ramp, down a slide.
        slab("Ramp", [10.0, 3.0, 0.0], [10.0, 9.0, 2.4], 4.0, 0.3, steps),
        block("Ramp top", [10.0, 10.5, 1.2], [4.0, 3.0, 2.4], steps),
        slab("Slide", [10.0, 12.0, 2.4], [10.0, 18.0, 0.0], 4.0, 0.3, slippery),
        // Right, further on: a wall with an edge to hang from.
        block("Wall", [10.0, 28.0, 1.3], [6.0, 5.0, 2.6], blue),
        block("ledge", [10.0, 25.45, 2.55], [5.6, 0.1, 0.1], metal),
        empty("life", [10.0, 28.5, 3.2]),
        // Left: a pole up to a tower, and a wire down from it.
        block("Tower", [-9.0, 20.0, 2.0], [5.0, 5.0, 4.0], blue),
        block("pole", [-9.0, 17.2, 2.9], [0.15, 0.15, 5.8], metal),
        slab("zip", [-7.4, 20.0, 6.4], [8.0, 20.0, 3.6], 0.08, 0.08, metal),
        empty("battery", [-9.0, 20.0, 4.7]),
        // Left, nearer: what to keep off, and something to shoot.
        block("Hot floor", [-9.0, 4.0, 0.02], [4.0, 4.0, 0.04], hurt),
        block("Worse floor", [-9.0, 9.5, 0.02], [4.0, 3.0, 0.04], deadly),
        empty("enemy ZURG1", [-9.0, 30.0, 0.0]),
    ];
    let coins = [
        [0.0, 5.0, 0.7], [0.0, 9.0, 0.7], [0.0, 13.0, 0.7], [0.0, 24.0, 1.3], [0.0, 27.0, 1.9], [0.0, 30.0, 2.5],
        [10.0, 10.5, 3.1], [10.0, 20.0, 0.7], [10.0, 27.0, 3.3], [-10.0, 21.0, 4.7], [-8.0, 21.0, 4.7], [-9.0, 6.75, 0.7],
    ];
    items.extend(coins.iter().enumerate().map(|(k, at)| empty(&format!("coin.{k:03}"), *at)));
    let paint = |name, color| Paint { name, color };
    let paints = [
        paint("ground", [0.35, 0.6, 0.3]),
        paint("steps", [0.75, 0.55, 0.3]),
        paint("metal", [0.6, 0.65, 0.75]),
        paint("gold", [1.0, 0.8, 0.15]),
        paint("slippery", [0.55, 0.85, 1.0]),
        paint("hurt", [1.0, 0.45, 0.1]),
        paint("deadly", [0.8, 0.1, 0.1]),
        paint("blue", [0.3, 0.45, 0.8]),
    ];
    std::fs::write(&out, glb(&items, &paints, Some(&ts2::custom::check_tile()))).expect("written");
    println!("wrote {out}: {} things", items.len());
}
