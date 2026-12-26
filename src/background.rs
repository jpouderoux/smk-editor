//! The landscape on the horizon.
//!
//! The game ties it to the theme of the ground. Three hooks (pictures, layout, colours) let each
//! track use the landscape of another theme, and others stop the animations made for the usual one.
//! Their code and data are in one block of the free area.
use crate::codec::decompress;
use crate::rom::{Kind, Rom};
use std::collections::BTreeSet;

/// Size of a landscape in pixels. The far layer is half as wide, and repeated.
pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 24;
/// Tiles of a layer, from top to bottom.
pub const ROWS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Layer {
    Near,
    Far,
}

impl Layer {
    /// Width in tiles
    pub fn width(self) -> usize {
        if self == Layer::Near { 128 } else { 64 }
    }
    /// First colour of its 8 palettes of 4 colours
    pub fn base(self) -> usize {
        if self == Layer::Near { 64 } else { 96 }
    }
}

/// Tile number and look: bits 2-4 palette, bit 6 left-right flip, bit 7 upside down.
pub type Cell = [u8; 2];

/// Landscape of a theme.
#[derive(Clone, PartialEq, Debug)]
pub struct Sky {
    /// Tiles of 8 x 8 pixels, 16 bytes each.
    pub tiles: Vec<u8>,
    layout: Vec<u8>,
    /// Colours of the theme (SNES format).
    pub palette: Vec<u16>,
}

impl Sky {
    /// `theme`: a theme, or an added landscape (see [`custom`]).
    pub fn load(rom: &Rom, theme: u8) -> Result<Sky, String> {
        if let Some(k) = custom_index(theme) {
            return rom.landscapes.get(k).cloned().ok_or_else(|| format!("there is no added background {}", k + 1));
        }
        let mut layout = unpacked(rom, rom.tables.background_layout, theme)?;
        layout.resize(1536, 0);
        let mut sky = Sky { tiles: unpacked(rom, rom.tables.background, theme)?, layout, palette: colours(rom, theme)? };
        // The game keeps 48 tiles at most. The block of Koopa Beach runs into the next one: what follows its own tiles is noise.
        if sky.count() > 48 {
            let cells = [Layer::Near, Layer::Far].into_iter().flat_map(|l| (0..ROWS * l.width()).map(move |i| (l, i)));
            let last = cells.map(|(l, i)| sky.cell(l, i % l.width(), i / l.width())[0]).max().unwrap_or(0);
            sky.tiles.truncate(16 * (last as usize + 1));
        }
        Ok(sky)
    }
    pub fn count(&self) -> usize {
        (self.tiles.len() / 16).min(256)
    }
    /// The first of the 4 rows stored in the ROM is never seen.
    fn place(layer: Layer, x: usize, y: usize) -> usize {
        let start = if layer == Layer::Near { 0 } else { 1024 };
        start + (y + 1) * 64 + x / 32 * 256 + x % 32 * 2
    }
    pub fn cell(&self, layer: Layer, x: usize, y: usize) -> Cell {
        let at = Self::place(layer, x, y);
        [self.layout[at], self.layout[at + 1]]
    }
    pub fn set(&mut self, layer: Layer, x: usize, y: usize, cell: Cell) {
        let at = Self::place(layer, x, y);
        self.layout[at..at + 2].copy_from_slice(&cell);
    }
    /// Colour numbers of the 64 pixels of a cell, 0: transparent.
    pub fn pixels(&self, layer: Layer, [tile, look]: Cell) -> [usize; 64] {
        let mut out = [0; 64];
        let Some(g) = self.tiles.get(16 * tile as usize..16 * tile as usize + 16) else { return out };
        for (i, o) in out.iter_mut().enumerate() {
            let (x, y) = (i % 8, i / 8);
            let sx = if look & 0x40 != 0 { x } else { 7 - x };
            let sy = if look & 0x80 != 0 { 7 - y } else { y };
            let v = (g[2 * sy] >> sx & 1) | (g[2 * sy + 1] >> sx & 1) << 1;
            if v != 0 {
                *o = layer.base() + (look as usize >> 2 & 7) * 4 + v as usize;
            }
        }
        out
    }
    /// Colour number as RGB
    pub fn rgb(&self, colour: usize) -> [u8; 3] {
        crate::theme::rgb(self.palette[colour & 255])
    }
    /// Picture of some layers over the sky, back to front, WIDTH x HEIGHT.
    pub fn draw(&self, layers: &[Layer]) -> Vec<[u8; 3]> {
        self.draw_over(vec![self.rgb(0); WIDTH * HEIGHT], layers)
    }
    pub fn draw_over(&self, mut out: Vec<[u8; 3]>, layers: &[Layer]) -> Vec<[u8; 3]> {
        for &layer in layers {
            for (y, x) in (0..ROWS).flat_map(|y| (0..WIDTH / 8).map(move |x| (y, x))) {
                let cell = self.pixels(layer, self.cell(layer, x % layer.width(), y));
                for (i, c) in cell.into_iter().enumerate().filter(|c| c.1 != 0) {
                    out[(y * 8 + i / 8) * WIDTH + x * 8 + i % 8] = self.rgb(c);
                }
            }
        }
        out
    }
    fn colours_used(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::from([0]);
        for layer in [Layer::Far, Layer::Near] {
            for (y, x) in (0..ROWS).flat_map(|y| (0..layer.width()).map(move |x| (y, x))) {
                out.extend(self.pixels(layer, self.cell(layer, x, y)));
            }
        }
        out
    }
    /// Colour number (0: transparent) of a pixel of a tile
    pub fn pixel(&self, tile: usize, x: usize, y: usize) -> u8 {
        let g = &self.tiles[16 * tile + 2 * y..16 * tile + 2 * y + 2];
        (g[0] >> (7 - x) & 1) | (g[1] >> (7 - x) & 1) << 1
    }
    pub fn set_pixel(&mut self, tile: usize, x: usize, y: usize, v: u8) {
        for k in 0..2 {
            let b = &mut self.tiles[16 * tile + 2 * y + k];
            *b = *b & !(0x80 >> x) | (v >> k & 1) << (7 - x);
        }
    }
    /// How many cells show each tile
    pub fn uses(&self) -> [usize; 256] {
        let mut out = [0; 256];
        for layer in [Layer::Near, Layer::Far] {
            for i in 0..ROWS * layer.width() {
                out[self.cell(layer, i % layer.width(), i / layer.width())[0] as usize] += 1;
            }
        }
        out
    }

