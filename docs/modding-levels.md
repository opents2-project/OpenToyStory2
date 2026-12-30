# Making your own level

A custom level is a separate level. It has its own entry in the game's "custom levels" menu and on the launcher's Custom Levels page. The game's 15 levels, and your progress in them, stay as they are.

You need OpenToyStory2, your own copy of Toy Story 2, and [Blender](https://www.blender.org) (free) if you want to build the level yourself.

## Your first level, in five minutes

1. In the launcher, open **Level Editor**. Type a name for your mod and press **New mod**.
2. Press **New level…**, name it, choose the level it's **built on**, leave **Blank** picked and press **Make it**. You get a small working level: a floor, some steps, coins, a pole and a goal.
3. Press **▶ Play from here** to try it.
4. Press **Folder** to see the level's files. In Blender, delete everything in the new scene, then **File > Import > glTF 2.0** and pick `level.glb`. (**File > Open** and double-clicking don't work: they only take `.blend` files.)
5. Change something, then **File > Export > glTF 2.0** over the same `level.glb`.
6. Back in the editor, press **Reload**, then play again.

Prefer not to use Blender? In step 2 pick **A copy of that level**. You get the whole level to change in the editor: move, copy, resize and delete its pieces, creatures and pickups.

The **Training Yard** example (launcher, Custom Levels) has one of everything on this page. Its `level.glb` can be imported into Blender too. **Slide Race** is an example of textures, moving things and triggers: a gate, a door, speed strips and a pad back to the top. **Dream Run** is ten seconds of platforming where everything flies into place as you come to it, with its own sky, giant toys and `[course]` restarts.

## Building in Blender

- **Size:** 1 Blender metre is 1 metre in the game. Buzz is 1.8 m tall. He jumps about 0.6 m up, or about 3 m with a double jump, and runs nearly 7 m a second.
- **Everything you can see is solid**, unless its name says otherwise (below).
- **Colours and textures:** the material's Base Color, a PNG image texture, or both. Painted vertex colours work too. Lights in Blender do nothing: the level gets simple shading, or the vertex colours you paint.
- **See-through materials:** set the alpha in the material (or use a PNG with alpha).
- **Glass, glossy and other node materials** don't export. Use a plain Principled BSDF with a colour, and a low alpha for glass.
- **Detail:** a level can have 400,000 triangles. Subdivision modifiers multiply them quickly, so keep their levels low. Put `ghost` before the name of small or hidden parts that nobody stands on.
- **Keep a `.blend` of your level** (File > Save) and export from that each time.
- **Export settings:** **Apply Modifiers** on if you use modifiers, format **glTF Binary (.glb)**, **+Y Up** on, **Compression** off.
- **Movement:** objects you animate in Blender (Location, Rotation, Scale) move in the game, over and over; see below.
- **Falling:** Buzz loses a life when he falls 256 level units (1 m) below the lowest thing that's solid.

### Things that move

Keyframe an object's Location, Rotation or Scale and it plays in the game, starting again when it ends. Objects parented to a moving object or empty move with it: for a planet in orbit, parent it to an empty and turn the empty.

