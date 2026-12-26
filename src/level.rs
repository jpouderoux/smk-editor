//! A track or an arena: tile map and items laid on it.
use crate::rom::{Kind, Rom};
use crate::route::Route;
use crate::theme::{self, Theme};

/// Maps are 128 x 128 tiles of 8 x 8 pixels.
pub const SIZE: usize = 128;
/// 128 bytes per track, 3 per item, and the end marker.
pub const MAX_ITEMS: usize = 41;

/// Item panel, coin, zipper... `code`: pattern (6 bits) and size (2 bits).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub code: u8,
    pub x: u8,
    pub y: u8,
}

impl Item {
    pub fn parse(data: &[u8]) -> Vec<Item> {
        data.chunks_exact(3)
            .take_while(|c| c[1..] != [0xff, 0xff])
            .map(|c| {
                let pos = u16::from_le_bytes([c[1], c[2]]) & 0x3fff;
                Item { code: c[0], x: (pos % 128) as u8, y: (pos / 128) as u8 }
            })
            .collect()
    }
    pub fn bytes(&self) -> [u8; 3] {
        let [a, b] = (self.y as u16 * 128 + self.x as u16).to_le_bytes();
        [self.code, a, b]
    }
    pub fn is_panel(&self) -> bool {
        self.code < 8
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Level {
    /// Tiles, colours, music.
    pub theme: u8,
    /// Theme that gives the landscape on the horizon.
    pub background: u8,
    pub map: Vec<u8>,
    pub items: Vec<Item>,
    /// Path of the computer karts, starts, finish line.
    pub route: Route,
}

impl Level {
    pub fn tile(&self, x: i32, y: i32) -> Option<u8> {
        let ok = |v: i32| (0..SIZE as i32).contains(&v);
        (ok(x) && ok(y)).then(|| self.map[y as usize * SIZE + x as usize])
    }

    /// The map with its items laid on it.
    pub fn with_items(&self, rom: &Rom) -> Vec<u8> {
        let mut map = self.map.clone();
        for item in &self.items {
            let (w, _, tiles) = rom.pattern(item.code);
            for (i, &t) in tiles.iter().enumerate() {
                let (x, y) = (item.x as usize + i % w, item.y as usize + i / w);
                if t != 0xff && x < SIZE && y < SIZE {
                    map[y * SIZE + x] = t;
                }
            }
        }
        map
    }

    /// RGB picture of the whole map, 1024 x 1024.
    pub fn draw(&self, rom: &Rom, theme: &Theme, items: bool) -> Vec<[u8; 3]> {
        let map = if items { self.with_items(rom) } else { self.map.clone() };
        let mut out = vec![[0; 3]; 1024 * 1024];
        for (n, &t) in map.iter().enumerate() {
            let at = n / SIZE * 8 * 1024 + n % SIZE * 8;
            for (y, row) in theme.tiles[t as usize].chunks_exact(8).enumerate() {
                out[at + y * 1024..at + y * 1024 + 8].copy_from_slice(row);
            }
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// The ROM must not be exported.
    Error,
    Warning,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: Severity,
    pub text: String,
    /// Tile to look at.
    pub at: Option<(i32, i32)>,
}

impl Issue {
    pub fn error(text: impl Into<String>, at: Option<(i32, i32)>) -> Issue {
        Issue { severity: Severity::Error, text: text.into(), at }
    }
    pub fn warning(text: impl Into<String>, at: Option<(i32, i32)>) -> Issue {
        Issue { severity: Severity::Warning, text: text.into(), at }
    }
}

pub fn check(level: &Level, rom: &Rom, th: &Theme) -> Vec<Issue> {
    let mut out = Vec::new();
    let pos = |i: usize| Some(((i % SIZE) as i32, (i / SIZE) as i32));
    let mut empty = level.map.iter().enumerate().filter(|(_, t)| !th.used[**t as usize]);
    if let Some((i, t)) = empty.next() {
        out.push(Issue::warning(format!("{} tile(s) do not exist in this theme (first: {t:02x})", empty.count() + 1), pos(i)));
    }
    if level.items.len() > MAX_ITEMS {
        out.push(Issue::error(format!("{} items: the maximum is {MAX_ITEMS}", level.items.len()), None));
    }
    for item in &level.items {
        let at = Some((item.x as i32, item.y as i32));
        let (w, h, _) = rom.pattern(item.code);
        if item.x as usize + w > SIZE || item.y as usize + h > SIZE {
            out.push(Issue::error("Item outside the map", at));
        } else if item.is_panel()
            && (0..w * h).any(|i| {
                let t = level.map[(item.y as usize + i / w) * SIZE + item.x as usize + i % w];
                let s = th.surface[t as usize];
                theme::is_wall(s) || theme::is_fall(s)
            })
        {
            out.push(Issue::warning("Item panel on a wall or over a fall", at));
        }
    }
    out
}

/// Groups of the track list: title, then (track number, name).
pub fn track_list(kind: Kind) -> Vec<(String, Vec<(usize, String)>)> {
    let v = |l: &[(usize, &str)]| l.iter().map(|(i, n)| (*i, n.to_string())).collect::<Vec<_>>();
    let cups = [
        ("Mushroom Cup", v(&[(7, "Mario Circuit 1"), (19, "Donut Plains 1"), (16, "Ghost Valley 1"), (17, "Bowser Castle 1"), (15, "Mario Circuit 2")])),
        ("Flower Cup", v(&[(18, "Choco Island 1"), (1, "Ghost Valley 2"), (2, "Donut Plains 2"), (3, "Bowser Castle 2"), (0, "Mario Circuit 3")])),
        ("Star Cup", v(&[(13, "Koopa Beach 1"), (10, "Choco Island 2"), (12, "Vanilla Lake 1"), (9, "Bowser Castle 3"), (14, "Mario Circuit 4")])),
        ("Special Cup", v(&[(11, "Donut Plains 3"), (6, "Koopa Beach 2"), (8, "Ghost Valley 3"), (4, "Vanilla Lake 2"), (5, "Rainbow Road")])),
    ];
    // The last cup of the first page of Deluxe, then its second page
    let more = [
        ("Deluxe Cup", ["Choco Island 3", "Donut Plains 4", "Ghost Valley 4", "Vanilla Lake 3", "Mario Circuit 5"]),
        ("Shell Cup", ["Wario Rally 1", "Hazy Cavern 1", "Fiery Volcano 1", "Desert Land 1", "Daisy Garden 1"]),
        ("Banana Cup", ["Hazy Cavern 2", "Desert Land 2", "Daisy Garden 2", "Poison Swamp 1", "Stormy Jungle 1"]),
        ("Feather Cup", ["Wario Rally 2", "Daisy Garden 3", "Stormy Jungle 2", "Fiery Volcano 2", "Desert Land 3"]),
        ("Lightning Cup", ["Fiery Volcano 3", "Poison Swamp 2", "Wario Rally 3", "Stormy Jungle 3", "Hazy Cavern 3"]),
        ("All-Stars Cup", ["Wario Rally 4", "Desert Land 4", "Hazy Cavern 4", "Poison Swamp 3", "Star Road"]),
    ];
    let mut cups: Vec<(&str, Vec<(usize, String)>)> = cups.into();
    if kind.is_deluxe() {
        cups.extend(more.iter().enumerate().map(|(c, (cup, l))| (*cup, l.iter().enumerate().map(|(i, n)| (30 + 5 * c + i, n.to_string())).collect())));
    }
    let mut out: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    if kind.is_deluxe() {
        let order = [22, 23, 20, 21, 24, 25, 26, 27, 28, 29];
        let name = |i: usize| if i == 9 { "Battle Map X".to_string() } else { format!("Battle Map {}", i + 1) };
        out.push(("Battle, page 1".into(), order.iter().enumerate().map(|(i, t)| (*t, name(i))).collect()));
        out.push(("Battle, page 2".into(), (0..10).map(|i| (80 + i, format!("Battle Map {}", i + 11))).collect()));
    } else {
        out.push(("Battle, page 1".into(), v(&[(22, "Battle Course 1"), (23, "Battle Course 2"), (20, "Battle Course 3"), (21, "Battle Course 4")])));
    }
    let mirror = |l: &[(usize, String)]| l.iter().map(|(i, n)| (i + 60, format!("{n} (mirror)"))).collect::<Vec<_>>();
    for (c, l) in &cups {
        out.push((c.to_string(), l.clone()));
    }
    if kind.is_deluxe() {
        for (c, l) in &cups {
            out.push((format!("{c} (mirror)"), mirror(l)));
        }
        out.push(("Special".into(), v(&[(120, "Special track 1"), (121, "Special track 2")])));
    }
    out
}