    /// Replace a layer by a picture (RGBA, 8 * `layer.width()` x HEIGHT pixels), with 8 groups of 3 colours and the
    /// tiles that the other layer leaves: what is alike is merged.
    pub fn import(&self, layer: Layer, picture: &[[u8; 4]]) -> Result<Sky, String> {
        let wide = 8 * layer.width();
        if picture.len() != wide * HEIGHT {
            return Err(format!("the picture must be {wide} x {HEIGHT} pixels"));
        }
        let mut out = self.clone().own()?;
        // The colours of the console: 5 bits per channel
        let colour = |p: &[u8; 4]| (p[3] >= 128).then(|| crate::theme::rgb(snes([p[0], p[1], p[2]])).map(|v| v as i32));
        let cells: Vec<Vec<Option<[i32; 3]>>> = (0..ROWS * layer.width())
            .map(|i| (0..64).map(|k| colour(&picture[(i / layer.width() * 8 + k / 8) * wide + i % layer.width() * 8 + k % 8])).collect())
            .collect();
        let far = |a: [i32; 3], b: [i32; 3]| (0..3).map(|k| (a[k] - b[k]).pow(2) * [3, 5, 2][k]).sum::<i32>();
        let nearest = |c: [i32; 3], p: &[[i32; 3]]| (0..p.len()).map(|k| (far(c, p[k]), k)).min().unwrap_or((i32::MAX / 256, 0));
        let error = |cell: &[Option<[i32; 3]>], p: &[[i32; 3]]| cell.iter().flatten().map(|&c| nearest(c, p).0 as i64).sum::<i64>();
        // Three colours that suit some pixels
        let three = |pixels: &[[i32; 3]]| -> Vec<[i32; 3]> {
            let mut p: Vec<[i32; 3]> = pixels.iter().take(1).copied().collect();
            while p.len() < 3 && !p.is_empty() {
                p.push(*pixels.iter().max_by_key(|&&c| nearest(c, &p).0).unwrap());
            }
            for _ in 0..8 {
                let mut sum = vec![[0i64; 4]; p.len()];
                for &c in pixels {
                    let s = &mut sum[nearest(c, &p).1];
                    (0..3).for_each(|k| s[k] += c[k] as i64);
                    s[3] += 1;
                }
                for (c, s) in p.iter_mut().zip(&sum).filter(|c| c.1[3] > 0) {
                    *c = std::array::from_fn(|k| (s[k] / s[3]) as i32);
                }
            }
            p
        };
        // Eight groups of colours: each cell uses the best one, then each group is adjusted to its cells.
        let solid: Vec<usize> = (0..cells.len()).filter(|&i| cells[i].iter().any(Option::is_some)).collect();
        let pixels = |list: &[usize]| list.iter().flat_map(|&i| cells[i].iter().flatten().copied()).collect::<Vec<_>>();
        let mut groups: Vec<Vec<[i32; 3]>> = vec![];
        while groups.len() < 8 {
            let worst = solid.iter().copied().max_by_key(|&i| groups.iter().map(|g| error(&cells[i], g)).min().unwrap_or(i64::MAX));
            groups.push(worst.map_or(vec![[0; 3]; 3], |i| three(&pixels(&[i]))));
        }
        let best = |i: usize, groups: &[Vec<[i32; 3]>]| (0..8).min_by_key(|&g| error(&cells[i], &groups[g])).unwrap();
        for _ in 0..6 {
            let owner: Vec<(usize, usize)> = solid.iter().map(|&i| (best(i, &groups), i)).collect();
            for (g, colours) in groups.iter_mut().enumerate() {
                let own: Vec<usize> = owner.iter().filter(|o| o.0 == g).map(|o| o.1).collect();
                if !own.is_empty() {
                    *colours = three(&pixels(&own));
                }
            }
        }
        // From dark to light, so that alike tiles have alike numbers
        groups.iter_mut().for_each(|g| g.sort_by_key(|c| c[0] * 3 + c[1] * 5 + c[2] * 2));
        type Tile = [u8; 64];
        let drawn: Vec<(usize, Tile)> = cells.iter().enumerate().map(|(i, cell)| {
            let g = best(i, &groups);
            (g, std::array::from_fn(|k| cell[k].map_or(0, |c| nearest(c, &groups[g]).1 as u8 + 1)))
        }).collect();

        // The tiles: an empty one, those of the other layer, then these ones
        let other = if layer == Layer::Near { Layer::Far } else { Layer::Near };
        let read = |n: usize| -> Tile { std::array::from_fn(|k| if n < self.count() { self.pixel(n, k % 8, k / 8) } else { 0 }) };
        let mut tiles: Vec<Tile> = vec![[0; 64]];
        let number = |t: Tile, tiles: &mut Vec<Tile>| tiles.iter().position(|o| *o == t).unwrap_or_else(|| { tiles.push(t); tiles.len() - 1 });
        let kept: Vec<(usize, usize, u8, usize)> = (0..ROWS * other.width()).map(|i| {
            let (x, y) = (i % other.width(), i / other.width());
            let [t, look] = self.cell(other, x, y);
            (x, y, look, number(read(t as usize), &mut tiles))
        }).collect();
        if tiles.len() >= TILES_MAX {
            return Err("the other layer already uses all the tiles: simplify it first".into());
        }
        let turned = |t: &Tile, flip: u8| -> Tile { std::array::from_fn(|k| t[k ^ if flip & 0x40 != 0 { 7 } else { 0 } ^ if flip & 0x80 != 0 { 56 } else { 0 }]) };
        const FLIPS: [u8; 4] = [0, 0x40, 0x80, 0xc0];
        let gap = |a: &Tile, b: &Tile| (0..64).map(|k| match (a[k], b[k]) { (0, 0) => 0, (0, _) | (_, 0) => 6, (x, y) => (x as i64 - y as i64).pow(2) }).sum::<i64>();
        let fixed = tiles.len();
        let mut count = vec![usize::MAX; fixed];
        let mut place: Vec<(usize, u8)> = vec![];
        for (_, t) in &drawn {
            let found = FLIPS.iter().find_map(|&f| tiles.iter().position(|o| *o == turned(t, f)).map(|n| (n, f)));
            let (n, f) = found.unwrap_or_else(|| { tiles.push(*t); count.push(0); (tiles.len() - 1, 0) });
            count[n] = count[n].saturating_add(1);
            place.push((n, f));
        }
        // Too many: the least useful ones become their nearest neighbour.
        let mut alive: Vec<bool> = vec![true; tiles.len()];
        let mut close: Vec<(i64, usize, u8)> = vec![(0, usize::MAX, 0); tiles.len()];
        while alive.iter().filter(|a| **a).count() > TILES_MAX {
            for i in (fixed..tiles.len()).filter(|&i| alive[i]) {
                if close[i].1 == usize::MAX || !alive[close[i].1] {
                    let all = (0..tiles.len()).filter(|&j| j != i && alive[j]).flat_map(|j| FLIPS.map(|f| (j, f)));
                    close[i] = all.map(|(j, f)| (gap(&turned(&tiles[i], f), &tiles[j]), j, f)).min().unwrap();
                }
            }
            let i = (fixed..tiles.len()).filter(|&i| alive[i]).min_by_key(|&i| close[i].0 * count[i] as i64).unwrap();
            let (_, j, f) = close[i];
            alive[i] = false;
            count[j] = count[j].saturating_add(count[i]);
            place.iter_mut().filter(|p| p.0 == i).for_each(|p| *p = (j, p.1 ^ f));
        }
        let mut index = vec![0; tiles.len()];
        let mut data = vec![0; 16 * TILES_MAX];
        std::mem::swap(&mut out.tiles, &mut data);
        for (n, i) in (0..tiles.len()).filter(|&i| alive[i]).enumerate() {
            index[i] = n;
            (0..64).for_each(|k| out.set_pixel(n, k % 8, k / 8, tiles[i][k]));
        }
        // The row that is never seen
        (0..1536).step_by(2).filter(|a| a / 64 % 4 == 0).for_each(|a| out.layout[a] = 0);
        let bits = self.cell(layer, 0, 0)[1] & 0x23;
        for (x, y, look, n) in kept {
            out.set(other, x, y, [index[n] as u8, look]);
        }
        for (i, ((n, flip), (g, _))) in place.into_iter().zip(&drawn).enumerate() {
            out.set(layer, i % layer.width(), i / layer.width(), [index[n] as u8, bits | (*g as u8) << 2 | flip]);
        }
        for (g, colours) in groups.iter().enumerate() {
            for (k, c) in colours.iter().enumerate() {
                out.palette[layer.base() + 4 * g + k + 1] = snes(c.map(|v| v as u8));
            }
        }
        Ok(out)
    }