- Export with **Animation** ticked (it is by default). The speed is your scene's frame rate.
- Make the last frame lead into the first, or it jumps when it starts again.
- Moving things are **solid, and carry Buzz** when he stands on them: lifts, moving platforms, turntables. Put `ghost` before the name of anything he should pass through.
- They push Buzz out of the way, but one that closes on him against a wall can go through him or trap him. Leave some room.
- An animated Scale is drawn, but the solid part keeps its first size.
- An animation that jumps back to its start leaves Buzz behind. Bring platforms back the way they came.
- To make something wait until Buzz sets it off (a door), see [Triggers and commands](#triggers-and-commands).
- A moving `pole`, `zip` or `goal` is drawn moving, but works where it starts.
- Only whole objects move. Bones (armatures) and shape keys don't.

### Names that mean something

Name an object one of these and it becomes that thing. Capitals don't matter, and neither do Blender's endings such as `.001`.

| Object name | What it is |
|---|---|
| `start` | Where Buzz starts. He faces the object's front (-Y in Blender); turn it round Z to turn him |
| `goal` | Reach it to finish. A mesh is drawn; an empty isn't |
| `coin` `battery` `life` `laser` `discs` `grapple` `hover boots` `rocket boots` `shield` | A pickup, if the base level has one to lend (see the table below) |
| `enemy REX` | A creature of the base level, standing there |
| `enemy BUZZARD from 11` | A creature from another level, by its number |
| `pole` | A pole or rope to climb. Upright, long and thin |
| `ledge` | An edge to hang from and climb over. A long thin box along the top edge of a wall; not drawn |
| `zip` | A wire to slide down, from its higher end. Long and thin |
| `hook` | A point the grappling hook catches |
| `invisible …` | Solid, but not drawn: `invisible wall` |
| `ghost …` | Drawn, but not solid: `ghost leaves` |

Only whole names count: `coin` and `coin.012` are coins, while `coin shelf` is an ordinary object.

### Materials that do something

| Material name | Standing on it |
|---|---|
| `hurt` | Hurts |
| `deadly` | Kills |
| `slippery` | If it slopes, Buzz slides down it |

### What each level can lend

The base level gives yours its sky, music and sounds, and these:

| | Level | Pickups | Creatures |
|---|---|---|---|
| 1 | Andy's House | coin, battery, life, laser, shield | ZURG1, ZURG3, BOPEEP, RC, MRPOT, HAMM, REX |
| 2 | Andy's Neighborhood | coin, battery, life, laser, rocket boots | ZURG1, ZURG3, HAMM, ARMY, ZGCAR, REX |
| 3 | Bombs Away | coin, battery | none |
| 4 | Construction Yard | coin, battery, life, laser, discs, hover boots | ZURG1, MRPOT, HAMM, ZGCAR, FTYKE, ZPOD, SLINKY, REX |
| 5 | Alleys and Gullies | coin, battery, life, laser, discs, grapple, rocket boots | ZURG1, ZURG3, HAMM, SHINY, ZBOAT, DUCKS, SLINKY, REX |
| 6 | Slime Time | coin, laser | none |
| 7 | Al's Toy Barn | coin, battery, life, laser, discs, hover boots, rocket boots | ZURG3, MRPOT, HAMM, ZPOD, MUM, ROOST, REX |
| 8 | Al's Space Land | coin, battery, life, laser, shield | ZURG1, ZURG3, HAMM, ZGCAR, ZPOD, SHINY, MOTHER, FSAUCE, REX |
| 9 | Toy Barn Encounter | coin, battery | ZURG1, ZURG3, ZGCAR, ZPOD, SHINY |
| 10 | Elevator Hop | coin, life, laser, discs, grapple | MRPOT, HAMM, ZPOD, SHINY, MOUSE, RATTLE, REX |
| 11 | Al's Penthouse | coin, battery, life, laser, shield | HAMM, RATTLE, JESSIE, BUZZARD, BULLSEYE, FATBLOKE, REX |
| 12 | The Evil Emperor Zurg | coin | none |
| 13 | Airport Infiltration | coin, battery, laser, hover boots | MRPOT, HAMM, RATTLE, BUZZARD, FATBLOKE, ROCKY, PILOT, REX |
| 14 | Tarmac Trouble | coin, battery, life, laser, rocket boots | HAMM, RATTLE, BUZZARD, SLINKY, FATBLOKE, REX |
| 15 | Prospector Showdown | coin | WOODY, JESSIE |

Creatures from any level can be borrowed with `from`. Those not listed here are bosses or story characters; they need scripts, and won't do much on their own.

## Adding things in the Level Editor

Open your level in the editor to place creatures, pickups and Buzz's start with the mouse, instead of with named objects in Blender. Use whichever you like, or both: they're kept in different files (`level.toml` and `level.glb`), so neither overwrites the other. Things from `level.glb` are shown in the editor but changed in Blender.

## Triggers and commands

A **trigger** is a place that runs commands when Buzz comes to it. That's enough for doors, buttons, teleporters and simple puzzles.

In the editor, choose **Trigger** under Add and click the floor. Then set its radius, tick **Only the first time** if you want, and type its commands, one to a line. The ring shows how near counts. Triggers aren't drawn in the game, so put a button or a sign there in Blender.

A door that opens when Buzz steps on a button:

1. In Blender, make an object named `Door` and keyframe it sliding open. Leave it open at the end.
2. Make something that looks like a button, and export.
3. In the editor, put a trigger on the button with the command `play Door`.

A moving object that a trigger plays waits at its first frame, plays once and stays where it ended. Coming to the trigger again plays it again from the start. Everything else that moves plays over and over.

| Command | What it does |
|---|---|
| `play Door` | Plays the animation of the object with that name |
| `say The door is open!` | Shows a message. The game's font has letters, digits and `! ? . , ' - * >` |
| `tp 0 -500 1200` | Puts Buzz there, in level units as the editor shows them (Y points **down**). `~` means where he is now: `tp ~ ~-500 ~` lifts him about 2 m |
| `set health 14` | Buzz's health, 1 to 14 |
| `set lives 5` | His lives, 0 to 99 |
| `set slide speed 1.5` | How fast he goes down slides from then on, 1 (the usual) to 3. Put one across a slide for a speed strip |
| `get health` | Shows it. Also `get lives`, `get position`, `get coins`, `get time`, or just `get` for all of them |

**You can type these while trying a level out**: press `/`, type a command and press Enter. That works in the launcher's Level Tester and when you press Play in the editor, not in the normal game or from the Custom Levels page (triggers work everywhere). Escape closes it and the up arrow brings the last one back. The game carries on meanwhile. `get position` is handy for finding where to put things.

**A creature only for show:** tick **Only for show** on a creature you added in the editor (`still = true` in `level.toml`). It stands still, does nothing and is walked through. Slide Race's hoops are Level 7's hula hoop this way. In `level.toml` its `size` can be up to 100, and `rides = "<object>"` makes it go along with a moving object of the level's `.glb` by that name, from where that object starts (Dream Run's giant Zurg).

In `level.toml`, or the scene file of a mod that changes one of the game's levels, a trigger looks like this:

```toml
[[trigger]]
pos = [0.0, -230.0, 1536.0]   # Buzz's middle is 230 above the floor
radius = 200.0
once = true                   # leave out to run it every time he comes
run = ["play Door", "say The door is open!"]
```

## level.toml

Any text editor opens it.

```toml
name = "Sky Walk"
author = "you"
description = "Shown in the launcher."

base = 2                  # the game's level (1 to 15) it's built on
blank = true              # leave out that level's own scenery, creatures, pickups and missions
geometry = "level.glb"    # your Blender export, beside this file

# All optional:
scale = 256.0             # level units to a Blender metre
music = 7                 # another level's music
lives = 5

[goal]                    # what finishes it; both, if both are given
coins = 10                # collect this many
reach = [0.0, -600.0, 9000.0]   # or use an object named goal
radius = 150.0
```

Positions in this file are in level units: 256 to a metre, with Y pointing **down**. A point `(x, y, z)` in Blender is `(x × 256, -z × 256, y × 256)` here.

Without a goal, a level built on a full copy ends when Buzz collects a Pizza Planet token.

The editor adds its own tables below these, and keeps your lines and comments. A `[course]` table makes a timed run that restarts when you fall; see `mods/bunnyhop`.

To replace one of the base level's textures, put a PNG with its name in a `textures` folder beside `level.toml`. The editor does this for you.

## Sharing it

Zip your mod's folder: `mod.toml` and everything in `levels`. The launcher's Mods page opens the folder it's in. Others unzip it into their own mods folder and press **Rescan**. There is no need to tick the mod: its levels are listed as soon as it's installed.

One mod can hold as many levels as you like:

```
my-mod/
  mod.toml
  levels/
    sky-walk/
      level.toml
      level.glb
    second-level/
      ...
```

Only share what you made. Don't put the game's own files, models, textures or sounds in a mod; `base` already lets you use them from each player's own copy.

## When something is wrong

The launcher's Custom Levels page and the editor both say what's wrong with a level. After changing files, press **Check again** (or **Reload**).

| It says | What to do |
|---|---|
| Blender: "File format is not supported" | Use File > Import > glTF 2.0, not File > Open |
| not a .glb file | Export with the format glTF Binary (.glb), not .gltf |
| the file is compressed | Turn off Compression in Blender's export settings |
| … isn't a PNG | Save the image as PNG in Blender and use that one |
| has a texture but no UV map | Unwrap the object (Edit Mode, U) |
| nothing in the level is solid | Everything is a marker or a `ghost`; add a floor |
| nothing that moves is called … | A trigger's `play` needs the object's exact name in Blender, and the object needs keyframes |
| there is no start | Add an empty named `start` |
| there is no goal | Add an object named `goal`, or a `[goal]` table |
| the base level has none of these to borrow | Choose another base from the table above |
| there is no creature called … | The message lists the ones there are |
| it is … level units across | Apply the scale in Blender (Ctrl+A), or build smaller |

If Buzz starts by falling, the floor isn't under `start`.

From a checkout, `ts2-tool check-level <level folder> <game folder>` prints the same messages.

## What can't be done yet

- Missions, races, bosses and conversations in a blank level. A copy of a level keeps its own.
- Triggers with conditions ("only with 10 coins"), creatures that appear part way through, and going from one level to another.
- Characters or models animated with bones or shape keys.
- Your own music, sounds or sky: choose a base (and `music`) that suits.
- Co-op: custom levels are for one player.
