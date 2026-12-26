//! The additional battle arena of Super Mario Kart Deluxe.
//!
//! The game has no free track number: the arena is a variant of Battle Map 2 (track $17),
//! selected in the menu. It keeps its theme, music and starting positions.
use crate::background;
use crate::arena_patch::{self, ArenaPatch};
use crate::codec::decompress;
use crate::level::{self, Issue, Item, Level, MAX_ITEMS, SIZE};
use crate::rom::{Kind, Rom};
use crate::route::Route;
use crate::theme::{self, BEACH, Theme};

pub const NAME_MAX: usize = 12;
pub const GATES_MIN: usize = 8;
pub const GATES_MAX: usize = 11;
pub const ZONES_MAX: usize = 32;
/// Karts start there (unless Battle Map 2 is changed: the start is shared), and the Shine stands in the middle (tiles).
pub const STARTS: [(i32, i32); 2] = [(64, 79), (64, 49)];
/// Track whose number, theme and starts are used: Battle Map 2.
pub const TRACK: usize = 23;
pub const SHINE: (i32, i32) = (64, 64);

/// Set by the menu when the arena is chosen (with track $17).
pub(crate) const FLAG: u32 = 0x7e_0bee;
pub(crate) const FLAG_VALUE: u16 = 0x4b49;

const TABLE: usize = 0x2e_2000;
const MAGIC: &[u8; 8] = b"SMKED1\0\0";
const DATA: usize = 0x2e_2400;
const DATA_END: usize = 0x2e_8000;
/// Gate lists: they must be in bank $8A.
const GATES: usize = 0xa_ff10;

/// Gate Rush gate, in pixels. `angle`: 65536 for a full turn, clockwise; 0 = driven through northwards.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gate {
    pub x: u16,
    pub y: u16,
    pub angle: u16,
}

/// Where Lakitu drops a kart that fell in this rectangle. Rectangle in cells of 2 x 2 tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zone {
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    /// Drop point, in tiles.
    pub drop: (u8, u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Arena {
    pub name: String,
    pub level: Level,
    /// The game picks one of the two sets.
    pub gates: [Vec<Gate>; 2],
    pub zones: Vec<Zone>,
    /// For a track added to the game
    pub extra: Option<crate::extra::Info>,
    /// Road being drawn: it only lives in the editor
    pub road: Option<crate::circuit::Plan>,
}

impl Arena {
    /// Koopa Island, the first arena made for this menu entry.
    pub fn koopa_island() -> Arena {
        let half = [
            (40, 22), (56, 26), (24, 32), (24, 42), (33, 33), (43, 43), (58, 58), (34, 58),
            (84, 22), (70, 33), (100, 36), (92, 33), (83, 43), (66, 46), (100, 57), (90, 56),
        ];
        let items = half.iter().enumerate().flat_map(|(i, &(x, y))| {
            let i = i as u8;
            [Item { code: i % 4, x, y }, Item { code: (i + 2) % 4, x: 126 - x, y: 126 - y }]
        });
        let g = |l: &[(u16, u16, u16)]| l.iter().map(|&(x, y, angle)| Gate { x, y, angle }).collect::<Vec<_>>();
        let z = |x, y, w, h, drop| Zone { x, y, w, h, drop };
        Arena {
            name: "KOOPA ISLAND".into(),
            level: Level { theme: BEACH, background: BEACH, map: include_bytes!("../assets/koopa_island.map").to_vec(), items: items.collect(), route: Route::arena() },
            gates: [
                g(&[(512, 512, 0), (512, 240, 0x4000), (784, 512, 0x8000), (512, 784, 0xc000), (240, 512, 0), (200, 200, 0x2000),
                    (824, 824, 0xa000), (824, 200, 0x6000), (216, 812, 0xe000), (400, 480, 0), (624, 544, 0x8000)]),
                g(&[(512, 512, 0x4000), (340, 340, 0x2000), (684, 684, 0xa000), (684, 340, 0x6000), (340, 684, 0xe000), (200, 420, 0x4000),
                    (824, 604, 0xc000), (604, 200, 0), (420, 824, 0x8000), (512, 360, 0x4000), (512, 664, 0xc000)]),
            ],
            zones: vec![
                z(0, 0, 32, 20, (46, 25)), z(32, 0, 32, 20, (81, 25)), z(44, 20, 20, 12, (103, 46)), z(44, 32, 20, 12, (103, 81)),
                z(32, 44, 32, 20, (81, 102)), z(0, 44, 32, 20, (46, 102)), z(0, 32, 20, 12, (25, 81)), z(0, 20, 20, 12, (25, 46)),
                z(20, 20, 24, 24, (64, 64)),
            ],
            extra: None,
            road: None,
        }
    }
}

fn patch(kind: Kind) -> &'static ArenaPatch {
    if kind == Kind::DeluxeEu { &arena_patch::EU } else { &arena_patch::US }
}

