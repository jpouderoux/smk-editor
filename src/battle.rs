//! Battle arenas added to the game (see `extra`): places of the rescues and of the gates found from the drawing,
//! checks, and arenas that come with the editor.
use crate::arena::Gate;
use crate::background::{self, Sky};
use crate::borders::Lessons;
use crate::circuit;
use crate::coast;
use crate::elements::{self, Effect};
use crate::extra::{Extra, GATES_MAX};
use crate::gallery;
use crate::level::{Issue, Item, Level, SIZE};
use crate::rom::Rom;
use crate::route::{Area, CELLS, MAX_AREAS, Route, Shape, Starts};
use crate::theme::{self, BEACH, Theme};

/// Smallest set of gates in the game
pub const GATES_MIN: usize = 8;
/// The Shine stands in the middle (tiles).
pub const SHINE: (i32, i32) = (64, 64);
const N: i32 = SIZE as i32;

/// Whether the 2 x 2 tiles around a point, given by its lower right tile, are ground to drive on
fn is_safe(level: &Level, th: &Theme, (x, y): (i32, i32)) -> bool {
    (0..4).all(|i| level.tile(x - 1 + i % 2, y - 1 + i / 2).is_some_and(|t| theme::is_road(th.surface[t as usize])))
}

/// Places with nothing but ground to drive on up to `reach` tiles around, far from the panels
fn clear_places(level: &Level, th: &Theme, reach: i32) -> Vec<(i32, i32)> {
    let clear = |x: i32, y: i32| {
        (y - reach..y + reach).all(|b| (x - reach..x + reach).all(|a| level.tile(a, b).is_some_and(|t| theme::is_road(th.surface[t as usize]))))
    };
    (reach..N - reach).flat_map(|y| (reach..N - reach).map(move |x| (x, y))).filter(|&(x, y)| x % 2 == 0 && y % 2 == 0 && clear(x, y)).collect()
}
fn apart(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)
}

/// Areas of the map, each with the nearest place where Lakitu can put a kart down. `None` without any such place.
pub fn rescues(level: &Level, th: &Theme) -> Option<Vec<Area>> {
    let places = [4, 3, 2, 1].into_iter().map(|r| clear_places(level, th, r)).find(|p| !p.is_empty())?;
    const SIDE: usize = 8;
    let drop = |x: usize, y: usize| {
        let middle = ((2 * x + SIDE) as i32, (2 * y + SIDE) as i32);
        *places.iter().min_by_key(|&&p| apart(p, middle)).unwrap()
    };
    Some((0..CELLS).step_by(SIDE).flat_map(|y| (0..CELLS).step_by(SIDE).map(move |x| (x, y))).map(|(x, y)| {
        let (a, b) = drop(x, y);
        Area { shape: Shape::Rectangle, x: x as u8, y: y as u8, w: SIDE as u8, h: SIDE as u8, target: (a as u8, b as u8), speed: 3, crossing: false }
    }).collect())
}

/// Two sets of gates spread over the arena; fewer than [`GATES_MIN`] if there is not enough room.
pub fn gates(level: &Level, th: &Theme) -> [Vec<Gate>; 2] {
    let map: Vec<(i32, i32)> = clear_places(level, th, 3).into_iter().filter(|&p| level.items.iter().all(|i| apart(p, (i.x as i32 + 1, i.y as i32 + 1)) > 9)).collect();
    [0usize, 1].map(|k| {
        // Begin in the middle, or in a corner; then always as far as possible from the others.
        let from = [(N / 2, N / 2), (0, 0)][k];
        let mut set: Vec<(i32, i32)> = map.iter().copied().min_by_key(|&p| apart(p, from)).into_iter().collect();
        while set.len() < 11 {
            let away = |p: (i32, i32)| set.iter().map(|&s| apart(s, p)).min().unwrap_or(0);
            match map.iter().copied().max_by_key(|&p| away(p)).filter(|&p| away(p) >= 36) {
                Some(p) => set.push(p),
                None => break,
            }
        }
        // Next ones far away from each other, and turned in all directions
        let n = set.len();
        (0..n).map(|i| i * 4 % 11).filter(|&i| i < n).enumerate().map(|(i, j)| {
            let (x, y) = set[j];
            Gate { x: 8 * x as u16, y: 8 * y as u16, angle: ((3 * i + 2 * k) as u16 % 8).wrapping_mul(0x2000) }
        }).collect()
    })
}

