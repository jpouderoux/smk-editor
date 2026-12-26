//! Ready-made elements: puddles, bumps, bushes, walls, oil... taken from the tracks of the game.
//!
//! On each kind of plain ground (grass, sand, road), the groups of other tiles that the original
//! tracks lay on it are the elements. What they do to a kart comes from their tiles.
use crate::level::SIZE;
use crate::rom::Rom;
use crate::theme::{self, Theme};
use std::collections::HashMap;

/// What happens to a kart that drives there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Effect {
    Skid,
    Boost,
    Jump,
    Bump,
    Fall,
    Water,
    Slow,
    Wall,
    /// Item panels and coins
    Prize,
    /// Nothing: only to look at
    Decoration,
}

impl Effect {
    pub const ALL: [(Effect, &'static str, &'static str); 10] = [
        (Effect::Skid, "Oil", "A kart at speed spins round."),
        (Effect::Boost, "Zippers", "A burst of speed."),
        (Effect::Jump, "Jumps", "The kart takes off."),
        (Effect::Bump, "Bumps", "The kart is shaken."),
        (Effect::Fall, "Holes and deep water", "The kart falls: Lakitu brings it back."),
        (Effect::Water, "Shallow water", "The kart goes slower."),
        (Effect::Slow, "Mud, sand, grass", "The kart goes slower."),
        (Effect::Wall, "Walls", "The kart bounces off."),
        (Effect::Prize, "Items and coins", "To pick up."),
        (Effect::Decoration, "Decoration", "To look at: nothing happens to the kart."),
    ];
    pub fn of(surface: u8) -> Effect {
        match surface {
            0x18 => Effect::Skid,
            0x16 => Effect::Boost,
            0x10 => Effect::Jump,
            0x12 | 0x1c | 0x1e => Effect::Bump,
            0x14 | 0x1a => Effect::Prize,
            0x5c => Effect::Water,
            // 0x52, the rough earth of Donut Plains, does not slow the karts down.
            0x54..=0x5e => Effect::Slow,
            s if theme::is_fall(s) => Effect::Fall,
            s if theme::is_wall(s) => Effect::Wall,
            _ => Effect::Decoration,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Element {
    pub effect: Effect,
    pub w: usize,
    pub h: usize,
    /// Tiles; `None`: the ground stays.
    pub cells: Vec<Option<u8>>,
    /// The ground it was drawn for; `None` for an item, which goes anywhere.
    pub ground: Option<u8>,
    /// Laid on the map as an item with this code, instead of being drawn in it
    pub item: Option<u8>,
    /// How many times the game uses it
    pub count: usize,
}

impl Element {
    /// The game leaves the items out in time trial. Their tiles exist in every theme: drawn in the map,
    /// they are always there. Panels and coins, which change when they are used, must stay items.
    pub fn can_be_drawn(&self) -> bool {
        self.item.is_some() && self.effect != Effect::Prize
    }
    pub fn drawn(&self) -> Element {
        Element { item: if self.can_be_drawn() { None } else { self.item }, ..self.clone() }
    }
    /// Where to put its upper left corner, for a click on this tile.
    pub fn corner(&self, x: i32, y: i32) -> (i32, i32) {
        (x - self.w as i32 / 2, y - self.h as i32 / 2)
    }
}

/// Elements of a theme.
#[derive(Clone, Default, Debug)]
pub struct Kit {
    /// Tiles that cover large areas alone
    pub plain: Vec<u8>,
    pub elements: Vec<Element>,
}

/// Largest element, in tiles
const LARGEST: i32 = 20;
/// Number of elements kept for each effect, the most used first
const KEPT: usize = 24;

/// Tiles joined to (x, y), even by a corner, that are not `ground`; `None` if they reach the edge or go too far.
pub(crate) fn group(map: &[u8], ground: u8, x: i32, y: i32, seen: &mut [bool]) -> Option<Vec<(i32, i32)>> {
    let n = SIZE as i32;
    let (mut todo, mut out, mut open) = (vec![(x, y)], vec![], false);
    while let Some((x, y)) = todo.pop() {
        if !(0..n).contains(&x) || !(0..n).contains(&y) {
            open = true;
            continue;
        }
        let i = (y * n + x) as usize;
        if map[i] == ground || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        out.push((x, y));
        todo.extend((0..9).map(|k| (x - 1 + k % 3, y - 1 + k / 3)));
    }
    let (x0, y0, x1, y1) = bounds(&out);
    (!open && !out.is_empty() && x1 - x0 < LARGEST && y1 - y0 < LARGEST).then_some(out)
}
pub(crate) fn bounds(cells: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    cells.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, c| (b.0.min(c.0), b.1.min(c.1), b.2.max(c.0), b.3.max(c.1)))
}

/// The element under a tile of the map: its ground, and its tiles.
pub fn under(map: &[u8], plain: &[u8], x: i32, y: i32) -> Option<(u8, Vec<(i32, i32)>)> {
    let groups = plain.iter().filter_map(|&g| Some((g, group(map, g, x, y, &mut vec![false; map.len()])?)));
    groups.min_by_key(|g| g.1.len())
}

/// Main effect of a block of tiles laid on a ground: what the ground does already does not count.
fn effect(th: &Theme, cells: &[Option<u8>], w: usize, ground: Option<u8>) -> Effect {
    let below = ground.map(|g| Effect::of(th.surface[g as usize]));
    let of = |t: &Option<u8>| t.map(|t| Effect::of(th.surface[t as usize]));
    let at = |x: usize, y: usize| cells.get(y * w + x).filter(|_| x < w).copied().flatten();
    let outer = |i: usize| {
        let (x, y) = (i % w + 1, i / w + 1);
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().any(|&(x, y)| x == 0 || y == 0 || at(x - 1, y - 1).is_none())
    };
    // A kart cannot get into what is closed by walls.
    let edge: Vec<_> = (0..cells.len()).filter(|&i| cells[i].is_some() && outer(i)).map(|i| of(&cells[i])).collect();
    let walls = edge.iter().filter(|&&e| e == Some(Effect::Wall)).count();
    if below != Some(Effect::Wall) && walls * 2 >= edge.len() {
        return Effect::Wall;
    }
    let total = cells.iter().flatten().count();
    let share = |e: Effect| cells.iter().filter(|c| of(c) == Some(e)).count();
    let enough = |e: Effect| share(e) * if e == Effect::Fall { 10 } else { 4 } >= total;
    let found: Vec<_> = Effect::ALL.map(|e| e.0).into_iter().filter(|&e| Some(e) != below && e != Effect::Decoration && enough(e)).collect();
    // The edge of a hole is often another ground.
    let strong = |e: &&Effect| !matches!(e, Effect::Slow | Effect::Water);
    found.iter().find(strong).or(found.first()).copied().unwrap_or(Effect::Decoration)
}

pub fn load(rom: &Rom, id: u8) -> Result<Kit, String> {
    let th = theme::load(rom, id, id)?;
    let mut maps = vec![];
    let mut items: HashMap<u8, usize> = HashMap::new();
    for n in 0..rom.tables.tracks {
        let level = rom.track(n)?;
        // The items are the same in every theme.
        level.items.iter().for_each(|i| *items.entry(i.code).or_default() += 1);
        // The mirror tracks of Deluxe turn round the places of the tiles, not the tiles: their shapes are broken.
        let mirror = matches!(n, 60..80 | 90..120);
        if level.theme == id && !mirror {
            maps.push(level.map);
        }
    }
    let mut areas = [0usize; 256];
    for map in &maps {
        for i in (1..SIZE - 1).flat_map(|y| (1..SIZE - 1).map(move |x| y * SIZE + x)) {
            let same = (0..9).all(|k| map[i + (k / 3) * SIZE + k % 3 - SIZE - 1] == map[i]);
            areas[map[i] as usize] += same as usize;
        }
    }
    let mut plain: Vec<u8> = (0..=255).filter(|&t| areas[t as usize] >= 60).collect();
    plain.sort_by_key(|&t| std::cmp::Reverse(areas[t as usize]));

    let mut elements: Vec<Element> = vec![];
    for (&code, &count) in &items {
        let (w, h, tiles) = rom.pattern(code);
        let cells: Vec<_> = tiles.iter().map(|&t| (t != 0xff).then_some(t)).collect();
        let effect = effect(&th, &cells, w, None);
        elements.push(Element { effect, w, h, cells, ground: None, item: Some(code), count });
    }
    let mut known: HashMap<(u8, usize, Vec<Option<u8>>), usize> = HashMap::new();
    for &g in &plain {
        for map in &maps {
            let mut seen = vec![false; map.len()];
            for i in 0..map.len() {
                if map[i] == g || seen[i] {
                    continue;
                }
                let Some(tiles) = group(map, g, (i % SIZE) as i32, (i / SIZE) as i32, &mut seen) else { continue };
                if tiles.len() < 2 {
                    continue;
                }
                let (x0, y0, x1, y1) = bounds(&tiles);
                let (w, h) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
                let mut cells = vec![None; w * h];
                for (x, y) in tiles {
                    cells[(y - y0) as usize * w + (x - x0) as usize] = Some(map[y as usize * SIZE + x as usize]);
                }
                *known.entry((g, w, cells)).or_default() += 1;
            }
        }
    }
    for ((g, w, cells), count) in known {
        let effect = effect(&th, &cells, w, Some(g));
        elements.push(Element { effect, w, h: cells.len() / w, cells, ground: Some(g), item: None, count });
    }
    // The order must not depend on the hash table.
    let key = |e: &Element| (e.effect, e.item.is_none(), std::cmp::Reverse(e.count), e.cells.len(), e.item, e.cells.clone());
    elements.sort_by_cached_key(key);
    let mut kept: HashMap<Effect, usize> = HashMap::new();
    elements.retain(|e| {
        let n = kept.entry(e.effect).or_default();
        *n += 1;
        *n <= KEPT || e.item.is_some()
    });
    Ok(Kit { plain, elements })
}
