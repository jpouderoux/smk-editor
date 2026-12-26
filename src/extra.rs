//! Tracks added to the game.
//!
//! The game has no free track number. Each added track is a variant of a track of the game of the same theme (its
//! `base`), which gives it its number, music and kind of obstacles. The menus get one more page of cups: in it, a place
//! (cup and race) that holds an added track shows its name, and the others keep the track of the first page. Battle
//! arenas work alike, with several additional pages and a theme of their own.
//!
//! Word $7E09DA, which the games do not use: low byte, number of the added track being used (from 1; 0: none); bit 8, set
//! when the menus show the additional page of cups; bits 12 to 15, additional page shown by the battle menu (from 1). A
//! hook at each place where the game reads the data of the current track looks there first.
//!
//! All of this is taken out of the ROM when it is opened (`strip`) and put back last (`write`): the rest of the program
//! never sees the hooks.
use crate::arena::Gate;
use crate::background;
use crate::asm65::{Code, assemble};
use crate::level::{Item, Level, MAX_ITEMS, SIZE};
use crate::rom::{Kind, Rom};
use crate::route::{self, Route, Starts};

pub const NAME_MAX: usize = 16;

#[derive(Clone, PartialEq, Debug)]
pub struct Extra {
    /// A-Z, 0-9 and space
    pub name: String,
    /// Place in the additional page: 5 * cup + race. For an arena, in the pages of the battle menu
    pub slot: usize,
    /// Track of the game with the same theme. A battle track for an arena, whose theme is free
    pub base: usize,
    /// Keep the obstacles of the base (pipes, moles...), at the same places
    pub obstacles: bool,
    pub level: Level,
    /// Deluxe arenas: the two sets of gates of Gate Rush
    pub gates: [Vec<Gate>; 2],
}

/// What an added track has besides its level and its name
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Info {
    pub slot: usize,
    pub base: usize,
    pub obstacles: bool,
}

/// Cup of a place of the additional page, and race in it, from 1
pub fn place_name(slot: usize) -> String {
    let cup = ["Mushroom", "Flower", "Star", "Special"].get(slot / 5).map_or_else(|| format!("Cup {}", slot / 5 + 1), |c| format!("{c} Cup"));
    format!("{cup}, race {}", slot % 5 + 1)
}

/// Places in the additional page.
pub fn places(kind: Kind) -> usize {
    if kind.is_deluxe() { 25 } else { 20 }
}

/// Rows of a page of the battle menu, and pages that can be added to it
const fn arena_pages(kind: Kind) -> (usize, usize) {
    if matches!(kind, Kind::DeluxeUs | Kind::DeluxeEu) { (10, 2) } else { (4, 4) }
}
/// Places for arenas in the additional pages of the battle menu
pub fn arena_places(kind: Kind) -> usize {
    let (rows, pages) = arena_pages(kind);
    rows * pages
}
pub fn arena_place_name(kind: Kind, slot: usize) -> String {
    format!("Added page {}, arena {}", slot / arena_pages(kind).0 + 1, slot % arena_pages(kind).0 + 1)
}
/// Gates in a set, at most: the largest set of the game
pub const GATES_MAX: usize = 14;

pub(crate) const WORD: u32 = 0x7e_09da;

/// The first version only held race tracks.
const MAGIC_1: &[u8; 8] = b"SMKXT1\0\0";
const MAGIC: &[u8; 8] = b"SMKXT2\0\0";
/// Magic number, then offsets: length of the block, records, menu (track at each place).
const HEAD: usize = 14;
const MENU: usize = 12;

/// Record of a track
const RECORD: usize = 32;
const R_MAP: usize = 0;
const R_BASE: usize = 3;
const R_ITEMS: usize = 4;
const R_SLOT: usize = 7;
const R_AREAS: usize = 8;
const R_OBSTACLES: usize = 11;
const R_TARGETS: usize = 12;
const R_START: usize = 14;
const R_FINISH: usize = 20;
const R_OBJECTS: usize = 26;
const R_NAME: usize = 28;
/// Then a mark. Theme of an arena, plus 1; 0 for a race track
const R_THEME: usize = 31;
/// Arenas: starts of the two players (8 bytes), addresses of the two sets of gates
const R_PLAYERS: usize = 14;
const R_GATES: usize = 22;

/// Bytes kept per track in the block: items, positions of the obstacles (or gates), name
const ITEMS: usize = 128;
const OBJECTS: usize = 64;
const GATES: usize = 2 * (2 + 8 * GATES_MAX);

/// Places of the hooks in the ROM, and addresses that their code needs.
struct Sites {
    slot: usize,
    map: usize,
    items: usize,
    copy: usize,
    areas: usize,
    start: usize,
    finish: usize,
    objects: [usize; 2],
    title: usize,
    ghost: usize,
    text: usize,
    record: usize,
    times: usize,
    erase: usize,
    icons: [usize; 2],
    /// Original: keys of the list of courses (2) and of the cups. Deluxe: next page, previous page.
    keys: &'static [usize],
    /// Deluxe: pictures of the tracks beside the cups
    pictures: &'static [usize],
    /// Names of the tracks, and size of each
    names: (usize, usize),
    cups: u32,
    areas_end: u32,
    finish_end: u32,
    /// An RTS in the bank of `times`
    rts: u32,
    /// Original: plays a sound
    sound: u32,
    battle: Battle,
}

/// The same for the battle mode
struct Battle {
    theme: usize,
    players: usize,
    /// Choice of an arena in the menu
    pick: usize,
    /// Row of the current arena
    row: usize,
    /// Original: the same, to light its name up
    mark: usize,
    /// Keys that change the page
    page: usize,
    /// Names of the arenas of the first page
    names: usize,
    /// Deluxe: routine that chooses a set of gates. The others come before.
    gates: usize,
}

