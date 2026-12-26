//! An open track or arena, its edits and their history.
use crate::arena::Arena;
use crate::elements::{self, Element};
use crate::extra::{Extra, Info};
use crate::level::{Item, Level, SIZE};

const N: i32 = SIZE as i32;
const HISTORY: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Symmetry {
    #[default]
    None,
    LeftRight,
    TopBottom,
    Both,
    /// Half turn around the centre: the two players see the same thing.
    HalfTurn,
}

impl Symmetry {
    pub const ALL: [(Symmetry, &'static str); 5] = [
        (Symmetry::None, "None"),
        (Symmetry::LeftRight, "Left / right"),
        (Symmetry::TopBottom, "Top / bottom"),
        (Symmetry::Both, "Four quarters"),
        (Symmetry::HalfTurn, "Half turn"),
    ];

    /// Every position of a `w` x `h` block put at (x, y), the first being itself.
    pub fn images(self, x: i32, y: i32, w: i32, h: i32) -> Vec<(i32, i32)> {
        let (mx, my) = (N - x - w, N - y - h);
        let mut out = match self {
            Symmetry::None => vec![(x, y)],
            Symmetry::LeftRight => vec![(x, y), (mx, y)],
            Symmetry::TopBottom => vec![(x, y), (x, my)],
            Symmetry::Both => vec![(x, y), (mx, y), (x, my), (mx, my)],
            Symmetry::HalfTurn => vec![(x, y), (mx, my)],
        };
        let mut seen = Vec::new();
        out.retain(|p| !seen.contains(p) && { seen.push(*p); true });
        out
    }
}

/// Block of tiles used as a brush.
#[derive(Clone, PartialEq, Debug)]
pub struct Stamp {
    pub w: usize,
    pub h: usize,
    pub tiles: Vec<u8>,
}

impl Stamp {
    pub fn one(tile: u8) -> Stamp {
        Stamp { w: 1, h: 1, tiles: vec![tile] }
    }
    /// Tile for a position, the block being repeated from (ox, oy).
    fn repeat(&self, x: i32, y: i32, ox: i32, oy: i32) -> u8 {
        self.tiles[(y - oy).rem_euclid(self.h as i32) as usize * self.w + (x - ox).rem_euclid(self.w as i32) as usize]
    }
}

/// Rectangle between two tiles, both included: (x0, y0, x1, y1).
pub fn span(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    let c = |v: i32| v.clamp(0, N - 1);
    (c(a.0.min(b.0)), c(a.1.min(b.1)), c(a.0.max(b.0)), c(a.1.max(b.1)))
}

/// Something being edited, with undo and redo.
pub struct History<T> {
    pub now: T,
    /// Changes at each edit.
    pub revision: u64,
    saved: Option<T>,
    gesture: Option<T>,
    undo: Vec<T>,
    redo: Vec<T>,
}

impl<T: Clone + PartialEq> History<T> {
    /// `in_rom`: read from the ROM, thus not an unsaved change.
    pub fn new(now: T, in_rom: bool) -> Self {
        History { saved: in_rom.then(|| now.clone()), now, revision: 0, gesture: None, undo: vec![], redo: vec![] }
    }

    pub fn is_modified(&self) -> bool {
        self.saved.as_ref() != Some(&self.now)
    }
    pub fn saved(&self) -> Option<&T> {
        self.saved.as_ref()
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.now.clone());
    }

    /// Start of an action undone in one go (a brush stroke, a move).
    pub fn begin(&mut self) {
        if self.gesture.is_none() {
            self.gesture = Some(self.now.clone());
        }
    }
    pub fn end(&mut self) {
        if let Some(before) = self.gesture.take()
            && before != self.now
        {
            self.undo.push(before);
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }
    pub fn edit(&mut self, f: impl FnOnce(&mut T)) {
        let alone = self.gesture.is_none();
        self.begin();
        f(&mut self.now);
        self.revision += 1;
        if alone {
            self.end();
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        self.end();
        if let Some(a) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.now, a));
            self.revision += 1;
        }
    }
    pub fn redo(&mut self) {
        self.end();
        if let Some(a) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.now, a));
            self.revision += 1;
        }
    }
}

/// Track or arena. Name, gates and zones are only used by the additional arena.
pub struct Doc {
    history: History<Arena>,
    pub is_arena: bool,
}

impl std::ops::Deref for Doc {
    type Target = History<Arena>;
    fn deref(&self) -> &History<Arena> {
        &self.history
    }
}
impl std::ops::DerefMut for Doc {
    fn deref_mut(&mut self) -> &mut History<Arena> {
        &mut self.history
    }
}

