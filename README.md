# SMK Editor

Track and battle arena editor for Super Mario Kart, for Linux and Windows.

![The editor: the path of the computer karts on Mario Circuit 1](docs/editor.png)

![The test mode: a Grand Prix on the edited track](docs/test.png)

It opens these ROMs (`.sfc` or `.smc`), which are not provided:

| ROM | Tracks and arenas | Additional arena |
|---|---|---|
| Super Mario Kart, USA and Europe | 24 | no |
| Super Mario Kart Deluxe, USA and Europe | 122 | yes |

The Japanese version, and ROMs saved by Epic Edit, are not supported.

## Use

1. Open a ROM: `File > Open ROM`, or drop the file on the window.
2. Pick a track on the left. In Deluxe, `Add an arena` adds an eleventh entry to the first page of the battle menu. It starts as Koopa Island, ready to be changed.
3. Edit, and click `Test` (F5) to play on the track right away.
4. `Export ROM`, or `File > Export an IPS patch`. The ROM you opened is never overwritten. To go on later, open the exported ROM.

| Key | Tool | |
|---|---|---|
| B | Pencil | the brush is one tile (size 1 to 24) or a block taken from the palette or the map |
| R, F | Rectangle, Fill | |
| S | Select | then Ctrl+C makes a brush of the selection |
| O | Objects | oil, zippers, bumps, holes, puddles, walls... ready to lay in one click |
| I | Items | "?" panels, coins, zippers, oil... 41 at most |
| P | Computer karts | the path they follow, and their speed |
| T | Starts | the grid, the finish line, the two players of a battle |
| G | Gates | Gate Rush gates of the additional arena: two sets of 8 to 11; Q and E turn them |
| L | Rescue | additional arena: for each zone of deep water, where Lakitu drops the kart |
| H | | whole map |
| F5, Shift+F5 | Test | plays on the track, unsaved changes included: Grand Prix, or time trial |

Right click picks a tile, or deletes an object, an item, a gate or a zone. The wheel zooms, the middle button (or Space) moves the view. The bar under the map shows or hides the items, the grid and the kinds of ground (walls in red, falls in purple, shallow water in light blue).

**Around the map**, the game repeats the first tile of the theme: deep water for Koopa Beach, grass for Donut Plains. The editor shows it. It cannot be changed for one track.

**Objects**: they come from the tracks of the game that share the theme, sorted by what they do to a kart. Oil, zippers, jump bars, "?" panels and coins are *items*, laid over any ground, 41 at most; the game leaves them all out in time trial. An option draws oil, zippers and jump bars in the map instead: they are then there in every mode. The other objects are drawn for one kind of ground, which their picture shows; the frame turns red over another one. Right click puts the ground back in place of an object.

**Computer karts**: the map is divided in numbered areas. In each one, the computer karts head for its dot, at its speed (slow, medium, fast, flat out). Click an area to change it, drag it, its dot or its corners; drag outside the areas (or with Shift anywhere) to add one. The game counts the laps and places Lakitu's rescues with the same areas: every place where a kart may go should be in one. The numbers start just after the finish line.

**Starts**: drag kart 1 to move the grid with the finish line, kart 2 to move the second column, the line or its ends to change where a lap is counted. The karts of a race always face up. The chequered line on the ground is a drawing, to be moved apart. The additional arena uses the starts of Battle Map 2.

**Background**: the `Background` card gives a track the landscape of any other theme. The `Backgrounds` tab redraws the landscapes with their own tiles and colours; a change shows in every track that uses the landscape. The pixels of the tiles and the colours cannot be edited yet.

## Test a track

`Test` starts the game in the window, on the track, without writing any file: Grand Prix in 100cc against the computer karts on a race track (or time trial, with the arrow beside the button), battle against a motionless player 2 in an arena. Esc goes back to the editor, F5 restarts, P pauses.

| Key | | Key | |
|---|---|---|---|
| ← → | steer | Space | jump, drift |
| X | accelerate | C | use the item |
| S | brake | D | look back |
| Enter | pause menu | Backspace | Select |

A gamepad works too. The game runs in a [libretro](https://www.libretro.com) core, which is a separate file: `snes9x2010_libretro.so` or `.dll`, next to the program. The cores of RetroArch are found as well, and any other one can be chosen.

**Drawing an island** (Koopa Beach theme): paint the shape with plain sand and shallow water, then click `Draw a natural coast`. Only the places where sand and water do not join properly are redrawn.

## Limits

- The moving things of the tracks (pipes, moles, Thwomps...) cannot be edited. After changing the route of a race track, its path must be changed too, by hand.
- The ground of the additional arena always uses the Koopa Beach theme, and there is only one arena.
- With another background, the animations of the usual one stop (the boos of Ghost Valley, for example). On three themes of Deluxe, the ground takes some colours of the background: the editor warns about it.
- An edited original ROM may grow from 512 KiB to 1 MiB.

## Command line

`smk-editor --help` lists the commands (picture of a track, import of a map, addition of Koopa Island).

## Build

    cargo build --release                     # Linux
    scripts/build-windows-cross.sh [--smoke]  # Windows, from Linux

    scripts/build-core.sh linux|windows [folder]   # emulator core, from the sources of snes9x2010

Rust 1.88 or later and a C++ compiler are needed (CaDiCaL, which draws the coasts), with the development files of ALSA and udev on Linux (`libasound2-dev`, `libudev-dev`).

    SMK_ROMS=/folder cargo test    # folder with us.sfc, eu.sfc, dx_us.sfc and dx_eu.sfc
                                   # SMK_CORE=/path/of/the/core to drive to every track

`src/arena_patch.rs` is generated by `tools/gen_arena_patch.py US.sfc EU.sfc`, which holds the 65816 code of the additional arena.

## Licence and credits

GPL 3 or later. The data formats were learnt from [Epic Edit](https://github.com/thomasgoldstein/epicedit). Icons: Phosphor (MIT). Fonts: Noto Sans and Barlow Semi Condensed (Open Font License, see `assets/fonts`). The emulator core is not part of this program: snes9x2010 has its own licence, which forbids commercial use. Super Mario Kart belongs to Nintendo; this project is not affiliated with it. Game ROMs are not provided with this project.