fn sites(kind: Kind) -> Sites {
    match kind {
        Kind::OriginalUs => Sites {
            slot: 0x1_ec54, map: 0x1_e748, items: 0x4_f18e, copy: 0x1_9436, areas: 0x1_fbc3, start: 0x1_9042, finish: 0x1_fc68,
            objects: [0xf56d, 0x4_dc20], title: 0x5_800a, ghost: 0x4_e60f, text: 0x1_c843, record: 0x1_dde3, times: 0x1_dbbc, erase: 0x1_db35,
            icons: [0x4_fa0c, 0x4_fa2b], keys: &[0x1_c3fc, 0x1_c6bb, 0x4_fa84], pictures: &[], names: (0x1_c9e3, 4),
            cups: 0x81_ec1b, areas_end: 0x81_fbfb, finish_end: 0x81_fc92, rts: 0x81_dbbb, sound: 0x81_f5a7,
            battle: Battle { theme: 0x1_ec61, players: 0x1_9016, pick: 0x1_c16a, row: 0x1_c056, mark: 0x1_c4b0, page: 0x1_c11b, names: 0x1_c9c7, gates: 0 },
        },
        Kind::OriginalEu => Sites {
            slot: 0x1_ec43, map: 0x1_e737, items: 0x4_f0aa, copy: 0x1_944f, areas: 0x1_fb8d, start: 0x1_905b, finish: 0x1_fc32,
            objects: [0xf5d0, 0x4_dc20], title: 0x5_800a, ghost: 0x4_e52b, text: 0x1_c6df, record: 0x1_dc91, times: 0x1_da6a, erase: 0x1_d9e3,
            icons: [0x4_f925, 0x4_f944], keys: &[0x1_c298, 0x1_c557, 0x4_f99d], pictures: &[], names: (0x1_c87f, 4),
            cups: 0x81_ec0a, areas_end: 0x81_fbc5, finish_end: 0x81_fc5c, rts: 0x81_da69, sound: 0x81_f59c,
            battle: Battle { theme: 0x1_ec50, players: 0x1_902f, pick: 0x1_c006, row: 0x1_bef2, mark: 0x1_c34c, page: 0x1_bfb7, names: 0x1_c863, gates: 0 },
        },
        Kind::DeluxeUs => Sites {
            slot: 0x1_ef6b, map: 0x1_ea95, items: 0x4_ed0a, copy: 0xa_8fe5, areas: 0x1_fd7e, start: 0xb_9b45, finish: 0x1_fe36,
            objects: [0x8_9aa3, 0x24_8a8a], title: 0x5_803e, ghost: 0x4_de86, text: 0xb_a4a3, record: 0x1_df77, times: 0x1_dcab, erase: 0x1_db7c,
            icons: [0x4_f6e1, 0x4_f705], keys: &[0x24_94f5, 0x24_9501], pictures: &[0xb_a9ab, 0xb_a9f4], names: (0x1_c638, 3),
            cups: 0xcc_02a9, areas_end: 0x81_fdc1, finish_end: 0x81_fe8f, rts: 0x81_dca8, sound: 0,
            battle: Battle { theme: 0x1_ef79, players: 0xb_9b19, pick: 0x1_b9cc, row: 0x1_b7cf, mark: 0, page: 0x24_9454, names: 0x1_c5de, gates: 0xa_d7d8 },
        },
        Kind::DeluxeEu => Sites {
            slot: 0x1_ef6d, map: 0x1_ea97, items: 0x4_ed0a, copy: 0xa_8fed, areas: 0x1_fd86, start: 0xb_9b45, finish: 0x1_fe3e,
            objects: [0x8_9a9f, 0x24_8a8c], title: 0x5_803e, ghost: 0x4_de86, text: 0xb_a4a3, record: 0x1_e001, times: 0x1_dd35, erase: 0x1_dc06,
            icons: [0x4_f6de, 0x4_f702], keys: &[0x24_94f7, 0x24_9503], pictures: &[0xb_a9ab, 0xb_a9f4], names: (0x1_c6b0, 3),
            cups: 0xcc_02a9, areas_end: 0x81_fdc9, finish_end: 0x81_fe97, rts: 0x81_dd32, sound: 0,
            battle: Battle { theme: 0x1_ef7b, players: 0xb_9b19, pick: 0x1_ba44, row: 0x1_b847, mark: 0, page: 0x24_9456, names: 0x1_c656, gates: 0xa_d7de },
        },
    }
}

/// A place of the game replaced by a call.
struct Hook {
    at: usize,
    routine: &'static str,
    /// Bytes replaced
    len: usize,
    /// What follows the call; the rest is never reached, or is filled with NOP.
    tail: &'static [u8],
}

/// `races`, `battles`: whether there are such tracks. Without them, their menus stay as they are.
fn hooks(kind: Kind, races: bool, battles: bool) -> Vec<Hook> {
    let s = sites(kind);
    let h = |at, routine, len, tail| Hook { at, routine, len, tail };
    let mut v = vec![
        h(s.slot, "slot", if kind.is_deluxe() { 7 } else { 6 }, &[][..]),
        h(s.map, "map", 12, &[0x80, 6]),
        h(s.items, "items", 4, &[]),
        h(s.start, "start", 17, &[0x80, 11]),
        h(s.finish, "finish", 6, &[]),
        h(s.areas, "areas", 5, &[]),
        h(s.title, "title", 6, &[]),
        h(s.ghost, "ghost", 7, &[]),
        h(s.text, "text", 6, &[]),
        h(s.text + 9, "text_end", 4, &[]),
        h(s.record, "record", 5, &[]),
        h(s.times, "times", 6, &[]),
        h(s.erase, "erase", 4, &[]),
    ];
    if battles {
        let b = &s.battle;
        v.push(h(b.players, "players", 4, &[]));
        v.push(h(b.pick, "pick", 12, &[0x80, 6]));
        if kind.is_deluxe() {
            v.push(h(b.theme, "theme", 4, &[]));
            v.push(h(b.row, "row", 4, &[]));
            v.push(h(b.page, "leaf", 5, &[]));
            v.push(h(b.gates, "gates", 6, &[]));
            v.push(h(b.gates - 0x3ba, "gate", 56, &[0xf0, 0x6e, 0x80, 0x30]));
            v.push(h(b.gates - 0x33, "gate_turn", 11, &[0x80, 5]));
            v.push(h(b.gates - 0x1c, "gate_last", 8, &[]));
        } else {
            v.push(h(b.theme, "theme", 6, &[]));
            v.push(h(b.row, "row", 6, &[]));
            v.push(h(b.mark, "mark", 6, &[]));
            v.push(h(b.page, "leaf", 6, &[]));
        }
    }
    if kind.is_deluxe() {
        v.push(h(s.copy, "copy", 6, &[]));
        v.push(h(s.objects[0], "objects1", 6, &[]));
        v.push(h(s.objects[1], "objects2", 6, &[]));
    } else {
        v.push(h(s.copy, "copy", 5, &[]));
        v.push(h(s.objects[0], "objects1", 16, &[0x80, 10]));
        v.push(h(s.objects[1], "objects1", 16, &[0x80, 10]));
    }
    if !races {
        return v;
    }
    v.push(h(s.icons[0], "icon1", 6, &[]));
    v.push(h(s.icons[1], "icon2", 6, &[]));
    if kind.is_deluxe() {
        v.push(h(s.keys[0], "next", 6, &[]));
        v.push(h(s.keys[1], "previous", 6, &[]));
        v.extend(s.pictures.iter().map(|&at| h(at, "picture", 8, &[])));
    } else {
        v.push(h(s.keys[0], "keys1", 6, &[]));
        v.push(h(s.keys[1], "keys2", 6, &[]));
        v.push(h(s.keys[2], "cup_keys", 4, &[]));
    }
    v
}