fn installed(rom: &Rom) -> bool {
    &rom.data[TABLE..TABLE + 8] == MAGIC
}

pub fn read(rom: &Rom) -> Result<Option<Arena>, String> {
    if !installed(rom) {
        if patch(rom.kind).hunks.iter().any(|(at, old, _)| &rom.data[*at..at + old.len()] != *old) {
            return Err("This ROM already contains an arena added by another tool, which cannot be edited. Open the original Deluxe ROM: Koopa Island is available as a template.".into());
        }
        return Ok(None);
    }
    let bad = || "The arena stored in this ROM is damaged.".to_string();
    let once = decompress(&rom.data, rom.pointer(TABLE + 8))?.0;
    let map = decompress(&once, 0)?.0;
    if map.len() != SIZE * SIZE {
        return Err(bad());
    }
    let ov = rom.pointer(TABLE + 0xc);
    let items = Item::parse(rom.data.get(ov..ov + 3 * (MAX_ITEMS + 1)).ok_or_else(bad)?);
    let gates = [0, 1].map(|k| {
        let at = 0xa_0000 + rom.word(GATES + 2 + 2 * k) as usize;
        (0..(rom.word(at) as usize).min(GATES_MAX))
            .map(|i| Gate { x: rom.word(at + 2 + 8 * i), y: rom.word(at + 4 + 8 * i), angle: rom.word(at + 8 + 8 * i) })
            .collect()
    });
    let (za, zt) = (rom.pointer(TABLE + 0x10), rom.pointer(TABLE + 0x14));
    let zones = (0..ZONES_MAX)
        .map(|i| (&rom.data[za + 5 * i..za + 5 * i + 5], &rom.data[zt + 3 * i..zt + 3 * i + 2]))
        .take_while(|(a, _)| a[0] != 0xff)
        .map(|(a, t)| Zone { x: a[1], y: a[2], w: a[3], h: a[4], drop: (t[0], t[1]) })
        .collect();
    let n = patch(rom.kind).name;
    let name = rom.data[n..n + NAME_MAX].iter().take_while(|&&c| c != 0xff);
    let name = name.map(|&c| match c {
        0..=9 => (b'0' + c) as char,
        10..=35 => (b'A' + c - 10) as char,
        _ => ' ',
    });
    Ok(Some(Arena { name: name.collect(), level: Level { theme: BEACH, background: background::read(rom, background::ARENA).unwrap_or(BEACH), map, items, route: Route::arena() }, gates, zones, extra: None, road: None }))
}

/// Install, replace or remove the arena.
pub(crate) fn write(rom: &mut Rom, arena: Option<&Arena>) -> Result<(), String> {
    read(rom)?;
    let p = patch(rom.kind);
    if installed(rom) {
        for (at, old, _) in p.hunks {
            rom.data[*at..at + old.len()].copy_from_slice(old);
        }
        rom.data[p.name..p.name + NAME_MAX + 1].fill(0xff);
        rom.data[TABLE..DATA_END].fill(0);
        rom.data[GATES..0xb_0000].fill(0xff);
    }
    let Some(a) = arena else { return Ok(()) };
    for (at, _, new) in p.hunks {
        rom.data[*at..at + new.len()].copy_from_slice(new);
    }
    let mut at = DATA;
    let mut put = |rom: &mut Rom, slot: usize, block: &[u8]| {
        if at + block.len() > DATA_END {
            return Err("the arena takes too much space".to_string());
        }
        rom.data[at..at + block.len()].copy_from_slice(block);
        rom.data[TABLE + slot..TABLE + slot + 4].copy_from_slice(&(0xc0_0000 | at as u32).to_le_bytes());
        at = (at + block.len()).next_multiple_of(16);
        Ok(())
    };
    put(rom, 8, &Rom::pack(&a.level.map)?)?;
    let mut items: Vec<u8> = a.level.items.iter().flat_map(|i| i.bytes()).collect();
    items.resize(items.len().max(3 * MAX_ITEMS) + 3, 0xff);
    put(rom, 0xc, &items)?;
    let mut rects: Vec<u8> = a.zones.iter().flat_map(|z| [0, z.x, z.y, z.w, z.h]).collect();
    rects.push(0xff);
    put(rom, 0x10, &rects)?;
    let drops: Vec<u8> = a.zones.iter().flat_map(|z| [z.drop.0, z.drop.1, 3]).collect();
    put(rom, 0x14, &drops)?;

    let mut head = vec![2u8, 0];
    let mut body = Vec::new();
    for set in &a.gates {
        head.extend_from_slice(&((GATES + 6 + body.len()) as u16).to_le_bytes());
        body.extend_from_slice(&(set.len() as u16).to_le_bytes());
        body.extend(set.iter().flat_map(|g| [g.x, g.y, 0, g.angle]).flat_map(u16::to_le_bytes));
    }
    head.extend(body);
    if GATES + head.len() > 0xb_0000 {
        return Err("too many gates".into());
    }
    rom.data[GATES..GATES + head.len()].copy_from_slice(&head);
    rom.data[TABLE + 0x18..TABLE + 0x1a].copy_from_slice(&(GATES as u16).to_le_bytes());
    rom.data[TABLE..TABLE + 8].copy_from_slice(MAGIC);

    let name: Vec<u8> = a.name.chars().take(NAME_MAX).map(name_code).chain([0xff]).collect();
    rom.data[p.name..p.name + name.len()].copy_from_slice(&name);
    Ok(())
}