    /// Ready to be an added landscape: only its own colours, and room for all the tiles
    pub fn own(mut self) -> Result<Sky, String> {
        if self.count() > TILES_MAX {
            return Err(format!("this background has more than {TILES_MAX} tiles"));
        }
        self.tiles.resize(16 * TILES_MAX, 0);
        self.palette.resize(256, 0);
        (1..256).filter(|c| !(64..128).contains(c)).for_each(|c| self.palette[c] = 0);
        Ok(self)
    }
    /// The same in another light: colour of the sky, share of red, green and blue kept by the rest
    pub fn lit(&self, sky: [u8; 3], light: [f32; 3]) -> Result<Sky, String> {
        let mut out = self.clone().own()?;
        for c in 64..128 {
            let rgb = out.rgb(c);
            out.palette[c] = snes(std::array::from_fn(|k| (rgb[k] as f32 * light[k]).round() as u8));
        }
        out.palette[0] = snes(sky);
        Ok(out)
    }
    /// Data for the ROM
    pub(crate) fn pack_layout(&self) -> Vec<u8> {
        crate::codec::compress(&self.layout)
    }
    pub(crate) fn same_layout(&self, other: &Sky) -> bool {
        self.layout == other.layout
    }
}

/// RGB to SNES colour
pub fn snes(rgb: [u8; 3]) -> u16 {
    rgb.iter().enumerate().fold(0, |c, (k, v)| c | ((*v as u16 + 4) / 8).min(31) << (5 * k))
}