/// Bytes at a hook, as a line of the assembler. The code of the game does not depend on its place; a call put there by
/// the additional arena is followed by a jump, or filled with NOP, that must not be copied.
fn game_code(rom: &Rom, at: usize, len: usize) -> String {
    let len = if rom.data[at] == 0x22 { 4 } else { len };
    rom.data[at..at + len].iter().fold(" db".into(), |s, b| format!("{s} {b:02x}"))
}

/// Code for the bank of `origin`; `slots` and `records`: addresses of the tables. `pages`: pages of arenas.
fn build(rom: &Rom, origin: u32, start: u32, slots: u32, records: u32, pages: usize) -> Code {
    let s = sites(rom.kind);
    let deluxe = rom.kind.is_deluxe();
    let game = |at, len| game_code(rom, at, len);
    let mut t = String::new();
    // Z = 0 and X = place of its record when an added track is in use. A lost.
    t += "
current:
 lda al WORD
 and i2 00ff
 beq r cu2
 dec a
 asl a
 asl a
 asl a
 asl a
 asl a
 tax
 lda alX BASE
 eor al 7e0124
 and i2 00ff
 beq r cu1
 lda i2 0000
 rts
cu1:
 lda i2 0001
cu2:
 rts
set:                      ; new value of the word; the ghost of another track is forgotten
 cmp al WORD
 beq r se1
 sta al WORD
clear:
 lda i2 0000
 sta al 7e1f2a
 sta al 7e0e60
se1:
 rts
place:                    ; X = place in the page -> A = track that is there (from 1, 0: none)
 lda alX SLOTS
 and i2 00ff
 rts
record_of:                ; A = track, from 1 -> X
 dec a
 asl a
 asl a
 asl a
 asl a
 asl a
 tax
 rts
 db START STARTH
slot:                     ; X = 5 * cup + race -> A = track of the game
 lda al WORD
 and i2 0100
 beq r sl2
 phx
";
    if deluxe {
        t += "
 lda al 7e0b61
 bne r sl1
 cpx i2 0032              ; mirror mode
 bcc r sl0
 txa
 sbc i2 0032
 tax
sl0:
 cpx i2 0019
 bcs r sl1
";
    }
    t += "
 jsr a16 place
 beq r sl1
 plx
 pha
 ora i2 0100
 jsr a16 set
 lda al 7e1f2a            ; a ghost read from the backup RAM is that of a track of the game
 and i2 2000
 beq r sl3
 jsr a16 clear
sl3:
 pla
 jsr a16 record_of
 lda alX BASE
 and i2 00ff
 rtl
sl1:
 plx
 lda i2 0100
sl2:
 jsr a16 set
 lda alX CUPS
 and i2 00ff
 rtl
map:                      ; -> Y = address, A = bank
 phx
 jsr a16 current
 beq r ma1
 lda alX MAP
 tay
 lda alX MAP2
 and i2 00ff
 plx
 rtl
ma1:
 plx
";
    t += &game(s.map, 12);
    t += "
 rtl
items:                    ; A of 8 bits: bank of the list
 rep i8 20
 pha
 phx
 jsr a16 current
 beq r it1
 lda alX ITEMS
 sta d 11
 lda alX ITEMS2
 plx
 sep i8 20
 sta d 13
 stz d 00
 rep i8 20
 pla
 sep i8 20
 lda d 13
 rtl
it1:
 plx
 pla
 sep i8 20
";
    t += &game(s.items, 4);
    t += "
 rtl
copy:                     ; copy of the list in RAM
 jsr a16 current
 beq r co1
 lda alX ITEMS
 tax
 ldy i2 df80
 lda i2 007f
 phb
 db 54 7f BANK
 plb
 sep i8 20
 pla
 rep i8 20
 pla
 rtl
co1:
";
    t += &game(s.copy, if deluxe { 6 } else { 5 });
    t += "
 rtl
areas:
 jsr a16 current
 beq r ar1
 lda alX AREAS
 sta d 08
 lda alX AREAS2
 and i2 00ff
 sta d 0a
 sta d 0e
 lda alX TARGETS
 sta d 0c
 sep i8 20
 pla
 rep i8 20
 pla
 jml al AREAS_END
ar1:
";
    t += &game(s.areas, 5);
    t += "
 rtl
start:                    ; X = address of the start of the game
 phx
 jsr a16 current
 beq r st1
 lda alX KART
 sta d 06
 lda alX KART4
 sta d 08
 sta d 10
 lda alX KART2
 sta d 0a
 plx
 rtl
st1:
 plx
";
    t += &game(s.start, 17);
    t += "
 rtl
finish:
 jsr a16 current
 beq r fi1
 lda alX THEME            ; an arena has no finish line
 and i2 00ff
 bne r fi1
 lda alX FINISH
 sta al 7e014a
 lda alX FINISH2
 sta d 06
 lda alX FINISH4
 and i2 00ff
 sta d 02
 lda alX FINISH5
 and i2 00ff
 sta d 04
 sep i8 20
 pla
 rep i8 20
 pla
 jml al FINISH_END
fi1:
";
    t += &game(s.finish, 6);
    t += "
 rtl
title:
 lda i2 0000
 sta al WORD
";
    t += &game(s.title, 6);
    t += "
 rtl
ghost:                    ; A of 8 bits. A ghost saved from an added track must not be given to a track of the game
 lda al WORD
 beq r gh1
 lda i1 07
 bra r gh2
gh1:
 lda a16 0152
gh2:
 sta al 7f600f
 rtl
record:                   ; best times: Z = 0 to leave them
 lda al WORD
 and i2 00ff
 bne r re1
 lda d 2c
 cmp i2 0004
 rtl
re1:
 lda i2 0001
 rtl
times:
 lda al WORD
 and i2 00ff
 beq r ti1
 sep i8 20
 pla
 rep i8 20
 pla
 jml al RTS
ti1:
";
    t += &game(s.times, 6);
    t += "
 rtl
erase:
 lda al WORD
 and i2 00ff
 beq r er1
 sep i8 20
 pla
 rep i8 20
 pla
 sec
 rtl
er1:
";
    t += &game(s.erase, 4);
    // The icons around the cups are upside down in the additional page.
    let icon = |at: usize| format!("{:06x}", 0x84_0000 | rom.word(at + 1) as u32);
    let first = if deluxe { String::new() } else { format!(" lda alX {}\n", icon(s.icons[0])) };
    t += &format!(
        "
 rtl
flip:
 pha
 lda al WORD
 and i2 0100
 beq r fl1
 pla
 eor i2 8000
 rts
fl1:
 pla
 rts
icon1:
{first} jsr a16 flip
 ldx i2 0000
{} rtl
icon2:
 lda alX {}
 jsr a16 flip
 sta aY 0202
 rtl
",
        if deluxe { " sta aX 0202\n" } else { "" },
        icon(s.icons[1])
    );
    t += "
text:                     ; A of 8 bits, Y = string: if it is the name of a track, that of the added track
";
    if deluxe {
        t += " sep i8 20\n";
    }
    t += "
 lda al WORDH
 beq r tx3
 cpy i2 BNAMES
 bcc r tx0
 cpy i2 BNAMES_END
 bcc r tx4
tx0:
 and i1 01
 beq r tx3
 cpy i2 NAMES
 bcc r tx3
 cpy i2 NAMES_END
 bcs r tx3
 phx
 rep i8 20
 tya
 sec
 sbc i2 NAMES
 ldx i2 ffff
tx1:
 inx
 sec
 sbc i2 NAME_SIZE
 bcs r tx1
 jsr a16 place
 beq r tx2
tx5:
 jsr a16 record_of
 lda alX NAME
 tay
 phk
 plb
tx2:
 sep i8 20
 plx
 lda d 01                 ; the other half of A is the row of the text
 xba
tx3:
";
    t += if deluxe { " lda i1 29\n sta d 04\n rtl\n" } else { " lda aY 0000\n sta d 04\n iny\n rtl\n" };
    t += "
tx4:                      ; name of an arena
 and i1 f0
 beq r tx3
 phx
 rep i8 20
 tya
 sec
 sbc i2 BNAMES
 ldx i2 ffff
tx6:
 inx
 sec
 sbc i2 NAME_SIZE
 bcs r tx6
 jsr a16 arena_at
 beq r tx2
 bra r tx5
text_end:                 ; the caller needs A
 pha
 phb
 pla
 cmp i1 BANK
 bne r te1
 lda i1 81
 pha
 plb
te1:
 pla
 rep i8 20
 stx d 3c
 rtl
";
    if deluxe {
        t += &format!(
            "
objects1:
 phx
 jsr a16 obstacles
 bne r ob1
 plx
{game1}
 rtl
ob1:
 plx
 sep i8 20
 pla
 rep i8 20
 pla
 jml al {end1:06x}
objects2:
 phx
 jsr a16 obstacles
 bne r ob2
 plx
{game2}
 rtl
ob2:
 plx
 sep i8 20
 pla
 rep i8 20
 pla
 jml al {end2:06x}
next:                     ; Z = 1: there is no other page
 lda al WORDH
 and i2 0001
 bne r ne1
 lda a16 0b20
 cmp i2 0001
 bne r ne2
 lda al WORD
 ora i2 0100
 sta al WORD
 lda i2 ffff              ; the game adds 1: first page, with the added tracks
 rtl
ne1:
 lda i2 0000
 rtl
ne2:
 rtl
previous:
 lda al WORDH
 and i2 0001
 beq r pr1
 lda al WORD
 and i2 00ff
 sta al WORD
 lda i2 0002              ; the game subtracts 1
 rtl
pr1:
 lda a16 0b20
 cmp i2 0000
 rtl
picture:                  ; X = place of a track -> number
 lda al WORDH
 and i2 0001
 beq r pi1
 cpx i2 0019
 bcs r pi1
 phx
 jsr a16 place
 beq r pi0
 jsr a16 record_of
 lda alX BASE
 and i2 00ff
 plx
 tax
 rtl
pi0:
 plx
pi1:
 lda alX CUPS
 and i2 00ff
 tax
 rtl
",
            game1 = game(s.objects[0], 6),
            game2 = game(s.objects[1], 6),
            end1 = 0x88_0000 | rom.word(s.objects[0] + 26) as u32,
            end2 = 0xa4_0000 | rom.word(s.objects[1] + 26) as u32,
        );
    } else {
        t += &format!(
            "
objects1:
 phx
 jsr a16 obstacles
 bne r ob1
 plx
{game}
 rtl
ob1:
 plx
 rtl
turn:                     ; A = keys: R shows the added tracks, L goes back. Z = 1 if nothing changes
 and i2 0030
 beq r tu2
 cmp i2 0010
 beq r tu1
 lda i2 0000
 bra r tu3
tu1:
 lda i2 0100
tu3:
 eor al WORD
 and i2 0100
 beq r tu2
 eor al WORD
 sta al WORD
 phx
 phy
 lda i2 002c
 jsl al SOUND
 ply
 plx
 lda i2 0001
tu2:
 rts
keys1:
 lda a16 0d10
 jsr a16 turn
 lda a16 0d10
 and i2 9100
 rtl
keys2:
 lda a16 0d10
 jsr a16 turn
 lda a16 0d10
 and i2 9000
 beq r ke1
 lda i2 ffff              ; the game would not load again a track of the same place in the other page
 sta a16 0150
ke1:
 rtl
cup_keys:
 lda d 6a
 ora d 6c
 jsr a16 turn
 beq r ck2
 ldx i2 009c
ck1:
 lda aX 0202
 eor i2 8000
 sta aX 0202
 dex
 dex
 dex
 dex
 bpl r ck1
ck2:
 lda d 6a
 ora d 6c
 rtl
",
            game = game(s.objects[0], 16),
        );
    }
    t += "
obstacles:                ; $08 = positions of the obstacles of an added track; Z = 1: track of the game
 jsr a16 current
 beq r obs
 lda alX OBJECTS
 sta d 08
 lda i2 BANK
 sta d 0a
 lda i2 0001
obs:
 rts
";
    t += &battle_code(rom);
    let r = |field: usize| records + field as u32;
    let b = &s.battle;
    let battle_names = b.names as u32 & 0xffff;
    let rows = arena_pages(rom.kind).0;
    let names = s.names.0 as u32 & 0xffff;
    assemble(
        &t,
        origin,
        &[
            ("STARTH", start >> 8 & 0xff), ("WORD", WORD), ("WORDH", WORD + 1), ("BANK", origin >> 16), ("SLOTS", slots), ("CUPS", s.cups), ("BASE", r(R_BASE)),
            ("MAP", r(R_MAP)), ("MAP2", r(R_MAP + 2)), ("ITEMS", r(R_ITEMS)), ("ITEMS2", r(R_ITEMS + 2)), ("AREAS", r(R_AREAS)),
            ("AREAS2", r(R_AREAS + 2)), ("TARGETS", r(R_TARGETS)), ("KART", r(R_START)), ("KART2", r(R_START + 2)), ("KART4", r(R_START + 4)), ("START", start & 0xffff),
            ("FINISH", r(R_FINISH)), ("FINISH2", r(R_FINISH + 2)), ("FINISH4", r(R_FINISH + 4)), ("FINISH5", r(R_FINISH + 5)), ("OBJECTS", r(R_OBJECTS)),
            ("NAME", r(R_NAME)), ("NAMES", names), ("NAMES_END", names + (places(rom.kind) * s.names.1) as u32), ("NAME_SIZE", s.names.1 as u32),
            ("AREAS_END", s.areas_end), ("FINISH_END", s.finish_end), ("RTS", s.rts), ("SOUND", s.sound),
            ("THEME", r(R_THEME)), ("SLOT", r(R_SLOT)), ("PLAYERS", r(R_PLAYERS)), ("GATES", r(R_GATES)), ("GATES2", r(R_GATES + 2)), ("LIST", origin & 0xff_0000), ("LIST2", origin & 0xff_0000 | 2), ("LIST4", origin & 0xff_0000 | 4), ("LIST6", origin & 0xff_0000 | 6),
            ("ARENAS", slots + places(rom.kind) as u32), ("ROWS", rows as u32), ("LAST", (pages as u32) << 12),
            ("BNAMES", battle_names), ("BNAMES_END", battle_names + (rows * s.names.1) as u32),
            ("PLAYERS_END", 0x80_0000 | (b.players + 0x25) as u32), ("GATES_END", 0x80_0000 | (b.gates + 0x25) as u32), ("LEAF_END", 0x80_0000 | (b.page + 0x61) as u32),
        ],
    )
}