impl Doc {
    pub fn track(level: Level) -> Doc {
        let now = Arena { name: String::new(), level, gates: [vec![], vec![]], zones: vec![], extra: None, road: None };
        Doc { history: History::new(now, true), is_arena: false }
    }
    pub fn added(e: Extra, in_rom: bool) -> Doc {
        let info = Info { slot: e.slot, base: e.base, obstacles: e.obstacles };
        let now = Arena { name: e.name, level: e.level, gates: [vec![], vec![]], zones: vec![], extra: Some(info), road: None };
        Doc { history: History::new(now, in_rom), is_arena: false }
    }
    pub fn arena(a: Arena, in_rom: bool) -> Doc {
        Doc { history: History::new(a, in_rom), is_arena: true }
    }

    fn put(&mut self, cells: impl Iterator<Item = (i32, i32, u8)>, sym: Symmetry) {
        let cells: Vec<_> = cells.collect();
        self.edit(|a| {
            for (x, y, t) in cells {
                for (x, y) in sym.images(x, y, 1, 1) {
                    if (0..N).contains(&x) && (0..N).contains(&y) {
                        a.level.map[(y * N + x) as usize] = t;
                    }
                }
            }
        });
    }
    /// Lay the block with its upper left corner at (x, y).
    pub fn stamp(&mut self, x: i32, y: i32, s: &Stamp, sym: Symmetry) {
        let (w, tiles) = (s.w as i32, s.tiles.clone());
        self.put(tiles.into_iter().zip(0..).map(|(t, i)| (x + i % w, y + i / w, t)), sym);
    }
    /// Round brush of `size` tiles around (x, y).
    pub fn disc(&mut self, x: i32, y: i32, size: i32, tile: u8, sym: Symmetry) {
        let c = (size - 1) as f32 / 2.0;
        let r = size as f32 / 2.0;
        let (x0, y0) = (x - (size - 1) / 2, y - (size - 1) / 2);
        let inside = move |i: i32, j: i32| (i as f32 - c).powi(2) + (j as f32 - c).powi(2) <= r * r;
        let cells = (0..size).flat_map(|j| (0..size).map(move |i| (i, j))).filter(move |&(i, j)| inside(i, j));
        self.put(cells.map(move |(i, j)| (x0 + i, y0 + j, tile)), sym);
    }
    pub fn rectangle(&mut self, a: (i32, i32), b: (i32, i32), s: &Stamp, sym: Symmetry) {
        let (x0, y0, x1, y1) = span(a, b);
        let s = s.clone();
        self.put((y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).map(move |(x, y)| (x, y, s.repeat(x, y, x0, y0))), sym);
    }
    /// Replace the connected area of identical tiles.
    pub fn fill(&mut self, x: i32, y: i32, s: &Stamp, sym: Symmetry) {
        let Some(old) = self.now.level.tile(x, y) else { return };
        let mut seen = vec![false; SIZE * SIZE];
        let (mut todo, mut cells) = (vec![(x, y)], vec![]);
        while let Some((x, y)) = todo.pop() {
            if self.now.level.tile(x, y) != Some(old) || std::mem::replace(&mut seen[(y * N + x) as usize], true) {
                continue;
            }
            cells.push((x, y));
            todo.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
        }
        let s = s.clone();
        self.put(cells.into_iter().map(move |(cx, cy)| (cx, cy, s.repeat(cx, cy, x, y))), sym);
    }
    pub fn copy(&self, a: (i32, i32), b: (i32, i32)) -> Stamp {
        let (x0, y0, x1, y1) = span(a, b);
        let tiles = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).filter_map(|(x, y)| self.now.level.tile(x, y));
        Stamp { w: (x1 - x0 + 1) as usize, h: (y1 - y0 + 1) as usize, tiles: tiles.collect() }
    }

    /// Put an element (`x`, `y`: upper left corner) and its images, which are not turned round:
    /// their tiles would not fit together any more.
    pub fn add_element(&mut self, e: &Element, x: i32, y: i32, sym: Symmetry) {
        let size = (e.w as i32, e.h as i32);
        if let Some(code) = e.item {
            self.add_item(code, x, y, size, sym);
            return;
        }
        self.edit(|a| {
            for (x, y) in sym.images(x, y, size.0, size.1) {
                for (i, t) in e.cells.iter().enumerate() {
                    let (x, y) = (x + i as i32 % size.0, y + i as i32 / size.0);
                    if let Some(t) = t
                        && (0..N).contains(&x)
                        && (0..N).contains(&y)
                    {
                        a.level.map[(y * N + x) as usize] = *t;
                    }
                }
            }
        });
    }
    /// Put the ground back in place of the element drawn at (x, y), and of its images. False if there is none.
    pub fn remove_element(&mut self, x: i32, y: i32, plain: &[u8], sym: Symmetry) -> bool {
        let found: Vec<_> = sym.images(x, y, 1, 1).into_iter().filter_map(|(x, y)| elements::under(&self.now.level.map, plain, x, y)).collect();
        if found.is_empty() {
            return false;
        }
        self.edit(|a| found.iter().for_each(|(g, tiles)| tiles.iter().for_each(|&(x, y)| a.level.map[(y * N + x) as usize] = *g)));
        true
    }

    /// Put an item (`size` in tiles) and its images; positions outside the map are ignored.
    pub fn add_item(&mut self, code: u8, x: i32, y: i32, size: (i32, i32), sym: Symmetry) {
        self.edit(|a| {
            for (x, y) in sym.images(x, y, size.0, size.1) {
                let fits = x >= 0 && y >= 0 && x + size.0 <= N && y + size.1 <= N;
                let item = Item { code, x: x as u8, y: y as u8 };
                if fits && !a.level.items.contains(&item) {
                    a.level.items.push(item);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Doc {
        Doc::track(Level { theme: 0, background: 0, map: vec![0; SIZE * SIZE], items: vec![], route: crate::route::Route::arena() })
    }
    fn count(d: &Doc, t: u8) -> usize {
        d.now.level.map.iter().filter(|&&v| v == t).count()
    }

    #[test]
    fn symmetry() {
        for (sym, n) in [(Symmetry::None, 1), (Symmetry::LeftRight, 2), (Symmetry::TopBottom, 2), (Symmetry::Both, 4), (Symmetry::HalfTurn, 2)] {
            let mut d = doc();
            d.stamp(3, 9, &Stamp::one(5), sym);
            assert_eq!(count(&d, 5), n);
        }
        // A centred block is its own image.
        assert_eq!(Symmetry::Both.images(63, 63, 2, 2), [(63, 63)]);
        let mut d = doc();
        d.add_item(1, 10, 20, (2, 2), Symmetry::HalfTurn);
        assert_eq!(d.now.level.items[1], Item { code: 1, x: 116, y: 106 });
        d.add_item(1, 127, 20, (2, 2), Symmetry::None);
        assert_eq!(d.now.level.items.len(), 2);
    }

    #[test]
    fn elements() {
        use crate::elements::Effect;
        let e = Element { effect: Effect::Slow, w: 3, h: 2, cells: vec![None, Some(5), Some(6), Some(7), Some(8), None], ground: Some(0), item: None, count: 1 };
        let mut d = doc();
        d.add_element(&e, 10, 20, Symmetry::LeftRight);
        assert_eq!((d.now.level.tile(10, 20), d.now.level.tile(11, 20), d.now.level.tile(10, 21)), (Some(0), Some(5), Some(7)));
        assert_eq!((d.now.level.tile(115, 20), d.now.level.tile(116, 20)), (Some(0), Some(5)));
        assert!(!d.remove_element(50, 50, &[0], Symmetry::None));
        assert!(d.remove_element(11, 21, &[9, 0], Symmetry::None));
        assert_eq!((count(&d, 0), count(&d, 5)), (128 * 128 - 4, 1));
        d.undo();
        assert!(d.remove_element(11, 21, &[0], Symmetry::LeftRight));
        assert_eq!(count(&d, 0), 128 * 128);
        // Partly outside the map; what touches the edge is not an element
        d.add_element(&e, 126, 127, Symmetry::None);
        assert_eq!((count(&d, 5), count(&d, 6)), (1, 0));
        assert!(!d.remove_element(127, 127, &[0], Symmetry::None));
    }

    #[test]
    fn drawing_and_history() {
        let mut d = doc();
        assert!(!d.is_modified());
        d.rectangle((10, 10), (5, 20), &Stamp::one(1), Symmetry::None);
        assert_eq!(count(&d, 1), 66);
        d.fill(7, 12, &Stamp { w: 2, h: 1, tiles: vec![2, 3] }, Symmetry::None);
        assert_eq!((count(&d, 1), count(&d, 2), count(&d, 3)), (0, 33, 33));
        d.fill(0, 0, &Stamp::one(9), Symmetry::None);
        assert_eq!(count(&d, 0), 0);
        // One stroke, one undo
        d.begin();
        for x in 120..140 {
            d.stamp(x, 127, &Stamp::one(4), Symmetry::None);
        }
        d.end();
        assert_eq!(count(&d, 4), 8);
        d.undo();
        assert_eq!(count(&d, 4), 0);
        d.undo();
        d.undo();
        d.undo();
        assert!(!d.is_modified() && !d.can_undo());
        for _ in 0..4 {
            d.redo();
        }
        assert_eq!((count(&d, 4), d.can_redo()), (8, false));
        // An action without effect is not kept
        d.begin();
        d.end();
        d.undo();
        assert_eq!(count(&d, 4), 0);
        assert_eq!(d.copy((6, 10), (5, 11)).tiles.len(), 4);
    }
}
