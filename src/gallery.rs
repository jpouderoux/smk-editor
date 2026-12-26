//! Tracks and landscapes that come with the editor, ready to be added to a game. None of them is a copy of a track of
//! the game: they are drawn from their road, with the tiles found in the ROM.
use crate::background::Sky;
use crate::borders::Lessons;
use crate::circuit::{self, Plan};
use crate::elements::{self, Effect};
use crate::extra::Extra;
use crate::rom::{Kind, Rom};
use crate::theme;

pub struct Model {
    pub name: &'static str,
    pub theme: u8,
    /// One of [`SKIES`], instead of the landscape of the theme
    pub sky: Option<usize>,
    pub round: bool,
    pub width: f32,
    pub points: &'static [(f32, f32)],
    /// Zippers, jumps...: share of the lap, place across the road from -1 to 1
    pub extras: &'static [(Effect, f32, f32)],
}

use Effect::{Boost, Jump};
const fn model(name: &'static str, theme: u8, sky: Option<usize>, round: bool, width: f32, points: &'static [(f32, f32)], extras: &'static [(Effect, f32, f32)]) -> Model {
    Model { name, theme, sky, round, width, points, extras }
}

/// Two whole cups
pub const TRACKS: [Model; 10] = [
    model("SUNNY SPEEDWAY", 0x02, None, true, 11.0,
        &[(16., 104.), (16., 58.), (18., 28.), (36., 14.), (58., 22.), (62., 44.), (78., 52.), (94., 40.), (98., 18.), (113., 24.), (114., 54.), (106., 74.), (82., 78.), (62., 82.), (56., 98.), (40., 113.)],
        &[(Boost, 0.29, 0.0), (Boost, 0.72, 0.0)]),
    model("MEADOW TRAIL", 0x04, None, true, 10.0,
        &[(112., 104.), (112., 58.), (112., 36.), (100., 18.), (78., 14.), (68., 32.), (82., 50.), (76., 70.), (54., 72.), (46., 50.), (50., 26.), (32., 12.), (14., 28.), (18., 56.), (28., 80.), (16., 100.), (32., 114.), (60., 104.), (86., 114.)],
        &[(Jump, 0.27, 0.0)]),
    model("PHANTOM PIER", 0x00, None, false, 16.0,
        &[(16., 112.), (16., 16.), (48., 16.), (48., 48.), (80., 48.), (80., 16.), (112., 16.), (112., 80.), (64., 80.), (64., 112.)],
        &[(Boost, 0.56, 0.0)]),
    model("CORAL COAST", 0x0a, None, true, 11.0,
        &[(20., 100.), (20., 50.), (30., 24.), (58., 18.), (80., 30.), (106., 24.), (110., 50.), (90., 62.), (64., 56.), (50., 74.), (72., 88.), (102., 86.), (108., 104.), (74., 113.), (38., 114.)],
        &[(Boost, 0.62, 0.0)]),
    model("LAVA FORTRESS", 0x0c, None, false, 12.0,
        &[(20., 108.), (20., 20.), (108., 20.), (108., 52.), (48., 52.), (48., 80.), (108., 80.), (108., 108.)],
        &[(Jump, 0.24, 0.0), (Boost, 0.45, 0.0), (Jump, 0.66, 0.0)]),
    model("SUNSET FARM", 0x04, Some(0), true, 10.0,
        &[(18., 92.), (18., 42.), (30., 16.), (50., 28.), (58., 56.), (72., 64.), (84., 46.), (84., 22.), (104., 14.), (114., 40.), (110., 80.), (112., 106.), (92., 114.), (76., 92.), (56., 88.), (44., 108.), (24., 112.)],
        &[(Boost, 0.5, 0.0), (Jump, 0.56, 0.0)]),
    model("COCOA HILLS", 0x06, None, true, 11.0,
        &[(112., 104.), (112., 54.), (104., 30.), (84., 14.), (62., 22.), (56., 42.), (38., 48.), (22., 34.), (12., 52.), (28., 74.), (56., 70.), (78., 80.), (62., 97.), (36., 94.), (22., 106.), (44., 117.), (90., 117.)],
        &[(Boost, 0.36, 0.0)]),
    model("FROSTY BAY", 0x08, None, true, 12.0,
        &[(18., 104.), (18., 50.), (30., 20.), (60., 14.), (90., 16.), (112., 34.), (108., 58.), (84., 62.), (62., 48.), (46., 62.), (60., 82.), (92., 84.), (112., 100.), (92., 114.), (44., 115.)],
        &[(Boost, 0.24, 0.0), (Boost, 0.68, 0.0)]),
    model("MIDNIGHT CIRCUIT", 0x02, Some(1), true, 10.0,
        &[(112., 104.), (112., 32.), (97., 14.), (80., 28.), (80., 74.), (66., 90.), (52., 74.), (52., 30.), (36., 14.), (18., 30.), (18., 92.), (34., 110.), (94., 111.)],
        &[(Boost, 0.13, 0.0), (Boost, 0.62, 0.0)]),
    model("INFERNO KEEP", 0x0c, Some(2), false, 12.0,
        &[(108., 112.), (108., 16.), (76., 16.), (76., 68.), (48., 68.), (48., 16.), (16., 16.), (16., 112.), (52., 112.), (52., 96.), (80., 96.), (80., 112.)],
        &[(Boost, 0.22, 0.0), (Jump, 0.44, 0.0), (Boost, 0.62, 0.0)]),
];

