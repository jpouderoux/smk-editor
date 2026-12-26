//! Track themes: tile pictures, colours and surface types.
use crate::codec::decompress;
use crate::rom::Rom;
use std::collections::HashSet;

pub struct Theme {
    /// 256 tiles of 64 pixels (RGB).
    pub tiles: Vec<[[u8; 3]; 64]>,
    pub surface: [u8; 256],
    /// Tiles that really exist in this theme.
    pub used: [bool; 256],
}

/// Theme number of Koopa Beach (value of the theme table: 2 per theme).
pub const BEACH: u8 = 0x0a;

pub fn name(id: u8) -> &'static str {
    match id {
        0x00 => "Ghost Valley",
        0x02 => "Mario Circuit",
        0x04 => "Donut Plains",
        0x06 => "Choco Island",
        0x08 => "Vanilla Lake",
        0x0a => "Koopa Beach",
        0x0c => "Bowser Castle",
        0x0e => "Rainbow Road",
        // Deluxe, as its menu of cups calls them
        0x10 => "Hazy Cavern",
        0x12 => "Daisy Garden",
        0x14 => "Desert Land",
        0x16 => "Wario Rally",
        0x18 => "Poison Swamp",
        0x1a => "Stormy Jungle",
        0x1c => "Fiery Volcano",
        0x1e => "Star Road",
        _ => "Special",
    }
}

pub fn surface_name(s: u8) -> &'static str {
    match s {
        0x10 => "jump bar",
        0x12 | 0x1c => "bump",
        0x14 => "item panel",
        0x16 => "zipper",
        0x18 => "oil",
        0x1a => "coin",
        0x1e => "wood plank",
        0x20 | 0x62 => "void",
        0x22 => "deep water",
        0x24 => "lava",
        0x26 | 0x28 | 0x2a => "out of bounds",
        0x40 | 0x42 | 0x44 | 0x46 | 0x4e | 0x50 => "road",
        0x48 => "wet sand",
        0x4a => "sand",
        0x4c => "rough road",
        0x52 | 0x54 | 0x56 | 0x58 | 0x5a | 0x5e => "off-road",
        0x5c => "shallow water",
        0x80 => "wall",
        0x82 => "wall (fragile)",
        0x84 => "wall (oil)",
        _ => "other",
    }
}

pub fn is_wall(s: u8) -> bool {
    s >= 0x80
}
/// The kart falls or drowns there: Lakitu brings it back.
pub fn is_fall(s: u8) -> bool {
    (0x20..=0x2a).contains(&s) || s == 0x62
}
pub fn is_road(s: u8) -> bool {
    (0x40..0x52).contains(&s)
}

/// SNES colour to RGB
pub fn rgb(c: u16) -> [u8; 3] {
    [0, 5, 10].map(|s| {
        let v = (c >> s & 31) as u8;
        v << 3 | v >> 2
    })
}

/// Numbers of the colours used by the ground and the items, transparent pixels excluded.
pub(crate) fn colours_used(rom: &Rom, id: u8) -> Result<HashSet<usize>, String> {
    let t = &rom.tables;
    let mut out = HashSet::new();
    for (at, count) in [(rom.pointer(t.road + 3 * (id as usize / 2)), 192), (t.common, 64)] {
        let gfx = decompress(&rom.data, at)?.0;
        for i in 0..count {
            let Some(tile) = gfx.get(256 + 32 * i..288 + 32 * i) else { break };
            let values = tile.iter().flat_map(|b| [b & 15, b >> 4]).filter(|&v| v != 0);
            out.extend(values.map(|v| (gfx[i] >> 4) as usize * 16 + v as usize));
        }
    }
    Ok(out)
}

/// `background`: landscape, whose sky shows through the transparent pixels.
pub fn load(rom: &Rom, id: u8, background: u8) -> Result<Theme, String> {
    let t = &rom.tables;
    let n = id as usize / 2;
    if n >= t.themes {
        return Err(format!("unknown theme {id:#x}"));
    }
    let block = |table: usize| decompress(&rom.data, rom.pointer(table + 3 * n)).map(|r| r.0);
    let mut pal = block(t.palettes)?;
    pal.resize(512, 0);
    let sky = crate::background::sky_colour(rom, background)?;
    let color = |i: usize| {
        if i == 0 { rgb(sky) } else { rgb(u16::from_le_bytes([pal[2 * i], pal[2 * i + 1]])) }
    };
    let mut tiles = vec![[color(0); 64]; 256];
    let mut used = [false; 256];
    let mut add = |gfx: &[u8], first: usize, count: usize| {
        for i in 0..count {
            let (Some(&p), Some(g)) = (gfx.get(i), gfx.get(256 + 32 * i..288 + 32 * i)) else { break };
            used[first + i] = true;
            for (k, pixel) in tiles[first + i].iter_mut().enumerate() {
                // 4 bits per pixel, the left one in the low half
                let v = (g[k / 2] >> (k % 2 * 4) & 15) as usize;
                *pixel = if v == 0 { color(0) } else { color((p >> 4) as usize * 16 + v) };
            }
        }
    };
    add(&block(t.road)?, 0, 192);
    add(&decompress(&rom.data, t.common)?.0, 192, 64);

    let (data, index) = t.surfaces;
    let data = if n < 8 { data } else { t.surfaces_deluxe };
    let list = decompress(&rom.data, data)?.0;
    let start = rom.word(index + 2 * n) as usize;
    let mut surface = [0x40; 256];
    for i in 0..192 {
        surface[i] = list.get(start + i).copied().unwrap_or(0x40);
    }
    for i in 0..64 {
        surface[192 + i] = list.get(i).copied().unwrap_or(0x40);
    }
    Ok(Theme { tiles, surface, used })
}
