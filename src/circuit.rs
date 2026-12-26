//! A whole race track from a closed line: road, borders, finish line, starts, path of the computer karts, items.
use crate::borders::Lessons;
use crate::coast;
use crate::elements::{Effect, Kit};
use crate::level::{Item, Level, SIZE};
use crate::rom::Rom;
use crate::route::{Area, CELLS, Finish, Route, Shape, Starts};
use crate::theme::{self, BEACH, Theme};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const N: i32 = SIZE as i32;
/// Tiles needed below the finish line for the eight karts, and above it
const GRID: f32 = 25.0;
const AHEAD: f32 = 3.0;
/// Rainbow Road: its stripes follow the road, which this module cannot draw.
pub const RAINBOW: u8 = 0x0e;
/// The sides of one bend may touch along this many times the width of the road, and this many tiles.
const SHARP: f32 = 5.0;
const SHARP_MOST: f32 = 60.0;
/// Around the planks of Ghost Valley. Around the lava, there are walls.
const VOID: u8 = 0x20;

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// Middle of the road, in tiles, in the direction of the race
    pub points: Vec<(f32, f32)>,
    /// In tiles
    pub width: f32,
    /// Bends, or straight lines and corners
    pub round: bool,
    /// Kinds of plain ground (see `Lessons`): the road and what surrounds it
    pub road: u8,
    pub ground: u8,
    /// Item panels and coins
    pub items: bool,
    /// Holes, bushes, puddles... laid here and there
    pub scatter: bool,
    /// Zippers, jumps... on the road: share of the lap, place across from -1 to 1
    pub extras: Vec<(Effect, f32, f32)>,
}

/// Kinds of ground of a theme that can be a road, and that can surround it; the most usual ones first.
pub fn grounds(rom: &Rom, id: u8, les: &Lessons) -> Result<(Vec<u8>, Vec<u8>), String> {
    let th = theme::load(rom, id, id)?;
    let mut count: HashMap<u8, usize> = HashMap::new();
    let mut joined: HashMap<u8, usize> = HashMap::new();
    for n in (0..rom.tables.tracks).filter(|&n| !rom.is_battle(n) && rom.data[rom.tables.track_themes + n] == id) {
        let level = rom.track(n)?;
        for t in &level.map {
            *count.entry(th.surface[*t as usize]).or_default() += 1;
        }
        // Where the karts start, the ground is the road.
        for (x, y) in level.route.starts.karts() {
            for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                if let Some(k) = level.tile(x / 8 + dx, y / 8 + dy).and_then(|t| les.kind(t)) {
                    *joined.entry(k).or_default() += 1;
                }
            }
        }
    }
    let usual = |k: &u8| std::cmp::Reverse((joined.get(k).copied().unwrap_or(0), count.get(k).copied().unwrap_or(0)));
    let mut roads: Vec<u8> = les.kinds().into_iter().filter(|&k| theme::is_road(k)).collect();
    roads.sort_by_key(usual);
    let mut around: Vec<u8> = les.kinds().into_iter().filter(|&k| !theme::is_wall(k) && roads.first().is_some_and(|&r| r != k && les.meet(r, k))).collect();
    around.sort_by_key(|k| std::cmp::Reverse(count.get(k).copied().unwrap_or(0)));
    Ok((roads, around))
}

