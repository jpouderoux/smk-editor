//! Natural borders between two kinds of ground, in every theme: road and grass, planks and void, stone and lava...
//!
//! The user paints plain areas. What the tracks of the game put between two kinds of ground is learned from them: the
//! tiles near the borders are chosen again so that every group of 2 x 2 tiles exists on a track of the game (SAT problem).
use crate::elements;
use crate::level::SIZE;
use crate::rom::Rom;
use crate::theme::{self, Theme};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

const N: i32 = SIZE as i32;
/// Tiles that a border may take between two plain areas
const WIDEST: usize = 6;
/// A tile that covers such an area, with its neighbours of the same kind, belongs to the plain ground.
const PLAIN: usize = 60;
/// Steps of the solver before it gives up on an area, and areas given up before the work stops with what is done.
/// Counted, not timed: every computer draws the same borders.
const STEPS: i32 = 2000;
const GIVEN_UP: usize = 16;
/// Last resort on a very slow computer
const LONGEST: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Drawn,
    Impossible,
    GaveUp,
}
/// Side of the pieces solved together
const PIECE: i32 = 20;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Set([u64; 4]);
impl Set {
    fn add(&mut self, t: u8) {
        self.0[t as usize / 64] |= 1 << (t % 64);
    }
    fn has(&self, t: u8) -> bool {
        self.0[t as usize / 64] >> (t % 64) & 1 != 0
    }
    fn join(&mut self, o: &Set) {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a |= b);
    }
    fn is_empty(&self) -> bool {
        self.0 == [0; 4]
    }
    fn tiles(self) -> impl Iterator<Item = u8> {
        (0..=255u8).filter(move |&t| self.has(t))
    }
    fn one(t: u8) -> Set {
        let mut s = Set::default();
        s.add(t);
        s
    }
}

/// What the tracks of a theme teach.
pub struct Lessons {
    /// Groups of 2 x 2 tiles
    known: HashSet<[u8; 4]>,
    /// Those that can be drawn, and how often the game does
    patterns: Vec<([u8; 4], usize)>,
    /// Kind of ground of each tile: its surface. Tiles of plain ground only.
    plain: [Option<u8>; 256],
    /// Tiles found between two kinds of plain ground: the most usual ones, all of them
    between: HashMap<(u8, u8), [Set; 2]>,
    /// Usual pattern of each kind of ground, by the remainders of y and x
    textures: HashMap<u8, [[u8; PERIOD]; PERIOD]>,
}

const PERIOD: usize = 4;
/// Blocks of the walls, the same in all the themes
fn is_block(t: u8) -> bool {
    t >= 0xf0
}

pub struct Borders {
    pub map: Vec<u8>,
    pub changed: usize,
    /// Places left as they were: no solution
    pub failed: Vec<(i32, i32)>,
}

/// The mirror tracks of Deluxe turn round the places of the tiles, not the tiles: their borders are broken.
fn is_mirror(n: usize) -> bool {
    matches!(n, 60..80 | 90..120)
}

fn cells(i: usize) -> [usize; 4] {
    [i, i + 1, i + SIZE, i + SIZE + 1]
}
fn windows() -> impl Iterator<Item = usize> {
    (0..SIZE * (SIZE - 1)).filter(|i| i % SIZE < SIZE - 1)
}

