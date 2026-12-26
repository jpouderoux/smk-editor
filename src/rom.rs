//! ROM identification, data tables, and writing the result.
use crate::arena::{self, Arena};
use crate::background::{self, Sky};
use crate::codec::{compress, decompress};
use crate::extra::{self, Extra, Moved};
use crate::level::{Item, Level, MAX_ITEMS, SIZE};
use crate::route::{self, Route};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    OriginalUs,
    OriginalEu,
    DeluxeUs,
    DeluxeEu,
}

impl Kind {
    pub fn is_deluxe(self) -> bool {
        matches!(self, Kind::DeluxeUs | Kind::DeluxeEu)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::OriginalUs => "Super Mario Kart (USA)",
            Kind::OriginalEu => "Super Mario Kart (Europe)",
            Kind::DeluxeUs => "Super Mario Kart Deluxe (USA)",
            Kind::DeluxeEu => "Super Mario Kart Deluxe (Europe)",
        }
    }
}

/// File offsets of the tables used by the editor.
#[derive(Clone)]
pub struct Tables {
    pub tracks: usize,
    pub maps: usize,
    pub track_themes: usize,
    pub themes: usize,
    pub road: usize,
    pub palettes: usize,
    /// Landscape on the horizon: pictures, layout.
    pub background: usize,
    pub background_layout: usize,
    pub common: usize,
    /// Surface types: compressed list, index of each theme.
    pub surfaces: (usize, usize),
    pub surfaces_deluxe: usize,
    pub patterns: usize,
}

#[derive(Clone)]
pub struct Rom {
    pub kind: Kind,
    /// ROM without the 512-byte copier header.
    pub data: Vec<u8>,
    pub tables: Tables,
    /// Tracks added to the game; their numbers follow those of its own tracks. `data` holds none of their code.
    pub extras: Vec<Extra>,
    /// Tracks of the game that are not at their own place in the menus
    pub moved: Vec<Moved>,
    /// Landscapes added to the game
    pub landscapes: Vec<Sky>,
    /// The ROM as it was opened, without header
    pub original: Vec<u8>,
}

/// What a new ROM holds, instead of what the opened one does.
#[derive(Clone, Copy)]
pub struct Contents<'a> {
    pub tracks: &'a [(usize, &'a Level)],
    /// `None` leaves the ROM without the additional arena.
    pub arena: Option<&'a Arena>,
    /// Landscapes changed, with their theme
    pub skies: &'a [(u8, &'a Sky)],
    pub extras: &'a [Extra],
    pub moved: &'a [Moved],
    pub landscapes: &'a [Sky],
}

const DELUXE_LEN: usize = 0x30_0000;
/// Size of a Deluxe ROM enlarged by this program, and the largest one of the console
const MAX_LEN: usize = 0x40_0000;
/// Zeros at the end of the Deluxe ROM, after the arena area.
const DELUXE_FREE: usize = 0x2e_8000;
/// Marks an original ROM enlarged by this program.
const MAGIC: &[u8] = b"SMKED1\0\0";
/// The first pass is unpacked in a 16 KiB RAM buffer; the top of it holds other data.
const MAX_PACKED: usize = 0x3800;