/// Landscapes added to those of the game: their numbers follow those of the themes.
pub const CUSTOM_MAX: usize = 16;
/// Tiles that the game can load for a landscape
pub const TILES_MAX: usize = 48;
const FIRST_CUSTOM: u8 = 0x80;

/// Number of an added landscape, used like that of a theme
pub fn custom(index: usize) -> u8 {
    FIRST_CUSTOM + 2 * index as u8
}
pub fn custom_index(number: u8) -> Option<usize> {
    (number >= FIRST_CUSTOM).then(|| (number - FIRST_CUSTOM) as usize / 2)
}

/// First version, without added landscapes nor tracks
const MAGIC_1: &[u8; 8] = b"SMKBG1\0\0";
const CODE_1: usize = TABLE + 2 * (ARENA + 1);
/// Second version, with 25 added tracks: what follows their two tables was nearer
const MAGIC_2: &[u8; 8] = b"SMKBG2\0\0";
const CLOSER: usize = 3 * (EXTRAS_MAX - 25);
const MAGIC: &[u8; 8] = b"SMKBG3\0\0";
/// Entry of the additional arena, after those of the 122 tracks.
pub const ARENA: usize = 122;
/// The added tracks come next.
pub(crate) const EXTRAS: usize = ARENA + 1;
/// 25 race tracks, 20 arenas
const EXTRAS_MAX: usize = 45;
const ENTRIES: usize = EXTRAS + EXTRAS_MAX;
/// Magic number, length of the block, then one word per entry: address of its data in the bank.
const TABLE: usize = 10;
/// Track of the game used as a base by each added track
const BASES: usize = TABLE + 2 * ENTRIES;
/// Addresses of the pictures, then of the layouts: 17 themes at most, then the added landscapes
const THEMES: usize = 17;
const PICTURES: usize = BASES + EXTRAS_MAX;
const LAYOUTS: usize = PICTURES + 3 * (THEMES + CUSTOM_MAX);
/// Added landscapes: how many, place of their colours in the block (number 0, then the 64 of the two layers)
const CUSTOMS: usize = LAYOUTS + 3 * (THEMES + CUSTOM_MAX);
const CODE: usize = CUSTOMS + 3;
const COLOURS: usize = 65;
/// The track keeps the landscape of its theme.
const NONE: u16 = 0xffff;

struct Hooks {
    pictures: usize,
    layout: usize,
    colours: usize,
    /// Routine of bank $81: X = 3 * theme number.
    index: u16,
    /// Decompression to bank $7E.
    unpack: u32,
}