/// Routines of the battle mode
fn battle_code(rom: &Rom) -> String {
    let b = sites(rom.kind).battle;
    let deluxe = rom.kind.is_deluxe();
    let game = |at, len| game_code(rom, at, len);
    let mut t = String::from(
        "
arena_at:                 ; X = row of the battle menu -> A = added arena that is there (from 1, 0: none)
 lda al WORD
 and i2 f000
 beq r pg3
 phy
 xba
 lsr a
 lsr a
 lsr a
 lsr a
 tay
 txa
pg1:
 dey
 beq r pg2
 clc
 adc i2 ROWS
 bra r pg1
pg2:
 tax
 ply
 lda alX ARENAS
 and i2 00ff
pg3:
 rts
turn_to:                  ; A = page, in the upper bits
 eor al WORD
 and i2 f000
 eor al WORD
 sta al WORD
 rts
place_of:                 ; X = record of an arena -> A = its row, X = its page
 lda alX SLOT
 and i2 00ff
 ldx i2 0000
po1:
 inx
 sec
 sbc i2 ROWS
 bcs r po1
 adc i2 ROWS
 rts
page_bits:                ; X = page -> A
 txa
 xba
 asl a
 asl a
 asl a
 asl a
 rts
pick:                     ; Y = row. Z = 1: this arena is already loaded
 phx
 phy
 tyx
",
    );
    if deluxe {
        t += "
 cpx i2 ROWS              ; second page of the game, or eleventh arena
 bcs r pk1
";
    }
    t += "
 jsr a16 arena_at
 beq r pk1
 tay
 eor al WORD
 and i2 00ff
 pha
 tya
 jsr a16 record_of
 lda alX BASE
 and i2 00ff
 tax
 eor al 7e0124
 ora sr 01
 sta sr 01
 txa
 sta al 7e0124
 tya
 eor al WORD
 and i2 00ff
 eor al WORD
 jsr a16 set
";
    if deluxe {
        t += " lda i2 0000
 sta al 7e0bee
";
    }
    let pick = game(b.pick, 12);
    t += &format!(
        "
 pla
 ply
 plx
 cmp i2 0000
 rtl
pk1:
 ply
 plx
 lda al WORD
 and i2 00ff
 beq r pk2
 lda al WORD
 and i2 ff00
 jsr a16 set
{pick}
 lda i2 0001
 rtl
pk2:
{pick}
 rtl
theme:                    ; X = track
 phx
 jsr a16 current
 beq r th1
 lda alX THEME
 and i2 00ff
 beq r th1                ; a race track: that of its base
 and i2 00fe
 plx
 rtl
th1:
 plx
{}
 rtl
players:                  ; places the two karts
 phx
 jsr a16 current
 beq r pl1
 txa
 clc
 adc i2 PLAYERS
 plx
 phb
 phk
 plb
 sta d 00
 ldy i2 010e
pl2:
 ldx dY 00
 beq r pl3
 phy
 ldy d 00
 lda aY 0000
 sta dX 18
 lda aY 0002
 sta dX 1c
 stz dX 20
 iny
 iny
 iny
 iny
 sty d 00
 ply
 iny
 iny
 bra r pl2
pl3:
 plb
 sep i8 20
 pla
 rep i8 20
 pla
 jml al PLAYERS_END
pl1:
 plx
{}
 rtl
row:                      ; the cursor goes to the current arena, and the menu to its page
 phx
 jsr a16 current
 beq r ro1
 jsr a16 place_of
 pha
 jsr a16 page_bits
 jsr a16 turn_to
 pla
 plx
 rtl
ro1:
 lda i2 0000
 jsr a16 turn_to
 plx
{}
 rtl
",
        game(b.theme, if deluxe { 4 } else { 6 }),
        game(b.players, 4),
        game(b.row, if deluxe { 4 } else { 6 }),
    );
    if !deluxe {
        t += &format!(
            "
mark:                     ; row of the name to light up; none if another page is shown
 phx
 jsr a16 current
 beq r mk1
 jsr a16 place_of
 pha
 jsr a16 page_bits
 eor al WORD
 and i2 f000
 bne r mk2
 pla
 plx
 rtl
mk1:
 plx
{}
 pha
 pha
 tax
 jsr a16 arena_at
 bne r mk2
 pla
 pla
 rtl
mk2:
 pla
 pla
 sep i8 20
 pla
 rep i8 20
 pla
 jml al RTS
leaf:
 lda a16 0d10
 and i2 0030
 beq r lf1
 and i2 0010
 beq r lf2
 lda al WORD
 and i2 f000
 cmp i2 LAST
 bcs r lf1
 adc i2 1000
 bra r lf3
lf2:
 lda al WORD
 and i2 f000
 beq r lf1
 sec
 sbc i2 1000
lf3:
 jsr a16 turn_to
 phx
 phy
 lda i2 002c
 jsl al SOUND
 ply
 plx
lf1:
 lda a16 0d10
 and i2 9000
 rtl
",
            game(b.mark, 6)
        );
        return t;
    }
    // The second page of the game may be locked ($0B58 = 0); those of the arenas follow it.
    t += "
leaf:
 lda a16 0174
 cmp i2 0002
 beq r lf1
 lda a16 002a
 cmp i2 0020
 beq r lfl
 cmp i2 0010
 beq r lfr
lf1:
 lda a16 0174
 cmp i2 0004
 beq r lf0
 lda a16 0028
 cmp i2 0020
 beq r lfl
 cmp i2 0010
 beq r lfr
lf0:
 lda a16 0b58
 beq r lfe
 rtl
lfr:
 lda al WORD
 and i2 f000
 bne r lf3
 lda a16 0b58
 beq r lf2
 lda a16 0b25
 and i2 00ff
 beq r lf0
lf2:
 sep i8 20
 stz a16 0b25
 rep i8 20
 lda i2 1000
 bra r lf5
lf3:
 cmp i2 LAST
 bcs r lfe
 adc i2 1000
 bra r lf5
lfl:
 lda al WORD
 and i2 f000
 beq r lf0
 sec
 sbc i2 1000
 bne r lf5
 lda a16 0b58
 beq r lf5
 sep i8 20
 lda i1 01
 sta a16 0b25
 rep i8 20
 lda i2 0000
lf5:
 jsr a16 turn_to
 jsl al 84da5a
lfe:
 sep i8 20
 pla
 rep i8 20
 pla
 jml al LEAF_END
is_added:                 ; A, without a change to X
 phx
 jsr a16 current
 plx
 cmp i2 0000
 rts
";
    t += &format!(
        "
gates:                    ; $0A84 = set of gates; $0A86 = its number
 phx
 jsr a16 current
 beq r ga1
 lda a16 0a86
 and i2 0001
 sta a16 0a86
 beq r ga2
 lda alX GATES2
 bra r ga3
ga2:
 lda alX GATES
ga3:
 sta a16 0a84
 plx
 sep i8 20
 pla
 rep i8 20
 pla
 jml al GATES_END
ga1:
 plx
{}
 rtl
",
        game(b.gates, 6)
    );
    // The code of the game reads the gates in its own bank: these copies of it also read them in that of the block.
    let two = |name: &str, code: &dyn Fn(&str, &dyn Fn(usize) -> String) -> String| {
        let (own, theirs) = (code("a", &|n| format!("alX {}", ["LIST", "LIST2", "LIST4", "LIST6"][n / 2])), code("b", &|n| format!("aX {n:04x}")));
        format!("\n{name}:\n pha\n jsr a16 is_added\n beq r {name}_\n pla\n{own}\n{name}_:\n pla\n{theirs}\n")
    };
    // X = set; Z = 1: it is empty
    t += &two("gate", &|k, at| {
        format!(
            " lda {0}
 beq r gt3{k}
 lda a16 0a80
gt1{k}:
 cmp {0}
 bcc r gt2{k}
 sec
 sbc {0}
 sta a16 0a80
 bra r gt1{k}
gt2{k}:
 asl a
 asl a
 asl a
 inc a
 inc a
 clc
 adc a16 0a84
 tax
 lda {0}
 sta a16 0a00
 lda {1}
 sta a16 0a02
 lda {2}
 sta a16 0a04
 lda {3}
 sta a16 0a0e
 lda i2 0001
gt3{k}:
 rtl",
            at(0),
            at(2),
            at(4),
            at(6)
        )
    });
    t += &two("gate_turn", &|k, at| format!("gu1{k}:\n cmp {0}\n bcc r gu2{k}\n sec\n sbc {0}\n bra r gu1{k}\ngu2{k}:\n rtl", at(0)));
    t += &two("gate_last", &|k, at| format!(" cmp {}\n bcc r gl{k}\n stz a16 0a80\ngl{k}:\n rtl", at(0)));
    t
}