impl Rom {
    pub fn parse(mut data: Vec<u8>) -> Result<Rom, String> {
        if data.len() % 1024 == 512 {
            data.drain(..512);
        }
        if data.len() < 0x8_0000 || &data[0xffc0..0xffd0] != b"SUPER MARIO KART" {
            return Err("This is not a Super Mario Kart ROM.".into());
        }
        let deluxe = &data[0xffd0..0xffd3] == b" DX";
        let kind = match (deluxe, data[0xffd9]) {
            (false, 1) => Kind::OriginalUs,
            (false, 2) => Kind::OriginalEu,
            (true, 1) => Kind::DeluxeUs,
            (true, 2) => Kind::DeluxeEu,
            _ => return Err("Only the American and European versions are supported.".into()),
        };
        let original = data.clone();
        let added = extra::unhook(&mut data, kind)?;
        let rd = |a: usize| data[a] as usize | (data[a + 1] as usize) << 8 | (data[a + 2] as usize) << 16;
        let tables = if deluxe {
            if data.len() != DELUXE_LEN && data.len() != MAX_LEN {
                return Err("Unknown version of Super Mario Kart Deluxe (unexpected size).".into());
            }
            let index = if kind == Kind::DeluxeUs { 0x1_ef13 } else { 0x1_ef15 };
            Tables {
                tracks: 122,
                maps: 0xc_0000,
                track_themes: 0xc_030f,
                themes: 17,
                road: 0xc_016e,
                palettes: 0xc_01d4,
                background: 0xc_0243,
                background_layout: 0xc_0276,
                common: 0x4_0000,
                surfaces: (0x7_fdba, index),
                surfaces_deluxe: 0xb_4980,
                patterns: 0x4_edcf,
            }
        } else {
            let us = kind == Kind::OriginalUs;
            let maps = rd(if us { 0x1_e749 } else { 0x1_e738 }) & 0x3f_ffff;
            let common = if us { 0x1_e6bd } else { 0x1_e6ac };
            if data[common - 0x2c] == 0x60 {
                return Err("This ROM was saved by Epic Edit with its own tileset format, which is not supported yet. Open the original ROM.".into());
            }
            if data[common + 0x454..common + 0x458] != [0xa0, 0xba, 0xfd, 0xa9] {
                return Err("This ROM was modified by another editor (surface types moved). Open the original ROM.".into());
            }
            Tables {
                tracks: 24,
                maps,
                track_themes: maps + 72 + 5 * 24 + 20,
                themes: 8,
                road: maps + 72,
                palettes: maps + 96,
                background: maps + 144,
                background_layout: maps + 168,
                common: (data[common + 3] as usize | (data[common + 4] as usize) << 8 | (data[common] as usize) << 16) & 0x3f_ffff,
                surfaces: (0x7_fdba, maps - 16),
                surfaces_deluxe: 0,
                patterns: if us { 0x4_f23d } else { 0x4_f159 },
            }
        };
        let mut rom = Rom { kind, original, data, tables, extras: vec![], moved: vec![], landscapes: vec![] };
        rom.landscapes = background::read_customs(&rom)?;
        if let Some(block) = added {
            (rom.extras, rom.moved) = extra::take(&mut rom, block)?;
        }
        // Reject a ROM whose tables are not where we expect them, instead of damaging it.
        for id in 0..rom.tables.tracks {
            rom.track(id).map_err(|e| format!("Track {id:#04x} cannot be read ({e}). Unknown version of the game?"))?;
        }
        Ok(rom)
    }

    pub fn word(&self, a: usize) -> u16 {
        u16::from_le_bytes([self.data[a], self.data[a + 1]])
    }
    pub fn pointer(&self, a: usize) -> usize {
        (self.word(a) as usize | (self.data[a + 2] as usize) << 16) & 0x3f_ffff
    }

    fn read_map(&self, id: usize) -> Result<Vec<u8>, String> {
        let once = decompress(&self.data, self.pointer(self.tables.maps + 3 * id))?.0;
        let map = decompress(&once, 0)?.0;
        if map.len() != SIZE * SIZE {
            return Err(format!("map of {} bytes", map.len()));
        }
        Ok(map)
    }

    pub fn is_battle(&self, id: usize) -> bool {
        (20..24).contains(&id) || self.kind.is_deluxe() && ((24..30).contains(&id) || (80..90).contains(&id))
    }

    fn overlay_offset(&self, id: usize) -> usize {
        match (self.kind.is_deluxe(), id) {
            (false, _) => 0x5_d000 + 128 * id,
            (true, 0..0x18) => 0x8_e800 + 128 * id,
            (true, _) => 0xb_0000 + 128 * (id - 0x18),
        }
    }

    pub fn track(&self, id: usize) -> Result<Level, String> {
        if id >= self.tables.tracks {
            return self.extras.get(id - self.tables.tracks).map(|e| e.level.clone()).ok_or_else(|| "no such track".into());
        }
        let at = self.overlay_offset(id);
        let theme = self.data[self.tables.track_themes + id];
        Ok(Level {
            theme,
            background: background::read(self, id).unwrap_or(theme),
            map: self.read_map(id)?,
            items: Item::parse(&self.data[at..at + 128]),
            route: route::read(self, id)?,
        })
    }

    pub fn arena(&self) -> Result<Option<Arena>, String> {
        if self.kind.is_deluxe() { arena::read(self) } else { Ok(None) }
    }

    /// Size and tiles (0xff: transparent) of an item pattern.
    pub fn pattern(&self, code: u8) -> (usize, usize, &[u8]) {
        let t = self.tables.patterns;
        let size = t + 0x147 + 2 * (code >> 6) as usize;
        let (w, h) = (self.data[size] as usize, self.data[size + 1] as usize);
        let at = 0x4_0000 + self.word(t + 2 * (code & 63) as usize) as usize;
        (w, h, &self.data[at..at + w * h])
    }

