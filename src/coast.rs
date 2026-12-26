//! Natural coast lines for the Koopa Beach theme.
//!
//! The user paints plain sand and water. Wherever four neighbouring tiles never appear together
//! on the two Koopa Beach tracks, the tiles around are chosen again so that they do (SAT problem).
//! The rest of the map is not touched.
use crate::level::SIZE;
use crate::rom::Rom;
use crate::theme::Theme;
use std::collections::{BTreeSet, HashMap, HashSet};

const SAND: u8 = 0x17;
/// Koopa Beach 2 and 1: same numbers in all versions of the game.
const SOURCES: [usize; 2] = [6, 13];
/// Successive attempts: tiles chosen again around a bad joint, smoothing radius, seconds per area.
const ATTEMPTS: [(i32, i32, f32); 5] = [(7, 0, 2.0), (9, 1, 1.0), (10, 2, 1.0), (12, 3, 1.0), (14, 5, 2.0)];

/// Coasts of more cells than this are drawn in pieces of some side.
const WHOLE: usize = 2500;
const PIECE: i32 = 16;
/// Steps of the solver that take about a second at most, and how much slower a computer may be.
const STEPS: f32 = 5000.0;
const PATIENCE: f32 = 8.0;

type Set = u128;
const fn bit(t: u8) -> Set {
    1 << t
}
const WET: Set = bit(0x04) | bit(0x07);

fn natural(t: u8) -> bool {
    matches!(t, 0x04 | 0x07 | 0x11..=0x73)
}
fn water(t: u8) -> bool {
    matches!(t, 0x00..=0x02 | 0x04..=0x09)
}

pub struct Coast {
    pub map: Vec<u8>,
    /// Tiles changed.
    pub changed: usize,
    /// Spits, creeks or corners that no tile can draw were rounded.
    pub smoothed: bool,
    /// A place where no solution was found, if any.
    pub failed: Option<(i32, i32)>,
}

fn xy(i: usize) -> (i32, i32) {
    ((i % SIZE) as i32, (i / SIZE) as i32)
}
/// Cells at most `r` away (square).
fn near(i: usize, r: i32) -> impl Iterator<Item = usize> {
    let (x, y) = xy(i);
    let c = move |v: i32| v.clamp(0, SIZE as i32 - 1);
    (c(y - r)..=c(y + r)).flat_map(move |b| (c(x - r)..=c(x + r)).map(move |a| b as usize * SIZE + a as usize))
}
fn around(i: usize) -> impl Iterator<Item = usize> {
    near(i, 1).filter(move |&n| n != i && (n % SIZE == i % SIZE || n / SIZE == i / SIZE))
}
/// The four tiles of the window whose upper left corner is `i`.
fn cells(i: usize) -> [usize; 4] {
    [i, i + 1, i + SIZE, i + SIZE + 1]
}
fn windows() -> impl Iterator<Item = usize> {
    (0..SIZE * (SIZE - 1)).filter(|i| i % SIZE < SIZE - 1)
}

struct Solver<'a> {
    th: &'a Theme,
    /// Windows made of natural tiles only, used to draw.
    patterns: Vec<[u8; 4]>,
    /// Every window of the original beach tracks: never wrong.
    known: HashSet<[u8; 4]>,
    /// Blocks, bars, bushes, and the pools they enclose: left alone.
    keep: Vec<bool>,
    map: Vec<u8>,
}

pub fn solve(rom: &Rom, th: &Theme, map: &[u8]) -> Result<Coast, String> {
    let mut patterns = BTreeSet::new();
    let mut known = HashSet::new();
    for id in SOURCES {
        let m = rom.track(id)?.map;
        for p in windows().map(|w| cells(w).map(|c| m[c])) {
            known.insert(p);
            if p.iter().all(|&t| natural(t)) {
                patterns.insert(p);
            }
        }
    }
    let mut s = Solver { th, patterns: patterns.into_iter().collect(), known, keep: kept(map), map: map.to_vec() };
    let mut smoothed = false;
    for (reach, radius, seconds) in ATTEMPTS {
        let bad = s.bad_windows();
        if bad.is_empty() {
            break;
        }
        for area in s.areas(&bad, reach) {
            let solved = s.solve_coast(&area, radius, seconds);
            smoothed |= solved && radius > 0;
        }
    }
    let changed = s.map.iter().zip(map).filter(|(a, b)| a != b).count();
    Ok(Coast { failed: s.bad_windows().first().map(|&i| xy(i)), map: s.map, changed, smoothed })
}