fn hooks(kind: Kind) -> Hooks {
    let h = |pictures, layout, colours, index, unpack| Hooks { pictures, layout, colours, index, unpack };
    match kind {
        Kind::OriginalUs => h(0x1_e6f7, 0x1_e71a, 0x1_e72e, 0xe84c, 0x84_df38),
        Kind::OriginalEu => h(0x1_e6e6, 0x1_e709, 0x1_e71d, 0xe83b, 0x84_df38),
        Kind::DeluxeUs => h(0x1_e9eb, 0x1_ea0e, 0x1_ea22, 0xebda, 0x8b_d997),
        Kind::DeluxeEu => h(0x1_e9ed, 0x1_ea10, 0x1_ea24, 0xebdc, 0x8b_d997),
    }
}

/// CPU address of a table, as the game writes it.
fn long(kind: Kind, at: usize) -> u32 {
    at as u32 | if kind.is_deluxe() { 0xc0_0000 } else { 0x80_0000 }
}

/// Transfers of animated tiles, by theme of the ground (boos of Ghost Valley...): they would spoil the tiles
/// of another landscape. Place, variable that points to the transfer, bank of the pictures if the game loads it here.
fn animations(kind: Kind) -> &'static [(usize, u16, Option<u8>)] {
    if kind.is_deluxe() { &[(0xb_d482, 0x0dd2, Some(0x7f)), (0xb_d49d, 0x01e2, Some(0x7e))] } else { &[(0x3_f333, 0x0dd2, None)] }
}
/// Deluxe: choice of the animation of the colours, by theme.
const COLOUR_ANIMATION: usize = 0x4_d572;
/// Variable that stops it: the two versions do not test the same one.
fn colours_paused(kind: Kind) -> u16 {
    if kind == Kind::DeluxeUs { 0x017e } else { 0x0fbe }
}

/// (place, original bytes) of the hooks. The first three start with JSR index : LDA table,X.
fn originals(rom: &Rom) -> Vec<(usize, Vec<u8>)> {
    let h = hooks(rom.kind);
    let t = &rom.tables;
    let read = |table: usize, mask: bool| {
        let [a, b, c, _] = long(rom.kind, table).to_le_bytes();
        let [i, j] = h.index.to_le_bytes();
        let mut v = vec![0x20, i, j, 0xbf, a, b, c, 0xa8, 0xbf, a + 2, b, c];
        if mask {
            v.extend([0x29, 0xff, 0x00]);
        }
        v
    };
    let mut colours = read(t.palettes, true);
    let [a, b, c, _] = h.unpack.to_le_bytes();
    colours.extend([0xa2, 0x80, 0x3a, 0x22, a, b, c]);
    let mut out = vec![(h.pictures, read(t.background, true)), (h.layout, read(t.background_layout, false)), (h.colours, colours)];
    for &(at, variable, bank) in animations(rom.kind) {
        let [i, j] = variable.to_le_bytes();
        // LDX variable : BEQ end : SEP #$20, or LDA #bank
        out.push((at, match bank {
            None => vec![0xae, i, j, 0xf0, 0x27, 0xe2, 0x20],
            Some(b) => vec![0xae, i, j, 0xf0, 0x09, 0xa9, b, 0x00],
        }));
    }
    if rom.kind.is_deluxe() {
        // LDA variable : BNE end : LDX $0126
        let [i, j] = colours_paused(rom.kind).to_le_bytes();
        out.push((COLOUR_ANIMATION, vec![0xad, i, j, 0xd0, 0x06, 0xae, 0x26, 0x01]));
    }
    out
}

/// Block written by a previous export
struct Block {
    at: usize,
    /// Entries of its first table
    entries: usize,
    /// Its place for the parts that follow the tables of the added tracks; `None` in the first version
    rest: Option<usize>,
}

/// The first hook calls the start of the code of the block.
fn installed(rom: &Rom) -> Option<Block> {
    let hook = hooks(rom.kind).pictures;
    let versions = [(CODE, MAGIC, ENTRIES, Some(0)), (CODE - CLOSER, MAGIC_2, EXTRAS + 25, Some(CLOSER)), (CODE_1, MAGIC_1, EXTRAS, None)];
    versions.into_iter().find_map(|(code, magic, entries, closer)| {
        let at = rom.pointer(hook + 1).checked_sub(code)?;
        (rom.data[hook] == 0x22 && rom.data.get(at..at + 8)? == magic).then(|| Block { at, entries, rest: closer.and_then(|c| at.checked_sub(c)) })
    })
}