fn block_of(data: &[u8], kind: Kind) -> Option<usize> {
    let at = sites(kind).slot;
    let number = |a: usize, n: usize| Some(data.get(a..a + n)?.iter().rev().fold(0, |v, &b| v << 8 | b as usize));
    // The word before the routine gives the start of the block.
    let code = number(at + 1, 3).filter(|_| data[at] == 0x22)? & 0x3f_ffff;
    let start = code & 0x3f_0000 | number(code.checked_sub(2)?, 2)?;
    data.get(start..start + 8).is_some_and(|m| m == MAGIC || m == MAGIC_1).then_some(start)
}

/// For a test: the added track `index` in the whole first cup of the additional page.
pub(crate) fn fill_first_cup(data: &mut [u8], kind: Kind, index: usize) {
    if let Some(start) = block_of(data, kind) {
        let at = start + u16::from_le_bytes([data[start + MENU], data[start + MENU + 1]]) as usize;
        data[at..at + 5].fill(index as u8 + 1);
    }
}

fn code_of(c: char) -> u8 {
    match c {
        '0'..='9' => c as u8 - b'0',
        'A'..='Z' => c as u8 - b'A' + 10,
        _ => 0x2c,
    }
}

const DAMAGED: &str = "The added tracks of this ROM are damaged.";