    /// Build a new ROM; the added tracks and landscapes are kept.
    pub fn export(&self, tracks: &[(usize, &Level)], arena: Option<&Arena>, skies: &[(u8, &Sky)]) -> Result<Vec<u8>, String> {
        let mut extras = self.extras.clone();
        for (id, level) in tracks {
            if let Some(e) = id.checked_sub(self.tables.tracks).and_then(|k| extras.get_mut(k)) {
                e.level = (*level).clone();
            }
        }
        let own: Vec<_> = tracks.iter().filter(|t| t.0 < self.tables.tracks).copied().collect();
        self.build(Contents { tracks: &own, arena, skies, extras: &extras, moved: &self.moved, landscapes: &self.landscapes })
    }

    pub fn build(&self, Contents { tracks, arena, skies, extras, moved, landscapes }: Contents) -> Result<Vec<u8>, String> {
        let mut out = self.clone();
        out.landscapes = landscapes.to_vec();
        if self.kind.is_deluxe() {
            arena::write(&mut out, arena)?;
        } else if arena.is_some() {
            return Err("The additional arena needs Super Mario Kart Deluxe.".into());
        }
        for &(id, level) in tracks {
            out.write_track(id, level).map_err(|e| format!("Track {id:#04x}: {e}"))?;
        }
        let routes: Vec<(usize, &Route)> = tracks.iter().map(|t| (t.0, &t.1.route)).collect();
        route::write_block(&mut out, &routes).map_err(|e| format!("Path of the computer karts: {e}"))?;
        for &(theme, sky) in skies {
            if !sky.same_layout(&Sky::load(self, theme)?) {
                let t = &self.tables;
                out.replace(t.background_layout, theme as usize / 2, &sky.pack_layout())?;
            }
        }
        let mut shown = Vec::new();
        for id in 0..self.tables.tracks {
            let theme = self.data[self.tables.track_themes + id];
            let sky = match tracks.iter().find(|t| t.0 == id) {
                Some(t) => t.1.background,
                None => background::read(self, id).unwrap_or(theme),
            };
            shown.push((id, theme, sky));
        }
        shown.extend(arena.map(|a| (background::ARENA, a.level.theme, a.level.background)));
        shown.extend(extras.iter().enumerate().map(|(i, e)| (background::EXTRAS + i, e.level.theme, e.level.background)));
        shown.retain(|s| s.1 != s.2);
        let bases: Vec<u8> = extras.iter().map(|e| e.base as u8).collect();
        background::write(&mut out, &shown, &bases).map_err(|e| format!("Background: {e}"))?;
        // Last: its hooks call those of the rest.
        extra::write(&mut out, extras, moved)?;
        out.finish();
        Ok(out.data)
    }

    pub(crate) fn pack(map: &[u8]) -> Result<Vec<u8>, String> {
        let once = compress(map);
        if once.len() > MAX_PACKED {
            return Err(format!("the map is too complex: {} bytes once compressed, the game accepts {MAX_PACKED}", once.len()));
        }
        Ok(compress(&once))
    }

    fn write_track(&mut self, id: usize, level: &Level) -> Result<(), String> {
        let before = self.track(id)?;
        if level.items != before.items {
            if level.items.len() > MAX_ITEMS {
                return Err(format!("{} items, the maximum is {MAX_ITEMS}", level.items.len()));
            }
            let at = self.overlay_offset(id);
            self.data[at..at + 128].fill(0xff);
            for (i, item) in level.items.iter().enumerate() {
                self.data[at + 3 * i..at + 3 * i + 3].copy_from_slice(&item.bytes());
            }
        }
        if level.map != before.map {
            let packed = Self::pack(&level.map)?;
            self.replace(self.tables.maps, id, &packed)?;
        }
        route::write_starts(self, id, &level.route)
    }

