//! What makes a race work around the drawing of the track: path of the computer karts, starts, finish line.
//!
//! The map is divided in areas (cells of 2 x 2 tiles), numbered along the track. A computer kart always
//! heads for the target of the area it stands in; laps and Lakitu's rescues rely on the same areas.
use crate::level::{Issue, Level, SIZE};
use crate::rom::{Kind, Rom};
use crate::theme::{self, Theme};

/// The areas cover a grid of 64 x 64 cells.
pub const CELLS: usize = SIZE / 2;
/// The upper bit of an area number marks the finish line.
pub const MAX_AREAS: usize = 127;
/// Area number of an uncovered cell.
pub const NOWHERE: u8 = 0x7f;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Rectangle,
    /// Right-angled triangles, by the corner of the right angle
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

impl Shape {
    pub const ALL: [(Shape, &'static str); 5] = [
        (Shape::Rectangle, "Rectangle"),
        (Shape::TopLeft, "Triangle, corner at the top left"),
        (Shape::TopRight, "Triangle, corner at the top right"),
        (Shape::BottomRight, "Triangle, corner at the bottom right"),
        (Shape::BottomLeft, "Triangle, corner at the bottom left"),
    ];
    fn code(self) -> u8 {
        2 * Shape::ALL.iter().position(|s| s.0 == self).unwrap() as u8
    }
}

/// `x`, `y`, `w`, `h`: bounds, in cells. The width and height of a triangle are equal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub shape: Shape,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    /// Where the karts of this area head for, in tiles.
    pub target: (u8, u8),
    /// 0 (tight bend) to 3 (flat out)
    pub speed: u8,
    /// Set by the game where the track crosses itself.
    pub crossing: bool,
}

impl Area {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (a, b, w, h) = (x - self.x as i32, y - self.y as i32, self.w as i32, self.h as i32);
        let inside = (0..w).contains(&a) && (0..h).contains(&b);
        inside
            && match self.shape {
                Shape::Rectangle => true,
                Shape::TopLeft => a + b < w,
                Shape::TopRight => a >= b,
                Shape::BottomRight => a + b >= w - 1,
                Shape::BottomLeft => a <= b,
            }
    }
    fn fits(&self) -> bool {
        let ok = |at: u8, size: u8| size > 0 && at as usize + size as usize <= CELLS;
        ok(self.x, self.w) && ok(self.y, self.h) && (self.shape == Shape::Rectangle || self.w == self.h)
    }
}

/// Crossing `line` (in pixels) counts a lap, inside this rectangle of cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Finish {
    pub line: u16,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
}

/// Positions in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Starts {
    /// First place, and distance to the second column (negative: on its left).
    Race { x: i16, y: i16, side: i16 },
    /// Players 1 and 2
    Battle([(i16, i16); 2]),
}