/// The added landscapes of the ROM
pub(crate) fn read_customs(rom: &Rom) -> Result<Vec<Sky>, String> {
    let Some((block, start)) = installed(rom).and_then(|b| Some((b.rest?, b.at))) else { return Ok(vec![]) };
    let colours = start + rom.word(block + CUSTOMS + 1) as usize;
    let unpack = |table: usize, k: usize| Ok::<_, String>(decompress(&rom.data, rom.pointer(block + table + 3 * (THEMES + k)))?.0);
    (0..(rom.data[block + CUSTOMS] as usize).min(CUSTOM_MAX))
        .map(|k| {
            let at = colours + 2 * COLOURS * k;
            if at + 2 * COLOURS > rom.data.len() {
                return Err("damaged background".into());
            }
            let mut palette = vec![0; 256];
            palette[0] = rom.word(at);
            (1..COLOURS).for_each(|i| palette[63 + i] = rom.word(at + 2 * i));
            let mut layout = unpack(LAYOUTS, k)?;
            layout.resize(1536, 0);
            let mut tiles = unpack(PICTURES, k)?;
            tiles.resize(16 * TILES_MAX, 0);
            Ok(Sky { tiles, layout, palette })
        })
        .collect()
}

/// Whether the ground takes some colours that this landscape needs. The ground wins.
pub fn clash(rom: &Rom, ground: u8, sky: u8) -> Result<bool, String> {
    let taken = crate::theme::colours_used(rom, ground)?;
    Ok(ground != sky && Sky::load(rom, sky)?.colours_used().iter().any(|&c| c != 0 && taken.contains(&c)))
}

/// Theme whose landscape is used by a track (or by [`ARENA`]), if it is not its own.
pub fn read(rom: &Rom, entry: usize) -> Option<u8> {
    let block = installed(rom).filter(|b| entry < b.entries)?.at;
    let at = rom.word(block + TABLE + 2 * entry);
    (at != NONE).then(|| {
        let n = rom.word((block & 0x3f_0000) | at as usize) as usize / 3;
        if n < THEMES { 2 * n as u8 } else { custom(n - THEMES) }
    })
}

/// Colour of the sky, seen through the transparent pixels of the ground
pub(crate) fn sky_colour(rom: &Rom, sky: u8) -> Result<u16, String> {
    match custom_index(sky) {
        Some(_) => Ok(Sky::load(rom, sky)?.palette[0]),
        None => Ok(colours(rom, sky.min(2 * rom.tables.themes as u8 - 2))?[0]),
    }
}

