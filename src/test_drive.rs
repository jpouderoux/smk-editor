//! Takes the game from its title screen to one track, without a player.
//!
//! The menus are crossed at full speed with fixed key presses: the first track is chosen, then its
//! number is replaced in memory before the game loads it (in the ROM for a Grand Prix, see `prepare`).
use crate::arena;
use crate::extra;
use crate::emulator::{Core, pad};
use crate::rom::Kind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Alone on the track, in time trial
    Race(usize),
    /// Grand Prix in 100cc, from the last place, against seven computer karts
    GrandPrix(usize),
    /// Battle, against a second player who does not move
    Battle(usize),
    /// Additional arena, in battle
    Arena,
    /// Track added to the game (see `extra`), from 0; `base`: track of the game that it uses. Time trial or Grand Prix
    Added { index: usize, base: usize, prix: bool },
    /// The same for a battle arena
    AddedArena { index: usize, base: usize },
}

impl Place {
    /// The keys are those of a time trial, or of a Grand Prix.
    fn is_trial(self) -> bool {
        matches!(self, Place::Race(_) | Place::Added { prix: false, .. })
    }
    fn is_prix(self) -> bool {
        matches!(self, Place::GrandPrix(_) | Place::Added { prix: true, .. })
    }
}

/// In a Grand Prix, the game takes the track from its list of cups: put this one in the whole first cup.
/// To be done on the ROM given to the emulator; nothing to do for the other places.
pub fn prepare(rom: &mut [u8], kind: Kind, place: Place) {
    if let Place::Added { index, .. } = place {
        extra::fill_first_cup(rom, kind, Some(index));
    }
    if let Place::GrandPrix(_) = place {
        extra::fill_first_cup(rom, kind, None);
    }
    if let Place::GrandPrix(n) | Place::Added { base: n, .. } = place {
        let cup = match kind {
            Kind::OriginalUs => 0x1_ec1b,
            Kind::OriginalEu => 0x1_ec0a,
            _ => 0xc_02a9,
        };
        rom[cup..cup + 5].fill(n as u8);
    }
}

/// Number of the track, and state of the game: 2 for a race, 14 for a battle.
const TRACK: usize = 0x124;
const STATE: usize = 0x36;

/// Keys of the menus: B and D (down) for player 1, b is B for player 2, a dot waits.
fn keys(kind: Kind, place: Place) -> &'static str {
    let deluxe = kind.is_deluxe();
    match place {
        _ if place.is_trial() && !deluxe => "BBDBB..BB...B",
        // 150cc
        _ if place.is_trial() => "BBDBBDDBB..BB...B",
        _ if place.is_prix() && !deluxe => "BBBDBB..BB...",
        _ if place.is_prix() => "BBBBDBBB..BB...",
        _ if !deluxe => "BDBDDBB..BbBb...B",
        _ => "BDBDDBBDDBB..BbBb...B",
    }
}

/// Run without picture nor sound. False when `go_on`, asked now and then, wants to stop.
fn skip(core: &mut Core, pads: [u16; 2], frames: usize, go_on: &dyn Fn() -> bool) -> Result<(), String> {
    for _ in 0..frames {
        core.run(pads, false);
    }
    core.take_sound();
    if go_on() { Ok(()) } else { Err("Stopped".into()) }
}

pub fn go_to(core: &mut Core, kind: Kind, place: Place, go_on: &dyn Fn() -> bool) -> Result<(), String> {
    cross_menus(core, kind, place, go_on)?;
    launch(core, place, go_on)
}

/// From the start to the question "Is this OK?" on the first track.
pub fn cross_menus(core: &mut Core, kind: Kind, place: Place, go_on: &dyn Fn() -> bool) -> Result<(), String> {
    skip(core, [0, 0], 702, go_on)?;
    for k in keys(kind, place).chars() {
        let pads = match k {
            'B' => [pad::B, 0],
            'b' => [0, pad::B],
            'D' => [pad::DOWN, 0],
            _ => [0, 0],
        };
        skip(core, pads, 4, go_on)?;
        skip(core, [0, 0], if k == '.' { 96 } else { 70 }, go_on)?;
    }
    Ok(())
}

/// Answer yes, but load the track wanted.
pub fn launch(core: &mut Core, place: Place, go_on: &dyn Fn() -> bool) -> Result<(), String> {
    let (number, state) = match place {
        Place::Race(n) | Place::GrandPrix(n) | Place::Added { base: n, .. } => (n, 0x02),
        Place::Battle(n) | Place::AddedArena { base: n, .. } => (n, 0x0e),
        Place::Arena => (23, 0x0e),
    };
    skip(core, [pad::B, 0], 4, go_on)?;
    for i in 0..600 {
        if i < 150 {
            core.poke(TRACK, number as u8);
            if let Place::Added { index, .. } = place {
                let at = extra::WORD as usize & 0xffff;
                core.poke(at, index as u8 + 1);
                core.poke(at + 1, 1);
            }
            if let Place::AddedArena { index, .. } = place {
                core.poke(extra::WORD as usize & 0xffff, index as u8 + 1);
            }
            if place == Place::Arena {
                let at = arena::FLAG as usize & 0xffff;
                for (k, v) in arena::FLAG_VALUE.to_le_bytes().into_iter().enumerate() {
                    core.poke(at + k, v);
                }
            }
        }
        skip(core, [0, 0], 1, go_on)?;
        if i > 150 && core.peek(STATE) == state && core.peek(TRACK) as usize == number {
            return Ok(());
        }
    }
    Err("The game did not reach the track. If this ROM was changed by another tool, its menus may be different.".into())
}