impl Starts {
    /// The 8 karts of a race from first to last, one every 24 pixels, or the 2 players of a battle.
    pub fn karts(&self) -> Vec<(i32, i32)> {
        match *self {
            Starts::Race { x, y, side } => (0..8).map(|i| ((x + if i % 2 == 1 { side } else { 0 }) as i32, y as i32 + 24 * i)).collect(),
            Starts::Battle(p) => p.map(|(x, y)| (x as i32, y as i32)).to_vec(),
        }
    }
    /// Kart alone in time trial
    pub fn alone(&self) -> Option<(i32, i32)> {
        match *self {
            Starts::Race { x, y, side } => Some(((x + side / 4) as i32, y as i32 - 16)),
            Starts::Battle(_) => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Route {
    pub areas: Vec<Area>,
    pub starts: Starts,
    /// Races only
    pub finish: Option<Finish>,
}

impl Route {
    /// The additional arena: its starts are those of Battle Map 2, its rescue zones are stored apart.
    pub fn arena() -> Route {
        Route { areas: vec![], starts: Starts::Battle(crate::arena::STARTS.map(|(x, y)| (8 * x as i16, 8 * y as i16))), finish: None }
    }

    /// Number of the area at a position in pixels
    pub fn area_at(&self, (x, y): (i32, i32)) -> Option<usize> {
        let ok = |v: i32| (0..8 * SIZE as i32).contains(&v);
        (ok(x) && ok(y)).then(|| self.cells()[y as usize / 16 * CELLS + x as usize / 16]).filter(|&n| n != NOWHERE).map(|n| n as usize)
    }
    /// Whether the numbers of the areas start again near the finish line, as they must.
    pub fn is_aligned(&self) -> bool {
        self.finish.is_none() || self.area_at(self.starts.karts()[0]).is_some_and(|n| 2 * n >= self.areas.len())
    }
    /// Turn the numbers so that the area of the first kart is the last one.
    pub fn align(&mut self) {
        if let Some(n) = self.area_at(self.starts.karts()[0]) {
            self.areas.rotate_left(n + 1);
        }
    }

    /// Number of the area of each cell: where several overlap, the last one wins.
    pub fn cells(&self) -> Vec<u8> {
        let mut out = vec![NOWHERE; CELLS * CELLS];
        for (n, a) in self.areas.iter().enumerate() {
            for y in a.y as i32..a.y as i32 + a.h as i32 {
                for x in a.x as i32..a.x as i32 + a.w as i32 {
                    if a.contains(x, y) && (0..CELLS as i32).contains(&x) && (0..CELLS as i32).contains(&y) {
                        out[y as usize * CELLS + x as usize] = n as u8;
                    }
                }
            }
        }
        out
    }
}

pub(crate) fn parse(data: &[u8], mut at: usize, mut target: usize) -> Option<Vec<Area>> {
    let mut out = vec![];
    while *data.get(at)? != 0xff {
        if out.len() >= MAX_AREAS {
            return None;
        }
        let [code, mut x, mut y, w]: [u8; 4] = data.get(at..at + 4)?.try_into().ok()?;
        let shape = Shape::ALL.get(code as usize / 2).filter(|_| code % 2 == 0)?.0;
        let h = if shape == Shape::Rectangle { *data.get(at + 4)? } else { w };
        at += if shape == Shape::Rectangle { 5 } else { 4 };
        if matches!(shape, Shape::TopRight | Shape::BottomRight) {
            x = (x + 1).checked_sub(w)?;
        }
        if matches!(shape, Shape::BottomRight | Shape::BottomLeft) {
            y = (y + 1).checked_sub(h)?;
        }
        let t = data.get(target..target + 3)?;
        target += 3;
        out.push(Area { shape, x, y, w, h, target: (t[0], t[1]), speed: t[2] & 3, crossing: t[2] & 0x80 != 0 });
    }
    Some(out)
}

/// Areas, then their targets; and where the targets start.
fn pack(areas: &[Area]) -> (Vec<u8>, usize) {
    let mut out = vec![];
    for a in areas {
        let x = if matches!(a.shape, Shape::TopRight | Shape::BottomRight) { a.x + a.w - 1 } else { a.x };
        let y = if matches!(a.shape, Shape::BottomRight | Shape::BottomLeft) { a.y + a.h - 1 } else { a.y };
        out.extend([a.shape.code(), x, y, a.w]);
        if a.shape == Shape::Rectangle {
            out.push(a.h);
        }
    }
    out.push(0xff);
    let targets = out.len();
    out.extend(areas.iter().flat_map(|a| [a.target.0, a.target.1, a.speed | (a.crossing as u8) << 7]));
    (out, targets)
}

/// `pack`, for data that can be written
pub(crate) fn packed(areas: &[Area]) -> Result<(Vec<u8>, usize), String> {
    if areas.is_empty() || areas.len() > MAX_AREAS || areas.iter().any(|a| !a.fits()) {
        return Err(format!("path of the computer karts: area outside the map, or not between 1 and {MAX_AREAS} areas"));
    }
    Ok(pack(areas))
}

struct Places {
    /// Tables of the areas and of their targets, 2 bytes per track
    areas: usize,
    targets: usize,
    /// Code that reads them, and the end of this code
    hook: usize,
    after: usize,
    finish: usize,
    /// Routine that places the two players of a battle
    battle: usize,
}

fn places(kind: Kind) -> Places {
    let p = |areas, targets, hook, after, finish, battle| Places { areas, targets, hook, after, finish, battle };
    match kind {
        Kind::OriginalUs => p(0x1_ff9b, 0x1_ffcb, 0x1_fbcd, 0x1_fbfb, 0x1_80d4, 0x1_9016),
        Kind::OriginalEu => p(0x1_ff6d, 0x1_ff9d, 0x1_fb97, 0x1_fbc5, 0x1_80d4, 0x1_902f),
        Kind::DeluxeUs => p(0xa_85ee, 0xa_86e2, 0x1_fd83, 0x1_fdc1, 0xc_0d3a, 0xb_9b19),
        Kind::DeluxeEu => p(0xa_85f6, 0xa_86ea, 0x1_fd8b, 0x1_fdc9, 0xc_0d3a, 0xb_9b19),
    }
}

/// Block added to the ROM: mark, 6 bytes per track (areas, bank, targets; bank $FF: those of the game),
/// starts of the `SHARED` tracks, code.
const MAGIC: &[u8; 8] = b"SMKAI1\0\0";
const TABLE: usize = 8;

fn starts_at(rom: &Rom) -> usize {
    TABLE + 6 * rom.tables.tracks
}
fn code_at(rom: &Rom) -> usize {
    starts_at(rom) + 8 * SHARED.len()
}

fn original_hook(rom: &Rom) -> [u8; 6] {
    let p = places(rom.kind);
    let [a, b, ..] = p.areas.to_le_bytes();
    if rom.kind.is_deluxe() {
        [0xbf, a, b, 0x8a, 0x85, 0x08] // LDA $8Axxxx,X : STA $08
    } else {
        [0xbd, a, b, 0x85, 0x08, 0xa9] // LDA $xxxx,X : STA $08 : LDA #...
    }
}

/// INX : INX : STX $00 : LDY #...
const BATTLE_HOOK: [u8; 5] = [0xe8, 0xe8, 0x86, 0x00, 0xa0];

fn installed(rom: &Rom) -> Option<usize> {
    let at = places(rom.kind).hook;
    let block = rom.pointer(at + 1).checked_sub(code_at(rom))?;
    (rom.data[at] == 0x22 && rom.data.get(block..block + 8)? == MAGIC).then_some(block)
}

/// Whether the code that reads the areas is the one we know.
fn supported(rom: &Rom) -> bool {
    let p = places(rom.kind);
    installed(rom).is_some() || rom.data[p.hook..p.hook + 6] == original_hook(rom) && rom.data[p.battle..p.battle + 5] == BATTLE_HOOK
}

/// Addresses in the tables of the game
fn game_areas(rom: &Rom, id: usize) -> Result<Vec<Area>, String> {
    let p = places(rom.kind);
    let bank = if rom.kind.is_deluxe() && id >= 24 { 0xa_0000 } else { 0x6_0000 };
    let at = |t: usize| bank | rom.word(t + 2 * id) as usize;
    parse(&rom.data, at(p.areas), at(p.targets)).ok_or_else(|| format!("areas of track {id:#04x}"))
}

/// Areas written by this program, with their place
fn own_areas(rom: &Rom, id: usize) -> Option<(usize, usize)> {
    let e = installed(rom)? + TABLE + 6 * id;
    (rom.data[e + 2] != 0xff).then(|| {
        let at = rom.pointer(e);
        (at, at & 0x3f_0000 | rom.word(e + 3) as usize)
    })
}

/// Four or three numbers: the start of a track
fn start_values(rom: &Rom, id: usize) -> usize {
    match installed(rom) {
        Some(block) if SHARED.contains(&id) => block + starts_at(rom) + 8 * (id - SHARED.start),
        _ => game_start(rom, id),
    }
}
fn game_start(rom: &Rom, id: usize) -> usize {
    let entry = start_entry(rom, id);
    (entry & 0xf_0000 | rom.word(entry) as usize) + 2
}
/// Where the address of the start of a track is written.
fn start_entry(rom: &Rom, id: usize) -> usize {
    match rom.kind {
        Kind::OriginalUs => 0x1_0000 | rom.word(0x1_8a79 + 2 * id) as usize,
        Kind::OriginalEu => 0x1_0000 | rom.word(0x1_8a92 + 2 * id) as usize,
        _ => 0xb_914c + 4 * id,
    }
}

fn finish_at(rom: &Rom, id: usize) -> usize {
    let n = match id {
        0..20 => id,
        20..90 => id - 10,
        _ => id - 20,
    };
    places(rom.kind).finish + 6 * n
}

pub fn read(rom: &Rom, id: usize) -> Result<Route, String> {
    let areas = match own_areas(rom, id) {
        Some((at, targets)) => parse(&rom.data, at, targets).ok_or("areas written by the editor")?,
        None => game_areas(rom, id)?,
    };
    let at = start_values(rom, id);
    let v = |i: usize| rom.word(at + 2 * i) as i16;
    if rom.is_battle(id) {
        // The second player comes first.
        return Ok(Route { areas, starts: Starts::Battle([(v(2), v(3)), (v(0), v(1))]), finish: None });
    }
    let f = finish_at(rom, id);
    let cell = rom.word(f + 2);
    let finish = Finish { line: rom.word(f), x: (cell % 64) as u8, y: (cell / 64) as u8, w: rom.data[f + 4], h: rom.data[f + 5] };
    Ok(Route { areas, starts: Starts::Race { x: v(0), y: v(1), side: v(2) }, finish: Some(finish) })
}

/// These three battle tracks share one start in the game: they are separated by the block.
const SHARED: std::ops::Range<usize> = 21..24;

impl Starts {
    fn bytes(&self) -> Vec<u8> {
        let values = match *self {
            Starts::Race { x, y, side } => vec![x, y, side],
            Starts::Battle([p1, p2]) => vec![p2.0, p2.1, p1.0, p1.1],
        };
        values.into_iter().flat_map(i16::to_le_bytes).collect()
    }
}

/// Finish line and starts, in the tables of the game.
pub(crate) fn write_starts(rom: &mut Rom, id: usize, route: &Route) -> Result<(), String> {
    let before = read(rom, id)?;
    if rom.is_battle(id) != matches!(route.starts, Starts::Battle(_)) {
        return Err("starts of another game mode".into());
    }
    if route.starts != before.starts && !SHARED.contains(&id) {
        let (at, data) = (game_start(rom, id), route.starts.bytes());
        rom.data[at..at + data.len()].copy_from_slice(&data);
    }
    if let Some(f) = route.finish
        && route.finish != before.finish
    {
        let at = finish_at(rom, id);
        let cell = f.y as u16 * 64 + f.x as u16;
        rom.data[at..at + 2].copy_from_slice(&f.line.to_le_bytes());
        rom.data[at + 2..at + 4].copy_from_slice(&cell.to_le_bytes());
        rom.data[at + 4..at + 6].copy_from_slice(&[f.w, f.h]);
    }
    Ok(())
}

/// Write the areas and the shared starts that differ from those of the game, and the code that reads them.
/// `list`: tracks edited; the others keep what the ROM holds.
pub(crate) fn write_block(rom: &mut Rom, list: &[(usize, &Route)]) -> Result<(), String> {
    let mut wanted: Vec<Vec<Area>> = vec![];
    let mut starts = vec![];
    let mut changed = false;
    for id in 0..rom.tables.tracks {
        let now = read(rom, id)?;
        let new = list.iter().find(|l| l.0 == id).map_or(&now, |l| l.1);
        changed |= new.areas != now.areas;
        if SHARED.contains(&id) {
            changed |= new.starts != now.starts;
            starts.extend(new.starts.bytes());
        }
        wanted.push(new.areas.clone());
    }
    if !changed {
        return Ok(());
    }
    if !supported(rom) {
        return Err("the code of the computer karts was modified by another tool".into());
    }
    let Places { hook, battle, .. } = places(rom.kind);
    if let Some(block) = installed(rom) {
        for id in 0..rom.tables.tracks {
            // Several tracks may point to the same data: once cleared, it is not read again.
            if let Some((at, targets)) = own_areas(rom, id)
                && rom.data[targets - 1] == 0xff
            {
                let n = parse(&rom.data, at, targets).map_or(0, |a| a.len());
                rom.data[at..targets + 3 * n].fill(0);
            }
        }
        let end = block + code_at(rom) + assemble(rom, 0).len();
        rom.data[block..end].fill(0);
        let old = original_hook(rom);
        rom.data[hook..hook + 6].copy_from_slice(&old);
        rom.data[battle..battle + 5].copy_from_slice(&BATTLE_HOOK);
    }
    let mut table = vec![0xff; 6 * rom.tables.tracks];
    let mut done: Vec<(&[Area], [u8; 5])> = vec![];
    for (id, areas) in wanted.iter().enumerate() {
        if *areas == game_areas(rom, id)? {
            continue;
        }
        if areas.len() > MAX_AREAS || areas.iter().any(|a| !a.fits()) {
            return Err(format!("track {id:#04x}: area outside the map, or more than {MAX_AREAS} areas"));
        }
        let known = done.iter().find(|d| d.0 == areas).map(|d| d.1);
        let entry = match known {
            Some(e) => e,
            None => {
                let (data, targets) = pack(areas);
                let at = rom.allocate(data.len())?;
                rom.data[at..at + data.len()].copy_from_slice(&data);
                let ([a, b, c, _], [t, u, ..]) = ((0xc0_0000 | at as u32).to_le_bytes(), (at + targets).to_le_bytes());
                done.push((areas, [a, b, c, t, u]));
                [a, b, c, t, u]
            }
        };
        table[6 * id..6 * id + 5].copy_from_slice(&entry);
    }
    let same_starts = SHARED.zip(starts.chunks(8)).all(|(id, s)| rom.data[game_start(rom, id)..][..8] == *s);
    if done.is_empty() && same_starts {
        return Ok(());
    }
    let len = code_at(rom) + assemble(rom, 0).len();
    let block = rom.allocate(len)?;
    let base = 0xc0_0000 | block as u32;
    let mut data = MAGIC.to_vec();
    data.extend(table);
    data.extend(starts);
    data.extend(assemble(rom, base));
    rom.data[block..block + len].copy_from_slice(&data);
    let [a, b, c, _] = (base + code_at(rom) as u32).to_le_bytes();
    let skip = (places(rom.kind).after - hook - 6) as u8;
    rom.data[hook..hook + 6].copy_from_slice(&[0x22, a, b, c, 0x80, skip]); // JSL : BRA
    let [a, b, c, _] = (base + (len - place_players(0).len()) as u32).to_le_bytes();
    rom.data[battle..battle + 5].copy_from_slice(&[0x22, a, b, c, 0x60]); // JSL : RTS
    Ok(())
}

/// Called with X = 2 * track; $08 = address of the areas, $0C = address of the targets.
fn assemble(rom: &Rom, base: u32) -> Vec<u8> {
    let p = places(rom.kind);
    let far = |code: u8, a: u32| [code, a as u8, (a >> 8) as u8, (a >> 16) as u8];
    let table = base + TABLE as u32;
    let game = |at: usize| 0x80_0000 | at as u32;
    let mut c = vec![0x86, 0x08, 0x8a, 0x0a, 0x18, 0x65, 0x08, 0xaa]; // STX $08 : TXA : ASL : CLC : ADC $08 : TAX
    c.extend(far(0xbf, table + 2)); // LDA bank,X
    c.extend([0x29, 0xff, 0x00, 0xc9, 0xff, 0x00, 0xf0, 15]); // AND #$00FF : CMP #$00FF : BEQ game
    c.extend([0x85, 0x0a, 0x85, 0x0e]);
    c.extend(far(0xbf, table));
    c.extend([0x85, 0x08]);
    c.extend(far(0xbf, table + 3));
    c.extend([0x80, 0]); // BRA end
    let end = c.len();
    // game:
    c.extend([0xa6, 0x08]); // LDX $08
    c.extend(far(0xbf, game(p.areas)));
    c.extend([0x85, 0x08, 0xa9, 0xc6, 0x00]); // STA $08 : LDA #$00C6
    if rom.kind.is_deluxe() {
        c.extend([0xe0, 0x30, 0x00, 0x90, 0x03, 0xa9, 0xca, 0x00]); // CPX #2*24 : BCC +3 : LDA #$00CA
    }
    c.extend([0x85, 0x0a, 0x85, 0x0e]);
    c.extend(far(0xbf, game(p.targets)));
    c[end - 1] = (c.len() - end) as u8;
    c.extend([0x85, 0x0c, 0x6b]); // STA $0C : RTL
    // The first jump goes to "game".
    let jump = 8 + 4 + 7;
    c[jump] = (end - jump - 1) as u8;
    c.extend(place_players(base + starts_at(rom) as u32));
    c
}

/// The routine of the game that places the two players, with the data of `starts` for the shared tracks.
/// X = address of the data of the game, less 2.
fn place_players(starts: u32) -> Vec<u8> {
    let [a, b, bank, _] = starts.to_le_bytes();
    let first = SHARED.start as u8;
    let mut c = vec![0x8b, 0xe8, 0xe8]; // PHB : INX : INX
    c.extend([0xaf, 0x24, 0x01, 0x7e, 0x29, 0xff, 0x00]); // LDA $7E0124 : AND #$00FF
    c.extend([0x38, 0xe9, first, 0x00, 0xc9, SHARED.len() as u8, 0x00, 0xb0, 13]); // SEC : SBC #21 : CMP #3 : BCS go
    c.extend([0x0a, 0x0a, 0x0a, 0x18, 0x69, a, b, 0xaa]); // A = starts + 8 * n : TAX
    c.extend([0xf4, bank, bank, 0xab, 0xab]); // PEA : PLB : PLB
    c.extend([0x86, 0x00, 0xa0, 0x0e, 0x01]); // go: STX $00 : LDY #$010E
    c.extend([0xb6, 0x00, 0xf0, 26, 0x5a, 0xa4, 0x00]); // again: LDX $00,Y : BEQ end : PHY : LDY $00
    c.extend([0xb9, 0x00, 0x00, 0x95, 0x18, 0xb9, 0x02, 0x00, 0x95, 0x1c, 0x74, 0x20]); // position
    c.extend([0xc8, 0xc8, 0xc8, 0xc8, 0x84, 0x00, 0x7a, 0xc8, 0xc8, 0x80, 0xe2]); // next: BRA again
    c.extend([0xab, 0x6b]); // end: PLB : RTL
    c
}

pub fn check(level: &Level, th: &Theme) -> Vec<Issue> {
    let mut out = vec![];
    let r = &level.route;
    let surface = |x: i32, y: i32| level.tile(x, y).map(|t| th.surface[t as usize]);
    let blocked = |x: i32, y: i32| surface(x, y).is_none_or(|s| theme::is_wall(s) || theme::is_fall(s));
    let karts = r.starts.karts();
    for (i, &(x, y)) in karts.iter().enumerate() {
        if x < 0 || y < 0 || blocked(x / 8, y / 8) {
            out.push(Issue::warning(format!("Kart {} starts on a wall or over a fall", i + 1), Some((x / 8, y / 8))));
        }
    }
    if r.areas.is_empty() || r.areas.len() > MAX_AREAS {
        out.push(Issue::error(format!("{} path areas: 1 to {MAX_AREAS} are needed", r.areas.len()), None));
        return out;
    }
    for (i, a) in r.areas.iter().enumerate() {
        if !a.fits() {
            out.push(Issue::error(format!("Path area {} is outside the map", i + 1), Some((2 * a.x as i32, 2 * a.y as i32))));
        }
    }
    let Some(f) = r.finish else { return out };
    if f.w == 0 || f.h == 0 || f.x as usize + f.w as usize > CELLS || f.y as usize + f.h as usize > CELLS {
        out.push(Issue::error("The finish zone is outside the map", None));
        return out;
    }
    let row = f.line as i32 / 16;
    let line = Some((2 * f.x as i32, f.line as i32 / 8));
    if row < f.y as i32 || row >= f.y as i32 + f.h as i32 {
        out.push(Issue::error("The finish line is outside its zone: no lap would be counted", line));
    }
    let (x, y) = karts[0];
    if y <= f.line as i32 {
        out.push(Issue::warning("The first kart starts beyond the finish line", Some((x / 8, y / 8))));
    }
    if karts.iter().any(|k| !(f.x as i32..f.x as i32 + f.w as i32).contains(&(k.0 / 16))) {
        out.push(Issue::warning("The finish zone is not in front of all the karts", line));
    }
    if r.area_at((x, y)).is_none() {
        out.push(Issue::warning("The first kart starts outside the path areas", Some((x / 8, y / 8))));
    } else if !r.is_aligned() {
        out.push(Issue::warning("The path must be numbered from the finish line: the first kart starts in its last areas", Some((x / 8, y / 8))));
    }
    out
}