fn unpacked(rom: &Rom, table: usize, theme: u8) -> Result<Vec<u8>, String> {
    Ok(decompress(&rom.data, rom.pointer(table + 3 * (theme as usize / 2)))?.0)
}
fn colours(rom: &Rom, theme: u8) -> Result<Vec<u16>, String> {
    let mut p = unpacked(rom, rom.tables.palettes, theme)?;
    p.resize(512, 0);
    Ok(p.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
}

/// 65816 code, with short jumps patched afterwards.
#[derive(Default)]
struct Code(Vec<u8>);

impl Code {
    fn op(&mut self, code: u8, operand: &[u8]) {
        self.0.push(code);
        self.0.extend_from_slice(operand);
    }
    /// Long address operand
    fn far(&mut self, code: u8, a: u32) {
        self.op(code, &a.to_le_bytes()[..3]);
    }
    fn word(&mut self, code: u8, v: u16) {
        self.op(code, &v.to_le_bytes());
    }
    /// Short jump forwards, to be closed with `land`.
    fn jump(&mut self, code: u8) -> usize {
        self.op(code, &[0]);
        self.0.len()
    }
    fn land(&mut self, from: usize) {
        self.0[from - 1] = (self.0.len() - from) as u8;
    }
    /// LDA table,X : TAY : LDA table+2,X : AND #$00FF
    fn pointer(&mut self, table: u32) {
        self.far(0xbf, table);
        self.op(0xa8, &[]);
        self.far(0xbf, table + 2);
        self.word(0x29, 0x00ff);
    }
    /// X = 3 * theme of the ground
    fn ground(&mut self) {
        self.far(0xaf, 0x7e_0126);
        self.op(0x4a, &[]);
        self.op(0x18, &[]);
        self.far(0x6f, 0x7e_0126);
        self.op(0xaa, &[]);
    }
}

const TRACK: u32 = 0x7e_0124;

/// The code put at the (CPU) address `base` + CODE; for each hook, its entry point and what follows the call.
fn assemble(rom: &Rom, base: u32) -> (Vec<u8>, Vec<(u32, Vec<u8>)>) {
    let mut c = Code::default();
    let bank = base & 0xff_0000;
    let here = |c: &Code| base + (CODE + c.0.len()) as u32;
    let t = &rom.tables;
    let table = |at: usize| long(rom.kind, at);

    // The block is found again from the first hook: its code starts with a jump to the first routine.
    let first = c.0.len();
    c.word(0x4c, 0);

    // A = address of the data of the track; equal: none
    let find = here(&c) as u16;
    let mut source = String::from(
        " lda al EXTRA
 and i2 00ff
 beq r game
 dec a
 tax
 lda alX BASES
 eor al TRACK
 and i2 00ff
 bne r game
 txa
 clc
 adc i2 EXTRAS
 bra r found
game:
",
    );
    if rom.kind.is_deluxe() {
        source += "
 lda al FLAG
 cmp i2 VALUE
 bne r track
 lda al TRACK
 and i2 00ff
 cmp i2 0017
 bne r track
 lda i2 ARENA
 bra r found
track:
";
    }
    source += "
 lda al TRACK
 and i2 00ff
found:
 asl a
 tax
 lda alX TABLE
 cmp i2 ffff
 rts
";
    let names = [
        ("EXTRA", crate::extra::WORD), ("BASES", base + BASES as u32), ("TRACK", TRACK), ("EXTRAS", EXTRAS as u32), ("FLAG", crate::arena::FLAG),
        ("VALUE", crate::arena::FLAG_VALUE as u32), ("ARENA", ARENA as u32), ("TABLE", base + TABLE as u32),
    ];
    c.0.extend(crate::asm65::assemble(&source, here(&c), &names).bytes);

    // X = 3 * theme of the landscape
    let index = here(&c) as u16;
    c.word(0x20, find);
    let none = c.jump(0xf0);
    c.op(0xaa, &[]);
    c.far(0xbf, bank);
    c.op(0xaa, &[]);
    c.op(0x60, &[]);
    c.land(none);
    c.ground();
    c.op(0x60, &[]);

    let pictures = here(&c) as u16;
    c.0[first + 1..first + 3].copy_from_slice(&pictures.to_le_bytes());
    c.word(0x20, index);
    c.pointer(base + PICTURES as u32);
    c.op(0x6b, &[]);

    let layout = here(&c);
    c.word(0x20, index);
    c.pointer(base + LAYOUTS as u32);
    c.op(0x6b, &[]);

    let colours = here(&c);
    c.ground();
    c.pointer(table(t.palettes));
    c.word(0xa2, 0x3a80);
    c.far(0x22, hooks(rom.kind).unpack);
    c.word(0x20, find);
    let end = c.jump(0xf0);
    c.op(0xaa, &[]);
    c.op(0x8b, &[]); // data bank = $7E
    c.word(0xf4, 0x7e7e);
    c.op(0xab, &[]);
    c.op(0xab, &[]);
    let again = c.0.len();
    c.op(0xe8, &[]);
    c.op(0xe8, &[]);
    c.far(0xbf, bank); // place in the palette, or the end mark
    c.word(0xc9, NONE);
    let stop = c.jump(0xf0);
    c.op(0xa8, &[]);
    c.op(0xe8, &[]);
    c.op(0xe8, &[]);
    c.far(0xbf, bank); // colour
    c.word(0x99, 0x3a80);
    let back = again as i32 - (c.0.len() as i32 + 2);
    c.op(0x80, &[back as i8 as u8]);
    c.land(stop);
    c.op(0xab, &[]);
    c.land(end);
    c.op(0x6b, &[]);
    let mut entries = vec![(base + CODE as u32, vec![]), (layout, vec![]), (colours, vec![])];

    // Returns with Z set to leave out the transfer.
    for &(_, variable, source) in animations(rom.kind) {
        let entry = here(&c);
        c.word(0xae, variable);
        let nothing = c.jump(0xf0);
        c.op(0xb5, &[0x02]); // destination: the tiles of the landscape?
        c.word(0xc9, 0x7000);
        let below = c.jump(0x90);
        c.word(0xc9, 0x7400);
        let above = c.jump(0xb0);
        c.word(0x20, find);
        let own = c.jump(0xf0);
        c.word(0xa9, 0);
        c.op(0x6b, &[]);
        for j in [below, above, own] {
            c.land(j);
        }
        match source {
            None => {
                c.op(0xe2, &[0x20]);
                c.word(0xae, variable);
                entries.push((entry, vec![0xf0, 0x26]));
            }
            Some(b) => {
                c.word(0xae, variable);
                c.word(0xa9, b as u16);
                entries.push((entry, vec![0xf0, 0x08]));
            }
        }
        c.land(nothing);
        c.op(0x6b, &[]);
    }
    if rom.kind.is_deluxe() {
        // Returns with Z clear to leave out the animation. Below theme $10, it is the one of the ground.
        let entry = here(&c);
        c.word(0xad, colours_paused(rom.kind));
        let paused = c.jump(0xd0);
        c.word(0xae, 0x0126);
        c.word(0xe0, 0x0010);
        let ground = c.jump(0x90);
        c.word(0x20, find);
        let other = c.jump(0xd0);
        c.word(0xae, 0x0126);
        c.land(ground);
        c.word(0xa9, 0);
        c.land(paused);
        c.land(other);
        c.op(0x6b, &[]);
        entries.push((entry, vec![0xd0, 0x05]));
    }
    (c.0, entries)
}

/// Write the added landscapes (`rom.landscapes`) and those of the tracks (entry, theme of the ground, landscape);
/// none: the game is as it was. `bases`: for each added track, the track of the game that it uses.
pub(crate) fn write(rom: &mut Rom, list: &[(usize, u8, u8)], bases: &[u8]) -> Result<(), String> {
    let old = originals(rom);
    if let Some(Block { at: block, .. }) = installed(rom) {
        let len = rom.word(block + 8) as usize;
        rom.data[block..block + len].fill(0);
        for (at, bytes) in &old {
            rom.data[*at..at + bytes.len()].copy_from_slice(bytes);
        }
    }
    if list.is_empty() && rom.landscapes.is_empty() {
        return Ok(());
    }
    if rom.landscapes.len() > CUSTOM_MAX || bases.len() > EXTRAS_MAX {
        return Err(format!("{CUSTOM_MAX} added backgrounds and {EXTRAS_MAX} added tracks at most"));
    }
    if old.iter().any(|(at, bytes)| &rom.data[*at..at + bytes.len()] != bytes) {
        return Err("the background code of this ROM was changed by another tool".into());
    }
    // The length of the code does not depend on its place.
    let start = CODE + assemble(rom, 0xc0_0000).0.len();
    let mut data: Vec<u8> = Vec::new();
    let mut table = [None; ENTRIES];
    let mut known: Vec<((u8, u8), usize)> = Vec::new();
    for &(entry, ground, sky) in list {
        let at = match known.iter().find(|k| k.0 == (ground, sky)) {
            Some(k) => k.1,
            None => {
                let at = start + data.len();
                let look = Sky::load(rom, sky)?;
                let taken = crate::theme::colours_used(rom, ground)?;
                let number = custom_index(sky).map_or(sky as usize / 2, |k| THEMES + k);
                data.extend((3 * number as u16).to_le_bytes());
                for c in look.colours_used().into_iter().filter(|c| *c < 256 && !taken.contains(c)) {
                    data.extend((2 * c as u16).to_le_bytes());
                    data.extend(look.palette[c].to_le_bytes());
                }
                data.extend(NONE.to_le_bytes());
                known.push(((ground, sky), at));
                at
            }
        };
        table[entry] = Some(at);
    }
    let mut packed = vec![];
    for sky in &rom.landscapes {
        if sky.count() > TILES_MAX {
            return Err(format!("{} tiles, the maximum is {TILES_MAX}", sky.count()));
        }
        let mut tiles = sky.tiles.clone();
        tiles.resize(16 * TILES_MAX, 0);
        packed.push([tiles, sky.layout.clone()].map(|d| {
            let at = start + data.len();
            data.extend(crate::codec::compress(&d));
            at
        }));
    }
    let own_colours = start + data.len();
    for sky in &rom.landscapes {
        data.extend([0].into_iter().chain(64..128).flat_map(|c: usize| sky.palette[c].to_le_bytes()));
    }
    let len = start + data.len();
    if len > 0xffff {
        return Err("the added backgrounds are too large".into());
    }
    let block = rom.allocate(len)?;
    let base = 0xc0_0000 | block as u32;
    let (code, entries) = assemble(rom, base);
    let mut out = MAGIC.to_vec();
    out.extend((len as u16).to_le_bytes());
    for t in table {
        out.extend(t.map_or(NONE, |at| (block + at) as u16).to_le_bytes());
    }
    out.extend((0..EXTRAS_MAX).map(|i| bases.get(i).copied().unwrap_or(0xff)));
    for (i, table) in [rom.tables.background, rom.tables.background_layout].into_iter().enumerate() {
        out.extend((0..3 * THEMES).map(|b| if b < 3 * rom.tables.themes { rom.data[table + b] } else { 0 }));
        out.extend((0..CUSTOM_MAX).flat_map(|k| packed.get(k).map_or([0; 4], |p| (base + p[i] as u32).to_le_bytes()).into_iter().take(3)));
    }
    out.push(rom.landscapes.len() as u8);
    out.extend((own_colours as u16).to_le_bytes());
    out.extend(code);
    out.extend(data);
    debug_assert_eq!(out.len(), len);
    rom.data[block..block + len].copy_from_slice(&out);
    for ((at, bytes), (target, tail)) in old.iter().zip(entries) {
        rom.data[*at..at + bytes.len()].fill(0xea);
        rom.data[*at] = 0x22;
        rom.data[at + 1..at + 4].copy_from_slice(&target.to_le_bytes()[..3]);
        rom.data[at + 4..at + 4 + tail.len()].copy_from_slice(&tail);
    }
    Ok(())
}