/// Put back the code of the game under the hooks. Returns the place of the block, and of the list of its data.
pub(crate) fn unhook(data: &mut [u8], kind: Kind) -> Result<Option<(usize, usize)>, String> {
    let Some(start) = block_of(data, kind) else { return Ok(None) };
    let mut a = start + HEAD;
    loop {
        let head = data.get(a..a + 4).ok_or(DAMAGED)?;
        let at = head[0] as usize | (head[1] as usize) << 8 | (head[2] as usize) << 16;
        if at == 0 {
            return Ok(Some((start, a + 3 - start)));
        }
        let end = a + 4 + head[3] as usize;
        let bytes = data.get(a + 4..end).ok_or(DAMAGED)?.to_vec();
        data.get_mut(at..at + bytes.len()).ok_or(DAMAGED)?.copy_from_slice(&bytes);
        a = end;
    }
}

/// A set of gates: how many, then x, y, 0 and angle of each
pub(crate) fn parse_gates(data: &[u8], at: usize) -> Option<Vec<Gate>> {
    let word = |a: usize| Some(u16::from_le_bytes([*data.get(a)?, *data.get(a + 1)?]));
    let n = word(at).filter(|&n| n as usize <= GATES_MAX)? as usize;
    (0..n).map(|i| at + 2 + 8 * i).map(|a| Some(Gate { x: word(a)?, y: word(a + 2)?, angle: word(a + 6)? })).collect()
}
fn pack_gates(set: &[Gate]) -> Vec<u8> {
    [set.len() as u16].into_iter().chain(set.iter().flat_map(|g| [g.x, g.y, 0, g.angle])).flat_map(u16::to_le_bytes).collect()
}