impl Plan {
    /// The road of an existing track, from the path of its computer karts
    pub fn follow(route: &Route, road: u8, ground: u8) -> Plan {
        let all: Vec<(f32, f32)> = route.areas.iter().map(|a| (a.target.0 as f32, a.target.1 as f32)).collect();
        // Few points: those that are far from the line between the others
        fn simple(p: &[(f32, f32)], out: &mut Vec<(f32, f32)>) {
            let (Some(&a), Some(&b)) = (p.first(), p.last()) else { return };
            let long = distance(a, b).max(0.01);
            let off = |q: (f32, f32)| ((b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0)).abs() / long;
            match (1..p.len().max(1) - 1).max_by(|&i, &j| off(p[i]).total_cmp(&off(p[j]))) {
                Some(i) if off(p[i]) > 3.0 => {
                    simple(&p[..=i], out);
                    simple(&p[i..], out);
                }
                _ => out.push(a),
            }
        }
        let mut points = vec![];
        if all.len() > 3 {
            // From two far points: the line is closed.
            let half = all.len() / 2;
            simple(&all[..=half], &mut points);
            let back: Vec<_> = all[half..].iter().chain(&all[..1]).copied().collect();
            simple(&back, &mut points);
        }
        Plan { points, width: 11.0, round: true, road, ground, items: true, scatter: true, extras: vec![] }
    }
    /// A simple loop, to begin with. The game only has straight walls in some themes.
    pub fn simple(theme: u8, road: u8, ground: u8) -> Plan {
        if matches!(theme, 0x00 | 0x0c | 0x10 | 0x18) {
            let points = vec![(20., 108.), (20., 20.), (108., 20.), (108., 108.)];
            return Plan { points, width: if theme == 0 { 16.0 } else { 12.0 }, round: false, road, ground, items: true, scatter: true, extras: vec![] };
        }
        let points = vec![(20., 92.), (20., 40.), (40., 18.), (88., 18.), (108., 40.), (108., 90.), (88., 110.), (40., 110.)];
        Plan { points, width: 11.0, round: true, road, ground, items: true, scatter: true, extras: vec![] }
    }
}

/// The middle of the road, every half tile or so
pub fn line(plan: &Plan) -> Vec<(f32, f32)> {
    let p = &plan.points;
    let n = p.len();
    let mut out: Vec<(f32, f32)> = vec![];
    for i in 0..n {
        let at = |k: usize| p[(i + n + k - 1) % n];
        let (a, b, c, d) = (at(0), at(1), at(2), at(3));
        let long = ((c.0 - b.0).powi(2) + (c.1 - b.1).powi(2)).sqrt();
        let steps = (long * 4.0).ceil().max(1.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            out.push(if plan.round { spline([a, b, c, d], t) } else { (b.0 + (c.0 - b.0) * t, b.1 + (c.1 - b.1) * t) });
        }
    }
    if n < 3 { out } else { even(&out, 0.5) }
}

/// Centripetal Catmull-Rom spline: goes through the points, without loops
fn spline([a, b, c, d]: [(f32, f32); 4], t: f32) -> (f32, f32) {
    let gap = |p: (f32, f32), q: (f32, f32)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).powf(0.25).max(0.01);
    let (t1, t2, t3) = (gap(a, b), gap(a, b) + gap(b, c), gap(a, b) + gap(b, c) + gap(c, d));
    let t = t1 + (t2 - t1) * t;
    let mix = |p: (f32, f32), q: (f32, f32), u: f32, v: f32| {
        let k = (t - u) / (v - u);
        (p.0 + (q.0 - p.0) * k, p.1 + (q.1 - p.1) * k)
    };
    let (x, y, z) = (mix(a, b, 0.0, t1), mix(b, c, t1, t2), mix(c, d, t2, t3));
    let (x, y) = (mix(x, y, 0.0, t2), mix(y, z, t1, t3));
    mix(x, y, t1, t2)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The same closed line, with points at regular intervals of about `step`