/// Problems of an added arena
pub fn check(level: &Level, gates: &[Vec<Gate>; 2], rom: &Rom, th: &Theme) -> Vec<Issue> {
    let mut out = crate::level::check(level, rom, th);
    let safe = |p: (i32, i32)| is_safe(level, th, p);
    for (i, (x, y)) in level.route.starts.karts().into_iter().map(|s| (s.0 / 8, s.1 / 8)).enumerate() {
        if !safe((x, y)) {
            out.push(Issue::error(format!("The start of player {} is not on the ground", i + 1), Some((x, y))));
        }
    }
    if !level.items.iter().any(|i| i.is_panel()) {
        out.push(Issue::warning("No item panel", None));
    }
    if rom.kind.is_deluxe() {
        if !safe(SHINE) {
            out.push(Issue::error("The centre (Shine Thief) is not on the ground", Some(SHINE)));
        }
        for (k, set) in gates.iter().enumerate() {
            let (n, name) = (set.len(), ["A", "B"][k]);
            if !(GATES_MIN..=GATES_MAX).contains(&n) {
                out.push(Issue::error(format!("Gate set {name}: {n} gates, {GATES_MIN} to {GATES_MAX} needed"), None));
            }
            for (i, g) in set.iter().enumerate() {
                let at = (g.x as i32 / 8, g.y as i32 / 8);
                if !safe(at) {
                    out.push(Issue::warning(format!("Gate {name}{} is not on the ground", i + 1), Some(at)));
                }
            }
        }
    }
    let areas = &level.route.areas;
    if areas.is_empty() || areas.len() > MAX_AREAS {
        out.push(Issue::error(format!("{} rescue areas: 1 to {MAX_AREAS} are needed", areas.len()), None));
        return out;
    }
    let surface = |x: i32, y: i32| level.tile(x, y).map(|t| th.surface[t as usize]);
    let falls = |i: usize| {
        let (x, y) = ((i % CELLS * 2) as i32, (i / CELLS * 2) as i32);
        (0..4).any(|k| surface(x + k % 2, y + k / 2).is_some_and(theme::is_fall))
    };
    let cells = level.route.cells();
    let used: Vec<usize> = (0..cells.len()).filter(|&i| falls(i)).collect();
    if let Some(i) = used.iter().find(|&&i| cells[i] == crate::route::NOWHERE) {
        out.push(Issue::error("A fall outside the rescue areas: Lakitu would not know where to go", Some(((i % CELLS * 2) as i32, (i / CELLS * 2) as i32))));
    }
    for (i, a) in areas.iter().enumerate() {
        let to = (a.target.0 as i32, a.target.1 as i32);
        if !safe(to) && used.iter().any(|&c| cells[c] as usize == i) {
            out.push(Issue::error(format!("Rescue area {}: Lakitu does not put the kart back on the ground", i + 1), Some(to)));
        }
    }
    let edge = (0..N).flat_map(|i| [(i, 0), (i, N - 1), (0, i), (N - 1, i)]);
    let mut edge = edge.filter(|&(x, y)| !surface(x, y).is_some_and(|s| theme::is_wall(s) || theme::is_fall(s)));
    if let Some(p) = edge.next() {
        out.push(Issue::warning("The edge of the map is open: close it with blocks or a fall", Some(p)));
    }
    out
}

/// Part of the drawing, repeated in the four quarters of the map
#[derive(Clone, Copy)]
pub enum Part {
    /// From (x0, y0) to (x1, y1) excluded
    Box(i32, i32, i32, i32),
    /// Centre and radius
    Disc(f32, f32, f32),
}
use Part::{Box as Bx, Disc};

impl Part {
    fn holds(self, x: i32, y: i32) -> bool {
        [(x, y), (N - 1 - x, y), (x, N - 1 - y), (N - 1 - x, N - 1 - y)].into_iter().any(|(x, y)| match self {
            Bx(a, b, c, d) => (a..c).contains(&x) && (b..d).contains(&y),
            Disc(a, b, r) => (x as f32 + 0.5 - a).powi(2) + (y as f32 + 0.5 - b).powi(2) < r * r,
        })
    }
}

#[derive(Clone)]
pub struct Model {
    pub name: &'static str,
    pub theme: u8,
    /// One of `gallery::SKIES`, instead of the landscape of the theme
    pub sky: Option<usize>,
    /// Ground to drive on (true) and holes in it, one over the other
    pub ground: &'static [(bool, Part)],
    pub walls: &'static [Part],
    /// Upper left corners of item panels, in one quarter
    pub panels: &'static [(i32, i32)],
    /// Zippers or jumps, in one quarter
    pub extras: &'static [(Effect, i32, i32)],
}