fn kept(map: &[u8]) -> Vec<bool> {
    let mut keep: Vec<bool> = map.iter().map(|&t| !natural(t) && !water(t)).collect();
    let mut seen = vec![false; map.len()];
    for start in 0..map.len() {
        if seen[start] || !water(map[start]) {
            continue;
        }
        let (mut todo, mut pool, mut closed) = (vec![start], vec![], true);
        seen[start] = true;
        while let Some(i) = todo.pop() {
            pool.push(i);
            closed &= around(i).count() == 4;
            for n in around(i) {
                if !water(map[n]) {
                    closed &= keep[n];
                } else if !seen[n] {
                    seen[n] = true;
                    todo.push(n);
                }
            }
        }
        if closed {
            pool.iter().for_each(|&i| keep[i] = true);
        }
    }
    keep
}

impl Solver<'_> {
    /// Tiles that a cell stands for when it is not chosen again.
    fn fixed(&self, i: usize) -> Set {
        match self.map[i] {
            _ if self.keep[i] => Set::MAX,
            t if water(t) => WET,
            t => bit(t),
        }
    }
    fn is_land(&self, i: usize) -> bool {
        self.keep[i] || (!water(self.map[i]) && self.th.surface[self.map[i] as usize] != 0x5c)
    }
    fn fits(&self, set: [Set; 4]) -> impl Iterator<Item = &[u8; 4]> {
        self.patterns.iter().filter(move |p| (0..4).all(|k| set[k] & bit(p[k]) != 0))
    }
    fn bad_windows(&self) -> Vec<usize> {
        let ok = |w: usize| {
            let c = cells(w);
            c.iter().all(|&i| self.keep[i] || water(self.map[i]))
                || c.iter().all(|&i| self.keep[i] || self.map[i] == SAND)
                || self.known.contains(&c.map(|i| self.map[i]))
                || self.fits(c.map(|i| self.fixed(i))).next().is_some()
        };
        windows().filter(|&w| !ok(w)).collect()
    }

    /// Connected groups of cells to choose again.
    fn areas(&self, bad: &[usize], reach: i32) -> Vec<Vec<usize>> {
        let mut free = vec![false; self.map.len()];
        for &w in bad {
            near(w, reach).filter(|&n| !self.keep[n]).for_each(|n| free[n] = true);
        }
        let mut out = Vec::new();
        for start in 0..free.len() {
            if !free[start] {
                continue;
            }
            free[start] = false;
            let (mut todo, mut area) = (vec![start], vec![]);
            while let Some(i) = todo.pop() {
                area.push(i);
                for n in near(i, 1) {
                    if std::mem::replace(&mut free[n], false) {
                        todo.push(n);
                    }
                }
            }
            out.push(area);
        }
        out
    }

    /// A long coast is drawn piece by piece: each one follows on from those already drawn, whose edge may change again.
    fn solve_coast(&mut self, area: &[usize], radius: i32, seconds: f32) -> bool {
        let mut land: Vec<bool> = (0..self.map.len()).map(|i| self.is_land(i)).collect();
        if radius > 0 {
            smooth(&mut land, area, &self.keep, radius);
        }
        let nothing = vec![false; self.map.len()];
        if area.len() <= WHOLE {
            return self.solve_area(area, &land, &nothing, seconds);
        }
        let mut open = nothing;
        area.iter().for_each(|&i| open[i] = true);
        let pieces: BTreeSet<(i32, i32)> = area.iter().map(|&i| (xy(i).1 / PIECE, xy(i).0 / PIECE)).collect();
        let mut any = false;
        for (py, px) in pieces {
            let part = |margin: i32| -> Vec<usize> {
                let inside = |v: i32, p: i32| (p * PIECE - margin..(p + 1) * PIECE + margin).contains(&v);
                area.iter().copied().filter(|&i| inside(xy(i).0, px) && inside(xy(i).1, py)).collect()
            };
            let solved = [4, 8, 12].into_iter().any(|margin| {
                let part = part(margin);
                let mut rest = open.clone();
                part.iter().for_each(|&i| rest[i] = false);
                let solved = self.solve_area(&part, &land, &rest, seconds / 2.0);
                if solved {
                    open = rest;
                }
                solved
            });
            any |= solved;
        }
        any
    }

    /// `open`: cells that will be chosen later, which do not count yet
    fn solve_area(&mut self, area: &[usize], land: &[bool], open: &[bool], seconds: f32) -> bool {
        // Signed distance to the outermost land tiles
        let shore: Vec<(i32, i32)> = (0..land.len()).filter(|&i| land[i] && around(i).any(|n| !land[n])).map(xy).collect();
        let distance = |i: usize| {
            let (x, y) = xy(i);
            let d = shore.iter().map(|&(a, b)| (a - x).pow(2) + (b - y).pow(2)).min().map_or(99.0, |d| (d as f32).sqrt());
            if land[i] { d } else { -d }
        };
        let all = self.patterns.iter().flatten().fold(0, |s, &t| s | bit(t));
        let inland = (0x60..=0x73).fold(bit(SAND) | bit(0x38), |s, t| s | bit(t));
        let mut domain: HashMap<usize, Set> = HashMap::new();
        for &i in area {
            domain.insert(i, match distance(i) {
                d if d < -2.0 => WET,
                d if d > 5.0 => inland,
                d if d > 2.5 => all & !WET,
                _ => all,
            });
        }
        let wins: BTreeSet<usize> = area
            .iter()
            .flat_map(|&i| [i, i.wrapping_sub(1), i.wrapping_sub(SIZE), i.wrapping_sub(SIZE + 1)])
            .filter(|&w| w < SIZE * (SIZE - 1) && w % SIZE < SIZE - 1 && cells(w).iter().any(|c| domain.contains_key(c)) && cells(w).iter().all(|&c| !open[c]))
            .collect();
        for &w in &wins {
            for c in cells(w) {
                domain.entry(c).or_insert_with(|| self.fixed(c) & all);
            }
        }
        // Remove what is impossible from window to window.
        loop {
            let mut changed = false;
            for &w in &wins {
                let c = cells(w);
                let mut left = [0; 4];
                for p in self.fits(c.map(|i| domain[&i])) {
                    (0..4).for_each(|k| left[k] |= bit(p[k]));
                }
                for k in 0..4 {
                    if left[k] == 0 {
                        return false;
                    }
                    changed |= left[k] != domain[&c[k]];
                    domain.insert(c[k], left[k]);
                }
            }
            if !changed {
                break;
            }
        }

        let mut solver: cadical::Solver<cadical::Timeout> = cadical::Solver::new();
        // The effort is counted in steps, so that every computer draws the same coast; the time is only a last resort.
        solver.set_limit("conflicts", (seconds * STEPS) as i32).expect("a limit of the solver");
        solver.set_callbacks(Some(cadical::Timeout::new(seconds * PATIENCE)));
        let mut next = 0;
        let mut new_lit = || {
            next += 1;
            next
        };
        let mut vars: HashMap<usize, Vec<(u8, i32)>> = HashMap::new();
        for &w in &wins {
            let c = cells(w);
            for i in c {
                vars.entry(i).or_insert_with(|| {
                    let v: Vec<(u8, i32)> = (0..128).filter(|&t| domain[&i] & bit(t) != 0).map(|t| (t, new_lit())).collect();
                    solver.add_clause(v.iter().map(|v| v.1));
                    // At most one tile per cell
                    let mut before: Option<i32> = None;
                    for &(_, x) in &v {
                        let s = new_lit();
                        solver.add_clause([-x, s]);
                        if let Some(b) = before {
                            solver.add_clause([-b, s]);
                            solver.add_clause([-b, -x]);
                        }
                        before = Some(s);
                    }
                    v
                });
            }
            let mut choice = Vec::new();
            for p in self.fits(c.map(|i| domain[&i])) {
                let l = new_lit();
                for k in 0..4 {
                    let v = vars[&c[k]].iter().find(|v| v.0 == p[k]).unwrap().1;
                    solver.add_clause([-l, v]);
                }
                choice.push(l);
            }
            solver.add_clause(choice);
        }
        if solver.solve() != Some(true) {
            return false;
        }
        for &i in area {
            // A cell of the map corner may belong to no window.
            let chosen = vars.get(&i).and_then(|v| v.iter().find(|v| solver.value(v.1) == Some(true)));
            if let Some(&(t, _)) = chosen
                // Deep water stays where it is, except next to the shore.
                && !(water(t) && water(self.map[i]) && distance(i) < -4.0)
            {
                self.map[i] = t;
            }
        }
        true
    }
}

/// Rounded shape: each cell takes the majority of the disc around it, until nothing moves.
fn smooth(land: &mut Vec<bool>, area: &[usize], keep: &[bool], radius: i32) {
    for _ in 0..12 {
        let mut next = land.clone();
        for &i in area {
            let (x, y) = xy(i);
            let disc = near(i, radius).filter(|&n| (xy(n).0 - x).pow(2) + (xy(n).1 - y).pow(2) <= radius * radius + 1);
            let (count, total) = disc.fold((0, 0), |s, n| (s.0 + land[n] as i32, s.1 + 1));
            next[i] = keep[i] || 2 * count > total;
        }
        if next == *land {
            break;
        }
        *land = next;
    }
}