impl Lessons {
    pub fn load(rom: &Rom, id: u8, th: &Theme) -> Result<Lessons, String> {
        let mut maps = vec![];
        for n in (0..rom.tables.tracks).filter(|&n| !is_mirror(n)) {
            if rom.data[rom.tables.track_themes + n] == id {
                maps.push(rom.track(n)?.map);
            }
        }
        // How often each tile is used, and surrounded by the same kind of ground
        let (mut count, mut inner) = ([0; 256], [0; 256]);
        for m in &maps {
            for i in (1..SIZE - 1).flat_map(|y| (1..SIZE - 1).map(move |x| y * SIZE + x)) {
                let s = th.surface[m[i] as usize];
                count[m[i] as usize] += 1;
                inner[m[i] as usize] += (0..9).all(|k| th.surface[m[i + (k / 3) * SIZE + k % 3 - SIZE - 1] as usize] == s) as usize;
            }
        }
        // Signs, oil, bumps, lines... are not a border. The tiles common to all the themes are items, but for the blocks.
        let ground = |t: usize| !(0x10..0x1e).contains(&th.surface[t]) && t < 0xc0;
        let plain: [Option<u8>; 256] = std::array::from_fn(|t| (inner[t] >= PLAIN && ground(t) || count[t] >= PLAIN && is_block(t as u8) && theme::is_wall(th.surface[t])).then_some(th.surface[t]));
        // A tile much rarer than the others of its kind is a detail of one track.
        let most = |s: u8| (0..256).filter(|&t| plain[t] == Some(s) && !is_block(t as u8)).map(|t| inner[t]).max().unwrap_or(0);
        let plain: [Option<u8>; 256] = std::array::from_fn(|t| plain[t].filter(|&s| is_block(t as u8) || 40 * inner[t] >= most(s)));
        // Tiles of the holes, bushes, puddles... laid on a plain ground
        let mut small = [0; 256];
        for m in &maps {
            for g in (0..=255u8).filter(|&t| plain[t as usize].is_some() && !is_block(t) && 4 * inner[t as usize] > PLAIN * 10) {
                let mut seen = vec![false; m.len()];
                for i in 0..m.len() {
                    if m[i] == g || seen[i] {
                        continue;
                    }
                    let Some(tiles) = elements::group(m, g, i as i32 % N, i as i32 / N, &mut seen) else { continue };
                    let (x0, y0, x1, y1) = elements::bounds(&tiles);
                    if x1 - x0 < 6 && y1 - y0 < 6 {
                        tiles.iter().for_each(|&(x, y)| small[m[(y * N + x) as usize] as usize] += 1);
                    }
                }
            }
        }
        let usual = |t: u8| {
            let i = t as usize;
            is_block(t) && theme::is_wall(th.surface[i]) || ground(i) && (plain[i].is_some() || 2 * inner[i] <= count[i] && 2 * small[i] <= count[i])
        };
        let (mut known, mut patterns, mut found) = (HashSet::new(), BTreeMap::new(), HashMap::<(u8, u8), [usize; 256]>::new());
        for m in &maps {
            for p in windows().map(|w| cells(w).map(|c| m[c])) {
                known.insert(p);
                if p.iter().all(|&t| usual(t)) {
                    *patterns.entry(p).or_insert(0) += 1;
                }
            }
            for (step, line) in [(1, SIZE), (SIZE, 1)] {
                for start in (0..SIZE).map(|k| k * line) {
                    let row: Vec<u8> = (0..SIZE).map(|k| m[start + k * step]).collect();
                    let mut last: Option<(usize, u8)> = None;
                    for (k, &t) in row.iter().enumerate() {
                        let Some(s) = plain[t as usize] else { continue };
                        if let Some((from, before)) = last
                            && before != s
                            && k - from <= WIDEST + 1
                        {
                            for key in [(before, s), (s, before)] {
                                let tiles = found.entry(key).or_insert([0; 256]);
                                row[from + 1..k].iter().filter(|t| usual(**t) && !is_block(**t)).for_each(|&t| tiles[t as usize] += 1);
                            }
                        }
                        last = Some((k, s));
                    }
                }
            }
        }
        let between = found.into_iter().map(|(key, n)| {
            let total: usize = n.iter().sum();
            let set = |least: usize| (0..=255u8).filter(|&t| n[t as usize] >= least.max(1)).fold(Set::default(), |mut s, t| { s.add(t); s });
            (key, [set(total / 40), set(1)])
        });
        let between = between.collect();
        let mut textures = HashMap::new();
        let kinds: BTreeSet<u8> = plain.iter().flatten().copied().collect();
        for kind in kinds {
            // One tile for each place of the pattern, if the game does join them
            let mut votes = vec![[0usize; 256]; PERIOD * PERIOD];
            for m in &maps {
                for i in (0..m.len()).filter(|&i| plain[m[i] as usize] == Some(kind)) {
                    votes[i / SIZE % PERIOD * PERIOD + i % PERIOD][m[i] as usize] += 1;
                }
            }
            let best = |v: &[usize; 256]| (0..256).max_by_key(|&t| (v[t], std::cmp::Reverse(t))).unwrap() as u8;
            let t: [[u8; PERIOD]; PERIOD] = std::array::from_fn(|y| std::array::from_fn(|x| best(&votes[y * PERIOD + x])));
            let at = |x: usize, y: usize| t[y % PERIOD][x % PERIOD];
            let joined = (0..PERIOD * PERIOD).all(|i| { let (x, y) = (i % PERIOD, i / PERIOD); known.contains(&[at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)]) });
            let alone = (0..=255u8).filter(|&t| plain[t as usize] == Some(kind) && known.contains(&[t; 4])).max_by_key(|&t| inner[t as usize]);
            let first = votes.iter().map(best).next().unwrap();
            // A single tile is better, unless it is rare.
            let common = alone.filter(|&t| 3 * inner[t as usize] >= inner.iter().enumerate().filter(|(t, _)| plain[*t] == Some(kind)).map(|n| *n.1).max().unwrap());
            textures.insert(kind, match common {
                Some(t) => [[t; PERIOD]; PERIOD],
                None if joined => t,
                None => [[alone.unwrap_or(first); PERIOD]; PERIOD],
            });
        }
        Ok(Lessons { known, patterns: patterns.into_iter().collect(), plain, between, textures })
    }

    /// Kind of plain ground
    pub fn kind(&self, t: u8) -> Option<u8> {
        self.plain[t as usize]
    }
    /// Tile of a plain ground at some place
    pub fn texture(&self, kind: u8, x: usize, y: usize) -> Option<u8> {
        self.textures.get(&kind).map(|t| t[y % PERIOD][x % PERIOD])
    }
    /// Kinds of plain ground of the theme
    pub fn kinds(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.textures.keys().copied().collect();
        v.sort();
        v
    }
    /// Natural borders on a map painted by hand. Items, oil, bumps... stay as they are.
    pub fn finish(&self, map: &[u8], th: &Theme) -> Borders {
        self.draw(map, &|i| (0x10..0x1e).contains(&th.surface[map[i] as usize]) || map[i] >= 0xc0 && !is_block(map[i]))
    }

    /// Whether the game puts these kinds of ground side by side.
    pub fn meet(&self, a: u8, b: u8) -> bool {
        self.between.contains_key(&(a, b))
    }

    fn bad(&self, map: &[u8]) -> Vec<usize> {
        windows().filter(|&w| !self.known.contains(&cells(w).map(|i| map[i]))).collect()
    }

    /// Draw the borders between the plain areas. `keep`: cells that must not change, nor count: objects laid on the ground.
    pub fn draw(&self, map: &[u8], keep: &dyn Fn(usize) -> bool) -> Borders {
        let mut out = map.to_vec();
        let keep: Vec<bool> = (0..map.len()).map(keep).collect();
        let keep = &keep[..];
        // Kind of ground painted, and distance to another one
        let kind: Vec<Option<u8>> = map.iter().map(|&t| self.kind(t)).collect();
        let mut hopeless: HashSet<usize> = HashSet::new();
        let to_draw = |out: &[u8]| -> Vec<usize> { self.bad(out).into_iter().filter(|w| !cells(*w).iter().any(|&i| keep[i])).collect() };
        // Distance to the border inside which the tiles are free; the usual borders, all of them, and all the plain tiles too
        const TRIES: [(i32, usize); 8] = [(1, 0), (1, 1), (2, 0), (3, 0), (2, 1), (3, 1), (3, 2), (5, 2)];
        // Whole borders first: cut in pieces, they may end up with strange joints. The first try that succeeds is the best.
        for group in groups(&to_draw(&out)) {
            for tries in TRIES.chunks(4) {
                let found: Vec<Option<Vec<u8>>> = std::thread::scope(|s| {
                    let work: Vec<_> = tries.iter().map(|&(free, level)| {
                        let (group, out, kind) = (&group, &out, &kind);
                        s.spawn(move || {
                            let mut new = out.clone();
                            self.solve(&mut new, map, kind, &self.around(group, free + 1, keep), free, level, true, keep).eq(&Found::Drawn).then_some(new)
                        })
                    }).collect();
                    work.into_iter().map(|w| w.join().unwrap_or(None)).collect()
                });
                if let Some(new) = found.into_iter().flatten().next() {
                    out = new;
                    break;
                }
            }
        }
        let (start, mut given_up) = (Instant::now(), 0);
        for (free, level) in TRIES {
            for shift in [0, PIECE / 2] {
                let mut pieces: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
                for w in to_draw(&out) {
                    let (x, y) = (w as i32 % N + shift, w as i32 / N + shift);
                    pieces.entry((x / PIECE, y / PIECE)).or_default().push(w);
                }
                for piece in pieces.into_values() {
                    if given_up >= GIVEN_UP || start.elapsed() > LONGEST {
                        break;
                    }
                    let area = self.around(&piece, free + 1, keep);
                    given_up += (self.solve(&mut out, map, &kind, &area, free, level, true, keep) == Found::GaveUp) as usize;
                }
            }
        }
        self.clean(&mut out, map, keep);
        self.tidy(&mut out, map, &kind, keep);
        self.clean(&mut out, map, keep);
        // What was there and is not plain ground was laid on purpose, like the finish line.
        let laid = |w: usize| cells(w).iter().all(|&i| out[i] == map[i]) && cells(w).iter().any(|&i| kind[i].is_none());
        hopeless.extend(self.bad(&out).into_iter().filter(|&w| !laid(w) && !cells(w).iter().any(|&i| keep[i])));
        let mut failed: Vec<(i32, i32)> = vec![];
        for w in hopeless {
            let p = (w as i32 % N, w as i32 / N);
            if failed.iter().all(|q| (q.0 - p.0).abs().max((q.1 - p.1).abs()) > 6) {
                failed.push(p);
            }
        }
        failed.sort();
        Borders { changed: out.iter().zip(map).filter(|(a, b)| a != b).count(), map: out, failed }
    }

    /// Remove the islands that the solver may leave: small things in one plain ground, which were not painted.
    fn clean(&self, out: &mut [u8], painted: &[u8], keep: &[bool]) {
        let kinds: BTreeSet<u8> = painted.iter().filter_map(|&t| self.kind(t).filter(|_| !is_block(t))).collect();
        for k in kinds {
            let mut seen = vec![false; out.len()];
            for i in 0..out.len() {
                if seen[i] || self.kind(out[i]) == Some(k) {
                    continue;
                }
                let (mut todo, mut tiles) = (vec![i], vec![]);
                seen[i] = true;
                while let Some(c) = todo.pop() {
                    tiles.push(c);
                    for j in around_cell(c, 1) {
                        if self.kind(out[j]) != Some(k) && !std::mem::replace(&mut seen[j], true) {
                            todo.push(j);
                        }
                    }
                }
                if tiles.len() > 160 || tiles.iter().any(|&c| keep[c]) || tiles.iter().all(|&c| out[c] == painted[c]) || 2 * tiles.iter().filter(|&&c| self.kind(painted[c]) != Some(k)).count() > tiles.len() {
                    continue;
                }
                let before: Vec<u8> = tiles.iter().map(|&c| out[c]).collect();
                for &c in &tiles {
                    out[c] = self.texture(k, c % SIZE, c / SIZE).unwrap_or(out[c]);
                }
                let wins = tiles.iter().flat_map(|&c| [Some(c), c.checked_sub(1), c.checked_sub(SIZE), c.checked_sub(SIZE + 1)]).flatten();
                if wins.filter(|w| w / SIZE < SIZE - 1 && w % SIZE < SIZE - 1).any(|w| !self.known.contains(&cells(w).map(|c| out[c]))) {
                    tiles.iter().zip(before).for_each(|(&c, t)| out[c] = t);
                }
            }
        }
    }

    /// Where the borders wander away from what was painted, look for closer ones, piece by piece.
    fn tidy(&self, out: &mut Vec<u8>, painted: &[u8], kind: &[Option<u8>], keep: &[bool]) {
        let (start, mut given_up) = (Instant::now(), 0);
        let border: Vec<bool> = (0..out.len()).map(|i| around_cell(i, 1).any(|j| kind[j] != kind[i])).collect();
        for (side, free, level) in [(12, 1, 0), (20, 1, 1), (12, 2, 0), (24, 2, 1)] {
            for shift in [0, side / 2] {
                let far = |out: &[u8], i: usize| out[i] != painted[i] && !around_cell(i, free - 1).any(|j| border[j]);
                let mut pieces: BTreeSet<(i32, i32)> = BTreeSet::new();
                for i in (0..out.len()).filter(|&i| far(out, i)) {
                    pieces.insert(((i as i32 % N + shift) / side, (i as i32 / N + shift) / side));
                }
                for (px, py) in pieces {
                    if given_up >= GIVEN_UP / 2 || start.elapsed() > LONGEST / 2 {
                        return;
                    }
                    let (x0, y0) = (px * side - shift, py * side - shift);
                    let area: BTreeSet<usize> = (y0 - 2..y0 + side + 2).flat_map(|y| (x0 - 2..x0 + side + 2).map(move |x| (x, y)))
                        .filter(|p| (0..N).contains(&p.0) && (0..N).contains(&p.1))
                        .map(|(x, y)| (y * N + x) as usize)
                        .filter(|&i| !keep[i] && (out[i] != painted[i] || around_cell(i, free).any(|j| border[j])))
                        .collect();
                    given_up += (self.solve(out, painted, kind, &area, free, level, false, keep) == Found::GaveUp) as usize;
                }
            }
        }
    }

    /// Whether the game puts these four tiles together: upper row, lower row.
    pub fn joins(&self, window: [u8; 4]) -> bool {
        self.known.contains(&window)
    }

    fn around(&self, bad: &[usize], reach: i32, keep: &[bool]) -> BTreeSet<usize> {
        let near = |w: usize| {
            let (x, y) = (w as i32 % N, w as i32 / N);
            (y - reach..=y + 1 + reach).flat_map(move |b| (x - reach..=x + 1 + reach).map(move |a| (a, b)))
        };
        let inside = |p: &(i32, i32)| (0..N).contains(&p.0) && (0..N).contains(&p.1);
        bad.iter().flat_map(|&w| near(w)).filter(inside).map(|(x, y)| (y * N + x) as usize).filter(|&i| !keep[i]).collect()
    }

    /// Choose again the tiles of `area`. The kinds of ground stay those of `painted`, but near the borders.
    #[allow(clippy::too_many_arguments)]
    fn solve(&self, map: &mut [u8], painted: &[u8], kind: &[Option<u8>], area: &BTreeSet<usize>, free: i32, level: usize, stay: bool, keep: &[bool]) -> Found {
        let mut domain: HashMap<usize, Set> = HashMap::new();
        for &i in area {
            let (x, y) = (i as i32 % N, i as i32 / N);
            let square = |r: i32| (y - r..=y + r).flat_map(move |b| (x - r..=x + r).map(move |a| (a, b))).filter(|p| (0..N).contains(&p.0) && (0..N).contains(&p.1)).map(|(a, b)| (b * N + a) as usize);
            let kinds: BTreeSet<u8> = square(free).filter_map(|j| kind[j]).collect();
            let mut set = Set::one(if stay || painted[i] == map[i] { map[i] } else { painted[i] });
            if kinds.len() < 2 {
                // Far from a border: the plain ground of the same kind, in case the pattern has to change
                if let Some(k) = kind[i].filter(|_| level > 1) {
                    (0..=255u8).filter(|&t| self.plain[t as usize] == Some(k)).for_each(|t| set.add(t));
                }
            } else {
                for (a, b) in kinds.iter().flat_map(|a| kinds.iter().map(move |b| (*a, *b))) {
                    if let Some(s) = self.between.get(&(a, b)) {
                        set.join(&s[level.min(1)]);
                    }
                }
                square(free + 1).filter(|&j| kind[j].is_some() || is_block(painted[j])).for_each(|j| set.add(painted[j]));
                if level > 1 {
                    (0..=255u8).filter(|&t| self.plain[t as usize].is_some_and(|k| kinds.contains(&k))).for_each(|t| set.add(t));
                }
            }
            domain.insert(i, set);
        }
        let wins: BTreeSet<usize> = area
            .iter()
            .flat_map(|&i| [Some(i), i.checked_sub(1), i.checked_sub(SIZE), i.checked_sub(SIZE + 1)])
            .flatten()
            .filter(|&w| w < SIZE * (SIZE - 1) && w % SIZE < SIZE - 1 && cells(w).iter().any(|c| area.contains(c)) && !cells(w).iter().any(|&c| keep[c]))
            .collect();
        // What is wrong around the area is not to be matched: it will be drawn again.
        let wrong: HashSet<usize> = self.bad(map).into_iter().flat_map(cells).collect();
        let wins: Vec<usize> = wins.into_iter().filter(|&w| cells(w).iter().all(|c| area.contains(c) || !wrong.contains(c))).collect();
        for &w in &wins {
            for c in cells(w) {
                domain.entry(c).or_insert_with(|| Set::one(map[c]));
            }
        }
        // Remove what is impossible, from window to window. A window may also stay as it is, if it exists.
        // The rare ones are often tricks for one place of one track.
        let least = [8, 3, 1][level.min(2)];
        let mut choices: HashMap<usize, Vec<[u8; 4]>> = HashMap::new();
        let index: HashMap<usize, usize> = wins.iter().enumerate().map(|(n, w)| (*w, n)).collect();
        for &w in &wins {
            let c = cells(w);
            let sets = c.map(|i| domain[&i]);
            let mut list: Vec<[u8; 4]> = self.patterns.iter().filter(|p| p.1 >= least && (0..4).all(|k| sets[k].has(p.0[k]))).map(|p| p.0).collect();
            let now = c.map(|i| map[i]);
            if (0..4).all(|k| sets[k].has(now[k])) && self.known.contains(&now) && !list.contains(&now) {
                list.push(now);
            }
            choices.insert(w, list);
        }
        let (mut todo, mut queued): (VecDeque<usize>, Vec<bool>) = (wins.iter().copied().collect(), vec![true; wins.len()]);
        while let Some(w) = todo.pop_front() {
            queued[index[&w]] = false;
            let c = cells(w);
            let sets = c.map(|i| domain[&i]);
            let list = choices.get_mut(&w).unwrap();
            list.retain(|p| (0..4).all(|k| sets[k].has(p[k])));
            let mut left = [Set::default(); 4];
            list.iter().for_each(|p| (0..4).for_each(|k| left[k].add(p[k])));
            for k in 0..4 {
                if left[k].is_empty() {
                    return Found::Impossible;
                }
                if left[k] != sets[k] {
                    domain.insert(c[k], left[k]);
                    for v in [Some(c[k]), c[k].checked_sub(1), c[k].checked_sub(SIZE), c[k].checked_sub(SIZE + 1)].into_iter().flatten() {
                        if let Some(&n) = index.get(&v)
                            && !std::mem::replace(&mut queued[n], true)
                        {
                            todo.push_back(v);
                        }
                    }
                }
            }
        }

        let mut solver: cadical::Solver<cadical::Timeout> = cadical::Solver::new();
        solver.set_limit("conflicts", STEPS).expect("a limit of the solver");
        solver.set_callbacks(Some(cadical::Timeout::new(10.0)));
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
                    let v: Vec<(u8, i32)> = domain[&i].tiles().map(|t| (t, new_lit())).collect();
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
            let mut choice = vec![];
            for p in &choices[&w] {
                if !(0..4).all(|k| domain[&c[k]].has(p[k])) {
                    continue;
                }
                let l = new_lit();
                for k in 0..4 {
                    solver.add_clause([-l, vars[&c[k]].iter().find(|v| v.0 == p[k]).unwrap().1]);
                }
                choice.push(l);
            }
            solver.add_clause(choice);
        }
        match solver.solve() {
            Some(true) => {}
            Some(false) => return Found::Impossible,
            None => return Found::GaveUp,
        }
        for i in area {
            if let Some(&(t, _)) = vars.get(i).and_then(|v| v.iter().find(|v| solver.value(v.1) == Some(true))) {
                map[*i] = t;
            }
        }
        Found::Drawn
    }
}

/// Cells of the square around one
fn around_cell(i: usize, reach: i32) -> impl Iterator<Item = usize> {
    let (x, y) = (i as i32 % N, i as i32 / N);
    (y - reach..=y + reach).flat_map(move |b| (x - reach..=x + reach).map(move |a| (a, b))).filter(|p| (0..N).contains(&p.0) && (0..N).contains(&p.1)).map(|(a, b)| (b * N + a) as usize)
}

/// Windows that are close together
fn groups(bad: &[usize]) -> Vec<Vec<usize>> {
    let mut left: BTreeSet<usize> = bad.iter().copied().collect();
    let mut out = vec![];
    while let Some(first) = left.pop_first() {
        let (mut todo, mut group) = (vec![first], vec![]);
        while let Some(w) = todo.pop() {
            group.push(w);
            let near: Vec<usize> = left.iter().copied().filter(|&v| ((v % SIZE) as i32 - (w % SIZE) as i32).abs().max((v / SIZE) as i32 - (w / SIZE) as i32).max((w / SIZE) as i32 - (v / SIZE) as i32) <= 2).collect();
            for v in near {
                left.remove(&v);
                todo.push(v);
            }
        }
        out.push(group);
    }
    out
}
