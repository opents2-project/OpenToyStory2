# OpenToyStory2

<img src="assets/readme/logo.png" alt="OpenToyStory2 logo" width="200">

**Toy Story 2: Buzz Lightyear to the Rescue, rebuilt in Rust.**

OpenToyStory2 is a free, fan-made remake of the engine behind the 1999 PC game *Toy Story 2: Buzz Lightyear to the Rescue*. It plays the game you already own, the same levels, characters, music and movies, on a modern Windows PC, a Mac or Linux, and adds things the original never had, like mods.

**It doesn't include the game itself.** If you don't have it, the original is listed as abandonware [here](https://www.myabandonware.com/game/disney-pixar-toy-story-2-buzz-lightyear-to-the-rescue-bfq).

**Beta:** All 15 levels can be played from start to finish, but levels 2 to 15 are still being tested and polished. Expect the odd bug.

## Download here:

These downloads are the OpenToyStory2 app. The game itself is separate, and it's always the **Windows PC version**, whichever system you play on: see [Getting started](#getting-started).

[![Download for Windows](https://img.shields.io/badge/Download-Windows%20installer-2ea44f?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMWgxMC41djEwLjVIMXpNMTIuNSAxSDIzdjEwLjVIMTIuNXpNMSAxMi41aDEwLjVWMjNIMXpNMTIuNSAxMi41SDIzVjIzSDEyLjV6Ii8%2BPC9zdmc%2B)](https://github.com/opents2-project/OpenToyStory2/releases/download/v0.3.0/OpenToyStory2-0.3.0-setup.exe)
[![Download for macOS](https://img.shields.io/badge/Download-macOS%20app-2ea44f?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/opents2-project/OpenToyStory2/releases/latest)
[![Latest release](https://img.shields.io/github/v/release/opents2-project/OpenToyStory2?style=for-the-badge)](https://github.com/opents2-project/OpenToyStory2/releases/latest)

| System | Status | What to download |
|---|---|---|
| **Windows** 10 or 11 | Supported | The Windows installer |
| **macOS** 11 or later, Apple Silicon or Intel | Supported | The macOS app (`OpenToyStory2-<version>-macos.zip`) |
| **Linux** | Works through [Wine](https://www.winehq.org) | The Windows installer, run with Wine |

**Antivirus warnings (Windows):** the installer isn't code-signed yet, so Windows SmartScreen may say it's from an unknown publisher, and a few antivirus scanners (for example on VirusTotal) may flag it. That's common for new, unsigned programs. The source code is all here, and you can check that your download is the file published here: in PowerShell, run `Get-FileHash .\OpenToyStory2-0.3.0-setup.exe`. For v0.3.0 the SHA-256 should be `5c2a2cb1d98956b55d3a684179f650e322a576b437659642b489bfe0a34a24ff`.

## Trailer:

[![OpenToyStory2 launch trailer](https://img.youtube.com/vi/KOCBkjdf0J0/maxresdefault.jpg)](https://www.youtube.com/watch?v=KOCBkjdf0J0)

## What you get

- **The whole game.** Every level from Andy's House to The Final Showdown against the Prospector, the bosses, the races and challenges, the level-select map, the movies and the original soundtrack.
- **Made for modern computers.** Windows, macOS (beta) and Linux (through Wine). It runs in a resizable widescreen window at your display's resolution, smoothly on high refresh rate screens, with mouse look in first person.
- **Your saves still work.** Saves use the original game's format, so you can carry them over in either direction.
- **A friendly launcher.** It finds your installed game for you, sets up the music and movies from your disc or disc image, and lets you jump straight into any level.
- **Two players.** Local split-screen co-op through all 15 levels; see [below](#co-op).
- **Your own levels.** Build them in Blender or in the launcher's level editor, and play them from the main menu.
- **Mods.** Play as Woody with a revolver, as one of Zurg's bouncing robots or as the giant Tin Man boss, or turn first person into a full shooter. You turn mods on and off with a tick box.

![The OpenToyStory2 launcher](assets/readme/ui.jpg)

## Getting started:

You'll need:

- The original **Windows PC** game *Toy Story 2: Buzz Lightyear to the Rescue* (1999): its disc, a copy of it or a disc image (`.iso`, or `.bin` with `.cue`). It doesn't need to be installed. This is true on a Mac and on Linux too. The 2000 Mac release and the PlayStation version won't work: OpenToyStory2 reads the PC version's files.
- The disc, its copy or the image also gives you the music and movies.

### Windows

You don't need to install the original game: OpenToyStory2 copies what it needs from the disc or disc image.

1. Download the latest installer (`OpenToyStory2-<version>-setup.exe`) from the [Releases page](https://github.com/opents2-project/OpenToyStory2/releases) and run it. It installs just for you and doesn't need administrator rights.
2. Open **OpenToyStory2** from the Start menu.
3. Open **Game Files** and choose **From disc image…** (or **From disc or folder…** for a disc or a copy of it). The game's files are copied into OpenToyStory2's own folder.
4. For music and movies, choose the same disc or image under **Disc folder**.
5. Press **Play**.

Already have the original game installed? The launcher finds it in its usual folder, or you can point **Game Files** at the folder that has `toy2.exe` in it.

### macOS (beta)

You don't install the original game (it's a Windows program): as on Windows, OpenToyStory2 copies what it needs from the disc or disc image.

1. Download `OpenToyStory2-<version>-macos.zip` from the [Releases page](https://github.com/opents2-project/OpenToyStory2/releases), unzip it and move **OpenToyStory2** to Applications.
2. The app isn't notarised by Apple yet, so the first time, right-click it and choose **Open**. If macOS says it's damaged, run `xattr -dr com.apple.quarantine /Applications/OpenToyStory2.app` in Terminal, then open it again.
3. Open **Game Files** and choose **From disc image…** (or **From disc or folder…** for a disc or a copy of it). The game's files are copied into OpenToyStory2's own folder, so you can delete the image afterwards if you like.
4. For music and movies, choose the same disc or image under **Disc folder**. Music doesn't play on macOS yet.
5. Press **Play**.

### Linux (through Wine)

OpenToyStory2 runs well on Linux through [Wine](https://www.winehq.org). There's no native Linux version yet.

1. Install the original game from its disc with Wine.
2. Run the OpenToyStory2 Windows installer with Wine, in the same Wine prefix.
3. Then follow the Windows steps from step 3.

### Where your files are kept

| | Windows | macOS |
|---|---|---|
| Settings and mods | `%APPDATA%\OpenToyStory2` | `~/Library/Application Support/OpenToyStory2` |
| Saves | `%APPDATA%\ts2-rust` | `~/Library/Application Support/ts2-rust` |
| The game, copied from the disc | `%APPDATA%\OpenToyStory2\game` | `~/Library/Application Support/OpenToyStory2/game` |

On Linux, these are the Windows folders inside your Wine prefix. Uninstalling or deleting OpenToyStory2 leaves them behind, so you won't lose anything.

![Gameplay](assets/readme/gameplay.png)

## Controls:

| Key | What it does |
|---|---|
| W A S D | Move (arrow keys in menus) |
| Space | Jump; press again in the air to double jump |
| E | Spin attack (hold to charge it up); in the air, stomp |
| Left mouse button | Fire the wrist laser (hold to charge) |
| Q | First person: look around with the mouse; X locks on to a target |
| Escape | Pause menu; back in menus |
| M | Music on or off |
| V | Switch between the original camera and a free camera |
| F11 or Alt+Enter | Fullscreen on or off; the resolution and display mode are also under Options, Configure GFX |

On a Mac, Alt is the Option key, and F11 may need the fn key held.

### Controller:

| Xbox | PlayStation | What it does |
|---|---|---|
| Left stick or d-pad | Left stick or d-pad | Move; choose in menus |
| A | Cross | Jump; press again in the air to double jump. Selects in menus |
| B | Circle | Spin attack (hold to charge it up); in the air, stomp. Goes back in menus |
| X | Square | Fire the wrist laser (hold to charge) |
| LB | L1 | First person: look around with either stick |
| RB | R1 | Lock on to a target in first person |
| LT and RT | L2 and R2 | Turn Buzz on the spot, or the camera in passive camera mode |
| Y | Triangle | Put the passive camera back behind Buzz |
| Right stick | Right stick | Turn the camera in passive camera mode (pause menu, Camera Mode) |
| Menu | Options | Pause menu |

You can change the buttons, and the keyboard keys, under Options, Configure Controller.

### Co-op:

Two players can share the screen on one computer and play all 15 levels, together or each going their own way.

Pick **co op** in the main menu. Each player presses jump to join, left or right to choose a character (Buzz, or Woody if you have the Play as Woody mod), and jump again when ready. Up or down switches how the screen is split. You share coins, tokens and lives, and have your own health. Hints, conversations and token menus show only to the player who set them off.

| Player 2 | What it does |
|---|---|
| Arrow keys | Move |
| Numpad 0 | Jump |
| Numpad 1 | Spin attack; in the air, stomp |
| Numpad 2 | Fire the wrist laser |
| Hold Numpad 3 | Warp to the other player |
| Numpad 4 | First person, and back; the arrow keys aim |
| Numpad 6 | In first person: next target; hold to lock on |

When the two of you are far apart, or your partner is in a boss fight, the screen reminds you how to warp to them. Player 1 holds G to warp, and on a controller either player holds View (Xbox) or Share (PlayStation). Player 2 can also join with a controller. To change player 2's keys, edit `coop-keys.txt` in your saves folder ([see above](#where-your-files-are-kept)); it appears the first time you play co-op. Most Mac keyboards have no numpad, so on a Mac, give player 2 other keys there or use a controller.

## Mods:

Mods come with the launcher. Open the **Mods** tab, tick the ones you want and press **Play Full Game Modded**. You can also try them on a single level with the **Level Tester**.

| Mod | What it does |
|---|---|
| **Play as Woody** | Run through the game as Woody, with Buzz's moves and a cowboy revolver. Press Q for first person: you see Woody's hand holding the gun, and you can run, jump and climb while you aim. |
| **First-Person Mod** | Play the whole game through Buzz's eyes, as a first-person shooter: run, jump, climb poles and ride zip lines without leaving first person. |
| **Play as Zurg's robot** | Bounce through the levels as one of Zurg's red spring robots. |
| **Play as the Tin Man** | Stomp around as the giant level 1 boss and knock out anything you walk into. |

Want to make your own? Mods are small text files that point at the game's own characters and objects. See the [modding guide](mods/README.md).

You can also [make your own level](docs/modding-levels.md): build it in Blender, or change a copy of one of the game's levels in the launcher's editor. Custom levels are separate, so the original ones stay as they are.

![The Play as Woody mod](assets/readme/modgameplay.png)

## Questions:

**Do I need the original game?**
Yes. OpenToyStory2 contains none of the game's levels, characters, sounds, music or movies. They're all loaded from your copy when you play, and we can't host the game for legal reasons.

**Is this official?**
No. It's an unofficial project made by fans, and it isn't affiliated with or endorsed by Disney, Pixar, Traveller's Tales or Activision.

**How was it made?**
The original game's workings were reverse engineered and then written again from scratch in the Rust programming language. None of the original program code is used.

**Does it work on Mac or Linux?**
Yes. The Mac version is a native app, in beta: everything but the music works. On Linux, the Windows version runs through Wine. Either way, you need the Windows PC version of the game.

**I found a bug.**
Please [open an issue](https://github.com/opents2-project/OpenToyStory2/issues) and say which level you were on and what happened. A screenshot really helps.

## Credits

OpenToyStory2 is made by **lewiloon2k/asmerdon** and contributors, and inspired by [OpenMW](https://openmw.org), the open-source engine for Morrowind.

*Toy Story 2: Buzz Lightyear to the Rescue* was developed by Traveller's Tales and published by Activision. Toy Story and its characters are the property of Disney and Pixar.

## Licence

OpenToyStory2's own code is released under the [MIT licence](LICENSE). The licence covers this project's code only, not *Toy Story 2* or any of its files.

## For developers

Want to build it yourself, run the tests or see how things work inside? Start with [docs/developing.md](docs/developing.md). It covers the detailed status and known issues, running from source, building the installer, the code layout, the tests and tools, and the differences from the original.