    /// Put compressed data in place of block `n` of a table of pointers.
    fn replace(&mut self, table: usize, n: usize, packed: &[u8]) -> Result<(), String> {
        let entry = table + 3 * n;
        let old = self.pointer(entry);
        let room = decompress(&self.data, old)?.1 - old;
        let shared = self.overlaps(entry, old, old + room);
        let at = if packed.len() <= room && !shared {
            old
        } else {
            if !shared && self.owns_free_area() && old >= self.free_area() {
                self.data[old..old + room].fill(0); // our own block, from a previous export
            }
            self.allocate(packed.len())?
        };
        self.data[at..at + packed.len()].copy_from_slice(packed);
        if at != old {
            // Same bank mapping as the original pointers
            let p = 0xc0_0000 | at;
            self.data[entry..entry + 3].copy_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]);
        }
        Ok(())
    }

    /// Whether another block uses these bytes: some blocks of the game share their end.
    fn overlaps(&self, entry: usize, start: usize, end: usize) -> bool {
        let t = &self.tables;
        let themed = [t.road, t.palettes, t.background, t.background_layout].map(|a| (a, t.themes));
        let all = themed.into_iter().chain([(t.maps, t.tracks)]);
        all.flat_map(|(a, n)| (0..n).map(move |i| a + 3 * i)).filter(|&e| e != entry).any(|e| {
            let at = self.pointer(e);
            at < end && (at >= start || decompress(&self.data, at).is_ok_and(|d| d.1 > start))
        })
    }

    fn free_area(&self) -> usize {
        if self.kind.is_deluxe() { DELUXE_FREE } else { 0x8_0000 }
    }

    /// Whether the free area only holds blocks written by this program.
    fn owns_free_area(&self) -> bool {
        let start = self.free_area();
        self.kind.is_deluxe() || self.data.get(start..start + MAGIC.len()) == Some(MAGIC)
    }

    /// Unused space at the end of the ROM; the original game (512 KiB) is enlarged if needed.
    pub(crate) fn allocate(&mut self, len: usize) -> Result<usize, String> {
        let start = self.free_area();
        if self.data.len() <= start {
            self.data.resize(2 * start, 0);
            self.data[start..start + MAGIC.len()].copy_from_slice(MAGIC);
        }
        loop {
            // Something else may live in an enlarged ROM: then only its empty end is used.
            let from = if self.owns_free_area() {
                start
            } else {
                let fill = *self.data.last().unwrap();
                let empty = if fill == 0 || fill == 0xff { fill } else { !fill };
                self.data.iter().rposition(|&b| b != empty).map_or(start, |p| (p + 17).next_multiple_of(16).max(start))
            };
            let mut at = from;
            // One more byte on each side, so that a block never touches the previous one.
            while at + len < self.data.len() {
                let fill = self.data[at];
                let used = if fill != 0 && (fill != 0xff || self.owns_free_area()) {
                    Some(at)
                } else {
                    (at..at + len + 1).rev().find(|&i| self.data[i] != fill)
                };
                if let Some(p) = used {
                    at = (p + 2).next_multiple_of(16);
                } else if at >> 16 != (at + len - 1) >> 16 {
                    at = (at | 0xffff) + 1; // a block cannot cross a bank
                } else {
                    return Ok(at);
                }
            }
            if self.data.len() >= MAX_LEN {
                return Err("no space left in the ROM".into());
            }
            let size = (self.data.len() + 1).next_power_of_two();
            self.data.resize(size, 0);
        }
    }

    /// Size and checksum of the SNES header.
    fn finish(&mut self) {
        let len = self.data.len();
        self.data[0xffd7] = (len.next_power_of_two().trailing_zeros() - 10) as u8;
        self.data[0xffdc..0xffe0].copy_from_slice(&[0xff, 0xff, 0, 0]);
        let sum = |d: &[u8]| d.iter().fold(0u32, |s, &b| s.wrapping_add(b as u32));
        let main = if len.is_power_of_two() { len } else { len.next_power_of_two() / 2 };
        let rest = len - main;
        let mut total = sum(&self.data[..main]);
        if rest > 0 {
            total = total.wrapping_add(sum(&self.data[main..]).wrapping_mul((main / rest) as u32));
        }
        let c = total as u16;
        self.data[0xffdc..0xffde].copy_from_slice(&(!c).to_le_bytes());
        self.data[0xffde..0xffe0].copy_from_slice(&c.to_le_bytes());
    }
}

/// IPS patch turning `old` into `new`.
pub fn ips(old: &[u8], new: &[u8]) -> Vec<u8> {
    let mut out = b"PATCH".to_vec();
    let differs = |i: usize| i >= old.len() || old[i] != new[i];
    let mut i = 0;
    while i < new.len() {
        // The last byte is always written when the file grows, so that it gets its full size.
        if !differs(i) || (i >= old.len() && new[i] == 0 && i + 1 < new.len()) {
            i += 1;
            continue;
        }
        // An offset spelling "EOF" would end the patch.
        let start = if i == 0x45_4f46 { i - 1 } else { i };
        let (mut end, mut last) = (i + 1, i + 1);
        while end < new.len() && end - start < 0xffff && end - last < 8 {
            end += 1;
            if differs(end - 1) {
                last = end;
            }
        }
        out.extend_from_slice(&[(start >> 16) as u8, (start >> 8) as u8, start as u8]);
        out.extend_from_slice(&((last - start) as u16).to_be_bytes());
        out.extend_from_slice(&new[start..last]);
        i = last;
    }
    out.extend_from_slice(b"EOF");
    out
}
