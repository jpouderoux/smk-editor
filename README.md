# SMK Editor

Track and battle arena editor for Super Mario Kart, for Linux and Windows.

![The editor: the path of the computer karts on Mario Circuit 1](docs/editor.png)

![The test mode: a Grand Prix on the edited track](docs/test.png)

![The road tool: a new track drawn from a few dots](docs/road.png)

It opens these ROMs (`.sfc` or `.smc`), which are not provided:

| ROM | Tracks and arenas | New tracks | Additional arena |
|---|---|---|---|
| Super Mario Kart, USA and Europe | 24 | yes | no |
| Super Mario Kart Deluxe, USA and Europe | 122 | yes | yes |

The Japanese version, and ROMs saved by Epic Edit, are not supported.

## Use

1. Open a ROM: `File > Open ROM`, or drop the file on the window.
2. Pick a track on the left. In Deluxe, `Add an arena` adds an eleventh entry to the first page of the battle menu. It starts as Koopa Island, ready to be changed.
3. Edit, and click `Test` (F5) to play on the track right away.
4. `Export ROM`, or `File > Export an IPS patch`. The ROM you opened is never overwritten. To go on later, open the exported ROM (`File > Open again` lists the last ones).

## New tracks

`Add a track` adds a track to the game; those of the game stay as they are. The added tracks have their own cups, on one more page of the list of cups: **press R** there (twice in Deluxe), and L to go back. The dialog tells how many places are left. Three ways to begin:

- **Draw a road**: choose a scenery, and shape the loop with the Road tool.
- **Ready-made tracks**: ten tracks to play as they are or to change. `All ten` adds two full cups. Three of them come with their own background.
- **Copy the current track**, if it is a race track.

The card `Added track` gives its name in the menus (16 characters: A-Z, 0-9, space), its place, and the track of the game whose music and moving obstacles it takes. The obstacles can be kept or left out, not moved.

**Road tool** (D): drag the dots; click beside the road for one more, right click on a dot to remove it. `Draw the track` then draws everything: road, natural borders, scenery, finish line, starts, "?" panels, coins, and the path of the computer karts. `Follow this track` reads the road of the current track, those of the game included. Drawing replaces the whole track; Ctrl+Z brings it back.

| Key | Tool | |
|---|---|---|
| B | Pencil | the brush is one tile (size 1 to 24) or a block taken from the palette or the map |
| R, F | Rectangle, Fill | |
| S | Select | then Ctrl+C makes a brush of the selection |
| D | Road | draws a whole track from a few dots, see above |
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

**Borders**: paint with plain tiles, then click `Draw natural borders`: kerbs, edges and corners are drawn as in the tracks of the game. Narrow or sharp shapes may be rounded, and the places without a solution are listed. On Koopa Beach, the button draws a natural coast.

**Background**: the `Background` card gives a track the landscape of any other theme, or one of yours. In the `Backgrounds` tab, `Add a background` makes a copy of a landscape, or the same one in another light (sunset, night...). In an added background, everything can be changed: the layout, the colours, the pixels of the tiles, or the whole picture, imported from an image file (8 groups of 3 colours and 48 different tiles of 8 × 8 pixels per layer: a simple drawing works best). In the landscapes of the game, only the layout can be changed, and a change shows in every track that uses them.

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

- The moving things of the tracks (pipes, moles, Thwomps...) cannot be edited. After painting another route by hand, the path of the computer karts must be changed too; the Road tool does it.
- The game does not keep the best times of the added tracks.
- The Road tool does not draw Rainbow Road. On some themes of Deluxe, whose walls only exist in a few shapes, some borders have to be finished by hand: the editor lists them.
- The ground of the additional arena always uses the Koopa Beach theme, and there is only one arena.
- With another background, the animations of the usual one stop (the boos of Ghost Valley, for example). On three themes of Deluxe, the ground takes some colours of the background: the editor warns about it.
- An edited original ROM may grow from 512 KiB to 1 MiB, and a Deluxe ROM from 3 to 4 MiB.

## Command line

`smk-editor --help` lists the commands (picture of a track, import of a map, addition of Koopa Island or of the ten new tracks).

## Build

    cargo build --release                     # Linux
    scripts/build-windows-cross.sh [--smoke]  # Windows, from Linux

    scripts/build-core.sh linux|windows [folder]   # emulator core, from the sources of snes9x2010

Rust 1.88 or later and a C++ compiler are needed (CaDiCaL, which draws the coasts and the borders), with the development files of ALSA and udev on Linux (`libasound2-dev`, `libudev-dev`).

    SMK_ROMS=/folder cargo test    # folder with us.sfc, eu.sfc, dx_us.sfc and dx_eu.sfc
                                   # SMK_CORE=/path/of/the/core to drive to every track

`src/arena_patch.rs` is generated by `tools/gen_arena_patch.py US.sfc EU.sfc`, which holds the 65816 code of the additional arena.

## Licence and credits

GPL 3 or later. The data formats were learnt from [Epic Edit](https://github.com/thomasgoldstein/epicedit). Icons: Phosphor (MIT). Memory allocator on Windows: mimalloc (MIT). Fonts: Noto Sans and Barlow Semi Condensed (Open Font License, see `assets/fonts`). The emulator core is not part of this program: snes9x2010 has its own licence, which forbids commercial use. Super Mario Kart belongs to Nintendo; this project is not affiliated with it. Game ROMs are not provided with this project.