pub const ARENAS: [Model; 8] = [
    Model { name: "GHOST DECK", theme: 0x00, sky: None,
        ground: &[(true, Bx(20, 20, 64, 64)), (false, Bx(36, 36, 52, 52))],
        walls: &[], panels: &[(26, 26), (40, 26), (26, 40), (54, 32), (32, 54), (55, 55)], extras: &[] },
    Model { name: "MEADOW CROSS", theme: 0x04, sky: None,
        ground: &[(true, Disc(36.0, 36.0, 17.0)), (true, Bx(48, 24, 64, 64)), (true, Bx(24, 48, 64, 64)), (true, Bx(36, 36, 64, 64))],
        walls: &[Bx(44, 44, 52, 46), Bx(44, 46, 46, 52)], panels: &[(34, 26), (26, 34), (36, 36), (56, 30), (30, 56), (54, 50)], extras: &[] },
    Model { name: "LAVA KEEP", theme: 0x0c, sky: None,
        ground: &[(true, Bx(18, 18, 64, 34)), (true, Bx(18, 18, 34, 64)), (true, Bx(46, 46, 64, 64)), (true, Bx(58, 34, 64, 46))],
        walls: &[], panels: &[(24, 24), (34, 22), (22, 34), (54, 27), (27, 54), (50, 50)], extras: &[] },
    Model { name: "CORAL ATOLL", theme: 0x0a, sky: None,
        ground: &[(true, Disc(64.0, 64.0, 42.0)), (false, Disc(64.0, 64.0, 30.0)), (true, Disc(64.0, 64.0, 16.0)), (true, Bx(57, 28, 64, 64)), (true, Bx(28, 57, 64, 64))],
        walls: &[], panels: &[(39, 36), (36, 39), (54, 28), (28, 54), (54, 54), (59, 40)], extras: &[] },
    Model { name: "TURBO STADIUM", theme: 0x02, sky: None,
        ground: &[(true, Bx(20, 20, 64, 64)), (false, Bx(20, 20, 28, 28))],
        walls: &[Bx(34, 34, 48, 36), Bx(34, 36, 36, 48), Bx(48, 48, 56, 50)], panels: &[(30, 26), (26, 30), (40, 40), (58, 38), (38, 58), (58, 26)], extras: &[(Effect::Boost, 26, 54)] },
    Model { name: "FROZEN POND", theme: 0x08, sky: Some(3),
        ground: &[(true, Disc(64.0, 64.0, 46.0)), (false, Disc(44.0, 44.0, 8.0))],
        walls: &[Bx(56, 42, 64, 44), Bx(42, 56, 44, 64)], panels: &[(36, 30), (30, 36), (54, 24), (24, 54), (54, 50), (50, 54)], extras: &[] },
    Model { name: "COCOA CRATER", theme: 0x06, sky: None,
        ground: &[(true, Disc(64.0, 64.0, 48.0)), (false, Disc(34.0, 64.0, 6.0)), (false, Disc(64.0, 34.0, 6.0))],
        walls: &[Bx(46, 46, 54, 48), Bx(46, 48, 48, 54)], panels: &[(38, 32), (32, 38), (52, 24), (24, 52), (52, 52), (42, 42)], extras: &[] },
    Model { name: "MIDNIGHT MAZE", theme: 0x02, sky: Some(1),
        ground: &[(true, Bx(16, 16, 64, 64))],
        walls: &[Bx(26, 26, 54, 28), Bx(26, 28, 28, 54), Bx(38, 38, 40, 64), Bx(40, 38, 54, 40), Bx(50, 50, 52, 58), Bx(52, 50, 58, 52)],
        panels: &[(20, 20), (32, 32), (44, 32), (32, 44), (58, 20), (20, 58), (44, 58)], extras: &[] },
];

/// Ground to draw on, with any scenery. In deep water a kart drifts about ten tiles before its rescue: room is left for it.
pub fn plain(theme: u8) -> Model {
    Model { name: "NEW ARENA", theme, sky: None, ground: &[(true, Bx(18, 18, 64, 64))], walls: &[], panels: &[(30, 30), (54, 30), (30, 54)], extras: &[] }
}