fn even(line: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    let n = line.len();
    let total: f32 = (0..n).map(|i| distance(line[i], line[(i + 1) % n])).sum();
    let count = (total / step).round().max(8.0) as usize;
    let step = total / count as f32;
    let (mut out, mut i, mut done) = (vec![], 0, 0.0);
    for k in 0..count {
        let want = k as f32 * step;
        let mut long = distance(line[i], line[(i + 1) % n]);
        while done + long < want && i + 1 < n {
            done += long;
            i += 1;
            long = distance(line[i], line[(i + 1) % n]);
        }
        let t = if long > 0.0 { ((want - done) / long).clamp(0.0, 1.0) } else { 0.0 };
        let (a, b) = (line[i], line[(i + 1) % n]);
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    out
}

/// Where the race starts: the line, turned round if needed, begins just after the finish line, and goes up.
fn start_at(mut line: Vec<(f32, f32)>) -> Result<Vec<(f32, f32)>, String> {
    let n = line.len();
    // Longest stretch that stays in a corridor of 1.5 tiles
    let longest = |line: &[(f32, f32)]| {
        let mut best = (0.0f32, 0, 0);
        for i in 0..n {
            let (mut lo, mut hi, mut k) = (line[i].0, line[i].0, 0);
            while k < n - 1 {
                let (p, q) = (line[(i + k) % n], line[(i + k + 1) % n]);
                (lo, hi) = (lo.min(q.0), hi.max(q.0));
                if q.1 >= p.1 || hi - lo > 1.5 {
                    break;
                }
                k += 1;
            }
            let long = line[i].1 - line[(i + k) % n].1;
            if long > best.0 {
                best = (long, i, k);
            }
        }
        best
    };
    let up = longest(&line);
    let back: Vec<_> = line.iter().rev().copied().collect();
    let down = longest(&back);
    let mut best = up;
    // The direction drawn is kept if it can be.
    if up.0 < GRID + AHEAD && down.0 > up.0 {
        line = back;
        best = down;
    }
    let (long, first, _) = best;
    if long < GRID + AHEAD {
        return Err(format!("The karts start one behind the other, facing up: a straight vertical part of {} tiles is needed. The longest one has {}.", (GRID + AHEAD) as i32, long as i32));
    }
    // The grid is in the middle of what is left.
    let below = GRID + (long - GRID - AHEAD) / 2.0;
    let mut k = first;
    while line[first].1 - line[k % n].1 < below {
        k += 1;
    }
    line.rotate_left(k % n);
    Ok(line)
}

/// Where two parts of the road touch each other: between the two closest places.
/// The two sides of a sharp bend may do so: the inside of the bend becomes road, and nobody gains much there.
fn crossing(line: &[(f32, f32)], plan: &Plan) -> Option<(f32, f32)> {
    let n = line.len();
    let least = plan.width * 1.7 + 2.0;
    let apart = (if plan.round { (plan.width * SHARP).min(SHARP_MOST).max(least) } else { least } * 2.0) as usize;
    let pairs = (0..n).flat_map(|i| (i + apart..n).filter(move |&j| i + n - j > apart).map(move |j| (line[i], line[j])));
    let (d, p, q) = pairs.map(|(p, q)| (distance(p, q), p, q)).min_by(|a, b| a.0.total_cmp(&b.0))?;
    (d < plan.width + 2.0).then_some(((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0))
}

/// Why a track cannot be drawn, and where
#[derive(Clone, PartialEq, Debug)]
pub struct Trouble {
    pub text: String,
    pub place: Option<(f32, f32)>,
}
impl From<String> for Trouble {
    fn from(text: String) -> Trouble {
        Trouble { text, place: None }
    }
}

/// Whether the track goes round without touching itself or the edge, and has a place for the starts.
pub fn check(plan: &Plan) -> Result<(), Trouble> {
    prepare(plan).map(|_| ())
}

/// Tiles that the road will cover, as far as the borders allow
pub fn footprint(plan: &Plan) -> Vec<bool> {
    let plan = snap(plan);
    let mut out = vec![false; SIZE * SIZE];
    let half = plan.width / 2.0;
    for p in line(&plan) {
        let span = |v: f32| ((v - half - 1.0).max(0.0) as i32)..((v + half + 1.0).min(N as f32) as i32);
        for (x, y) in span(p.1).flat_map(|y| span(p.0).map(move |x| (x, y))) {
            let c = (x as f32 + 0.5, y as f32 + 0.5);
            let away = if plan.round { distance(p, c) } else { (p.0 - c.0).abs().max((p.1 - c.1).abs()) };
            out[(y * N + x) as usize] |= away < half;
        }
    }
    if plan.round { filled(&out) } else { out }
}

/// Between the two sides of a sharp bend, the ground ends in a point that no border can follow: it becomes road
/// wherever a disc of ground does not fit.
fn filled(road: &[bool]) -> Vec<bool> {
    const R: i32 = 3;
    let disc: Vec<(i32, i32)> = (-R..=R).flat_map(|y| (-R..=R).map(move |x| (x, y))).filter(|(x, y)| x * x + y * y <= R * R + 1).collect();
    // The edge of the map does not count.
    let around = |i: usize| {
        let (x, y) = (i as i32 % N, i as i32 / N);
        disc.iter().map(move |d| (x + d.0, y + d.1)).filter(|p| (0..N).contains(&p.0) && (0..N).contains(&p.1)).map(|p| (p.1 * N + p.0) as usize)
    };
    let mut out = vec![true; road.len()];
    for i in (0..road.len()).filter(|&i| around(i).all(|j| !road[j])) {
        around(i).for_each(|j| out[j] = false);
    }
    out
}

/// Straight roads: their edges must suit the blocks of the theme, which go by two.
pub fn snap(plan: &Plan) -> Plan {
    let four = |v: f32| (v / 4.0).round() * 4.0;
    let points = plan.points.iter().map(|p| if plan.round { *p } else { (four(p.0), four(p.1)) }).collect();
    Plan { points, width: if plan.round { plan.width } else { four(plan.width).max(8.0) }, ..plan.clone() }
}

fn prepare(plan: &Plan) -> Result<Vec<(f32, f32)>, Trouble> {
    let plan = &snap(plan);
    if plan.points.len() < 3 {
        return Err("Three points at least are needed.".to_string().into());
    }
    let path = line(plan);
    let edge = plan.width / 2.0 + 3.0;
    if let Some(p) = path.iter().find(|p| p.0 < edge || p.1 < edge || p.0 > N as f32 - edge || p.1 > N as f32 - edge) {
        return Err(Trouble { text: "The road is too close to the edge of the map, at the red circle.".into(), place: Some(*p) });
    }
    let path = start_at(path)?;
    if let Some(p) = crossing(&path, plan) {
        return Err(Trouble { text: "Two parts of the road touch each other at the red circle. Move them apart, or make the road narrower.".into(), place: Some(p) });
    }
    Ok(path)
}

/// Draw the track in a level, which keeps its theme and background. Also returns the places to finish by hand.
pub fn draw(rom: &Rom, kit: &Kit, level: &Level, plan: &Plan) -> Result<(Level, Vec<(i32, i32)>), String> {
    if level.theme == RAINBOW {
        return Err("The stripes of Rainbow Road follow the road: this theme can only be drawn by hand.".into());
    }
    let path = prepare(plan).map_err(|t| t.text)?;
    let plan = &snap(plan);
    let th = theme::load(rom, level.theme, level.theme)?;
    let les = Lessons::load(rom, level.theme, &th)?;
    let tile = |kind: u8, i: usize| les.texture(kind, i % SIZE, i / SIZE).ok_or("This kind of ground does not exist in the theme.");
    // Distance to the middle of the road
    let half = plan.width / 2.0;
    let away: Vec<f32> = (0..SIZE * SIZE)
        .map(|i| {
            let c = ((i % SIZE) as f32 + 0.5, (i / SIZE) as f32 + 0.5);
            let to = |p: &(f32, f32)| if plan.round { distance(*p, c) } else { (p.0 - c.0).abs().max((p.1 - c.1).abs()) };
            path.iter().map(to).fold(f32::MAX, f32::min)
        })
        .collect();
    let mut map = vec![0; SIZE * SIZE];
    let road = footprint(plan);
    for i in 0..map.len() {
        map[i] = tile(if road[i] { plan.road } else { plan.ground }, i)?;
    }
    let mut out = level.clone();
    let mut failed = vec![];
    if level.theme == BEACH {
        // Deep water beyond the shallow one
        for i in 0..map.len() {
            map[i] = if away[i] < half + 3.0 { 0x17 } else if away[i] < half + 9.0 { 0x07 } else { 0x00 };
        }
        let c = coast::solve(rom, &th, &map)?;
        failed.extend(c.failed);
        out.map = c.map;
    } else {
        let b = les.draw(&map, &|_| false);
        out.map = b.map;
        failed.extend(b.failed);
        // A wall round the map, unless the karts fall there
        let walls = (0xf0..=0xf3).all(|t: u8| les.kind(t).is_some());
        if walls && !theme::is_fall(plan.ground) && les.meet(plan.ground, th.surface[0xf0]) {
            for i in 0..SIZE * SIZE {
                let (x, y) = (i % SIZE, i / SIZE);
                if x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1 {
                    out.map[i] = 0xf0 + ((x + y) / 7 % 4) as u8;
                }
            }
        }
    }

    let base = base_of(rom, level.theme)?;
    place_start(&mut out, &base, &les, &th, &path, plan);
    out.route = Route { areas: areas(&path, plan.width, plan.ground == VOID, out.route.finish.unwrap())?, starts: out.route.starts, finish: out.route.finish };
    out.items.clear();
    for &(effect, share, across) in &plan.extras {
        lay_extra(&mut out, &les, kit, &path, plan, effect, share, across);
    }
    if plan.items {
        lay_items(rom, &mut out, &th, kit, &path, plan);
    }
    if plan.scatter {
        scatter(&mut out, kit, &away, plan, &th);
    }
    Ok((out, failed))
}

/// First race track of the game with this theme
pub fn base_of(rom: &Rom, id: u8) -> Result<Level, String> {
    let n = (0..rom.tables.tracks).find(|&n| !rom.is_battle(n) && rom.data[rom.tables.track_themes + n] == id);
    rom.track(n.ok_or("No race track of the game has this theme.")?)
}

/// Finish line, starts, and their marks on the ground, copied from those of the game.
fn place_start(out: &mut Level, base: &Level, les: &Lessons, th: &Theme, path: &[(f32, f32)], plan: &Plan) {
    let row = path[0].1.round() as i32;
    let n = path.len();
    // The middle of the grid
    let grid: Vec<f32> = (0..n).map(|k| path[n - 1 - k]).take_while(|p| p.1 < row as f32 + GRID).map(|p| p.0).collect();
    let cx = grid.iter().sum::<f32>() / grid.len().max(1) as f32;
    let side = 2.0f32.min(plan.width / 4.0);
    let turn = |v: f32| (v * 8.0).round() as i16;
    out.route.starts = Starts::Race { x: turn(cx - side), y: (row * 8 + 32) as i16, side: turn(2.0 * side) };
    let x0 = ((cx - plan.width / 2.0 - 5.0).max(0.0) / 2.0) as i32;
    let x1 = ((cx + plan.width / 2.0 + 5.0).min(N as f32 - 1.0) / 2.0) as i32;
    let y0 = (row / 2 - 2).max(0);
    out.route.finish = Some(Finish { line: (row * 8) as u16, x: x0 as u8, y: y0 as u8, w: (x1 - x0 + 1) as u8, h: 6.min(CELLS as i32 - y0) as u8 });

    let (Some(f), Some(first)) = (base.route.finish, base.route.starts.karts().first().copied()) else { return };
    let line_row = f.line as i32 / 8 - 1;
    // The line is a tile repeated across the road.
    let mark = base.tile(first.0 / 8, line_row).filter(|&t| les.kind(t).is_none_or(|_| base.tile(first.0 / 8, line_row + 1) != Some(t)));
    let is_road = |l: &Level, x: i32, y: i32| l.tile(x, y).and_then(|t| les.kind(t)) == Some(plan.road);
    if let Some(t) = mark {
        for x in 0..N {
            // On the beach, wet sand too
            let wet = out.theme == BEACH && out.tile(x, row - 1).is_some_and(|t| theme::is_road(th.surface[t as usize]));
            if (wet || is_road(out, x, row - 1)) && (x as f32 - cx).abs() < plan.width {
                out.map[((row - 1) * N + x) as usize] = t;
            }
        }
    }
    // Place of each kart: four tiles in a row, the most usual ones
    let mut found: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for (x, y) in base.route.starts.karts() {
        for (dx, dy) in (-6..=3).flat_map(|a| (-2..=2).map(move |b| (a, b))) {
            let at = |k: i32| base.tile(x / 8 + dx + k, y / 8 + dy);
            let Some(t) = at(0).and_then(|a| Some([a, at(1)?, at(2)?, at(3)?])) else { continue };
            let sign = |t: Option<u8>| t.is_some_and(|t| les.kind(t).is_none() && t < 0xc0 && les.texture(plan.road, 0, 0) != Some(t));
            let g = les.texture(plan.road, 0, 0).unwrap_or(0);
            let fits = (0..3).all(|k| les.joins([g, g, t[k], t[k + 1]]) && les.joins([t[k], t[k + 1], g, g])) && les.joins([g, g, g, t[0]]) && les.joins([g, g, t[3], g]);
            if t.iter().all(|&t| sign(Some(t))) && fits {
                *found.entry(t).or_default() += 1;
            }
        }
    }
    if let Some((t, _)) = found.into_iter().max_by_key(|f| f.1) {
        for (x, y) in out.route.starts.karts() {
            let (x, y) = (x / 8 - 2, y / 8 - 2);
            if (0..4).all(|k| is_road(out, x + k, y)) {
                (0..4).for_each(|k| out.map[(y * N + x + k) as usize] = t[k as usize]);
            }
        }
    }
}

/// Path of the computer karts: rectangles along the road, from the finish line.
fn areas(path: &[(f32, f32)], width: f32, danger: bool, finish: Finish) -> Result<Vec<Area>, String> {
    let n = path.len();
    let cells = CELLS as i32;
    // The nearest point of the line for each cell on the road or beside it
    let near: Vec<Option<usize>> = (0..CELLS * CELLS)
        .map(|i| {
            let c = ((i % CELLS) as f32 * 2.0 + 1.0, (i / CELLS) as f32 * 2.0 + 1.0);
            let best = (0..n).map(|k| (distance(path[k], c), k)).min_by(|a, b| a.0.total_cmp(&b.0))?;
            (best.0 < width / 2.0 + 1.5).then_some(best.1)
        })
        .collect();
    let heading = |k: usize| {
        let (a, b) = (path[(k + n - 2) % n], path[(k + 2) % n]);
        (b.1 - a.1).atan2(b.0 - a.0)
    };
    // How much the road turns between two points, in degrees
    let bend = |a: usize, b: usize| {
        let turn = |k: usize| {
            let d = heading((k + 1) % n) - heading(k % n);
            (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
        };
        let mut sum = 0.0f32;
        let mut most = 0.0f32;
        for k in a..b {
            sum += turn(k);
            most = most.max(sum.abs());
        }
        most.to_degrees()
    };
    // Short parts in the bends, long ones on the straights. Points are half a tile apart.
    let mut cuts = vec![0];
    while *cuts.last().unwrap() < n {
        let from = *cuts.last().unwrap();
        let mut to = (from + 28).min(n);
        while to > from + 10 && bend(from, to) > 35.0 {
            to -= 2;
        }
        cuts.push(if n - to < 8 { n } else { to });
    }
    let line = finish.line as i32 / 16;
    let make = |cuts: &[usize]| {
        let count = cuts.len() - 1;
        let part = |k: usize| cuts.partition_point(|&c| c <= k) - 1;
        let label: Vec<Option<usize>> = near.iter().map(|k| k.map(part)).collect();
        let far = |a: usize, b: usize| { let d = a.abs_diff(b); d.min(count - d) > 1 };
        let mut out = vec![];
        let mut split = BTreeSet::new();
        for i in 0..count {
            let mine: Vec<(i32, i32)> = (0..label.len()).filter(|&c| label[c] == Some(i)).map(|c| (c as i32 % cells, c as i32 / cells)).collect();
            if mine.is_empty() {
                continue;
            }
            let mut r = mine.iter().fold((cells, cells, -1, -1), |r, c| (r.0.min(c.0), r.1.min(c.1), r.2.max(c.0), r.3.max(c.1)));
            // The numbers start again at the finish line.
            if i == 0 {
                r.3 = r.3.min(line - 1);
            }
            if i == count - 1 {
                r.1 = r.1.max(line);
            }
            let clean = |r: (i32, i32, i32, i32)| (r.1..=r.3).all(|y| (r.0..=r.2).all(|x| label[(y * cells + x) as usize].is_none_or(|l| !far(l, i))));
            if !clean(r) && cuts[i + 1] - cuts[i] > 6 {
                split.insert(i);
            }
            // Room for the karts that leave the road
            for _ in 0..2 {
                for side in 0..4 {
                    let mut wider = r;
                    match side {
                        0 => wider.0 -= 1,
                        1 => wider.1 -= 1,
                        2 => wider.2 += 1,
                        _ => wider.3 += 1,
                    }
                    let inside = wider.0 >= 0 && wider.1 >= 0 && wider.2 < cells && wider.3 < cells;
                    let own = |x: i32, y: i32| label[(y * cells + x) as usize].is_none_or(|l| l == i) && !(i == 0 && y >= line) && !(i == count - 1 && y < line);
                    if inside && (wider.1..=wider.3).all(|y| (wider.0..=wider.2).all(|x| (r.0..=r.2).contains(&x) && (r.1..=r.3).contains(&y) || own(x, y))) {
                        r = wider;
                    }
                }
            }
            // Towards the next part, beyond its beginning
            let k = (cuts[i + 1] + 7) % n;
            let mut goal = path[k];
            if danger {
                // On the inside of the bends: the karts slide outwards.
                let (a, b) = (path[(k + n - 24) % n], path[(k + 24) % n]);
                let (x, y) = ((a.0 + b.0) / 2.0 - goal.0, (a.1 + b.1) / 2.0 - goal.1);
                let long = (x * x + y * y).sqrt();
                let shift = long.min(width / 4.0) / long.max(0.01);
                goal = (goal.0 + x * shift, goal.1 + y * shift);
            }
            let turn = bend(cuts[i], cuts[i + 1] + 20);
            let speed = if turn < 25.0 { 3 } else if turn < 55.0 { 2 } else if turn < 95.0 { 1 } else { 0 };
            // Nothing stops the karts at the edge.
            let speed = if danger && speed < 3 { speed.min(1) } else { speed };
            if r.2 >= r.0 && r.3 >= r.1 {
                out.push(Area { shape: Shape::Rectangle, x: r.0 as u8, y: r.1 as u8, w: (r.2 - r.0 + 1) as u8, h: (r.3 - r.1 + 1) as u8, target: (goal.0 as u8, goal.1 as u8), speed, crossing: false });
            }
        }
        (out, split)
    };
    let mut turns = 0;
    loop {
        turns += 1;
        let (out, split) = make(&cuts);
        if turns > 6 || split.is_empty() || cuts.len() + split.len() > crate::route::MAX_AREAS {
            return finish_areas(out);
        }
        let mut next = vec![];
        for i in 0..cuts.len() {
            next.push(cuts[i]);
            if split.contains(&i) {
                next.push((cuts[i] + cuts[i + 1]) / 2);
            }
        }
        cuts = next;
    }
}

fn finish_areas(out: Vec<Area>) -> Result<Vec<Area>, String> {
    if out.is_empty() || out.len() > crate::route::MAX_AREAS { Err("The path of the computer karts is too long.".into()) } else { Ok(out) }
}

/// Something drawn on the road, turned the right way if the game has it. The game leaves its own items out in time
/// trial: here it is in the map.
#[allow(clippy::too_many_arguments)]
fn lay_extra(out: &mut Level, les: &Lessons, kit: &Kit, path: &[(f32, f32)], plan: &Plan, effect: Effect, share: f32, across: f32) {
    let n = path.len();
    let around = (0..n / 20).flat_map(|d| [d, n - d]).map(|d| ((share * n as f32) as usize + d) % n);
    for k in around {
        let (a, b, c) = (path[(k + n - 4) % n], path[k], path[(k + 4) % n]);
        let long = distance(a, c).max(0.01);
        let (dx, dy) = ((c.0 - a.0) / long, (c.1 - a.1) / long);
        let place = (b.0 - dy * across * plan.width / 2.0, b.1 + dx * across * plan.width / 2.0);
        let upright = dy.abs() > dx.abs();
        let mut list: Vec<_> = kit.elements.iter().filter(|e| e.effect == effect && e.can_be_drawn() && (e.w as f32) < plan.width && (e.h as f32) < plan.width).collect();
        // Across the road first
        list.sort_by_key(|e| std::cmp::Reverse(if upright { (e.w >= e.h, e.w * 4 / e.h) } else { (e.h >= e.w, e.h * 4 / e.w) }));
        for e in list {
            let (x, y) = ((place.0 - e.w as f32 / 2.0).round() as i32, (place.1 - e.h as f32 / 2.0).round() as i32);
            let spots: Vec<(i32, i32)> = (0..e.cells.len() as i32).map(|i| (x + i % e.w as i32, y + i / e.w as i32)).collect();
            if spots.iter().all(|&(x, y)| out.tile(x, y).and_then(|t| les.kind(t)) == Some(plan.road)) {
                for (t, (x, y)) in e.cells.iter().zip(spots) {
                    if let Some(t) = t {
                        out.map[(y * N + x) as usize] = *t;
                    }
                }
                return;
            }
        }
    }
}

/// Item panels and coins across the road, and some oil. Nothing near the start.
fn lay_items(rom: &Rom, out: &mut Level, th: &Theme, kit: &Kit, path: &[(f32, f32)], plan: &Plan) {
    let n = path.len();
    // (along the road, from 0 to 1, across it, in tiles) -> tile
    let at = |k: usize, across: f32| {
        let (a, b, c) = (path[(k + n - 3) % n], path[k % n], path[(k + 3) % n]);
        let long = distance(a, c).max(0.01);
        let (x, y) = ((c.0 - a.0) / long, (c.1 - a.1) / long);
        (b.0 - y * across, b.1 + x * across)
    };
    let straight = |k: usize| {
        let (a, b, c) = (path[(k + n - 12) % n], path[k % n], path[(k + 12) % n]);
        distance(a, b) + distance(b, c) - distance(a, c)
    };
    // The straightest place near a share of the lap
    let place = |share: f32| {
        let (from, to) = (((share - 0.05) * n as f32) as usize, ((share + 0.05) * n as f32) as usize);
        (from..to).min_by(|a, b| straight(*a).total_cmp(&straight(*b))).unwrap_or(from)
    };
    let mut put = |code: u8, (x, y): (f32, f32)| {
        let (w, h, _) = rom.pattern(code);
        let (x, y) = ((x - w as f32 / 2.0).round() as i32, (y - h as f32 / 2.0).round() as i32);
        let free = |x: i32, y: i32| out.tile(x, y).is_some_and(|t| th.surface[t as usize] == plan.road);
        let apart = out.items.iter().all(|i| {
            let (iw, ih, _) = rom.pattern(i.code);
            x + w as i32 <= i.x as i32 || i.x as i32 + iw as i32 <= x || y + h as i32 <= i.y as i32 || i.y as i32 + ih as i32 <= y
        });
        if out.items.len() < crate::level::MAX_ITEMS && apart && (0..w * h).all(|i| free(x + (i % w) as i32, y + (i / w) as i32)) {
            out.items.push(Item { code, x: x as u8, y: y as u8 });
        }
    };
    let code = |effect: Effect, panel: bool| kit.elements.iter().find(|e| e.effect == effect && e.item.is_some_and(|c| (c < 8) == panel)).and_then(|e| e.item);
    let (panel, coin, oil) = (code(Effect::Prize, true), code(Effect::Prize, false), code(Effect::Skid, false));
    let half = plan.width / 2.0 - 1.5;
    for share in [0.2, 0.62] {
        let k = place(share);
        for row in 0..2 {
            let mut across = -half + 1.5 * row as f32;
            while across <= half {
                if let Some(c) = panel {
                    put(c, at(k + 9 * row, across));
                }
                across += 3.4;
            }
        }
    }
    for (i, share) in [0.1, 0.34, 0.48, 0.78].into_iter().enumerate() {
        let k = place(share);
        for j in 0..4 {
            if let Some(c) = coin {
                put(c, at(k + 6 * j, if i % 2 == 0 { half * 0.5 } else { -half * 0.5 }));
            }
        }
    }
    for (share, across) in [(0.4, 0.3), (0.86, -0.4)] {
        if let Some(c) = oil {
            put(c, at((share * n as f32) as usize, across * half));
        }
    }
}

/// Small things of the theme on the ground around the road, always at the same places for the same track
fn scatter(out: &mut Level, kit: &Kit, away: &[f32], plan: &Plan, th: &Theme) {
    let small = |e: &&crate::elements::Element| {
        e.ground.is_some_and(|g| th.surface[g as usize] == plan.ground) && e.w <= 6 && e.h <= 6 && matches!(e.effect, Effect::Decoration | Effect::Slow | Effect::Bump) && e.cells.iter().flatten().all(|&t| t < 0xc0)
    };
    let list: Vec<_> = kit.elements.iter().filter(small).collect();
    if list.is_empty() {
        return;
    }
    let mut seed = plan.points.iter().fold(12345u32, |s, p| s.wrapping_mul(31).wrapping_add((p.0 * 7.0 + p.1 * 13.0) as u32));
    let mut random = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as usize % n
    };
    let mut placed = 0;
    for _ in 0..1500 {
        let e = list[random(list.len())];
        let (x, y) = (3 + random(SIZE - 6 - e.w), 3 + random(SIZE - 6 - e.h));
        let g = e.ground.unwrap();
        // Room for one more tile all round
        let free = (0..(e.w + 2) * (e.h + 2)).all(|i| {
            let c = (y - 1 + i / (e.w + 2)) * SIZE + x - 1 + i % (e.w + 2);
            out.map[c] == g && away[c] > plan.width / 2.0 + 2.0
        });
        if free {
            for (i, t) in e.cells.iter().enumerate() {
                if let Some(t) = t {
                    out.map[(y + i / e.w) * SIZE + x + i % e.w] = *t;
                }
            }
            placed += 1;
            if placed == 70 {
                break;
            }
        }
    }
}