/// Gates of an arena of the game (Deluxe)
pub fn game_gates(rom: &Rom, track: usize) -> [Vec<Gate>; 2] {
    if !rom.kind.is_deluxe() || track >= rom.tables.tracks || !rom.is_battle(track) {
        return Default::default();
    }
    let sets = 0xa_0000 | rom.word(sites(rom.kind).battle.gates + 0x26 + 2 * track) as usize;
    [2, 4].map(|k| parse_gates(&rom.data, 0xa_0000 | rom.word(sets + k) as usize).unwrap_or_default())
}

/// Take the added tracks out of the ROM, once unhooked.
pub(crate) fn take(rom: &mut Rom, (start, list): (usize, usize)) -> Result<Vec<Extra>, String> {
    let len = rom.word(start + 8) as usize;
    let block = rom.data.get(start..start + len).ok_or(DAMAGED)?.to_vec();
    let word = |a: usize| Some(u16::from_le_bytes([*block.get(a)?, *block.get(a + 1)?]) as usize);
    let long = |a: usize| Some((word(a)? | (*block.get(a + 2)? as usize) << 16) & 0x3f_ffff);
    let read = || -> Option<(Vec<Extra>, Vec<(usize, usize)>)> {
        let mut a = list;
        let mut areas = vec![];
        while long(a)? != 0 {
            areas.push((long(a)?, word(a + 3)?));
            a += 5;
        }
        let records = word(10)?;
        let mut out = vec![];
        for r in (records..).step_by(RECORD).take_while(|&r| block.get(r + R_NAME + 2).is_some_and(|&b| b == 0xa5)) {
            let map = crate::codec::decompress(&crate::codec::decompress(&rom.data, long(r + R_MAP)?).ok()?.0, 0).ok()?.0;
            let base = block[r + R_BASE] as usize;
            let items = long(r + R_ITEMS)?;
            let name = (word(r + R_NAME)? | start & 0x3f_0000) + if rom.kind.is_deluxe() { 0 } else { 1 };
            let name = rom.data.get(name..name + NAME_MAX)?.iter().take_while(|&&c| c != 0xff).map(|&c| match c {
                0..=9 => (b'0' + c) as char,
                10..=35 => (b'A' + c - 10) as char,
                _ => ' ',
            });
            let battle = block[r + R_THEME] != 0;
            let v = |i: usize| word(r + R_START + 2 * i).map(|v| v as u16 as i16);
            let cell = word(r + R_FINISH + 2)?;
            let targets = long(r + R_AREAS)? & 0x3f_0000 | word(r + R_TARGETS)?;
            let route = Route {
                areas: route::parse(&rom.data, long(r + R_AREAS)?, targets)?,
                starts: if battle { Starts::Battle([(v(2)?, v(3)?), (v(0)?, v(1)?)]) } else { Starts::Race { x: v(0)?, y: v(1)?, side: v(2)? } },
                finish: (!battle).then_some(route::Finish { line: word(r + R_FINISH)? as u16, x: (cell % 64) as u8, y: (cell / 64) as u8, w: block[r + R_FINISH + 4], h: block[r + R_FINISH + 5] }),
            };
            let theme = *rom.data.get(rom.tables.track_themes + base).filter(|_| base < rom.tables.tracks && rom.is_battle(base) == battle)?;
            let theme = if battle { block[r + R_THEME] & !1 } else { theme };
            if theme as usize >= 2 * rom.tables.themes {
                return None;
            }
            let gates = if battle && rom.kind.is_deluxe() {
                [0, 2].map(|k| parse_gates(&rom.data, start & 0x3f_0000 | word(r + R_GATES + k).unwrap_or(0)))
            } else {
                [Some(vec![]), Some(vec![])]
            };
            let [Some(a), Some(b)] = gates else { return None };
            let background = background::read(rom, background::EXTRAS + out.len()).unwrap_or(theme);
            let level = Level { theme, background, items: Item::parse(rom.data.get(items..items + ITEMS)?), map: Some(map).filter(|m| m.len() == SIZE * SIZE)?, route };
            out.push(Extra { name: name.collect(), slot: block[r + R_SLOT] as usize, base, obstacles: block[r + R_OBSTACLES] != 0, level, gates: [a, b] });
        }
        Some((out, areas))
    };
    let (out, areas) = read().ok_or(DAMAGED)?;
    if areas.iter().any(|(at, n)| at + n > rom.data.len()) {
        return Err(DAMAGED.into());
    }
    for (at, n) in areas.into_iter().chain([(start, len)]) {
        rom.data[at..at + n].fill(0);
    }
    Ok(out)
}

