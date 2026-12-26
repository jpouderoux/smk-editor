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
    pub fn load(rom: &Rom, theme: u8) -> Result<Sky, String> {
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
    /// Data for the ROM
    pub(crate) fn pack_layout(&self) -> Vec<u8> {
        crate::codec::compress(&self.layout)
    }
    pub(crate) fn same_layout(&self, other: &Sky) -> bool {
        self.layout == other.layout
    }
}

const MAGIC: &[u8; 8] = b"SMKBG1\0\0";
/// Entry of the additional arena, after those of the 122 tracks.
pub const ARENA: usize = 122;
const ENTRIES: usize = 123;
/// Magic number, length of the block, then one word per entry: address of its data in the bank.
const TABLE: usize = 10;
const CODE: usize = TABLE + 2 * ENTRIES;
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

/// Block written by a previous export. The first hook calls the start of its code.
fn installed(rom: &Rom) -> Option<usize> {
    let at = hooks(rom.kind).pictures;
    let block = rom.pointer(at + 1).checked_sub(CODE)?;
    (rom.data[at] == 0x22 && rom.data.get(block..block + 8)? == MAGIC).then_some(block)
}

/// Whether the ground takes some colours that this landscape needs. The ground wins.
pub fn clash(rom: &Rom, ground: u8, sky: u8) -> Result<bool, String> {
    let taken = crate::theme::colours_used(rom, ground)?;
    Ok(ground != sky && Sky::load(rom, sky)?.colours_used().iter().any(|&c| c != 0 && taken.contains(&c)))
}

/// Theme whose landscape is used by a track (or by [`ARENA`]), if it is not its own.
pub fn read(rom: &Rom, entry: usize) -> Option<u8> {
    let block = installed(rom)?;
    let at = rom.word(block + TABLE + 2 * entry);
    (at != NONE).then(|| (rom.word((block & 0x3f_0000) | at as usize) / 3 * 2) as u8)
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
    let mut skip = vec![];
    let mut done = None;
    if rom.kind.is_deluxe() {
        c.far(0xaf, crate::arena::FLAG);
        c.word(0xc9, crate::arena::FLAG_VALUE);
        skip.push(c.jump(0xd0));
        c.far(0xaf, TRACK);
        c.word(0x29, 0x00ff);
        c.word(0xc9, 0x0017);
        skip.push(c.jump(0xd0));
        c.word(0xa9, 2 * ARENA as u16);
        done = Some(c.jump(0x80));
    }
    skip.into_iter().for_each(|s| c.land(s));
    c.far(0xaf, TRACK);
    c.word(0x29, 0x00ff);
    c.op(0x0a, &[]);
    if let Some(d) = done {
        c.land(d);
    }
    c.op(0xaa, &[]);
    c.far(0xbf, base + TABLE as u32);
    c.word(0xc9, NONE);
    c.op(0x60, &[]);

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
    c.pointer(table(t.background));
    c.op(0x6b, &[]);

    let layout = here(&c);
    c.word(0x20, index);
    c.pointer(table(t.background_layout));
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

/// Write the landscapes (entry, theme of the ground, theme of the landscape); none: the game is as it was.
pub(crate) fn write(rom: &mut Rom, list: &[(usize, u8, u8)]) -> Result<(), String> {
    let old = originals(rom);
    if let Some(block) = installed(rom) {
        let len = rom.word(block + 8) as usize;
        rom.data[block..block + len].fill(0);
        for (at, bytes) in &old {
            rom.data[*at..at + bytes.len()].copy_from_slice(bytes);
        }
    }
    if list.is_empty() {
        return Ok(());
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
                data.extend((sky as u16 / 2 * 3).to_le_bytes());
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
    let len = start + data.len();
    let block = rom.allocate(len)?;
    let base = 0xc0_0000 | block as u32;
    let (code, entries) = assemble(rom, base);
    let mut out = MAGIC.to_vec();
    out.extend((len as u16).to_le_bytes());
    for t in table {
        out.extend(t.map_or(NONE, |at| (block + at) as u16).to_le_bytes());
    }
    out.extend(code);
    out.extend(data);
    rom.data[block..block + len].copy_from_slice(&out);
    for ((at, bytes), (target, tail)) in old.iter().zip(entries) {
        rom.data[*at..at + bytes.len()].fill(0xea);
        rom.data[*at] = 0x22;
        rom.data[at + 1..at + 4].copy_from_slice(&target.to_le_bytes()[..3]);
        rom.data[at + 4..at + 4 + tail.len()].copy_from_slice(&tail);
    }
    Ok(())
}
