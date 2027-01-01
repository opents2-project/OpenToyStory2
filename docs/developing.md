# Developing OpenToyStory2

Everything about the project's state and how to work on it, in one place. Players should start with the [README](../README.md).

OpenToyStory2 is a clean-room reimplementation of the 1999 PC game *Toy Story 2: Buzz Lightyear to the Rescue* (Traveller's Tales / Activision), written in Rust. The original exe's behaviour was worked out with Ghidra and a disassembler, then written again from that understanding. **The repository contains no game data and no original code**, apart from the app icon (a picture of the game's Pizza Planet token). Everything else is read at runtime from the player's own copy of the game. It is packaged in the spirit of [OpenMW](https://openmw.org): an installer, a launcher and the engine.

| Document | What's in it |
|---|---|
| This file | Status, known issues, ground rules, building, code layout, tests, tools, deviations |
| [docs/capture.md](capture.md) | Offscreen screenshots, video, camera paths, input recording |
| [docs/opents2-design.md](opents2-design.md) | The launcher and installer's design, and the plans for the mod file system and level editor |
| [mods/README.md](../mods/README.md) | The mod format |
| [docs/modding-levels.md](modding-levels.md) | Making your own levels, in Blender or the level editor |
| [AGENTS.md](../AGENTS.md) | Working rules for AI agents |
| [docs/formats/](formats/) | The game's file formats |
| [docs/re/functions.md](re/functions.md) | Every identified exe function and global |

## Contents

1. [Status](#status)
2. [Known issues](#known-issues)
3. [Ground rules](#ground-rules)
4. [Building and running](#building-and-running)
5. [How the code is laid out](#how-the-code-is-laid-out)
6. [Tests](#tests)
7. [Tools](#tools)
8. [Working on the port](#working-on-the-port)
9. [Deviations from the original](#deviations-from-the-original)
10. [Roadmap](#roadmap)

## Status

**Beta.** All 15 campaign levels, the front end, saves, music and movies are in, and the game can be played from start to finish.

- **Level 1 (Andy's House)** is signed off by the project's playtester and is the regression reference.
- **Levels 2–15** have been through nine rounds of playtest reports. Every report that could be reproduced has been fixed against the original's code, with a regression test. A full sign-off is still to come.
- **OpenToyStory2 phase 1** (the launcher and installer) is done. Mods are supported through `mod.toml` files; the example mods in `mods/` ship with the launcher.

**Separate custom levels** (Dec 2026) are built in all three planned stages, with moving objects. The owner has built a level with Blender and played it; a full hand test is still to come. Released in 0.3.0. See [Custom levels progress](#custom-levels-progress).

**Local co-op** (Dec 2026) is playable but **not signed off**: the engine, split screen, character select and shared rules are in, and every level's script now plays for either player (30 Dec 2026, tested by code). Released in 0.3.0 as a beta. See [Co-op progress](#co-op-progress): "Where it stands" has the hand test and the known gaps, and its rules apply before changing Buzz, creatures, pickups or level scripts.

**Controller support** (Dec 2026) is built and tested with a simulated controller, through `gilrs`. **No physical controller has been tried** (the owner has none), so still unverified: Xbox and PlayStation pads, plugging one in mid-game, how the camera speed and dead zone feel. There is no rumble, and the skateboard mod has no controller button. The controls are in README.md.

### What's in

- **Buzz:** running, jumping, double jump, stomp, spin attack and charged super spin; the laser and its charged shot; first-person aiming with target lock; poles, ledge grabs, mantling, zip lines, swing bars, pushing boxes and swimming; springs; rocket boots, hover boots, the disc launcher and the grappling hook; getting hurt, dying and lives.
- **World:** the original collision data (including the invisible boundary walls), movers that switch on and off, slide, tilt and carry Buzz, platforms on scripted paths, conveyors, slippery and sliding floors, and room detection.
- **Camera:** the original follow camera with its collision, the cutscene and talk cameras, look-at scenes and camera shake.
- **Creatures:** the shared behaviour-script interpreter, hit shapes, combat and coin drops, and type-specific routines for the enemies, characters and bosses of every level.
- **Pickups:** coins, batteries, extra lives, tokens (with their appear animation), the shield, power-ups, info signposts and ability-locked items.
- **Level scripts:** all 15 levels, with their characters, gadgets, challenges, races and bosses. Each `src/levelN.rs` module doc lists what it covers and what isn't ported.
- **HUD and conversations:** lives, batteries, coins, charge meters, challenge countdowns and boss bars; typed speech boxes; the "keep playing / exit level" token menu.
- **Effects:** particles from the exe's own tables, floor shadows, lens flares, moving lights, animated textures, rain and lightning.
- **Front end:** the startup screens and logo movies, title and main menu, options (with control remapping), the Etch A Sketch level select with its flying camera and token gates, results and "boss defeated" screens, eight save slots, the film viewer, credits, the attract demo and game over.
- **Sound:** positional sound effects and jingles, the original stereo music chosen as the exe chooses it, and the disc's MPEG-1 movies.
- **Rendering:** the original two-pass level draw (low-detail set in the distance, detailed set close up), back-face culling per material, Level 4's room/portal visibility, and drawing between game ticks so it is smooth on high refresh rate displays.

## Known issues

**Reported but not reproduced** (needs the reporter's spot or steps)
- Level 4: Buzz clipping through the hanging iron bar and the digger's scoop. Fixes went in (mover sweep, scoop ride) without a test reproducing the report.
- Level 13: oily footprints. They are ported and appear on ordinary floor after the oil.
- Level 14: "things not animated" (which things is unknown).

**Kept as the original does it**
- Level 2's pool float has no collision on its head; the original has none either.
- Power-ups come back 400 ticks (6.7 s) after being taken, one at a time.

**Collision**
- A body that starts inside an edge cylinder ignores that edge, as 0x4813B0 does.
- Being carried sideways by a mover stops at walls (a deviation, below); turning movers carry Buzz only where a level script asks.
- Open edges in levels 5, 7, 8 and 10 found by `examples/clipsweep.rs` are unverified against the original.

**Drawing**
- Room culling is applied to Level 4 only, on purpose. Creatures and pickups aren't room-gated.
- The far set's near clip of 10000 isn't applied; creatures are drawn within 10176 rather than from the original's active list.
- The follow camera aims at Buzz's chest; the exe's aim is flatter (about 4° down instead of 14°). Unchanged pending a decision.

**Bosses**
- Per-type death sounds from the shared kill (0x405D20).
- Level 9: the lights, and the camera's every-0x1E-tick pick.
- Level 15: the swing outside phase 2, and boss 3's hurt voice.
- The dino fires from a fixed offset, not node 1. Campaign level 3's dust uses the boss's height, not the floor's.

**Not done**
- The shield slowing Buzz; some one-off light flashes (level 8's boss hitting Buzz among them).
- Camera shake isn't cleared when the camera resets (it lasts at most 40 ticks).
- With a low ceiling just above Buzz the follow camera can drift through it (the exe does the same).
- Level 5's underwater fog. Level 8's "cannon" is still to be checked against the original.
- Health isn't carried between levels, and the volume settings aren't saved.
- **About 1 in 100 `ts2-viewer --shot` runs crashes while closing** (exit code 0xC0000409), after the picture is written. Release 0.2.0 does it too (3 of 200 runs; 2 of 208 in Dec 2026). It can fail `crates/launcher/tests/launch.rs` at random: run it again. The cause isn't known, nor whether closing the game's window can do it.

## Ground rules

- **No original data in the repository.** No `.all`, `.ngn`, `.raw`, `.wav` or `.mpg` files, no exe bytes and no decompiled C (`.gitignore` enforces the file types). The game is still Disney/Activision copyright. The one exception is the app icon in `assets/icon/`, a picture of the Pizza Planet token made from the player's own install.
- **Behaviour comes from reading the original code**, then writing it again as idiomatic Rust; no line-by-line translation of decompiler output. Name things by what they do and cite the exe address in comments (`0x417680`).
- **Document what you find:** file formats in `docs/formats/`, functions in `docs/re/functions.md`, and every parser gets a test against a real install.
- **Deviations from the original** need a reason. Mark each one "Deviation:" in the code and list it [below](#deviations-from-the-original).
- `re/` (the Ghidra project and decompiler output), `local/` and `out/` are git-ignored and stay private.

### Source material

| Source | Notes |
|---|---|
| `toy2.exe` | MSVC, 32-bit, built 1999-10-29. D3D6 / DirectDraw / DirectInput / DirectSound / DirectShow, on Traveller's Tales' "nu3d" engine. The source of truth for behaviour. |
| `data\` | Levels as `.ngn` (written by TT's `pconv.exe` from the PS1 data), `.raw` packets, `.dat` point lists, `TERRAIN.ALL` collision, `sfx\*.wav`, `creatures.cfg`. |
| PS1 executables in `data\` | `SLUS_008.93`, `SLES_020.67`, `psx.exe`: the same logic in MIPS, for cross-reference. |
| The game disc | Music (23 WAVs in `audio\`) and movies (22 MPEG-1 streams named `.dll` in `rtlibs\`). |

Campaign order differs from the exe's internal level ids: campaign 3 (Bombs Away) is internal 6, and campaign 6 (Slime Time) is internal 3. Levels 11–15 are `level1.*` files in folders `level01`–`level05` (0x452FC0 subtracts 10); the `level11`–`level15` folders only hold converter configurations. See `src/campaign.rs`.

### Branches and what isn't in the repository

- Work goes to `dev`, and reaches `main` by pull request. Nothing is pushed straight to `main`.
- You need to bring or make these yourself: your installed copy of the game, the Ghidra output in `re/` ([how to make it](#the-decompiler-output), only for work on the original's behaviour) and a [replay baseline](#replay-digests).
- The README's download is the last release. `dev` and `main` can be ahead of it; "Status" above says what isn't released.

## Building and running

You need stable Rust with the MSVC build tools, and an installed copy of the PC game (by default `C:\Program Files\Disney Interactive\Toy Story 2`; set `TS2_GAME_DIR` if it's elsewhere). For music and movies, set `TS2_CD_DIR` to a folder containing the disc's `audio\` and `rtlibs\`, or put that path in a git-ignored `ts2-media.txt` in the repository folder.

The whole game, from the startup screens:

```bash
cargo run --release --bin ts2-viewer
```

One level by campaign number (1–15), in a free camera; F plays as Buzz and back, Escape closes:

```bash
cargo run --release --bin ts2-viewer -- --level 4
```

A level opened this way starts with every ability, so the gadget cages are open. Other flags: `--fullscreen`, `--mod <folder>` (repeatable), `--start x,y,z,facing` (plays at once from that point; level units, degrees), `--shot` (see [capture.md](capture.md)).

The launcher:

```bash
cargo run --release --bin opents2
```

### macOS (in development, branch `mac-dev`)

Needs Rust (`rustup`) and the Xcode command line tools (`xcode-select --install`). Everything the engine uses (wgpu on Metal, winit, rodio on Core Audio, gilrs, eframe, rfd) already supports macOS; the Windows-only parts are behind `cfg(windows)`.

```bash
cargo run --release --bin opents2      # the launcher, from source
tools/macos/build-app.sh               # target/macos/OpenToyStory2.app and a zip of it
tools/macos/build-app.sh --universal   # Apple Silicon and Intel in one app
```

The app holds both executables in `Contents/MacOS` (the launcher finds the engine beside itself, as on Windows) and the example mods in `Contents/Resources/mods`. It is signed ad hoc, not notarised, so the first launch needs right-click, Open (or `xattr -dr com.apple.quarantine OpenToyStory2.app` for a downloaded copy). The `macOS` GitHub Actions workflow (`.github/workflows/macos.yml`) runs the tests and builds the universal app on every push to `mac-dev`; the app is the run's `OpenToyStory2-macos` artifact.

**Getting the game, on every system.** The retail installer isn't needed (and on a Mac can't run): the launcher's Game Files tab copies the game off the disc instead, on Windows too, into `%APPDATA%\OpenToyStory2\game` there. A retail install still works on Windows; the launcher and the engine look for the copy first, then the install folder (`ts2::dirs::default_game_dir`). The buttons: **From disc image…** (`.iso`, or a raw `.bin`/`.img` and its `.cue`) or **From disc or folder…** (a mounted disc or a copy of one). It looks up to four folders deep for `toy2.exe` beside a `data` folder, and copies both into `~/Library/Application Support/OpenToyStory2/game` (`ts2::dirs::imported_game_dir`), keeping the disc's names (macOS's file system ignores case). The music and movies are copied as before, under Disc folder. If the disc keeps the game inside installer archives (`.cab`, `.z`, `.ins`), the launcher says so and names them; unpacking those isn't written yet. In that case, install the game with Wine, CrossOver or Whisky: the launcher's Find it also looks in `~/.wine`, `$WINEPREFIX` and CrossOver's and Whisky's bottles.

Not verified yet: any of this on a real Mac (CI is the first check: the container this was written in has no macOS SDK, so `coreaudio-sys` can't be built there), which layout the retail disc uses for the game, Retina window sizing, and mouse look (macOS supports only the `Locked` cursor grab, which the engine tries first). On Linux the copied names would need to match the engine's case; not handled.

| | Windows | macOS | Linux |
|---|---|---|---|
| Game (default) | `C:\Program Files\Disney Interactive\Toy Story 2` | `~/Library/Application Support/OpenToyStory2/game` | `$XDG_DATA_HOME/opents2/game` |
| Launcher settings, mods, disc copy | `%APPDATA%\OpenToyStory2` | `~/Library/Application Support/OpenToyStory2` | `$XDG_CONFIG_HOME/opents2` |
| Saves | `%APPDATA%\ts2-rust` | `~/Library/Application Support/ts2-rust` | `$XDG_DATA_HOME/ts2-rust` |

### Building the installer

Needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`):

```bash
powershell -ExecutionPolicy Bypass -File tools\installer\build.ps1
```

It builds the release `opents2` and `ts2-viewer` and writes `target\installer\OpenToyStory2-<version>-setup.exe`. The version comes from `crates/launcher/Cargo.toml`. The C runtime is linked statically (`.cargo/config.toml`), so players don't need the VC++ redistributable. The script also remaps the builder's home folder in the embedded source paths, so release executables don't contain a user name; a plain `cargo build --release` doesn't, so build releases with the script.

The installed launcher keeps its settings in `%APPDATA%\OpenToyStory2\opents2.toml` (`OPENTS2_HOME` overrides), mods in `mods\` beside it, the engine's last output in `last-run.log`, and a disc image's music and movies (about 370 MB) in `disc\`. Saves go to `%APPDATA%\ts2-rust` (`TS2_SAVE_DIR` overrides).

### Making a release

The README gives the installer's SHA-256, so build once, hash that file and upload that same file. Building again gives a different hash, even from the same code.

1. Set the version in `crates/launcher/Cargo.toml`, and build the installer as above. Nothing in `mods/` should be there that isn't meant for players: the installer takes the whole folder.
2. Check the programs in `target/release`: the [replay digests](#replay-digests), and that the launcher starts.
3. Put the new version's download link, file name and hash (`Get-FileHash`) in the README, and update "Status" here. Commit the version and these together.
4. Build the macOS app from the same commit: `tools/macos/build-app.sh --universal` on a Mac, or download the `OpenToyStory2-macos` artifact of the `macOS` workflow's run for that commit. Either gives `OpenToyStory2-<version>-macos.zip`; the version comes from the same `Cargo.toml`.
5. Merge `dev` into `main`, then at once publish a GitHub release: tag `v<version>` on `main`, with the Windows installer and the macOS zip attached under their own names. The README's Windows link is broken until then; its macOS button points at the latest release page. Linux players use the Windows installer through Wine, so there is no Linux file.
6. Download it with the README's button and compare the hash.

### The icon

The icon is the token's flat, face-on picture (level 1 special 0x39, mesh 395, texture `tex16`), rotated to the tilt it has in game. To regenerate it from your install (needs Pillow):

```bash
cargo run --release --example token_model -- "C:\Program Files\Disney Interactive\Toy Story 2" out\token
```

```bash
python tools/icon/make_icon.py out/token
```

It writes `assets/icon/opents2.ico`, the PNGs and the installer's wizard pictures. Then `python tools/icon/make_macos_icon.py` puts the token on macOS's rounded-square tile (`assets/icon/opents2-macos-1024.png`), which the app bundle and the launcher's Dock icon use on macOS.

## How the code is laid out

```
Cargo.toml            workspace; also the engine crate `ts2`
src/
  formats/            parsers: ngn, anim, terrain, leveldat, packets, exe, all, bmp
  game.rs             World (collision, movers, rooms, surfaces) and Player (Buzz's 60 Hz controller)
  buzz.rs             move-table animation (0x401000)
  camera.rs, look.rs  follow camera (0x4045E0); first person (0x4038E0)
  creatures.rs        creature slots, the behaviour-script interpreter (0x4076F0), per-type routines
  script.rs           the Script trait and Common level state; for_level builds a level's script
  level1.rs … 15.rs   each level's start-up and frame script, by internal id
  campaign.rs         campaign order and scene paths
  frontend.rs, save.rs, pause.rs, controls.rs
  bin/ts2-viewer/     gamepad.rs (controllers), capture.rs (recordings, camera paths), coop.rs (player 2's keys)
  pickups.rs, boxes.rs, rewards.rs, particles.rs, laser.rs
  hud.rs, dialog.rs, cutscene.rs
  audio.rs, music.rs, fmv.rs
  scene.rs, specials.rs, shadows.rs, flares.rs, lights.rs, texanim.rs, rain.rs
  coop.rs             co-op's game state: partners, the character select, coming back, warping
  custom.rs, glb.rs   mods' own levels: level.toml, goals, records; the .glb reader and a small writer
  modding.rs          mod.toml: [play_as], [first_person], [skate]
  exit_pose.rs        the level exit's "To infinity and beyond" pose
  bin/ts2-viewer.rs   the game: wgpu renderer, winit window, rodio audio, input, glue
  bin/ts2-tool.rs     asset audit and exporters
crates/launcher/      the launcher (`opents2`, egui)
crates/editor/        the level editor, shown as the launcher's "Level Editor" section
examples/             diagnostics (see Tools)
tests/                integration tests against a real install
mods/                 the example mods and the mod format's guide
assets/               the icon and the README's pictures
tools/                replay digests, icon generator, Inno Setup installer, Ghidra dump script
```

Rendering is wgpu + winit, sound rodio, movie video `oxideav-mpeg12video` and movie sound Symphonia. The launcher uses egui (eframe on the same wgpu and winit), rfd for folder pickers, and serde with toml for settings.

### Units and conventions

- Object units = level units × 32. `Player::pos` is in level units (f32); `pos_obj()` gives object units.
- +Y is **down**; floors face −Y.
- Angles are 12-bit (0x1000 a turn) in game code, 16-bit in `.ngn` instance rotations; the mover table uses 0x4000 a turn.
- 60 ticks a second.
- Scripts address movers by terrain link id − 1. A room is the low byte of a room-map object's flags.
- `level.dat` lists: 58 is reward sparkles and box spots, 60 ledges, 61 poles, 62 zip lines, 63 pickups, 65 room portals.
- Creature matrices turn Z first, then Y, then X. Node matrices are for row vectors (`v' = v · M`).
- Far-set (low-detail) specials take level units like the near set: where the exe passes `>> 7`, pass `>> 5`.
- The shader reads vertex colour RGB from bytes 1–3; anything that tints vertex colours must offset by one.
- Material mode bit 8 means no back-face culling (0x4B6760).
- Negative sound ids from scripts are jingles. Footsteps come from frame-list markers 0x81 / 0x82.
- The viewer draws between ticks (`Interp` in `ts2-viewer.rs`). Anything new that moves every tick and is drawn should be blended the same way, or it judders on fast displays.
- Front-end scenes: scene 0 is `level00\level.ngn`; the map is scene 16 (`level06\level1t1.ngn` for the level select, `level1t2.ngn` for the film viewer). Picture n is texture `bgrNN`. Menus are drawn on a 320-wide screen, the level select on a 512-wide one.

## Tests

Tests that need game data are skipped unless `TS2_GAME_DIR` is set; the movie test also needs the disc files (`TS2_CD_DIR`), and the launcher's disc-image tests need `TS2_DISC_IMAGE`.

```bash
set TS2_GAME_DIR=C:\Program Files\Disney Interactive\Toy Story 2
cargo test --release --workspace
```

About 430 tests cover parsing every level, movement and collision, combat and every boss's attacks, races and challenges, gadgets, the front end, saves and movie decoding. A skipped test isn't coverage, and a passing simulation isn't proof that a level plays correctly: check visual changes with a `--shot` render, and have a person play anything that matters.

If the game is running, cargo can't replace `ts2-viewer.exe`; build into another folder with `--target-dir`.

### Replay digests

A change to gameplay must leave single-player exactly as it was, tick for tick, unless changing it is the point. `tools/digests/digests.sh` (in Git Bash) plays a scripted run of all 15 levels and three recordings, and hashes the game state on every tick. It takes about 15 seconds.

The first time, make a baseline from a build without your changes. It depends on your copy of the game, so it isn't in the repository:

```bash
cargo build --release --target-dir target/claude --bin ts2-viewer
sh tools/digests/digests.sh target/claude/release/ts2-viewer.exe target/digests/base
```

Then, after a change, build again and compare. It should say "18 of 18 match":

```bash
sh tools/digests/digests.sh target/claude/release/ts2-viewer.exe target/digests/now target/digests/base
```

## Tools

**Offscreen screenshots and video:** `ts2-viewer [--level N] --shot out.png "<script>"` renders without a window and without sound. Script words include frame counts, `play`, `+Key` / `-Key`, `tp:x,y,z`, `fix:` cameras and `?`. The full list, with video, slow motion, camera paths and input replay, is in [capture.md](capture.md).

**Asset audit:** `cargo run --release --bin ts2-tool -- audit-levels "<game dir>"` parses the geometry, textures, models, point lists, spawns and collision of every campaign level.

**Diagnostics** (`cargo run --release --example <name> -- …`; most need `TS2_GAME_DIR`):

| Example | What it does |
|---|---|
| `cast` | Which creatures each level carries, with node and animation counts |
| `creatures [levelNN]` | Creature slots, records and behaviour scripts (`WORDS=n` for long scripts) |
| `nodes <ngn> <NAME>` | A creature's nodes with their rest-pose bounds |
| `bossanim <level> slot x y z [ticks]` | A creature slot tick by tick with Buzz held at a point |
| `exedump <type> <hex va> [n]` | Reads exe data tables by address (`i32`, `i16`, `u8`, `str`, `strs`) |
| `textures <ngn> [index out.bmp]` | An ngn's textures; writes one out |
| `sprite_dump <exe> <scene> [from to]` | The 2D sprite table a scene uses |
| `vcols <ngn> layer index` | An instance's draw batches: blend, texture, vertex colours |
| `materials`, `flagged <ngn>`, `overlap <ngn>` | Material modes; instances by flag bits; coplanar faces that z-fight |
| `under <ngn> box`, `zones <ngn> [zone]` | Instances in a region; instances by zone |
| `sky`, `backdrop <dir> out.png` | Each level's background picture and colours; one level's picture as a PNG |
| `lists <dir>` | `level.dat` point lists (`ALL=1` for every point) |
| `pickups <dir>`, `kinds <dir> <level>` | Pickups and specials; pickups by kind |
| `movers <dir>` | The level's movers |
| `surfaces <dir> x y z r`, `floor_at <dir> x z`, `object_tris <dir> index` | Collision objects and surface types near a point; every floor under a point; one object's triangles |
| `boundaries`, `room <dir> x y z` | Boundary-wall records in every terrain file; the room at a point |
| `rotfit` | How rotated instances sit on the collision, with and without their rotation |
| `pushsim <dir>` | Buzz pushing each of a level's boxes |
| `clipsweep [--level N]` | Drops Buzz on every floor on a grid and reports passing through walls or floors |
| `edge_turns`, `camera_poles` | Buzz turning on edges; the follow camera while climbing each pole |
| `dialog` | A level's conversations through its script, and the speech box's typing |
| `token_model <game> <out>` | Exports the Pizza Planet token for the icon generator |

## Working on the port

The method that took Level 1 to sign-off, and is used for every fix since:

1. **Read the level's module doc** (`src/levelN.rs`) and its frame script in the decompiler output. Start-ups and frames are in the exe's tables at 0x4A1AB8 / 0x4A1B68, indexed by internal id − 1.
2. **Map the level's objects** with the diagnostics (`creatures`, `lists`, `pickups`, `movers`, `under`, `surfaces`) before touching behaviour.
3. **Get a report from someone playing it,** with a screenshot and a description of what the original does.
4. **Find the original code first.** Search the decompiler output for the globals involved and disassemble where the decompiler drops arguments. Compare line by line before deciding the port is wrong: several "bugs" turned out to be the original's behaviour.
5. **Write a diagnostic before a fix** when the cause isn't obvious: a small example or test that loads the level and simulates the case.
6. **Fix it, add or extend a test**, and run the full suite.

### The decompiler output

`re/` is private and git-ignored. To recreate it, import `toy2.exe` into a Ghidra 12 project at `re\proj` and run the dump script headless (about 10 minutes):

```bash
analyzeHeadless.bat re\proj TS2 -import re\toy2.exe -overwrite -scriptPath tools\ghidra -postScript DumpAround.java re\out
```

It writes one C file per function to `re/out/c/<address>.c`, plus `functions.tsv` and `strings.tsv`. Some functions aren't in the dump (level 10's start-up, 0x425B60): disassemble those directly.

### Lessons worth knowing

- **Flag bytes vs flag words.** A byte write at an odd offset (`byte +0x41 & 0xFB`) is a bit of the flag word (0x400). Convert it before porting.
- **Uninitialised "last" values.** Bosses compare their health with a remembered value; set those at start-up, as the original does.
- **Argument order.** Check it from a second call site; the talk camera's position and look-at tracks were once swapped.
- **State set at the event.** When "sometimes it animates" comes up, look for a state written directly at the event (the ledge grab sets Buzz's state itself).
- **Creature slot fields:** +0x40 flags, +0x42 draw distance, +0x50 home, +0x5C target, +0x68 target facing. Several bugs came from writing home or flags instead of target or +0x42.
- **Box table fields** (0x53C680, 0x28 bytes each): +0x18 is the progress along the segment. Level scripts read and write it directly (level 5's gate).
- **Scene changes rebuild the viewer's state.** Anything that must outlive one (a queued movie, the music playing) has to be carried across in `switch_scene`.
- **The repository uses `core.autocrlf=input`.** A checkout as CRLF once broke multi-line patches silently.

## Deviations from the original

A few things are deliberately different, mostly to fix what looked wrong when drawn further or sharper than the original:

- Every creature keeps moving wherever the camera is (the original freezes distant ones); only nearby ones make sound.
- A level's boss is the exception (`Creatures::boss_slot`): with Buzz gone he stands still after 90 ticks, and his bar and theme go (`tests/later_levels.rs`). He keeps his damage and goes on when Buzz is back, as in the original. His reach is twice the original's across the floor, so that he isn't seen standing frozen in his own arena, and the original's up and down. Level 4's bar asks the reach too; the original asks only Buzz's height.
- Creatures only look for a floor below them. The original's lookup (0x486280) takes one up to 2048 above them first; only level 14's luggage on the plane does that here (`Creatures::rides`, `tests/later_levels.rs`), since for all of them it changes how levels 1, 2, 4, 5 and 8 play, and level 1 is the regression reference.
- First-person mode has mouse look.
- Controllers (`src/bin/ts2-viewer/gamepad.rs`): the left stick and buttons work as the original's pad. The right stick, which the original never reads, turns the passive camera (pause menu, camera mode; the active camera follows Buzz by itself, so there it does nothing) and aims in first person (up looks up; on the left stick up looks down, as in the original). B also goes back in menus. In the first-person mods RT fires as well.
- The options' controller page has a second column for the controller's buttons (not the directions or Start, and menus keep their own). They are kept with the camera mode in `controller.txt` beside the saves.
- The PS1 background picture is drawn behind windows and the sky (the PC version only used two colours from it).
- Faces stored pure black in otherwise lit objects take the object's light, and fully transparent-textured glass (the kitchen jars) is drawn as green glass.
- Coins are alpha-tested and write depth (no distance fade).
- The edges and corners of walls and floors that don't move also stop Buzz when he starts a tick just inside their margin (`enter_round`); without it he could get out of level 1 at the living-room windowsill and in the attic nook (`tests/holes.rs`). Whether the original stops him there hasn't been checked.
- An edge where two faces meet in a sharp wedge (under about 52°) stops Buzz all the way round (`World::sweep_in`). The original's limit on how far round an edge counts, taken from each face, leaves a gap between the two; in it he sank through the lip of a slide in level 10 and out of the level (`tests/level10.rs`).
- A wall that was holding Buzz keeps holding him when something else pushes him into it (`World::within_walls`). The pushes off what he touches aren't swept against each other, so between the lamp in level 11's living room and the wall behind it he crept through and out of the level (`tests/later_levels.rs`).
- A mover carrying Buzz into a wall slides on under him (`World::carry_by`); the original adds the whole move and lets the next sweep push him back out. Level 7's office drawers, sliding shut, took him inside their cabinet, where he fell through it (`tests/level7.rs`).
- A mover doesn't carry Buzz behind a boundary wall (`Player::tick`); on level 7's rising stockroom boxes he could walk out of the level from there (`tests/level7.rs`), and level 13's suitcases took him out through the wall at the belt's end (`tests/level13.rs`).
- A boundary wall also holds Buzz off its first corner point (`within_boundary`); between two walls that meet outwards he could be squeezed out past the corner (`tests/level13.rs`).
- Running on something that moves, Buzz counts as riding it with his feet from 32 above its floor to 16 below (the original's 0x4863A0) only on level 14's plane (`Player::keep_on`). Elsewhere his feet have to be on it.
- A zip line that ends right at a boundary wall lets Buzz go in front of the wall (`Player::zip_tick`); off one of level 5's roof lines he could steer round behind it and fall out of the level (`tests/level5.rs`).
- Dying, Buzz comes back where he last stood on level, harmless ground, as in the original (0x4A28F0, 0x414110); in level 12 always at the start (0x42B2D0). When that was on something that has moved off since, he comes back on the last ground that stays put (`Player::respawn_point`); the original puts him in the air there, over whatever is below. A scene file's course still starts over from its start.
- Zurg (level 12) backs away from Buzz half as hard as the original's code does at 60 frames a second (`Creatures::think`). It moves him a sixteenth of the way out to 2000 units each frame, however long the frame is, while everything else in his flight goes by the ticks passed. At the 30 frames a second the original's demos run at (two ticks a frame) that is half as much a tick, and he settles about 976 away instead of 1490. At the full push Buzz couldn't get within a spin's reach by running at him (`tests/level12.rs`). The other creatures that keep their distance (ZURG3, the pod, the kite) still have the full push.
- In level 14 the markers over the lights' four buttons stay until the lights match (the owner's request); the original puts them out for good at the first press (0x42E790). The helicopter's low-detail copy (0x31, 0x32) comes down with it; the original moves it a quarter as far (0x42E1D0), but doesn't draw it that near.
- Level 1's garage drill bits move and hurt, matched to the original by eye.
- Pushing can start just after leaving the floor, for the sloped kitchen shelf; the push animation only plays while the box moves.
- The pickup jingle plays its first note only.
- Leaving a level after a Pizza Planet token, Buzz spreads his wings and crouches on "To infinity, and", then flies up pumping his fist, as footage of the original shows (this exe's code does an ordinary jump). Both are his own animations (states 0x1B and 0x16); the wings stay open through the flight.
- A double jump with the rocket boots lit shows the wings.
- Level 8's boss: his missiles fly as the rocket model (special object 0x19, 0x410F40 kind 0x31), with its smoke and sound; the model hung still in the arena and the missiles flew without it (fixed 1 Jan 2027, `the_level_8_rocket_is_only_seen_on_a_missile`).
- Inside the shield's energy ball Buzz picks up no slime footprints.
- Blended level faces that are fully opaque (level 2's leaves and bushes) are drawn alpha-tested with depth writes.
- Special objects (lifts, platforms) are drawn between game ticks like Buzz and the camera.
- Display settings: the options' graphics page has two extra rows, windowed or fullscreen and the resolution (window sizes up to the monitor's, 8K included; in fullscreen the monitor's own modes, or native for borderless). F11 / Alt+Enter toggle borderless fullscreen at any time, `--fullscreen` starts in it, and the choice is kept in `display.txt` beside the saves.
- Saves go to `%APPDATA%\ts2-rust` (macOS: `~/Library/Application Support/ts2-rust`) instead of beside the game, which is usually read-only. They use the original's `Toy2NN.sav` format, so saves copy between the two.
- Mods (opt-in, `--mod <dir>` or the launcher): `[play_as]` draws the player as another creature with Buzz's moves retargeted (Woody, with a revolver; Zurg's spring robot and the Tin Man as bouncing players); `[first_person]` turns first person into a shooter; `[skate]` puts Buzz on level 7's skateboard, drawn from clips the mod supplies. The default game is unchanged. See [mods/README.md](../mods/README.md).
- Local co-op (the owner's decision, Dec 2026, because players asked for it): two players on one PC, split screen, with console co-op rules. Single-player is unchanged, which the replay digests check. Built in stages; see [Co-op progress](#co-op-progress).
- Mods can also carry level editor output: `scenes/levelNN.toml` (spawns, pickups and level pieces added, moved or removed; spawns and pickups retyped; spawns and pieces turned and resized) and `textures/levelNN/<name>.png` (a level texture replaced). Both apply only with the mod enabled; see `src/scenefile.rs`.

- Mods can add separate levels (`levels/<folder>/level.toml`): a "custom levels" row in the main menu, shown only when there are any, then a list. They use their own goals, lives and records, give Buzz every ability, and never write to the game's saves. See [modding-levels.md](modding-levels.md).

## Roadmap

1. **Finish the port:** sign off levels 2–15 and close the known issues above.
2. **Mods (OpenToyStory2 phase 3):** a layered virtual file system (mods over the game's data), asset overrides and scripted behaviour. Design in [opents2-design.md](opents2-design.md).
3. **Level editor (phase 2):** a "Level Editor" section of the launcher (code in `crates/editor`), for placing objects, creatures, pickups and paths, saved as mod files. Progress below.

### Co-op progress

**Where it stands (19 Dec 2026):** playable, but **not signed off**. Released in 0.3.0, labelled as a beta.

- **Works and owner-tested:** the co-op menu entry and character select (Buzz, or Woody from the play-as-woody mod); split screen, one view above the other by default ("horizontal") or side by side ("vertical"), switchable from the character select, the pause menu's camera mode and the graphics page; a HUD per view; player 2 on keys (arrows, Numpad0–3, rebindable in `coop-keys.txt`); each player's sounds heard from their own camera; one field-of-view bar for both views; shared coins and collectables; one shared pool of lives with respawn beside the partner; warp to partner (hold G / Numpad3 / View); the trampoline in level 1 for player 2.
- **Tested by code only, waiting for the owner's hand test:** everything in the fix records of 8, 19 and 30 Dec below.
- **Hand test before signing off** (build with `cargo build --release --target-dir target/claude`, start `target/claude/release/opents2.exe`, pick "co op"):
  1. Player 2 takes a hit from an enemy, an enemy's shot and level 1's drill bits: only their own health goes down.
  2. Player 2 beats an enemy well away from player 1 and picks up the coin.
  3. Each player dies in turn and comes back beside the other, for a life from the shared pool. While one is down, enemies go for the other.
  4. The Tin Man fight, started by player 2 while player 1 is elsewhere; player 1 then warps in.
  5. The sofa spring for player 2, and a hint read by player 2.
  6. Pause, the end of the level and the results in split screen.
  7. A Woody partner's look, and a real controller.
- **Known gaps, in the order to take them:**
  1. Shared counters drawn once across the top. A speech box is in its player's view only, squeezed to the view's shape with the split horizontal.
  2. Player 2 on the options' controls page (today only `coop-keys.txt`).
  3. The level creator's courses, goals and triggers still see player 1 only (moving pieces carry both).
  4. The lap counter shows the leading player's laps in both views.
- **Never verified:** real controllers (the owner has none), and how a Woody partner looks (checked by load logs and tests only, by the owner's rule).

The owner's brief (Dec 2026): local split-screen co-op, two players, each Buzz or a character from an installed play-as mod, with shared collectables, pause, exits and results. Online play comes later. The design that was agreed:

- **Additive design.** Player 1 is still `Viewer.player` and runs exactly the single-player code. Players 2+ are `ts2::coop::Partner`s in `Viewer.coop` (`src/coop.rs` for game state, `src/bin/ts2-viewer/coop.rs` for their keys). In single-player `coop` is `None`, and co-op code runs only inside `if let Some(..) = self.coop` blocks.
- **Lives and health:** health per player, one shared pool of lives. A player who dies respawns beside their partner after about 2 s, once the partner is on solid ground. If the pool is empty they stay out until the partner picks up an extra life, or the level ends. It's game over when both players are down.
- **Distance:** players roam freely. "Warp to partner" (hold for 1 s) works when the partner is on solid ground; in a boss fight only towards the boss. A conversation, hint, camera scene, token menu or boss fight belongs to the player who set it off: the other plays on where they are (the owner's rule, 30 Dec 2026; before that, arenas and scenes were to bring both).
- **Levels:** creatures target the nearest player, and contact checks every player. "Reach X", talking to a character, races, challenge counts and timers count for either player, with timers shared. Bosses keep their health and aim each attack at the nearest player; the other player is left where they are and can warp in. Character NPCs (Jesse in Al's Penthouse, Woody) stay in their levels.
- **Controls:** player 1 has the keyboard and mouse plus a controller. Player 2 has a second set of keys (arrows and numpad for now, remappable in stage 2) or a controller, claimed with a button press at character select.
- **Saves:** the normal slots in the original's format, with whatever either player collects going into the chosen slot. Character choices go in `coop.txt` beside the saves.
- **Split:** one view above the other by default ("horizontal"), side by side ("vertical") as an option. Each view shows its own health, charge meters and crosshair. The shared counters (lives, coins, tokens, challenge, boss bar) are drawn once across the top (not done yet: both views show them).
- **Voice (clarified by the owner, 6 Dec 2026):** only player 2's voice lines are cut. Player 1's play as before (a play-as with `voice = false` stays silent). Player 2's sound effects (jumps, firing and so on) play from where they are. Level dialogue and cutscenes play as normal.
- **Characters (scope settled 6 Dec 2026):** Buzz and Woody only. Woody comes from the play-as-woody mod; other play-as mods (Tin Man, Zurg) are left out of co-op by `COOP_CHARACTERS` in ts2-viewer.rs. No character content is built in: no new characters are made and no recoloured or edited models are made or shipped. A character comes only from a mod and the player's own game files.
- **Levels and sign-off:** stages 1–3 and the generic rules in stage 4 don't touch the level scripts. Each level's co-op behaviour (its triggers, races and boss seeing player 2) was to wait for the owner's sign-off of that level; the owner asked for all 15 at once on 30 Dec 2026.

**Rules for anyone changing the game:**

1. A fix to Buzz (`game.rs`), creatures or pickups applies to every player as it is. Don't add co-op special cases to it.
2. A level script gets player 1 as `player` and the others in `self.mates` (lent for the tick by `coop::with_mates`). Anything that asks where Buzz is asks the `Team` (in `step`) or the `Crew` (in `step_creatures`) instead: `any`, `index`, `near`, `all`, `nth`. Set `actor` to the player who set a scene off, which makes it theirs (`speaker`, `looker`). Hurt a partner through `mate_hurts`; a mover that turns whoever stands on it calls `World::carries`. In single-player there are no mates, and the script must behave exactly as before.
3. Every change to gameplay must leave the single-player replay digests unchanged, unless it changes behaviour on purpose. See [Replay digests](#replay-digests). A deliberate change means a new baseline, noted in the commit.
4. Recordings without a `players` header line are single-player and read as they always did. Co-op recordings have `players 2` in the header and `pN down/up Key` lines for players after the first.

**Stage 1, the engine holds several players: done (5 Dec 2026).**
- `Player::run_ticks` runs a partner for exactly as many ticks as player 1's update ran, so all players move on the same ticks. `Player::update_with` shares its tick body (`latch`, `input_tick`) and behaves as before.
- `ts2::coop`: `Buttons` (a player's buttons from any device), `Seat` (buttons to `Input`, presses as edges), `Partner` (a player, their seat and their own follow camera) and `beside` (where a new player stands).
- Creatures target the nearest player (`Creatures::set_others`, `creatures::nearest`; a tie goes to player 1), and `contact` runs for every player. Pickups: `Pickups::collect_at` collects for the other players into the same counts.
- The viewer: `--players 2` (testing only) puts player 2 beside player 1 when play starts. Player 2 uses the arrows, Numpad0 to jump, Numpad1 to spin or stomp and Numpad2 to fire. They aren't drawn yet, and `?` prints where they are. Recordings and replays carry their keys, and the shot words `+p2:Key` / `-p2:Key` press them.
- `digest:<file>` (shot word) writes a hash of the game state for every tick.
- Checks: `cargo test --release --workspace` with `TS2_GAME_DIR` set gave 383 passed, 0 failed, 1 ignored (the disc-image test, which needs `TS2_DISC_IMAGE`). New tests: five in `coop` (driving partners with buttons: running, jumping, a held jump counting once, two players moving independently, a coin collected into the shared count, nearest targeting), and one each in the viewer's `capture` and `coop`. Digests for all 15 levels (a scripted run each) and for three v1 recordings (levels 1, 7 and 15) matched the baseline taken before the refactor, tick for tick. A two-player recording on level 2 replayed to the same digest as the live run.
- Not yet: player 2 isn't drawn and has no HUD or sounds of their own. Health that player 2 picks up goes to player 1, and player 2 doesn't push boxes, use first person or the laser's aim, or die and respawn. Those come in stages 2 and 4.

**Stage 2, split screen, player 2's input and the Co-op menu entry: done (5 Dec 2026).**
- **Main menu:** "co op" is the second row, after "start game" (the menu font has no hyphen; a hyphen drew as a letter, "coaop", so `menu_text` now leaves anything but a–z and `'` as a gap, and a test checks the menu's words) (`frontend.rs`: `MENU`, `MENU_CHOICE`; its choice is 9, so the original's 2–5 keep their numbers). It goes to the level select with `FrontEnd::coop` set, and a level played from there spawns player 2. "start game" clears the flag, and the attract demo is always one player. `?` in a shot prints ", co-op" after the screen.
- **Drawing:** the end of `Viewer::update` is now `build_frame`, which builds one view from `self.cam`. Single-player calls it from `update` as before. In co-op, `draw_split` builds and draws each view in turn, from player 1's camera and then player 2's (`Coop::view`, blended between ticks). `Gfx::render` is `begin_frame` + `render_into` (a viewport, clearing only for the first view) + present. Player 2 is drawn from Buzz's move table, as player 1 is, between their last two ticks.
- **Split:** one view above the other by default (the owner's choice after trying it), or side by side. The options' graphics page has a seventh row, "split screen horizontal / vertical" (named "stacked / side by side" until 8 Dec), kept as `split=` in `display.txt`; `--split side|stacked` overrides it for one run. To fit seven rows and the hint on the screen, the graphics rows are now 0x12 apart from 0x44.
- **HUD:** each view shows its own player's HUD (`Coop::huds`, `partner_status`), fitted into the view's corners at three quarters of its size (`hud::fit_view`). Lives, coins and the level's counters show in both views for now.
- **Player 2's controls:** their keys (by default the arrows, Numpad0 jump, Numpad1 spin or stomp, Numpad2 fire) can be rebound in `coop-keys.txt` beside the saves. The file is written with the defaults the first time co-op starts: one key name per line, for up, down, left and right, then jump, spin and fire. A key bound there belongs to player 2 even if player 1 also uses it. With two controllers connected, the second is player 2's (`Controllers::read_each`); with one or none, every controller is player 1's, as in single-player. Recordings keep player 2's keys as their row's default key, and their controller as `p2 pad` lines.
- **Checks:**
  - `cargo test --release --workspace` with `TS2_GAME_DIR` set: 387 passed, 0 failed, 1 ignored (the disc-image test).
  - New tests: the HUD fit; a partner moved by a stick; player 2's rebinding and controller; the "co-op" row (picked with simulated presses) and "start game" clearing it; a co-op recording with a pad line. `exit_quits` now walks to the last menu row whatever the menu's length.
  - The 18 single-player digests still match the stage 1 baseline. A two-player recording on level 2 replayed to the same digest as the live run.
  - Shots checked by eye:
    - side by side and one above the other on level 2, each view with its own HUD;
    - single-player on level 2, with the HUD as before;
    - the whole route from the title through "co-op" and the level select into level 1, with both players spawned.
- **Not yet:**
  - player 2 rebinding on the options' controls page (there is only the file);
  - lives, coins and the boss bar drawn once across both views, and speech boxes, course text and the exit, results and cutscene screens across both views (stage 4; today they are drawn in each view, squeezed);
  - player 2's sounds, first person and laser aim;
  - player 1 doesn't appear in player 2's view while player 1 is in first person.
- **Not tried:** real controllers (the owner has none), how it feels, and high refresh rates.

**Stage 3, character select and a character per player: done (6 Dec 2026).**
- **The list:** Buzz, then each `[play_as]` mod loaded (`OPENTS2_MODS`), then each other installed one the launcher lists in `OPENTS2_CHARACTERS`, once each by id (`CHARACTERS`, `gather_characters` in ts2-viewer.rs). So a play-as mod can be picked in co-op without being enabled, and enabling one still makes single-player that character, as before. The select shows a character by its `[play_as]` creature name in the menu font's letters.
- **The select** (`Screen::Characters`, deviation): "co op" in the main menu now opens it, before the level select. The game logic is `ts2::coop::Lobby` (tested on its own). Each player presses jump on a device to claim a seat, picks with left and right, and presses jump again when ready. Spin (Backspace or Escape on the keyboard) un-readies, then leaves the seat; with nobody seated it goes back to the menu. Keys join their own seat (player 1's A, D, Space or Enter, Backspace or Escape: seat 1; player 2's bound keys: seat 2), and a controller takes the first free seat. When both are ready, `Event::Cast` gives the picks and devices: the viewer writes the picks to `coop.txt` beside the saves (`p1=` / `p2=` mod ids, `buzz` for Buzz) and keeps the devices in `Front::devices`. The front end reads devices one by one only on this screen (`FrontEnd::lobby_press`; the viewer's `lobby_key`, `lobby_pads`).
- **Devices in play:** the controller player 2 claimed is theirs alone, and player 1 has every other controller (`coop::split_pads`). If player 2 joined on keys, every controller is player 1's. A level opened directly with `--players 2` keeps the stage 2 rule (the second controller is player 2's) and takes the characters from `coop.txt`.
- **Loading:** a co-op level loads each player's character with the scene (`load_with` with a cast; `character_look` → `build_play_as_from`, which `build_play_as` now calls for the mod in force). Player 2's textures go under their own prefix (`mod:p2:`), so both players can pick the same character. In co-op the picks replace the play-as mod in force for player 1 too; single-player still calls `build_play_as` as before.
- **Drawing and rules:** player 1's play-as drawing is now `play_as_batches` (unchanged in what it draws), and partners draw through it with their own character. A partner's character sets their hop gait, hop height, touch reach and camera distance, as player 1's play-as does. Without the laser or a weapon they can't fire (`Partner::no_fire`).
- **Cost** (level 1, one borrowed character from another level's file, three runs each): the borrow took 49–641 ms, depending on the disk cache. Peak memory varied between 155 and 296 MB from run to run whether or not a character was borrowed, so no difference could be measured.
- **Checks:**
  - `cargo test --release --workspace` with `TS2_GAME_DIR` set: 394 passed, 0 failed, 1 ignored (the disc-image test).
  - New tests: the lobby (two controllers claim, pick, wrap and start; keys join their own seat; back steps out), the select screen starting co-op with the picks and devices (and back leaving it), a partner without the laser not firing, the claimed controller split, and the select's device input.
  - The 18 single-player digests match the stage 1 baseline.
  - A borrowed character was checked by the load log only (the mod, model, weapon and node map), not by rendering it; how a play-as partner looks is for the owner's hand test.
- **Not yet:** the select screen's look by eye; the options' controls page for player 2.

**Fixes after the owner's stage 3 test (6 Dec 2026):**
- **The split went side by side in a level** whatever the setting: a scene change builds a new `Viewer`, whose `split_horizontal` started false. It now starts from `display.txt`, and `--split` sets the in-memory setting for the run. The character select has a third line, "split stacked" / "split side by side", that up or down on any device switches (`LobbyButton::Split`, `Event::Split`, saved as the graphics page's row is).
- **Player 2 couldn't collect pickups away from player 1:** a pickup is only "visible", and so collectable, near a camera (0x440F70), and only player 1's counted. `Pickups::set_other_cameras` adds the other players' cameras; empty in single-player. Health a partner picks up heals that partner. The coin test now fails without the fix.
- **Player 2's sounds** play from their position, with their own owner for looping sounds (`OWNER_PARTNER`); their voice lines don't.

**Stage 4, shared rules (generic part): done (6 Dec 2026).**
- **Lives** are one pool, player 1's `lives` (which the pickups keep), copied to each partner for their HUD. A pickup's extra life from either player goes into it.
- **Coming back** (`ts2::coop::down`, `revive`, `landing`): after the death countdown (0x78 ticks, about 2 s), a down player comes back beside their partner if the pool has a life and the partner is alive and on solid ground. Otherwise they stay down until that's true. With both down it is as in single-player: player 1 comes back at the start (a life from the pool), or it's game over with the pool empty. While player 1 waits, the pickups don't put his health back.
- **Warp to partner:** hold for a second (`WarpHold`, `WARP_TICKS`). Player 1 holds G or a controller's View / Select (kept and recorded as G); player 2 holds Numpad3 (an eighth row in `coop-keys.txt`; older seven-row files keep warp on Numpad3) or View / Select. It lands them beside the partner if the partner is alive and on solid ground (a hold that is up while they are in the air works when they land; until 1 Jan 2027 it was lost); in a boss fight only towards the boss, and not in a scene file's course or first person. A boss fight counts while its bar is asked for (`boss_hud`) in `boss.state == 2`; it stays in state 2 once everyone has left the boss, which used to stop warps for the rest of the level (fixed 1 Jan 2027, with level 1's Tin Man, whose place the rule didn't know; `warping_works_into_and_after_every_real_boss_fight` starts each level's own fight). The warped player's camera starts again behind them.
- **The whole window:** the pause menu, cutscenes and the level's exit, results and game over show once, from player 1's view, in place of the split (`Viewer::whole_screen`). Either player's Start pauses; player 1 works the pause menu.
- **Checks:**
  - `cargo test --release --workspace` with `TS2_GAME_DIR` set: 396 passed, 0 failed, 1 ignored (the disc-image test).
  - New tests: warp needs a second's hold and a partner on the ground; a down player comes back from the pool, or stays out with it empty; the select's split switch.
  - In level 1 with `--players 2` (a scripted run, positions from `?`): a 40-tick hold of player 2's warp did nothing and a 70-tick hold put them 6 units beside player 1. Then, after player 2 walked off, G held for 70 ticks put player 1 beside player 2.
  - The 18 single-player digests match the stage 1 baseline. (Level 14's run once exited non-zero after writing its shot, as level 11's did before; its digest is whole and matches.)
- **Not yet:** the shared counters drawn once across the top (both views show them); speech boxes and course text across both views.

**Fixes after the owner's stage 4 test (7 Dec 2026):**
- **Each player hears their own surroundings:** sounds were all placed against player 1's camera, so player 2 far away heard nothing. Every player's camera is now an ear (`Ears`, `ear` in ts2-viewer.rs): a player's own sounds are heard from their own camera, and a sound in the world (creatures, scripts, jingles, pickups) from the nearer camera. Single-player has one ear, as before.
- **Field of view** (deviation, owner's request): the pause menu's camera mode has a "view" bar, 0–10 for 30°–80° vertical (`pause::fov_degrees`), 6 (60°, the old fixed value) by default. It applies at once, is one setting for both views, and is kept as `fov=` in `display.txt`.
- **Split direction in the pause menu:** in co-op, camera mode also has "split horizontal" / "split vertical" (renamed 8 Dec; jump switches it; saved as the graphics page's row is).
- **Level scripts and player 2:** `Script::step_partner` is the hook for the parts of a level's script that act on whoever touches them, run on each other player after each of their ticks (`Partner::step_with`). Level 1 has one: room 4's trampoline (`Level1::trampoline`) bounces player 2 too. A test drops player 2 on it with the game data; it fails without the hook. Not yet for player 2 in level 1 (the spring came on 8 Dec): the shelf plank, the see-saw and the lift.
- **Boss fights:** a creature is in play near any player's camera (`Creatures::set_other_cameras`), not only player 1's. Level 1's Tin Man fight starts for whichever player is in room 5 (`Common::partners`), and when it starts the others are brought into the arena beside that player (`Common::arena`, handled in the viewer). The owner's report (the fight only started for player 1) was not reproduced: in a test with the game data, player 2 started it with player 1 far away even before these changes, because the Tin Man is always in play and the talk brings player 1 over. The test stays as a guard; ask the owner what they did if it happens again.
- **Checks:** `cargo test --release --workspace` with `TS2_GAME_DIR` set: 400 passed, 0 failed, 1 ignored. New tests: the camera mode's view bar and split row, the nearer ear, player 2 on the trampoline, player 2 starting the Tin Man fight. The 18 single-player digests match the stage 1 baseline.

**Fixes after the owner's second stage 4 test (8 Dec 2026):**
- **Separate health:** health was already kept per player, but a creature's attack routines (`Creatures::hurts`, such as the Tin Man's beam) were all given to player 1, even when the creature was after player 2 (in co-op `buzz` is the nearest player). So player 2 being hit cost player 1 health. A routine's hurt now goes to the player it was aimed at (`Creatures::hurt_buzz`, `partner_hurts`, handed out in the viewer). The pool of lives stays shared. (Projectiles and level 1's hazards followed on 19 Dec.)
- **Tin Man fight with player 1 gone:** with the boss after player 2, his camera focus still went to player 1's camera, swinging player 1's view back to a fight he had walked away from, and his attacks hurt player 1. The focus now goes to the camera of the player he is after (`Creatures::focus_on`, `partner_focus`), and his attacks to them (above). Not reproduced in a test; the fix follows the code.
- **Hints:** a hint (info pickup) player 2 touched placed player 1 at its spot. Pickup events now carry who collected them, and a scene a partner started places that partner (`Viewer::stage_partner`). A test has player 2 touch level 1's first hint; it fails without the fix (player 1 moved 8337 units).
- **Room 3's spring (the sofa) for player 2:** a partner jumping and stomping onto it starts its count (`Level1::step_partner`, `spring_partner`), the count runs on wherever player 1 is, and at 7 it throws that partner (`spring_throw`). A test drives player 2's Numpad0 and Numpad1 onto it; it fails without the hook (only a jump's 315 units).
- **The reward sparkles** (the arrow at the spring) show near any player's camera (`Rewards::tick_near`).
- **Split names:** the pause menu, the character select and the graphics page now say "vertical" (side by side) and "horizontal" (one above the other). `display.txt` keeps `split=side|stacked`.
- **Checks:** `cargo test --release --workspace` with `TS2_GAME_DIR` set: 402 passed, 0 failed, 1 ignored. The 18 single-player digests match the stage 1 baseline.

**Loose ends (19 Dec 2026), found by reviewing the code for places that only looked at player 1:**
- **Shots, and coins dropped by enemies,** only touched player 1. `Particles::touch` now runs for every player who is up, and `Event::Hurt` says who was hit.
- **Shots and coins far from player 1's camera** disappeared, so player 2 alone in another room met none. They now last near any player's camera (`Particles::other_cameras`).
- **Homing shots** always steered at player 1. They now go for the nearest player who is up.
- **Level 1's hot spot and drill bits** hurt player 2 as well (`Level1::step_partner`).
- **A down player** is left alone by creatures and shots (`creatures::nearest_up`), and a down player 1 no longer collects pickups where he lies.
- **Now tested in a level:** either player coming back after a death, staying down with no lives left, and pausing stopping both players and filling the window.
- **Checks:** `cargo test --release --workspace` with `TS2_GAME_DIR` set: 429 passed, 0 failed, 1 ignored. The new viewer tests failed before the fixes (except the pause test, which is a guard). The homing, camera-distance and targeting rules have unit tests. The 18 single-player digests match the stage 1 baseline. Not hand-tested.

**All 15 levels for either player (30 Dec 2026).** The owner's brief: both players can play through the levels on their own, collectables stay shared, and one player's hint or scene doesn't take over the other's screen.
- **Scripts:** every level's switches, lifts, springs, hazards, races, challenges and bosses work for whichever player is there (rule 2 above). Races keep each player's own checkpoints and laps, and are called off only when nobody is still in them.
- **Scenes** are their player's alone: text, camera, controls and the token menu. One conversation runs at a time; a character walked up to meanwhile says nothing until it is over (`script::touched`), so no token or thank-you is lost.
- **Bosses** start for whoever arrives and don't bring the other player (`Common::arena` is gone).
- **Physics:** a throw lifts player 2 exactly as high as player 1 (they lost a tick, about 5%), and only the movers that turn player 1 turn player 2.
- **Escape at the character select** goes back to the menu whoever has joined (1 Jan 2027; it only took player 1 out of their seat). Backspace and a controller's Circle still step back.
- **Warp prompt:** each view says "hold … to warp to player n" for 5 s when the two get far apart (`coop::APART`), and "… to join player n!" all through a boss fight that player could join (`WarpPrompt`), until they've reached the boss or their partner; it comes back only once they're far from both.
- **A race or challenge won by one player is over for both** (the owner's rule); tests cover levels 1, 2, 4, 5, 7, 8, 10, 11, 13 and 14, which are all that have one.
- **Player 1 in first person** is drawn as Buzz in player 2's view (it was the loose helmet and arms).
- **First person for player 2:** the same view, aiming, targets and grappling hook, with Numpad4 (L1) and Numpad6 (R1), rows nine and ten of `coop-keys.txt`. Each partner has their own `look::FirstPerson` (`Coop::looks`, run by `Coop::look`), which exists only in co-op; single-player runs the code it always did. The level has one helmet and pair of arms, so a partner's are kept in `Coop::arms` and swapped in while their view is built; the aiming dot and the target's marker show only to whoever is aiming. Hooks now belong to whoever picked them up, as discs do. A play-as character without the laser stays out of it, as in single-player.
- **Presses on fast screens:** a press of player 2's in a frame that ran no game tick (more than 60 frames a second) was lost; it now waits for the next tick.
- **Checks:** `coop_tests.rs` plays each thing twice, once with each player, and compares: moving things and surfaces, creatures and conversations, boxes and poles, pickups, bosses, shots, the token menu, the car races of levels 1 and 2, a second conversation, warping into a boss fight, first person in every level, and a throw at the hook points that could be locked on from nearby (14, in levels 5 and 10). The random routes of level 4's cranes and lifts are left out of the comparison, and nothing was in reach to shoot in the shooting test on campaign levels 3 and 12. `cargo test --release --workspace` with `TS2_GAME_DIR` set: 520 passed, 0 failed, 1 ignored (the disc-image test). A scripted single-player tour of all 15 levels matches the build before the change tick for tick. Player 2 reading Rex's hint, and player 2 (and both at once) in first person, were checked by eye in level 1. Not hand-tested, and no level was played through in co-op.

**Resume:** the hand test in "Where it stands" above, then its known gaps, in order.

### Custom levels progress

The owner's request (Dec 2026): make it as easy as possible to add new, separate levels, instead of mods changing the game's own. Format and behaviour: [opents2-design.md](opents2-design.md), "Separate levels". Player's guide: [modding-levels.md](modding-levels.md).

- **Built:** the level folder, menu, list, goals and best times; blank levels with `.glb` geometry, markers and surfaces; the launcher's Custom Levels page, which checks each level; "New level" in the editor; two example levels (Bunnyhop, moved from a scene file, and Training Yard).
- **How it fits together:** the front end's `Screen::Custom`, `LoadingCustom` and `PlayCustom(n)`; the viewer's `load_with(.., custom)` builds the level and `finish_level` / `out_of_lives` return to the list. `campaign::CUSTOM + n` is its scene id there.
- **Checks:** unit tests in `custom.rs`, `glb.rs` and `frontend.rs`; `a_custom_level_is_played_to_its_goal_and_recorded` (viewer: from the list to the goal and back with keys, campaign progress unchanged); `tests/training_yard.rs` (a bot finishes it; the pole, wire, ledge and floors work); `a_custom_level_is_edited` and `a_new_level_is_made_and_opened` (editor); `custom_level_starts` (the launcher's command lines against the real engine).
- A level imported into and exported from Blender 5.1 (19 Dec 2026), with a 33-object sculpture of the owner's added, loads, draws and checks clean.
- **Moving objects** (19 Dec 2026, asked for by the owner): an object whose node, or a parent, has location, rotation or scale keys in the `.glb` plays them in a loop (`glb::Motion`, drawn by `custom::Moving`). Time is the level's ticks, so it stops with the pause menu. Bones and shape keys don't move. The editor shows them still. Checked with the owner's sculpture (six planets on turning pivots): screenshots 1.5 s apart show the planets further round and the rest unchanged.
- **Moving objects are solid** (30 Dec 2026, asked for by the owner), unless named `ghost …`: each is a mover in the collision world (`World::add_mover`, `pose_mover`; one to each surface), so the code that carries and pushes Buzz on the original's lifts does it for these. Its clock runs in the game's ticks, before Buzz moves. Getting stuck or squashed is left as it is, by the owner's choice.
- **Commands and triggers** (30 Dec 2026, asked for by a collaborator; kept small by the owner's choice): `src/command.rs` has the commands (`tp`, `get`, `set`, `play`, `say`), the console (`/`, only with `--console`, which the launcher gives for its Level Tester and the editor's Play: the owner wants the normal game free of it) and `[[trigger]]`, a scene file table that runs them when Buzz comes near. An object some trigger plays waits for it. Triggers can be placed in the editor and watch player 1 only. Left out: creatures appearing mid-level, going to another level, conditions.
- Checks for both: unit tests in `custom.rs` (carried, turned, played once) and `command.rs`, `triggers_are_placed_edited_and_undone` and `trigger_controls_work` (editor), `the_console_takes_the_keys_and_moves_buzz` (viewer), and a level exported from Blender 5.1 with a lift, a turntable and a door opened by a trigger, played with `--shot` (`cmd:get+health` types a command). Not checked by hand: riding and typing with a real keyboard, and the trigger panel in the launcher's window.
- The owner put a sculpture of their own into a level with Blender and played it (19 Dec 2026).
- **Not verified:** Training Yard, the New level form and the launcher's Custom Levels page by hand, and the moment a moving object's animation starts again.
- **Limits:** one player; no scripted missions, races, bosses or conversations in a blank level.
- `examples/training_yard.rs` writes Training Yard's geometry.
- `examples/slide_race.py` (run in Blender) draws Slide Race's textures, writes its geometry and prints the hoops, coins and triggers that go in its `level.toml`. `tests/slide_race.rs`: a bot goes through every hoop and finishes, 45 other ways of steering all reach the bottom, the gate waits for its button, the pad goes back up, and letting go gets him down.
- `set slide speed n` (`Player::slide_speed`, 1 in the game itself) scales a slide's acceleration and top speeds; the slope makes no difference to them.
- **Known:** hitting a moving object's corner at a slide's speed can put Buzz inside it (`World::sweep_in` misses the edge). If it's closed he stays there and is carried by its floor. Slide Race's moving blocks have no floor, so they lift off him.
- Creatures with `still = true` in a scene file are only their shape (`scenefile::take_still`, `still_batches`): no spawn, no collision, no animation.
  They can be up to 100 times the size, and `rides` puts them into a moving object's own pieces (`Moving::carry`). Moving objects and these are drawn in the far set as well as the detailed one, which ends some way off.
- A `[course]` restart puts moving objects, triggers, the slide speed and the level's clock back as they were (`Moving::reset`).
- `examples/dream_run.py` makes Dream Run, `level.glb` and `level.toml` both; `examples/blender_kit.py` is what it shares with `slide_race.py`. `tests/dream_run.rs`: a bot finishes it unhurt with six timings of its jumps, and again after a fall. A level can be 1172 m across, so the sky is a dome 580 m from the middle.
- **Slides fixed (all levels):** the stick-down sweep set the floor's surface but not its normal, so on a gentle slide "downhill" stayed as it was before the last bend, and Buzz slowed to a stop there. Only slides read it.

### Level editor progress

**The owner signed off the level editor on 4 Dec 2026.** The reshape box (stage 3, below) is still undecided.

The owner chose (Dec 2026) to make the editor a section of the launcher rather than an edit mode in `ts2-viewer` or a separate program; its code is the `opents2-editor` library in `crates/editor`, apart from the game. It uses the launcher's egui/wgpu, so it adds no new crates.

- **Milestone 1, pick and inspect (read-only): done.** Choose a level and press Open. In the view, right-drag looks round, W/A/S/D/Q/E fly, the mouse wheel zooms towards the cursor (Shift is faster for both), a left click selects and Escape clears. The inspector shows the selection's kind, its source (`.ngn` layer and instance, `.raw` spawn index, `.dat` list 63 entry) and its properties, including the texture under the cursor. Only the near set (layer 0) is shown and picked. Pickups show as markers (yellow coins, blue others); creatures are drawn unanimated at their spawns.
  - Checks: unit tests in `crates/editor` (ray against triangles, boxes and spheres; nearest wins; a creature behind a wall can't be picked; a ray through a projected pixel; source indices kept). `examples/editor_shot.rs` renders a level headless, clicks a pixel and prints the inspector. It picked a floor piece, the ZURG3 spawn 28 and coin 11 in Level 1, and a piece in Level 4.
  - The owner tried the launcher tab (view, mouse, keys, inspector) and signed milestone 1 off.
- **Milestone 2, edit and save: done.** The tab has a Mod picker (only mods the editor made, marked `[editor]` in `mod.toml`) with a New mod button, Save (Ctrl+S), Undo (Ctrl+Z) and Redo (Ctrl+Y). For a selected creature spawn: type (models in this level only), position, facing, Place at click (keeps its height above the floor), Delete, Reset. For a list 63 pickup: type (ids already in this level), position, Place at click, Delete, Reset. For a level piece: Replace texture… (a PNG, every surface using that texture) and Revert. A Changes list shows every edit with Revert, which is also how to get a deleted object back. Drags make one undo step.
  - Saves go to `mods/<mod>/scenes/levelNN.toml` and `mods/<mod>/textures/levelNN/<name>.png`, NN being the launcher's level number. The game applies them on load when the mod is enabled (`src/scenefile.rs`, called from `ts2-viewer`'s `load`), and the editor applies them with the same code, so it shows what the game will load.
  - Removing never shifts an index: a deleted spawn becomes an empty creature slot (id 0); a deleted pickup is marked taken and parked far above the level (as the game hides pickups), so scripts that show every collectable again can't bring it back within reach.
  - Checks: unit tests (scene file round trip, applying to made-up lists, bad edits warn, undo/redo and drag coalescing, save only to editor mods, PNG and 32-bit BMP round trips) and two game-data tests on Level 1 (`tests/scenefile.rs`: a spawn moved and one removed, a pickup removed, a texture override). End to end: a scratch editor mod removing coin 11 in Level 1: the editor no longer picks it; `ts2-viewer --mod` reports the scene file.
  - The owner tried it by hand and was happy with it.
  - Risks to watch: deleting a token pickup may make a level impossible to finish; scripts that address a removed spawn's slot are untested.
- **Milestone 3, spawn: done.** The side panel has an "Add" palette. Click a creature or pickup, then the floor: it's placed and selected. Added things are edited like the rest, with Duplicate (Ctrl+D) as well. There is no limit on creatures: the original's 64 slots are a growable list here (`Creatures::new`). With them all in view in Level 2, a frame took about 5 ms with 120 extra, 11 ms with 500 and 25 ms with 1,000 on the development PC (60 frames a second allows 16).
  - The spawn bytes are the creature's behaviour script, health, hittable flags, patrol zone and speed (`creatures::Record`), so an added creature copies them from an original spawn of its type (`scenefile::template`). A duplicate of an original keeps that spawn's own settings (`like`). A non-zero facing on an enemy is one it goes back to when it isn't chasing, so added enemies get 0.
  - Offered: ordinary enemies, bystanders, coins, batteries, lives, shields and power-ups. Left out by the owner's decision: bosses, "find my five" characters (scripts expect exactly five), the plane and its box, tokens, challenge items, signs and Mr Potato Head's parts. The rules are `scenefile::stands_alone` and `can_add`.
  - Only coins were ever list 63 pickups; the others are single special objects. Extra ones are drawn as copies (`Specials::add_copy`, ids from `pickups::COPIES`). Added creatures and pickups go at the end of the engine's lists, so scripts' indices hold.
  - Milestone 2 bugs fixed on the way: a retyped creature kept its old type's behaviour; the editor drew creatures facing backwards.
  - Checks: unit tests (format, added things' edits and undo); a game-data test that adds one of everything offered in all 15 levels (originals unchanged, creatures alive, every added pickup collected). `ts2-viewer --shot` in levels 1, 4, 5 and 7 matched the editor; in Level 1 Buzz walked into each added pickup and an added robot came after him. The tab was driven with injected mouse and key events: add, duplicate, delete, undo, redo, save.
  - The owner tried it by hand, including fighting added enemies in the game. Not verified: playing a level through with additions (Hamm's coins, "find my five"). A copied patrol zone can be too big for a small room; its size can't be edited yet.
- **Creatures from other levels: done.** "Creatures from other levels" in the Add palette lists every type that behaves by itself in some level and has no model in this one (the same rules as milestone 3). Saved as `from = N` on the `[[creature]]`.
  - `src/guests.rs` brings over the model, textures and the settings of a spawn in the home level. Type ids, behaviour scripts, hit shapes and the sprites of shots are the same in every level. Sounds play as in the home level (`SoundBank::lend`: a level in the sound id's high byte).
  - Only added creatures can be one; an original spawn can't be retyped to one.
  - Checks: a game-data test lends every type to all 15 levels (alive, drawn, right samples); an editor test adds, copies, retypes, undoes, saves and reopens. Thirteen types seen in Level 1 (editor and game); in Level 2 a buzzard from Level 11 chased Buzz, was shot and dropped its coin.
  - Not verified: the sounds by ear, the palette by hand, and boats (ZBOAT) and the mouse away from the water and walls they come from.
- **Milestone 5, terrain, stages 1 and 2 (resize creatures, level pieces): done.**
  - Finding: collision (`TERRAIN.ALL`) can't be split up by visible piece. Measured on all 15 levels: in 13 of them only 47–88% of its area lies within 32 units of a visible surface. Most floors match, but ceilings and many walls are simple invisible surfaces, and few collision objects belong to one piece.
  - Creatures have a Size (25–500%): model, hit shapes and shadow (`Creature::size`). Where their shots start and how far they reach to attack don't change.
  - Level pieces can be duplicated (Ctrl+D puts the copy against the original's longer side, so floors and walls carry on), moved, turned, resized and deleted, and made solid or not. The rules are in `src/pieces.rs`. A piece put somewhere new collides by its own triangles, from both sides. The level's own collision stays where an original piece was; the panel says so when it has any. Special objects can't be edited: scripts use them.
  - A changed piece also goes into the low-detail set, drawn far away, and its old low-detail twin is hidden. Where that set merges several pieces into one, a moved or deleted piece still shows from afar.
  - Checks: game-data tests on all 15 levels (pieces put where they already are keep their bounds; copied floors hold), editor tests (copy, resize, move, delete, undo, save, reopen; the panel's buttons clicked). In `ts2-viewer`, Level 2: Buzz stood on a raised copied floor, a copied fence stopped him, he walked off the edge; robots at 50%, 100% and 200%.
  - Not verified: the tab by hand, fighting resized creatures, bosses resized, copies in Level 4's rooms.
- **Bunnyhop, a test of the tools: built and tested, the owner signed it off.** `mods/bunnyhop` is a rocket-boot course over Level 2 (since Dec 2026 a separate level, `levels/bunnyhop`), made of copied level pieces and added pickups. It needed the `[course]` table (`src/course.rs`), and added pickups are no longer locked behind a move.
  - Checks: `tests/bunnyhop.rs` plays it with a bot, exactly and up to 2 ticks early or late: all 8 runs finish, in about 18 seconds. In `ts2-viewer`: the boots, hopping with Space held, the timer, falling and restarting, the finish (Buzz placed there).
  - Not verified: played by a person, so the difficulty and how the camera feels on the turns.
  - Gaps it showed: the editor has no controls for a course but its start; pieces can't be borrowed from other levels; the level's boundary walls aren't shown, though they stop Buzz at any height; no checkpoints; no speed gained from hopping or steering in the air, as Source has. A newer version of an example mod overwrites the player's edits to it.
- **Pit, for the trailer: built and tested, waiting for the owner to try it.** `mods/pit` puts 100 enemies of eight types in Level 10's lift shaft, on a floor of copied pieces, with Buzz on a plank above (`[start]`, and an empty `[course]` so dying costs no life). Checked in `ts2-viewer`: he stays on the plank, jumps in, is attacked, dies and starts again. Not verified: played by a person.
- **The Drop, for the trailer: built and tested, waiting for the owner to try it.** `mods/the-drop` is a level of its own (`examples/the_drop.py` makes `level.glb` and `level.toml`): 84 m down a shaft past five balconies onto a podium, among over 1,000 creatures of 23 types, all awake.
  - For it: a mod's own level draws its creatures however far off (the game's stop at 10176 units); 100 or more are posed on several cores, which gives the same picture; a `[course]` restart puts creatures back (`Creatures::restart_all`).
  - Measured on an Apple M5 at 1920x1080, without a window: about 8 ms a frame falling and 9 ms on the podium. `tests/the_drop.rs`: he lands on the podium. Not verified: played by a person, slower computers.
- **Play from here, several at once, Buzz's start: done.**
  - Play from here saves, then starts the game (`--start`) with Buzz on the floor below the camera, with the enabled mods and the editor's own.
  - Ctrl+click, or a dragged box, selects several things to move, place, duplicate or delete as one edit. A box takes the creatures and pickups it can see, or added pieces if there are none.
  - Buzz shows where he starts. "Move Buzz's start", his panel and Reset write the scene file's `[start]`.
  - Checks: unit tests; the tab driven with injected mouse and key events; the game opened in a window from a point. Not verified: the tab by hand.
- **Stage 3, a reshape box: not started, waiting for the owner's decision.** One stretch or shift applied to everything inside a box: both mesh sets, collision, boundary walls, spawns, pickups and the `level.dat` points (ledges, poles, zip lines, hooks). Try one box in one level first. Movers, special objects and positions written into level scripts would stay where they are.
4. **Other platforms:** macOS is under way on `mac-dev` (see [macOS](#macos-in-development-branch-mac-dev)): the default game path no longer assumes `C:\` off Windows, the launcher copies the game off a disc, and `tools/macos/build-app.sh` makes an app. Still to do: check it on a Mac, unpack installer archives if the disc uses them, a Linux package.