/// Add the tracks to the ROM, once all the rest is written.
pub(crate) fn write(rom: &mut Rom, list: &[Extra]) -> Result<(), String> {
    if list.is_empty() {
        return Ok(());
    }
    let battle = |e: &Extra| rom.is_battle(e.base);
    let hooks = hooks(rom.kind, list.iter().any(|e| !battle(e)), list.iter().any(battle));
    // The places of the arenas follow those of the races.
    let races = places(rom.kind);
    let count = races + arena_places(rom.kind);
    let mut slots = vec![0u8; count];
    let pages = list.iter().filter(|e| battle(e)).map(|e| e.slot / arena_pages(rom.kind).0 + 1).max().unwrap_or(0);
    let mut areas = vec![];
    let mut put = |rom: &mut Rom, data: &[u8]| -> Result<usize, String> {
        let at = rom.allocate(data.len())?;
        rom.data[at..at + data.len()].copy_from_slice(data);
        areas.push((at, data.len()));
        Ok(at)
    };
    let mut placed = vec![];
    for (i, e) in list.iter().enumerate() {
        let fail = |m: String| format!("{}: {m}", e.name);
        check_info(rom, e).map_err(fail)?;
        let own = if rom.is_battle(e.base) { &mut slots[races..] } else { &mut slots[..races] };
        let slot = own.get_mut(e.slot).ok_or_else(|| fail("there is no such place in the menu".into()))?;
        if std::mem::replace(slot, i as u8 + 1) != 0 {
            return Err(fail("another added track has the same place in the menu".into()));
        }
        if e.level.items.len() > MAX_ITEMS {
            return Err(fail(format!("{} items, the maximum is {MAX_ITEMS}", e.level.items.len())));
        }
        let map = put(rom, &Rom::pack(&e.level.map).map_err(fail)?)?;
        let (data, targets) = route::packed(&e.level.route.areas).map_err(fail)?;
        let path = put(rom, &data)?;
        placed.push((map, path, targets));
    }
    let undo: Vec<u8> = hooks.iter().flat_map(|h| [h.at as u8, (h.at >> 8) as u8, (h.at >> 16) as u8, h.len as u8].into_iter().chain(rom.data[h.at..h.at + h.len].iter().copied())).chain([0; 3]).collect();
    let used: Vec<u8> = areas.iter().flat_map(|&(a, n)| [a as u8, (a >> 8) as u8, (a >> 16) as u8, n as u8, (n >> 8) as u8]).chain([0; 3]).collect();
    // One more byte: the mark after the last record
    let records = HEAD + undo.len() + used.len();
    let menu = records + RECORD * list.len() + RECORD;
    let own = menu + count;
    let middle = |e: &Extra| if rom.is_battle(e.base) { GATES } else { OBJECTS };
    let code = own + list.iter().map(|e| ITEMS + middle(e) + NAME_MAX + 2).sum::<usize>();
    let len = code + build(rom, 0xc0_0000, 0, 0, 0, 0).bytes.len();
    let middles: Vec<usize> = list.iter().map(middle).collect();
    let start = rom.allocate(len)?;
    let base = 0xc0_0000 | start as u32;
    let built = build(rom, base + code as u32, base, base + menu as u32, base + records as u32, pages);
    let mut b = MAGIC.to_vec();
    b.extend((len as u16).to_le_bytes());
    b.extend((records as u16).to_le_bytes());
    b.extend((menu as u16).to_le_bytes());
    b.extend(undo);
    b.extend(used);
    let mut mine = start + own;
    for ((e, (map, path, targets)), middle) in list.iter().zip(&placed).zip(&middles) {
        let mut r = [0u8; RECORD];
        let mut long = |at: usize, v: usize| r[at..at + 3].copy_from_slice(&(0xc0_0000 | v as u32).to_le_bytes()[..3]);
        long(R_MAP, *map);
        long(R_ITEMS, mine);
        long(R_AREAS, *path);
        r[R_BASE] = e.base as u8;
        r[R_SLOT] = e.slot as u8;
        r[R_OBSTACLES] = e.obstacles as u8;
        r[R_TARGETS..R_TARGETS + 2].copy_from_slice(&((path + targets) as u16).to_le_bytes());
        let mut word = |at: usize, v: u16| r[at..at + 2].copy_from_slice(&v.to_le_bytes());
        match (e.level.route.starts, e.level.route.finish) {
            (Starts::Race { x, y, side }, Some(f)) => {
                [x, y, side].into_iter().enumerate().for_each(|(k, v)| word(R_START + 2 * k, v as u16));
                word(R_FINISH, f.line);
                word(R_FINISH + 2, f.y as u16 * 64 + f.x as u16);
                word(R_FINISH + 4, u16::from_le_bytes([f.w, f.h]));
                word(R_OBJECTS, (mine + ITEMS) as u16);
            }
            // The second player comes first.
            (Starts::Battle([a, b]), _) => {
                [b.0, b.1, a.0, a.1].into_iter().enumerate().for_each(|(k, v)| word(R_PLAYERS + 2 * k, v as u16));
                word(R_GATES, (mine + ITEMS) as u16);
                word(R_GATES + 2, (mine + ITEMS + GATES / 2) as u16);
            }
            _ => return Err(format!("{}: this race track has no finish line", e.name)),
        }
        word(R_NAME, (mine + ITEMS + middle) as u16);
        r[R_NAME + 2] = 0xa5;
        r[R_THEME] = if rom.is_battle(e.base) { e.level.theme | 1 } else { 0 };
        mine += ITEMS + middle + NAME_MAX + 2;
        b.extend(r);
    }
    b.extend([0; RECORD]);
    b.extend(&slots);
    for e in list {
        let mut items: Vec<u8> = e.level.items.iter().flat_map(|i| i.bytes()).collect();
        items.resize(ITEMS, 0xff);
        b.extend(items);
        if rom.is_battle(e.base) {
            for set in &e.gates {
                let mut gates = pack_gates(set);
                gates.resize(GATES / 2, 0);
                b.extend(gates);
            }
        } else {
            let at = obstacles_at(rom, e.base);
            b.extend(if e.obstacles { rom.data[at..at + OBJECTS].to_vec() } else { vec![0; OBJECTS] });
        }
        let attribute = (!rom.kind.is_deluxe()).then_some(0x29);
        let mut name: Vec<u8> = attribute.into_iter().chain(e.name.chars().map(code_of)).collect();
        name.resize(NAME_MAX + 2, 0xff);
        b.extend(name);
    }
    b.extend(&built.bytes);
    debug_assert_eq!(b.len(), len);
    rom.data[start..start + len].copy_from_slice(&b);
    for h in &hooks {
        rom.data[h.at..h.at + h.len].fill(0xea);
        rom.data[h.at] = 0x22;
        rom.data[h.at + 1..h.at + 4].copy_from_slice(&built.at(h.routine).to_le_bytes()[..3]);
        rom.data[h.at + 4..h.at + 4 + h.tail.len()].copy_from_slice(h.tail);
    }
    Ok(())
}

fn obstacles_at(rom: &Rom, track: usize) -> usize {
    match (rom.kind.is_deluxe(), track) {
        (false, _) => 0x5_c800 + OBJECTS * track,
        (true, 0..0x18) => 0x8_e000 + OBJECTS * track,
        _ => 0xb_3100 + OBJECTS * (track - 0x18),
    }
}

pub fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("a name is needed".into());
    }
    if name.len() > NAME_MAX || !name.chars().all(|c| matches!(c, 'A'..='Z' | '0'..='9' | ' ')) {
        return Err(format!("name: {NAME_MAX} characters at most, A-Z, 0-9 and space"));
    }
    Ok(())
}

/// Longest name in the menu: the battle menu of Deluxe has two columns.
pub fn name_max(kind: Kind, battle: bool) -> usize {
    if battle && kind.is_deluxe() { 14 } else { NAME_MAX }
}

fn check_info(rom: &Rom, e: &Extra) -> Result<(), String> {
    check_name(&e.name)?;
    let most = name_max(rom.kind, e.base < rom.tables.tracks && rom.is_battle(e.base));
    if e.name.len() > most {
        return Err(format!("name: {most} characters at most"));
    }
    if e.base < rom.tables.tracks && rom.is_battle(e.base) {
        return if !matches!(e.level.route.starts, Starts::Battle(_)) {
            Err("this is not a battle arena".into())
        } else if e.level.theme as usize >= 2 * rom.tables.themes {
            Err("unknown theme".into())
        } else if e.gates.iter().any(|g| g.len() > GATES_MAX) {
            Err(format!("too many gates: {GATES_MAX} at most in a set"))
        } else {
            Ok(())
        };
    }
    if e.base >= rom.tables.tracks || rom.is_battle(e.base) || rom.data[rom.tables.track_themes + e.base] != e.level.theme {
        return Err("no race track of the game has this theme".into());
    }
    Ok(())
}