/// Landscapes of the game in another light: name, theme, sky, share of red, green and blue kept
pub const SKIES: [(&str, u8, [u8; 3], [f32; 3]); 4] = [
    ("Sunset", 0x04, [248, 152, 88], [1.0, 0.62, 0.5]),
    ("Night", 0x02, [8, 8, 48], [0.32, 0.36, 0.62]),
    ("Eruption", 0x0c, [120, 24, 0], [1.0, 0.7, 0.4]),
    ("Aurora", 0x08, [16, 72, 80], [0.5, 0.8, 0.9]),
];

pub fn sky(rom: &Rom, k: usize) -> Result<Sky, String> {
    let (_, id, colour, light) = SKIES[k];
    Sky::load(rom, id)?.lit(colour, light)
}

/// Draw one of the tracks. Its landscape stays that of the theme: see `Model::sky`.
pub fn draw(rom: &Rom, model: &Model) -> Result<crate::level::Level, String> {
    let base = circuit::base_of(rom, model.theme)?;
    let th = theme::load(rom, model.theme, model.theme)?;
    let les = Lessons::load(rom, model.theme, &th)?;
    let (roads, grounds) = circuit::grounds(rom, model.theme, &les)?;
    let (Some(&road), Some(&ground)) = (roads.first(), grounds.first()) else { return Err("this theme has no road".into()) };
    let plan = Plan { points: model.points.to_vec(), width: model.width, round: model.round, road, ground, items: true, scatter: true, extras: model.extras.to_vec() };
    Ok(circuit::draw(rom, &elements::load(rom, model.theme)?, &base, &plan)?.0)
}

/// All the tracks, in the first two added cups, and the landscapes that they use
pub fn all(rom: &Rom) -> Result<(Vec<Extra>, Vec<Sky>), String> {
    // Each one takes a few seconds.
    let levels: Vec<Result<_, String>> = std::thread::scope(|s| {
        let work: Vec<_> = TRACKS.iter().map(|m| s.spawn(move || draw(rom, m))).collect();
        work.into_iter().map(|w| w.join().unwrap_or_else(|_| Err("a track could not be drawn".into()))).collect()
    });
    let mut extras = vec![];
    for (slot, (m, level)) in TRACKS.iter().zip(levels).enumerate() {
        let mut level = level.map_err(|e| format!("{}: {e}", m.name))?;
        if let Some(k) = m.sky {
            level.background = crate::background::custom(k);
        }
        extras.push(Extra { name: m.name.into(), slot, base: base(rom, m.theme).ok_or("no track with this theme")?, obstacles: false, level, gates: Default::default() });
    }
    Ok((extras, (0..3).map(|k| sky(rom, k)).collect::<Result<_, _>>()?))
}

/// First race track of the game with a theme
pub fn base(rom: &Rom, theme: u8) -> Option<usize> {
    (0..rom.tables.tracks).find(|&n| !rom.is_battle(n) && rom.data[rom.tables.track_themes + n] == theme)
}

/// Place of the added arenas in the menus
pub fn where_to_battle(kind: Kind) -> &'static str {
    if kind.is_deluxe() { "On the list of arenas of the game, press R (twice if its second page is unlocked): the added arenas come after its own (L goes back)." } else { "On the list of arenas of the game, press R: the added arenas are on the next pages (L goes back)." }
}

/// Place of the first added cup in the menus
pub fn where_to_play(kind: Kind) -> &'static str {
    if kind.is_deluxe() { "On the list of cups of the game, press R twice: the added cups are on the third page (L goes back)." } else { "On the list of cups of the game, press R: the added cups are on the second page (L goes back)." }
}