/// Draw one of the arenas. Its landscape stays that of the theme: see `Model::sky`. Also returns the places to finish by hand.
pub fn draw(rom: &Rom, m: &Model) -> Result<(Level, Vec<(i32, i32)>), String> {
    let th = theme::load(rom, m.theme, m.theme)?;
    let les = Lessons::load(rom, m.theme, &th)?;
    let (roads, grounds) = circuit::grounds(rom, m.theme, &les)?;
    let (Some(&road), Some(&around)) = (roads.first(), grounds.first()) else { return Err("this theme has no road".into()) };
    let inside: Vec<bool> = (0..N * N).map(|i| m.ground.iter().fold(false, |now, (on, part)| if part.holds(i % N, i / N) { *on } else { now })).collect();
    let mut failed = vec![];
    // Distance to the ground, in tiles, up to 9
    let away = |i: i32| {
        let (x, y) = (i % N, i / N);
        (0..10).find(|&r| (-r..=r).any(|b| (-r..=r).any(|a| a * a + b * b <= r * r && (0..N).contains(&(x + a)) && (0..N).contains(&(y + b)) && inside[((y + b) * N + x + a) as usize]))).unwrap_or(10)
    };
    let mut map: Vec<u8> = if m.theme == BEACH {
        let map: Vec<u8> = (0..N * N).map(|i| match away(i) { 0..3 => 0x17, 3..6 => 0x07, _ => 0x00 }).collect();
        let c = coast::solve(rom, &th, &map)?;
        failed.extend(c.failed);
        c.map
    } else {
        let tile = |kind: u8, i: usize| les.texture(kind, i % SIZE, i / SIZE).ok_or("This kind of ground does not exist in the theme.");
        let map = (0..SIZE * SIZE).map(|i| tile(if inside[i] { road } else { around }, i)).collect::<Result<Vec<_>, _>>()?;
        let b = les.draw(&map, &|_| false);
        failed.extend(b.failed);
        b.map
    };
    let block = |x: i32, y: i32| 0xf0 + ((x + y) / 7 % 4) as u8;
    if !theme::is_fall(around) && m.theme != BEACH {
        // The karts must not leave the arena.
        for i in 0..N * N {
            let (x, y) = (i % N, i / N);
            if (3..5).contains(&away(i)) || x == 0 || y == 0 || x == N - 1 || y == N - 1 {
                map[i as usize] = block(x, y);
            }
        }
    }
    for i in 0..N * N {
        if m.walls.iter().any(|w| w.holds(i % N, i / N)) {
            map[i as usize] = block(i % N, i / N);
        }
    }
    let mut level = Level { theme: m.theme, background: m.theme, map, items: vec![], route: Route { areas: vec![], starts: Starts::Battle([(512, 632), (512, 392)]), finish: None } };
    let kit = elements::load(rom, m.theme)?;
    for &(effect, x, y) in m.extras {
        let Some(e) = kit.elements.iter().filter(|e| e.effect == effect && e.can_be_drawn()).max_by_key(|e| (e.w == e.h, e.count)) else { continue };
        let (w, h) = (e.w as i32, e.h as i32);
        for (x, y) in crate::doc::Symmetry::Both.images(x, y, w, h) {
            for (i, t) in e.cells.iter().enumerate() {
                if let Some(t) = t {
                    level.map[((y + i as i32 / w) * N + x + i as i32 % w) as usize] = *t;
                }
            }
        }
    }
    for &(x, y) in m.panels {
        for (x, y) in crate::doc::Symmetry::Both.images(x, y, 2, 2) {
            level.items.push(Item { code: (level.items.len() % 4) as u8, x: x as u8, y: y as u8 });
        }
    }
    level.route.areas = rescues(&level, &th).ok_or("no room to put the karts back")?;
    Ok((level, failed))
}

/// Track of the game that an added arena is based on: Battle Map 1, or Battle Course 1
pub const BASE: usize = 22;

/// The arena, ready for the game
pub fn extra(rom: &Rom, m: &Model, slot: usize) -> Result<Extra, String> {
    let level = draw(rom, m)?.0;
    let gates = if rom.kind.is_deluxe() { gates(&level, &theme::load(rom, m.theme, m.theme)?) } else { Default::default() };
    Ok(Extra { name: m.name.into(), slot, base: BASE, obstacles: false, level, gates })
}

/// The added tracks and landscapes of the ROM, and all the ready-made arenas in the first places of the battle menu
pub fn all(rom: &Rom) -> Result<(Vec<Extra>, Vec<Sky>), String> {
    let drawn: Vec<Result<Extra, String>> = std::thread::scope(|s| {
        let work: Vec<_> = ARENAS.iter().enumerate().map(|(i, m)| s.spawn(move || extra(rom, m, i))).collect();
        work.into_iter().map(|w| w.join().unwrap_or_else(|_| Err("an arena could not be drawn".into()))).collect()
    });
    let (mut extras, mut skies) = (rom.extras.clone(), rom.landscapes.clone());
    for (e, m) in drawn.into_iter().zip(&ARENAS) {
        let mut e = e?;
        if let Some(k) = m.sky {
            let sky = gallery::sky(rom, k)?;
            let at = skies.iter().position(|s| *s == sky).unwrap_or(skies.len());
            if at == skies.len() {
                skies.push(sky);
            }
            e.level.background = background::custom(at);
        }
        extras.push(e);
    }
    Ok((extras, skies))
}