fn name_code(c: char) -> u8 {
    match c {
        '0'..='9' => c as u8 - b'0',
        'A'..='Z' => c as u8 - b'A' + 10,
        _ => 0x2c,
    }
}

/// `starts`: those of Battle Map 2, in pixels.
pub fn check(a: &Arena, starts: &[(i32, i32)], rom: &Rom, th: &Theme) -> Vec<Issue> {
    let mut out = level::check(&a.level, rom, th);
    let surface = |x: i32, y: i32| a.level.tile(x, y).map(|t| th.surface[t as usize]);
    // The 2 x 2 tiles around a point given by its lower right tile
    let safe = |x: i32, y: i32| (0..4).all(|i| surface(x - 1 + i % 2, y - 1 + i / 2).is_some_and(theme::is_road));

    if a.name.trim().is_empty() {
        out.push(Issue::error("The arena has no name", None));
    } else if a.name.len() > NAME_MAX || !a.name.chars().all(|c| matches!(c, 'A'..='Z' | '0'..='9' | ' ')) {
        out.push(Issue::error(format!("Name: {NAME_MAX} characters at most, A-Z, 0-9 and space"), None));
    }
    for (i, (x, y)) in starts.iter().map(|s| (s.0 / 8, s.1 / 8)).enumerate() {
        if !safe(x, y) {
            out.push(Issue::error(format!("The start of player {} is not on the ground", i + 1), Some((x, y))));
        }
    }
    if !safe(SHINE.0, SHINE.1) {
        out.push(Issue::error("The centre (Shine Thief) is not on the ground", Some(SHINE)));
    }
    if a.level.items.iter().filter(|i| i.is_panel()).count() == 0 {
        out.push(Issue::warning("No item panel", None));
    }
    for (k, set) in a.gates.iter().enumerate() {
        let n = set.len();
        if !(GATES_MIN..=GATES_MAX).contains(&n) {
            out.push(Issue::error(format!("Gate set {}: {n} gates, {GATES_MIN} to {GATES_MAX} needed", ["A", "B"][k]), None));
        }
        for (i, g) in set.iter().enumerate() {
            let (x, y) = (g.x as i32 / 8, g.y as i32 / 8);
            if !safe(x, y) {
                out.push(Issue::warning(format!("Gate {}{} is not on the ground", ["A", "B"][k], i + 1), Some((x, y))));
            }
        }
    }
    if a.zones.is_empty() || a.zones.len() > ZONES_MAX {
        out.push(Issue::error(format!("1 to {ZONES_MAX} rescue zones are needed"), None));
    }
    let mut covered = [false; 64 * 64];
    for (i, z) in a.zones.iter().enumerate() {
        let (dx, dy) = (z.drop.0 as i32, z.drop.1 as i32);
        if z.w == 0 || z.h == 0 || z.x as usize + z.w as usize > 64 || z.y as usize + z.h as usize > 64 {
            out.push(Issue::error(format!("Rescue zone {} is outside the map", i + 1), None));
            continue;
        }
        for y in z.y..z.y + z.h {
            covered[y as usize * 64 + z.x as usize..][..z.w as usize].fill(true);
        }
        if !(safe(dx, dy) && safe(dx + 1, dy + 1)) {
            out.push(Issue::error(format!("Drop point {} is not on the ground", i + 1), Some((dx, dy))));
        }
    }
    let falls = |i: usize| {
        let (x, y) = ((i % 64 * 2) as i32, (i / 64 * 2) as i32);
        (0..4).any(|k| surface(x + k % 2, y + k / 2).is_some_and(theme::is_fall))
    };
    if let Some(i) = (0..64 * 64).find(|&i| !covered[i] && falls(i)) {
        out.push(Issue::error("Deep water outside the rescue zones: Lakitu would not know where to go", Some(((i % 64 * 2) as i32, (i / 64 * 2) as i32))));
    }
    let edge = (0..SIZE as i32).flat_map(|i| [(i, 0), (i, 127), (0, i), (127, i)]);
    let mut edge = edge.filter(|&(x, y)| !surface(x, y).is_some_and(|s| theme::is_wall(s) || theme::is_fall(s)));
    if let Some(p) = edge.next() {
        out.push(Issue::warning("The edge of the map is open: close it with blocks or deep water", Some(p)));
    }
    out
}
